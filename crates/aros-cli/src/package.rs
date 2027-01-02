//! Cut of a system tree into operating system packages.
//!
//! `stage` needs neither nxpk nor a key. `pack` runs the nxpk program, which
//! alone knows the package format and reads the signing key.

use crate::observability::{capture_stdout_with_timeout, record_committed_mutation};
use aros_common::file_origins::FileOrigins;
use aros_common::media_receipt::measure_media_build_identity;
use aros_common::media_tree::measure_media_tree;
use aros_common::os_package::{
    BOOT_MENU, BOOT_MENU_LINE, DEFAULT_SLICES, FileList, IndexedPackage, Slices, StageIndex,
    SystemTreeReceipt, compare_stages, cut_tree,
};
use aros_common::{
    AROS_TOOLCHAIN_MANIFEST_FILE, ArosToolchainManifest, AtomicFilePolicy,
    open_regular_file_nofollow, publish_atomic_file, publish_prepared_tree_noclobber, sha256_bytes,
    sha256_file,
};
use clap::{Args, Subcommand};
use miette::{IntoDiagnostic, Result, WrapErr};
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const RECEIPT: &str = "system-tree.json";
const INDEX: &str = "packages.json";
const PACKAGE_TOML: &str = "package.toml";
const FILES_JSON: &str = "files.json";
/// The file list of the developer package has about three megabytes.
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;
const QUERY_TIMEOUT: Duration = Duration::from_mins(1);
const PACK_TIMEOUT: Duration = Duration::from_hours(1);

/// Cut a system tree into packages, then pack them with nxpk.
#[derive(Subcommand)]
pub enum PackageCommand {
    /// Write a list that names the origin of every file of a system tree
    Origins(OriginsArgs),
    /// Assign every file of a system tree to a package and write the lists for nxpk
    Stage(StageArgs),
    /// Pack and sign staged packages with an explicit nxpk program
    Pack(PackArgs),
}

/// Inputs of the list of origins.
#[derive(Args)]
pub struct OriginsArgs {
    /// Build directory of the tree, such as build/pc-x86_64
    #[arg(long, value_name = "DIR")]
    build_dir: PathBuf,
    /// Complete system tree of the finished build
    #[arg(long, value_name = "DIR")]
    tree: PathBuf,
    /// New JSON file; an existing path is refused
    #[arg(long, value_name = "FILE")]
    output: PathBuf,
}

/// Inputs of the cut.
#[derive(Args)]
pub struct StageArgs {
    /// Complete system tree of a finished build
    #[arg(long, value_name = "DIR")]
    tree: PathBuf,
    /// Clean Git source checkout that supplied the build
    #[arg(long, value_name = "DIR")]
    source_root: PathBuf,
    /// Installed, verified cross-toolchain used by the build
    #[arg(long, value_name = "DIR")]
    toolchain_root: PathBuf,
    /// Version of all packages, one to four numbers such as 2026.12.31
    #[arg(long, value_name = "VERSION")]
    package_version: String,
    /// New directory for the staged packages; an existing path is refused
    #[arg(long, value_name = "DIR")]
    output: PathBuf,
    /// Slice file to use instead of the built-in cut
    #[arg(long, value_name = "FILE")]
    slices: Option<PathBuf>,
    /// Result of `aros package origins`; needed for rules by target or source
    #[arg(long, value_name = "FILE")]
    origins: Option<PathBuf>,
    /// Earlier staged result; lists new, removed and moved files against it
    #[arg(long, value_name = "DIR")]
    previous: Option<PathBuf>,
}

/// Inputs of the packing step.
#[derive(Args)]
pub struct PackArgs {
    /// Result of `aros package stage`
    #[arg(long, value_name = "DIR")]
    staged: PathBuf,
    /// The unchanged system tree that was staged
    #[arg(long, value_name = "DIR")]
    tree: PathBuf,
    /// The nxpk program
    #[arg(long, value_name = "FILE")]
    nxpk: PathBuf,
    /// Signing key; only nxpk reads it
    #[arg(long, value_name = "FILE")]
    key: PathBuf,
    /// New directory for the packages; an existing path is refused
    #[arg(long, value_name = "DIR")]
    output: PathBuf,
}

/// Run one package command.
///
/// # Errors
/// Fails before the output directory exists if an input is unusable, a path has
/// not exactly one owner, or nxpk rejects a package.
pub fn run(command: &PackageCommand) -> Result<()> {
    match command {
        PackageCommand::Origins(args) => origins(args),
        PackageCommand::Stage(args) => stage(args),
        PackageCommand::Pack(args) => pack(args),
    }
}

fn origins(args: &OriginsArgs) -> Result<()> {
    refuse_existing(&args.output)?;
    let measured = || {
        measure_media_tree(&args.tree)
            .into_diagnostic()
            .wrap_err_with(|| format!("cannot measure {}", args.tree.display()))
    };
    let tree = measured()?;
    let list = FileOrigins::new(&tree, crate::origins::join(&args.build_dir, &tree)?);
    if measured()?.sha256 != tree.sha256 {
        miette::bail!("The system tree changed while it was read.");
    }
    publish_atomic_file(&args.output, &json(&list)?, AtomicFilePolicy::NoClobber)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot write {}", args.output.display()))?;
    record_committed_mutation();

    let unknown: Vec<_> = list
        .files
        .iter()
        .filter(|file| file.origins.is_empty())
        .collect();
    for file in &unknown {
        aros_common::outputln!("unknown  {}", file.path);
    }
    aros_common::outputln!(
        "Listed {} files, {} of unknown origin: {}",
        list.files.len(),
        unknown.len(),
        args.output.display()
    );
    Ok(())
}

fn stage(args: &StageArgs) -> Result<()> {
    refuse_existing(&args.output)?;
    let slices = match &args.slices {
        Some(path) => Slices::parse(&read_text(path)?).into_diagnostic()?,
        None => Slices::parse(DEFAULT_SLICES).into_diagnostic()?,
    };
    let previous = args.previous.as_deref().map(read_stage).transpose()?;
    let identity = measure_media_build_identity(&args.source_root, &args.toolchain_root)
        .map_err(|error| miette::miette!("Cannot measure the build identity: {error}"))?;
    let manifest = read_document(&args.toolchain_root.join(AROS_TOOLCHAIN_MANIFEST_FILE))?;
    if sha256_bytes(&manifest) != identity.toolchain_manifest_sha256 {
        miette::bail!("The toolchain manifest changed while it was read.");
    }
    let manifest: ArosToolchainManifest = serde_json::from_slice(&manifest).into_diagnostic()?;
    let epoch = commit_time(&args.source_root, &identity.source_commit)?;
    let tree = measure_media_tree(&args.tree)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot measure {}", args.tree.display()))?;
    if let Some(menu) = tree.files.iter().find(|file| file.relative == BOOT_MENU)
        && read_text(&menu.source_path)?.trim_end().lines().last() != Some(BOOT_MENU_LINE)
    {
        miette::bail!(
            "{BOOT_MENU} has to end with this line, or the menu cannot offer the previous boot files:\n{BOOT_MENU_LINE}"
        );
    }
    let receipt = SystemTreeReceipt::new(manifest.target_profile, identity, epoch, &tree);
    let origins = args.origins.as_deref().map(read_document).transpose()?;
    let origins_sha256 = origins.as_deref().map(sha256_bytes);
    let origins = origins
        .map(|bytes| FileOrigins::parse(&bytes, &tree))
        .transpose()
        .into_diagnostic()?;
    let cut = cut_tree(
        &slices,
        &tree,
        origins.as_ref(),
        &receipt,
        &args.package_version,
    )
    .into_diagnostic()?;

    let staging = staging_beside(&args.output)?;
    let mut indexed = Vec::with_capacity(cut.packages.len());
    for package in &cut.packages {
        let directory = staging.path().join(&package.name);
        fs::create_dir(&directory).into_diagnostic()?;
        let files = json(&package.files)?;
        fs::write(directory.join(PACKAGE_TOML), &package.package_toml).into_diagnostic()?;
        fs::write(directory.join(FILES_JSON), &files).into_diagnostic()?;
        indexed.push(IndexedPackage {
            name: package.name.clone(),
            entry_count: package.files.entries.len(),
            package_toml_sha256: sha256_bytes(package.package_toml.as_bytes()),
            files_json_sha256: sha256_bytes(&files),
        });
    }
    let receipt = json(&receipt)?;
    let index = StageIndex::new(
        &args.package_version,
        sha256_bytes(&receipt),
        &slices,
        origins_sha256,
        indexed,
        cut.excluded.clone(),
    );
    fs::write(staging.path().join(RECEIPT), &receipt).into_diagnostic()?;
    fs::write(staging.path().join(INDEX), json(&index)?).into_diagnostic()?;
    publish_prepared_tree_noclobber(staging.path(), &args.output).into_diagnostic()?;
    record_committed_mutation();

    for package in &index.packages {
        aros_common::outputln!("{:>7}  {}", package.entry_count, package.name);
    }
    for path in &cut.excluded {
        aros_common::outputln!("excluded {}: {}", path.path, path.reason);
    }
    if let Some((_, previous)) = previous {
        aros_common::output!("{}", compare_stages(&previous, &cut.packages));
    }
    aros_common::outputln!(
        "Staged {} packages with {} files: {}",
        index.packages.len(),
        tree.files.len(),
        args.output.display()
    );
    Ok(())
}

fn pack(args: &PackArgs) -> Result<()> {
    refuse_existing(&args.output)?;
    let (index, _) = read_stage(&args.staged)?;
    let receipt = read_document(&args.staged.join(RECEIPT))?;
    if sha256_bytes(&receipt) != index.receipt_sha256 {
        miette::bail!("{RECEIPT} does not belong to {INDEX}.");
    }
    let receipt = SystemTreeReceipt::parse(&receipt).into_diagnostic()?;
    let nxpk = args.nxpk.canonicalize().into_diagnostic()?;
    let nxpk_version = check_nxpk(&nxpk)?;
    let root = args.tree.canonicalize().into_diagnostic()?;
    let measured = || measure_media_tree(&root).into_diagnostic();
    if measured()?.sha256 != receipt.tree_sha256 {
        miette::bail!("The system tree changed since it was staged.");
    }

    let staging = staging_beside(&args.output)?;
    let mut failures = Vec::new();
    for package in &index.packages {
        let directory = args.staged.join(&package.name);
        let file = format!("{}-{}.nxpk", package.name, index.version);
        let mut command = Command::new(&nxpk);
        command
            .arg("pack")
            .arg(&directory)
            .arg(assignment("KEY", &args.key))
            .arg(assignment("ROOT", &root))
            .arg(assignment("FILES", &directory.join(FILES_JSON)))
            .arg("ROLE=builder")
            .arg(assignment("OUT", &staging.path().join(file)))
            .env("SOURCE_DATE_EPOCH", receipt.source_date_epoch.to_string());
        let description = format!("packing {}", package.name);
        if let Err(error) = capture_stdout_with_timeout(&mut command, &description, PACK_TIMEOUT) {
            failures.push(error.to_string());
        }
    }
    if !failures.is_empty() {
        miette::bail!(
            "nxpk rejected {} package(s):\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
    if measured()?.sha256 != receipt.tree_sha256 {
        miette::bail!("The system tree changed while it was packed.");
    }
    let mut sums = String::new();
    for package in &index.packages {
        let file = format!("{}-{}.nxpk", package.name, index.version);
        let digest = sha256_file(&staging.path().join(&file))
            .into_diagnostic()
            .wrap_err_with(|| format!("nxpk wrote no {file}"))?;
        writeln!(sums, "{}  {file}", digest.digest).into_diagnostic()?;
    }
    fs::write(staging.path().join("SHA256SUMS"), &sums).into_diagnostic()?;
    publish_prepared_tree_noclobber(staging.path(), &args.output).into_diagnostic()?;
    record_committed_mutation();
    aros_common::output!("{sums}");
    aros_common::outputln!(
        "Packed {} packages with nxpk {nxpk_version}: {}",
        index.packages.len(),
        args.output.display()
    );
    Ok(())
}

/// The staged documents have format version 1, which nxpk reads since 0.0.0.
/// Nothing is released yet, so the next minor version has to be checked again.
fn check_nxpk(nxpk: &Path) -> Result<String> {
    let mut command = Command::new(nxpk);
    command.arg("version");
    let text = capture_stdout_with_timeout(&mut command, "nxpk version", QUERY_TIMEOUT)?;
    let version = text.trim().strip_prefix("nxpk ").unwrap_or_default();
    if !version.starts_with("0.0.") {
        miette::bail!(
            "'{}' is no supported nxpk: expected version 0.0, got '{}'.",
            nxpk.display(),
            text.trim()
        );
    }
    Ok(version.to_string())
}

fn assignment(key: &str, path: &Path) -> std::ffi::OsString {
    let mut text = std::ffi::OsString::from(key);
    text.push("=");
    text.push(path);
    text
}

/// Reads the index and the file lists of a staged result.
fn read_stage(directory: &Path) -> Result<(StageIndex, Vec<(String, FileList)>)> {
    let index = StageIndex::parse(&read_document(&directory.join(INDEX))?).into_diagnostic()?;
    let mut lists = Vec::with_capacity(index.packages.len());
    for package in &index.packages {
        let directory = directory.join(&package.name);
        let files = read_document(&directory.join(FILES_JSON))?;
        let manifest = read_document(&directory.join(PACKAGE_TOML))?;
        if sha256_bytes(&files) != package.files_json_sha256
            || sha256_bytes(&manifest) != package.package_toml_sha256
        {
            miette::bail!("{} changed since it was staged.", directory.display());
        }
        lists.push((
            package.name.clone(),
            FileList::parse(&files).into_diagnostic()?,
        ));
    }
    Ok((index, lists))
}

fn commit_time(source_root: &Path, commit: &str) -> Result<u64> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(source_root)
        .args(["show", "-s", "--format=%ct", commit]);
    capture_stdout_with_timeout(&mut command, "git show", QUERY_TIMEOUT)?
        .parse()
        .into_diagnostic()
        .wrap_err("cannot read the time of the source commit")
}

fn refuse_existing(output: &Path) -> Result<()> {
    if fs::symlink_metadata(output).is_ok() {
        miette::bail!("Output already exists: {}", output.display());
    }
    Ok(())
}

/// A private directory beside the output, removed unless it is published.
fn staging_beside(output: &Path) -> Result<tempfile::TempDir> {
    let parent = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".aros-package-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The published result is an ordinary directory.
        builder.permissions(fs::Permissions::from_mode(0o755));
    }
    builder
        .tempdir_in(parent)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot write to {}", parent.display()))
}

fn json(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value).into_diagnostic()?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn read_text(path: &Path) -> Result<String> {
    String::from_utf8(read_document(path)?)
        .into_diagnostic()
        .wrap_err_with(|| path.display().to_string())
}

fn read_document(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_regular_file_nofollow(path)
        .and_then(|file| file.take(MAX_DOCUMENT_BYTES + 1).read_to_end(&mut bytes))
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot read {}", path.display()))?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        miette::bail!("{} is too large.", path.display());
    }
    Ok(bytes)
}
