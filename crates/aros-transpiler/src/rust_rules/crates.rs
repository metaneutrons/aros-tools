//! Match %rust_crate declarations to checksums in the fetched Meson wraps.
//! A crate is never selected by name alone or by the host Cargo cache.
use super::{Inventory, Plan, PORTS};
use crate::{fetch::FetchDecl, parser::macro_arg};
use std::collections::{BTreeMap, BTreeSet};

fn manifest(path: &std::path::Path) -> Result<String, String> {
    let (_, bytes) = aros_common::measure_regular_file_bounded(path, 2 * 1024 * 1024)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("missing {}", path.display()))?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

pub(super) fn collect(
    plan: &Plan,
    inv: &Inventory<'_>,
    target: &crate::TargetContext,
) -> Result<Vec<FetchDecl>, String> {
    let value = |k: &str| inv.scope.raw_at(k, usize::MAX).ok_or_else(|| k.to_owned());
    let store = value("RUST_CRATESDIR")?.replace("$(PORTSDIR)", "${AROS_PORTS_DIR}");
    let dir = value("RUST_SYS_CRATESDIR")?;
    let dir = dir
        .strip_prefix("$(SRCDIR)/")
        .ok_or("crate declarations outside source")?;
    if !dir.split('/').all(crate::dirs::literal_path_component) {
        return Err(dir.into());
    }
    let mut needed = BTreeSet::new();
    let mut roots = BTreeSet::new();
    for file in plan
        .rules
        .iter()
        .flat_map(|r| r.inputs.iter().chain(r.commands.iter().flatten()))
    {
        if let Some(tail) = file.strip_prefix(&format!("{store}/")) {
            let archive = tail.split_once('/').ok_or(file)?.0;
            if !crate::dirs::literal_path_component(archive) {
                return Err(file.clone());
            }
            needed.insert(archive.to_owned());
        } else if let Some(tail) = file.strip_prefix(PORTS) {
            if let Some((root, _)) = tail.split_once("/src/") {
                if root.split('/').all(crate::dirs::literal_path_component) {
                    roots.insert(root.to_owned());
                }
            }
        }
    }
    if needed.is_empty() {
        return Ok(vec![]);
    }
    let ports = inv
        .dirs
        .materialized_path("AROS_PORTS_DIR")
        .ok_or("unmaterialized crate manifest")?;
    let mut hashes = BTreeMap::new();
    for root in roots {
        let path = ports.join(root).join("subprojects");
        if !path.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(path).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_none_or(|ext| ext != "wrap") {
                continue;
            }
            let text = manifest(&path)?;
            let mut lines = text
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with('#'));
            if lines.next() != Some("[wrap-file]") {
                continue;
            }
            let mut fields = BTreeMap::new();
            for line in lines.take_while(|s| !s.starts_with('[')) {
                if let Some((key, value)) = line.split_once('=') {
                    if fields.insert(key.trim(), value.trim()).is_some() {
                        return Err(format!("duplicate wrap field in {}", path.display()));
                    }
                }
            }
            if let (Some(&archive), Some(&sha)) =
                (fields.get("directory"), fields.get("source_hash"))
            {
                if needed.contains(archive)
                    && (sha.len() != 64
                        || !sha.bytes().all(|b| b.is_ascii_hexdigit())
                        || hashes
                            .insert(
                                archive.to_string(),
                                (
                                    sha.to_string(),
                                    fields
                                        .get("source_url")
                                        .copied()
                                        .unwrap_or_default()
                                        .to_owned(),
                                ),
                            )
                            .is_some())
                {
                    return Err(format!("invalid or ambiguous wrap for {archive}"));
                }
            }
        }
    }
    let content = manifest(&inv.root.join(dir).join("mmakefile.src"))?;
    let joined = crate::parser::join_continuations(&content);
    let (_, states) = crate::make_vars::collect_port_scope(&joined, target, inv.dirs);
    let mut result = vec![];
    for (line, body) in crate::includes::directive_bodies_at(&joined, "%rust_crate") {
        match states.get(line) {
            Some(super::ConditionalTruth::False) => continue,
            Some(super::ConditionalTruth::True) => {}
            _ => return Err(format!("unresolved crate condition at {dir}:{line}")),
        }
        let arg =
            |k: &str| macro_arg(&body, k).ok_or_else(|| format!("missing {k} at {dir}:{line}"));
        let name = arg("mmake")?;
        let package = arg("crate")?;
        let version = arg("version")?;
        let version =
            if let Some(var) = version.strip_prefix("$(").and_then(|v| v.strip_suffix(')')) {
                value(var)?
            } else {
                version
            };
        let archive = format!("{package}-{version}");
        if !needed.contains(&archive) {
            continue;
        }
        if macro_arg(&body, "patch").is_some()
            || !crate::dirs::literal_path_component(&name)
            || !crate::dirs::literal_path_component(&package)
        {
            return Err(body);
        }
        let (sha, url) = hashes
            .remove(&archive)
            .ok_or_else(|| format!("missing unique checksum for {archive}"))?;
        let origin = value("CRATES_IO")?;
        if origin != "https://static.crates.io/crates"
            || url != format!("{origin}/{package}/{version}/download")
        {
            return Err(format!("unexpected crate origin for {archive}"));
        }
        result.push(FetchDecl {
            name,
            checksums: format!("{archive}.crate=sha256:{sha}"),
            archive,
            suffixes: "crate".into(),
            origins: format!("{origin}/{package}"),
            location: value("RUST_CRATES_SOURCEDIR")?
                .replace("$(PORTSSOURCEDIR)", "${AROS_PORTS_SOURCE_DIR}"),
            destination: store.clone(),
            dir: dir.into(),
            base: String::new(),
            normalization: String::new(),
            normalized_size: String::new(),
            patch_origins: format!("${{AROS_SOURCE_DIR}}/{dir}"),
            patches: "::".into(),
        });
    }
    if result.len() != needed.len() {
        return Err("incomplete crate declarations".into());
    }
    Ok(result)
}
