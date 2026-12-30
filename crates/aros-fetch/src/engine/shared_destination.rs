//! Several fetch declarations may unpack one archive into one destination with
//! different patches. AROS `fetch.sh` unpacks such an archive once and records
//! every patch separately; the LLVM recipe relies on that for its runtimes.

use std::fs;
use std::path::Path;

use aros_common::{Sha256Digest, measure_regular_file};

use super::payload::PreparedPayload;
use super::{
    MAX_PATCH_BYTES, PatchReceiptDeclaration, PreparedPatch, RECEIPT_NAMESPACE, SourceReceipt,
    SourceReceiptDeclaration,
};
use crate::contract::{PatchSpec, parse_patch};

/// A patch that an earlier declaration applied to the same archive tree.
pub(super) struct EarlierPatch {
    declaration: PatchReceiptDeclaration,
    pub(super) spec: PatchSpec,
    pub(super) payload: PreparedPayload,
}

/// Patches of all other declarations that published the declared archive into
/// this destination, or `None` when there is no such publication. A receipt or
/// a cached patch that cannot be read back and verified also answers `None`,
/// so the caller keeps its strict path.
pub(super) fn earlier_patches(
    destination: &Path,
    patch_base: &Path,
    declaration: &SourceReceiptDeclaration,
) -> Option<Vec<EarlierPatch>> {
    let receipts = destination.join(RECEIPT_NAMESPACE).join("receipts");
    let mut paths = fs::read_dir(receipts)
        .ok()?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    paths.sort();
    let mut published = false;
    let mut patches: Vec<EarlierPatch> = Vec::new();
    for path in paths {
        let (_, bytes) = measure_regular_file(&path).ok()??;
        let other = serde_json::from_slice::<SourceReceipt>(&bytes)
            .ok()?
            .declaration;
        let same_archive = other.schema == declaration.schema
            && other.destination_binding == declaration.destination_binding
            && other.archive_name == declaration.archive_name
            && other.archive_sha256 == declaration.archive_sha256;
        if !same_archive || other.patches == declaration.patches {
            continue;
        }
        published = true;
        for patch in other.patches {
            if !patches.iter().any(|known| known.declaration == patch) {
                patches.push(load_patch(patch_base, patch)?);
            }
        }
    }
    published.then_some(patches)
}

/// Whether one of the earlier declarations already applied this exact patch.
pub(super) fn already_applied(earlier: &[EarlierPatch], patch: &PreparedPatch) -> bool {
    earlier.iter().any(|known| {
        known.spec == patch.spec
            && known.payload.digest == patch.payload.digest
            && known.declaration.selected_candidate == patch.selected_candidate
    })
}

/// Whether a declared patch is an edited version of one the tree already
/// contains. The new text describes the unpatched source, so applying it on
/// top of the old version would fail or silently keep the old changes.
pub(super) fn replaces_earlier_patch(earlier: &[EarlierPatch], patches: &[PreparedPatch]) -> bool {
    patches.iter().any(|patch| {
        earlier.iter().any(|known| {
            known.spec.name == patch.spec.name
                && known.spec.subdirectory == patch.spec.subdirectory
                && known.payload.digest != patch.payload.digest
        })
    })
}

/// Read a patch back from the content-addressed cache. The receipt is a local,
/// editable file, so its fields pass the same checks as a command-line patch.
fn load_patch(patch_base: &Path, declaration: PatchReceiptDeclaration) -> Option<EarlierPatch> {
    let spec = parse_patch(&format!(
        "{}:{}:{}",
        declaration.name,
        declaration.subdirectory.as_deref().unwrap_or_default(),
        declaration.options.join(",")
    ))
    .ok()?;
    let digest = Sha256Digest::parse(&declaration.sha256).ok()?;
    let cache = patch_base.join(RECEIPT_NAMESPACE).join("patch-cache");
    let payload = fs::read_dir(cache)
        .ok()?
        .filter_map(Result::ok)
        .map(|namespace| {
            namespace
                .path()
                .join("payloads")
                .join(digest.to_string())
                .join("payload.patch")
        })
        .filter(|path| path.is_file())
        .find_map(|path| PreparedPayload::import(&path, &declaration.name, MAX_PATCH_BYTES).ok())
        .filter(|payload| payload.digest == digest)?;
    Some(EarlierPatch {
        declaration,
        spec,
        payload,
    })
}
