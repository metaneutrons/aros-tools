//! Reviewed boot-media planning, composition and artifact inspection commands.

use aros_board::sd::{
    VerifiedMediaArtifact, stage_fat32_media_plan_with_gate, stage_iso_media_plan_with_gate,
    verify_fat32_media_artifact, verify_iso_media_artifact,
};
use aros_common::media_input_lock::{bind_profile_media_input_locks, built_in_media_input_lock};
use aros_common::media_plan::{MediaExternalFile, plan_media_image};
use aros_common::media_profile::{
    MediaLayout, MediaProfile, ResolvedMediaProfile, built_in_media_profiles,
};
use aros_common::media_receipt::{
    MediaBuildFile, MediaBuildReceipt, MediaBuildTree, measure_media_build_identity,
    parse_media_build_receipt, verify_media_build_identity, verify_media_build_receipt,
};
use aros_common::media_tree::measure_media_tree;
use aros_common::{
    Sha256Digest, ensure_directory_nofollow, open_regular_file_nofollow, sha256_reader,
    validate_existing_directory_prefix_nofollow,
};
use aros_fetch::engine::cache::acquire_https_cache_payload;
use clap::{Args, Subcommand, ValueEnum};
use miette::{IntoDiagnostic, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_INPUT_DOCUMENT_BYTES: u64 = 2 * 1024 * 1024;

/// Plan, compose or inspect an image artifact; never write a block device.
#[derive(Subcommand)]
pub enum ImageCommand {
    /// Build and verify source-selected external media inputs offline; never flash
    Prepare(crate::image_prepare::ImagePrepareArgs),
    /// Download the locked external files of a profile; nothing else does this
    Fetch(ImageFetchArgs),
    /// Measure CMake-built files and trees after their producer targets finish
    Receipt(ImageReceiptArgs),
    /// Plan or explicitly compose a reviewed FAT32 or ISO media profile
    Build(ImageBuildArgs),
    /// Show measured facts after independently verifying the artifact
    Inspect(ImageArtifactArgs),
    /// Verify the manifest, checksums and image filesystem
    Verify(ImageArtifactArgs),
}

/// Explicit acquisition of the files a profile takes from other publishers.
#[derive(Args)]
pub struct ImageFetchArgs {
    /// Exact profile ID from the reviewed built-in media registry
    #[arg(long, value_name = "ID")]
    profile: String,

    /// Directory that receives every file at its place on the medium
    #[arg(long, value_name = "DIR")]
    output: PathBuf,

    /// Only check the files that are already there
    #[arg(long)]
    offline: bool,
}

/// Closed producer boundary for a source- and toolchain-bound build receipt.
#[derive(Args)]
pub struct ImageReceiptArgs {
    /// Exact profile ID from the reviewed built-in media registry
    #[arg(long, value_name = "ID")]
    profile: String,
    /// Root containing the produced files and trees
    #[arg(long, value_name = "DIR")]
    build_root: PathBuf,
    /// Git source checkout that supplied the native build
    #[arg(long, value_name = "DIR")]
    source_root: PathBuf,
    /// Installed, verified cross-toolchain used by the native build
    #[arg(long, value_name = "DIR")]
    toolchain_root: PathBuf,
    /// Measured file role and relative path, ROLE=PATH
    #[arg(long, value_name = "ROLE=PATH", value_parser = parse_role_path)]
    file: Vec<RolePath>,
    /// Complete measured directory role and relative path, ROLE=PATH
    #[arg(long, value_name = "ROLE=PATH", value_parser = parse_role_path)]
    tree: Vec<RolePath>,
}

#[derive(Clone)]
struct RolePath {
    role: String,
    path: String,
}

fn parse_role_path(value: &str) -> std::result::Result<RolePath, String> {
    let (role, path) = value
        .split_once('=')
        .ok_or_else(|| "expected ROLE=PATH".to_string())?;
    if role.is_empty() || path.is_empty() {
        return Err("expected nonempty ROLE=PATH".into());
    }
    Ok(RolePath {
        role: role.to_string(),
        path: path.to_string(),
    })
}

/// Exact paths to reviewed media contracts and measured inputs.
#[derive(Args)]
pub struct ImageBuildArgs {
    /// Exact profile ID from the reviewed built-in media registry
    #[arg(long, value_name = "ID")]
    profile: String,

    /// Root containing the relative files named in the build receipt
    #[arg(long, value_name = "DIR")]
    build_root: PathBuf,

    /// Versioned CMake or legacy-adapter build receipt
    #[arg(long, value_name = "FILE")]
    receipt: PathBuf,

    /// Clean source Git checkout required by a bound v2 CMake receipt
    #[arg(long, value_name = "DIR", requires = "toolchain_root")]
    source_root: Option<PathBuf>,

    /// Installed release toolchain required by a bound v2 CMake receipt
    #[arg(long, value_name = "DIR", requires = "source_root")]
    toolchain_root: Option<PathBuf>,

    /// New output artifact directory; an existing path is refused
    #[arg(long, value_name = "DIR")]
    output: PathBuf,

    /// Lock document as ID=FILE instead of the built-in one of the same ID
    #[arg(long, value_name = "ID=FILE", value_parser = parse_lock_binding)]
    lock: Vec<LockBinding>,

    /// Exact local locked input as LOCK_ID:FILE_ID=PATH; repeat per file
    #[arg(long, value_name = "LOCK_ID:FILE_ID=PATH", value_parser = parse_external_binding)]
    external: Vec<MediaExternalFile>,

    /// Directory with the locked files at their place on the medium, LOCK_ID=DIR
    #[arg(long, value_name = "LOCK_ID=DIR", value_parser = parse_lock_binding)]
    external_root: Vec<LockBinding>,

    /// Create the artifact after validation; otherwise only show the plan
    #[arg(long, conflicts_with = "dry_run")]
    apply: bool,

    /// Explicitly request non-mutating planning (the default)
    #[arg(long, conflicts_with = "apply")]
    dry_run: bool,

    /// Result representation on stdout, independent of diagnostic format
    #[arg(long, value_enum, default_value = "human")]
    format: ImageOutputFormat,
}

#[derive(Clone)]
struct LockBinding {
    id: String,
    path: PathBuf,
}

/// An existing, complete artifact directory.
#[derive(Args)]
pub struct ImageArtifactArgs {
    /// Directory containing a verified image, media-image.json and SHA256SUMS
    #[arg(long, value_name = "DIR")]
    artifact: PathBuf,

    /// Result representation on stdout, independent of diagnostic format
    #[arg(long, value_enum, default_value = "human")]
    format: ImageOutputFormat,
}

/// Presentation of successfully verified image facts.
#[derive(Clone, Copy, ValueEnum)]
pub enum ImageOutputFormat {
    /// Compact, human-readable facts.
    Human,
    /// Versioned JSON suitable for automation.
    Json,
}

/// Run one boot-media image command.
///
/// # Errors
///
/// Rejects incomplete or altered artifacts, unsupported formats and unsafe
/// paths before printing a success result.
pub async fn run(command: ImageCommand) -> Result<()> {
    let (operation, args) = match command {
        ImageCommand::Prepare(args) => return crate::image_prepare::run(args).await,
        ImageCommand::Fetch(args) => return fetch(&args).await,
        ImageCommand::Receipt(args) => return receipt(&args),
        ImageCommand::Build(args) => return build(&args),
        ImageCommand::Inspect(args) => ("inspect", args),
        ImageCommand::Verify(args) => ("verify", args),
    };
    let result = verify_media_artifact(&args.artifact)?;
    match args.format {
        ImageOutputFormat::Human => print_human(operation, &result),
        ImageOutputFormat::Json => print_json(operation, &result)?,
    }
    Ok(())
}

fn reviewed_profile(id: &str) -> Result<ResolvedMediaProfile> {
    built_in_media_profiles()
        .map_err(|error| miette::miette!("Cannot load reviewed media profiles: {error}"))?
        .into_iter()
        .find(|entry| entry.profile.id == id)
        .ok_or_else(|| miette::miette!("Unknown reviewed media profile '{id}'."))
}

/// Put every locked file of a profile at its place below the output directory.
///
/// A file that is there already is measured and kept. One with other bytes ends
/// the command, it is never replaced.
async fn fetch(args: &ImageFetchArgs) -> Result<()> {
    let profile = reviewed_profile(&args.profile)?;
    if profile.profile.external_locks.is_empty() {
        miette::bail!("Profile '{}' has no external files.", args.profile);
    }
    let mut locks = Vec::with_capacity(profile.profile.external_locks.len());
    for pin in &profile.profile.external_locks {
        let bytes = built_in_media_input_lock(&pin.id)
            .ok_or_else(|| miette::miette!("There is no built-in lock '{}'.", pin.id))?;
        locks.push((pin.id.as_str(), bytes));
    }
    let locks = bind_profile_media_input_locks(&profile, &locks)
        .map_err(|error| miette::miette!("Cannot bind the external locks: {error}"))?;
    let mut count = 0_usize;
    let mut bytes = 0_u64;
    for required in &profile.profile.required_files {
        let Some(external) = &required.external_input else {
            continue;
        };
        let file = locks
            .iter()
            .filter(|entry| entry.lock.id == external.lock_id)
            .flat_map(|entry| &entry.lock.files)
            .find(|file| file.id == external.file_id)
            .ok_or_else(|| miette::miette!("No lock has the file '{}'.", external.file_id))?;
        let destination = args.output.join(&required.destination);
        let (Some(parent), Some(name)) = (
            destination.parent(),
            destination.file_name().and_then(|name| name.to_str()),
        ) else {
            miette::bail!("Unsafe destination '{}'.", required.destination);
        };
        if !args.offline {
            ensure_directory_nofollow(parent).into_diagnostic()?;
        }
        let digest = Sha256Digest::parse(&file.sha256).into_diagnostic()?;
        acquire_https_cache_payload(
            parent,
            name,
            &file.origin_url,
            file.size_bytes,
            &digest,
            args.offline,
        )
        .await
        .map_err(|error| miette::miette!("Cannot supply '{}': {error}", required.destination))?;
        aros_common::outputln!("  {} ({})", required.destination, file.license_id);
        count += 1;
        bytes += file.size_bytes;
    }
    aros_common::outputln!(
        "Verified {count} external files ({bytes} bytes) in {}.",
        args.output.display()
    );
    for pin in &profile.profile.external_locks {
        aros_common::outputln!(
            "  For aros image build: --external-root {}={}",
            pin.id,
            args.output.display()
        );
    }
    Ok(())
}

fn receipt(args: &ImageReceiptArgs) -> Result<()> {
    let profile = reviewed_profile(&args.profile)?;
    validate_existing_directory_prefix_nofollow(&args.build_root).into_diagnostic()?;
    let root_metadata = std::fs::symlink_metadata(&args.build_root).into_diagnostic()?;
    if !root_metadata.file_type().is_dir() {
        miette::bail!("Media build root must be a regular directory.");
    }
    let root = args.build_root.canonicalize().into_diagnostic()?;
    let identity = measure_media_build_identity(&args.source_root, &args.toolchain_root)
        .map_err(|error| miette::miette!("Cannot measure media build identity: {error}"))?;
    let mut files = Vec::with_capacity(args.file.len());
    for binding in &args.file {
        let mut file = open_regular_file_nofollow(&root.join(&binding.path)).into_diagnostic()?;
        let measured = sha256_reader(&mut file).into_diagnostic()?;
        files.push(MediaBuildFile {
            role: binding.role.clone(),
            path: binding.path.clone(),
            sha256: measured.digest.to_string(),
            size_bytes: measured.size,
        });
    }
    let mut trees = Vec::with_capacity(args.tree.len());
    for binding in &args.tree {
        let measured = measure_media_tree(&root.join(&binding.path)).into_diagnostic()?;
        trees.push(MediaBuildTree {
            role: binding.role.clone(),
            path: binding.path.clone(),
            sha256: measured.sha256,
            file_count: measured.files.len(),
            directory_count: measured.directories.len(),
        });
    }
    files.sort_by(|a, b| a.role.cmp(&b.role));
    trees.sort_by(|a, b| a.role.cmp(&b.role));
    let receipt = MediaBuildReceipt::new_bound_cmake_with_trees(
        profile.profile.target_preset.clone(),
        profile.profile.model.clone(),
        profile.profile.transport.clone(),
        identity,
        files,
        trees,
    )
    .map_err(|error| miette::miette!("Cannot construct media build receipt: {error}"))?;
    verify_media_build_receipt(&root, &receipt, &profile.profile)
        .map_err(|error| miette::miette!("Cannot verify produced media inputs: {error}"))?;
    verify_media_build_identity(&receipt, &args.source_root, &args.toolchain_root)
        .map_err(|error| miette::miette!("Media build identity changed: {error}"))?;
    let path = root.join("media-build-receipt.json");
    if let Ok(metadata) = std::fs::symlink_metadata(&path)
        && !metadata.file_type().is_file()
    {
        miette::bail!("Media build receipt destination is not a regular file.");
    }
    let mut serialized = serde_json::to_vec(&receipt)
        .map_err(|error| miette::miette!("Cannot serialize media build receipt: {error}"))?;
    serialized.push(b'\n');
    let mut staged = tempfile::NamedTempFile::new_in(&root).into_diagnostic()?;
    staged.write_all(&serialized).into_diagnostic()?;
    staged.as_file().sync_all().into_diagnostic()?;
    staged
        .persist(&path)
        .map_err(|error| miette::miette!("Cannot publish media build receipt: {error}"))?;
    aros_common::outputln!("Verified CMake media build receipt: {}", path.display());
    Ok(())
}

fn build(args: &ImageBuildArgs) -> Result<()> {
    let profile = reviewed_profile(&args.profile)?;
    let receipt = read_regular_bounded(&args.receipt)?;
    let decoded = parse_media_build_receipt(&receipt)
        .map_err(|error| miette::miette!("Invalid media build receipt: {error}"))?;
    match (
        decoded.build_identity.as_ref(),
        args.source_root.as_deref(),
        args.toolchain_root.as_deref(),
    ) {
        (Some(_), Some(source), Some(toolchain)) => {
            verify_media_build_identity(&decoded, source, toolchain)
                .map_err(|error| miette::miette!("Cannot bind media build identity: {error}"))?;
        }
        (Some(_), _, _) => {
            miette::bail!("Bound media receipt requires --source-root and --toolchain-root.");
        }
        (None, None, None) => {}
        (None, _, _) => {
            miette::bail!(
                "Historical v1 media receipt has no source/toolchain identity to verify."
            );
        }
    }
    let mut lock_bytes = Vec::with_capacity(args.lock.len());
    for binding in &args.lock {
        lock_bytes.push((binding.id.as_str(), read_regular_bounded(&binding.path)?));
    }
    for pin in &profile.profile.external_locks {
        if !args.lock.iter().any(|binding| binding.id == pin.id)
            && let Some(bytes) = built_in_media_input_lock(&pin.id)
        {
            lock_bytes.push((pin.id.as_str(), bytes.to_vec()));
        }
    }
    let external = resolve_external_files(&profile.profile, &args.external, &args.external_root)?;
    let lock_documents: Vec<_> = lock_bytes
        .iter()
        .map(|(id, bytes)| (*id, bytes.as_slice()))
        .collect();
    let plan = plan_media_image(
        &profile,
        &args.build_root,
        &receipt,
        &lock_documents,
        &external,
    )
    .map_err(|error| miette::miette!("Cannot plan media image: {error}"))?;
    if !args.apply {
        match args.format {
            ImageOutputFormat::Human => {
                aros_common::outputln!(
                    "Ready to compose {} files for profile '{}' ({} payload bytes).",
                    plan.files.len(),
                    plan.profile_id,
                    plan.total_payload_bytes
                );
                aros_common::outputln!("  Output: {}", args.output.display());
                aros_common::outputln!("  Use --apply to create the image; no device is written.");
            }
            ImageOutputFormat::Json => {
                let document = serde_json::json!({
                    "format_version": 1,
                    "kind": "aros-media-build-plan",
                    "applied": false,
                    "profile_id": plan.profile_id,
                    "profile_sha256": plan.profile_sha256,
                    "receipt_sha256": plan.receipt_sha256,
                    "build_identity": plan.build_identity,
                    "target_preset": plan.target_preset,
                    "file_count": plan.files.len(),
                    "directory_count": plan.directories.len(),
                    "generated_files": plan.generated_files,
                    "payload_size_bytes": plan.total_payload_bytes,
                    "image_capacity_bytes": plan.image_capacity_bytes,
                    "raw_image_size_bytes": plan.raw_image_size_bytes,
                    "output": args.output,
                });
                print_json_value(&document)?;
            }
        }
        return Ok(());
    }
    let identity_gate = || {
        verify_media_build_receipt(&args.build_root, &decoded, &profile.profile)
            .map_err(|error| miette::miette!("Media inputs changed before publication: {error}"))?;
        if let (Some(source), Some(toolchain)) =
            (args.source_root.as_deref(), args.toolchain_root.as_deref())
        {
            verify_media_build_identity(&decoded, source, toolchain)
                .map_err(|error| miette::miette!("Media build identity changed: {error}"))?;
        }
        Ok(())
    };
    let staged = match &plan.layout {
        MediaLayout::MbrFat32 { .. } => {
            stage_fat32_media_plan_with_gate(&plan, &args.output, identity_gate)?
        }
        MediaLayout::Iso9660ElTorito { .. } => {
            stage_iso_media_plan_with_gate(&plan, &args.output, identity_gate)?
        }
    };
    let verified = verify_media_artifact(&staged.artifact_dir)?;
    if verified.profile_sha256 != plan.profile_sha256
        || verified.receipt_sha256 != plan.receipt_sha256
        || verified.image_sha256.to_string() != staged.image.sha256()
    {
        miette::bail!("Published media artifact differs from its verified composition plan.");
    }
    match args.format {
        ImageOutputFormat::Human => {
            aros_common::outputln!(
                "Created verified {} artifact: {}",
                plan.medium,
                staged.artifact_dir.display()
            );
            print_human("verify", &verified);
            aros_common::outputln!("No block device was written; hardware boot is unqualified.");
        }
        ImageOutputFormat::Json => {
            let document = serde_json::json!({
                "format_version": 1,
                "kind": "aros-media-build-result",
                "applied": true,
                "artifact_dir": staged.artifact_dir,
                "profile_id": verified.profile_id,
                "profile_sha256": verified.profile_sha256,
                "receipt_sha256": verified.receipt_sha256,
                "build_identity": verified.build_identity,
                "image_sha256": verified.image_sha256,
                "image_size_bytes": verified.image_size_bytes,
                "file_count": verified.file_count,
                "device_written": false,
                "boot_qualified": false,
            });
            print_json_value(&document)?;
        }
    }
    Ok(())
}

/// Add the files of every external root to those named one by one.
///
/// A single file wins over its root. Every path is measured against the lock
/// later, so a root with other files than the locked ones is refused there.
fn resolve_external_files(
    profile: &MediaProfile,
    files: &[MediaExternalFile],
    roots: &[LockBinding],
) -> Result<Vec<MediaExternalFile>> {
    let mut resolved = files.to_vec();
    for (index, root) in roots.iter().enumerate() {
        if !profile.external_locks.iter().any(|pin| pin.id == root.id) {
            miette::bail!(
                "Profile '{}' has no external lock '{}'.",
                profile.id,
                root.id
            );
        }
        if roots[..index].iter().any(|earlier| earlier.id == root.id) {
            miette::bail!("External root '{}' is given twice.", root.id);
        }
        for required in &profile.required_files {
            let Some(external) = &required.external_input else {
                continue;
            };
            if external.lock_id != root.id
                || files.iter().any(|file| {
                    file.lock_id == external.lock_id && file.file_id == external.file_id
                })
            {
                continue;
            }
            let path = root.path.join(&required.destination);
            if !path.exists() {
                miette::bail!(
                    "External root '{}' has no file '{}'.",
                    root.id,
                    required.destination
                );
            }
            resolved.push(MediaExternalFile {
                lock_id: external.lock_id.clone(),
                file_id: external.file_id.clone(),
                path,
            });
        }
    }
    Ok(resolved)
}

fn parse_lock_binding(raw: &str) -> std::result::Result<LockBinding, String> {
    let (id, path) = raw.split_once('=').ok_or("expected ID=FILE")?;
    if id.is_empty() || path.is_empty() {
        return Err("expected nonempty ID=FILE".into());
    }
    Ok(LockBinding {
        id: id.into(),
        path: PathBuf::from(path),
    })
}

fn parse_external_binding(raw: &str) -> std::result::Result<MediaExternalFile, String> {
    let (identity, path) = raw.split_once('=').ok_or("expected LOCK_ID:FILE_ID=PATH")?;
    let (lock_id, file_id) = identity
        .split_once(':')
        .ok_or("expected LOCK_ID:FILE_ID=PATH")?;
    if lock_id.is_empty() || file_id.is_empty() || path.is_empty() {
        return Err("expected nonempty LOCK_ID:FILE_ID=PATH".into());
    }
    Ok(MediaExternalFile {
        lock_id: lock_id.into(),
        file_id: file_id.into(),
        path: PathBuf::from(path),
    })
}

fn read_regular_bounded(path: &Path) -> Result<Vec<u8>> {
    let file = aros_common::open_regular_file_nofollow(path).map_err(|error| {
        miette::miette!("Cannot open media input '{}': {error}", path.display())
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_INPUT_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            miette::miette!("Cannot read media input '{}': {error}", path.display())
        })?;
    if bytes.len() as u64 > MAX_INPUT_DOCUMENT_BYTES {
        miette::bail!("Media input '{}' exceeds its size limit.", path.display());
    }
    Ok(bytes)
}

fn verify_media_artifact(path: &Path) -> Result<VerifiedMediaArtifact> {
    let iso = path.join("aros-media.iso");
    let raw = path.join("aros-media.img");
    match (iso.exists(), raw.exists()) {
        (true, false) => verify_iso_media_artifact(path),
        (false, true) => verify_fat32_media_artifact(path),
        _ => {
            miette::bail!("Media artifact must contain exactly one supported image format.");
        }
    }
}

fn print_human(operation: &str, result: &VerifiedMediaArtifact) {
    if operation == "verify" {
        aros_common::outputln!(
            "Verified media image: SHA-256 {} ({} bytes, {} files).",
            result.image_sha256,
            result.image_size_bytes,
            result.file_count
        );
    } else {
        aros_common::outputln!("Media artifact: verified image");
        aros_common::outputln!("  Profile:     {}", result.profile_id);
        aros_common::outputln!("  Target:      {}", result.target_preset);
        aros_common::outputln!("  Image SHA:   {}", result.image_sha256);
        aros_common::outputln!("  Image bytes: {}", result.image_size_bytes);
        aros_common::outputln!("  Files:       {}", result.file_count);
    }
}

fn print_json(operation: &str, result: &VerifiedMediaArtifact) -> Result<()> {
    let document = serde_json::json!({
        "format_version": 1,
        "kind": "aros-media-verification",
        "operation": operation,
        "verified": true,
        "format": result.medium,
        "profile_id": result.profile_id,
        "profile_sha256": result.profile_sha256,
        "receipt_sha256": result.receipt_sha256,
        "receipt_origin": result.receipt_origin,
        "build_identity": result.build_identity,
        "target_preset": result.target_preset,
        "external_lock_sha256": result.external_lock_sha256,
        "image_sha256": result.image_sha256,
        "image_size_bytes": result.image_size_bytes,
        "file_count": result.file_count,
        "provenance_authenticated": false,
        "boot_qualified": false,
    });
    print_json_value(&document)
}

fn print_json_value(document: &serde_json::Value) -> Result<()> {
    let encoded = serde_json::to_string_pretty(document)
        .map_err(|error| miette::miette!("Could not encode image verification result: {error}"))?;
    aros_common::outputln!("{encoded}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aros_common::media_receipt::{MediaBuildFile, MediaBuildReceipt, MediaReceiptOrigin};
    use std::fs;

    fn build_args(root: &Path, output: &Path, apply: bool) -> ImageBuildArgs {
        let profile = built_in_media_profiles().unwrap().remove(0).profile;
        let files = profile
            .required_files
            .iter()
            .map(|required| {
                let path = format!("{}.bin", required.role);
                let bytes = required.role.as_bytes();
                fs::write(root.join(&path), bytes).unwrap();
                MediaBuildFile {
                    role: required.role.clone(),
                    path,
                    sha256: aros_common::sha256_bytes(bytes).to_string(),
                    size_bytes: bytes.len() as u64,
                }
            })
            .collect();
        let receipt = MediaBuildReceipt::new(
            MediaReceiptOrigin::Cmake,
            profile.target_preset,
            profile.model,
            profile.transport,
            files,
        )
        .unwrap();
        let receipt_path = root.join("receipt.json");
        fs::write(&receipt_path, serde_json::to_vec(&receipt).unwrap()).unwrap();
        ImageBuildArgs {
            profile: profile.id,
            build_root: root.to_path_buf(),
            receipt: receipt_path,
            source_root: None,
            toolchain_root: None,
            output: output.to_path_buf(),
            lock: Vec::new(),
            external: Vec::new(),
            external_root: Vec::new(),
            apply,
            dry_run: !apply,
            format: ImageOutputFormat::Json,
        }
    }

    #[test]
    fn build_preview_is_read_only_and_apply_publishes_only_new_verified_artifacts() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("inputs");
        fs::create_dir(&root).unwrap();
        let output = temporary.path().join("artifact");
        build(&build_args(&root, &output, false)).unwrap();
        assert!(!output.exists());

        build(&build_args(&root, &output, true)).unwrap();
        let verified = verify_fat32_media_artifact(&output).unwrap();
        assert_eq!(verified.profile_id, "rpi4-uboot-usb-ecm");
        assert_eq!(verified.file_count, 6);
        assert!(build(&build_args(&root, &output, true)).is_err());
    }

    #[test]
    fn rejects_changed_inputs_and_malformed_bindings() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("inputs");
        fs::create_dir(&root).unwrap();
        let output = temporary.path().join("artifact");
        let args = build_args(&root, &output, true);
        fs::write(root.join("config.bin"), b"changed").unwrap();
        assert!(build(&args).is_err());
        assert!(!output.exists());
        assert!(parse_lock_binding("=missing-id").is_err());
        assert!(parse_external_binding("lock=missing-file-id").is_err());
        assert_eq!(
            parse_external_binding("lock:file=/tmp/input")
                .unwrap()
                .file_id,
            "file"
        );
        assert_eq!(
            parse_lock_binding("firmware=/tmp/firmware=v1.toml")
                .unwrap()
                .path,
            PathBuf::from("/tmp/firmware=v1.toml")
        );
    }

    #[test]
    fn an_external_root_supplies_every_locked_file_at_its_place_on_the_medium() {
        let profile = built_in_media_profiles()
            .unwrap()
            .into_iter()
            .find(|entry| entry.profile.id == "rpi5-native-sd")
            .unwrap()
            .profile;
        let locked: Vec<_> = profile
            .required_files
            .iter()
            .filter(|file| file.external_input.is_some())
            .collect();
        let temporary = tempfile::tempdir().unwrap();
        for file in &locked {
            let path = temporary.path().join(&file.destination);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"firmware").unwrap();
        }
        let root = |id: &str| LockBinding {
            id: id.into(),
            path: temporary.path().into(),
        };
        let lock = "raspberry-pi-firmware";
        let resolved = resolve_external_files(&profile, &[], &[root(lock)]).unwrap();
        assert_eq!(resolved.len(), locked.len());

        let single = MediaExternalFile {
            lock_id: lock.into(),
            file_id: resolved[0].file_id.clone(),
            path: "elsewhere".into(),
        };
        let mixed = resolve_external_files(&profile, &[single], &[root(lock)]).unwrap();
        assert_eq!(mixed.len(), locked.len());
        assert_eq!(mixed[0].path, PathBuf::from("elsewhere"));

        assert!(resolve_external_files(&profile, &[], &[root("other")]).is_err());
        assert!(resolve_external_files(&profile, &[], &[root(lock), root(lock)]).is_err());
        fs::remove_file(temporary.path().join("overlays/bcm2712d0.dtbo")).unwrap();
        let error = resolve_external_files(&profile, &[], &[root(lock)])
            .err()
            .unwrap();
        assert!(error.to_string().contains("overlays/bcm2712d0.dtbo"));
    }
}
