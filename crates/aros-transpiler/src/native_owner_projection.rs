//! Source-owned native MetaMake invocation evidence, never a producer factory.
//!
//! A policy explicitly selects a closed native context. It is not a claim that
//! configure was executed or that generated classic global files were read.

use crate::genmf_projection::{Limits as GenmfLimits, expand_bytes};
use crate::metamake_owner_graph::{Limits, MetaMakeOwnerGraph, Selection};
use crate::metamake_project::{ConfiguredProject, ProjectGlobals};
use crate::parser::TargetContext;
use aros_common::Diagnostic;
use aros_common::native_build_contract::LoadedNativeBuildContract;
use aros_common::native_build_contract::NATIVE_RESERVED_MAKE_VARIABLES;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[path = "native_arch_endpoint_effects.rs"]
mod arch_endpoint_effects;
#[path = "native_arch_lane_aliases.rs"]
mod arch_lane_aliases;
pub use arch_lane_aliases::VerifiedArchLaneAlias;
#[path = "native_assembly_headers.rs"]
mod assembly_headers;
#[path = "native_meta_semantics.rs"]
mod meta_semantics;
pub use meta_semantics::{NativeMetaSemanticsEvidence, NativeMetaSemanticsSelection};

#[cfg(test)]
#[path = "native_template_hook_tests.rs"]
mod template_hook_tests;

#[cfg(test)]
#[path = "native_meta_edge_origin_tests.rs"]
mod meta_edge_origin_tests;

const MAX_TOTAL_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema_version: u32,
    kind: String,
    profile: String,
    project: String,
    configuration_source: String,
    template: String,
    /// Configure substitutions are explicit policy choices, never guessed.
    substitutions: Vec<Binding>,
    /// Ordered projected global snapshots: host precedes target.
    global_snapshots: Vec<GlobalSnapshot>,
    /// Exact exported environment values, with no ambient fallback.
    environment: Vec<Binding>,
    host_environment: Vec<HostEnvironment>,
    declared_absent: Vec<String>,
    evidence_sources: Vec<String>,
    closed_environment: bool,
    out_of_source: bool,
    /// Closed source-owned permission for template-generated extension slots.
    /// This never applies to handwritten edges or concrete source owners.
    #[serde(default)]
    architecture_hook_families: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    name: String,
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GlobalSnapshot {
    source: String,
    configured_path: String,
    text: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HostEnvironment {
    host: String,
    bindings: Vec<Binding>,
}

/// Snapshots and complete metadata graph of one explicit native invocation.
#[derive(Debug)]
pub struct NativeOwnerProjection {
    /// Configuration captured from the validated native source contract.
    /// Architecture effects replay with this exact context, not an arbitrary
    /// caller-provided or ambient configuration.
    architecture_context: TargetContext,
    /// Project globals the policy binds (target.cfg/host.cfg snapshots and
    /// environment), as MetaMake substitutes them into #MM names.
    metamake_globals: BTreeMap<String, String>,
    graph: MetaMakeOwnerGraph,
    /// Expansion origins keyed by generated owner and directive-start line.
    /// A direct Make fragment intentionally has no template origin.
    expansion_origins: BTreeMap<(String, usize), crate::genmf_projection::ExpandedLineProvenance>,
    architecture_hook_families: BTreeSet<String>,
    /// Canonical generated MetaMake owner -> actual source input.
    owners: BTreeMap<String, String>,
    /// Complete discovered inputs at load time, excluding project-ignored directories.
    discovered_inputs: BTreeSet<String>,
    /// Project discovery policy applied to both the original and current walks.
    ignored_directories: BTreeSet<String>,
    /// Exact root-relative directories excluded from both walks (the calling
    /// engine's in-tree build directory); never matched by basename.
    excluded_paths: BTreeSet<String>,
    /// Exact original bytes; checked against the main parser and recaptured.
    pub snapshots: BTreeMap<String, String>,
    /// Source contract inputs available to configuration include replay.
    sealed_configuration_inputs: BTreeMap<String, String>,
    pub policy_sha256: String,
    pub expanded_bytes: usize,
}

#[derive(Debug, Serialize)]
pub struct OwnerSelectionEvidence {
    pub qualification: &'static str,
    /// True only after both invocation and required native input provenance
    /// have been verified. False never permits capability exclusions.
    pub capability_scope_proven: bool,
    pub policy_sha256: String,
    pub selected_source_files: BTreeSet<String>,
    /// Additional source owners named by the native dependency closure. This
    /// conservative union also protects implicit native link dependencies
    /// which the classic root metadata does not explicitly traverse.
    pub additional_native_source_files: BTreeSet<String>,
    /// Actual parser inputs of required native declarations, independently
    /// indexed from the source invocation metadata.
    pub native_parser_source_files: BTreeSet<String>,
    /// Available native endpoints without a bound parser input. Any such
    /// uncertainty prevents capability exclusions for this invocation.
    pub unbound_native_endpoints: BTreeSet<String>,
    pub reached_targets: BTreeSet<String>,
    pub missing_endpoints: BTreeSet<String>,
    pub snapshot_count: usize,
    pub expanded_bytes: usize,
}

/// An unsupported rule in a source recipe that this closed MetaMake invocation
/// never calls. This is scope evidence, not support for that rule's capability.
#[derive(Debug, Serialize)]
pub struct UninvokedCapabilityFailure {
    pub diagnostic: Diagnostic,
    pub invoking_recipes: BTreeSet<String>,
}

/// Required native endpoints and their independently captured parser origins.
#[derive(Clone, Copy)]
pub struct NativeInvocationSelection<'a> {
    pub roots: &'a [String],
    pub endpoints: &'a BTreeSet<String>,
    pub unavailable_endpoints: &'a BTreeSet<String>,
    pub parser_origins: &'a BTreeMap<String, BTreeSet<String>>,
}

/// Shared sealed source invocation facts, independent of boot/media contracts.
#[derive(Clone, Copy)]
pub struct NativeInvocationPolicy<'a> {
    pub profile: &'a str,
    pub projection: Option<&'a str>,
    pub inputs: &'a [aros_common::native_build_contract::NativeBuildInput],
}

impl NativeOwnerProjection {
    /// Exact text-expansion evidence for a declaration in this captured
    /// corpus. This is provenance only, never permission to omit an edge or
    /// to manufacture a producer. Direct source fragments have an empty macro
    /// stack; inputs not expanded by GenMF have no expansion record.
    #[must_use]
    pub fn expansion_origin(
        &self,
        declaration: &crate::metamake_owner_graph::TargetDeclarationProvenance,
    ) -> Option<&crate::genmf_projection::ExpandedLineProvenance> {
        if !self.graph.declarations().contains(declaration) {
            return None;
        }
        self.expansion_origins
            .get(&(declaration.file.clone(), declaration.expanded_line))
    }

    /// Load sealed policy/config/templates and verify supplied discovery against
    /// a fresh MetaMake walk. Source `.src` regenerates its owner instead of
    /// trusting an old generated mmakefile. No command or ambient variable runs.
    ///
    /// # Errors
    /// Refuses policy ambiguity, unbound globals, changed/nonregular inputs,
    /// unsupported reference syntax and bounded resource excess.
    pub fn load(
        root: &Path,
        native: &LoadedNativeBuildContract,
        files: &[PathBuf],
        host: &str,
        context: &TargetContext,
        excluded_paths: &BTreeSet<String>,
    ) -> Result<Option<Self>, String> {
        Self::load_invocation(
            root,
            NativeInvocationPolicy {
                profile: &native.contract.profile,
                projection: native.contract.metamake_projection.as_deref(),
                inputs: &native.contract.inputs,
            },
            files,
            host,
            context,
            excluded_paths,
        )
    }

    /// Validate the same closed source-owner proof for a build or consumer.
    ///
    /// # Errors
    /// Rejects incomplete discovery, unsealed policy, selector/configuration
    /// ambiguity, changed inputs or resource excess. Does not prove a build.
    pub fn load_invocation(
        root: &Path,
        invocation: NativeInvocationPolicy<'_>,
        files: &[PathBuf],
        host: &str,
        context: &TargetContext,
        excluded_paths: &BTreeSet<String>,
    ) -> Result<Option<Self>, String> {
        let Some(path) = invocation.projection else {
            return Ok(None);
        };
        let sealed = invocation
            .inputs
            .iter()
            .map(|input| (input.path.clone(), input.sha256.to_string()))
            .collect();
        let mut snapshots = BTreeMap::new();
        let (bytes, policy) = load_policy(
            context.input_root(root, path),
            path,
            invocation.profile,
            &sealed,
            &mut snapshots,
        )?;
        validate_policy_identity(&policy, invocation.profile, files.len())?;
        load_evidence_sources(root, &policy, &sealed, &mut snapshots)?;
        let project = load_project(root, &policy, &sealed, &mut snapshots)?;
        let (globals, absent) = load_globals(&policy, &project, host, context)?;
        let discovered =
            verify_complete_discovery(root, files, &project.ignored_directories, excluded_paths)?;
        let template = load_template(root, &policy, &sealed, &mut snapshots)?;
        let owners = build_owner_map(discovered.clone());
        let (expanded, expanded_bytes, expansion_origins) =
            expand_owners(root, &owners, &template, &sealed, &mut snapshots)?;
        let limits = Limits {
            preserve_empty_endpoints: true,
            max_total_bytes: MAX_TOTAL_BYTES,
            ..Limits::default()
        };
        let graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &expanded,
            &globals.values,
            &absent,
            limits,
        )?;
        let mut architecture_context = context.clone();
        architecture_context
            .native_configuration_inputs
            .clone_from(&sealed);
        let projection = Self {
            architecture_context,
            metamake_globals: globals.values,
            sealed_configuration_inputs: sealed,
            graph,
            expansion_origins,
            architecture_hook_families: policy.architecture_hook_families.into_iter().collect(),
            owners,
            discovered_inputs: discovered,
            ignored_directories: project.ignored_directories,
            excluded_paths: excluded_paths.clone(),
            snapshots,
            policy_sha256: aros_common::sha256_bytes(&bytes).to_string(),
            expanded_bytes,
        };
        projection.verify(root)?;
        Ok(Some(projection))
    }

    /// The complete source owner set, including virtual routes; no native
    /// producer or missing endpoint is inferred by this selection.
    ///
    /// # Errors
    /// Returns an error when graph traversal exceeds its resource limits or a
    /// selected owner has no corresponding discovered input.
    pub fn select(&self, roots: &[String]) -> Result<OwnerSelectionEvidence, String> {
        let Selection {
            reached_targets,
            missing_endpoints,
            selected_owner_files,
        } = self.graph.select(roots, Limits::default())?;
        let selected_source_files = selected_owner_files
            .iter()
            .map(|owner| {
                self.owners
                    .get(owner)
                    .cloned()
                    .ok_or_else(|| format!("owner has no bound input: {owner}"))
            })
            .collect::<Result<_, _>>()?;
        Ok(OwnerSelectionEvidence {
            qualification: "source-owner-metadata-not-producer-proof",
            capability_scope_proven: false,
            policy_sha256: self.policy_sha256.clone(),
            selected_source_files,
            additional_native_source_files: BTreeSet::new(),
            native_parser_source_files: BTreeSet::new(),
            unbound_native_endpoints: BTreeSet::new(),
            reached_targets,
            missing_endpoints,
            snapshot_count: self.snapshots.len(),
            expanded_bytes: self.expanded_bytes,
        })
    }

    /// Effective source inputs for the native parser. As in source-owned
    /// generation, `.src` supersedes its generated sibling; direct MetaMake
    /// fragments with no `.src` remain inputs. Discovery still binds both.
    pub fn effective_inputs(&self) -> impl Iterator<Item = &str> {
        self.owners.values().map(String::as_str)
    }

    /// Separate unowned parser failures from recipes outside the exact source
    /// invocation. Keep complete parsing and global inventories: metadata does
    /// not establish that a native producer exists or that a rule is supported.
    ///
    /// Only original parser-input identities are used, never a diagnostic's
    /// displayed path. A failure with any selected, unknown, or global origin
    /// remains fatal. Named failures retain the ordinary target-closure check.
    ///
    /// # Errors
    /// Refuses changed discovery/snapshots or invalid root selection. There is
    /// no default invocation when roots or a source policy are unavailable.
    pub fn scope_capability_failures(
        &self,
        root: &Path,
        selection: NativeInvocationSelection<'_>,
        failures: &mut Vec<Diagnostic>,
        origins: &BTreeMap<Diagnostic, BTreeSet<String>>,
        global_failures: &BTreeSet<Diagnostic>,
    ) -> Result<(OwnerSelectionEvidence, Vec<UninvokedCapabilityFailure>), String> {
        let NativeInvocationSelection {
            roots,
            endpoints: native_endpoints,
            unavailable_endpoints,
            parser_origins,
        } = selection;
        if roots.is_empty() || native_endpoints.is_empty() {
            return Err("capability scope requires resolved native roots".into());
        }
        self.verify(root)?;
        let mut evidence = self.select(roots)?;
        let native_roots: Vec<_> = native_endpoints.iter().cloned().collect();
        let native_sources = self.select(&native_roots)?.selected_source_files;
        evidence.additional_native_source_files = native_sources
            .difference(&evidence.selected_source_files)
            .cloned()
            .collect();
        let inputs: BTreeSet<_> = self.effective_inputs().map(str::to_owned).collect();
        for endpoint in native_endpoints {
            match parser_origins.get(endpoint) {
                Some(origins) if !origins.is_empty() && origins.is_subset(&inputs) => {
                    evidence
                        .native_parser_source_files
                        .extend(origins.iter().cloned());
                }
                _ if !unavailable_endpoints.contains(endpoint) => {
                    evidence.unbound_native_endpoints.insert(endpoint.clone());
                }
                _ => {}
            }
        }
        // A missing selected metadata root or an available native producer
        // without exact input provenance cannot establish a closed scope.
        // Preserve all failures instead of inferring an unrelated recipe.
        if roots
            .iter()
            .any(|root| evidence.missing_endpoints.contains(root))
            || !evidence.unbound_native_endpoints.is_empty()
        {
            return Ok((evidence, Vec::new()));
        }
        evidence.capability_scope_proven = true;
        let selected_sources = evidence
            .selected_source_files
            .union(&native_sources)
            .cloned()
            .chain(evidence.native_parser_source_files.iter().cloned())
            .collect();
        let excluded = partition_uninvoked_failures(
            failures,
            origins,
            global_failures,
            &inputs,
            &selected_sources,
        );
        Ok((evidence, excluded))
    }

    /// Recheck complete discovery and every captured policy, recipe and
    /// imported template before use.
    ///
    /// # Errors
    /// Returns an error if discovery changed or any captured input is
    /// unreadable or changed.
    pub fn verify(&self, root: &Path) -> Result<(), String> {
        verify_captured_discovery(
            root,
            &self.discovered_inputs,
            &self.ignored_directories,
            &self.excluded_paths,
        )?;
        verify_snapshot_digests(root, &self.architecture_context, &self.snapshots)
    }
}

fn partition_uninvoked_failures(
    failures: &mut Vec<Diagnostic>,
    origins: &BTreeMap<Diagnostic, BTreeSet<String>>,
    global_failures: &BTreeSet<Diagnostic>,
    inputs: &BTreeSet<String>,
    selected: &BTreeSet<String>,
) -> Vec<UninvokedCapabilityFailure> {
    let mut excluded = Vec::new();
    failures.retain(|diagnostic| {
        if diagnostic.code != aros_common::DiagnosticCode::CapabilityDrift
            || diagnostic.stage != aros_common::DiagnosticStage::CapabilityValidation
        {
            return true;
        }
        let named = diagnostic
            .context
            .as_ref()
            .and_then(|context| context.target.as_ref())
            .is_some();
        let Some(recipes) = origins.get(diagnostic) else {
            return true;
        };
        if named
            || global_failures.contains(diagnostic)
            || recipes.is_empty()
            || recipes
                .iter()
                .any(|recipe| !inputs.contains(recipe) || selected.contains(recipe))
        {
            return true;
        }
        excluded.push(UninvokedCapabilityFailure {
            diagnostic: diagnostic.clone(),
            invoking_recipes: recipes.clone(),
        });
        false
    });
    excluded
}

fn load_policy(
    root: &Path,
    path: &str,
    profile: &str,
    sealed: &BTreeMap<String, String>,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<(Vec<u8>, Policy), String> {
    let bytes = read_snapshot(root, path, 64 * 1024, snapshots)?;
    require_seal(path, &bytes, sealed)?;
    let policy: Policy = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if policy.profile != profile {
        return Err("native MetaMake policy profile differs from native build contract".into());
    }
    Ok((bytes, policy))
}

fn validate_policy_identity(
    policy: &Policy,
    profile: &str,
    file_count: usize,
) -> Result<(), String> {
    if policy.schema_version != 1
        || policy.kind != "native-metamake-policy-v1"
        || policy.profile != profile
        || !policy.closed_environment
        || !policy.out_of_source
        || file_count > 20_000
    {
        return Err("native MetaMake policy identity or closed invocation is invalid".into());
    }
    if policy.evidence_sources.is_empty() || policy.evidence_sources.len() > 32 {
        return Err("native MetaMake policy requires bounded sealed source evidence".into());
    }
    let unique: BTreeSet<_> = policy.evidence_sources.iter().collect();
    if unique.len() != policy.evidence_sources.len() {
        return Err("duplicate native MetaMake evidence source".into());
    }
    validate_architecture_hook_families(&policy.architecture_hook_families)
}

fn validate_architecture_hook_families(names: &[String]) -> Result<(), String> {
    let families: BTreeSet<_> = names.iter().collect();
    if families.len() != names.len()
        || families
            .iter()
            .any(|family| !matches!(family.as_str(), "module" | "linklib" | "set-archincludes"))
    {
        return Err("native architecture hooks require unique closed template families".into());
    }
    Ok(())
}

fn load_evidence_sources(
    root: &Path,
    policy: &Policy,
    sealed: &BTreeMap<String, String>,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for source in &policy.evidence_sources {
        let bytes = read_snapshot(root, source, 1024 * 1024, snapshots)?;
        require_seal(source, &bytes, sealed)?;
    }
    Ok(())
}

fn load_project(
    root: &Path,
    policy: &Policy,
    sealed: &BTreeMap<String, String>,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<ConfiguredProject, String> {
    let bytes = read_snapshot(root, &policy.configuration_source, 64 * 1024, snapshots)?;
    require_seal(&policy.configuration_source, &bytes, sealed)?;
    let source = aros_common::text::decode_source_bytes(bytes);
    let config = substitute_configuration(&source, &policy.substitutions)?;
    let project = ConfiguredProject::parse(&config, &policy.project)?;
    if project.default_makefile != "mmakefile" || !project.added_makefiles.is_empty() {
        return Err("native MetaMake project discovery policy is unsupported".into());
    }
    validate_global_snapshot_paths(&project.global_variable_files, &policy.global_snapshots)?;
    Ok(project)
}

fn substitute_configuration(source: &str, substitutions: &[Binding]) -> Result<String, String> {
    let mut config = source.to_owned();
    let mut tokens = BTreeSet::new();
    for binding in substitutions {
        if binding.name.len() > 128
            || !binding.name.starts_with('@')
            || !binding.name.ends_with('@')
            || binding.value.contains(['@', '\n', '\r', '\0'])
            || !tokens.insert(&binding.name)
            || !config.contains(&binding.name)
        {
            return Err("invalid, duplicate or unused MetaMake substitution".into());
        }
        config = config.replace(&binding.name, &binding.value);
    }
    Ok(config)
}

fn validate_global_snapshot_paths(
    configured_paths: &[String],
    snapshots: &[GlobalSnapshot],
) -> Result<(), String> {
    if configured_paths.len() != snapshots.len() || snapshots.len() > 16 {
        return Err(
            "native MetaMake global snapshot count differs from project configuration".into(),
        );
    }
    let mut unique = BTreeSet::new();
    for (index, (configured, snapshot)) in configured_paths.iter().zip(snapshots).enumerate() {
        if configured != &snapshot.configured_path || !unique.insert(configured) {
            return Err(format!(
                "native MetaMake global snapshot {index} does not match its configured path/order"
            ));
        }
    }
    Ok(())
}

fn load_globals(
    policy: &Policy,
    project: &ConfiguredProject,
    host: &str,
    context: &TargetContext,
) -> Result<(ProjectGlobals, BTreeSet<String>), String> {
    let mut initial = project.variables.clone();
    add_bindings(&mut initial, &policy.environment)?;
    let selected_host = selected_host_environment(&policy.host_environment, host)?;
    add_bindings(&mut initial, &selected_host.bindings)?;
    let global_files = projected_global_files(policy)?;
    let globals = ProjectGlobals::parse(&initial, &global_files)?;
    let absent = declared_absent(policy)?;
    validate_context_selectors(&globals.values, &absent, context)?;
    Ok((globals, absent))
}

fn selected_host_environment<'a>(
    hosts: &'a [HostEnvironment],
    host: &str,
) -> Result<&'a HostEnvironment, String> {
    let identities: BTreeSet<_> = hosts.iter().map(|entry| &entry.host).collect();
    if identities.len() != hosts.len() || hosts.len() > 8 {
        return Err("ambiguous native MetaMake host bindings".into());
    }
    hosts
        .iter()
        .find(|entry| entry.host == host)
        .ok_or_else(|| "native MetaMake policy does not declare this host".into())
}

fn projected_global_files(policy: &Policy) -> Result<Vec<(String, String)>, String> {
    policy
        .global_snapshots
        .iter()
        .map(|snapshot| {
            if !policy.evidence_sources.contains(&snapshot.source) {
                return Err("projected globals have no sealed source provenance".to_owned());
            }
            Ok((snapshot.source.clone(), snapshot.text.clone()))
        })
        .collect()
}

fn declared_absent(policy: &Policy) -> Result<BTreeSet<String>, String> {
    let absent: BTreeSet<_> = policy.declared_absent.iter().cloned().collect();
    if absent.len() != policy.declared_absent.len() {
        return Err("duplicate explicitly absent MetaMake variable".into());
    }
    Ok(absent)
}

fn validate_context_selectors(
    globals: &BTreeMap<String, String>,
    absent: &BTreeSet<String>,
    context: &TargetContext,
) -> Result<(), String> {
    const FORWARDED_WHEN_SELECTED: &[&str] = &[
        "TARGET_LLVM_VER",
        "TARGET_LLVM_RUNTIMES_STYLE",
        "TARGET_RUST",
        "TARGET_RUST_VER",
    ];
    const REQUIRED: &[&str] = &[
        "AROS_TARGET_CPU",
        "CPU",
        "AROS_TARGET_ARCH",
        "ARCH",
        "FAMILY",
        "AROS_TARGET_VARIANT",
        "AROS_TOOLCHAIN",
        "AROS_TARGET_CPU32",
        "AROS_TARGET_PLATFORM",
    ];
    for name in REQUIRED {
        let expected = context.value_of(name).ok_or_else(|| {
            format!("native target context lacks required MetaMake selector {name}")
        })?;
        compare_selector(globals, absent, name, &expected, true)?;
    }
    for name in NATIVE_RESERVED_MAKE_VARIABLES {
        if REQUIRED.contains(name) {
            continue;
        }
        if let Some(expected) = context.value_of(name) {
            // The frontend forwards these from cache variables that default to
            // empty, so an empty value means it did not select one, not that
            // it selected the empty string. The sealed policy then supplies it.
            if expected.is_empty() && FORWARDED_WHEN_SELECTED.contains(name) {
                continue;
            }
            compare_selector(globals, absent, name, &expected, false)?;
        }
    }
    Ok(())
}

fn compare_selector(
    globals: &BTreeMap<String, String>,
    absent: &BTreeSet<String>,
    name: &str,
    expected: &str,
    required: bool,
) -> Result<(), String> {
    if absent.contains(name) {
        return Err(format!(
            "native MetaMake selector {name} is both context-bound and declared absent"
        ));
    }
    match globals.get(name) {
        Some(actual) if actual == expected => Ok(()),
        Some(_) => Err(format!(
            "native MetaMake selector {name} differs from target context"
        )),
        None if required => Err(format!(
            "native MetaMake policy does not bind required selector {name}"
        )),
        None => Ok(()),
    }
}

fn verify_complete_discovery(
    root: &Path,
    files: &[PathBuf],
    ignored_directories: &BTreeSet<String>,
    excluded_paths: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    if files.len() > 20_000 {
        return Err("native MetaMake discovery exceeds file budget".into());
    }
    let mut supplied = BTreeSet::new();
    for file in files {
        let name = meta_relative_name(root, file)?;
        if !path_has_ignored_directory(Path::new(&name), ignored_directories)
            && !path_is_excluded(Path::new(&name), excluded_paths)
            && !supplied.insert(name.to_owned())
        {
            return Err(format!("duplicate discovered MetaMake input: {name}"));
        }
    }
    let expected = discover_meta_files(root, ignored_directories, excluded_paths)?;
    compare_discovered_inputs(&expected, &supplied)?;
    Ok(expected)
}

fn verify_captured_discovery(
    root: &Path,
    discovered_inputs: &BTreeSet<String>,
    ignored_directories: &BTreeSet<String>,
    excluded_paths: &BTreeSet<String>,
) -> Result<(), String> {
    let current = discover_meta_files(root, ignored_directories, excluded_paths)?;
    compare_discovered_inputs(discovered_inputs, &current)
}

fn compare_discovered_inputs(
    expected: &BTreeSet<String>,
    current: &BTreeSet<String>,
) -> Result<(), String> {
    if expected != current {
        let missing: Vec<_> = expected.difference(current).take(5).cloned().collect();
        let extra: Vec<_> = current.difference(expected).take(5).cloned().collect();
        return Err(format!(
            "MetaMake input discovery changed; omitted={missing:?}, unexpected={extra:?}"
        ));
    }
    Ok(())
}

fn discover_meta_files(
    root: &Path,
    ignored_directories: &BTreeSet<String>,
    excluded_paths: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry.file_type().is_dir()
                || !(entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| ignored_directories.contains(name))
                    || entry
                        .path()
                        .strip_prefix(root)
                        .is_ok_and(|relative| path_is_excluded(relative, excluded_paths)))
        });
    let mut files = BTreeSet::new();
    for entry in walker {
        let entry = entry.map_err(|error| format!("cannot verify MetaMake discovery: {error}"))?;
        if entry.file_type().is_symlink()
            && !is_ignored_name(entry.file_name(), ignored_directories)
            && fs::metadata(entry.path()).is_ok_and(|metadata| metadata.is_dir())
        {
            return Err(format!(
                "MetaMake discovery cannot follow source directory symlink: {}",
                entry.path().display()
            ));
        }
        if is_meta_make_name(entry.file_name()) {
            let name = meta_relative_name(root, entry.path())?.to_owned();
            if !files.insert(name.clone()) {
                return Err(format!("duplicate filesystem MetaMake input: {name}"));
            }
            if files.len() > 20_000 {
                return Err("native MetaMake discovery exceeds file budget".into());
            }
        }
    }
    Ok(files)
}

fn build_owner_map(discovered: BTreeSet<String>) -> BTreeMap<String, String> {
    let mut owners = BTreeMap::new();
    for name in discovered {
        let source = name.ends_with("/mmakefile.src") || name == "mmakefile.src";
        let owner = if source {
            name.strip_suffix(".src").unwrap()
        } else {
            &name
        };
        if source || !owners.contains_key(owner) {
            owners.insert(owner.to_owned(), name);
        }
    }
    owners
}

fn load_template(
    root: &Path,
    policy: &Policy,
    sealed: &BTreeMap<String, String>,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<PathBuf, String> {
    let bytes = read_snapshot(
        root,
        &policy.template,
        GenmfLimits::default().max_template_bytes as u64,
        snapshots,
    )?;
    require_seal(&policy.template, &bytes, sealed)?;
    aros_common::canonical_source_file(root, Path::new(&policy.template))
        .map_err(|error| error.to_string())
}

type ExpansionOrigins = BTreeMap<(String, usize), crate::genmf_projection::ExpandedLineProvenance>;

fn expand_owners(
    root: &Path,
    owners: &BTreeMap<String, String>,
    template: &Path,
    sealed: &BTreeMap<String, String>,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<(BTreeMap<String, String>, usize, ExpansionOrigins), String> {
    let mut expanded = BTreeMap::new();
    let mut expanded_bytes = 0usize;
    let mut expansion_origins = ExpansionOrigins::new();
    for (owner, source) in owners {
        let bytes = read_snapshot(root, source, 1024 * 1024, snapshots)?;
        let text = if Path::new(source)
            .file_name()
            .is_some_and(|name| name == "mmakefile.src")
        {
            let expansion = expand_bytes(
                &bytes,
                &root.join(source),
                template,
                GenmfLimits {
                    metadata_provenance_only: true,
                    ..GenmfLimits::default()
                },
            )
            .map_err(|error| error.to_string())?;
            // Keep only complete directive starts. Provenance of generated
            // commands never serves as a metadata admission shortcut.
            for origin in expansion.provenance {
                let fragment = &expansion.text[origin.output_start_byte..origin.output_end_byte];
                if fragment.starts_with("#MM") {
                    let key = (owner.clone(), origin.output_line);
                    if expansion_origins.insert(key, origin).is_some() {
                        return Err("ambiguous GenMF metadata line provenance".into());
                    }
                }
            }
            retain_template_snapshots(root, expansion.template_snapshots, sealed, snapshots)?;
            expansion.text
        } else {
            String::from_utf8(bytes.clone())
                .unwrap_or_else(|_| bytes.into_iter().map(char::from).collect())
        };
        expanded_bytes = expanded_bytes
            .checked_add(text.len())
            .filter(|total| *total <= MAX_TOTAL_BYTES)
            .ok_or("native MetaMake expanded corpus exceeds 128 MiB")?;
        expanded.insert(owner.clone(), text);
    }
    Ok((expanded, expanded_bytes, expansion_origins))
}

fn retain_template_snapshots(
    root: &Path,
    inputs: Vec<crate::genmf_projection::TemplateSnapshot>,
    sealed: &BTreeMap<String, String>,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for input in inputs {
        let path = meta_relative_name(root, &input.path)?.to_owned();
        require_seal(&path, &input.bytes, sealed)?;
        retain_snapshot(snapshots, &path, &input.bytes)?;
    }
    Ok(())
}

fn verify_snapshot_digests(
    root: &Path,
    context: &TargetContext,
    snapshots: &BTreeMap<String, String>,
) -> Result<(), String> {
    for (path, digest) in snapshots {
        let mut recaptured = BTreeMap::new();
        let bytes = read_snapshot(
            context.input_root(root, path),
            path,
            8 * 1024 * 1024,
            &mut recaptured,
        )?;
        if aros_common::sha256_bytes(&bytes).as_str() != digest {
            return Err(format!("MetaMake projection input changed: {path}"));
        }
    }
    Ok(())
}

fn meta_relative_name<'a>(root: &Path, path: &'a Path) -> Result<&'a str, String> {
    path.strip_prefix(root)
        .map_err(|error| error.to_string())?
        .to_str()
        .ok_or_else(|| "non-UTF-8 MetaMake source path".into())
}

fn path_has_ignored_directory(path: &Path, ignored_directories: &BTreeSet<String>) -> bool {
    path.components().any(|component| {
        ignored_directories
            .iter()
            .any(|ignored| component.as_os_str() == std::ffi::OsStr::new(ignored))
    })
}

/// Whether `path` is, or lies below, one of the exact excluded directories.
fn path_is_excluded(path: &Path, excluded_paths: &BTreeSet<String>) -> bool {
    excluded_paths
        .iter()
        .any(|excluded| path.starts_with(Path::new(excluded)))
}

fn is_ignored_name(name: &std::ffi::OsStr, ignored_directories: &BTreeSet<String>) -> bool {
    name.to_str()
        .is_some_and(|name| ignored_directories.contains(name))
}

fn is_meta_make_name(name: &std::ffi::OsStr) -> bool {
    matches!(name.to_str(), Some("mmakefile.src" | "mmakefile"))
}

fn add_bindings(values: &mut BTreeMap<String, String>, bindings: &[Binding]) -> Result<(), String> {
    if bindings.len() > 128 {
        return Err("MetaMake environment binding budget exceeded".into());
    }
    for binding in bindings {
        if values
            .insert(binding.name.clone(), binding.value.clone())
            .is_some()
        {
            return Err(format!(
                "duplicate MetaMake environment binding: {}",
                binding.name
            ));
        }
    }
    Ok(())
}

fn read_snapshot(
    root: &Path,
    relative: &str,
    limit: u64,
    snapshots: &mut BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    let path = aros_common::canonical_source_file(root, Path::new(relative))
        .map_err(|error| error.to_string())?;
    let (_, bytes) = aros_common::measure_regular_file_bounded(&path, limit)
        .map_err(|error| error.to_string())?
        .ok_or("missing MetaMake projection input")?;
    retain_snapshot(snapshots, relative, &bytes)?;
    Ok(bytes)
}

fn retain_snapshot(
    snapshots: &mut BTreeMap<String, String>,
    path: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let digest = aros_common::sha256_bytes(bytes).to_string();
    if snapshots.get(path).is_some_and(|old| old != &digest) {
        return Err(format!(
            "MetaMake projection input changed during expansion: {path}"
        ));
    }
    snapshots.insert(path.to_owned(), digest);
    Ok(())
}

fn require_seal(path: &str, bytes: &[u8], seals: &BTreeMap<String, String>) -> Result<(), String> {
    if seals
        .get(path)
        .is_none_or(|digest| digest != aros_common::sha256_bytes(bytes).as_str())
    {
        return Err(format!(
            "native MetaMake policy input is not sealed: {path}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn architecture_families_are_closed_unique_and_opt_in() {
        assert!(validate_architecture_hook_families(&[]).is_ok());
        assert!(
            validate_architecture_hook_families(&[
                "module".into(),
                "linklib".into(),
                "set-archincludes".into()
            ])
            .is_ok()
        );
        for names in [
            vec!["module".into(), "module".into()],
            vec!["unknown".into()],
            vec!["kernel-exec-riscv".into()],
        ] {
            assert!(validate_architecture_hook_families(&names).is_err());
        }
    }

    fn unowned_failure() -> Diagnostic {
        Diagnostic::error(
            aros_common::DiagnosticCode::CapabilityDrift,
            aros_common::DiagnosticStage::CapabilityValidation,
            "unsupported source rule",
        )
        .with_location(aros_common::SourceLocation::new("foreign/display-path.src"))
    }

    #[test]
    fn capability_scope_uses_all_parser_origins_not_the_displayed_location() {
        let diagnostic = unowned_failure();
        let inputs = BTreeSet::from([
            "selected/mmakefile.src".into(),
            "other/mmakefile.src".into(),
        ]);
        let selected = BTreeSet::from(["selected/mmakefile.src".into()]);
        let mut failures = vec![diagnostic.clone()];
        let origins = BTreeMap::from([(
            diagnostic.clone(),
            BTreeSet::from(["other/mmakefile.src".into()]),
        )]);
        let excluded = partition_uninvoked_failures(
            &mut failures,
            &origins,
            &BTreeSet::new(),
            &inputs,
            &selected,
        );
        assert!(failures.is_empty());
        assert_eq!(excluded.len(), 1);
        assert_eq!(excluded[0].invoking_recipes, origins[&diagnostic]);

        let origins = BTreeMap::from([(diagnostic.clone(), inputs.clone())]);
        let mut failures = vec![diagnostic.clone()];
        assert!(
            partition_uninvoked_failures(
                &mut failures,
                &origins,
                &BTreeSet::new(),
                &inputs,
                &selected
            )
            .is_empty()
        );
        assert_eq!(failures, [diagnostic]);
    }

    #[test]
    fn capability_scope_keeps_unknown_empty_and_global_origins_fatal() {
        let diagnostic = unowned_failure();
        let inputs = BTreeSet::from(["other/mmakefile.src".into()]);
        let unknown = BTreeSet::from(["unknown/mmakefile.src".into()]);
        for recipes in [BTreeSet::new(), unknown] {
            let mut failures = vec![diagnostic.clone()];
            let origins = BTreeMap::from([(diagnostic.clone(), recipes)]);
            assert!(
                partition_uninvoked_failures(
                    &mut failures,
                    &origins,
                    &BTreeSet::new(),
                    &inputs,
                    &BTreeSet::new()
                )
                .is_empty()
            );
            assert_eq!(failures.as_slice(), std::slice::from_ref(&diagnostic));
        }
        let mut failures = vec![diagnostic.clone()];
        assert!(
            partition_uninvoked_failures(
                &mut failures,
                &BTreeMap::new(),
                &BTreeSet::new(),
                &inputs,
                &BTreeSet::new()
            )
            .is_empty()
        );
        assert_eq!(failures.as_slice(), std::slice::from_ref(&diagnostic));
        let origins = BTreeMap::from([(diagnostic.clone(), inputs.clone())]);
        let mut failures = vec![diagnostic.clone()];
        assert!(
            partition_uninvoked_failures(
                &mut failures,
                &origins,
                &BTreeSet::from([diagnostic.clone()]),
                &inputs,
                &BTreeSet::new()
            )
            .is_empty()
        );
        assert_eq!(failures, [diagnostic]);
    }

    #[test]
    fn named_capability_failures_retain_target_closure_validation() {
        let diagnostic = unowned_failure().with_context(aros_common::DiagnosticContext {
            target: Some("named-owner".into()),
            ..Default::default()
        });
        let inputs = BTreeSet::from(["other/mmakefile.src".into()]);
        let origins = BTreeMap::from([(diagnostic.clone(), inputs.clone())]);
        let mut failures = vec![diagnostic.clone()];
        assert!(
            partition_uninvoked_failures(
                &mut failures,
                &origins,
                &BTreeSet::new(),
                &inputs,
                &BTreeSet::new()
            )
            .is_empty()
        );
        assert_eq!(failures, [diagnostic]);
    }

    #[test]
    fn source_and_graph_errors_are_not_capability_scope_exemptions() {
        let mut diagnostic = unowned_failure();
        diagnostic.code = aros_common::DiagnosticCode::GraphValidation;
        diagnostic.stage = aros_common::DiagnosticStage::GraphValidation;
        let inputs = BTreeSet::from(["other/mmakefile.src".into()]);
        let origins = BTreeMap::from([(diagnostic.clone(), inputs.clone())]);
        let mut failures = vec![diagnostic.clone()];
        assert!(
            partition_uninvoked_failures(
                &mut failures,
                &origins,
                &BTreeSet::new(),
                &inputs,
                &BTreeSet::new()
            )
            .is_empty()
        );
        assert_eq!(failures, [diagnostic]);
    }

    #[test]
    fn capability_scope_requires_nonempty_roots_before_mutating_failures() {
        let root = tempfile::tempdir().unwrap();
        let projection = projection_for_discovery(root.path(), BTreeSet::new());
        let diagnostic = unowned_failure();
        let mut failures = vec![diagnostic.clone()];
        let error = projection
            .scope_capability_failures(
                root.path(),
                NativeInvocationSelection {
                    roots: &[],
                    endpoints: &BTreeSet::new(),
                    unavailable_endpoints: &BTreeSet::new(),
                    parser_origins: &BTreeMap::new(),
                },
                &mut failures,
                &BTreeMap::new(),
                &BTreeSet::new(),
            )
            .unwrap_err();
        assert!(error.contains("resolved native roots"));
        assert_eq!(failures, [diagnostic]);
    }

    #[test]
    fn unbound_native_producer_prevents_all_exclusions() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("extra")).unwrap();
        fs::write(root.path().join("mmakefile.src"), "#MM root\n").unwrap();
        fs::write(root.path().join("extra/mmakefile.src"), "#MM extra\n").unwrap();
        let mut projection = projection_for_discovery(root.path(), BTreeSet::new());
        projection.graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &BTreeMap::from([
                ("mmakefile".into(), "#MM root\n".into()),
                ("extra/mmakefile".into(), "#MM extra\n".into()),
            ]),
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
        )
        .unwrap();
        let diagnostic = unowned_failure();
        let origins = BTreeMap::from([(
            diagnostic.clone(),
            BTreeSet::from(["extra/mmakefile.src".into()]),
        )]);
        let endpoints = BTreeSet::from(["root".into(), "unmapped-provider".into()]);
        let parser_origins =
            BTreeMap::from([("root".into(), BTreeSet::from(["mmakefile.src".into()]))]);
        let mut failures = vec![diagnostic.clone()];
        let (evidence, excluded) = projection
            .scope_capability_failures(
                root.path(),
                NativeInvocationSelection {
                    roots: &["root".into()],
                    endpoints: &endpoints,
                    unavailable_endpoints: &BTreeSet::new(),
                    parser_origins: &parser_origins,
                },
                &mut failures,
                &origins,
                &BTreeSet::new(),
            )
            .unwrap();
        assert_eq!(
            evidence.unbound_native_endpoints,
            BTreeSet::from(["unmapped-provider".into()])
        );
        assert!(!evidence.capability_scope_proven);
        assert!(excluded.is_empty());
        assert_eq!(failures, [diagnostic]);
    }

    #[test]
    fn absent_metadata_root_prevents_exclusions_even_with_native_provenance() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("mmakefile.src"), "#MM root\n").unwrap();
        let projection = projection_for_discovery(root.path(), BTreeSet::new());
        let diagnostic = unowned_failure();
        let origins =
            BTreeMap::from([(diagnostic.clone(), BTreeSet::from(["mmakefile.src".into()]))]);
        let endpoints = BTreeSet::from(["absent-root".into()]);
        let parser_origins = BTreeMap::from([(
            "absent-root".into(),
            BTreeSet::from(["mmakefile.src".into()]),
        )]);
        let mut failures = vec![diagnostic.clone()];
        let (_, excluded) = projection
            .scope_capability_failures(
                root.path(),
                NativeInvocationSelection {
                    roots: &["absent-root".into()],
                    endpoints: &endpoints,
                    unavailable_endpoints: &BTreeSet::new(),
                    parser_origins: &parser_origins,
                },
                &mut failures,
                &origins,
                &BTreeSet::new(),
            )
            .unwrap();
        assert!(excluded.is_empty());
        assert_eq!(failures, [diagnostic]);
    }

    fn selector_globals() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("AROS_TARGET_CPU".into(), "riscv".into()),
            ("CPU".into(), "riscv".into()),
            ("AROS_TARGET_ARCH".into(), "esp32p4".into()),
            ("ARCH".into(), "esp32p4".into()),
            ("AROS_TARGET_PLATFORM".into(), "esp32p4-riscv".into()),
            ("FAMILY".into(), String::new()),
            ("AROS_TARGET_VARIANT".into(), String::new()),
            ("AROS_TOOLCHAIN".into(), "gnu".into()),
            ("AROS_TARGET_CPU32".into(), String::new()),
        ])
    }

    fn selector_context() -> TargetContext {
        TargetContext {
            cpu: Some("riscv".into()),
            platform: Some("esp32p4".into()),
            family: Some(String::new()),
            variant: Some(String::new()),
            toolchain: Some("gnu".into()),
            cpu32: Some(String::new()),
            ..TargetContext::default()
        }
    }

    fn projection_for_discovery(
        root: &Path,
        ignored_directories: BTreeSet<String>,
    ) -> NativeOwnerProjection {
        let discovered_inputs =
            discover_meta_files(root, &ignored_directories, &BTreeSet::new()).unwrap();
        let owners = build_owner_map(discovered_inputs.clone());
        let metadata = owners
            .keys()
            .map(|owner| (owner.clone(), "#MM root\n".to_owned()))
            .collect();
        let graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &metadata,
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
        )
        .unwrap();
        NativeOwnerProjection {
            architecture_context: TargetContext::default(),
            metamake_globals: BTreeMap::new(),
            sealed_configuration_inputs: BTreeMap::new(),
            graph,
            expansion_origins: BTreeMap::new(),
            architecture_hook_families: BTreeSet::new(),
            owners,
            discovered_inputs,
            ignored_directories,
            excluded_paths: BTreeSet::new(),
            snapshots: BTreeMap::new(),
            policy_sha256: String::new(),
            expanded_bytes: 0,
        }
    }

    #[test]
    fn global_snapshots_bind_exact_configured_paths_in_order() {
        let configured = vec!["host.cfg".into(), "target.cfg".into()];
        let snapshots = vec![
            GlobalSnapshot {
                source: "host.cfg.in".into(),
                configured_path: "host.cfg".into(),
                text: String::new(),
            },
            GlobalSnapshot {
                source: "target.cfg.in".into(),
                configured_path: "target.cfg".into(),
                text: String::new(),
            },
        ];
        assert!(validate_global_snapshot_paths(&configured, &snapshots).is_ok());
        assert!(
            validate_global_snapshot_paths(
                &configured,
                &snapshots.into_iter().rev().collect::<Vec<_>>()
            )
            .is_err()
        );
    }

    #[test]
    fn assembly_header_proof_replays_sealed_source_and_concrete_ownership() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("hardware/header");
        fs::create_dir_all(&directory).unwrap();
        let recipe = "hardware/header/mmakefile.src";
        let owner = "hardware/header/mmakefile";
        let source = r#"OBJDIR := $(GENDIR)/header
GENINCDIR := $(GENDIR)/include
#MM
provider : $(GENINCDIR)/generated/table.h
#MM aggregate : prep provider
#MM
aggregate:
	@$(NOP)
GREPTOKEN := ".asciz"
$(OBJDIR)/table.s : $(SRCDIR)/$(CURDIR)/table.c | $(OBJDIR)
	@$(ECHO) "Compiling  $<..."
	@$(TARGET_CC) $(TARGET_SYSROOT) $(CFLAGS) $(PRIV_EXEC_INCLUDES) -S $< -o $@
$(GENINCDIR)/generated/table.h : $(OBJDIR)/table.s | $(GENINCDIR)/generated
	@$(ECHO) Generating $@...
	@grep $(GREPTOKEN) $< | cut -d'"' -f2 | sed 's/\$$//g' >$@
"#;
        fs::write(directory.join("mmakefile.src"), source).unwrap();
        fs::write(directory.join("table.c"), "int table;\n").unwrap();
        let context = TargetContext {
            toolchain: Some("gnu".into()),
            make_variables: BTreeMap::from([
                ("TARGET_CC".into(), "$(NATIVE_TARGET_CC)".into()),
                ("TARGET_SYSROOT".into(), String::new()),
                ("CFLAGS".into(), "-O2".into()),
                ("PRIV_EXEC_INCLUDES".into(), String::new()),
            ]),
            ..TargetContext::default()
        };
        let mut projection = projection_for_discovery(root.path(), BTreeSet::new());
        projection.architecture_context = context.clone();
        projection.snapshots.insert(
            recipe.into(),
            aros_common::sha256_bytes(source.as_bytes()).to_string(),
        );
        let metadata = BTreeMap::from([(
            owner.into(),
            "#MM provider\n#MM aggregate : prep provider\n".into(),
        )]);
        projection.graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &metadata,
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
        )
        .unwrap();
        let mut dirs = crate::dirs::DirVars::load(root.path());
        dirs.bind_native_target_tool_roles();
        let (headers, rejections) = crate::assembly_headers::collect_from_snapshot(
            source,
            &context,
            &dirs,
            root.path(),
            Path::new("hardware/header"),
        );
        assert!(rejections.is_empty(), "{rejections:?}");
        assert_eq!(headers.len(), 1);
        projection
            .verify_assembly_headers(root.path(), &headers)
            .unwrap();
        fs::create_dir(root.path().join("config")).unwrap();
        let configuration = "AROS_DEVELOPER = $(TARGETDIR)/SYS/Developer\n";
        fs::write(root.path().join("config/make.cfg.in"), configuration).unwrap();
        assert!(
            projection
                .verify_assembly_headers(root.path(), &headers)
                .is_err()
        );
        projection.sealed_configuration_inputs.insert(
            "config/make.cfg.in".into(),
            aros_common::sha256_bytes(configuration.as_bytes()).to_string(),
        );
        projection
            .verify_assembly_headers(root.path(), &headers)
            .unwrap();
        fs::write(
            root.path().join("config/make.cfg.in"),
            "AROS_DEVELOPER = changed\n",
        )
        .unwrap();
        assert!(
            projection
                .verify_assembly_headers(root.path(), &headers)
                .is_err()
        );
        fs::write(root.path().join("config/make.cfg.in"), configuration).unwrap();
        let mut changed = headers.clone();
        changed[0].arguments.push("-O3".into());
        assert!(
            projection
                .verify_assembly_headers(root.path(), &changed)
                .is_err()
        );
        let duplicates = vec![headers[0].clone(), headers[0].clone()];
        assert!(
            projection
                .verify_assembly_headers(root.path(), &duplicates)
                .is_err()
        );
        let mut ambiguous = metadata.clone();
        ambiguous.insert("other/mmakefile".into(), "#MM provider\n".into());
        projection.graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &ambiguous,
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
        )
        .unwrap();
        assert!(
            projection
                .verify_assembly_headers(root.path(), &headers)
                .is_err()
        );
        projection.graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &metadata,
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
        )
        .unwrap();
        fs::write(
            directory.join("mmakefile.src"),
            format!("{source}# changed\n"),
        )
        .unwrap();
        assert!(
            projection
                .verify_assembly_headers(root.path(), &headers)
                .is_err()
        );
    }

    #[test]
    fn native_policy_selectors_must_match_profile_context() {
        let globals = selector_globals();
        let context = selector_context();
        assert!(validate_context_selectors(&globals, &BTreeSet::new(), &context).is_ok());

        let mut wrong = globals;
        wrong.insert("ARCH".into(), "riscv".into());
        assert!(
            validate_context_selectors(&wrong, &BTreeSet::new(), &context)
                .unwrap_err()
                .contains("ARCH differs")
        );
    }

    #[test]
    fn an_unselected_llvm_or_rust_selector_does_not_contradict_the_sealed_policy() {
        let mut globals = selector_globals();
        globals.insert("TARGET_LLVM_RUNTIMES_STYLE".into(), "separate".into());
        let mut context = selector_context();
        // CMake forwards the cache variable's empty default.
        context.target_llvm_runtimes_style = Some(String::new());
        assert!(validate_context_selectors(&globals, &BTreeSet::new(), &context).is_ok());
        // A selected value still has to match the policy.
        context.target_llvm_runtimes_style = Some("shared".into());
        assert!(
            validate_context_selectors(&globals, &BTreeSet::new(), &context)
                .unwrap_err()
                .contains("TARGET_LLVM_RUNTIMES_STYLE differs")
        );
        // The selectors that define the target keep comparing empty values.
        let mut wrong = selector_globals();
        wrong.insert("FAMILY".into(), "other".into());
        assert!(
            validate_context_selectors(&wrong, &BTreeSet::new(), &selector_context())
                .unwrap_err()
                .contains("FAMILY differs")
        );
    }

    #[test]
    fn context_known_selector_cannot_be_declared_absent() {
        assert!(
            validate_context_selectors(
                &selector_globals(),
                &BTreeSet::from(["FAMILY".into()]),
                &selector_context(),
            )
            .unwrap_err()
            .contains("both context-bound and declared absent")
        );
    }

    #[test]
    fn missing_environment_name_is_not_silently_emptied() {
        let files = BTreeMap::from([("fixture/mmakefile".into(), "#MM root-$(UNKNOWN)\n".into())]);
        let error = MetaMakeOwnerGraph::parse_with_declared_absence(
            &files,
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
        )
        .unwrap_err();
        assert!(error.contains("unbound"));
    }

    #[test]
    fn native_projection_keeps_empty_endpoint_as_missing_not_as_a_target() {
        let files = BTreeMap::from([("fixture/mmakefile".into(), "#MM- root : $(EMPTY)\n".into())]);
        let graph = MetaMakeOwnerGraph::parse_with_declared_absence(
            &files,
            &BTreeMap::from([("EMPTY".into(), String::new())]),
            &BTreeSet::new(),
            Limits {
                preserve_empty_endpoints: true,
                ..Limits::default()
            },
        )
        .unwrap();
        let selected = graph.select(&["root".into()], Limits::default()).unwrap();
        assert_eq!(selected.missing_endpoints, BTreeSet::from([String::new()]));
        assert!(!selected.reached_targets.contains(""));
    }

    #[test]
    fn policy_inputs_must_match_seals() {
        let seals = BTreeMap::from([(
            "policy.json".into(),
            aros_common::sha256_bytes(b"sealed policy").to_string(),
        )]);
        assert!(require_seal("policy.json", b"sealed policy", &seals).is_ok());
        assert!(require_seal("policy.json", b"changed policy", &seals).is_err());
    }

    #[test]
    fn source_and_template_snapshot_drift_is_rejected() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("config")).unwrap();
        fs::create_dir_all(root.path().join("module")).unwrap();
        fs::write(root.path().join("config/make.tmpl"), "template-v1").unwrap();
        fs::write(root.path().join("module/mmakefile.src"), "source-v1").unwrap();
        let expected = BTreeMap::from([
            (
                "config/make.tmpl".into(),
                aros_common::sha256_bytes(b"template-v1").to_string(),
            ),
            (
                "module/mmakefile.src".into(),
                aros_common::sha256_bytes(b"source-v1").to_string(),
            ),
        ]);
        let mut projection = projection_for_discovery(root.path(), BTreeSet::new());
        projection.snapshots = expected;
        assert!(projection.verify(root.path()).is_ok());
        fs::write(root.path().join("module/mmakefile.src"), "source-v2").unwrap();
        assert!(
            projection
                .verify(root.path())
                .unwrap_err()
                .contains("module/mmakefile.src")
        );
        fs::write(root.path().join("module/mmakefile.src"), "source-v1").unwrap();
        fs::write(root.path().join("config/make.tmpl"), "template-v2").unwrap();
        assert!(
            projection
                .verify(root.path())
                .unwrap_err()
                .contains("config/make.tmpl")
        );
    }

    #[test]
    fn verify_rejects_added_recipe_after_projection_load() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("original")).unwrap();
        fs::write(root.path().join("original/mmakefile.src"), "#MM root\n").unwrap();
        let projection = projection_for_discovery(root.path(), BTreeSet::new());

        fs::create_dir_all(root.path().join("added")).unwrap();
        fs::write(root.path().join("added/mmakefile"), "#MM added\n").unwrap();
        let error = projection.verify(root.path()).unwrap_err();
        assert!(error.contains("added/mmakefile"));
        assert!(error.contains("unexpected"));
    }

    #[test]
    fn verify_rejects_removed_recipe_after_projection_load() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("original")).unwrap();
        let recipe = root.path().join("original/mmakefile.src");
        fs::write(&recipe, "#MM root\n").unwrap();
        let projection = projection_for_discovery(root.path(), BTreeSet::new());

        fs::remove_file(recipe).unwrap();
        let error = projection.verify(root.path()).unwrap_err();
        assert!(error.contains("original/mmakefile.src"));
        assert!(error.contains("omitted"));
    }

    #[test]
    fn verify_rejects_generated_recipe_added_beside_source_recipe() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("module")).unwrap();
        fs::write(root.path().join("module/mmakefile.src"), "#MM source\n").unwrap();
        let projection = projection_for_discovery(root.path(), BTreeSet::new());
        assert_eq!(
            projection.owners.get("module/mmakefile"),
            Some(&"module/mmakefile.src".to_owned())
        );

        fs::write(root.path().join("module/mmakefile"), "#MM generated\n").unwrap();
        let error = projection.verify(root.path()).unwrap_err();
        assert!(error.contains("module/mmakefile"));
        assert!(error.contains("unexpected"));
    }

    #[test]
    fn effective_inputs_prefer_source_and_retain_direct_fragments() {
        let root = tempfile::tempdir().unwrap();
        for (path, contents) in [
            ("module/mmakefile.src", "#MM source\n"),
            ("module/mmakefile", "#MM stale-generated\n"),
            ("direct/mmakefile", "#MM direct\n"),
        ] {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        let projection = projection_for_discovery(root.path(), BTreeSet::new());
        assert_eq!(
            projection.effective_inputs().collect::<BTreeSet<_>>(),
            BTreeSet::from(["direct/mmakefile", "module/mmakefile.src"])
        );
        assert_eq!(projection.discovered_inputs.len(), 3);
        assert!(projection.verify(root.path()).is_ok());
    }

    #[test]
    fn verify_accepts_recipes_added_under_project_ignored_directory() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("live")).unwrap();
        fs::write(root.path().join("live/mmakefile.src"), "#MM root\n").unwrap();
        let projection = projection_for_discovery(root.path(), BTreeSet::from(["vendor".into()]));

        fs::create_dir_all(root.path().join("vendor/nested")).unwrap();
        fs::write(
            root.path().join("vendor/nested/mmakefile.src"),
            "#MM ignored\n",
        )
        .unwrap();
        assert!(projection.verify(root.path()).is_ok());
    }

    #[test]
    fn discovery_accepts_project_ignoredirs_but_refuses_main_pruned_build() {
        let root = tempfile::tempdir().unwrap();
        for directory in ["live", "vendor", "build"] {
            fs::create_dir_all(root.path().join(directory)).unwrap();
            fs::write(
                root.path().join(directory).join("mmakefile.src"),
                "#MM target\n",
            )
            .unwrap();
        }
        let ignored = BTreeSet::from(["vendor".into()]);
        let supplied = vec![
            root.path().join("live/mmakefile.src"),
            root.path().join("vendor/mmakefile.src"),
            root.path().join("build/mmakefile.src"),
        ];
        assert_eq!(
            verify_complete_discovery(root.path(), &supplied, &ignored, &BTreeSet::new()).unwrap(),
            BTreeSet::from(["build/mmakefile.src".into(), "live/mmakefile.src".into()])
        );
        let main_pruned = vec![root.path().join("live/mmakefile.src")];
        let error =
            verify_complete_discovery(root.path(), &main_pruned, &ignored, &BTreeSet::new())
                .unwrap_err();
        assert!(error.contains("build/mmakefile.src"));
        assert!(error.contains("omitted"));
    }

    #[test]
    fn an_excluded_build_directory_is_left_out_by_exact_path_only() {
        let root = tempfile::tempdir().unwrap();
        for path in [
            "live/mmakefile.src",
            // The engine's in-tree build tree and its generated recipe.
            "build/esp32p4-guition/SDK/include/mmakefile.src",
            // A source directory that merely shares the basename.
            "vendor/build/mmakefile.src",
            // A sibling build tree of another profile is not excluded.
            "build/other/mmakefile.src",
        ] {
            let file = root.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "#MM root\n").unwrap();
        }
        let excluded = BTreeSet::from(["build/esp32p4-guition".to_owned()]);
        let found = discover_meta_files(root.path(), &BTreeSet::new(), &excluded).unwrap();
        assert_eq!(
            found,
            BTreeSet::from([
                "build/other/mmakefile.src".into(),
                "live/mmakefile.src".into(),
                "vendor/build/mmakefile.src".into(),
            ])
        );
        // The main walk's list is checked against the same exclusion.
        let supplied: Vec<_> = found.iter().map(|name| root.path().join(name)).collect();
        assert!(
            verify_complete_discovery(root.path(), &supplied, &BTreeSet::new(), &excluded).is_ok()
        );
    }
}
