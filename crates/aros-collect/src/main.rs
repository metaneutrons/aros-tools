//! AROS linker collection for direct CMake links and compiler-driver aliases.
//!
//! Both front ends feed one collection engine. The direct `aros-collect --ld`
//! form preserves CMake's explicit relocatable-link contract and report files.
//! The released `collect-aros` and `collect-aros32` aliases additionally enable
//! sysroot-owned extras, undefined-symbol auditing, stripping, AROS ABI
//! marking, and executable permissions.

mod engine;
mod extra;
mod kobj_localize;
mod libreq;
mod observability;
mod sets;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use aros_common::{Diagnostic, DiagnosticCode, DiagnosticContext, DiagnosticSet, DiagnosticStage};
use clap::{error::ErrorKind, Parser};

use observability::{
    failure, requested_diagnostic_format, CollectorResult, LogLevel, Logger, RuntimeOptions,
};

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about = "Collect AROS symbol sets or localize a completed KOBJ",
    propagate_version = true,
    after_help = "OBSERVABILITY:\n  --diagnostic-format human|json\n  --log-level off|error|warn|info|debug|trace\n  --log-format human|jsonl\n  --log-file PATH\n\nThe same settings are available through AROS_COLLECT_DIAGNOSTIC_FORMAT,\nAROS_COLLECT_LOG_LEVEL, AROS_COLLECT_LOG_FORMAT, and AROS_COLLECT_LOG_FILE.\nLogging is off by default. A selected file without a selected level uses info;\nexplicit off creates no sink, and a non-off level requires a local file."
)]
struct Cli {
    /// The real linker to drive.
    #[arg(
        long,
        required_unless_present = "localize_kobj",
        conflicts_with = "localize_kobj"
    )]
    ld: Option<PathBuf>,

    /// Collect kernel object sets in the native read-only data layout.
    #[arg(long, requires = "ld", conflicts_with = "localize_kobj")]
    kobj: bool,

    /// The output is a finished program or module: audit the strong
    /// undefined symbols that remain, as the reference collect-aros does.
    /// `error` fails the link, `warn` reports them and publishes.
    #[arg(long, value_enum, requires = "ld", conflicts_with_all = ["kobj", "localize_kobj"])]
    undefined_symbols: Option<UndefinedSymbolsArg>,

    /// Localize a completed KOBJ using the source macro's plain-nm rules.
    #[arg(long, requires_all = ["nm", "objcopy"], conflicts_with_all = ["ld", "keep_script", "report", "args"])]
    localize_kobj: Option<PathBuf>,

    /// Selected target's plain nm executable; used only with --localize-kobj.
    #[arg(long, requires = "localize_kobj")]
    nm: Option<PathBuf>,

    /// Selected target's objcopy executable; used only with --localize-kobj.
    #[arg(long, requires = "localize_kobj")]
    objcopy: Option<PathBuf>,

    /// Keep the generated linker script at this path instead of removing it.
    #[arg(long)]
    keep_script: Option<PathBuf>,

    /// Record skipped sets and invalid library requirements. The file is
    /// removed when there are no skipped entries.
    #[arg(long)]
    report: Option<PathBuf>,

    /// The linker command line, including its `-o <output>`.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<OsString>,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum UndefinedSymbolsArg {
    Error,
    Warn,
}

/// Where `-o` names the output, and what it names.
///
/// Both spellings the reference accepts (`collect-aros.c:181`): `-o path` and
/// `-opath`.
fn output_argument(args: &[OsString]) -> Result<(usize, bool, PathBuf)> {
    for (index, argument) in args.iter().enumerate() {
        let text = argument.to_string_lossy();
        if text == "-o" {
            let value = args
                .get(index + 1)
                .context("the linker command line ends after -o")?;
            return Ok((index + 1, false, PathBuf::from(value)));
        }
        if let Some(rest) = text.strip_prefix("-o") {
            if !rest.is_empty() {
                return Ok((index, true, PathBuf::from(rest)));
            }
        }
    }
    bail!("the linker command line has no -o <output>");
}

fn main() -> ExitCode {
    let raw: Vec<OsString> = std::env::args_os().collect();
    let requested_format = requested_diagnostic_format(&raw);
    let (options, arguments) = match RuntimeOptions::extract(raw) {
        Ok(value) => value,
        Err(error) => {
            observability::render(
                &DiagnosticSet::single(error.into_diagnostic()),
                requested_format,
            );
            return ExitCode::FAILURE;
        }
    };
    let driver_mode = engine::is_driver_invocation(arguments.first().map(OsString::as_os_str));
    let invocation = arguments
        .first()
        .and_then(|value| Path::new(value).file_stem())
        .and_then(|value| value.to_str())
        .unwrap_or("aros-collect");
    let logger = match Logger::open(&options, invocation) {
        Ok(logger) => logger,
        Err(error) => {
            observability::render(
                &DiagnosticSet::single(error.into_diagnostic()),
                options.diagnostic_format,
            );
            return ExitCode::FAILURE;
        }
    };
    let invocation_context = DiagnosticContext {
        mode: Some(if driver_mode { "driver" } else { "direct" }.into()),
        ..DiagnosticContext::default()
    };
    if let Err(error) = logger.event(
        LogLevel::Info,
        "invocation.start",
        "collector invocation started",
        &invocation_context,
    ) {
        observability::render(
            &DiagnosticSet::single(error.into_diagnostic()),
            options.diagnostic_format,
        );
        return ExitCode::FAILURE;
    }

    let mut diagnostics = Vec::new();
    let result = if driver_mode {
        engine::run_entry(arguments, &logger, &mut diagnostics)
    } else {
        run_direct(arguments, &logger, &mut diagnostics)
    };
    match result {
        Ok(()) => {
            if let Some(diagnostic) = aros_common::take_stdout_failure_diagnostic(
                DiagnosticCode::CollectorObservability,
                DiagnosticStage::Observability,
            ) {
                let log_result = logger.diagnostic(&diagnostic);
                diagnostics.push(diagnostic);
                if let Err(log_error) = log_result {
                    diagnostics.push(log_error.into_diagnostic());
                }
                observability::render(&DiagnosticSet::new(diagnostics), options.diagnostic_format);
                return ExitCode::FAILURE;
            }
            match logger.event(
                LogLevel::Info,
                "invocation.complete",
                "collector invocation completed",
                &invocation_context,
            ) {
                Ok(()) => {
                    if !diagnostics.is_empty() {
                        observability::render(
                            &DiagnosticSet::new(diagnostics),
                            options.diagnostic_format,
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    diagnostics.push(error.into_diagnostic());
                    observability::render(
                        &DiagnosticSet::new(diagnostics),
                        options.diagnostic_format,
                    );
                    ExitCode::FAILURE
                }
            }
        }
        Err(error) => {
            let log_result = logger.diagnostic(error.diagnostic());
            diagnostics.push(error.into_diagnostic());
            if let Err(log_error) = log_result {
                diagnostics.push(log_error.into_diagnostic());
            }
            observability::render(&DiagnosticSet::new(diagnostics), options.diagnostic_format);
            ExitCode::FAILURE
        }
    }
}

fn run_direct(
    arguments: Vec<OsString>,
    logger: &Logger,
    diagnostics: &mut Vec<Diagnostic>,
) -> CollectorResult<()> {
    let cli = match Cli::try_parse_from(arguments) {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            aros_common::write_stdout(&error.to_string()).map_err(|output_error| {
                failure(
                    DiagnosticCode::CollectorObservability,
                    DiagnosticStage::Observability,
                    format!("could not write command help: {output_error}"),
                    DiagnosticContext::default(),
                )
            })?;
            return Ok(());
        }
        Err(error) => {
            return Err(failure(
                DiagnosticCode::CollectorInvocation,
                DiagnosticStage::Invocation,
                error.to_string().trim().to_owned(),
                DiagnosticContext::default(),
            ));
        }
    };
    if let Some(object) = cli.localize_kobj {
        // Clap requires both tool roles and rejects linker-mode options before
        // any file or process mutation. Do not discover substitutes in PATH.
        let nm = cli.nm.expect("clap requires --nm for KOBJ localization");
        let objcopy = cli
            .objcopy
            .expect("clap requires --objcopy for KOBJ localization");
        return kobj_localize::localize(&object, &nm, &objcopy).map_err(|error| {
            failure(
                DiagnosticCode::CollectorPublication,
                DiagnosticStage::Publication,
                format!("KOBJ localization failed: {error:#}"),
                DiagnosticContext {
                    output: Some(object.display().to_string()),
                    mode: Some("kobj-localization".into()),
                    ..DiagnosticContext::default()
                },
            )
        });
    }
    if cli.args.is_empty() {
        return Err(failure(
            DiagnosticCode::CollectorInvocation,
            DiagnosticStage::Invocation,
            "no linker command line was given",
            DiagnosticContext::default(),
        ));
    }
    let (_, _, output) = output_argument(&cli.args).map_err(|error| {
        failure(
            DiagnosticCode::CollectorInvocation,
            DiagnosticStage::Invocation,
            format!("{error:#}"),
            DiagnosticContext::default(),
        )
    })?;
    engine::run_direct(
        engine::DirectLink {
            linker: cli.ld.expect("clap requires --ld for direct linking"),
            args: cli.args,
            output,
            report: cli.report,
            keep_script: cli.keep_script,
            kobj: cli.kobj,
            undefined_symbols: cli.undefined_symbols.map(|value| match value {
                UndefinedSymbolsArg::Error => engine::UndefinedSymbols::Error,
                UndefinedSymbolsArg::Warn => engine::UndefinedSymbols::Warn,
            }),
        },
        logger,
        diagnostics,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_separate_output_argument_is_found() {
        let (index, joined, path) = output_argument(&args(&["-r", "a.o", "-o", "out.o"])).unwrap();
        assert_eq!(index, 3);
        assert!(!joined);
        assert_eq!(path, PathBuf::from("out.o"));
    }

    #[test]
    fn the_joined_output_argument_is_found() {
        let (index, joined, path) = output_argument(&args(&["-r", "-oout.o", "a.o"])).unwrap();
        assert_eq!(index, 1);
        assert!(joined);
        assert_eq!(path, PathBuf::from("out.o"));
    }

    #[test]
    fn a_command_line_without_an_output_is_refused() {
        assert!(output_argument(&args(&["-r", "a.o"])).is_err());
    }

    #[test]
    fn localization_requires_exact_tools_and_excludes_link_options() {
        let valid = args(&[
            "aros-collect",
            "--localize-kobj",
            "out.o",
            "--nm",
            "target-nm",
            "--objcopy",
            "target-objcopy",
        ]);
        let parsed = Cli::try_parse_from(valid.clone()).unwrap();
        assert!(parsed.ld.is_none());
        assert_eq!(parsed.localize_kobj, Some(PathBuf::from("out.o")));
        for suffix in [
            vec!["--ld", "ld"],
            vec!["--report", "report"],
            vec!["--keep-script", "script"],
            vec!["--", "-r", "-o", "out.o"],
        ] {
            let mut command = valid.clone();
            command.extend(suffix.into_iter().map(OsString::from));
            assert!(Cli::try_parse_from(command).is_err());
        }
        for command in [
            args(&["aros-collect", "--localize-kobj", "out.o"]),
            args(&["aros-collect", "--localize-kobj", "out.o", "--nm", "nm"]),
            args(&["aros-collect", "--nm", "nm", "--objcopy", "objcopy"]),
            args(&["aros-collect"]),
        ] {
            assert!(Cli::try_parse_from(command).is_err());
        }
    }
}
