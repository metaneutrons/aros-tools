//! Pure-Python packages which generator scripts of fetched ports import.
//!
//! AROS recipes expect them on the build host and name none of them. The tools
//! fetch pinned copies instead, so that a product never depends on what the
//! host has installed.

use crate::ast::{PythonOutputsDecl, PythonPackageDecl};
use crate::fetch::FetchDecl;

struct Package {
    fetch_target: &'static str,
    archive: &'static str,
    origin: &'static str,
    digest: &'static str,
    /// Import root below the unpacked directory.
    python_path: &'static str,
}

const PACKAGES: [Package; 3] = [
    Package {
        fetch_target: "mesa3d-mako-fetch",
        archive: "mako-1.3.10",
        origin: "https://files.pythonhosted.org/packages/9e/38/bd5b78a920a64d708fe6bc8e0a2c075e1389d53bef8413725c63ba041535",
        digest: "99579a6f39583fa7e5630a28c3c1f440e4e97a414b80372649c0ce338da2ea28",
        python_path: ".",
    },
    Package {
        fetch_target: "mesa3d-markupsafe-fetch",
        archive: "markupsafe-3.0.2",
        origin: "https://files.pythonhosted.org/packages/b2/97/5d42485e71dfc078108a86d6de8fa46db44a1a9295e89c5d6d4a06e23a62",
        digest: "ee55d3edf80167e48ea11a923c7386f4669df67d7994554387f84e7d8b0a2bf0",
        python_path: "src",
    },
    Package {
        fetch_target: "mesa3d-pyyaml-fetch",
        archive: "pyyaml-6.0.3",
        origin: "https://files.pythonhosted.org/packages/05/8e/961c0007c59b8dd7729d542c61a4d537767a59645b82a0b521206e1e25c2",
        digest: "d76623373421df22fb4cf8817020cbb7ef15c725b9d5e45f17e189bfc384190f",
        python_path: "lib",
    },
];

/// The packages every group of Python generators can import.
#[must_use]
pub fn declarations() -> Vec<PythonPackageDecl> {
    PACKAGES
        .iter()
        .map(|package| PythonPackageDecl {
            fetch_target: package.fetch_target.into(),
            source_root: format!("${{AROS_PORTS_DIR}}/mesa-python/{}", package.archive),
            python_path: package.python_path.into(),
        })
        .collect()
}

/// The downloads of the packages these groups import.
#[must_use]
pub fn fetches(groups: &[PythonOutputsDecl]) -> Vec<FetchDecl> {
    PACKAGES
        .iter()
        .filter(|package| {
            groups
                .iter()
                .flat_map(|group| &group.python_packages)
                .any(|used| used.fetch_target == package.fetch_target)
        })
        .map(|package| FetchDecl {
            name: package.fetch_target.into(),
            archive: package.archive.into(),
            suffixes: "tar.gz".into(),
            origins: package.origin.into(),
            checksums: format!("{}.tar.gz=sha256:{}", package.archive, package.digest),
            normalization: String::new(),
            normalized_size: String::new(),
            base: String::new(),
            location: "${AROS_PORTS_SOURCE_DIR}".into(),
            destination: "${AROS_PORTS_DIR}/mesa-python".into(),
            // Nothing is patched, but aros-fetch wants a directory.
            patch_origins: "${AROS_SOURCE_DIR}/workbench/libs/mesa".into(),
            patches: "::".into(),
            dir: "workbench/libs/mesa".into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_used_packages_are_fetched() {
        assert!(fetches(&[]).is_empty());
        let mut group = PythonOutputsDecl {
            owner: "demo-generated".into(),
            source_root: String::new(),
            build_root: String::new(),
            fetch_target: String::new(),
            source_inputs: Vec::new(),
            local_inputs: Vec::new(),
            jobs: Vec::new(),
            driver_script: None,
            requires_flex_bison: false,
            python_packages: declarations(),
            audited_source_dir: String::new(),
            local_patch_files: Vec::new(),
            consumers: Vec::new(),
            dir_path: std::path::PathBuf::new(),
        };
        assert_eq!(fetches(std::slice::from_ref(&group)).len(), PACKAGES.len());
        group.python_packages.truncate(1);
        let one = fetches(&[group]);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].name, PACKAGES[0].fetch_target);
        assert!(one[0].checksums.contains(PACKAGES[0].digest));
        // aros-fetch rejects a request without a patch origin.
        assert!(!one[0].patch_origins.is_empty());
    }
}
