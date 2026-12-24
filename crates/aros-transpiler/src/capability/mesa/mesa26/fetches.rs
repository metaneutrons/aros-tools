//! Cold builds cannot rely on Python packages installed on the host.
//!
//! Bind the complete fetch plan to the reviewed central Make recipe. The local
//! patch is a tracked build input and may change with the source tree.
use super::{
    fingerprint, require_file_fingerprint, FetchDecl, Path, PythonPackageDecl, TargetContext,
    VERSION,
};

struct Input {
    name: &'static str,
    archive: &'static str,
    origins: &'static str,
    digest: &'static str,
    python_path: Option<&'static str>,
}

const MESA: Input = Input {
    name: "mesa3d-fetch",
    archive: "mesa-26.3.0",
    origins: "https://archive.mesa3d.org/ https://archive.mesa3d.org/older-versions/26.x",
    digest: "91d729aa68bb89e4ec857841300bbe922bcb3e52b1f97566ca83930d3b28343a",
    python_path: None,
};
const MAKO: Input = Input {
    name: "mesa3d-mako-fetch", archive: "mako-1.3.10",
    origins: "https://files.pythonhosted.org/packages/9e/38/bd5b78a920a64d708fe6bc8e0a2c075e1389d53bef8413725c63ba041535",
    digest: "99579a6f39583fa7e5630a28c3c1f440e4e97a414b80372649c0ce338da2ea28",
    python_path: Some("."),
};
const MARKUPSAFE: Input = Input {
    name: "mesa3d-markupsafe-fetch", archive: "markupsafe-3.0.2",
    origins: "https://files.pythonhosted.org/packages/b2/97/5d42485e71dfc078108a86d6de8fa46db44a1a9295e89c5d6d4a06e23a62",
    digest: "ee55d3edf80167e48ea11a923c7386f4669df67d7994554387f84e7d8b0a2bf0",
    python_path: Some("src"),
};
const PYYAML: Input = Input {
    name: "mesa3d-pyyaml-fetch", archive: "pyyaml-6.0.3",
    origins: "https://files.pythonhosted.org/packages/05/8e/961c0007c59b8dd7729d542c61a4d537767a59645b82a0b521206e1e25c2",
    digest: "d76623373421df22fb4cf8817020cbb7ef15c725b9d5e45f17e189bfc384190f",
    python_path: Some("lib"),
};

impl Input {
    fn declaration(&self) -> FetchDecl {
        let archive = self.archive;
        let (suffix, dir, patches) = if self.python_path.is_some() {
            ("tar.gz", "mesa-python", "::".to_owned())
        } else {
            (
                "tar.xz",
                "mesa",
                format!("{archive}-aros.diff:{archive}:-p1"),
            )
        };
        FetchDecl {
            name: self.name.into(),
            archive: archive.into(),
            suffixes: suffix.into(),
            origins: self.origins.into(),
            checksums: format!("{archive}.{suffix}=sha256:{}", self.digest),
            normalization: String::new(),
            normalized_size: String::new(),
            base: String::new(),
            location: "${AROS_PORTS_SOURCE_DIR}".into(),
            destination: format!("${{AROS_PORTS_DIR}}/{dir}"),
            patch_origins: "${AROS_SOURCE_DIR}/workbench/libs/mesa".into(),
            patches,
            dir: "workbench/libs/mesa".into(),
        }
    }

    fn verify(&self, fetches: &[FetchDecl], label: &str) -> Result<(), String> {
        let mut matches = fetches.iter().filter(|item| item.name == self.name);
        let Some(item) = matches.next().filter(|_| matches.next().is_none()) else {
            return Err(format!("Mesa 26 requires exactly one {label}{}", self.name));
        };
        if item != &self.declaration() {
            return Err(if self.python_path.is_none() {
                format!(
                    "central Mesa {VERSION} fetch differs from the audited source/patch contract"
                )
            } else if self.name == PYYAML.name {
                "Mesa 26 PyYAML fetch differs from its audited source contract".to_owned()
            } else {
                format!(
                    "Mesa 26 Python package {} differs from its reviewed source",
                    self.name
                )
            });
        }
        Ok(())
    }

    fn package(&self, fetches: &[FetchDecl]) -> Result<PythonPackageDecl, String> {
        self.verify(fetches, "")?;
        Ok(PythonPackageDecl {
            fetch_target: self.name.into(),
            source_root: format!("${{AROS_PORTS_DIR}}/mesa-python/{}", self.archive),
            python_path: self.python_path.ok_or("missing Python import path")?.into(),
        })
    }
}

/// # Errors
///
/// Fails when the central Mesa recipe no longer matches its fingerprint.
pub fn reviewed_fetches(
    root: &Path,
    dir: &Path,
    target: Option<&TargetContext>,
) -> Result<Option<Vec<FetchDecl>>, String> {
    if dir != Path::new("workbench/libs/mesa")
        || target.and_then(|t| t.mesa_version.as_deref()) != Some(VERSION)
    {
        return Ok(None);
    }
    for (path, key) in [
        ("workbench/libs/mesa/mmakefile.src", "mesa26-fetch-recipe"),
        ("workbench/libs/mesa/mesa.cfg", "mesa26-config"),
    ] {
        require_file_fingerprint(root, path, fingerprint(key)?, "Mesa fetch")?;
    }
    Ok(Some(
        [MESA, MAKO, MARKUPSAFE, PYYAML]
            .iter()
            .map(Input::declaration)
            .collect(),
    ))
}

pub(super) fn verify_mesa_fetch(fetches: &[FetchDecl]) -> Result<(), String> {
    MESA.verify(fetches, "central ")
}

pub(super) fn verified_python_packages(
    fetches: &[FetchDecl],
) -> Result<Vec<PythonPackageDecl>, String> {
    [MAKO, MARKUPSAFE]
        .iter()
        .map(|input| input.package(fetches))
        .collect()
}

/// The pinned Python packages the source tree's fetches provide. AROS recipes
/// expect them on the host, so no recipe names them.
#[must_use]
pub fn python_packages(fetches: &[FetchDecl]) -> Vec<PythonPackageDecl> {
    [MAKO, MARKUPSAFE, PYYAML]
        .iter()
        .filter_map(|input| input.package(fetches).ok())
        .collect()
}

pub(super) fn verified_pyyaml_package(fetches: &[FetchDecl]) -> Result<PythonPackageDecl, String> {
    PYYAML.package(fetches)
}

#[cfg(test)]
mod tests {
    use super::{reviewed_fetches, Path, VERSION};
    use crate::testing::{root, target_context, TempTree};
    use std::fs;

    #[test]
    fn mesa_fetch_admits_patch_changes_and_rejects_recipe_drift() {
        let tree = TempTree::new();
        let dir = Path::new("workbench/libs/mesa");
        let source = root().join(dir);
        let copy = tree.0.join(dir);
        fs::create_dir_all(&copy).unwrap();
        let patch = format!("mesa-{VERSION}-aros.diff");
        for name in ["mmakefile.src", "mesa.cfg", patch.as_str()] {
            fs::copy(source.join(name), copy.join(name)).unwrap();
        }
        let mut target = target_context("x86_64", "pc", "");
        target.mesa_version = Some(VERSION.to_owned());
        let fetch = || reviewed_fetches(&tree.0, dir, Some(&target));
        assert!(fetch().unwrap().is_some());
        let append = |name: &str| {
            let candidate = copy.join(name);
            let mut bytes = fs::read(&candidate).unwrap();
            bytes.push(b'\n');
            fs::write(candidate, bytes).unwrap();
        };
        append(&patch);
        assert!(fetch().unwrap().is_some());
        append("mmakefile.src");
        let error = fetch().unwrap_err();
        assert!(
            error.contains("mmakefile.src") && error.contains("unsupported upstream recipe drift"),
            "{error}"
        );
    }
}
