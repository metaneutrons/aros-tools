//! Decide whether a declared source payload that was already published into a
//! destination can be kept instead of published again.

use std::path::Path;

use aros_common::{TreeContentCas, measure_regular_file, measure_tree_content_cas};
use tempfile::Builder;

use super::diagnostics::{FailureHint, publication_failure};
use super::payload::PreparedPayload;
use super::shared_destination::{EarlierPatch, already_applied};
use super::{
    PreparedPatch, RECEIPT_NAMESPACE, SourceReceipt, SourceReceiptDeclaration, apply_patch_to,
    unpack_archive,
};
use crate::FetchResult;

/// Rebuild the declared payload in a scratch directory and report whether
/// every entry of it is still present, unchanged, in the destination. Whole
/// component directories below the archive root may be absent: the LLVM recipe
/// moves `llvm`, `lld` and others into its build tree between two fetches.
/// `earlier` holds patches that other declarations applied to the same tree.
/// Any failure to rebuild answers `false`, so the caller keeps its strict path.
pub(super) fn published_payload_still_present(
    archive: &PreparedPayload,
    extracts_archive: bool,
    earlier: &[EarlierPatch],
    patches: &[PreparedPatch],
    destination: &Path,
    destination_now: &TreeContentCas,
) -> bool {
    if !extracts_archive {
        return false;
    }
    let Some(parent) = destination.parent() else {
        return false;
    };
    let Ok(scratch) = Builder::new()
        .prefix(".aros-fetch-verify-")
        .tempdir_in(parent)
    else {
        return false;
    };
    if unpack_archive(&archive.path, &archive.name, scratch.path()).is_err() {
        return false;
    }
    let own = patches
        .iter()
        .filter(|patch| !already_applied(earlier, patch))
        .map(|patch| (&patch.spec, &patch.payload));
    if earlier
        .iter()
        .map(|patch| (&patch.spec, &patch.payload))
        .chain(own)
        .any(|(spec, payload)| apply_patch_to(spec, &payload.path, scratch.path()).is_err())
    {
        return false;
    }
    measure_tree_content_cas(scratch.path())
        .is_ok_and(|payload| payload.is_payload_subset_of_with_moved_components(destination_now))
}

/// State of a destination relative to an existing internal source receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReceiptMatch {
    /// No receipt: the declaration was never published here.
    Absent,
    /// Published here and the tree is byte-identical to the publication.
    Unchanged,
    /// Published here; later build steps changed or added tree content.
    ChangedSincePublication,
}

pub(super) fn source_receipt_matches(
    receipt_path: &Path,
    declaration: &SourceReceiptDeclaration,
    current_tree: &TreeContentCas,
    archive_name: &str,
) -> FetchResult<ReceiptMatch> {
    let measured = match measure_regular_file(receipt_path) {
        Ok(measured) => measured,
        Err(error) => {
            return Err(publication_failure(
                archive_name,
                format!("cannot inspect internal source receipt: {error}"),
            )
            .with_hint("remove any symlink or special object from the reserved .aros-fetch receipt path and retry"))
        }
    };
    let Some((_identity, bytes)) = measured else {
        return Ok(ReceiptMatch::Absent);
    };
    let receipt: SourceReceipt = serde_json::from_slice(&bytes).map_err(|error| {
        publication_failure(
            archive_name,
            format!("internal source receipt is malformed: {error}"),
        )
        .with_hint("remove the malformed receipt and retry; legacy markers cannot authorize a skip")
    })?;
    if &receipt.declaration != declaration {
        return Err(publication_failure(
            archive_name,
            "internal source receipt does not match its declaration-bound path",
        )
        .with_hint("remove the conflicting receipt and retry; do not reuse receipts across destinations or declarations"));
    }
    let unchanged = receipt.payload_tree_sha256
        == current_tree
            .payload_digest_excluding(Some(RECEIPT_NAMESPACE))
            .to_string();
    Ok(if unchanged {
        ReceiptMatch::Unchanged
    } else {
        ReceiptMatch::ChangedSincePublication
    })
}
