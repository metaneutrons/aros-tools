//! Shared collection engine for direct links and compiler-driver aliases.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use anyhow::{bail, Context, Result};
use aros_common::elf::{Binding, Home, Object};
use aros_common::{Diagnostic, DiagnosticCode, DiagnosticContext, DiagnosticStage};

use crate::observability::{failure, CollectorFailure, CollectorResult, LogLevel, Logger};
use crate::{extra, libreq, sets};

#[cfg(test)]
mod driver_output_tests;
mod driver_tools;
#[cfg(test)]
mod engine_tests;

use driver_tools::{resolve_driver_tools, run_tool, validate_emulation, TOOL_MANIFEST_NAME};

const DRIVER_NAMES: &[&str] = &["collect-aros", "collect-aros32"];
const RESPONSE_DEPTH_LIMIT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkMode {
    Final,
    Incremental,
    CollectRelocatable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frontend {
    Direct,
    KernelObject,
    Driver,
}

impl Frontend {
    const fn is_driver(self) -> bool {
        matches!(self, Self::Driver)
    }

    const fn skips_empty_second_pass(self) -> bool {
        matches!(self, Self::Direct)
    }
}

#[derive(Debug)]
struct EngineRequest {
    name: String,
    linker: PathBuf,
    strip: Option<PathBuf>,
    driver_tool_names: Option<driver_tools::DriverToolNames>,
    emulation: Option<String>,
    args: Vec<OsString>,
    output: PathBuf,
    sysroot: Option<PathBuf>,
    mode: LinkMode,
    strip_output: bool,
    ignore_undefined: bool,
    /// Report remaining undefined symbols as a warning instead of failing.
    undefined_warn_only: bool,
    report: Option<PathBuf>,
    keep_script: Option<PathBuf>,
    frontend: Frontend,
}

#[derive(Debug)]
struct UserEmulation {
    start: usize,
    end: usize,
    value: String,
}

#[must_use]
pub fn is_driver_invocation(argument_zero: Option<&OsStr>) -> bool {
    argument_zero
        .and_then(|argument| Path::new(argument).file_stem())
        .and_then(OsStr::to_str)
        .is_some_and(is_driver_name)
}

fn is_driver_name(name: &str) -> bool {
    DRIVER_NAMES.contains(&name) || name.ends_with("-collect-aros")
}

fn is_legacy_driver_name(name: &str) -> bool {
    DRIVER_NAMES.contains(&name)
}

pub fn run_entry(
    arguments: impl IntoIterator<Item = OsString>,
    logger: &Logger,
    diagnostics: &mut Vec<Diagnostic>,
) -> CollectorResult<()> {
    let mut arguments = arguments.into_iter();
    let argument_zero = arguments.next().ok_or_else(|| {
        failure(
            DiagnosticCode::CollectorInvocation,
            DiagnosticStage::Invocation,
            "missing collector program name",
            DiagnosticContext::default(),
        )
    })?;
    let name = Path::new(&argument_zero)
        .file_stem()
        .and_then(OsStr::to_str)
        .ok_or_else(|| {
            failure(
                DiagnosticCode::CollectorInvocation,
                DiagnosticStage::Invocation,
                "collector program name is not valid UTF-8",
                DiagnosticContext::default(),
            )
        })?
        .to_owned();
    let raw: Vec<OsString> = arguments.collect();
    // Alone, these describe the collector. Inside a linker command line
    // they are a query for the linker, which is answered further down.
    if raw.len() == 1 && (raw[0] == "--help" || raw[0] == "-help") {
        aros_common::outputln!(
            "{name}: AROS linker collector\n\
             usage: {name} [collector observability options] \
             [linker arguments including --sysroot=DIR and -o FILE]\n\
             configured GNU drivers default to a.out when -o is omitted\n\
             observability:\n  \
             --diagnostic-format human|json\n  \
             --log-level off|error|warn|info|debug|trace\n  \
             --log-format human|jsonl\n  \
             --log-file PATH\n\
             environment: AROS_COLLECT_DIAGNOSTIC_FORMAT, AROS_COLLECT_LOG_LEVEL, \
             AROS_COLLECT_LOG_FORMAT, AROS_COLLECT_LOG_FILE\n\
             logging is off by default and writes only to the selected local file"
        );
        return Ok(());
    }
    if raw.len() == 1 && raw[0] == "--version" {
        aros_common::outputln!("{name} {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let executable = std::env::current_exe().map_err(|error| {
        failure(
            DiagnosticCode::CollectorToolResolution,
            DiagnosticStage::ToolResolution,
            format!("cannot locate the running collector: {error}"),
            DiagnosticContext::default(),
        )
    })?;
    let executable = fs::canonicalize(&executable).map_err(|error| {
        failure(
            DiagnosticCode::CollectorToolResolution,
            DiagnosticStage::ToolResolution,
            format!("cannot resolve the running collector executable: {error}"),
            DiagnosticContext::default(),
        )
    })?;
    let bin = executable.parent().ok_or_else(|| {
        failure(
            DiagnosticCode::CollectorToolResolution,
            DiagnosticStage::ToolResolution,
            "the collector executable has no parent directory",
            DiagnosticContext::default(),
        )
    })?;
    let invocation_filename = executable
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| {
            failure(
                DiagnosticCode::CollectorToolResolution,
                DiagnosticStage::ToolResolution,
                "the collector executable filename is not valid UTF-8",
                DiagnosticContext::default(),
            )
        })?;
    let invocation_stem = executable
        .file_stem()
        .and_then(OsStr::to_str)
        .ok_or_else(|| {
            failure(
                DiagnosticCode::CollectorToolResolution,
                DiagnosticStage::ToolResolution,
                "the collector executable name is not valid UTF-8",
                DiagnosticContext::default(),
            )
        })?;
    if raw.is_empty()
        && is_legacy_driver_name(&name)
        && (is_legacy_driver_name(invocation_stem) || invocation_stem == "aros-collect")
        && matches!(
            fs::symlink_metadata(bin.join(TOOL_MANIFEST_NAME)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound
        )
    {
        return Err(failure(
            DiagnosticCode::CollectorInvocation,
            DiagnosticStage::Invocation,
            "no linker command line was given",
            DiagnosticContext::default(),
        ));
    }
    let tools = resolve_driver_tools(bin, invocation_filename, invocation_stem, &name).map_err(
        |error| {
            failure(
                DiagnosticCode::CollectorToolResolution,
                DiagnosticStage::ToolResolution,
                format!("{error:#}"),
                DiagnosticContext {
                    tool: Some(bin.join(TOOL_MANIFEST_NAME).display().to_string()),
                    ..DiagnosticContext::default()
                },
            )
        },
    )?;
    let args = expand_response_files(&raw, 0).map_err(|error| {
        failure(
            DiagnosticCode::CollectorResponseFile,
            DiagnosticStage::ResponseExpansion,
            format!("{error:#}"),
            DiagnosticContext::default(),
        )
    })?;
    // --version and --help make ld report and exit without linking, so the
    // first pass would leave no relocatable object for the next one to read.
    // Build systems probe the linker this way (`cc -Wl,--version`) and look
    // at the banner, so hand the command line to ld once. -V is not one of
    // them: ld prints its version and links.
    if args
        .iter()
        .any(|argument| argument == "--version" || argument == "--help")
    {
        let status =
            run_tool(&tools.linker, Some(tools.names.linker.as_str()), &args).map_err(|error| {
                failure(
                    DiagnosticCode::CollectorFirstLink,
                    DiagnosticStage::FirstLink,
                    format!("{error:#}"),
                    DiagnosticContext::default(),
                )
            })?;
        if !status.success() {
            return Err(process_failure(
                DiagnosticCode::CollectorFirstLink,
                DiagnosticStage::FirstLink,
                "the linker query failed",
                status,
                DiagnosticContext::default(),
            ));
        }
        return Ok(());
    }
    let mut request = parse_configured(
        name,
        tools.linker,
        tools.strip,
        tools.emulation,
        tools.driver_emulation.as_deref(),
        tools.default_output.as_deref(),
        args,
    )
    .map_err(|error| {
        failure(
            DiagnosticCode::CollectorInvocation,
            DiagnosticStage::Invocation,
            format!("{error:#}"),
            DiagnosticContext::default(),
        )
    })?;
    request.driver_tool_names = Some(tools.names);
    validate_sysroot(&request).map_err(|error| {
        failure(
            DiagnosticCode::CollectorSysroot,
            DiagnosticStage::SysrootValidation,
            format!("{error:#}"),
            request_context(&request),
        )
    })?;
    run(&request, logger, diagnostics)
}

pub struct DirectLink {
    pub linker: PathBuf,
    pub args: Vec<OsString>,
    pub output: PathBuf,
    pub report: Option<PathBuf>,
    pub keep_script: Option<PathBuf>,
    pub kobj: bool,
    /// A finished program or module: audit its undefined symbols, as the
    /// reference collect-aros does after every final link.
    pub undefined_symbols: Option<UndefinedSymbols>,
}

/// What a direct link does with a strong undefined symbol in its output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndefinedSymbols {
    /// Fail and publish nothing (the strict build profile).
    Error,
    /// Report a warning and publish (the relaxed build profile).
    Warn,
}

pub fn run_direct(
    link: DirectLink,
    logger: &Logger,
    diagnostics: &mut Vec<Diagnostic>,
) -> CollectorResult<()> {
    let DirectLink {
        linker,
        args,
        output,
        report,
        keep_script,
        kobj,
        undefined_symbols,
    } = link;
    let request = EngineRequest {
        name: "aros-collect".into(),
        linker,
        strip: None,
        driver_tool_names: None,
        emulation: None,
        args,
        output,
        sysroot: None,
        mode: LinkMode::CollectRelocatable,
        strip_output: false,
        ignore_undefined: kobj || undefined_symbols.is_none(),
        undefined_warn_only: undefined_symbols == Some(UndefinedSymbols::Warn),
        report,
        keep_script,
        frontend: if kobj {
            Frontend::KernelObject
        } else {
            Frontend::Direct
        },
    };
    run(&request, logger, diagnostics)
}

#[cfg(test)]
fn parse(
    name: String,
    linker: PathBuf,
    strip: PathBuf,
    emulation: Option<String>,
    args: Vec<OsString>,
) -> Result<EngineRequest> {
    parse_configured(name, linker, strip, emulation, None, None, args)
}

fn parse_configured(
    name: String,
    linker: PathBuf,
    strip: PathBuf,
    emulation: Option<String>,
    driver_emulation: Option<&str>,
    default_output: Option<&Path>,
    mut args: Vec<OsString>,
) -> Result<EngineRequest> {
    if let Some(emulation) = &emulation {
        validate_emulation(emulation)?;
        if let Some(driver_emulation) = driver_emulation {
            validate_emulation(driver_emulation)?;
        }
        let found = collect_user_emulations(&args)?;
        if found.iter().any(|selection| {
            selection.value != *emulation
                && driver_emulation.is_none_or(|driver| selection.value != driver)
        }) {
            bail!(
                "conflicting emulation: linker command line selects a value outside the configured linker and driver values"
            );
        }
        let mut normalized = Vec::with_capacity(args.len() + 2);
        let mut selections = found.into_iter().peekable();
        let mut index = 0;
        while index < args.len() {
            if selections
                .peek()
                .is_some_and(|selection| selection.start == index)
            {
                index = selections.next().expect("peeked selection").end;
            } else {
                normalized.push(args[index].clone());
                index += 1;
            }
        }
        normalized.splice(0..0, [OsString::from("-m"), OsString::from(emulation)]);
        args = normalized;
    } else if driver_emulation.is_some() {
        bail!("driver_emulation requires a configured linker emulation");
    }
    let mut output = None;
    let mut sysroot = None;
    let mut mode = LinkMode::Final;
    let mut strip_output = false;
    let mut ignore_undefined = false;
    let mut index = 0;
    while index < args.len() {
        let text = args[index].to_string_lossy();
        if text == "--" {
            break;
        }
        if text == "-o" || text == "--output" {
            if output.is_some() {
                bail!("linker command line specifies output more than once");
            }
            let value = args
                .get(index + 1)
                .with_context(|| format!("linker command line ends after {text}"))?;
            if value.is_empty() {
                bail!("{text} must not be empty");
            }
            output = Some(PathBuf::from(value));
            index += 2;
            continue;
        }
        if let Some(value) = text
            .strip_prefix("--output=")
            .or_else(|| text.strip_prefix("-o").filter(|value| !value.is_empty()))
        {
            if output.is_some() {
                bail!("linker command line specifies output more than once");
            }
            if value.is_empty() {
                bail!("--output must not be empty");
            }
            output = Some(PathBuf::from(value));
        } else if text == "--sysroot" {
            sysroot = Some(PathBuf::from(
                args.get(index + 1)
                    .context("linker command line ends after --sysroot")?,
            ));
            index += 2;
            continue;
        } else if let Some(value) = text.strip_prefix("--sysroot=") {
            if value.is_empty() {
                bail!("--sysroot must not be empty");
            }
            sysroot = Some(PathBuf::from(value));
        } else if text == "-r" || text == "-i" {
            mode = LinkMode::Incremental;
        } else if text == "-Ur" {
            mode = LinkMode::CollectRelocatable;
            args[index] = OsString::from("-r");
        } else if text == "-ius" {
            ignore_undefined = true;
            args[index] = OsString::from("-r");
        } else if text == "-s" {
            strip_output = true;
            args[index] = OsString::from("-r");
        } else if text.starts_with("--ld-path") || text.starts_with("-Wl,--ld-path") {
            bail!(
                "the collector does not permit a linker override; it requires its configured sibling linker"
            );
        } else if text == "-m" || text == "--emulation" {
            // Configured emulation selections have already been normalized at
            // the start of the argument list. Unconfigured legacy invocations
            // still pass their user's selection through to the linker.
            args.get(index + 1)
                .with_context(|| format!("linker command line ends after {text}"))?;
            index += 2;
            continue;
        } else if text.starts_with("--emulation=") {
            // See the separated spelling above; this option has no collector
            // interpretation beyond emulation validation.
        } else if takes_separate_value(&text) {
            args.get(index + 1)
                .with_context(|| format!("linker command line ends after {text}"))?;
            index += 2;
            continue;
        }
        index += 1;
    }

    let output = if let Some(output) = output {
        output
    } else {
        let output = default_output.context("linker command line has no -o FILE")?;
        // Normalize GNU ld's standard default before the operand boundary.
        // Every pass must still use an explicit adjacent staging path.
        args.splice(
            index..index,
            [OsString::from("-o"), output.as_os_str().to_owned()],
        );
        output.to_path_buf()
    };
    Ok(EngineRequest {
        name,
        linker,
        strip: Some(strip),
        driver_tool_names: None,
        emulation,
        args,
        output,
        sysroot,
        mode,
        strip_output,
        ignore_undefined,
        undefined_warn_only: false,
        report: None,
        keep_script: None,
        frontend: Frontend::Driver,
    })
}

fn collect_user_emulations(args: &[OsString]) -> Result<Vec<UserEmulation>> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let text = args[index].to_string_lossy();
        if text == "--" {
            break;
        }
        if takes_separate_value(&text) {
            if index + 1 >= args.len() {
                bail!("linker command line ends after value-taking option '{text}'");
            }
            index += 2;
            continue;
        }
        if has_attached_value(&text) {
            index += 1;
            continue;
        }
        if text == "-m" || text == "--emulation" {
            let value = args
                .get(index + 1)
                .context("linker command line ends after an emulation option")?
                .to_str()
                .context("linker emulation is not valid UTF-8")?;
            validate_emulation(value)?;
            found.push(UserEmulation {
                start: index,
                end: index + 2,
                value: value.to_owned(),
            });
            index += 2;
            continue;
        }
        if let Some(value) = text.strip_prefix("--emulation=") {
            validate_emulation(value)?;
            found.push(UserEmulation {
                start: index,
                end: index + 1,
                value: value.to_owned(),
            });
        } else if text.starts_with("--emu") {
            bail!("unsupported abbreviated or malformed linker emulation option '{text}'");
        } else if let Some(value) = text.strip_prefix("-m") {
            validate_emulation(value)
                .with_context(|| format!("malformed attached linker emulation option '{text}'"))?;
            found.push(UserEmulation {
                start: index,
                end: index + 1,
                value: value.to_owned(),
            });
        } else if text.starts_with('-')
            && !is_known_flag(&text)
            && args.get(index + 1).is_some_and(|next| {
                next.to_string_lossy().starts_with("-m")
                    || next.to_string_lossy().starts_with("--emu")
            })
        {
            bail!(
                "ambiguous linker option '{text}' precedes a possible emulation operand; refusing to normalize it"
            );
        }
        index += 1;
    }
    Ok(found)
}

fn takes_separate_value(option: &str) -> bool {
    matches!(
        option,
        "-a" | "-A"
            | "--architecture"
            | "-b"
            | "--format"
            | "-c"
            | "--mri-script"
            | "--dependency-file"
            | "-e"
            | "--entry"
            | "-f"
            | "--auxiliary"
            | "-F"
            | "--filter"
            | "-G"
            | "--gpsize"
            | "-h"
            | "-soname"
            | "-I"
            | "--dynamic-linker"
            | "-l"
            | "--library"
            | "-L"
            | "--library-path"
            | "--sysroot"
            | "-o"
            | "--output"
            | "-O"
            | "-plugin"
            | "--plugin"
            | "-plugin-opt"
            | "-R"
            | "--just-symbols"
            | "-rpath"
            | "-rpath-link"
            | "-T"
            | "--script"
            | "--default-script"
            | "-dT"
            | "--oformat"
            | "-u"
            | "--undefined"
            | "--require-defined"
            | "-y"
            | "--trace-symbol"
            | "-Y"
            | "-assert"
            | "--defsym"
            | "-fini"
            | "-init"
            | "--dynamic-list"
            | "--export-dynamic-symbol"
            | "--export-dynamic-symbol-list"
            | "-Map"
            | "--Map"
            | "--section-ordering-file"
            | "--retain-symbols-file"
            | "--image-base"
            | "--section-start"
            | "-Tbss"
            | "-Tdata"
            | "-Ttext"
            | "-Ttext-segment"
            | "-Trodata-segment"
            | "-Tldata-segment"
            | "-P"
            | "--depaudit"
            | "--audit"
            | "-z"
            | "--sort-section"
            | "--spare-dynamic-tags"
            | "--error-handling-script"
            | "--version-script"
            | "--exclude-libs"
            | "--unresolved-symbols"
            | "--out-implib"
            | "--remap-inputs-file"
            | "--remap-inputs"
            | "--orphan-handling"
            | "--task-link"
            | "--wrap"
            | "--ignore-unresolved-symbol"
            | "--version-exports-section"
    )
}

fn has_attached_value(option: &str) -> bool {
    if option.starts_with("--") {
        return option.contains('=') && !option.starts_with("--emu");
    }
    [
        "-o", "-L", "-l", "-T", "-A", "-b", "-e", "-F", "-G", "-h", "-I", "-R", "-u", "-y", "-Y",
        "-a", "-c", "-f", "-dT", "-Map",
    ]
    .iter()
    .any(|prefix| option.starts_with(prefix) && option.len() > prefix.len())
}

fn is_known_flag(option: &str) -> bool {
    matches!(
        option,
        "-r" | "--relocatable"
            | "-i"
            | "-Ur"
            | "-d"
            | "-dc"
            | "-dp"
            | "-E"
            | "--export-dynamic"
            | "--no-export-dynamic"
            | "--force-group-allocation"
            | "--enable-non-contiguous-regions"
            | "--enable-non-contiguous-regions-warnings"
            | "--disable-linker-version"
            | "--enable-linker-version"
            | "-EB"
            | "-EL"
            | "--no-dynamic-linker"
            | "-M"
            | "--print-map"
            | "--plugin-save-temps"
            | "-flto"
            | "--map-whole-files"
            | "--no-map-whole-files"
            | "-Qy"
            | "-shared"
            | "--shared"
            | "-Bshareable"
            | "-Bdynamic"
            | "-Bstatic"
            | "-dn"
            | "-dy"
            | "-call_shared"
            | "-non_shared"
            | "-static"
            | "-pie"
            | "-no-pie"
            | "-n"
            | "-N"
            | "--nmagic"
            | "--omagic"
            | "-q"
            | "--emit-relocs"
            | "-s"
            | "-S"
            | "--strip-all"
            | "--strip-debug"
            | "--strip-discarded"
            | "--no-strip-discarded"
            | "-x"
            | "--discard-all"
            | "-X"
            | "--discard-locals"
            | "-g"
            | "-t"
            | "--trace"
            | "-v"
            | "--version"
            | "-V"
            | "--verbose"
            | "--fatal-warnings"
            | "--no-fatal-warnings"
            | "--no-warnings"
            | "-w"
            | "--warn-common"
            | "--no-warn-common"
            | "--warn-once"
            | "--warn-section-align"
            | "--no-undefined"
            | "--as-needed"
            | "--no-as-needed"
            | "--whole-archive"
            | "--no-whole-archive"
            | "--start-group"
            | "--end-group"
            | "--start-lib"
            | "--end-lib"
            | "--accept-unknown-input-arch"
            | "--no-accept-unknown-input-arch"
            | "--gc-sections"
            | "--no-gc-sections"
            | "--print-gc-sections"
            | "--no-print-gc-sections"
            | "--build-id"
            | "--no-build-id"
            | "--allow-shlib-undefined"
            | "--no-allow-shlib-undefined"
            | "--undefined-version"
            | "--no-undefined-version"
            | "--default-symver"
            | "--default-imported-symver"
            | "--no-warn-mismatch"
            | "--no-warn-search-mismatch"
            | "--noinhibit-exec"
            | "-nostdlib"
            | "--reduce-memory-overheads"
            | "--relax"
            | "--no-relax"
            | "--enable-new-dtags"
            | "--disable-new-dtags"
            | "--no-keep-memory"
            | "--check-sections"
            | "--no-check-sections"
            | "--copy-dt-needed-entries"
            | "--no-copy-dt-needed-entries"
            | "--cref"
            | "--demangle"
            | "--no-demangle"
            | "--disable-multiple-abs-defs"
            | "--embedded-relocs"
            | "--force-exe-suffix"
            | "--no-define-common"
            | "--link-mapless"
            | "--no-link-mapless"
            | "--print-output-format"
            | "--print-sysroot"
            | "-qmagic"
            | "--target-help"
            | "--traditional-format"
            | "--stats"
            | "--no-stats"
            | "--print-memory-usage"
            | "--no-eh-frame-hdr"
            | "--eh-frame-hdr"
            | "--rosegment"
            | "--no-rosegment"
            | "--dynamic-list-data"
            | "--dynamic-list-cpp-new"
            | "--dynamic-list-cpp-typeinfo"
            | "--warn-textrel"
            | "--error-execstack"
            | "--no-error-execstack"
            | "--warn-execstack-objects"
            | "--warn-execstack"
            | "--no-warn-execstack"
            | "--warn-rwx-segments"
            | "--no-warn-rwx-segments"
            | "--error-rwx-segments"
            | "--no-error-rwx-segments"
            | "--warn-multiple-gp"
            | "--warn-alternate-em"
            | "--warn-unresolved-symbols"
            | "--error-unresolved-symbols"
            | "--print-map-discarded"
            | "--no-print-map-discarded"
            | "--print-map-locals"
            | "--no-print-map-locals"
            | "--ctf-variables"
            | "--no-ctf-variables"
            | "-Bsymbolic"
            | "-Bsymbolic-functions"
            | "-Bsymbolic-non-weak"
            | "--allow-multiple-definition"
    )
}

fn validate_sysroot(request: &EngineRequest) -> Result<()> {
    if let Some(root) = &request.sysroot {
        if !root.is_absolute() {
            bail!("--sysroot must be absolute, got {}", root.display());
        }
        // Compiler drivers can suppress default libraries without forwarding
        // those driver flags here. Validate collector-added files only when a
        // discovered requirement actually needs one.
    }
    Ok(())
}

fn run(
    request: &EngineRequest,
    logger: &Logger,
    diagnostics: &mut Vec<Diagnostic>,
) -> CollectorResult<()> {
    run_with(request, logger, diagnostics, run_tool)
}

fn run_with<F>(
    request: &EngineRequest,
    logger: &Logger,
    diagnostics: &mut Vec<Diagnostic>,
    mut execute: F,
) -> CollectorResult<()>
where
    F: FnMut(&Path, Option<&str>, &[OsString]) -> Result<ExitStatus>,
{
    let linker_invocation = request
        .driver_tool_names
        .as_ref()
        .map(|names| names.linker.as_str());
    let staged = adjacent(&request.output, ".collect-pre");
    let final_staged = adjacent(&request.output, ".collect-final");
    let merged: Vec<PathBuf> = (0..MERGE_PASSES)
        .map(|pass| adjacent(&request.output, &format!(".collect-merge{pass}")))
        .collect();
    let script = request
        .keep_script
        .clone()
        .unwrap_or_else(|| adjacent(&request.output, ".collect-sets.ld"));
    for path in [&staged, &final_staged].into_iter().chain(&merged) {
        remove_if_exists(path).map_err(|error| {
            failure(
                DiagnosticCode::CollectorPublication,
                DiagnosticStage::Publication,
                format!("{error:#}"),
                request_context(request),
            )
        })?;
    }
    if request.keep_script.is_none() {
        remove_if_exists(&script).map_err(|error| {
            failure(
                DiagnosticCode::CollectorPublication,
                DiagnosticStage::Publication,
                format!("{error:#}"),
                request_context(request),
            )
        })?;
    }
    let mut cleanup_paths = vec![staged.clone(), final_staged.clone()];
    cleanup_paths.extend(merged.iter().cloned());
    if request.keep_script.is_none() {
        cleanup_paths.push(script.clone());
    }
    let cleanup = Cleanup::new(cleanup_paths);

    let mut first = replace_output(&request.args, &staged).map_err(|error| {
        failure(
            DiagnosticCode::CollectorInvocation,
            DiagnosticStage::Invocation,
            format!("{error:#}"),
            request_context(request),
        )
    })?;
    if request.frontend.is_driver() && !first.iter().any(|argument| argument == "-r") {
        first.insert(0, OsString::from("-r"));
    }
    logger.event(
        LogLevel::Debug,
        "link.first.start",
        "starting first relocatable link",
        &request_context(request),
    )?;
    let status = execute(&request.linker, linker_invocation, &first).map_err(|error| {
        failure(
            DiagnosticCode::CollectorFirstLink,
            DiagnosticStage::FirstLink,
            format!("{error:#}"),
            request_context(request),
        )
    })?;
    if !status.success() {
        return Err(process_failure(
            DiagnosticCode::CollectorFirstLink,
            DiagnosticStage::FirstLink,
            "the first relocatable link failed",
            status,
            request_context(request),
        ));
    }
    if request.mode == LinkMode::Incremental {
        if request.frontend.is_driver() {
            set_aros_abi(&staged).map_err(|error| {
                failure(
                    DiagnosticCode::CollectorAbi,
                    DiagnosticStage::AbiMarking,
                    format!("{error:#}"),
                    request_context(request),
                )
            })?;
        }
        publish(&staged, &request.output).map_err(|error| {
            failure(
                DiagnosticCode::CollectorPublication,
                DiagnosticStage::Publication,
                format!("{error:#}"),
                request_context(request),
            )
        })?;
        return Ok(());
    }

    let inspect = |path: &Path| {
        read_object(path).map_err(|error| {
            failure(
                DiagnosticCode::CollectorObjectInspection,
                DiagnosticStage::ObjectInspection,
                format!("{error:#}"),
                DiagnosticContext {
                    output: Some(path.display().to_string()),
                    ..request_context(request)
                },
            )
        })
    };
    let mut relocatable = staged;
    let mut object = inspect(&relocatable)?;
    // Libraries go back into the link only when the relocatable object still
    // has undefined symbols; a clean link keeps its plain second pass.
    let resupplied = if request.frontend.is_driver() && has_undefined(&object) {
        resupplied_libraries(&request.args)
    } else {
        Vec::new()
    };

    // The set and library lists of the linker script are read from the
    // relocatable object. Members that only the extra files (libpthread, the
    // C++ pure virtual handler) or the re-supplied libraries bring in would
    // be missing from them, and an init or exit function in such a member
    // would never run. Link those inputs in first and read the lists from
    // the result; a member added here can need an extra file itself, so look
    // again, a few times at most.
    if request.frontend.is_driver() {
        for (pass, merge_output) in merged.iter().enumerate() {
            let extra_files = extra_inputs(request, extra::discover(&object.symbols))?;
            if extra_files.is_empty()
                && (pass > 0 || resupplied.is_empty() || !has_library_references(&object))
            {
                break;
            }
            let mut merge = vec![OsString::from("-r")];
            if let Some(emulation) = &request.emulation {
                merge.push(OsString::from("-m"));
                merge.push(OsString::from(emulation));
            }
            merge.extend([
                OsString::from("-o"),
                merge_output.clone().into_os_string(),
                relocatable.clone().into_os_string(),
            ]);
            merge.extend(extra_files.into_iter().map(PathBuf::into_os_string));
            merge.extend(resupplied.iter().cloned());
            logger.event(
                LogLevel::Debug,
                "link.merge.start",
                "linking extra inputs into the relocatable object",
                &request_context(request),
            )?;
            let status = execute(&request.linker, linker_invocation, &merge).map_err(|error| {
                failure(
                    DiagnosticCode::CollectorSecondLink,
                    DiagnosticStage::SecondLink,
                    format!("{error:#}"),
                    request_context(request),
                )
            })?;
            if !status.success() {
                return Err(process_failure(
                    DiagnosticCode::CollectorSecondLink,
                    DiagnosticStage::SecondLink,
                    "linking the extra inputs into the relocatable object failed",
                    status,
                    request_context(request),
                ));
            }
            relocatable.clone_from(merge_output);
            object = inspect(&relocatable)?;
        }
    }
    let section_names = object.section_names();
    let layout = if matches!(request.frontend, Frontend::KernelObject) {
        sets::Layout::Kernel
    } else {
        sets::Layout::Module
    };
    let (found, mut reported) = sets::discover_for_layout(&section_names, layout);
    let libreq::Collection {
        requirements,
        skipped,
        merged,
    } = libreq::discover_for_layout(&object.symbols, layout);
    reported.extend(skipped);
    if !reported.is_empty() {
        for line in &reported {
            let diagnostic = Diagnostic::warning(
                DiagnosticCode::CollectorSetCollection,
                DiagnosticStage::SetCollection,
                line.clone(),
            )
            .with_context(request_context(request));
            logger.diagnostic(&diagnostic)?;
            diagnostics.push(diagnostic);
        }
        logger.event(
            LogLevel::Warn,
            "collection.skipped",
            &format!(
                "{} set or library requirement entries were skipped",
                reported.len()
            ),
            &request_context(request),
        )?;
    }
    write_report(request.report.as_deref(), &reported).map_err(|error| {
        failure(
            DiagnosticCode::CollectorSetCollection,
            DiagnosticStage::SetCollection,
            format!("{error:#}"),
            DiagnosticContext {
                output: request
                    .report
                    .as_ref()
                    .map(|path| path.display().to_string()),
                ..request_context(request)
            },
        )
    })?;

    if request.frontend.skips_empty_second_pass() && found.is_empty() && requirements.is_empty() {
        // No linker script follows, so the symbols it would define stay
        // undefined here; they are not the audit's concern.
        if audits_undefined(request) {
            audit_undefined_symbols(request, &object, true, logger, diagnostics)?;
        }
        publish(&relocatable, &request.output).map_err(|error| {
            failure(
                DiagnosticCode::CollectorPublication,
                DiagnosticStage::Publication,
                format!("{error:#}"),
                request_context(request),
            )
        })?;
        return Ok(());
    }

    let script_body = sets::script(
        &found,
        object.class,
        object.machine,
        &libreq::script(&requirements),
        layout,
    );
    fs::write(&script, script_body).map_err(|error| {
        failure(
            DiagnosticCode::CollectorSetCollection,
            DiagnosticStage::SetCollection,
            format!(
                "cannot write collector script {}: {error}",
                script.display()
            ),
            request_context(request),
        )
    })?;

    let mut second = vec![OsString::from("-r")];
    if let Some(emulation) = &request.emulation {
        second.push(OsString::from("-m"));
        second.push(OsString::from(emulation));
    }
    second.extend([
        OsString::from("-o"),
        final_staged.clone().into_os_string(),
        relocatable.into_os_string(),
    ]);
    second.extend(resupplied);
    // A finished program has its common symbols allocated in .bss: neither
    // the AROS ELF loader nor elf2hunk can allocate SHN_COMMON symbols. A
    // relocatable collector output is linked again and keeps them common.
    if request.mode == LinkMode::Final {
        second.push(OsString::from("-d"));
    }
    second.push(OsString::from("-T"));
    second.push(script.into_os_string());
    logger.event(
        LogLevel::Debug,
        "link.second.start",
        "starting set-collection link",
        &request_context(request),
    )?;
    let status = execute(&request.linker, linker_invocation, &second).map_err(|error| {
        failure(
            DiagnosticCode::CollectorSecondLink,
            DiagnosticStage::SecondLink,
            format!("{error:#}"),
            request_context(request),
        )
    })?;
    if !status.success() {
        return Err(process_failure(
            DiagnosticCode::CollectorSecondLink,
            DiagnosticStage::SecondLink,
            "the set-collection link failed",
            status,
            request_context(request),
        ));
    }

    let audit_undefined = audits_undefined(request);
    if audit_undefined || !merged.is_empty() {
        let (output, bytes) = read_object_bytes(&final_staged).map_err(|error| {
            failure(
                DiagnosticCode::CollectorObjectInspection,
                DiagnosticStage::ObjectInspection,
                format!("{error:#}"),
                request_context(request),
            )
        })?;
        if !merged.is_empty() {
            libreq::verify_words(&object, &output, &bytes, &requirements, layout.section())
                .map_err(|error| {
                    failure(
                        DiagnosticCode::CollectorSetCollection,
                        DiagnosticStage::SetCollection,
                        format!("{error:#}"),
                        request_context(request),
                    )
                })?;
            for message in merged {
                logger.event(
                    LogLevel::Info,
                    "collection.libreq.merged",
                    &message,
                    &request_context(request),
                )?;
            }
        }
        if audit_undefined {
            audit_undefined_symbols(request, &output, false, logger, diagnostics)?;
        }
    }
    if request.strip_output {
        let strip = request.strip.as_ref().ok_or_else(|| {
            failure(
                DiagnosticCode::CollectorToolResolution,
                DiagnosticStage::ToolResolution,
                "output stripping was requested without a configured strip tool",
                request_context(request),
            )
        })?;
        let status = execute(
            strip,
            request
                .driver_tool_names
                .as_ref()
                .map(|names| names.strip.as_str()),
            &[
                OsString::from("--strip-unneeded"),
                final_staged.clone().into_os_string(),
            ],
        )
        .map_err(|error| {
            failure(
                DiagnosticCode::CollectorStrip,
                DiagnosticStage::Strip,
                format!("{error:#}"),
                DiagnosticContext {
                    tool: Some(strip.display().to_string()),
                    ..request_context(request)
                },
            )
        })?;
        if !status.success() {
            return Err(process_failure(
                DiagnosticCode::CollectorStrip,
                DiagnosticStage::Strip,
                "stripping the linked object failed",
                status,
                DiagnosticContext {
                    tool: Some(strip.display().to_string()),
                    ..request_context(request)
                },
            ));
        }
    }
    if request.frontend.is_driver() {
        set_aros_abi(&final_staged).map_err(|error| {
            failure(
                DiagnosticCode::CollectorAbi,
                DiagnosticStage::AbiMarking,
                format!("{error:#}"),
                request_context(request),
            )
        })?;
    }
    #[cfg(unix)]
    if request.frontend.is_driver() {
        fs::set_permissions(&final_staged, fs::Permissions::from_mode(0o766)).map_err(|error| {
            failure(
                DiagnosticCode::CollectorPublication,
                DiagnosticStage::Publication,
                format!(
                    "cannot set permissions on {}: {error}",
                    final_staged.display()
                ),
                request_context(request),
            )
        })?;
    }
    publish(&final_staged, &request.output).map_err(|error| {
        failure(
            DiagnosticCode::CollectorPublication,
            DiagnosticStage::Publication,
            format!("{error:#}"),
            request_context(request),
        )
    })?;
    drop(cleanup);
    Ok(())
}

struct Cleanup {
    paths: Vec<PathBuf>,
    keep: bool,
}

impl Cleanup {
    fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            paths: paths.into_iter().collect(),
            keep: std::env::var_os("COLLECT_AROS_DEBUG").is_some(),
        }
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        for path in &self.paths {
            let _ = fs::remove_file(path);
        }
    }
}

fn read_object(path: &Path) -> Result<Object> {
    read_object_bytes(path).map(|(object, _)| object)
}

fn read_object_bytes(path: &Path) -> Result<(Object, Vec<u8>)> {
    let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let object = aros_common::elf::read(&bytes)
        .with_context(|| format!("cannot parse {}", path.display()))?;
    Ok((object, bytes))
}

fn request_context(request: &EngineRequest) -> DiagnosticContext {
    DiagnosticContext {
        tool: Some(request.linker.display().to_string()),
        mode: Some(
            match request.frontend {
                Frontend::Direct => "direct",
                Frontend::KernelObject => "kobj",
                Frontend::Driver => match request.mode {
                    LinkMode::Final => "final",
                    LinkMode::Incremental => "incremental",
                    LinkMode::CollectRelocatable => "collect_relocatable",
                },
            }
            .into(),
        ),
        output: Some(request.output.display().to_string()),
        ..DiagnosticContext::default()
    }
}

fn process_failure(
    code: DiagnosticCode,
    stage: DiagnosticStage,
    message: impl Into<String>,
    status: ExitStatus,
    mut context: DiagnosticContext,
) -> CollectorFailure {
    context.exit_code = status.code();
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        context.signal = status.signal();
    }
    failure(code, stage, message, context)
}

fn required_input_failure(request: &EngineRequest, error: &anyhow::Error) -> CollectorFailure {
    failure(
        DiagnosticCode::CollectorRequiredInput,
        DiagnosticStage::RequiredInput,
        format!("{error:#}"),
        request_context(request),
    )
}

fn require_library(directory: &Path, name: &str) -> Result<PathBuf> {
    let path = directory.join(name);
    if !path.is_file() {
        bail!(
            "collector-required sysroot input is missing: {}",
            path.display()
        );
    }
    Ok(path)
}

fn require_sysroot_library(request: &EngineRequest, name: &str) -> Result<PathBuf> {
    let root = request.sysroot.as_ref().with_context(|| {
        format!(
            "the first link requires {name}, but the linker command line has no --sysroot; pass an absolute AROS Developer sysroot"
        )
    })?;
    let directory = root.join(if request.name == "collect-aros32" {
        "lib32"
    } else {
        "lib"
    });
    require_library(&directory, name)
}

fn write_report(path: Option<&Path>, lines: &[String]) -> Result<()> {
    let Some(path) = path else { return Ok(()) };
    if lines.is_empty() {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| format!("cannot remove {}", path.display()));
            }
        }
        return Ok(());
    }
    let mut body = lines.join("\n");
    body.push('\n');
    fs::write(path, body).with_context(|| format!("cannot write {}", path.display()))
}

fn has_undefined(object: &Object) -> bool {
    object
        .symbols
        .iter()
        .any(|symbol| symbol.home == Home::Undefined && !symbol.name.is_empty())
}

/// Whether this link publishes a finished program or module. The driver
/// follows the reference: every final link without `-ius`. A direct link
/// asks for it with `--undefined-symbols`; a KOBJ is linked again later.
fn audits_undefined(request: &EngineRequest) -> bool {
    !request.ignore_undefined
        && match request.frontend {
            Frontend::Driver => request.mode == LinkMode::Final,
            Frontend::Direct => true,
            Frontend::KernelObject => false,
        }
}

fn audit_undefined_symbols(
    request: &EngineRequest,
    object: &Object,
    skip_linker_defined: bool,
    logger: &Logger,
    diagnostics: &mut Vec<Diagnostic>,
) -> CollectorResult<()> {
    let undefined = undefined_names(object)
        .into_iter()
        .filter(|name| !(skip_linker_defined && LINKER_DEFINED.contains(&name.as_str())))
        .collect::<Vec<_>>();
    if undefined.is_empty() {
        return Ok(());
    }
    let message = format!(
        "undefined symbols remain after the final link: {}",
        undefined.join(", ")
    );
    if request.undefined_warn_only {
        let diagnostic = Diagnostic::warning(
            DiagnosticCode::CollectorUndefinedSymbols,
            DiagnosticStage::UndefinedAudit,
            message,
        )
        .with_context(request_context(request));
        logger.diagnostic(&diagnostic)?;
        diagnostics.push(diagnostic);
        return Ok(());
    }
    Err(failure(
        DiagnosticCode::CollectorUndefinedSymbols,
        DiagnosticStage::UndefinedAudit,
        message,
        request_context(request),
    ))
}

/// Strong undefined references. A weak one may stay unresolved, as the
/// reference's `is_weak_undefined` lets it (backend-generic.c).
fn undefined_names(object: &Object) -> BTreeSet<String> {
    object
        .symbols
        .iter()
        .filter(|symbol| {
            symbol.home == Home::Undefined
                && !matches!(symbol.binding, Binding::Local | Binding::Weak)
                && !symbol.name.is_empty()
        })
        .map(|symbol| symbol.name.clone())
        .collect()
}

/// Passes that link the extra inputs into the relocatable object, at most.
const MERGE_PASSES: usize = 3;

/// Symbols that every generated linker script, or the linker itself,
/// defines. A reference to one of them is still undefined in the relocatable
/// object, and no library has to be searched for it.
const LINKER_DEFINED: &[&str] = &[
    "_GLOBAL_OFFSET_TABLE_",
    "__exidx_start",
    "__exidx_end",
    "__eh_frame_start",
    "__eh_frame_end",
    "__bss_start",
    "_edata",
    "edata",
    "_end",
];

/// Whether a member of a link library could define one of the object's
/// undefined symbols: a reference that is not weak, to a symbol the linker
/// does not define itself. What an ordinary program has left at this point
/// (weak `__aros_libreq_*` references, `__eh_frame_start`) takes none.
fn has_library_references(object: &Object) -> bool {
    object.symbols.iter().any(|symbol| {
        symbol.home == Home::Undefined
            && symbol.binding == Binding::Global
            && !symbol.name.is_empty()
            && !LINKER_DEFINED.contains(&symbol.name.as_str())
    })
}

/// The sysroot files the collector adds on its own for the references it found.
fn extra_inputs(
    request: &EngineRequest,
    extras: extra::Requirements,
) -> CollectorResult<Vec<PathBuf>> {
    let mut files = Vec::new();
    for (needed, name) in [
        (extras.cxx_pure_virtual, "static-cxx-cxa-pure-virtual.o"),
        (extras.pthread, "libpthread.a"),
    ] {
        if needed {
            files.push(
                require_sysroot_library(request, name)
                    .map_err(|error| required_input_failure(request, &error))?,
            );
        }
    }
    Ok(files)
}

fn resupplied_libraries(args: &[OsString]) -> Vec<OsString> {
    let mut supplied = vec![OsString::from("--allow-multiple-definition")];
    let mut index = 0;
    while index < args.len() {
        let text = args[index].to_string_lossy();
        if !text.starts_with('-') && text.ends_with(".a") {
            supplied.push(args[index].clone());
        } else if text == "-L" || text == "-l" {
            // The compiler support libraries go back too: a member pulled in
            // by the final link can call one of their helpers, as libpthread's
            // CPU set counting calls __popcountsi2 on a target without a
            // popcount instruction, and the driver passes their directories
            // as ordinary -L options.
            if let Some(value) = args.get(index + 1) {
                supplied.push(args[index].clone());
                supplied.push(value.clone());
                index += 1;
            }
        } else if text.starts_with("-L") || text.starts_with("-l") {
            supplied.push(args[index].clone());
        }
        index += 1;
    }
    supplied
}

fn replace_output(args: &[OsString], output: &Path) -> Result<Vec<OsString>> {
    let mut replaced = args.to_vec();
    let mut index = 0;
    while index < replaced.len() {
        let text = replaced[index].to_string_lossy().into_owned();
        if text == "--" {
            break;
        }
        if text == "-o" || text == "--output" {
            let slot = replaced
                .get_mut(index + 1)
                .with_context(|| format!("linker command line ends after {text}"))?;
            output.as_os_str().clone_into(slot);
            return Ok(replaced);
        }
        if text.starts_with("-o") && text.len() > 2 {
            let mut joined = OsString::from("-o");
            joined.push(output);
            replaced[index] = joined;
            return Ok(replaced);
        }
        if text.starts_with("--output=") {
            let mut joined = OsString::from("--output=");
            joined.push(output);
            replaced[index] = joined;
            return Ok(replaced);
        }
        if takes_separate_value(&text) {
            index += 2;
            continue;
        }
        index += 1;
    }
    bail!("linker command line has no -o FILE")
}

fn adjacent(output: &Path, suffix: &str) -> PathBuf {
    let mut value = output.as_os_str().to_owned();
    value.push(suffix);
    PathBuf::from(value)
}

fn publish(staged: &Path, output: &Path) -> Result<()> {
    fs::rename(staged, output).with_context(|| {
        format!(
            "cannot publish {} as {}",
            staged.display(),
            output.display()
        )
    })
}

fn remove_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("cannot remove {}", path.display())),
    }
}

fn set_aros_abi(path: &Path) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    let mut ident = [0_u8; 9];
    file.read_exact(&mut ident)
        .with_context(|| format!("cannot read ELF identity from {}", path.display()))?;
    if ident.get(..4) != Some(b"\x7fELF") {
        bail!(
            "linker output is not a complete ELF file: {}",
            path.display()
        );
    }
    file.seek(SeekFrom::Start(7))
        .with_context(|| format!("cannot seek in {}", path.display()))?;
    file.write_all(&[15, 1])
        .with_context(|| format!("cannot set AROS ABI on {}", path.display()))
}

fn expand_response_files(args: &[OsString], depth: usize) -> Result<Vec<OsString>> {
    if depth >= RESPONSE_DEPTH_LIMIT {
        bail!("response-file nesting exceeds {RESPONSE_DEPTH_LIMIT}");
    }
    let mut expanded = Vec::new();
    for argument in args {
        let text = argument.to_string_lossy();
        let Some(path) = text.strip_prefix('@') else {
            expanded.push(argument.clone());
            continue;
        };
        let body = fs::read_to_string(path)
            .with_context(|| format!("cannot read linker response file {path}"))?;
        let parsed = parse_response(&body)?;
        expanded.extend(expand_response_files(&parsed, depth + 1)?);
    }
    Ok(expanded)
}

fn parse_response(body: &str) -> Result<Vec<OsString>> {
    let mut arguments = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for character in body.chars() {
        if escaped {
            token.push(character);
            escaped = false;
            started = true;
        } else if character == '\\' {
            escaped = true;
            started = true;
        } else if let Some(expected) = quote {
            if character == expected {
                quote = None;
            } else {
                token.push(character);
            }
            started = true;
        } else if character == '\'' || character == '"' {
            quote = Some(character);
            started = true;
        } else if character.is_whitespace() {
            if started {
                arguments.push(OsString::from(std::mem::take(&mut token)));
                started = false;
            }
        } else {
            token.push(character);
            started = true;
        }
    }
    if escaped || quote.is_some() {
        bail!("unterminated escape or quote in linker response file");
    }
    if started {
        arguments.push(OsString::from(token));
    }
    Ok(arguments)
}
