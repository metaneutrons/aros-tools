//! Summary of a finished run.

use crate::{Args, GenerationSummary};
use std::fmt::Write as _;

pub fn print_summary(args: &Args, summary: &GenerationSummary) {
    let mut report = String::new();
    let _ = writeln!(
        report,
        "⚡ aros-genmodule: Processed {} .conf files -> SDK includes in {}",
        summary.conf_files,
        args.output_inc.display()
    );
    if summary.recovery.recovered() {
        let _ = writeln!(
            report,
            "🩹 aros-genmodule: recovered predecessor publication state ({})",
            summary.recovery.as_str()
        );
    }
    if summary.stale_libdefs > 0
        && let Some(root) = args.output_gen.as_deref()
    {
        let _ = writeln!(
            report,
            "🧹 aros-genmodule: removed {} stale private libdefs header(s) from {}",
            summary.stale_libdefs,
            root.display()
        );
    }
    if !summary.ambiguous_libdefs.is_empty() {
        let _ = writeln!(
            report,
            "ℹ️  aros-genmodule: {} module-private libdefs header(s) are shared by several declarations of one directory and were not published (each declaration still has its exact header in the build): {}",
            summary.ambiguous_libdefs.len(),
            summary.ambiguous_libdefs.join(", ")
        );
    }
    if summary.collisions > 0 {
        let _ = writeln!(
            report,
            "⚠️  {} module name(s) have conflicting public headers; bootstrap output is withheld until a concrete includes target owns it -> {}",
            summary.collisions,
            args.output_inc.join("conf-name-collisions.txt").display()
        );
    }
    if let (Some(path), Some(count)) = (args.output_libbases.as_deref(), summary.libbases) {
        let _ = writeln!(
            report,
            "🏷️  aros-genmodule: {count} library base(s) -> {}",
            path.display()
        );
    }
    if let Some(root) = args.output_linklib.as_deref() {
        let _ = writeln!(
            report,
            "🔗 aros-genmodule: {} link library source(s) in {}",
            summary.linklib_files,
            root.display()
        );
    }
    aros_common::emit_stdout(format_args!("{report}"), false);
}
