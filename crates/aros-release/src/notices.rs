//! Third-party notices of the released programs.

use aros_common::{Diagnostic, DiagnosticCode, DiagnosticStage};
use aros_toolchain::third_party_notices::third_party_notices;

use crate::archive::{NOTICES, write_new_atomic};
use crate::contract::NoticesArgs;
use crate::{ReleaseFailure, ReleaseResult};

/// Packages of this workspace that build the programs in an archive.
const PACKAGES: &[&str] = &[
    "aros-ahi-runner",
    "aros-cli",
    "aros-collect",
    "aros-fetch",
    "aros-genmodule",
    "aros-romtool",
    "aros-transpiler",
    "aros-verify",
];

/// Write the notices beside the programs, where `package` expects them.
///
/// # Errors
///
/// Fails when a dependency states no license, when an input cannot be read,
/// or when the file already exists.
pub fn write(args: &NoticesArgs) -> ReleaseResult<()> {
    let document = third_party_notices(
        &args.repository_root,
        &args.vendor_dir,
        &args.rust_sysroot,
        PACKAGES,
    )
    .map_err(|error| {
        ReleaseFailure::new(Diagnostic::error(
            DiagnosticCode::ReleaseInput,
            DiagnosticStage::ReleaseInput,
            format!("cannot collect the third-party notices: {error}"),
        ))
    })?;
    write_new_atomic(&args.bin_dir.join(NOTICES), document.as_bytes())
}
