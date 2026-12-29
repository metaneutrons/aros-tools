//! Shared subprocess execution primitives and bounded output rendering.
//!
//! Domain crates remain responsible for deciding whether a status is an error
//! and for assigning stable diagnostic codes. This module owns process
//! mechanics: program identity, elapsed time, exit status, concurrent pipe
//! draining, input delivery, capture limits, timeouts, termination and reaping.

use std::io::{self, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Default maximum retained bytes for each captured child stream.
pub const DEFAULT_CAPTURE_LIMIT: usize = 64 * 1024;

/// Cooperative, one-way cancellation shared by an operation and its children.
///
/// Clones share the same flag. This token installs no process-wide signal
/// handler; the frontend owns signal policy and requests cancellation here.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    /// Request cancellation. The token deliberately cannot be reset or reused
    /// to authorize a later phase after an operation has been cancelled.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Return whether this operation was cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Completed child process whose standard streams were inherited or redirected
/// by the caller.
#[derive(Debug)]
pub struct ProcessStatus {
    /// Executed program as configured on [`Command`].
    pub tool: String,
    /// Wall-clock time spent waiting for the child.
    pub elapsed: Duration,
    /// Operating-system exit status.
    pub status: ExitStatus,
}

/// Completed child process with a hard memory bound on both captured streams.
#[derive(Debug)]
pub struct ProcessOutput {
    /// Executed program as configured on [`Command`].
    pub tool: String,
    /// Wall-clock time spent waiting for the child.
    pub elapsed: Duration,
    /// Operating-system exit status.
    pub status: ExitStatus,
    /// Whether this runner terminated the process after its deadline.
    pub timed_out: bool,
    /// Whether the controlled runner terminated this process on cancellation.
    /// Mutually exclusive with `timed_out`; older entry points always set false.
    pub cancelled: bool,
    /// Bounded standard output.
    pub stdout: CapturedStream,
    /// Bounded standard error.
    pub stderr: CapturedStream,
}

/// One fully drained stream retaining either all bytes or a bounded head/tail.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedStream {
    bytes: Vec<u8>,
    head_len: usize,
    omitted_bytes: u64,
    total_bytes: u64,
}

impl CapturedStream {
    /// Return the complete bytes only when no truncation occurred.
    #[must_use]
    pub fn exact_bytes(&self) -> Option<&[u8]> {
        (!self.is_truncated()).then_some(self.bytes.as_slice())
    }

    /// Return whether bytes between the retained head and tail were omitted.
    #[must_use]
    pub const fn is_truncated(&self) -> bool {
        self.omitted_bytes != 0
    }

    /// Total bytes drained from the child stream.
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    /// Number of bytes omitted from the in-memory representation.
    #[must_use]
    pub const fn omitted_bytes(&self) -> u64 {
        self.omitted_bytes
    }

    /// Write the retained head and tail with an explicit omission marker.
    ///
    /// # Errors
    ///
    /// Returns a destination write error.
    pub fn write_rendered(&self, destination: &mut impl Write) -> io::Result<()> {
        if !self.is_truncated() {
            return destination.write_all(&self.bytes);
        }
        destination.write_all(&self.bytes[..self.head_len])?;
        write!(
            destination,
            "\n[{} bytes omitted by aros]\n",
            self.omitted_bytes
        )?;
        destination.write_all(&self.bytes[self.head_len..])
    }

    /// Render the retained stream as lossy text with an explicit truncation
    /// marker when bytes were omitted.
    ///
    /// This is appropriate for bounded diagnostics and local logs. It is not
    /// a lossless transport for child-process output.
    #[must_use]
    pub fn rendered_lossy(&self) -> String {
        if !self.is_truncated() {
            return String::from_utf8_lossy(&self.bytes).into_owned();
        }
        format!(
            "{}\n[{} bytes omitted by aros]\n{}",
            String::from_utf8_lossy(&self.bytes[..self.head_len]),
            self.omitted_bytes,
            String::from_utf8_lossy(&self.bytes[self.head_len..])
        )
    }
}

/// Completed child process stopped by a caller-supplied deadline or by itself.
#[derive(Debug)]
pub struct TimedProcessStatus {
    /// Executed program as configured on [`Command`].
    pub tool: String,
    /// Wall-clock time spent waiting for and, when needed, terminating the child.
    pub elapsed: Duration,
    /// Final, reaped operating-system status.
    pub status: ExitStatus,
    /// Whether this runner terminated the process after the deadline.
    pub timed_out: bool,
}

/// Run a command with the caller's configured stream handling.
///
/// # Errors
///
/// Returns an I/O error when the child cannot be spawned or waited for.
pub fn run_status(command: &mut Command) -> io::Result<ProcessStatus> {
    let tool = command.get_program().to_string_lossy().into_owned();
    let started = Instant::now();
    let status = command.status()?;
    let elapsed = started.elapsed();
    tracing::debug!(
        tool,
        elapsed_ms = elapsed.as_millis(),
        success = status.success(),
        "child process completed"
    );
    Ok(ProcessStatus {
        tool,
        elapsed,
        status,
    })
}

/// Run a command and capture both streams with [`DEFAULT_CAPTURE_LIMIT`].
///
/// The pipes are drained concurrently even after their retention limit is
/// reached, so a noisy child cannot deadlock or cause unbounded memory growth.
///
/// # Errors
///
/// Returns an I/O error when the child cannot be spawned, drained, or waited
/// for.
pub fn run_output(command: &mut Command) -> io::Result<ProcessOutput> {
    run_output_with_limit(command, DEFAULT_CAPTURE_LIMIT)
}

/// Run a command and capture each stream with an explicit retention limit.
///
/// # Errors
///
/// Returns an I/O error for a zero limit or when the child cannot be spawned,
/// drained, or waited for.
pub fn run_output_with_limit(
    command: &mut Command,
    per_stream_limit: usize,
) -> io::Result<ProcessOutput> {
    run_output_inner(command, None, per_stream_limit, None, None)
}

/// Run a command with bounded streams and a hard process-group deadline.
///
/// # Errors
///
/// Returns an I/O error for a zero limit or when the child process group cannot
/// be spawned, drained, terminated, or reaped.
pub fn run_output_with_timeout(
    command: &mut Command,
    per_stream_limit: usize,
    timeout: Duration,
) -> io::Result<ProcessOutput> {
    run_output_inner(command, None, per_stream_limit, Some(timeout), None)
}

/// Run a command with bounded capture, a deadline, and cooperative cancellation.
///
/// A cancellation observed before spawn returns [`io::ErrorKind::Interrupted`]
/// without starting a child. After spawn the result retains captured output and
/// the final reaped status; `cancelled` is distinct from `timed_out`. A child
/// already observed to have exited wins over a concurrent cancellation. Otherwise
/// cancellation wins over a simultaneously observed deadline. Unix cleanup covers
/// the process group, not descendants that deliberately escape it or a sandbox.
///
/// # Errors
/// Returns an I/O error for invalid limits/deadlines, pre-spawn cancellation,
/// spawn, capture or cleanup failure. Cancellation never retries a command.
pub fn run_output_with_control(
    command: &mut Command,
    per_stream_limit: usize,
    timeout: Duration,
    cancellation: &CancellationToken,
) -> io::Result<ProcessOutput> {
    run_output_inner(
        command,
        None,
        per_stream_limit,
        Some(timeout),
        Some(cancellation),
    )
}

/// Run a command with exact standard input and bounded captured streams.
///
/// Input and both output streams are handled concurrently, avoiding the
/// classic pipe deadlock where a child writes before consuming all input.
///
/// # Errors
///
/// Returns an I/O error for a zero limit, incomplete input delivery, or when
/// the child cannot be spawned, drained, or waited for.
pub fn run_output_with_input(
    command: &mut Command,
    input: &[u8],
    per_stream_limit: usize,
) -> io::Result<ProcessOutput> {
    run_output_inner(command, Some(input), per_stream_limit, None, None)
}

/// Deliver exact input with bounded capture, a deadline and cancellation.
///
/// Uses the process-group cleanup guarantees of [`run_output_with_control`].
/// A closed stdin caused by cancellation/timeout preserves that unsuccessful
/// outcome and captured output; it never claims successful input delivery.
///
/// # Errors
/// Returns an I/O error for invalid bounds, pre-spawn cancellation, incomplete
/// input delivery on normal exit, or failed process/pipe setup or cleanup.
pub fn run_output_with_input_and_control(
    command: &mut Command,
    input: &[u8],
    per_stream_limit: usize,
    timeout: Duration,
    cancellation: &CancellationToken,
) -> io::Result<ProcessOutput> {
    run_output_inner(
        command,
        Some(input),
        per_stream_limit,
        Some(timeout),
        Some(cancellation),
    )
}

fn run_output_inner(
    command: &mut Command,
    input: Option<&[u8]>,
    per_stream_limit: usize,
    timeout: Option<Duration>,
    cancellation: Option<&CancellationToken>,
) -> io::Result<ProcessOutput> {
    if per_stream_limit == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "captured stream limit must be greater than zero",
        ));
    }
    let tool = command.get_program().to_string_lossy().into_owned();
    let started = Instant::now();
    let deadline = timeout
        .map(|value| process_deadline(started, value))
        .transpose()?;
    configure_process_group(command);
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    check_cancellation(cancellation)?;
    let mut child = command.spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| abort_after_setup_error(&mut child, "child stdout pipe was unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| abort_after_setup_error(&mut child, "child stderr pipe was unavailable"))?;
    let stdin = if input.is_some() {
        Some(child.stdin.take().ok_or_else(|| {
            abort_after_setup_error(&mut child, "child stdin pipe was unavailable")
        })?)
    } else {
        None
    };

    if let Err(error) = prepare_capture_pipe(&stdout)
        .and_then(|()| prepare_capture_pipe(&stderr))
        .and_then(|()| stdin.as_ref().map_or(Ok(()), prepare_capture_pipe))
    {
        return Err(combine_process_errors(
            error,
            &terminate_and_reap(&mut child),
        ));
    }
    let finished = Arc::new(AtomicBool::new(false));
    let stdout_finished = Arc::clone(&finished);
    let stderr_finished = Arc::clone(&finished);
    let stdout_reader =
        thread::spawn(move || drain_bounded(stdout, per_stream_limit, &stdout_finished));
    let stderr_reader =
        thread::spawn(move || drain_bounded(stderr, per_stream_limit, &stderr_finished));
    let input_writer = stdin.zip(input).map(|(stdin, input)| {
        let input = input.to_vec();
        let input_finished = Arc::clone(&finished);
        thread::spawn(move || write_complete(stdin, &input, &input_finished))
    });

    let (status, completion) = match wait_for_child(&mut child, deadline, cancellation) {
        Ok(result) => result,
        Err(primary) => {
            let cleanup = terminate_and_reap(&mut child);
            finished.store(true, Ordering::Release);
            // Report the primary failure promptly. On Unix, pipe workers see
            // the stop flag and close their descriptors within the drain bound.
            drop(stdout_reader);
            drop(stderr_reader);
            drop(input_writer);
            return Err(combine_process_errors(primary, &cleanup));
        }
    };
    #[cfg(not(unix))]
    if completion == Completion::Exited {
        if let Err(primary) = kill_remaining_process_group(&mut child) {
            finished.store(true, Ordering::Release);
            // A failed group termination is not complete cleanup. Unix pipe
            // workers stop independently; do not delay the primary failure.
            drop(stdout_reader);
            drop(stderr_reader);
            drop(input_writer);
            return Err(primary);
        }
    }
    finished.store(true, Ordering::Release);
    let (stdout, stderr) = join_workers(stdout_reader, stderr_reader, input_writer, completion)
        .map_err(|error| match completion {
            Completion::Cancelled => io::Error::new(
                io::ErrorKind::Interrupted,
                format!("operation cancelled; pipe cleanup also failed: {error}"),
            ),
            Completion::TimedOut => io::Error::new(
                io::ErrorKind::TimedOut,
                format!("process deadline expired; pipe cleanup also failed: {error}"),
            ),
            Completion::Exited => error,
        })?;
    let elapsed = started.elapsed();
    let timed_out = completion == Completion::TimedOut;
    let cancelled = completion == Completion::Cancelled;
    tracing::debug!(
        tool,
        elapsed_ms = elapsed.as_millis(),
        success = status.success(),
        timed_out,
        cancelled,
        stdout_bytes = stdout.total_bytes(),
        stderr_bytes = stderr.total_bytes(),
        stdout_omitted = stdout.omitted_bytes(),
        stderr_omitted = stderr.omitted_bytes(),
        "captured child process completed"
    );
    Ok(ProcessOutput {
        tool,
        elapsed,
        status,
        timed_out,
        cancelled,
        stdout,
        stderr,
    })
}

/// Run a command until it exits or `timeout` expires, then terminate and reap
/// it before returning.
///
/// # Errors
///
/// Returns an I/O error when spawn, polling, termination, or reaping fails.
pub fn run_status_with_timeout(
    command: &mut Command,
    timeout: Duration,
) -> io::Result<TimedProcessStatus> {
    let tool = command.get_program().to_string_lossy().into_owned();
    configure_process_group(command);
    let started = Instant::now();
    let deadline = process_deadline(started, timeout)?;
    let mut child = command.spawn()?;
    let (status, completion) = match wait_for_child(&mut child, Some(deadline), None) {
        Ok(result) => result,
        Err(primary) => {
            let cleanup = terminate_and_reap(&mut child);
            return Err(combine_process_errors(primary, &cleanup));
        }
    };
    let timed_out = completion == Completion::TimedOut;
    #[cfg(not(unix))]
    if !timed_out {
        kill_remaining_process_group(&mut child)?;
    }
    Ok(timed_result(tool, started, status, timed_out))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Completion {
    Exited,
    TimedOut,
    Cancelled,
}

fn process_deadline(started: Instant, timeout: Duration) -> io::Result<Instant> {
    started.checked_add(timeout).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "process timeout deadline overflowed",
        )
    })
}

fn check_cancellation(cancellation: Option<&CancellationToken>) -> io::Result<()> {
    if cancellation.is_some_and(CancellationToken::is_cancelled) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "operation cancelled before child spawn",
        ));
    }
    Ok(())
}

fn wait_for_child(
    child: &mut Child,
    deadline: Option<Instant>,
    cancellation: Option<&CancellationToken>,
) -> io::Result<(ExitStatus, Completion)> {
    #[cfg(unix)]
    {
        wait_until_unix(child, deadline, cancellation)
    }

    #[cfg(not(unix))]
    {
        let Some(deadline) = deadline else {
            return child.wait().map(|status| (status, Completion::Exited));
        };
        wait_until(child, deadline, Duration::from_millis(20), cancellation)
    }
}

#[cfg(not(unix))]
fn wait_until(
    child: &mut Child,
    deadline: Instant,
    poll_interval: Duration,
    cancellation: Option<&CancellationToken>,
) -> io::Result<(ExitStatus, Completion)> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((status, Completion::Exited));
        }
        let now = Instant::now();
        if cancellation.is_some_and(CancellationToken::is_cancelled) {
            let cleanup = terminate_and_reap(child);
            if !cleanup.is_empty() {
                return Err(combine_process_errors(
                    io::Error::new(io::ErrorKind::Interrupted, "cancelled child cleanup failed"),
                    &cleanup,
                ));
            }
            return child.wait().map(|status| (status, Completion::Cancelled));
        }
        if now >= deadline {
            if let Some(status) = child.try_wait().map_err(|error| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("deadline expired and final child-state inspection failed: {error}"),
                )
            })? {
                return Ok((status, Completion::Exited));
            }
            if let Err(kill_error) = kill_process_group(child) {
                if let Some(status) = child.try_wait().map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!(
                            "deadline expired, process-group termination failed ({kill_error}), and final child-state inspection failed: {error}"
                        ),
                    )
                })? {
                    return Ok((status, Completion::Exited));
                }
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("could not terminate timed-out process group: {kill_error}"),
                ));
            }
            return child
                .wait()
                .map(|status| (status, Completion::TimedOut))
                .map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!(
                        "timed-out process group was terminated but could not be reaped: {error}"
                    ),
                    )
                });
        }
        thread::sleep(poll_interval.min(deadline.saturating_duration_since(now)));
    }
}

/// An exit state observed without allowing the kernel to recycle the child PID.
///
/// A separate process group is identified by the child's PID. If that PID is
/// reaped before the process group is terminated, a busy host can reuse it for
/// an unrelated group: the signal then reaches strangers, or the kernel refuses
/// it with EPERM. Unix cleanup must therefore signal the original group while
/// its leader is still waitable.
#[cfg(unix)]
#[derive(Clone)]
enum UnixExitObservation {
    Running,
    ExitedUnreaped,
    ExitedReaped(ExitStatus),
}

#[cfg(unix)]
fn observe_unix_exit(child: &mut Child, nonblocking: bool) -> io::Result<UnixExitObservation> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};

    let mut options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    if nonblocking {
        options |= WaitIdOptions::NOHANG;
    }
    match waitid(WaitId::Pid(Pid::from_child(child)), options) {
        Ok(Some(_)) => Ok(UnixExitObservation::ExitedUnreaped),
        Ok(None) => Ok(UnixExitObservation::Running),
        Err(rustix::io::Errno::CHILD) => child
            .try_wait()?
            .map(UnixExitObservation::ExitedReaped)
            .ok_or_else(|| io::Error::other("child exit state is unavailable after waitid")),
        Err(error) => Err(error.into()),
    }
}

#[cfg(unix)]
fn finish_unix_exit(
    child: &mut Child,
    observation: &UnixExitObservation,
) -> io::Result<ExitStatus> {
    match observation {
        UnixExitObservation::Running => Err(io::Error::other(
            "cannot finalize a Unix process group before its child exits",
        )),
        UnixExitObservation::ExitedUnreaped => {
            // The unreaped leader keeps its PID and process-group identity
            // reserved until all original descendants are terminated.
            sweep_exited_process_group(child)?;
            child.wait()
        }
        UnixExitObservation::ExitedReaped(status) => Ok(*status),
    }
}

#[cfg(unix)]
fn wait_until_unix(
    child: &mut Child,
    deadline: Option<Instant>,
    cancellation: Option<&CancellationToken>,
) -> io::Result<(ExitStatus, Completion)> {
    const POLL_INTERVAL: Duration = Duration::from_millis(20);

    // A controlled call always has a deadline. Calls without one have no
    // cancellation source, so a blocking waitid is both safe and efficient.
    let nonblocking = deadline.is_some() || cancellation.is_some();
    loop {
        let observation = observe_unix_exit(child, nonblocking)?;
        if !matches!(observation, UnixExitObservation::Running) {
            return finish_unix_exit(child, &observation)
                .map(|status| (status, Completion::Exited));
        }

        let now = Instant::now();
        if cancellation.is_some_and(CancellationToken::is_cancelled) {
            let cleanup = terminate_and_reap(child);
            if !cleanup.is_empty() {
                return Err(combine_process_errors(
                    io::Error::new(io::ErrorKind::Interrupted, "cancelled child cleanup failed"),
                    &cleanup,
                ));
            }
            return child.wait().map(|status| (status, Completion::Cancelled));
        }
        if let Some(deadline) = deadline {
            if now >= deadline {
                let observed = observe_unix_exit(child, true)?;
                if !matches!(observed, UnixExitObservation::Running) {
                    return finish_unix_exit(child, &observed)
                        .map(|status| (status, Completion::Exited));
                }
                if let Err(kill_error) = kill_process_group(child) {
                    let observed = observe_unix_exit(child, true)?;
                    if !matches!(observed, UnixExitObservation::Running) {
                        return finish_unix_exit(child, &observed)
                            .map(|status| (status, Completion::Exited));
                    }
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("could not terminate timed-out process group: {kill_error}"),
                    ));
                }
                return child
                    .wait()
                    .map(|status| (status, Completion::TimedOut))
                    .map_err(|error| {
                        io::Error::new(
                            io::ErrorKind::TimedOut,
                            format!(
                                "timed-out process group was terminated but could not be reaped: {error}"
                            ),
                        )
                    });
            }
            thread::sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(now)));
        }
    }
}

#[cfg(unix)]
fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0);
}

#[cfg(not(unix))]
fn configure_process_group(_command: &mut Command) {}

/// Terminates what is left of an exited leader's process group.
///
/// The leader is a zombie at this point, held unreaped so that its PID cannot
/// be recycled. Two refusals are therefore not failures. ESRCH means the group
/// is empty. EPERM is how Darwin and the BSDs answer when the only remaining
/// member is that zombie, which carries no credentials to check against;
/// Linux reports ESRCH for the same state. Neither can mean a stranger's group,
/// because the PID stays pinned until `child.wait()` below releases it.
#[cfg(unix)]
fn sweep_exited_process_group(child: &Child) -> io::Result<()> {
    use rustix::process::{Pid, Signal, kill_process_group};

    match kill_process_group(Pid::from_child(child), Signal::KILL) {
        Ok(()) | Err(rustix::io::Errno::SRCH | rustix::io::Errno::PERM) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(unix)]
fn kill_process_group(child: &Child) -> io::Result<()> {
    use rustix::process::{Pid, Signal, kill_process_group};

    match kill_process_group(Pid::from_child(child), Signal::KILL) {
        Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(unix))]
fn kill_process_group(child: &mut Child) -> io::Result<()> {
    match child.kill() {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::NotFound
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

#[cfg_attr(
    unix,
    allow(
        clippy::needless_pass_by_ref_mut,
        reason = "the cross-platform contract needs mutable Child for Child::kill on non-Unix"
    )
)]
#[cfg(not(unix))]
fn kill_remaining_process_group(child: &mut Child) -> io::Result<()> {
    kill_process_group(child).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("could not terminate remaining child process group: {error}"),
        )
    })
}

fn timed_result(
    tool: String,
    started: Instant,
    status: ExitStatus,
    timed_out: bool,
) -> TimedProcessStatus {
    let elapsed = started.elapsed();
    tracing::debug!(
        tool,
        elapsed_ms = elapsed.as_millis(),
        success = status.success(),
        timed_out,
        "timed child process completed"
    );
    TimedProcessStatus {
        tool,
        elapsed,
        status,
        timed_out,
    }
}

#[cfg(unix)]
fn prepare_capture_pipe(stream: &impl std::os::fd::AsFd) -> io::Result<()> {
    let flags = rustix::fs::fcntl_getfl(stream)?;
    rustix::fs::fcntl_setfl(stream, flags | rustix::fs::OFlags::NONBLOCK)?;
    Ok(())
}

#[cfg(not(unix))]
fn prepare_capture_pipe<T>(_stream: &T) -> io::Result<()> {
    Ok(())
}

/// Pipe workers wait for readiness, not a fixed sleep per buffer. The bounded
/// wait still gives escaped pipes regular opportunities to observe cleanup.
trait PipeReadiness {
    fn wait_for_io(&self, writing: bool) -> io::Result<()>;

    /// A closed writer set leaves only the pipe's finite buffered output.
    fn writers_closed(&self) -> io::Result<bool> {
        Ok(false)
    }
}

#[cfg(unix)]
impl<T: std::os::fd::AsFd> PipeReadiness for T {
    fn wait_for_io(&self, writing: bool) -> io::Result<()> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let flags = if writing {
            PollFlags::OUT
        } else {
            PollFlags::IN
        };
        let mut descriptors = [PollFd::new(self, flags)];
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: 10_000_000,
        };
        match poll(&mut descriptors, Some(&timeout)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn writers_closed(&self) -> io::Result<bool> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let mut descriptors = [PollFd::new(self, PollFlags::IN)];
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        poll(&mut descriptors, Some(&timeout))?;
        Ok(descriptors[0].revents().contains(PollFlags::HUP))
    }
}

#[cfg(not(unix))]
impl<T> PipeReadiness for T {
    fn wait_for_io(&self, _writing: bool) -> io::Result<()> {
        thread::sleep(Duration::from_millis(10));
        Ok(())
    }
}

fn drain_bounded(
    mut stream: impl Read + PipeReadiness,
    limit: usize,
    finished: &AtomicBool,
) -> io::Result<CapturedStream> {
    let head_capacity = limit.div_ceil(2);
    let tail_capacity = limit - head_capacity;
    let mut head = Vec::with_capacity(head_capacity);
    let mut tail = Vec::with_capacity(tail_capacity);
    let mut total_bytes = 0_u64;
    let mut buffer = [0_u8; 8 * 1024];
    let mut finished_at = None;
    loop {
        // Observe EOF before declaring that a pipe is still open. A drain
        // worker may have been descheduled past the cleanup deadline even
        // though every writer has already closed its descriptor.
        let read = match stream.read(&mut buffer) {
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                check_pipe_deadline(finished, &mut finished_at)?;
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                // EAGAIN can precede the final writer close while this
                // worker is descheduled. Recheck HUP before treating that
                // stale observation as a pipe still open past cleanup.
                check_capture_deadline(&stream, finished, &mut finished_at)?;
                stream.wait_for_io(false)?;
                continue;
            }
            Err(error) => return Err(error),
        };
        if read == 0 {
            break;
        }
        check_capture_deadline(&stream, finished, &mut finished_at)?;
        total_bytes = total_bytes
            .checked_add(u64::try_from(read).map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("captured byte count overflowed"))?;
        let mut remaining = &buffer[..read];
        let head_remaining = head_capacity.saturating_sub(head.len());
        let retained_head = head_remaining.min(remaining.len());
        head.extend_from_slice(&remaining[..retained_head]);
        remaining = &remaining[retained_head..];
        if tail_capacity == 0 || remaining.is_empty() {
            continue;
        }
        if remaining.len() >= tail_capacity {
            tail.clear();
            tail.extend_from_slice(&remaining[remaining.len() - tail_capacity..]);
        } else {
            let overflow = tail
                .len()
                .saturating_add(remaining.len())
                .saturating_sub(tail_capacity);
            if overflow != 0 {
                tail.drain(..overflow);
            }
            tail.extend_from_slice(remaining);
        }
    }
    let retained = head
        .len()
        .checked_add(tail.len())
        .ok_or_else(|| io::Error::other("retained byte count overflowed"))?;
    let retained_u64 = u64::try_from(retained).map_err(io::Error::other)?;
    let omitted_bytes = total_bytes.saturating_sub(retained_u64);
    let head_len = head.len();
    head.extend_from_slice(&tail);
    Ok(CapturedStream {
        bytes: head,
        head_len,
        omitted_bytes,
        total_bytes,
    })
}

fn check_pipe_deadline(finished: &AtomicBool, finished_at: &mut Option<Instant>) -> io::Result<()> {
    if finished.load(Ordering::Acquire) {
        let since = *finished_at.get_or_insert_with(Instant::now);
        if since.elapsed() >= Duration::from_secs(1) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "pipe remained open after child cleanup; a descendant may have escaped the process group and require separate cleanup",
            ));
        }
    }
    Ok(())
}

fn check_capture_deadline(
    stream: &impl PipeReadiness,
    finished: &AtomicBool,
    finished_at: &mut Option<Instant>,
) -> io::Result<()> {
    match check_pipe_deadline(finished, finished_at) {
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            // EOF may follow buffered output after a scheduling delay. HUP
            // proves there are no remaining writers; draining that finite
            // buffer cannot turn into an unbounded escaped-writer stream.
            if stream.writers_closed()? {
                Ok(())
            } else {
                Err(error)
            }
        }
        result => result,
    }
}

fn write_complete(
    mut stream: impl Write + PipeReadiness,
    mut input: &[u8],
    finished: &AtomicBool,
) -> io::Result<()> {
    let mut finished_at = None;
    while !input.is_empty() {
        check_pipe_deadline(finished, &mut finished_at)?;
        match stream.write(input) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "child stdin accepted no bytes",
                ));
            }
            Ok(written) => input = &input[written..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                stream.wait_for_io(true)?;
            }
            Err(error) => return Err(error),
        }
    }
    stream.flush()
}

fn join_stream(
    reader: thread::JoinHandle<io::Result<CapturedStream>>,
    label: &str,
) -> io::Result<CapturedStream> {
    reader
        .join()
        .map_err(|_| io::Error::other(format!("{label} reader thread panicked")))?
}

fn join_writer(writer: thread::JoinHandle<io::Result<()>>) -> io::Result<()> {
    writer
        .join()
        .map_err(|_| io::Error::other("stdin writer thread panicked"))?
}

fn join_workers(
    stdout_reader: thread::JoinHandle<io::Result<CapturedStream>>,
    stderr_reader: thread::JoinHandle<io::Result<CapturedStream>>,
    input_writer: Option<thread::JoinHandle<io::Result<()>>>,
    completion: Completion,
) -> io::Result<(CapturedStream, CapturedStream)> {
    let stdout = join_stream(stdout_reader, "stdout");
    let stderr = join_stream(stderr_reader, "stderr");
    let input = input_writer.map_or(Ok(()), join_writer);

    let mut primary = None;
    let mut additional = Vec::new();
    let mut record = |label: &str, error: &io::Error| {
        if primary.is_none() {
            primary = Some(io::Error::new(error.kind(), format!("{label}: {error}")));
        } else {
            additional.push(format!("{label}: {error}"));
        }
    };
    if let Err(error) = &stdout {
        record("drain stdout", error);
    }
    if let Err(error) = &stderr {
        record("drain stderr", error);
    }
    if let Err(error) = &input {
        // Killing a child with unread stdin normally closes the writer's pipe.
        // Retain the timeout/cancellation and captured streams, not a spurious
        // cleanup failure. All other worker failures (including an escaped
        // descendant's open pipe) remain errors; normal exits still require
        // complete input delivery.
        if completion == Completion::Exited
            || !matches!(
                error.kind(),
                io::ErrorKind::BrokenPipe | io::ErrorKind::WriteZero
            )
        {
            record("write stdin", error);
        }
    }
    if let Some(primary) = primary {
        return Err(combine_process_errors(primary, &additional));
    }

    match (stdout, stderr) {
        (Ok(stdout), Ok(stderr)) => Ok((stdout, stderr)),
        _ => Err(io::Error::other(
            "process worker result disappeared after successful joins",
        )),
    }
}

fn abort_after_setup_error(child: &mut Child, message: &str) -> io::Error {
    let cleanup = terminate_and_reap(child);
    let primary = io::Error::other(message);
    combine_process_errors(primary, &cleanup)
}

fn terminate_and_reap(child: &mut Child) -> Vec<String> {
    let mut cleanup = Vec::new();
    if let Err(error) = kill_process_group(child) {
        cleanup.push(format!("terminate child process group: {error}"));
        match child.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) => cleanup.push(
                "child could not be terminated and remains unreaped; manual process cleanup may be required"
                    .to_owned(),
            ),
            Err(error) => cleanup.push(format!("inspect child after failed termination: {error}")),
        }
        return cleanup;
    }
    if let Err(error) = child.wait() {
        cleanup.push(format!("reap terminated child: {error}"));
    }
    cleanup
}

fn combine_process_errors(primary: io::Error, cleanup: &[String]) -> io::Error {
    if cleanup.is_empty() {
        primary
    } else {
        io::Error::new(
            primary.kind(),
            format!("{primary}; cleanup also failed: {}", cleanup.join("; ")),
        )
    }
}

/// Render captured output with explicit per-stream labels and omission markers.
#[must_use]
pub fn bounded_output_detail(stdout: &CapturedStream, stderr: &CapturedStream) -> String {
    fn part(stream: &CapturedStream, label: &str) -> String {
        let text = stream.rendered_lossy().trim().to_owned();
        if text.is_empty() {
            String::new()
        } else {
            format!("{label}:\n{text}")
        }
    }

    let stdout = part(stdout, "stdout");
    let stderr = part(stderr, "stderr");
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout,
        (true, false) => stderr,
        (false, false) => format!("{stdout}\n{stderr}"),
    }
}

/// Return the terminating Unix signal, when the platform exposes one.
#[must_use]
#[cfg(unix)]
pub fn exit_signal(status: ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

/// Non-Unix platforms do not expose a Unix terminating signal.
#[must_use]
#[cfg(not(unix))]
pub const fn exit_signal(_status: ExitStatus) -> Option<i32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    static DELAYED_PIPE_OUTPUT: [u8; 3 * 8192] = [b'x'; 3 * 8192];

    #[cfg(unix)]
    struct DelayedPipeReader {
        eof_after_wait: bool,
        waited: bool,
        buffered: &'static [u8],
    }

    #[cfg(unix)]
    impl Read for DelayedPipeReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.waited && !self.buffered.is_empty() {
                let read = buffer.len().min(self.buffered.len());
                buffer[..read].copy_from_slice(&self.buffered[..read]);
                self.buffered = &self.buffered[read..];
                Ok(read)
            } else if self.waited && self.eof_after_wait {
                Ok(0)
            } else {
                self.waited = true;
                Err(io::ErrorKind::WouldBlock.into())
            }
        }
    }

    #[cfg(unix)]
    impl PipeReadiness for DelayedPipeReader {
        fn wait_for_io(&self, _writing: bool) -> io::Result<()> {
            // Model a descheduled drain worker without spawning descendants.
            thread::sleep(Duration::from_millis(1100));
            Ok(())
        }

        fn writers_closed(&self) -> io::Result<bool> {
            Ok(self.waited && self.eof_after_wait)
        }
    }

    #[cfg(unix)]
    #[test]
    fn completed_pipe_eof_wins_over_a_delayed_drain_deadline() {
        let finished = AtomicBool::new(true);
        let reader = DelayedPipeReader {
            eof_after_wait: true,
            waited: false,
            buffered: &[],
        };
        let captured = drain_bounded(reader, 1024, &finished).expect("closed pipe is EOF");
        assert_eq!(captured.total_bytes(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn delayed_drain_still_rejects_an_open_pipe_after_cleanup() {
        let finished = AtomicBool::new(true);
        let reader = DelayedPipeReader {
            eof_after_wait: false,
            waited: false,
            buffered: &[],
        };
        let error = drain_bounded(reader, 1024, &finished).expect_err("live pipe stays bounded");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[cfg(unix)]
    struct StaleWouldBlockReader {
        reads: usize,
        closed: bool,
    }

    #[cfg(unix)]
    impl Read for StaleWouldBlockReader {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            self.reads += 1;
            if self.closed && self.reads >= 3 {
                Ok(0)
            } else {
                Err(io::ErrorKind::WouldBlock.into())
            }
        }
    }

    #[cfg(unix)]
    impl PipeReadiness for StaleWouldBlockReader {
        fn wait_for_io(&self, _writing: bool) -> io::Result<()> {
            if self.reads == 1 {
                // The worker resumes beyond the cleanup bound. Its second
                // EAGAIN observation precedes a final writer close, so HUP
                // must be checked before declaring that writer still alive.
                thread::sleep(Duration::from_millis(1100));
            }
            Ok(())
        }

        fn writers_closed(&self) -> io::Result<bool> {
            Ok(self.closed && self.reads >= 2)
        }
    }

    #[cfg(unix)]
    #[test]
    fn stale_would_block_rechecks_writer_hangup_before_cleanup_timeout() {
        let reader = StaleWouldBlockReader {
            reads: 0,
            closed: true,
        };
        let captured = drain_bounded(reader, 1024, &AtomicBool::new(true))
            .expect("a stale EAGAIN must not turn a closed writer set into a timeout");
        assert_eq!(captured.total_bytes(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn stale_would_block_keeps_live_writer_cleanup_bounded() {
        let reader = StaleWouldBlockReader {
            reads: 0,
            closed: false,
        };
        let error = drain_bounded(reader, 1024, &AtomicBool::new(true))
            .expect_err("a live writer must still time out");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[cfg(unix)]
    #[test]
    fn delayed_closed_pipe_drains_buffered_output_before_eof() {
        let finished = AtomicBool::new(true);
        let reader = DelayedPipeReader {
            eof_after_wait: true,
            waited: false,
            buffered: &DELAYED_PIPE_OUTPUT,
        };
        let captured = drain_bounded(reader, 1024, &finished).expect("closed buffer reaches EOF");
        assert_eq!(captured.total_bytes(), 3 * 8192);
        assert_eq!(captured.bytes.len(), 1024);
        assert_eq!(captured.omitted_bytes(), 3 * 8192 - 1024);
    }

    #[cfg(unix)]
    #[test]
    fn delayed_open_pipe_with_readable_output_still_times_out() {
        let finished = AtomicBool::new(true);
        let reader = DelayedPipeReader {
            eof_after_wait: false,
            waited: false,
            buffered: &DELAYED_PIPE_OUTPUT,
        };
        let error = drain_bounded(reader, 1024, &finished).expect_err("live output stays bounded");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[cfg(unix)]
    #[test]
    fn native_pipe_hangup_distinguishes_closed_buffer_from_live_writer() {
        let mut child = Command::new("sh")
            .args(["-c", "printf BUFFER; read value"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn pipe fixture");
        let mut stdout = child.stdout.take().expect("fixture stdout");
        prepare_capture_pipe(&stdout).expect("nonblocking fixture pipe");
        let live = stdout.writers_closed();
        drop(child.stdin.take());
        child.wait().expect("reap fixture");
        let closed = stdout.writers_closed();
        let mut buffered = Vec::new();
        stdout
            .read_to_end(&mut buffered)
            .expect("drain closed pipe");
        assert!(!live.expect("observe live writer"));
        assert!(closed.expect("observe closed writer"));
        assert_eq!(buffered, b"BUFFER");
    }

    #[cfg(unix)]
    #[test]
    fn capture_keeps_a_bounded_head_and_tail_while_draining_both_streams() {
        let observed = run_output_with_limit(
            Command::new("sh").args([
                "-c",
                "printf HEAD; yes x | head -c 131072; printf TAIL; printf ERROR >&2; exit 7",
            ]),
            1024,
        )
        .expect("run fixture");
        assert_eq!(observed.tool, "sh");
        assert_eq!(observed.status.code(), Some(7));
        assert_eq!(observed.stdout.total_bytes(), 131_080);
        assert!(observed.stdout.is_truncated());
        assert!(observed.stdout.omitted_bytes() > 100_000);
        let rendered = bounded_output_detail(&observed.stdout, &observed.stderr);
        assert!(rendered.contains("HEAD"));
        assert!(rendered.contains("TAIL"));
        assert!(rendered.contains("bytes omitted by aros"));
        assert!(rendered.contains("ERROR"));
    }

    #[cfg(unix)]
    #[test]
    fn exact_input_and_output_are_delivered_without_deadlock() {
        let input = vec![b'a'; 256 * 1024];
        let observed =
            run_output_with_input(Command::new("sh").args(["-c", "cat"]), &input, input.len())
                .expect("run fixture");
        assert!(observed.status.success());
        assert_eq!(observed.stdout.exact_bytes(), Some(input.as_slice()));
        assert_eq!(observed.stderr.exact_bytes(), Some([].as_slice()));
    }

    #[cfg(unix)]
    #[test]
    fn timeout_terminates_and_reaps_the_child() {
        let observed = run_status_with_timeout(
            Command::new("sh").args(["-c", "sleep 10"]),
            Duration::from_millis(30),
        )
        .expect("run fixture");
        assert!(observed.timed_out);
        assert!(!observed.status.success());
        assert!(observed.elapsed < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn captured_command_cleans_up_descendants_that_keep_pipes_open() {
        let started = Instant::now();
        let observed = run_output_with_limit(
            Command::new("sh").args(["-c", "sleep 10 & printf done"]),
            1024,
        )
        .expect("run fixture");
        assert!(observed.status.success());
        assert_eq!(observed.stdout.exact_bytes(), Some(b"done".as_slice()));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn zero_capture_limit_is_rejected_before_spawn() {
        let error = run_output_with_limit(&mut Command::new("definitely-not-a-command"), 0)
            .expect_err("zero limit must fail first");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    /// Regression guard for the cleanup race behind issue #183.
    ///
    /// Cleanup used to reap the child and only then signal its process group,
    /// which is identified by the child's own PID. Once reaped that PID is
    /// free, so a host that recycles it inside the window makes the kernel
    /// answer the signal with EPERM; the run then failed with "permission
    /// denied", surfacing on the toolchain frontend as a spurious AX0201.
    ///
    /// The invariant that closes the window is asserted directly instead of by
    /// trying to lose the race on purpose: the leader must still be waitable
    /// when its group is swept. A probabilistic reproduction was deliberately
    /// left out, because it passed against the unfixed code and would have
    /// claimed a protection it does not give.
    #[cfg(unix)]
    #[test]
    fn an_exited_leader_is_observed_before_it_is_reaped() {
        let mut command = Command::new("sh");
        configure_process_group(&mut command);
        let mut child = command
            .args(["-c", "exit 0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn fixture");
        let observation = loop {
            let observation = observe_unix_exit(&mut child, true).expect("observe child");
            if !matches!(observation, UnixExitObservation::Running) {
                break observation;
            }
            thread::sleep(Duration::from_millis(5));
        };
        assert!(
            matches!(observation, UnixExitObservation::ExitedUnreaped),
            "the leader must stay waitable so its PID cannot be recycled before the sweep"
        );
        let status = finish_unix_exit(&mut child, &observation).expect("sweep and reap");
        assert!(status.success());
    }

    /// The same ordering must hold when the child leaves a descendant behind,
    /// which is the case the group sweep exists for.
    #[cfg(unix)]
    #[test]
    fn concurrent_children_with_descendants_are_swept_without_error() {
        let mut workers = Vec::new();
        for _ in 0..4 {
            workers.push(thread::spawn(|| {
                for _ in 0..4 {
                    let observed = run_output_with_limit(
                        Command::new("sh").args(["-c", "sleep 10 & printf done"]),
                        1024,
                    )
                    .expect("descendant fixture must not fail cleanup");
                    assert!(observed.status.success());
                    assert_eq!(observed.stdout.exact_bytes(), Some(b"done".as_slice()));
                }
            }));
        }
        for worker in workers {
            worker.join().expect("worker thread");
        }
    }

    #[cfg(unix)]
    #[test]
    fn already_observed_exit_wins_over_late_cancellation() {
        let mut command = Command::new("sh");
        configure_process_group(&mut command);
        let mut child = command.args(["-c", "exit 7"]).spawn().unwrap();
        child.wait().unwrap();
        let token = CancellationToken::default();
        token.cancel();
        let (status, completion) =
            wait_for_child(&mut child, Some(Instant::now()), Some(&token)).unwrap();
        assert_eq!(status.code(), Some(7));
        assert!(completion == Completion::Exited);
    }
}
