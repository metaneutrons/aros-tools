//! Third-party source fetching from `%fetch`.
//!
//! Some modules build against sources that are not in the tree. ACPICA is the
//! one that matters for a bootable x86_64 target: `arch/all-native/acpica`
//! declares an archive, a list of mirrors and an in-tree patch, and the headers
//! that `libraries/acpica.h` pulls in come from the unpacked result.
//!
//! Only the declaration is transpiled. The workspace's standalone Rust
//! `aros-fetch` owns transport, verification, extraction and patching. CMake
//! forwards explicit checksum and archive-representation declarations without
//! calculating pins or selecting a policy from a source URL.
//!
//! The generated CMake target is never part of `all`. Fetching reaches out to
//! the network, so it stays an explicit step (`ninja fetch-ports`).

use crate::make_vars::VarScope;
use serde::{Deserialize, Serialize};

use std::path::Path;

/// One `%fetch` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchDecl {
    /// `mmake=`: the target name.
    pub name: String,
    /// `archive=`: base name of the archive, without suffix.
    pub archive: String,
    /// `suffixes=`: candidate suffixes, e.g. `tar.gz`.
    pub suffixes: String,
    /// `archive_origins=`: mirrors to try, in order.
    pub origins: String,
    /// `checksums=`: exact `filename=sha256:<digest>` archive contracts.
    #[serde(default)]
    pub checksums: String,
    /// `normalization=`: explicit archive representation, never inferred from its URL.
    #[serde(default)]
    pub normalization: String,
    /// `normalized_size=`: byte size of the declared canonical archive.
    #[serde(default)]
    pub normalized_size: String,
    /// `location=`: where the downloaded archive is kept.
    pub location: String,
    /// `destination=`: where it is unpacked.
    pub destination: String,
    /// `base=`: working directory used while unpacking and applying patches.
    pub base: String,
    /// `patches_origins=`: directory holding the patches.
    pub patch_origins: String,
    /// `patches_specs=`: `<patch>[:<subdir>[:<options>]]` entries.
    pub patches: String,
    /// Directory of the declaring mmakefile, relative to the source root.
    pub dir: String,
}

impl FetchDecl {
    /// The patches this fetch applies that are files of the source tree.
    #[must_use]
    pub fn local_patches(&self, root: &Path) -> Vec<String> {
        let Some(directory) = self.patch_origins.strip_prefix("${AROS_SOURCE_DIR}/") else {
            return Vec::new();
        };
        self.patches
            .split_whitespace()
            .filter_map(|entry| entry.split(':').next())
            .filter(|name| !name.is_empty() && root.join(directory).join(name).is_file())
            .map(|name| format!("{}/{name}", self.patch_origins))
            .collect()
    }
}

/// Make variables that map onto a CMake location.
fn map_var(name: &str) -> Option<&'static str> {
    match name {
        "CPU" | "AROS_TARGET_CPU" => Some("${AROS_TARGET_CPU}"),
        "ARCH" => Some("${AROS_TARGET_PLATFORM}"),
        "AROS_TARGET_PLATFORM" => Some("${AROS_TARGET_LEGACY_PLATFORM}"),
        _ => crate::dirs::build_location(name),
    }
}

/// Parses the `%fetch` declarations of one `mmakefile.src`.
///
/// Returns the resolved declarations plus, for reporting, the ones that still
/// reference an unmapped Make variable.
#[must_use]
pub fn collect_fetches(content: &str, rel_dir: &Path) -> (Vec<FetchDecl>, Vec<String>) {
    let joined = crate::parser::join_continuations(content);
    let scope = crate::make_vars::collect_vars(&joined);
    collect_fetches_with_scope_and_context(&joined, rel_dir, &scope, None, None)
}

/// Collects `%fetch` declarations against the target-selected final Make scope.
///
/// Fetch recipes expand their variables when the recipe runs, after Make has
/// read the complete file. This differs from `%build_*`, whose simple
/// assignments freeze arguments at the declaration line. Using the final
/// target-aware scope preserves later conditional assignments such as the
/// GNU-only libheif compatibility patches without applying them to LLVM.
#[cfg(test)]
pub(crate) fn collect_fetches_with_scope(
    content: &str,
    rel_dir: &Path,
    scope: &VarScope,
) -> (Vec<FetchDecl>, Vec<String>) {
    collect_fetches_with_scope_and_context(content, rel_dir, scope, None, None)
}

/// Collects source-owned fetch declarations in their final Make scope.
pub(crate) fn collect_source_fetches(
    content: &str,
    relative_dir: &Path,
    root: &Path,
    target: Option<&crate::parser::TargetContext>,
    recipe_ports: Option<&Path>,
) -> (Vec<FetchDecl>, Vec<String>, VarScope) {
    let mut visited = std::collections::HashSet::new();
    let expanded = crate::collector::inline_collector_make_includes(
        content,
        root,
        relative_dir,
        &mut visited,
        8,
    );
    let joined = crate::parser::join_continuations(&expanded);
    let input = format!(
        "{}{}",
        crate::collector::collector_forward_local_prelude(&joined),
        joined
    );
    let (scope, states) = crate::make_vars::collect_vars_with_source(&input, target, root, None);
    let (fetches, skipped) = collect_fetches_with_scope_and_context(
        &input,
        relative_dir,
        &scope,
        target,
        Some((root, states.as_slice())),
    );
    // Fetch ownership must be independent of the current extraction state.
    // Recipes may inspect materialised port inputs after fetch selection.
    let scope = if recipe_ports.is_some() && input.contains("$(wildcard") {
        crate::make_vars::collect_vars_with_source(&input, target, root, recipe_ports).0
    } else {
        scope
    };
    if relative_dir == Path::new(crate::capability::adflib::DIR)
        && content.contains("%build_with_cmake")
    {
        return match crate::capability::adflib::fetch(root) {
            Ok(input) => (vec![input], Vec::new(), scope),
            Err(reason) => (Vec::new(), vec![reason], scope),
        };
    }
    (fetches, skipped, scope)
}

/// Resolve an explicit target selector when Make has not assigned it locally.
/// A proven local assignment still wins; an undecidable assignment still fails
/// closed rather than falling back to the selected profile.
fn collect_fetches_with_scope_and_context(
    content: &str,
    rel_dir: &Path,
    scope: &VarScope,
    target: Option<&crate::parser::TargetContext>,
    source: Option<(&Path, &[crate::make_vars::ConditionalTruth])>,
) -> (Vec<FetchDecl>, Vec<String>) {
    collect_fetches_with_lookup(content, rel_dir, source, &|name| {
        if scope.conditionally_assigned_before(name, usize::MAX) {
            // Preserve the reference so the normal unresolved-field gate
            // reports it. Treating an undecidable conditional value as an
            // absent optional patch would silently emit an unpatched fetch.
            Some(format!("$({name})"))
        } else {
            scope
                .raw_at(name, usize::MAX)
                .or_else(|| target.and_then(|target| target.value_of(name)))
        }
    })
}

const KNOWN_ARCHIVES: &str = include_str!("../known-archives.pins");

/// Pins a download whose recipe states no checksum but whose file is known.
/// Only the known forms of the archive remain: the fetch tool wants a digest
/// for each form it may download.
fn with_known_digests(mut decl: FetchDecl) -> FetchDecl {
    if !decl.checksums.is_empty() {
        return decl;
    }
    let known = decl
        .suffixes
        .split_whitespace()
        .filter_map(|suffix| {
            let file = format!("{}.{suffix}", decl.archive);
            aros_common::pins::try_pin(KNOWN_ARCHIVES, "aros-transpiler/known-archives.pins", &file)
                .ok()
                .map(|digest| (suffix.to_owned(), format!("{file}=sha256:{digest}")))
        })
        .collect::<Vec<_>>();
    if !known.is_empty() {
        let (suffixes, checksums): (Vec<_>, Vec<_>) = known.into_iter().unzip();
        decl.suffixes = suffixes.join(" ");
        decl.checksums = checksums.join(" ");
    }
    decl
}

fn collect_fetches_with_lookup(
    content: &str,
    rel_dir: &Path,
    source: Option<(&Path, &[crate::make_vars::ConditionalTruth])>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> (Vec<FetchDecl>, Vec<String>) {
    let dir = rel_dir.to_string_lossy().replace('\\', "/");
    let scope = crate::make_vars::collect_vars("");
    let dirs = crate::dirs::DirVars::default();
    let lookup = |name: &str| match name {
        "OBJDIR" => Some(crate::dirs::object_directory(&dir)),
        _ => map_var(name).map(str::to_owned).or_else(|| lookup(name)),
    };
    let expression = crate::MakeExprContext::new(
        &scope,
        &dirs,
        usize::MAX,
        source.map_or_else(|| Path::new("."), |(root, _)| root),
        rel_dir,
    )
    .with_lookup(&lookup);
    let expression = if source.is_some() {
        expression
    } else {
        expression.without_filesystem()
    };
    let mut out = Vec::new();
    let mut skipped = Vec::new();

    for (line, body) in crate::includes::directive_bodies_at(content, "%fetch") {
        if source.is_some_and(|(_, states)| {
            states.get(line) == Some(&crate::make_vars::ConditionalTruth::False)
        }) {
            continue;
        }
        let unresolved = std::cell::Cell::new(false);
        let get = |key: &str| -> Option<String> {
            let raw = last_arg_value(&body, key)?;
            if key == "patches_specs" {
                let name = raw
                    .trim()
                    .strip_prefix("$(")
                    .and_then(|rest| rest.strip_suffix(')'));
                if name.is_some_and(|name| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
                        && lookup(name).is_none()
                }) {
                    return None;
                }
            }
            let value = crate::evaluate_make_expr(&raw, &expression).unwrap_or_else(|_| {
                unresolved.set(true);
                raw
            });
            Some(value.trim_matches('"').trim().to_owned())
        };

        let Some(name) = get("mmake") else { continue };
        let Some(archive) = get("archive") else {
            continue;
        };

        let decl = FetchDecl {
            name,
            archive,
            suffixes: get("suffixes").unwrap_or_default(),
            origins: get("archive_origins").unwrap_or_else(|| ".".to_owned()),
            checksums: get("checksums").unwrap_or_default(),
            normalization: get("normalization").unwrap_or_default(),
            normalized_size: get("normalized_size").unwrap_or_default(),
            location: get("location").unwrap_or_default(),
            destination: get("destination").unwrap_or_else(|| ".".to_owned()),
            base: get("base").unwrap_or_default(),
            patch_origins: get("patches_origins")
                .unwrap_or_else(|| format!("${{AROS_SOURCE_DIR}}/{dir}")),
            patches: get("patches_specs").unwrap_or_else(|| "::".to_owned()),
            dir: dir.clone(),
        };
        let decl = with_known_digests(decl);

        // Every field has to be fully resolved. A leftover Make construct is not
        // just unusable: it would reach the generated build file verbatim and
        // break its escaping, so this covers all fields, not only the paths.
        // `${...}` is fine, that is a CMake reference the generator expands.
        let carries_make_reference = [
            &decl.name,
            &decl.archive,
            &decl.suffixes,
            &decl.origins,
            &decl.checksums,
            &decl.normalization,
            &decl.normalized_size,
            &decl.location,
            &decl.destination,
            &decl.base,
            &decl.patch_origins,
            &decl.patches,
        ]
        .iter()
        .any(|field| field.contains("$("));
        if unresolved.get() || carries_make_reference {
            skipped.push(format!("{dir}: {}", decl.name));
            continue;
        }

        out.push(decl);
    }

    (out, skipped)
}

/// Reads the final `key=value` argument from a directive.
///
/// GNU Make macros receive the last assignment when an invocation repeats an
/// argument.  A few legacy declarations intentionally rely on that behaviour
/// (zlib supplies a broad destination first, then the concrete unpack path),
/// so using the first whitespace token would silently change the recipe.
/// `key=` without a value is an explicit empty argument.
fn last_arg_value(body: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=");
    let mut from = 0usize;
    let mut value = None;

    while let Some(relative_hit) = body[from..].find(&needle) {
        let hit = from + relative_hit;
        let boundary = hit == 0
            || body[..hit]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        let start = hit + needle.len();
        if boundary {
            let rest = &body[start..];
            if let Some(quoted) = rest.strip_prefix('"') {
                if let Some(end) = quoted.find('"') {
                    value = Some(quoted[..end].to_owned());
                    from = start + end + 2;
                    continue;
                }
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                value = Some(rest[..end].to_owned());
            }
        }
        from = hit + 1;
    }

    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_vars::{collect_vars, collect_vars_with_context};
    use crate::parser::{TargetContext, join_continuations};
    use std::path::PathBuf;

    const ACPICA: &str = r#"
ACPICAPACKAGE      := acpica
ACPICAVERSION      := 20260408
INTELID            := 917611

ACPICAREPOSITORIES := \
    cache:// \
    https://downloadmirror.intel.com/$(INTELID) \
    https://axrt.org/download/thirdparty
ACPICAARCHBASE     := $(ACPICAPACKAGE)-unix-$(ACPICAVERSION)
ACPICASRCDIR       := $(PORTSDIR)/acpica/$(ACPICAARCHBASE)

ACPICAPSPECS := $(ACPICAARCHBASE)-aros.diff:$(ACPICAARCHBASE):-f,-p1

%fetch mmake=acpica-fetch archive=$(ACPICAARCHBASE) \
    destination=$(PORTSDIR)/acpica \
    location=$(PORTSSOURCEDIR) \
    archive_origins=$(ACPICAREPOSITORIES) \
    suffixes="tar.gz" patches_specs=$(ACPICAPSPECS)
"#;

    #[test]
    fn a_known_archive_gets_its_digest_and_an_unknown_one_stays() {
        let fetch = |archive: &str| {
            collect_fetches(&format!(
                "%fetch mmake=demo-fetch archive={archive} destination=$(PORTSDIR)/demo suffixes=\"tar.xz tar.gz\" archive_origins=https://example.invalid\n"
            ), Path::new("demo")).0.remove(0)
        };
        let known = fetch("mesa-26.3.0");
        assert_eq!(known.suffixes, "tar.xz");
        assert!(known.checksums.starts_with("mesa-26.3.0.tar.xz=sha256:"));
        let unknown = fetch("other-1.0");
        assert_eq!(unknown.suffixes, "tar.xz tar.gz");
        assert!(unknown.checksums.is_empty());
    }

    #[test]
    fn resolves_the_acpica_declaration() {
        let (decls, skipped) = collect_fetches(ACPICA, &PathBuf::from("arch/all-native/acpica"));
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(decls.len(), 1);
        let d = &decls[0];
        assert_eq!(d.name, "acpica-fetch");
        assert_eq!(d.archive, "acpica-unix-20260408");
        assert_eq!(d.destination, "${AROS_PORTS_DIR}/acpica");
        assert!(d.base.is_empty());
        assert_eq!(d.location, "${AROS_PORTS_SOURCE_DIR}");
        assert_eq!(d.dir, "arch/all-native/acpica");
    }

    #[test]
    fn nested_variables_are_expanded() {
        let (decls, _) = collect_fetches(ACPICA, &PathBuf::from("arch/all-native/acpica"));
        let d = &decls[0];
        // $(ACPICAREPOSITORIES) -> the three origins, with $(INTELID) resolved.
        assert!(d.origins.contains("cache://"));
        assert!(
            d.origins
                .contains("https://downloadmirror.intel.com/917611")
        );
        assert!(d.origins.contains("https://axrt.org/download/thirdparty"));
        // $(ACPICAPSPECS) -> patch:subdir:options, all substituted.
        assert_eq!(
            d.patches,
            "acpica-unix-20260408-aros.diff:acpica-unix-20260408:-f,-p1"
        );
    }

    #[test]
    fn resolves_the_upstream_archive_version_and_existing_patch_from_source() {
        let root = crate::testing::root();
        let mesa = root.join("workbench/libs/mesa");
        let version = std::fs::read_to_string(mesa.join("mesa_def")).unwrap();
        let target = crate::testing::target_context("x86_64", "pc", "");
        let fetches = crate::parser::collect_mmakefile_fetches_with_context(
            &mesa.join("mmakefile.src"),
            &root,
            &target,
        )
        .unwrap();
        let fetch = fetches
            .iter()
            .find(|fetch| fetch.name == "mesa3d-fetch")
            .unwrap();
        let archive = format!("mesa-{}", version.trim());
        assert_eq!(fetch.archive, archive);
        assert!(mesa.join(format!("{archive}-aros.diff")).is_file());
        assert_eq!(fetch.patches, format!("{archive}-aros.diff:{archive}:-p1"));
    }

    #[test]
    fn selects_component_or_monorepo_fetches_from_upstream_make_conditions() {
        let root = crate::testing::root();
        let makefile = root.join("workbench/libs/llvm/mmakefile.src");
        let mut target = crate::testing::target_context("x86_64", "pc", "");
        for (version, monorepo) in [("11.0.0", false), ("23.1.0", true)] {
            target.target_llvm_ver = Some(version.to_owned());
            let content = aros_common::read_source(&makefile).unwrap();
            let (fetches, skipped, scope) = collect_source_fetches(
                &content,
                Path::new("workbench/libs/llvm"),
                &root,
                Some(&target),
                None,
            );
            let components = fetches
                .iter()
                .find(|fetch| fetch.name == "workbench-libs-llvm-fetch");
            let project = fetches
                .iter()
                .find(|fetch| fetch.name == "workbench-libs-llvm-project-fetch");
            if monorepo {
                assert!(components.is_none(), "{fetches:#?}");
                let fetch = project.unwrap_or_else(|| {
                    panic!(
                        "monorepo fetch missing: skipped={skipped:?}, patches={:?}",
                        scope.raw_at("LLVM_PROJECT_PATCHSPECS", usize::MAX)
                    )
                });
                assert_eq!(fetch.archive, format!("llvm-project-{version}.src"));
                assert!(
                    fetch
                        .patches
                        .split_whitespace()
                        .any(|patch| patch.ends_with(":-p1"))
                );
            } else {
                assert!(project.is_none(), "{fetches:#?}");
                let fetch = components.unwrap();
                assert_eq!(fetch.archive, format!("llvm-{version}.src"));
                assert_eq!(
                    fetch.patches,
                    format!("llvm-{version}.src-aros.diff:llvm-{version}.src:-p1")
                );
            }
        }
    }

    #[test]
    fn patch_origin_defaults_to_the_declaring_directory() {
        let (decls, _) = collect_fetches(ACPICA, &PathBuf::from("arch/all-native/acpica"));
        assert_eq!(
            decls[0].patch_origins,
            "${AROS_SOURCE_DIR}/arch/all-native/acpica"
        );
    }

    #[test]
    fn unresolved_variables_are_reported_not_emitted() {
        let src = "%fetch mmake=x archive=$(UNKNOWN_ARCHIVE) destination=$(PORTSDIR)/x\n";
        let (decls, skipped) = collect_fetches(src, &PathBuf::from("d"));
        assert!(decls.is_empty());
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].contains('x'));
    }

    #[test]
    fn suffix_default_matches_the_macro() {
        let src = "%fetch mmake=y archive=pkg-1.0 destination=$(PORTSDIR)/y\n";
        let (decls, _) = collect_fetches(src, &PathBuf::from("d"));
        assert_eq!(decls[0].suffixes, "");
    }

    #[test]
    fn an_empty_argument_is_not_a_missing_one() {
        for arguments in [
            "suffixes= location=$(PORTSSOURCEDIR)/font",
            "suffixes=\"\" location=$(PORTSSOURCEDIR)/font",
            "suffixes=tar.gz location=$(PORTSSOURCEDIR)/font suffixes=",
        ] {
            let src = format!("%fetch mmake=font archive=Font%5Bwght%5D.ttf {arguments}\n");
            let (decls, skipped) = collect_fetches(&src, &PathBuf::from("d"));
            assert!(skipped.is_empty(), "{arguments}");
            assert_eq!(decls[0].suffixes, "", "{arguments}");
            assert_eq!(decls[0].archive, "Font%5Bwght%5D.ttf");
        }
    }

    #[test]
    fn explicit_checksums_are_resolved_without_inference() {
        let digest = "0123456789abcdef".repeat(4);
        let src = format!(
            "VERSION := 1.0\n%fetch mmake=pkg-fetch archive=pkg-$(VERSION) \\\n+             destination=$(PORTSDIR)/pkg suffixes=\"tar.xz tar.gz\" \\\n+             checksums=\"pkg-$(VERSION).tar.xz=sha256:{digest} pkg-$(VERSION).tar.gz=sha256:{digest}\"\n"
        );
        let (decls, skipped) = collect_fetches(&src, &PathBuf::from("external/pkg"));
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(
            decls[0].checksums,
            format!("pkg-1.0.tar.xz=sha256:{digest} pkg-1.0.tar.gz=sha256:{digest}")
        );
    }

    #[test]
    fn subst_and_an_undefined_optional_patch_match_make() {
        // workbench/libs/expat uses subst in its release URL and deliberately
        // leaves the optional patch variable undefined.
        let src = "\
EXPATVERSION := 2.8.2
%fetch mmake=expat-fetch archive=expat-$(EXPATVERSION) \\
    destination=$(PORTSDIR)/expat location=$(PORTSSOURCEDIR) \\
    archive_origins=\"cache:// https://example.org/R_$(subst .,_,$(EXPATVERSION))\" \\
    suffixes=\"tar.bz2\" patches_specs=$(EXPATPATCHSPEC)
";
        let (decls, skipped) = collect_fetches(src, &PathBuf::from("workbench/libs/expat"));
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(decls.len(), 1);
        assert!(decls[0].origins.contains("R_2_8_2"));
        assert_eq!(decls[0].patches, "::");
    }

    #[test]
    fn target_conditionals_select_late_fetch_patch_values() {
        // The HEIC port declares its fetch recipes before a GNU-only
        // compatibility branch. Make expands these recipe variables after it
        // has parsed that branch; LLVM must not inherit the GNU patches.
        let src = r"
HEIFPATCHSPEC := base.diff:libheif:-p1
%fetch mmake=heif-fetch archive=heif destination=$(PORTSDIR)/heif \
    patches_specs=$(HEIFPATCHSPEC)
%fetch mmake=de265-fetch archive=de265 destination=$(PORTSDIR)/de265 \
    patches_specs=$(DE265PATCHSPEC)
ifeq ($(AROS_TOOLCHAIN),gnu)
DE265PATCHSPEC := compat.diff:libde265:-p1
HEIFPATCHSPEC += compat-cxx.diff:libheif:-p1
endif
";
        let collect = |toolchain: &str| {
            let target = TargetContext {
                cpu: None,
                platform: None,
                family: None,
                variant: None,
                toolchain: Some(toolchain.to_owned()),
                cpu32: None,
                use_mmu: None,
                float_abi: None,
                ..TargetContext::default()
            };
            let scope = collect_vars_with_context(&join_continuations(src), &target);
            collect_fetches_with_scope(src, Path::new("workbench/classes/datatypes/heic"), &scope)
        };

        let (llvm, skipped) = collect("llvm");
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(llvm[0].patches, "base.diff:libheif:-p1");
        assert_eq!(llvm[1].patches, "::");

        let (gnu, skipped) = collect("gnu");
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(
            gnu[0].patches,
            "base.diff:libheif:-p1 compat-cxx.diff:libheif:-p1"
        );
        assert_eq!(gnu[1].patches, "compat.diff:libde265:-p1");

        let unknown = collect_vars(&join_continuations(src));
        let (decls, skipped) = collect_fetches_with_scope(
            src,
            Path::new("workbench/classes/datatypes/heic"),
            &unknown,
        );
        assert!(decls.is_empty());
        assert_eq!(skipped.len(), 2);
    }

    #[test]
    fn explicit_target_selector_resolves_fetch_without_overriding_make() {
        let target = TargetContext {
            mesa_version: Some("26.2.5".to_owned()),
            ..TargetContext::default()
        };
        let source = "\
ifeq ($(OPT_MESAGL),26.2.5)
SUFFIX := tar.xz
endif
ARCHIVE := mesa-$(OPT_MESAGL)
%fetch mmake=mesa-fetch archive=$(ARCHIVE) suffixes=$(SUFFIX) destination=$(PORTSDIR)/mesa
";
        let scope = collect_vars_with_context(&join_continuations(source), &target);
        let (fetches, skipped) = collect_fetches_with_scope_and_context(
            source,
            Path::new("workbench/libs/mesa"),
            &scope,
            Some(&target),
            None,
        );
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(fetches.len(), 1);
        assert_eq!(fetches[0].archive, "mesa-26.2.5");
        assert_eq!(fetches[0].suffixes, "tar.xz");

        let local = "OPT_MESAGL := 20.0.8\n%fetch mmake=mesa-fetch archive=mesa-$(OPT_MESAGL) destination=$(PORTSDIR)/mesa\n";
        let scope = collect_vars_with_context(&join_continuations(local), &target);
        let (fetches, skipped) = collect_fetches_with_scope_and_context(
            local,
            Path::new("workbench/libs/mesa"),
            &scope,
            Some(&target),
            None,
        );
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(fetches[0].archive, "mesa-20.0.8");
    }

    #[test]
    fn unknown_make_branch_cannot_be_replaced_by_target_selector() {
        let target = TargetContext {
            mesa_version: Some("26.2.5".to_owned()),
            ..TargetContext::default()
        };
        let source = "\
ifeq ($(UNKNOWN_SWITCH),yes)
OPT_MESAGL := 20.0.8
endif
%fetch mmake=mesa-fetch archive=mesa-$(OPT_MESAGL) destination=$(PORTSDIR)/mesa
";
        let scope = collect_vars_with_context(&join_continuations(source), &target);
        let (fetches, skipped) = collect_fetches_with_scope_and_context(
            source,
            Path::new("workbench/libs/mesa"),
            &scope,
            Some(&target),
            None,
        );
        assert!(fetches.is_empty());
        assert_eq!(skipped, ["workbench/libs/mesa: mesa-fetch"]);
    }

    #[test]
    fn quotes_are_not_carried_into_the_value() {
        let src = "%fetch mmake=z archive=pkg-1 destination=$(PORTSDIR)/z suffixes=\"tar.gz\"\n";
        let (decls, _) = collect_fetches(src, &PathBuf::from("d"));
        assert_eq!(decls[0].suffixes, "tar.gz", "no stray quotes");
    }

    #[test]
    fn archive_representation_is_source_declared_not_url_inferred() {
        let src = "SIZE := 2337668\n%fetch mmake=tree archive=tree suffixes=tar.gz destination=$(PORTSDIR)/tree normalization=canonical-tar-gzip-v1 normalized_size=$(SIZE)\n";
        let (decls, skipped) = collect_fetches(src, Path::new("external/tree"));
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].normalization, "canonical-tar-gzip-v1");
        assert_eq!(decls[0].normalized_size, "2337668");

        let plain = "%fetch mmake=tree archive=tree suffixes=tar.gz destination=$(PORTSDIR)/tree archive_origins=https://chromium.googlesource.com/example\n";
        let (decls, skipped) = collect_fetches(plain, Path::new("external/tree"));
        assert!(skipped.is_empty(), "{skipped:?}");
        assert!(decls[0].normalization.is_empty());
        assert!(decls[0].normalized_size.is_empty());

        for field in ["normalization", "normalized_size"] {
            let src = format!(
                "%fetch mmake=tree archive=tree destination=$(PORTSDIR)/tree {field}=$(UNKNOWN)\n"
            );
            let (decls, skipped) = collect_fetches(&src, Path::new("external/tree"));
            assert!(decls.is_empty());
            assert_eq!(skipped, ["external/tree: tree"]);
        }
    }

    #[test]
    fn the_last_duplicate_argument_wins_and_base_is_preserved() {
        let src = "%fetch mmake=z archive=zlib destination=$(PORTSDIR)/zlib \\\n            base=$(PORTSDIR)/zlib destination=$(PORTSDIR)/zlib/zlib\n";
        let (decls, skipped) = collect_fetches(src, &PathBuf::from("workbench/libs/z"));
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(decls[0].base, "${AROS_PORTS_DIR}/zlib");
        assert_eq!(decls[0].destination, "${AROS_PORTS_DIR}/zlib/zlib");
    }

    #[test]
    fn distinguishes_machine_arch_from_the_compound_legacy_platform() {
        let src = "%fetch mmake=z archive=pkg-$(ARCH)-$(AROS_TARGET_PLATFORM) destination=$(PORTSDIR)/z\n";
        let (decls, skipped) = collect_fetches(src, &PathBuf::from("d"));
        assert!(skipped.is_empty(), "skipped: {skipped:?}");
        assert_eq!(
            decls[0].archive,
            "pkg-${AROS_TARGET_PLATFORM}-${AROS_TARGET_LEGACY_PLATFORM}"
        );
    }
}

#[test]
fn generated_and_object_locations_remain_distinct() {
    for (name, relative) in [("GENDIR", "gen"), ("OBJDIR", "gen/lib/example")] {
        let text = format!("%fetch mmake=sample archive=demo destination=$({name})/sample");
        let (declarations, rejections) = collect_fetches(&text, Path::new("lib/example"));
        assert!(rejections.is_empty(), "{rejections:?}");
        assert_eq!(
            declarations[0].destination,
            format!("${{CMAKE_BINARY_DIR}}/{relative}/sample")
        );
    }
}
