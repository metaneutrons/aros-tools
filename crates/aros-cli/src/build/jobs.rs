//! One job budget for a build and for the builds that it starts.
//!
//! `aros build` offers the tokens of a GNU Make jobserver. Ninja 1.13 and GNU
//! Make 4.4 take a token for every command beyond their first, so the outer
//! build and all nested ones together stay within the budget. An older Ninja
//! cannot take part. It gets the budget as its own limit, and the engine runs
//! nested builds one at a time.

use miette::{IntoDiagnostic, Result, WrapErr};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const CMAKE_LEVEL: &str = "CMAKE_BUILD_PARALLEL_LEVEL";
/// Read by `NestedJobs.cmake`.
const JOBS: &str = "AROS_BUILD_JOBS";
const JOBSERVER: &str = "AROS_BUILD_JOBSERVER";
/// The tokens have to fit into the buffer of a named pipe.
const MAX_JOBS: usize = 4096;
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// The calling make already limits everything that it starts.
    Inherited {
        jobs: usize,
        fifo: PathBuf,
    },
    Own(usize),
}

#[derive(Debug)]
struct Pool {
    /// Keeps the tokens alive. A named pipe is empty once nobody has it open.
    #[cfg_attr(not(test), allow(dead_code, reason = "held open, not used"))]
    tokens: File,
    _directory: tempfile::TempDir,
}

#[derive(Debug)]
pub(super) struct JobBudget {
    jobs: usize,
    fifo: Option<PathBuf>,
    _pool: Option<Pool>,
}

impl JobBudget {
    /// Select the budget for the configured tree in `build_dir`.
    pub(super) fn open(explicit: Option<usize>, build_dir: &Path) -> Result<Self> {
        let level = std::env::var_os("CMAKE_BUILD_PARALLEL_LEVEL");
        let request = select(
            explicit,
            level.as_deref(),
            std::env::var_os("MAKEFLAGS").as_deref(),
            std::thread::available_parallelism().map_or(1, usize::from),
        )?;
        if let (Some(jobs), Some(level)) = (explicit, level.as_deref())
            && !level.is_empty()
            && level != OsStr::new(&jobs.to_string())
        {
            aros_common::outputln!(
                "⚠️  --jobs {jobs} limits the complete build, {CMAKE_LEVEL}={} is ignored",
                level.display()
            );
        }
        let budget = Self::create(request, build_dir)?;
        if budget.fifo.is_some() {
            aros_common::outputln!("⚙️  Jobs: {} for all builds together", budget.jobs);
        } else {
            aros_common::outputln!(
                "⚙️  Jobs: {} for each build; a common limit needs Ninja 1.13 or newer",
                budget.jobs
            );
        }
        Ok(budget)
    }

    fn create(request: Request, build_dir: &Path) -> Result<Self> {
        let shared = ninja_shares_jobs(build_dir);
        Ok(match request {
            Request::Inherited { jobs, fifo } if shared => Self {
                jobs,
                fifo: Some(fifo),
                _pool: None,
            },
            Request::Inherited { jobs, .. } | Request::Own(jobs) => {
                let pool = if shared { create_pool(jobs)? } else { None };
                let (fifo, pool) = pool.unzip();
                Self {
                    jobs,
                    fifo,
                    _pool: pool,
                }
            }
        })
    }

    /// Hand the budget to `cmake --build`.
    pub(super) fn apply_to(&self, build: &mut Command) {
        build.env(JOBS, self.jobs.to_string());
        if let Some(fifo) = &self.fifo {
            // An explicit job count would take Ninja out of the jobserver.
            build
                .env_remove(CMAKE_LEVEL)
                .env(JOBSERVER, fifo)
                .env("MAKEFLAGS", make_flags(self.jobs, fifo));
        } else {
            build
                .env_remove(JOBSERVER)
                .env_remove("MAKEFLAGS")
                .env(CMAKE_LEVEL, self.jobs.to_string())
                .args(["-j", &self.jobs.to_string()]);
        }
    }
}

fn make_flags(jobs: usize, fifo: &Path) -> String {
    format!(" -j{jobs} --jobserver-auth=fifo:{}", fifo.display())
}

fn select(
    explicit: Option<usize>,
    level: Option<&OsStr>,
    make_flags: Option<&OsStr>,
    processors: usize,
) -> Result<Request> {
    if let Some(jobs) = explicit {
        return Ok(Request::Own(jobs));
    }
    if let Some(level) = level.filter(|level| !level.is_empty()) {
        let jobs = level
            .to_str()
            .and_then(|level| level.parse::<usize>().ok())
            .filter(|jobs| *jobs > 0)
            .ok_or_else(|| {
                miette::miette!(
                    "{CMAKE_LEVEL} must be a positive number, not '{}'",
                    level.display()
                )
            })?;
        return Ok(Request::Own(jobs));
    }
    let words = make_flags
        .and_then(OsStr::to_str)
        .into_iter()
        .flat_map(str::split_ascii_whitespace)
        .collect::<Vec<_>>();
    let last = |prefix: &str| {
        words
            .iter()
            .rev()
            .find_map(|word| word.strip_prefix(prefix))
    };
    if let Some(fifo) = last("--jobserver-auth=fifo:") {
        return Ok(Request::Inherited {
            jobs: last("-j")
                .and_then(|jobs| jobs.parse().ok())
                .filter(|jobs| *jobs > 0)
                .unwrap_or(processors),
            fifo: fifo.into(),
        });
    }
    Ok(Request::Own(processors))
}

/// Whether the Ninja of the configured tree can use a named-pipe jobserver.
fn ninja_shares_jobs(build_dir: &Path) -> bool {
    let program = std::fs::read_to_string(build_dir.join("CMakeCache.txt"))
        .ok()
        .and_then(|cache| {
            cache.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                name.starts_with("CMAKE_MAKE_PROGRAM:")
                    .then(|| value.to_owned())
            })
        });
    program
        .and_then(|program| {
            crate::observability::capture_stdout_with_timeout(
                Command::new(program).arg("--version"),
                "Ninja version check",
                PROBE_TIMEOUT,
            )
            .ok()
        })
        .is_some_and(|version| version_shares_jobs(&version))
}

fn version_shares_jobs(version: &str) -> bool {
    let mut parts = version.trim().split('.').map(str::parse::<u64>);
    match (parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => (major, minor) >= (1, 13),
        _ => false,
    }
}

/// Create the named pipe with a token for every job but the first, which the
/// outer build owns. MAKEFLAGS cannot quote, so the path must be plain.
fn create_pool(jobs: usize) -> Result<Option<(PathBuf, Pool)>> {
    let Some(parent) = [std::env::temp_dir(), "/tmp".into()]
        .into_iter()
        .find(|path| is_plain(path) && path.is_dir())
    else {
        return Ok(None);
    };
    let directory = tempfile::Builder::new()
        .prefix("aros-jobs-")
        .tempdir_in(parent)
        .into_diagnostic()
        .wrap_err("cannot create the directory of the job budget")?;
    let fifo = directory.path().join("tokens");
    crate::observability::capture_stdout_with_timeout(
        Command::new("mkfifo").args(["-m", "600"]).arg(&fifo),
        "creation of the named pipe for the job budget",
        PROBE_TIMEOUT,
    )?;
    let mut tokens = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&fifo)
        .into_diagnostic()
        .wrap_err("cannot open the job budget")?;
    tokens
        .write_all(&vec![b'+'; jobs.min(MAX_JOBS) - 1])
        .into_diagnostic()
        .wrap_err("cannot fill the job budget")?;
    Ok(Some((
        fifo,
        Pool {
            tokens,
            _directory: directory,
        },
    )))
}

fn is_plain(path: &Path) -> bool {
    path.to_str().is_some_and(|path| {
        path.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/._-+".contains(&byte))
    })
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
