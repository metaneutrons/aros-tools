//! Cut of a system tree into operating system packages.
//!
//! The package format, the signature and the packing belong to `nxpk`. This
//! module assigns every file and every empty directory of a built `SYS:` tree to
//! one package and writes the two documents that `nxpk pack` reads for it.

use crate::Sha256Digest;
use crate::file_origins::{FileOrigins, Origin};
use crate::media_receipt::MediaBuildIdentity;
use crate::media_tree::MediaTreeInventory;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Version of the slice file, the receipt and the index this module knows.
pub const FORMAT_VERSION: u32 = 1;
/// The cut `aros-tools` uses unless another slice file is named.
pub const DEFAULT_SLICES: &str = include_str!("../../../profiles/os-packages-v1.toml");

/// Path of the boot menu that nxpk extends.
pub const BOOT_MENU: &str = "boot/grub/grub.cfg";
/// Last line of the boot menu. With it the menu offers the previous boot files.
pub const BOOT_MENU_LINE: &str =
    "if [ -f /System/NXPK/Boot/menu.cfg ]; then source /System/NXPK/Boot/menu.cfg; fi";

const RECEIPT_KIND: &str = "aros-system-tree";
const INDEX_KIND: &str = "aros-package-stage";
/// Longest name `nxpk` stores, in Latin-1 bytes.
const MAX_SEGMENT: usize = 107;

/// Reason why a tree cannot be cut into packages.
#[derive(Debug, thiserror::Error)]
pub enum OsPackageError {
    /// The slice file is damaged or contradicts itself.
    #[error("slice file: {0}")]
    Slices(String),
    /// A value that comes from the command line or the build is not usable.
    #[error("{0}")]
    Input(String),
    /// Paths of the tree without exactly one owner, one per line.
    #[error("{count} path(s) of the system tree cannot be assigned:\n{list}")]
    Paths {
        /// Number of reported paths.
        count: usize,
        /// Every path with its reason.
        list: String,
    },
    /// A staged document is damaged or of an unknown version.
    #[error("{0}")]
    Document(String),
}

type Result<T> = std::result::Result<T, OsPackageError>;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SliceFile {
    format_version: u32,
    license: String,
    #[serde(rename = "package")]
    packages: Vec<Slice>,
    #[serde(default)]
    exclude: Vec<Exclusion>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Slice {
    name: String,
    summary: String,
    license: Option<String>,
    #[serde(default)]
    essential: bool,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    drawers: Vec<String>,
    /// Metatargets whose files belong to the package.
    #[serde(default)]
    targets: Vec<String>,
    /// Directories of the source tree, with everything below them, whose recipes
    /// make files of the package.
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    files: Vec<FileRule>,
    #[serde(default)]
    config: Vec<String>,
    #[serde(default)]
    seed: Vec<String>,
    #[serde(default)]
    merge: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRule {
    paths: Vec<String>,
    reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Exclusion {
    path: String,
    reason: String,
}

/// Owner of a rule: a package by position, or an entry of the exclude list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Package(usize),
    Excluded(usize),
}

/// A checked slice file.
#[derive(Debug, Clone)]
pub struct Slices {
    file: SliceFile,
    sha256: Sha256Digest,
    drawers: Rules,
    files: Rules,
    targets: Rules,
    sources: Rules,
}

type Rules = BTreeMap<String, BTreeSet<Owner>>;

impl Slices {
    /// Reads and checks a slice file.
    ///
    /// # Errors
    /// Refuses unknown fields and versions, unusable names and paths, rules
    /// for single files without a reason, and packages that require an unknown
    /// package.
    pub fn parse(text: &str) -> Result<Self> {
        let file: SliceFile = toml::from_str(text)
            .map_err(|error| OsPackageError::Slices(error.to_string().trim_end().into()))?;
        if file.format_version != FORMAT_VERSION {
            return Err(slices(format!(
                "format_version {} is not supported",
                file.format_version
            )));
        }
        let names: BTreeSet<&str> = file.packages.iter().map(|p| p.name.as_str()).collect();
        if names.is_empty() || names.len() != file.packages.len() {
            return Err(slices("needs packages with different names"));
        }
        let mut drawers = Rules::new();
        let mut files = Rules::new();
        let mut targets = Rules::new();
        let mut sources = Rules::new();
        for (position, package) in file.packages.iter().enumerate() {
            check_package(package, &names)?;
            let owner = Owner::Package(position);
            for path in &package.drawers {
                drawers.entry(rule_path(path)?).or_default().insert(owner);
            }
            for target in &package.targets {
                if target.is_empty() || target.contains(char::is_whitespace) {
                    return Err(slices(format!("'{target}' is not a metatarget")));
                }
                targets.entry(target.clone()).or_default().insert(owner);
            }
            for source in &package.sources {
                // The case of these names counts, unlike on AmigaDOS.
                rule_path(source)?;
                sources.entry(source.clone()).or_default().insert(owner);
            }
            for rule in &package.files {
                if rule.reason.trim().is_empty() {
                    return Err(slices(format!(
                        "{}: a rule for single files needs a reason",
                        package.name
                    )));
                }
                for path in &rule.paths {
                    files.entry(rule_path(path)?).or_default().insert(owner);
                }
            }
        }
        for (position, exclusion) in file.exclude.iter().enumerate() {
            if exclusion.reason.trim().is_empty() {
                return Err(slices(format!("{}: needs a reason", exclusion.path)));
            }
            let key = rule_path(&exclusion.path)?;
            let owner = Owner::Excluded(position);
            files.entry(key.clone()).or_default().insert(owner);
            drawers.entry(key).or_default().insert(owner);
        }
        Ok(Self {
            sha256: crate::sha256_bytes(text.as_bytes()),
            file,
            drawers,
            files,
            targets,
            sources,
        })
    }

    /// Whether the cut needs the origins of the files.
    #[must_use]
    pub const fn need_origins(&self) -> bool {
        !self.targets.is_empty() || !self.sources.is_empty()
    }

    /// Owners by the most specific rule for a folded path. A rule for the single
    /// file comes first, then one for the metatarget, for the longest source
    /// directory and for the longest drawer.
    fn owners(&self, key: &str, is_file: bool, origins: &[Origin]) -> BTreeSet<Owner> {
        if is_file && let Some(owners) = self.files.get(key) {
            return owners.clone();
        }
        // A file several recipes make belongs to the packages of all of them.
        let by_target: BTreeSet<Owner> = origins
            .iter()
            .filter_map(|origin| self.targets.get(origin.target.as_ref()?))
            .flatten()
            .copied()
            .collect();
        if !by_target.is_empty() {
            return by_target;
        }
        let by_source: BTreeSet<Owner> = origins
            .iter()
            .filter_map(|origin| nearest(&self.sources, origin.source.as_deref()?))
            .flatten()
            .copied()
            .collect();
        if !by_source.is_empty() {
            return by_source;
        }
        let drawer = if is_file {
            key.rsplit_once('/').map(|(drawer, _)| drawer)
        } else {
            Some(key)
        };
        drawer
            .and_then(|drawer| nearest(&self.drawers, drawer))
            .cloned()
            .unwrap_or_default()
    }

    fn describe(&self, owner: Owner) -> &str {
        match owner {
            Owner::Package(position) => &self.file.packages[position].name,
            Owner::Excluded(_) => "the exclude list",
        }
    }
}

/// The rule for a directory or for the longest directory above it.
fn nearest<'a>(rules: &'a Rules, directory: &str) -> Option<&'a BTreeSet<Owner>> {
    rules.get(directory).or_else(|| {
        directory
            .rmatch_indices('/')
            .find_map(|(end, _)| rules.get(&directory[..end]))
    })
}

fn check_package(package: &Slice, names: &BTreeSet<&str>) -> Result<()> {
    let name = &package.name;
    let valid_name = name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !valid_name {
        return Err(slices(format!("'{name}' is not a package name")));
    }
    if let Some(unknown) = package
        .requires
        .iter()
        .find(|required| *required == name || !names.contains(required.as_str()))
    {
        return Err(slices(format!("{name}: cannot require '{unknown}'")));
    }
    let mut kinds = BTreeSet::new();
    for path in [&package.config, &package.seed, &package.merge]
        .into_iter()
        .flatten()
    {
        if !kinds.insert(rule_path(path)?) {
            return Err(slices(format!("{name}: {path} has two kinds")));
        }
    }
    Ok(())
}

fn slices(message: impl Into<String>) -> OsPackageError {
    OsPackageError::Slices(message.into())
}

fn rule_path(path: &str) -> Result<String> {
    amiga_path(path).map_err(|reason| slices(format!("'{path}' {reason}")))
}

/// Folds a path as `ToLower()` of `utility.library` does, after checking that
/// AmigaDOS can store it.
fn amiga_path(path: &str) -> std::result::Result<String, &'static str> {
    for segment in path.split('/') {
        if matches!(segment, "" | "." | "..") {
            return Err("is not a relative path");
        }
        if segment.chars().any(|c| c > '\u{FF}') {
            return Err("has a character outside Latin-1");
        }
        if segment
            .chars()
            .any(|c| c.is_control() || matches!(c, ':' | '\\'))
        {
            return Err("has a character AmigaDOS cannot store");
        }
        if segment.chars().count() > MAX_SEGMENT {
            return Err("has a name of more than 107 characters");
        }
    }
    Ok(path
        .chars()
        .map(|c| match c {
            'A'..='Z' => c.to_ascii_lowercase(),
            '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{DE}' => {
                char::from_u32(u32::from(c) + 0x20).unwrap_or(c)
            }
            _ => c,
        })
        .collect())
}

/// Facts about the system tree of one build, without any image profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemTreeReceipt {
    format_version: u32,
    kind: String,
    /// Profile of the toolchain that built the tree, such as `pc-x86_64`.
    pub target_profile: String,
    /// Source and toolchain of the build.
    pub build_identity: MediaBuildIdentity,
    /// Time of the source commit in seconds since 1970.
    pub source_date_epoch: u64,
    /// ABI period of the build, or `null` while AROS does not define one.
    pub abi_epoch: Option<String>,
    /// Digest of the Developer SDK, or `null` if the build does not name one.
    pub sdk_sha256: Option<Sha256Digest>,
    /// Digest over all paths, sizes and contents.
    pub tree_sha256: Sha256Digest,
    /// Number of files in the tree.
    pub file_count: usize,
    /// Number of directories in the tree.
    pub directory_count: usize,
}

impl SystemTreeReceipt {
    /// Records a measured tree.
    #[must_use]
    pub fn new(
        target_profile: String,
        build_identity: MediaBuildIdentity,
        source_date_epoch: u64,
        tree: &MediaTreeInventory,
    ) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            kind: RECEIPT_KIND.into(),
            target_profile,
            build_identity,
            source_date_epoch,
            abi_epoch: None,
            sdk_sha256: None,
            tree_sha256: tree.sha256.clone(),
            file_count: tree.files.len(),
            directory_count: tree.directories.len(),
        }
    }

    /// Reads a receipt.
    ///
    /// # Errors
    /// Refuses unknown fields, kinds and versions.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let receipt: Self = document(bytes, "system tree receipt")?;
        known(receipt.format_version, &receipt.kind, RECEIPT_KIND)?;
        Ok(receipt)
    }

    /// The system the packages are for, in the notation of `nxpk`.
    ///
    /// # Errors
    /// Refuses a profile without such a system.
    pub fn package_target(&self) -> Result<&'static str> {
        // Upstream master is ABI-v1 on every target.
        match self.target_profile.as_str() {
            "pc-x86_64" => Ok("aros-x86_64-abiv1"),
            "rpi-aarch64" => Ok("aros-aarch64-abiv1"),
            "arm-raspi" => Ok("aros-armhf-abiv1"),
            "rv32-esp32p4" => Ok("aros-riscv32-abiv1"),
            "opensbi-riscv64" => Ok("aros-riscv64-abiv1"),
            other => Err(OsPackageError::Input(format!(
                "no package target is known for the profile '{other}'"
            ))),
        }
    }

    /// Names this build. It is equal in all packages of a release.
    #[must_use]
    pub fn package_identity(&self) -> String {
        format!(
            "{}-{}",
            self.build_identity.source_commit,
            self.tree_sha256.as_str()
        )
    }
}

fn document<T: for<'de> Deserialize<'de>>(bytes: &[u8], what: &str) -> Result<T> {
    serde_json::from_slice(bytes)
        .map_err(|error| OsPackageError::Document(format!("invalid {what}: {error}")))
}

fn known(version: u32, kind: &str, expected: &str) -> Result<()> {
    if version == FORMAT_VERSION && kind == expected {
        return Ok(());
    }
    Err(OsPackageError::Document(format!(
        "unsupported {expected} document: kind '{kind}', format_version {version}"
    )))
}

/// `files.json` of one package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileList {
    format_version: u32,
    /// Entries in the order of their folded paths.
    pub entries: Vec<ListedEntry>,
}

impl FileList {
    /// Reads a file list.
    ///
    /// # Errors
    /// Refuses unknown fields and versions.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let list: Self = document(bytes, "file list")?;
        if list.format_version != FORMAT_VERSION {
            return Err(OsPackageError::Document(format!(
                "unsupported file list: format_version {}",
                list.format_version
            )));
        }
        Ok(list)
    }
}

/// One line of `files.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum ListedEntry {
    /// A file with its place in the package and in the tree.
    File {
        /// Path in the package.
        path: String,
        /// Path below the root given to `nxpk pack`.
        source: String,
    },
    /// An empty directory.
    Directory {
        /// Path in the package.
        path: String,
    },
}

impl ListedEntry {
    /// Path in the package.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            Self::File { path, .. } | Self::Directory { path } => path,
        }
    }
}

#[derive(Serialize)]
struct PackageToml<'a> {
    format_version: u32,
    package: PackageTable<'a>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    dependencies: BTreeMap<&'a str, String>,
    #[serde(skip_serializing_if = "ConfigTable::is_empty")]
    config: ConfigTable,
}

#[derive(Serialize)]
struct PackageTable<'a> {
    name: &'a str,
    version: &'a str,
    kind: &'static str,
    target: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    abi_epoch: Option<&'a str>,
    build_identity: String,
    summary: &'a str,
    license: &'a str,
    essential: bool,
}

#[derive(Serialize)]
struct ConfigTable {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    seed_files: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    merge: Vec<String>,
}

impl ConfigTable {
    const fn is_empty(&self) -> bool {
        self.files.is_empty() && self.seed_files.is_empty() && self.merge.is_empty()
    }
}

/// The two documents of one package.
#[derive(Debug, Clone)]
pub struct StagedPackage {
    /// Name of the package and of its directory.
    pub name: String,
    /// Content of `package.toml`.
    pub package_toml: String,
    /// Content of `files.json`.
    pub files: FileList,
}

/// A path that goes into no package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExcludedPath {
    /// Path in the tree.
    pub path: String,
    /// Reason from the slice file.
    pub reason: String,
}

/// Result of the cut.
#[derive(Debug, Clone)]
pub struct Cut {
    /// Packages in the order of the slice file, without empty ones.
    pub packages: Vec<StagedPackage>,
    /// Files and empty directories on the exclude list.
    pub excluded: Vec<ExcludedPath>,
}

/// Assigns a measured tree to packages.
///
/// # Errors
/// Names every path that no rule covers, that two rules of the same rank claim,
/// that exists twice on AmigaDOS or that AmigaDOS cannot store. Refuses rules for
/// metatargets or source directories without `origins`.
pub fn cut_tree(
    slices: &Slices,
    tree: &MediaTreeInventory,
    origins: Option<&FileOrigins>,
    receipt: &SystemTreeReceipt,
    version: &str,
) -> Result<Cut> {
    check_version(version)?;
    if slices.need_origins() && origins.is_none() {
        return Err(OsPackageError::Input(
            "the slice file has rules for targets or sources, which need the origins of the files"
                .into(),
        ));
    }
    let mut assignment = Assignment {
        slices,
        origins: origins.map_or_default(FileOrigins::by_path),
        seen: BTreeMap::new(),
        entries: vec![BTreeMap::new(); slices.file.packages.len()],
        excluded: Vec::new(),
        problems: Vec::new(),
    };
    // A directory needs an entry of its own only if nothing below it has one.
    let mut filled: BTreeSet<&str> = BTreeSet::new();
    for file in &tree.files {
        if assignment.assign(&file.relative, true) {
            filled.extend(parents(&file.relative));
        }
    }
    // Sorted lists name a directory before its children, so this starts below.
    for directory in tree.directories.iter().rev() {
        if !filled.contains(directory.as_str()) && assignment.assign(directory, false) {
            filled.extend(parents(directory));
        }
    }
    let Assignment {
        entries,
        mut excluded,
        mut problems,
        ..
    } = assignment;
    if !problems.is_empty() {
        problems.sort();
        return Err(OsPackageError::Paths {
            count: problems.len(),
            list: problems.join("\n"),
        });
    }
    excluded.sort_by(|a, b| a.path.cmp(&b.path));
    let packages = stage_packages(slices, entries, receipt, version)?;
    Ok(Cut { packages, excluded })
}

fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(end, _)| &path[..end])
}

struct Assignment<'a> {
    slices: &'a Slices,
    origins: BTreeMap<&'a str, &'a [Origin]>,
    /// Folded paths with the spelling of the tree.
    seen: BTreeMap<String, &'a str>,
    /// Entries of each package by folded path.
    entries: Vec<BTreeMap<String, ListedEntry>>,
    excluded: Vec<ExcludedPath>,
    problems: Vec<String>,
}

impl<'a> Assignment<'a> {
    /// Gives one path to its owner. Returns whether its parents are accounted
    /// for, which is not the case if the path is on the exclude list.
    fn assign(&mut self, path: &'a str, is_file: bool) -> bool {
        let key = match amiga_path(path) {
            Ok(key) => key,
            Err(reason) => {
                self.problems.push(format!("{path}: {reason}"));
                return true;
            }
        };
        if let Some(earlier) = self.seen.insert(key.clone(), path) {
            let problem = format!("{path}: same name as {earlier} on AmigaDOS");
            self.problems.push(problem);
            return true;
        }
        let origins = self.origins.get(path).copied().unwrap_or_default();
        let owners: Vec<Owner> = self
            .slices
            .owners(&key, is_file, origins)
            .into_iter()
            .collect();
        match owners.as_slice() {
            [] => self.problems.push(format!("{path}: no rule covers it")),
            [Owner::Package(position)] => {
                let path = path.to_string();
                let entry = if is_file {
                    ListedEntry::File {
                        source: path.clone(),
                        path,
                    }
                } else {
                    ListedEntry::Directory { path }
                };
                self.entries[*position].insert(key, entry);
            }
            [Owner::Excluded(position)] => {
                self.excluded.push(ExcludedPath {
                    path: path.to_string(),
                    reason: self.slices.file.exclude[*position].reason.clone(),
                });
                return false;
            }
            several => {
                let names: Vec<_> = several.iter().map(|o| self.slices.describe(*o)).collect();
                let problem = format!("{path}: claimed by {}", names.join(" and "));
                self.problems.push(problem);
            }
        }
        true
    }
}

fn stage_packages(
    slices: &Slices,
    entries: Vec<BTreeMap<String, ListedEntry>>,
    receipt: &SystemTreeReceipt,
    version: &str,
) -> Result<Vec<StagedPackage>> {
    let filled: BTreeSet<&str> = slices
        .file
        .packages
        .iter()
        .zip(&entries)
        .filter(|(_, entries)| !entries.is_empty())
        .map(|(package, _)| package.name.as_str())
        .collect();
    let mut packages = Vec::new();
    for (package, entries) in slices.file.packages.iter().zip(entries) {
        if entries.is_empty() {
            continue;
        }
        if let Some(missing) = package
            .requires
            .iter()
            .find(|required| !filled.contains(required.as_str()))
        {
            return Err(OsPackageError::Input(format!(
                "{} requires {missing}, but the tree has no file for it",
                package.name
            )));
        }
        // Rules name files that only some builds have.
        let present = |paths: &'_ [String]| -> Result<Vec<String>> {
            let mut found = Vec::new();
            for path in paths {
                if let Some(ListedEntry::File { path, .. }) = entries.get(&rule_path(path)?) {
                    found.push(path.clone());
                }
            }
            Ok(found)
        };
        let document = PackageToml {
            format_version: FORMAT_VERSION,
            package: PackageTable {
                name: &package.name,
                version,
                kind: "system",
                target: receipt.package_target()?,
                abi_epoch: receipt.abi_epoch.as_deref(),
                build_identity: receipt.package_identity(),
                summary: &package.summary,
                license: package.license.as_ref().unwrap_or(&slices.file.license),
                essential: package.essential,
            },
            dependencies: package
                .requires
                .iter()
                .map(|name| (name.as_str(), format!("={version}")))
                .collect(),
            config: ConfigTable {
                files: present(&package.config)?,
                seed_files: present(&package.seed)?,
                merge: present(&package.merge)?,
            },
        };
        packages.push(StagedPackage {
            name: package.name.clone(),
            package_toml: toml::to_string(&document)
                .map_err(|error| OsPackageError::Document(error.to_string()))?,
            files: FileList {
                format_version: FORMAT_VERSION,
                entries: entries.into_values().collect(),
            },
        });
    }
    Ok(packages)
}

fn check_version(version: &str) -> Result<()> {
    let numbers: Vec<_> = version.split('.').collect();
    let valid = numbers.len() <= 4
        && numbers.iter().all(|number| {
            number.bytes().all(|b| b.is_ascii_digit())
                && number.parse::<u32>().is_ok()
                && (*number == "0" || !number.starts_with('0'))
        });
    if valid {
        return Ok(());
    }
    Err(OsPackageError::Input(format!(
        "'{version}' is not a package version: use one to four numbers without leading zeros, such as 2026.12.31"
    )))
}

/// `packages.json`, which binds the staged documents to the measured tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageIndex {
    format_version: u32,
    kind: String,
    /// Version of all packages.
    pub version: String,
    /// Digest of the receipt file beside the index.
    pub receipt_sha256: Sha256Digest,
    /// Digest of the slice file.
    pub slices_sha256: Sha256Digest,
    /// Digest of the list of origins, if the cut used one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origins_sha256: Option<Sha256Digest>,
    /// Staged packages.
    pub packages: Vec<IndexedPackage>,
    /// Paths that go into no package.
    pub excluded: Vec<ExcludedPath>,
}

/// One package of the index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexedPackage {
    /// Name of the package and of its directory.
    pub name: String,
    /// Number of files and empty directories.
    pub entry_count: usize,
    /// Digest of `package.toml`.
    pub package_toml_sha256: Sha256Digest,
    /// Digest of `files.json`.
    pub files_json_sha256: Sha256Digest,
}

impl StageIndex {
    /// Describes staged packages.
    #[must_use]
    pub fn new(
        version: &str,
        receipt_sha256: Sha256Digest,
        slices: &Slices,
        origins_sha256: Option<Sha256Digest>,
        packages: Vec<IndexedPackage>,
        excluded: Vec<ExcludedPath>,
    ) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            kind: INDEX_KIND.into(),
            version: version.into(),
            receipt_sha256,
            slices_sha256: slices.sha256.clone(),
            origins_sha256,
            packages,
            excluded,
        }
    }

    /// Reads an index.
    ///
    /// # Errors
    /// Refuses unknown fields, kinds and versions, and names that are no
    /// directory of the staged result.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let index: Self = document(bytes, "package index")?;
        known(index.format_version, &index.kind, INDEX_KIND)?;
        check_version(&index.version)?;
        for package in &index.packages {
            if package.name.contains('/') || amiga_path(&package.name).is_err() {
                return Err(OsPackageError::Document(format!(
                    "package index names '{}'",
                    package.name
                )));
            }
        }
        Ok(index)
    }
}

/// Lists new, removed and moved entries against an earlier staged result. Both
/// sides are pairs of package name and file list.
#[must_use]
pub fn compare_stages(earlier: &[(String, FileList)], current: &[StagedPackage]) -> String {
    let mut owners: BTreeMap<&str, (Option<&str>, Option<&str>)> = BTreeMap::new();
    for (name, list) in earlier {
        for entry in &list.entries {
            owners.entry(entry.path()).or_default().0 = Some(name);
        }
    }
    for package in current {
        for entry in &package.files.entries {
            owners.entry(entry.path()).or_default().1 = Some(&package.name);
        }
    }
    let mut report = String::new();
    for (path, change) in owners {
        // Writing to a String cannot fail.
        let _ = match change {
            (None, Some(owner)) => writeln!(report, "new      {owner}: {path}"),
            (Some(owner), None) => writeln!(report, "removed  {owner}: {path}"),
            (Some(old), Some(new)) if old != new => {
                writeln!(report, "moved    {old} -> {new}: {path}")
            }
            _ => Ok(()),
        };
    }
    report
}

#[cfg(test)]
#[path = "os_package_tests.rs"]
mod tests;
