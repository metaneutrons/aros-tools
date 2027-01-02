//! Joins the origins the build recorded with the files of the finished tree.
//!
//! The CMake engine writes `aros-origins.jsonl` while it configures. It names
//! the recipe of every output, but it cannot name the files of an archive that
//! is not unpacked yet, and it does not read the linked programs.

use aros_common::elf::{self, Binding, Home, Object, Section};
use aros_common::file_origins::{Archive, Module, Origin, OriginFile, Provider, Requirement};
use aros_common::media_tree::{MediaTreeFile, MediaTreeInventory};
use miette::{IntoDiagnostic, Result, WrapErr};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Record of the engine in the build directory.
pub const RECORD: &str = "aros-origins.jsonl";
const RECORD_VERSION: u32 = 1;
const REQUIREMENT: &str = "__aros_libreq_";
/// Suffixes of the modules that programs open by name.
const MODULE_SUFFIXES: [&str; 11] = [
    "library", "device", "resource", "hidd", "class", "datatype", "gadget", "mcc", "mcp", "mui",
    "handler",
];

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Record {
    Build {
        format_version: u32,
        source_root: PathBuf,
        build_root: PathBuf,
        built: BTreeSet<String>,
    },
    Files {
        target: String,
        directory: Option<String>,
        archive: Option<String>,
        files: Vec<PathBuf>,
        sources: Vec<PathBuf>,
        members: Vec<String>,
    },
    Tree {
        target: String,
        directory: Option<String>,
        source: PathBuf,
        destination: PathBuf,
        only: Vec<String>,
        except: Vec<String>,
    },
    Generated {
        target: Option<String>,
        directory: Option<String>,
        destination: PathBuf,
    },
    Installed {
        target: String,
        directory: Option<String>,
        manifest: PathBuf,
        source: PathBuf,
    },
    Linked {
        target: String,
        directory: Option<String>,
        file: PathBuf,
        sources: Vec<PathBuf>,
        module: Option<String>,
        config: Option<PathBuf>,
        config_override: Option<PathBuf>,
    },
    Archive {
        name: String,
        port: Option<String>,
        destination: PathBuf,
    },
}

/// One recipe that makes a file, with everything it says about it.
#[derive(Clone)]
struct Claim {
    origin: Origin,
    archives: BTreeSet<Archive>,
    module: Option<Module>,
    members: Vec<String>,
}

/// A module by the name programs open.
struct NamedModule {
    name: String,
    target: String,
    lib_base: String,
}

impl NamedModule {
    fn is_opened_by_name(&self) -> bool {
        Path::new(&self.name).extension().is_some_and(|suffix| {
            ["library", "device", "resource"]
                .iter()
                .any(|s| suffix == *s)
        })
    }
}

struct Build {
    system: PathBuf,
    built: BTreeSet<String>,
    archives: Vec<(PathBuf, Archive)>,
}

impl Build {
    fn relative(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.system).ok()?.to_str()?;
        Some(relative.replace(std::path::MAIN_SEPARATOR, "/"))
    }

    /// The fetched archives a file may belong to. Archives may be unpacked inside
    /// one another, so the longest directory counts. Of several archives in one
    /// directory, the one with a directory of its own name counts.
    fn archives_of_one(&self, source: &Path) -> Vec<Archive> {
        let depth = |directory: &Path| directory.components().count();
        let mut nearest: Vec<_> = self
            .archives
            .iter()
            .filter(|(directory, _)| source.starts_with(directory))
            .collect();
        let deepest = nearest.iter().map(|(directory, _)| depth(directory)).max();
        nearest.retain(|(directory, _)| Some(depth(directory)) == deepest);
        let has_own = |(directory, archive): &&(PathBuf, Archive)| {
            source.starts_with(directory.join(&archive.name))
        };
        if nearest.iter().any(&has_own) {
            nearest.retain(has_own);
        }
        nearest
            .into_iter()
            .map(|(_, archive)| archive.clone())
            .collect()
    }

    fn archives_of(&self, sources: &[PathBuf]) -> BTreeSet<Archive> {
        sources
            .iter()
            .flat_map(|source| self.archives_of_one(source))
            .collect()
    }

    /// Several recipes may declare one output. Those the build leaves out made
    /// nothing, unless there is no other.
    fn keep_built<T>(&self, items: &mut Vec<T>, target: impl Fn(&T) -> Option<&str>) {
        let is_built = |item: &T| target(item).is_some_and(|target| self.built.contains(target));
        if items.iter().any(is_built) {
            items.retain(is_built);
        }
    }
}

/// Names the origin of every file of `tree` from the record in `build_dir`.
///
/// # Errors
/// Fails if the record is missing, damaged or of another version, or if a file
/// of the build cannot be read.
pub fn join(build_dir: &Path, tree: &MediaTreeInventory) -> Result<Vec<OriginFile>> {
    let path = build_dir.join(RECORD);
    let text = fs::read_to_string(&path)
        .into_diagnostic()
        .wrap_err_with(|| {
            format!(
                "cannot read {}: build the tree with this version of aros first",
                path.display()
            )
        })?;
    let mut records = Vec::new();
    for (number, line) in text.lines().enumerate() {
        records.push(
            serde_json::from_str::<Record>(line)
                .into_diagnostic()
                .wrap_err_with(|| format!("{}:{}", path.display(), number + 1))?,
        );
    }
    let build =
        read_build(&records).wrap_err_with(|| format!("{} is not usable", path.display()))?;

    let measured: BTreeMap<&str, &MediaTreeFile> = tree
        .files
        .iter()
        .map(|file| (file.relative.as_str(), file))
        .collect();
    let mut claims: BTreeMap<String, Vec<Claim>> = BTreeMap::new();
    let mut generated: Vec<(String, Claim)> = Vec::new();
    let mut modules = Vec::new();
    for record in records {
        read_record(
            record,
            &build,
            &measured,
            &mut claims,
            &mut generated,
            &mut modules,
        )?;
    }
    for claims in claims.values_mut() {
        build.keep_built(claims, |claim| claim.origin.target.as_deref());
    }

    let mut files = Vec::with_capacity(tree.files.len());
    for file in &tree.files {
        let mut claims = claims.remove(&file.relative).unwrap_or_default();
        if claims.is_empty() {
            claims = generators(&generated, &file.relative);
            build.keep_built(&mut claims, |claim| claim.origin.target.as_deref());
        }
        files.push(describe(&file.relative, claims));
    }
    add_dependencies(&build, tree, &mut files, modules)?;
    Ok(files)
}

fn read_build(records: &[Record]) -> Result<Build> {
    let Some(Record::Build {
        format_version,
        source_root,
        build_root,
        built,
    }) = records.first()
    else {
        miette::bail!("it does not start with the description of the build");
    };
    if *format_version != RECORD_VERSION {
        miette::bail!("format_version {format_version} is not supported");
    }
    if !source_root.is_dir() {
        miette::bail!("the source tree {} is gone", source_root.display());
    }
    let archives = records
        .iter()
        .filter_map(|record| match record {
            Record::Archive {
                name,
                port,
                destination,
            } => Some((destination.clone(), Archive::new(name, port.clone()))),
            _ => None,
        })
        .collect();
    Ok(Build {
        system: build_root.join("SYS"),
        built: built.clone(),
        archives,
    })
}

fn read_record(
    record: Record,
    build: &Build,
    measured: &BTreeMap<&str, &MediaTreeFile>,
    claims: &mut BTreeMap<String, Vec<Claim>>,
    generated: &mut Vec<(String, Claim)>,
    modules: &mut Vec<NamedModule>,
) -> Result<()> {
    let claim = |target: Option<String>, source| Claim {
        origin: Origin { target, source },
        archives: BTreeSet::new(),
        module: None,
        members: Vec::new(),
    };
    match record {
        Record::Build { .. } | Record::Archive { .. } => {}
        Record::Files {
            target,
            directory,
            archive,
            files,
            sources,
            members,
        } => {
            let mut claim = claim(Some(target), directory);
            claim.archives = build.archives_of(&sources);
            claim
                .archives
                .extend(archive.map(|name| Archive::new(&name, None)));
            claim.members = members;
            for path in files.iter().filter_map(|file| build.relative(file)) {
                claims.entry(path).or_default().push(claim.clone());
            }
        }
        Record::Tree {
            target,
            directory,
            source,
            destination,
            only,
            except,
        } => {
            let Some(below) = build.relative(&destination) else {
                return Ok(());
            };
            let claim = claim(Some(target), directory);
            let prefix = if below.is_empty() {
                below
            } else {
                format!("{below}/")
            };
            for (path, _) in measured.range(prefix.as_str()..) {
                let Some(relative) = path.strip_prefix(&prefix) else {
                    break;
                };
                let source = source.join(relative);
                if copies(relative, &only, &except) && source.is_file() {
                    let mut claim = claim.clone();
                    claim.archives = build.archives_of(&[source]);
                    claims.entry((*path).to_owned()).or_default().push(claim);
                }
            }
        }
        Record::Generated {
            target,
            directory,
            destination,
        } => {
            if let Some(below) = build.relative(&destination) {
                generated.push((below, claim(target, directory)));
            }
        }
        Record::Installed {
            target,
            directory,
            manifest,
            source,
        } => {
            let text = match fs::read_to_string(&manifest) {
                Ok(text) => text,
                // The build left the recipe out.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(error) => {
                    return Err(error)
                        .into_diagnostic()
                        .wrap_err_with(|| format!("cannot read {}", manifest.display()));
                }
            };
            let mut claim = claim(Some(target), directory);
            claim.archives = build.archives_of(&[source]);
            for path in text
                .lines()
                .filter_map(|line| build.relative(Path::new(line)))
            {
                claims.entry(path).or_default().push(claim.clone());
            }
        }
        Record::Linked {
            target,
            directory,
            file,
            sources,
            module,
            config,
            config_override,
        } => {
            let mut claim = claim(Some(target.clone()), directory);
            claim.archives = build.archives_of(&sources);
            if let (Some(name), Some(config)) = (module, config) {
                let stem = Path::new(&name).file_stem().unwrap_or_default();
                let identity = aros_genmodule::module_identity(
                    &stem.to_string_lossy(),
                    &config,
                    config_override.as_deref(),
                )
                .into_diagnostic()
                .wrap_err_with(|| format!("cannot read {}", config.display()))?;
                claim.module = Some(Module {
                    lib_base: identity.lib_base.clone(),
                    version: identity.version.map(|(version, _)| version),
                    revision: identity.version.map(|(_, revision)| revision),
                });
                modules.push(NamedModule {
                    name,
                    target,
                    lib_base: identity.lib_base,
                });
            }
            if let Some(path) = build.relative(&file) {
                claims.entry(path).or_default().push(claim);
            }
        }
    }
    Ok(())
}

/// Whether the engine copies this file, by the rules of `CopyDirRecursive.cmake`.
fn copies(relative: &str, only: &[String], except: &[String]) -> bool {
    if !only.is_empty() {
        return only.iter().any(|name| name == relative);
    }
    !except.iter().any(|suffix| relative.ends_with(suffix))
}

/// Recipes that fill the nearest directory above a file.
fn generators(generated: &[(String, Claim)], path: &str) -> Vec<Claim> {
    let matching: Vec<_> = generated
        .iter()
        .filter(|(directory, _)| {
            directory.is_empty()
                || directory == path
                || path
                    .strip_prefix(directory.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .collect();
    let longest = matching.iter().map(|(directory, _)| directory.len()).max();
    matching
        .into_iter()
        .filter(|(directory, _)| Some(directory.len()) == longest)
        .map(|(_, claim)| claim.clone())
        .collect()
}

fn describe(path: &str, claims: Vec<Claim>) -> OriginFile {
    let mut origins = BTreeSet::new();
    let mut archives = BTreeSet::new();
    let mut members = BTreeSet::new();
    let mut modules: Vec<Module> = Vec::new();
    for claim in claims {
        origins.insert(claim.origin);
        archives.extend(claim.archives);
        members.extend(claim.members);
        modules.extend(claim.module);
    }
    modules.dedup();
    OriginFile {
        path: path.to_owned(),
        origins: origins.into_iter().collect(),
        archives: archives.into_iter().collect(),
        // Two configs for one file leave the question open.
        module: if modules.len() == 1 {
            modules.pop()
        } else {
            None
        },
        members: members.into_iter().collect(),
        ..OriginFile::default()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Adds what the linked programs open.
fn add_dependencies(
    build: &Build,
    tree: &MediaTreeInventory,
    files: &mut [OriginFile],
    modules: Vec<NamedModule>,
) -> Result<()> {
    // A module is in the tree as a file of its own, in a package, or both.
    let mut places: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in &*files {
        for name in file
            .members
            .iter()
            .map(String::as_str)
            .chain(file.module.as_ref().map(|_| file_name(&file.path)))
        {
            places
                .entry(name.to_lowercase())
                .or_default()
                .insert(file.path.clone());
        }
    }
    let mut by_base: BTreeMap<String, Vec<NamedModule>> = BTreeMap::new();
    for module in modules {
        by_base
            .entry(module.lib_base.clone())
            .or_default()
            .push(module);
    }
    let providers: BTreeMap<String, Vec<Provider>> = by_base
        .into_iter()
        .map(|(base, mut modules)| {
            build.keep_built(&mut modules, |module| Some(&module.target));
            // A plug-in may have a base of the same name, but nobody opens it.
            if modules.iter().any(NamedModule::is_opened_by_name) {
                modules.retain(NamedModule::is_opened_by_name);
            }
            let providers: BTreeSet<Provider> = modules
                .into_iter()
                .map(|module| Provider {
                    files: places
                        .get(&module.name.to_lowercase())
                        .map_or_default(|files| files.iter().cloned().collect()),
                    name: module.name,
                })
                .collect();
            (base, providers.into_iter().collect())
        })
        .collect();

    for (file, measured) in files.iter_mut().zip(&tree.files) {
        let Some(bytes) = read_elf(&measured.source_path)? else {
            continue;
        };
        // Objects of other systems and damaged files are content, not programs.
        let Ok(object) = elf::read(&bytes) else {
            continue;
        };
        let own_base = file.module.as_ref().map(|module| module.lib_base.as_str());
        file.required = required(&object)
            .into_iter()
            .filter(|(base, _)| Some(base.as_str()) != own_base)
            .map(|(lib_base, version)| Requirement {
                providers: providers.get(&lib_base).cloned().unwrap_or_default(),
                lib_base,
                version,
            })
            .collect();
        let mut named = module_names(&object, &bytes);
        let own_name = file_name(&file.path).to_lowercase();
        named.retain(|folded, _| {
            *folded != own_name
                && !file
                    .required
                    .iter()
                    .flat_map(|requirement| &requirement.providers)
                    .any(|provider| provider.name.eq_ignore_ascii_case(folded))
        });
        file.named = named.into_values().collect();
    }
    Ok(())
}

fn read_elf(path: &Path) -> Result<Option<Vec<u8>>> {
    use std::io::Read;
    let context = || format!("cannot read {}", path.display());
    let mut file = aros_common::open_regular_file_nofollow(path)
        .into_diagnostic()
        .wrap_err_with(context)?;
    let mut bytes = Vec::new();
    (&mut file)
        .take(4)
        .read_to_end(&mut bytes)
        .into_diagnostic()
        .wrap_err_with(context)?;
    if bytes != b"\x7fELF" {
        return Ok(None);
    }
    file.read_to_end(&mut bytes)
        .into_diagnostic()
        .wrap_err_with(context)?;
    Ok(Some(bytes))
}

fn section_bytes<'a>(section: &Section, bytes: &'a [u8]) -> Option<&'a [u8]> {
    if section.is_nobits() {
        return None;
    }
    let start = usize::try_from(section.offset).ok()?;
    let size = usize::try_from(section.size).ok()?;
    bytes.get(start..start.checked_add(size)?)
}

/// Library bases with the highest version the program asks for. The linker keeps
/// every marker, also those of bases it makes no version check for.
fn required(object: &Object) -> BTreeMap<String, u32> {
    let mut bases: BTreeMap<String, u32> = BTreeMap::new();
    for symbol in &object.symbols {
        let stated = symbol.home == Home::Absolute && symbol.binding != Binding::Local;
        let unversioned = symbol.home == Home::Undefined && symbol.binding == Binding::Weak;
        if !stated && !unversioned {
            continue;
        }
        let Some(marker) = symbol.name.strip_prefix(REQUIREMENT) else {
            continue;
        };
        let (base, version) = match marker.split_once('.') {
            Some((base, version)) => match version.parse() {
                Ok(version) => (base, version),
                Err(_) => continue,
            },
            None => (marker, 0),
        };
        let highest = bases.entry(base.to_owned()).or_default();
        *highest = version.max(*highest);
    }
    bases
}

/// Names of modules that are a whole string of the program, without the path
/// before them. The folded name is the key.
fn module_names(object: &Object, bytes: &[u8]) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for section in object.sections.iter().filter(|section| section.is_alloc()) {
        let Some(content) = section_bytes(section, bytes) else {
            continue;
        };
        for run in content.split(|byte| !(b' '..=b'~').contains(byte)) {
            let Ok(text) = std::str::from_utf8(run) else {
                continue;
            };
            let name = text.rsplit(['/', ':']).next().unwrap_or(text);
            let Some((stem, suffix)) = name.rsplit_once('.') else {
                continue;
            };
            let plain = |text: &str| {
                text.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
            };
            if !stem.is_empty()
                && plain(stem)
                && MODULE_SUFFIXES
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(suffix))
            {
                names
                    .entry(name.to_lowercase())
                    .or_insert_with(|| name.to_owned());
            }
        }
    }
    names
}

#[cfg(test)]
#[path = "origins_tests.rs"]
mod tests;
