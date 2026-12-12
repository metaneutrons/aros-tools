//! `aros toolchain producer overlay`: generate or check source overlays.

use std::path::PathBuf;

use aros_toolchain::source_overlay_builder::{self, OverlayBuildRequest, OverlayMode};
use clap::Args;

use super::{native_error, print_json, ResultFormat};

/// Inputs for one source overlay generation.
#[derive(Args)]
pub(super) struct OverlayArgs {
    /// Toolchain-producer checkout holding toolchains/source-overlays/overlays.toml
    #[arg(long)]
    producer_dir: PathBuf,
    /// Local AROS Git repository containing the source commit and every entry's base and commit
    #[arg(long)]
    repository: PathBuf,
    /// Only compare the committed generated files with a fresh generation
    #[arg(long)]
    check: bool,
    /// Also require every entry commit to be its branch head (network)
    #[arg(long)]
    check_heads: bool,
    /// Result representation on stdout
    #[arg(long, value_enum, default_value = "human")]
    format: ResultFormat,
}

pub(super) fn overlay(args: &OverlayArgs) -> miette::Result<()> {
    let output = source_overlay_builder::build(
        &OverlayBuildRequest {
            producer_root: args.producer_dir.clone(),
            repository: args.repository.clone(),
            mode: if args.check {
                OverlayMode::Check
            } else {
                OverlayMode::Write
            },
            check_heads: args.check_heads,
        },
        &aros_common::CancellationToken::default(),
    )
    .map_err(|error| native_error(&error))?;
    match args.format {
        ResultFormat::Human => {
            aros_common::outputln!(
                "Source overlay: {} ({} entries)\nSHA-256: {}\n{}",
                output.overlay,
                output.entries,
                output.overlay_sha256,
                if output.changed.is_empty() {
                    "Up to date".to_owned()
                } else {
                    format!("Updated: {}", output.changed.join(", "))
                }
            );
        }
        ResultFormat::Json => print_json(&serde_json::json!({
            "schema": "aros-toolchain-producer-stage-v1",
            "operation": "overlay",
            "path": output.overlay,
            "sha256": output.overlay_sha256,
            "entries": output.entries,
            "changed": output.changed,
        }))?,
    }
    Ok(())
}
