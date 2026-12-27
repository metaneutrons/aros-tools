//! Closed, source-owned input declarations for the native toolchain producer.
//!
//! A source lock is not an instruction to download or execute anything.  It
//! describes the payload closure that later M2/M3 phases must acquire and
//! revalidate through `aros-fetch`.  Keeping this parser here prevents a
//! second, drift-prone lock interpretation in the CLI or workflow.

use std::collections::{BTreeMap, BTreeSet};

use aros_common::{sha256_bytes, validate_gnu_compiler_versions, Sha256Digest};
use serde::{Deserialize, Deserializer};
use url::Url;

use crate::recipe::safe_relative_path;
use crate::{ContractError, Recipe};

const MAX_PAYLOADS: usize = 1024;
const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// One semantically valid source-lock v2 or v3 document.
#[derive(Debug, Clone)]
pub struct SourceLock(Record, Sha256Digest);

/// A declared archive whose exact bytes must be present in a verified cache.
#[derive(Debug, Clone, Copy)]
pub struct Payload<'a> {
    filename: &'a str,
    url: &'a str,
    sha256: &'a Sha256Digest,
    size: u64,
}

/// One source component recorded in the SPDX material relationship graph.
#[derive(Debug, Clone, Copy)]
pub struct SourceComponent<'a> {
    component: &'a str,
    version: &'a str,
    purpose: &'a SourcePurpose,
    patches: &'a [String],
    payload: Payload<'a>,
}

impl<'a> SourceComponent<'a> {
    /// Producer-declared component name.
    #[must_use]
    pub const fn component(self) -> &'a str {
        self.component
    }

    /// Producer-declared component version.
    #[must_use]
    pub const fn version(self) -> &'a str {
        self.version
    }

    /// Role of this source in the native toolchain build.
    #[must_use]
    pub const fn purpose(self) -> SourcePurpose {
        *self.purpose
    }

    /// Source-root-relative paths of the AROS patches for this source.
    #[must_use]
    pub const fn patches(self) -> &'a [String] {
        self.patches
    }

    /// Exact downloaded source payload.
    #[must_use]
    pub const fn payload(self) -> Payload<'a> {
        self.payload
    }
}

impl<'a> Payload<'a> {
    /// Portable basename selected by the lock.
    #[must_use]
    pub const fn filename(self) -> &'a str {
        self.filename
    }

    /// Exact HTTPS origin selected by the source lock.
    #[must_use]
    pub const fn url(self) -> &'a str {
        self.url
    }

    /// Required SHA-256 digest.
    #[must_use]
    pub const fn sha256(self) -> &'a Sha256Digest {
        self.sha256
    }

    /// Required byte length.
    #[must_use]
    pub const fn size(self) -> u64 {
        self.size
    }
}

/// One isolated pure-Python package declaration.
#[derive(Debug, Clone)]
pub struct HostPythonPackage {
    name: String,
    version: String,
    filename: String,
    url: String,
    sha256: Sha256Digest,
    size: u64,
    source_root: String,
    python_path: String,
}

impl HostPythonPackage {
    /// Import/module name declared by the selected source contract.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Package version as declared by the lock.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Exact archive payload contract.
    #[must_use]
    pub fn payload(&self) -> Payload<'_> {
        Payload {
            filename: &self.filename,
            url: &self.url,
            sha256: &self.sha256,
            size: self.size,
        }
    }

    /// Expected archive top-level directory.
    #[must_use]
    pub fn source_root(&self) -> &str {
        &self.source_root
    }

    /// Import root below [`Self::source_root`].
    #[must_use]
    pub fn python_path(&self) -> &str {
        &self.python_path
    }
}

impl SourceLock {
    /// Parse and close a supported source-lock schema without accessing the
    /// network or the filesystem.
    ///
    /// # Errors
    ///
    /// Returns AX0101 for invalid/ambiguous source declarations.  The parser
    /// deliberately does not trust a schema file from an input checkout: the
    /// supported schema and semantic invariants are part of this binary.
    pub fn parse(input: &[u8]) -> Result<Self, ContractError> {
        if input.len() > crate::canonical::MAX_DOCUMENT_BYTES {
            return Err(ContractError::invalid("source lock exceeds 1 MiB"));
        }
        let record: Record = serde_json::from_slice(input).map_err(|_| {
            ContractError::invalid("invalid or unsupported closed source-lock document")
        })?;
        if record.schema == Schema::V2 && record.family == CompilerFamily::Gnu {
            return Err(ContractError::invalid("invalid source-lock-v2 document"));
        }
        validate(&record)?;
        Ok(Self(record, sha256_bytes(input)))
    }

    /// Digest of the exact parsed document bytes, not a reserialization.
    #[must_use]
    pub const fn sha256(&self) -> &Sha256Digest {
        &self.1
    }

    /// Compiler-family version selected by this lock.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.0.version
    }

    /// Compiler family selected by this lock.
    #[must_use]
    pub const fn family(&self) -> CompilerFamily {
        self.0.family
    }

    /// Every source archive, in the source-owned declaration order.
    pub fn sources(&self) -> impl ExactSizeIterator<Item = Payload<'_>> {
        self.0.sources.iter().map(|source| source.payload())
    }

    /// Source components and their semantic build roles, in declaration order.
    pub fn source_components(&self) -> impl ExactSizeIterator<Item = SourceComponent<'_>> {
        self.0.sources.iter().map(Source::component)
    }

    /// Source-root-relative patch paths required by the selected source closure.
    ///
    /// The parser has already rejected unsafe and duplicate declarations.  The
    /// returned paths still need to be read as committed regular files from an
    /// exact source checkout before a recipe can bind their measured bytes.
    pub fn source_patch_paths(&self) -> impl Iterator<Item = &str> {
        self.0
            .sources
            .iter()
            .flat_map(|source| source.patches.iter().map(String::as_str))
    }

    /// Every host Python package, in the source-owned declaration order.
    #[must_use]
    pub fn host_python_packages(&self) -> &[HostPythonPackage] {
        &self.0.host_python_packages
    }

    /// Complete archive closure.  Filename uniqueness is guaranteed by parse.
    pub fn payloads(&self) -> impl Iterator<Item = Payload<'_>> {
        self.0.sources.iter().map(Source::payload).chain(
            self.0
                .host_python_packages
                .iter()
                .map(HostPythonPackage::payload),
        )
    }

    /// Bind source-declared patches to the exact recipe selected for this run.
    ///
    /// This prevents a valid lock from being combined with a recipe that
    /// silently omits, adds or substitutes source modifications.
    ///
    /// # Errors
    ///
    /// Returns AX0102 when the source lock and selected recipe do not describe
    /// the exact same set of source patch paths.
    pub fn verify_recipe_patches(&self, recipe: &Recipe) -> Result<(), ContractError> {
        let declared = self
            .0
            .sources
            .iter()
            .flat_map(|source| source.patches.iter().map(String::as_str))
            .collect::<BTreeSet<_>>();
        let recipe_patches = recipe
            .patches()
            .iter()
            .map(crate::recipe::Patch::path)
            .collect::<BTreeSet<_>>();
        if declared != recipe_patches {
            return Err(ContractError::identity(
                "source-lock patches and recipe patches do not describe the same closure",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: Schema,
    family: CompilerFamily,
    version: String,
    sources: Vec<Source>,
    host_python_packages: Vec<HostPythonPackage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Schema {
    #[serde(rename = "aros-toolchain-source-lock-v2")]
    V2,
    #[serde(rename = "aros-toolchain-source-lock-v3")]
    V3,
}

/// Compiler family described by a source lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompilerFamily {
    #[serde(rename = "llvm")]
    Llvm,
    #[serde(rename = "gnu")]
    Gnu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourcePurpose {
    ToolchainComponent,
    TargetBuildDependency,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    component: String,
    version: String,
    purpose: SourcePurpose,
    /// One path, or a list when one archive carries several AROS patches (the
    /// LLVM monorepo archive has one per component). Absent means no patch.
    #[serde(default, rename = "patch", deserialize_with = "patch_paths")]
    patches: Vec<String>,
    filename: String,
    url: String,
    #[serde(deserialize_with = "digest")]
    sha256: Sha256Digest,
    size: u64,
}

impl Source {
    fn payload(&self) -> Payload<'_> {
        Payload {
            filename: &self.filename,
            url: &self.url,
            sha256: &self.sha256,
            size: self.size,
        }
    }

    fn component(&self) -> SourceComponent<'_> {
        SourceComponent {
            component: &self.component,
            version: &self.version,
            purpose: &self.purpose,
            patches: &self.patches,
            payload: self.payload(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct HostPythonPackageRecord {
    name: String,
    version: String,
    filename: String,
    url: String,
    #[serde(deserialize_with = "digest")]
    sha256: Sha256Digest,
    size: u64,
    source_root: String,
    python_path: String,
}

impl<'de> Deserialize<'de> for HostPythonPackage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let record = HostPythonPackageRecord::deserialize(deserializer)?;
        Ok(Self {
            name: record.name,
            version: record.version,
            filename: record.filename,
            url: record.url,
            sha256: record.sha256,
            size: record.size,
            source_root: record.source_root,
            python_path: record.python_path,
        })
    }
}

fn validate(record: &Record) -> Result<(), ContractError> {
    let supported_version = match (record.schema, record.family) {
        (Schema::V2 | Schema::V3, CompilerFamily::Llvm) => llvm_version(&record.version),
        (Schema::V3, CompilerFamily::Gnu) => gcc_version(&record.version),
        (Schema::V2, CompilerFamily::Gnu) => false,
    };
    if !supported_version
        || record.sources.is_empty()
        || record.host_python_packages.is_empty()
        || record
            .sources
            .len()
            .saturating_add(record.host_python_packages.len())
            > MAX_PAYLOADS
    {
        let message = if record.family == CompilerFamily::Llvm {
            "source lock must declare a supported LLVM version and 1..1024 payloads"
        } else {
            "source lock must declare a supported GNU version and 1..1024 payloads"
        };
        return Err(ContractError::invalid(message));
    }
    let mut filenames = BTreeSet::new();
    let mut components = BTreeSet::new();
    let mut component_versions = BTreeMap::new();
    let mut patches = BTreeSet::new();
    let mut total = 0_u64;
    for source in &record.sources {
        if !token(&source.component)
            || !token(&source.version)
            || !portable_filename(&source.filename)
            || !https_url(&source.url)
            || source.size == 0
            || !components.insert((&source.component, &source.version))
            || !filenames.insert(&source.filename)
        {
            return Err(ContractError::invalid(
                "source lock contains duplicate or invalid source declarations",
            ));
        }
        if record.schema == Schema::V3
            && component_versions
                .insert(source.component.as_str(), source.version.as_str())
                .is_some_and(|version| version != source.version)
        {
            return Err(ContractError::invalid(
                "source lock declares conflicting versions for one component",
            ));
        }
        for patch in &source.patches {
            let patch_namespace = match record.family {
                CompilerFamily::Llvm => "tools/crosstools/llvm/",
                CompilerFamily::Gnu => "tools/crosstools/gnu/",
            };
            let source_owned_dependency = record.schema == Schema::V3
                && source.purpose == SourcePurpose::TargetBuildDependency;
            if !safe_relative_path(patch)
                || (!source_owned_dependency && !patch.starts_with(patch_namespace))
                || !patch.ends_with("-aros.diff")
                || !patches.insert(patch)
            {
                let message = if record.schema == Schema::V2 {
                    "source lock contains an unsafe or duplicate LLVM patch path"
                } else {
                    "source lock contains an unsafe or duplicate compiler-family patch path"
                };
                return Err(ContractError::invalid(message));
            }
        }
        total = total.checked_add(source.size).ok_or_else(|| {
            ContractError::invalid("source-lock payload sizes overflow the supported limit")
        })?;
        let _ = &source.purpose;
    }
    if record.schema == Schema::V3 && record.family == CompilerFamily::Gnu {
        validate_gnu_components(record)?;
    }
    let mut names = BTreeSet::new();
    let mut roots = BTreeSet::new();
    for package in &record.host_python_packages {
        if !token(&package.name)
            || !token(&package.version)
            || !portable_filename(&package.filename)
            || !https_url(&package.url)
            || package.size == 0
            || !single_segment(&package.source_root)
            || !safe_python_path(&package.python_path)
            || !names.insert(&package.name)
            || !roots.insert(&package.source_root)
            || !filenames.insert(&package.filename)
        {
            return Err(ContractError::invalid(
                "source lock contains duplicate or invalid host Python package declarations",
            ));
        }
        total = total.checked_add(package.size).ok_or_else(|| {
            ContractError::invalid("source-lock payload sizes overflow the supported limit")
        })?;
    }
    if total > MAX_TOTAL_BYTES {
        return Err(ContractError::invalid(
            "source-lock payload closure exceeds the 8 GiB safety limit",
        ));
    }
    Ok(())
}

fn validate_gnu_components(record: &Record) -> Result<(), ContractError> {
    let gcc = record
        .sources
        .iter()
        .filter(|source| {
            source.component == "gcc" && source.purpose == SourcePurpose::ToolchainComponent
        })
        .collect::<Vec<_>>();
    let binutils = record
        .sources
        .iter()
        .filter(|source| {
            source.component == "binutils" && source.purpose == SourcePurpose::ToolchainComponent
        })
        .collect::<Vec<_>>();
    if gcc.len() != 1
        || gcc[0].version != record.version.as_str()
        || binutils.len() != 1
        || validate_gnu_compiler_versions(&gcc[0].version, &binutils[0].version).is_err()
    {
        return Err(ContractError::invalid(
            "GNU source lock requires one matching GCC and one supported binutils toolchain component",
        ));
    }
    Ok(())
}

fn patch_paths<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    // An explicit `null` keeps meaning "no patch", as it did for a single path.
    match Option::<OneOrMany>::deserialize(deserializer)? {
        None => Ok(Vec::new()),
        Some(OneOrMany::One(path)) => Ok(vec![path]),
        Some(OneOrMany::Many(paths)) if paths.is_empty() => Err(serde::de::Error::custom(
            "a patch list must name at least one patch",
        )),
        Some(OneOrMany::Many(paths)) => Ok(paths),
    }
}

fn digest<'de, D>(deserializer: D) -> Result<Sha256Digest, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(serde::de::Error::custom(
            "expected a lowercase SHA-256 digest",
        ));
    }
    Sha256Digest::parse(&value).map_err(serde::de::Error::custom)
}

fn llvm_version(value: &str) -> bool {
    numeric_version(value, 3, 3)
}

fn gcc_version(value: &str) -> bool {
    numeric_version(value, 3, 3)
}

fn numeric_version(value: &str, min_segments: usize, max_segments: usize) -> bool {
    let segments = value.split('.').collect::<Vec<_>>();
    (min_segments..=max_segments).contains(&segments.len())
        && segments
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+._-".contains(&byte))
}

fn portable_filename(value: &str) -> bool {
    token(value) && value != "." && value != ".."
}

fn https_url(value: &str) -> bool {
    Url::parse(value).is_ok_and(|url| {
        url.scheme() == "https"
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    })
}

fn single_segment(value: &str) -> bool {
    token(value) && value != "." && value != ".."
}

fn safe_python_path(value: &str) -> bool {
    value == "."
        || (!value.is_empty()
            && !value.starts_with('/')
            && value
                .split('/')
                .all(|part| token(part) && part != "." && part != ".."))
}
