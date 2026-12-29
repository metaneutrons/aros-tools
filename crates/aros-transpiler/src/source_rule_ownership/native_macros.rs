//! Native MetaMake template reading and hash-verified macro contracts.

use super::macro_edges::{ClosedMacroArguments, closed_macro_arguments, genmf_argument_value};
use super::{
    MAX_LINES, MAX_MACRO_ARGUMENT_BYTES, MAX_MACRO_ARGUMENTS, MAX_TEMPLATE_BYTES,
    MAX_TEMPLATE_CLOSURE_DEFINITIONS, MAX_TEMPLATE_CLOSURE_DEPTH, MAX_TEMPLATE_CLOSURE_WORK,
};
use crate::dirs::DirVars;
use crate::make_expr::{MakeExprContext, evaluate_make_expr};
use crate::make_vars::{VarScope, strip_make_comment, variable_assignment};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[cfg(test)]
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const BUILD_PROG_SHA256: &str = "e276e953080db3a15e844057a5d2454c0c537da800904c9544c0c106566d375e";

pub(super) const COMPILE_MULTI_SHA256: &str =
    "a55875ba53ff3445e8083c15f07348e7c294cf08c42235b142caf6af9ee50bc7";

// The dependency scanner now receives the same BD_INCEXTRA as compile_q.
// Pair these revisions so a new caller cannot silently use the old helper.
pub const ARCH_WITH_DEP_INCLUDE: &str =
    "176f91a0a6d5efde5c6e96c844c7cf8c6d7cc5ce18772d5ac1b7716a0ccceafb";
const COMPILE_WITH_DEP_INCLUDE: &str =
    "b0ac13a3deb7683015a88a0c0125705a3df6c85b9a115d1e0635a26befacf679";
const MKDEPEND_WITH_INCLUDE: &str =
    "94775f9dcabee8a04f11010ce85ee4b3d6b1fc7fbb680421c0d8abbcd0960716";

pub fn verified_arch_dependency_helper(template: &str) -> bool {
    verified_macro_contract(template, "mkdepend_q", MKDEPEND_WITH_INCLUDE).is_some()
}

pub const BUILD_ARCHSPECIFIC_SHA256: &str =
    "f3f12399d993765cff710f8f37caba7ffb0eb240f02ca1c93a6d619a208c7db8";

const BUILDID_SHA256: &str = "687e8f395eaf67e61c8e982e3463c0ef1f4ea5560d43541fc62130aad7cd504b";

const COMMON_SHA256: &str = "abe606c53628bc8e8cda94bc822d326ffeb78937e6a610dc2c7706031d478ead";

const COMMON_MAKE_TAIL_SHA256: &str =
    "a41f7759ce714a16dbf0627bc3e392f68b5ee70024a2a72d561f5e14bd895cf0";

const COMMON_GENMODULE_DEPS_SHA256: &str =
    "1107a4ed21b886f2d04decfcaca9c4b3e510f0f0340cdb03aad10ba6b750c653";

const ASSEMBLE_MULTI_SHA256: &str =
    "b8718f311b850bb70a5c20a9ab5c703ee9e96858d15956b255bc065e7affeb36";

const LINK_BINARY_SHA256: &str = "5d2fade4d4af278786918729526950b2d010e06760fe682671de001542fbc120";

const ADD_COMPILERLINKFLAGS_SHA256: &str =
    "e7cf94a8764675c98d39f614d10339187821b7f535740b8a8fcf138191139163";

const ASSEMBLE_Q_SHA256: &str = "46dff6d25108327406ecb87f8cdf807aeefc6fcae10a75e5a6af5fd2766912ea";

const COMPILE_Q_SHA256: &str = "3412141396c0a321e8b14d632a412b7563981564d5bdeabe957fd67c788dd0b2";

const FILEACTIONMSG_SHA256: &str =
    "f812409a32e02d8f6535b8d4708de68aefde558396e47f6e304a91af79263cff";

const GEN_ARCHSPECIFICRULES_SHA256: &str =
    "fc50253aa57b06aac5fdd739e2e871391d4e9a78d84989f83e52af71b162a062";

const INCLUDE_DEPS_SHA256: &str =
    "8c5f632ffd7bb7ced511ee6441c5a1c272b382ccd1a4ed58c5391ae7febdee82";

const LINK_Q_SHA256: &str = "3b10e411a1974ff5c0b29b038e9db3a916826ce4abf8b682d17d7086bc3af7d4";

const MKDEPEND_Q_SHA256: &str = "3e6afefd7813acc49f0c80df32b99f9ae3e0976420f04ffbf6be7872d2ff1c66";

const MKDEP_SCRIPT_SHA256: &str =
    "b1c53e301d009b32540090f13cca94bdaa0d4ba5ea76ae5edb076ee8a0b9dd11";

const MAX_MKDEP_SCRIPT_BYTES: usize = 64 * 1024;

const MKDIR_Q_SHA256: &str = "9c2abcb165988c8032728270f471abf11fd80b3ac2b3c64841b2b8ff8126c5f9";

const RULE_COMPILE_CXX_MULTI_SHA256: &str =
    "6ae587679b601c38f074aa2e23c4b63ba859f0ca6d62a0b68b5212767566371c";

const RULE_COMPILE_OBJC_MULTI_SHA256: &str =
    "afad565befd2a2f9b9d6118c54711f9400538857f2855a00f648ac5668edd446";

const RULE_LINK_PROG_SHA256: &str =
    "2abb2a483e55353cbfad1397bd24fcf957e9c937a501e45b2c6124a62f25a3c6";

const RULE_MAKEDIRS_SHA256: &str =
    "8e010ec89890a894073dc26eb68ecf68a56e27faa4e69f4f6c17696098e12414";

const STRIP_Q_SHA256: &str = "94bf874bbdf35a70dc73feaba1f3f562126f27c27a47bf46bf81642cbc8f58f3";

const TRUSTED_TEMPLATE_CLOSURE_REFERENCES: &[&str] = &[
    "add_compilerlinkflags",
    "assemble_q",
    "buildid",
    "compile_q",
    "fileactionmsg",
    "gen_archspecificrules",
    "include_deps",
    "link_q",
    "mkdepend_q",
    "mkdir_q",
    "rule_assemble_multi",
    "rule_compile_cxx_multi",
    "rule_compile_multi",
    "rule_compile_objc_multi",
    "rule_link_prog",
    "rule_makedirs",
    "strip_q",
];

#[derive(Debug, Clone, Copy)]
pub(super) enum MacroForm {
    BuildProg,
    CompileMulti,
    AssembleMulti,
    LinkBinary,
}

/// Finite subset of the four independently hash-verified macro forms.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct VerifiedMacros([bool; 4]);

impl VerifiedMacros {
    pub(super) const fn allows(self, form: MacroForm) -> bool {
        self.0[form as usize]
    }

    #[cfg(test)]
    pub(super) fn from_forms(forms: &[MacroForm]) -> Self {
        let mut verified = Self::default();
        for form in forms {
            verified.0[*form as usize] = true;
        }
        verified
    }
}

pub(super) type MacroContract = BTreeMap<String, MacroArgumentSpec>;

#[derive(Debug)]
pub(super) struct NativeMacroDefinition {
    pub(super) sha256: String,
    pub(super) body_lines: Vec<String>,
}

pub(super) type NativeMacroDefinitions = BTreeMap<String, Vec<NativeMacroDefinition>>;

type NativeMacroFileParts = (Vec<(String, NativeMacroDefinition)>, Vec<PathBuf>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MacroArgumentSpec {
    pub(super) default: Option<String>,
    pub(super) required: bool,
}

/// Source-template proof for the two closed GenMF calls needed by a
/// compile-multi source projection. The parsed arguments remain raw Make
/// expressions; callers may expand them only in their own invocation scope.
#[must_use]
#[derive(Debug)]
pub struct CompileMultiTemplateContract {
    archive_neighbors: bool,
    compile_multi: MacroContract,
    include_deps: MacroContract,
    build_archspecific: Result<MacroContract, String>,
    build_archspecific_variable_effects: Result<Vec<TemplateVariableEffect>, String>,
    common_variable_effects: Result<Vec<TemplateVariableEffect>, String>,
}

#[derive(Debug, Clone)]
struct TemplateVariableEffect {
    prefix: String,
    dynamic_suffix: bool,
}

impl CompileMultiTemplateContract {
    /// Reads one bounded, no-follow native template set and verifies the exact
    /// compile-multi and dependency-include contracts plus the mkdep script.
    /// Neighbor contracts are retained as deferred proof results so ordinary
    /// compile-multi sources do not depend on unrelated arch/common macros.
    ///
    /// # Errors
    ///
    /// Returns an error if the source root, template closure, or mkdep script
    /// cannot be read and verified within the configured bounds.
    pub(crate) fn read(root: &Path) -> Result<Self, String> {
        let canonical_root = root
            .canonicalize()
            .map_err(|error| format!("could not resolve source root: {error}"))?;
        let (template, definitions) =
            read_native_template_set(&canonical_root).ok_or_else(|| {
                "native Make template set is unavailable or outside its limits".to_owned()
            })?;

        let compile_multi =
            verified_macro_contract(&template, "rule_compile_multi", COMPILE_MULTI_SHA256)
                .ok_or_else(|| {
                    "rule_compile_multi does not match the trusted source contract".to_owned()
                })?;
        if !verified_macro_closure("rule_compile_multi", &definitions) {
            return Err("rule_compile_multi helper closure is not fully verified".to_owned());
        }

        let include_deps = verified_macro_contract(&template, "include_deps", INCLUDE_DEPS_SHA256)
            .ok_or_else(|| "include_deps does not match the trusted source contract".to_owned())?;
        if !verified_macro_closure("include_deps", &definitions) {
            return Err("include_deps helper closure is not fully verified".to_owned());
        }

        let (build_archspecific, build_archspecific_variable_effects) =
            match verified_build_archspecific(&template, &definitions) {
                Ok((contract, effects)) => (Ok(contract), Ok(effects)),
                Err(error) => (Err(error.clone()), Err(error)),
            };
        let common_variable_effects =
            verified_definition_effects(&template, &definitions, "common", COMMON_SHA256);

        verify_mkdep_script(&canonical_root)?;
        Ok(Self {
            archive_neighbors: ["fetch", "copy_includes", "build_linklib"]
                .iter()
                .all(|name| verified_macro_closure(name, &definitions)),
            compile_multi,
            include_deps,
            build_archspecific,
            build_archspecific_variable_effects,
            common_variable_effects,
        })
    }

    pub(crate) fn archive_arguments(&self, raw: &str) -> Result<BTreeMap<String, String>, String> {
        if !self.archive_neighbors {
            return Err("unverified archive helper closure".into());
        }
        closed_macro_arguments(raw).ok_or_else(|| "malformed archive neighbor arguments".into())
    }

    /// Parses closed GenMF arguments and supplies only verified source
    /// defaults. Values are returned unevaluated.
    ///
    /// # Errors
    ///
    /// Returns an error for malformed arguments, unknown or repeated names, or
    /// missing required fields.
    pub(crate) fn arguments(&self, raw: &str) -> Result<BTreeMap<String, String>, String> {
        closed_contract_arguments(raw, &self.compile_multi)
    }

    /// Parses closed GenMF arguments for `%include_deps` and supplies only
    /// verified source defaults. Values are returned unevaluated.
    ///
    /// # Errors
    ///
    /// Returns an error for malformed arguments, unknown or repeated names, or
    /// missing required fields.
    pub(crate) fn include_arguments(&self, raw: &str) -> Result<BTreeMap<String, String>, String> {
        closed_contract_arguments(raw, &self.include_deps)
    }

    /// Parses the verified arch-specific build context without expanding its
    /// values. The caller must bind every value at the physical invocation.
    pub(crate) fn build_archspecific_arguments(
        &self,
        raw: &str,
    ) -> Result<BTreeMap<String, String>, String> {
        closed_contract_arguments(raw, self.build_archspecific.as_ref().map_err(Clone::clone)?)
    }

    /// Verifies the exact files included by `%common` and proves their
    /// assignment names do not overlap the compile-multi namespace.
    ///
    /// # Errors
    ///
    /// Returns an error when either source file is missing, unsafe, oversized,
    /// or differs from the reviewed bytes.
    pub(crate) fn prove_common_namespace_disjoint(
        &self,
        root: &Path,
        namespace: &str,
        include_build_archspecific: bool,
    ) -> Result<(), String> {
        let make_tail = read_verified_raw_file(
            root,
            Path::new("config/make.tail"),
            COMMON_MAKE_TAIL_SHA256,
            MAX_TEMPLATE_BYTES,
            "common make.tail",
        )?;
        let genmodule_deps = read_verified_raw_file(
            root,
            Path::new("tools/genmodule/Makefile.deps"),
            COMMON_GENMODULE_DEPS_SHA256,
            MAX_TEMPLATE_BYTES,
            "common Makefile.deps",
        )?;
        let make_tail = std::str::from_utf8(&make_tail)
            .map_err(|error| format!("common make.tail is not UTF-8: {error}"))?;
        let genmodule_deps = std::str::from_utf8(&genmodule_deps)
            .map_err(|error| format!("common Makefile.deps is not UTF-8: {error}"))?;
        let mut effects = self
            .common_variable_effects
            .as_ref()
            .map_err(Clone::clone)?
            .clone();
        if include_build_archspecific {
            effects.extend(
                self.build_archspecific_variable_effects
                    .as_ref()
                    .map_err(Clone::clone)?
                    .iter()
                    .cloned(),
            );
        }
        effects.extend(template_variable_effects(
            &make_tail.lines().map(str::to_owned).collect::<Vec<_>>(),
        ));
        effects.extend(template_variable_effects(
            &genmodule_deps
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        ));
        let compile_variables = compile_multi_variable_names(namespace);
        let reserved_prefixes = reserved_variable_prefixes(&effects);
        if let Some(prefix) = reserved_prefixes.iter().find(|prefix| {
            compile_variables
                .iter()
                .any(|name| name.starts_with(&format!("{prefix}_")))
        }) {
            return Err(format!(
                "compile-multi namespace overlaps verified common/build namespace {prefix}"
            ));
        }
        if let Some(effect) = effects.iter().find(|effect| {
            compile_variables.iter().any(|name| {
                if effect.dynamic_suffix {
                    name.starts_with(&effect.prefix)
                } else {
                    name == &effect.prefix
                }
            })
        }) {
            return Err(format!(
                "compile-multi namespace overlaps verified common/build variables at {}",
                effect.prefix
            ));
        }
        Ok(())
    }

    /// GenMF scans raw source lines before Make comments/control are read.
    /// Unknown inline forms are refused rather than treated as inert text.
    pub(crate) fn has_inline_reference(line: &str) -> bool {
        has_inline_genmf_template_reference(line, None)
    }
}

fn closed_contract_arguments(
    raw: &str,
    contract: &MacroContract,
) -> Result<BTreeMap<String, String>, String> {
    let supplied = closed_macro_arguments(raw)
        .ok_or_else(|| "arguments do not match the closed GenMF name=value grammar".to_owned())?;
    if supplied.keys().any(|key| !contract.contains_key(key)) {
        return Err("arguments contain a name outside the verified source contract".to_owned());
    }
    if contract
        .iter()
        .any(|(key, spec)| spec.required && !supplied.contains_key(key))
    {
        return Err("arguments omit a required verified source field".to_owned());
    }

    Ok(contract
        .iter()
        .map(|(key, spec)| {
            (
                key.clone(),
                supplied
                    .get(key)
                    .cloned()
                    .or_else(|| spec.default.clone())
                    .unwrap_or_default(),
            )
        })
        .collect())
}

fn verified_build_archspecific(
    template: &str,
    definitions: &NativeMacroDefinitions,
) -> Result<(MacroContract, Vec<TemplateVariableEffect>), String> {
    let contract =
        verified_macro_contract(template, "build_archspecific", BUILD_ARCHSPECIFIC_SHA256)
            .or_else(|| {
                verified_macro_contract(template, "build_archspecific", ARCH_WITH_DEP_INCLUDE)
            })
            .ok_or_else(|| {
                "build_archspecific does not match the trusted source contract".to_owned()
            })?;
    let closure = verified_macro_closure_members("build_archspecific", definitions)
        .ok_or_else(|| "build_archspecific helper closure is not fully verified".to_owned())?;
    let mut effects = Vec::new();
    for name in closure {
        let Some(matches) = definitions.get(&name) else {
            return Err(format!(
                "{name} helper is missing from the verified template set"
            ));
        };
        if matches.len() != 1 {
            return Err(format!("{name} has competing template definitions"));
        }
        effects.extend(template_variable_effects(&matches[0].body_lines));
    }
    Ok((contract, effects))
}

fn verified_definition_effects(
    template: &str,
    definitions: &NativeMacroDefinitions,
    name: &str,
    expected_sha256: &str,
) -> Result<Vec<TemplateVariableEffect>, String> {
    if !verified_macro_definition(template, name, expected_sha256) {
        return Err(format!("{name} does not match the trusted source contract"));
    }
    let Some(matches) = definitions.get(name) else {
        return Err(format!(
            "{name} helper is missing from the verified template set"
        ));
    };
    if matches.len() != 1 {
        return Err(format!("{name} has competing template definitions"));
    }
    Ok(template_variable_effects(&matches[0].body_lines))
}

fn verify_mkdep_script(root: &Path) -> Result<(), String> {
    let path = root.join("scripts/mkdep");
    let mut file = aros_common::open_regular_file_nofollow(&path)
        .map_err(|error| format!("could not open the source mkdep script safely: {error}"))?;
    let before = file
        .metadata()
        .map_err(|error| format!("could not inspect the source mkdep script: {error}"))?;
    if !before.is_file() || before.len() > MAX_MKDEP_SCRIPT_BYTES as u64 {
        return Err("source mkdep script is not a bounded regular file".to_owned());
    }

    let expected_len = usize::try_from(before.len())
        .map_err(|_| "source mkdep script size is outside the supported range".to_owned())?;
    let mut bytes = Vec::with_capacity(expected_len);
    file.by_ref()
        .take(MAX_MKDEP_SCRIPT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read the source mkdep script: {error}"))?;
    let after = file
        .metadata()
        .map_err(|error| format!("could not recheck the source mkdep script: {error}"))?;
    if bytes.len() > MAX_MKDEP_SCRIPT_BYTES
        || bytes.len() != expected_len
        || after.len() != before.len()
        || !after.is_file()
    {
        return Err("source mkdep script changed or exceeded its byte limit".to_owned());
    }
    if aros_common::sha256_bytes(&bytes).as_str() != MKDEP_SCRIPT_SHA256 {
        return Err("source mkdep script does not match its trusted raw hash".to_owned());
    }
    Ok(())
}

fn read_verified_raw_file(
    root: &Path,
    relative_path: &Path,
    expected_sha256: &str,
    max_bytes: usize,
    description: &str,
) -> Result<Vec<u8>, String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("could not resolve source root for {description}: {error}"))?;
    let path = root.join(relative_path);
    let mut file = aros_common::open_regular_file_nofollow(&path)
        .map_err(|error| format!("{description} is unavailable or unsafe: {error}"))?;
    let before = file
        .metadata()
        .map_err(|error| format!("could not inspect {description}: {error}"))?;
    if !before.is_file() || before.len() > max_bytes as u64 {
        return Err(format!("{description} is not a bounded regular file"));
    }
    let expected_len = usize::try_from(before.len())
        .map_err(|_| format!("{description} size is outside the supported range"))?;
    let mut bytes = Vec::with_capacity(expected_len);
    file.by_ref()
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {description}: {error}"))?;
    let after = file
        .metadata()
        .map_err(|error| format!("could not recheck {description}: {error}"))?;
    if bytes.len() > max_bytes
        || bytes.len() != expected_len
        || after.len() != before.len()
        || !after.is_file()
    {
        return Err(format!("{description} changed or exceeded its byte limit"));
    }
    if aros_common::sha256_bytes(&bytes).as_str() != expected_sha256 {
        return Err(format!("{description} does not match its trusted raw hash"));
    }
    Ok(bytes)
}

fn template_variable_effects(lines: &[String]) -> Vec<TemplateVariableEffect> {
    let mut effects = BTreeSet::<(String, bool)>::new();
    for raw in lines {
        let line = strip_make_comment(raw).trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with('%')
            || ["ifeq", "ifneq", "ifdef", "ifndef", "else", "endif"]
                .iter()
                .any(|directive| line == *directive || line.starts_with(&format!("{directive} ")))
        {
            continue;
        }
        if let Some((_, target_specific)) = line.split_once(':') {
            if let Some((name, _, _)) = variable_assignment(target_specific) {
                effects.insert((name.to_owned(), false));
                continue;
            }
        }
        if let Some((name, _, _)) = variable_assignment(line) {
            effects.insert((name.to_owned(), false));
            continue;
        }
        let Some((at, _)) = assignment_operator(line) else {
            continue;
        };
        let lhs = line[..at].trim();
        let prefix = lhs
            .chars()
            .take_while(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '_' | '-')
            })
            .collect::<String>();
        if !prefix.is_empty() {
            effects.insert((prefix, true));
        }
    }
    effects
        .into_iter()
        .map(|(prefix, dynamic_suffix)| TemplateVariableEffect {
            prefix,
            dynamic_suffix,
        })
        .collect()
}

fn assignment_operator(line: &str) -> Option<(usize, &'static str)> {
    ["::=", ":=", "+=", "?=", "="]
        .into_iter()
        .filter_map(|operator| line.find(operator).map(|at| (at, operator)))
        .min_by_key(|(at, _)| *at)
}

fn compile_multi_variable_names(namespace: &str) -> BTreeSet<String> {
    let mut names = std::iter::once("CMD".to_owned()).collect::<BTreeSet<_>>();
    for suffix in [
        "MC_SRCWILDCARD",
        "MC_TARGETS",
        "MC_DTARGETS",
        "MC_TGTWILDCARD",
        "MC_SRCDIR",
        "MC_BASEDIRS",
        "MC_DIRS",
        "MC_CPPFLAGS",
        "MC_EXTRA_CPPFLAGS",
        "CFLAGS",
        "DFLAGS",
        "LINK",
        "LD_OPTS",
        "LDFLAGS",
        "STRIP",
        "ASSEMBLER",
        "IQUOTE",
        "IQUOTE_END",
    ] {
        names.insert(format!("{namespace}_{suffix}"));
    }
    names
}

fn reserved_variable_prefixes(effects: &[TemplateVariableEffect]) -> BTreeSet<String> {
    let mut dynamic_components = BTreeMap::<String, usize>::new();
    for effect in effects.iter().filter(|effect| effect.dynamic_suffix) {
        if let Some((prefix, _)) = effect.prefix.split_once('_') {
            *dynamic_components.entry(prefix.to_owned()).or_default() += 1;
        }
    }
    dynamic_components
        .into_iter()
        .filter_map(|(prefix, count)| (count >= 2).then_some(prefix))
        .collect()
}

pub(super) fn verify_native_macros(root: &Path) -> VerifiedMacros {
    let Some((template, definitions)) = read_native_template_set(root) else {
        return VerifiedMacros::default();
    };
    VerifiedMacros(std::array::from_fn(|index| {
        let Some((name, expected_sha256)) = macro_contract_identity(index) else {
            return false;
        };
        verified_macro_contract(&template, name, expected_sha256).is_some()
            && verified_macro_closure(name, &definitions)
    }))
}

#[cfg(test)]
pub(super) fn verified_macro(template: &str, name: &str, expected_sha256: &str) -> bool {
    verified_macro_contract(template, name, expected_sha256).is_some()
}

fn read_native_make_template(root: &Path) -> Option<String> {
    read_included_native_template(root, Path::new("make.tmpl"))
}

fn read_native_template_set(root: &Path) -> Option<(String, NativeMacroDefinitions)> {
    let main_template = read_native_make_template(root)?;
    let mut queued = VecDeque::from([Path::new("make.tmpl").to_path_buf()]);
    let mut visited_files = BTreeSet::new();
    let mut definitions = NativeMacroDefinitions::new();
    let mut total_bytes = 0usize;
    let mut total_lines = 0usize;

    while let Some(relative_path) = queued.pop_front() {
        if !visited_files.insert(relative_path.clone()) {
            continue;
        }
        if visited_files.len() > 32 {
            return None;
        }
        let template = if relative_path == Path::new("make.tmpl") {
            main_template.clone()
        } else {
            read_included_native_template(root, &relative_path)?
        };
        total_bytes = total_bytes.checked_add(template.len())?;
        total_lines = total_lines.checked_add(template.lines().count())?;
        if total_bytes > MAX_TEMPLATE_BYTES || total_lines > MAX_LINES {
            return None;
        }

        let (file_definitions, includes) = parse_native_macro_file(&template)?;
        for (name, definition) in file_definitions {
            definitions.entry(name).or_default().push(definition);
            if definitions.len() > MAX_TEMPLATE_CLOSURE_DEFINITIONS {
                return None;
            }
        }
        for include in includes {
            let parent = relative_path.parent().unwrap_or_else(|| Path::new(""));
            let include_path = parent.join(include);
            if !safe_template_relative_path(&include_path) {
                return None;
            }
            queued.push_back(include_path);
        }
    }

    Some((main_template, definitions))
}

fn read_included_native_template(root: &Path, relative_path: &Path) -> Option<String> {
    if !safe_template_relative_path(relative_path) {
        return None;
    }
    // Resolve only the caller's source root (which may have a platform alias
    // such as /var). Open every component below it without following links.
    // A prior path metadata check followed by File::open is not sufficient:
    // either the leaf or its config directory could be replaced in between.
    let root = root.canonicalize().ok()?;
    let file =
        aros_common::open_regular_file_nofollow(&root.join("config").join(relative_path)).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_TEMPLATE_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    if file
        .take(MAX_TEMPLATE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > MAX_TEMPLATE_BYTES
        || bytes.len() as u64 != metadata.len()
    {
        return None;
    }
    String::from_utf8(bytes)
        .ok()
        .map(|template| template.replace("\r\n", "\n"))
}

fn safe_template_relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
        && path.to_str().is_some_and(|value| {
            value.len() <= 256
                && path
                    .extension()
                    .is_some_and(|extension| extension == "tmpl")
                && !value.contains('\\')
        })
}

pub(super) fn parse_native_macro_file(template: &str) -> Option<NativeMacroFileParts> {
    let lines = template.lines().collect::<Vec<_>>();
    if lines.len() > MAX_LINES {
        return None;
    }
    let mut definitions = Vec::new();
    let mut includes = Vec::new();
    let mut cursor = 0usize;
    while cursor < lines.len() {
        let raw = lines[cursor];
        if let Some(name) = native_define_name(raw) {
            let start = cursor;
            let name = name.to_owned();
            if !valid_genmf_name(&name) {
                return None;
            }
            let mut header_end = cursor;
            while lines[header_end].ends_with('\\') {
                header_end = header_end.checked_add(1)?;
                if header_end >= lines.len() || header_end - start > MAX_LINES {
                    return None;
                }
            }
            let end = lines[header_end + 1..]
                .iter()
                .position(|line| line.starts_with("%end"))?
                + header_end
                + 1;
            let body = lines[start..=end].join("\n");
            let body_lines = lines[header_end + 1..end]
                .iter()
                .map(|line| (*line).to_owned())
                .collect();
            definitions.push((
                name,
                NativeMacroDefinition {
                    sha256: aros_common::sha256_bytes(body.as_bytes()).to_string(),
                    body_lines,
                },
            ));
            cursor = end.checked_add(1)?;
            continue;
        }
        if let Some(include) = raw.strip_prefix("%include") {
            if include.chars().next().is_some_and(char::is_whitespace) {
                let include = include.trim();
                let include =
                    if include.starts_with('"') && include.ends_with('"') && include.len() >= 2 {
                        &include[1..include.len() - 1]
                    } else {
                        include
                    };
                if include.is_empty() || include.len() > 256 || include.contains(['$', '\\']) {
                    return None;
                }
                includes.push(PathBuf::from(include));
            }
        }
        cursor += 1;
    }
    Some((definitions, includes))
}

fn valid_genmf_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn native_define_name(line: &str) -> Option<&str> {
    let tail = line.strip_prefix("%define")?;
    if !tail.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    tail.split_whitespace().next()
}

fn verified_macro_closure(root_name: &str, definitions: &NativeMacroDefinitions) -> bool {
    verified_macro_closure_members(root_name, definitions).is_some()
}

fn verified_macro_closure_members(
    root_name: &str,
    definitions: &NativeMacroDefinitions,
) -> Option<BTreeSet<String>> {
    let paired = matches!(definitions.get("mkdepend_q").map(Vec::as_slice),Some([helper]) if helper.sha256==MKDEPEND_WITH_INCLUDE);
    let archive = matches!(root_name, "build_linklib" | "copy_includes" | "fetch");
    let mut verifier = MacroClosureVerifier::new(definitions, |name| {
        trusted_template_hash(name, paired)
            .or_else(|| {
                if archive {
                    archive_neighbor_hash(name)
                } else {
                    None
                }
            })
            .map(str::to_owned)
    });
    if !verifier.visit(root_name, 0) {
        return None;
    }
    Some(verifier.visited)
}

#[cfg(test)]
pub(super) fn verified_macro_closure_with_hashes(
    root_name: &str,
    definitions: &NativeMacroDefinitions,
    trusted_hash: impl Fn(&str) -> Option<String>,
) -> bool {
    let mut verifier = MacroClosureVerifier::new(definitions, trusted_hash);
    verifier.visit(root_name, 0)
}

struct MacroClosureVerifier<'a, F> {
    definitions: &'a NativeMacroDefinitions,
    template_names: BTreeSet<String>,
    visited: BTreeSet<String>,
    active: BTreeSet<String>,
    work: usize,
    trusted_hash: F,
}

impl<'a, F> MacroClosureVerifier<'a, F>
where
    F: Fn(&str) -> Option<String>,
{
    fn new(definitions: &'a NativeMacroDefinitions, trusted_hash: F) -> Self {
        let mut template_names = definitions.keys().cloned().collect::<BTreeSet<_>>();
        template_names.extend(
            TRUSTED_TEMPLATE_CLOSURE_REFERENCES
                .iter()
                .map(|name| (*name).to_owned()),
        );
        Self {
            definitions,
            template_names,
            visited: BTreeSet::new(),
            active: BTreeSet::new(),
            work: 0,
            trusted_hash,
        }
    }

    fn visit(&mut self, name: &str, depth: usize) -> bool {
        if depth > MAX_TEMPLATE_CLOSURE_DEPTH || self.active.contains(name) {
            return false;
        }
        if self.visited.contains(name) {
            return true;
        }
        self.work = self.work.saturating_add(1);
        if self.work > MAX_TEMPLATE_CLOSURE_WORK {
            return false;
        }
        let Some(matches) = self.definitions.get(name) else {
            return false;
        };
        if matches.len() != 1 {
            return false;
        }
        let definition = &matches[0];
        if (self.trusted_hash)(name).as_deref() != Some(definition.sha256.as_str()) {
            return false;
        }
        // Copy the bounded body lines before recursive visits so mutable
        // traversal state does not overlap a borrow of the definition map.
        let body_lines = definition.body_lines.clone();

        self.active.insert(name.to_owned());
        for line in &body_lines {
            self.work = self.work.saturating_add(1);
            if self.work > MAX_TEMPLATE_CLOSURE_WORK {
                self.active.remove(name);
                return false;
            }
            let Some((reference, _)) =
                first_genmf_template_reference(line, Some(&self.template_names))
            else {
                continue;
            };
            if !self.visit(reference, depth + 1) {
                self.active.remove(name);
                return false;
            }
        }
        self.active.remove(name);
        self.visited.insert(name.to_owned());
        true
    }
}

fn first_genmf_template_reference<'a>(
    line: &'a str,
    template_names: Option<&BTreeSet<String>>,
) -> Option<(&'a str, usize)> {
    if line.is_empty() || line.as_bytes()[0] == b'#' {
        return None;
    }
    let bytes = line.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'%' || !bytes.get(index + 1).is_some_and(u8::is_ascii_alphanumeric) {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut end = start + 1;
        while bytes
            .get(end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            end += 1;
        }
        if line
            .get(end..)?
            .chars()
            .next()
            .is_some_and(|character| !character.is_whitespace())
        {
            index = end;
            continue;
        }
        if index > 0 && bytes[index - 1] == b'#' {
            return None;
        }
        let name = line.get(start..end)?;
        return template_names
            .is_none_or(|names| names.contains(name))
            .then_some((name, index));
    }
    None
}

pub(super) fn has_inline_genmf_template_reference(
    line: &str,
    template_names: Option<&BTreeSet<String>>,
) -> bool {
    let Some((_, start)) = first_genmf_template_reference(line, template_names) else {
        return false;
    };
    let first_non_whitespace = line.len().saturating_sub(line.trim_start().len());
    start > first_non_whitespace
}

pub(super) fn native_template_names(root: &Path) -> Option<BTreeSet<String>> {
    if let Some((_, definitions)) = read_native_template_set(root) {
        return Some(definitions.into_keys().collect());
    }

    #[cfg(test)]
    if fs::symlink_metadata(root.join("config/make.tmpl")).is_err() {
        return Some(
            [
                "build_prog",
                "rule_assemble_multi",
                "rule_compile",
                "rule_compile_multi",
                "rule_link_binary",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        );
    }
    None
}

// These recipes include evaluated targets and pattern rules. Their reviewed
// closure is only evidence for disjoint neighbors, never for a new owner.
fn archive_neighbor_hash(name: &str) -> Option<&'static str> {
    Some(match name {
        "fetch" => "ca9242faae3bbba18b825be7834fd47852c65518c9a7ee91610cf77e513f3e66",
        "copy_includes" => "bc4e5e578dbc473a6a758f011de2640f91f89c81d3cc24d3a947cea3bcbbda08",
        "build_linklib" => "5cca7ef8788eb0fb09fdcd5e72def0b05e5a2e0b9cb00c7052858aee62ac357c",
        "rule_link_linklib" => "8614bece56565ac65fdaf9b1794be0c3a84c8affdfd84b5e5d930c955acfd878",
        "mklib_q" => "0715f98ea544c7447c9a01416b833c3d3e990a8199efa49cbfb4366db90fbca1",
        _ => return None,
    })
}

fn trusted_template_hash(name: &str, paired: bool) -> Option<&'static str> {
    // All callers in a reachable closure must belong to the same reviewed
    // dependency-include convention. The two sets are not interchangeable.
    if paired {
        match name {
            "build_archspecific" => return Some(ARCH_WITH_DEP_INCLUDE),
            "mkdepend_q" => return Some(MKDEPEND_WITH_INCLUDE),
            "rule_compile_multi" => return Some(COMPILE_WITH_DEP_INCLUDE),
            "rule_compile_cxx_multi" => {
                return Some("a38a9e8af4243589f94670fccbb71c1949c5805d39c0b080c1d3951827d38730");
            }
            "rule_compile_objc_multi" => {
                return Some("d3504ca49be2638c8b172057320d56a9ecfa55d9bf1912df8565be856e10eeb4");
            }
            _ => {}
        }
    }

    Some(match name {
        "add_compilerlinkflags" => ADD_COMPILERLINKFLAGS_SHA256,
        "assemble_q" => ASSEMBLE_Q_SHA256,
        "build_archspecific" => BUILD_ARCHSPECIFIC_SHA256,
        "buildid" => BUILDID_SHA256,
        "build_prog" => BUILD_PROG_SHA256,
        "compile_q" => COMPILE_Q_SHA256,
        "fileactionmsg" => FILEACTIONMSG_SHA256,
        "gen_archspecificrules" => GEN_ARCHSPECIFICRULES_SHA256,
        "include_deps" => INCLUDE_DEPS_SHA256,
        "link_q" => LINK_Q_SHA256,
        "mkdepend_q" => MKDEPEND_Q_SHA256,
        "mkdir_q" => MKDIR_Q_SHA256,
        "rule_assemble_multi" => ASSEMBLE_MULTI_SHA256,
        "rule_compile_cxx_multi" => RULE_COMPILE_CXX_MULTI_SHA256,
        "rule_compile_multi" => COMPILE_MULTI_SHA256,
        "rule_compile_objc_multi" => RULE_COMPILE_OBJC_MULTI_SHA256,
        "rule_link_binary" => LINK_BINARY_SHA256,
        "rule_link_prog" => RULE_LINK_PROG_SHA256,
        "rule_makedirs" => RULE_MAKEDIRS_SHA256,
        "strip_q" => STRIP_Q_SHA256,
        _ => return None,
    })
}

fn verified_macro_contract(
    template: &str,
    name: &str,
    expected_sha256: &str,
) -> Option<MacroContract> {
    let lines = template.lines().collect::<Vec<_>>();
    if lines.len() > MAX_LINES {
        return None;
    }
    let mut matches = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| native_define_name(line) == Some(name));
    let (start, _) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let end = lines[start + 1..]
        .iter()
        .position(|line| line.starts_with("%end"))?
        + start
        + 1;
    let body = lines[start..=end].join("\n");
    let digest = aros_common::sha256_bytes(body.as_bytes());
    if digest.as_str() != expected_sha256
        && !(name == "rule_compile_multi"
            && expected_sha256 == COMPILE_MULTI_SHA256
            && digest.as_str() == COMPILE_WITH_DEP_INCLUDE
            && verified_arch_dependency_helper(template))
    {
        return None;
    }
    parse_macro_header(&lines, start, name)
}

fn verified_macro_definition(template: &str, name: &str, expected_sha256: &str) -> bool {
    let lines = template.lines().collect::<Vec<_>>();
    if lines.len() > MAX_LINES {
        return false;
    }
    let mut matches = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| native_define_name(line) == Some(name));
    let Some((start, _)) = matches.next() else {
        return false;
    };
    if matches.next().is_some() {
        return false;
    }
    let Some(end) = lines[start + 1..]
        .iter()
        .position(|line| line.starts_with("%end"))
        .map(|offset| offset + start + 1)
    else {
        return false;
    };
    let body = lines[start..=end].join("\n");
    aros_common::sha256_bytes(body.as_bytes()).as_str() == expected_sha256
}

fn parse_macro_header(lines: &[&str], start: usize, expected_name: &str) -> Option<MacroContract> {
    let mut header = String::new();
    let mut cursor = start;
    loop {
        let line = lines.get(cursor)?.trim_end();
        let continued = line.ends_with('\\');
        let segment = if continued {
            line.strip_suffix('\\')?
        } else {
            line
        };
        if !header.is_empty() {
            header.push(' ');
        }
        header.push_str(segment.trim());
        if !continued {
            break;
        }
        cursor = cursor.checked_add(1)?;
    }

    let rest = header.strip_prefix("%define")?;
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let (name, arguments) = rest.split_once(char::is_whitespace)?;
    if name != expected_name || arguments.len() > MAX_MACRO_ARGUMENT_BYTES {
        return None;
    }
    parse_macro_argument_specs(arguments.trim(), expected_name == "include_deps")
}

fn parse_macro_argument_specs(raw: &str, named_multi: bool) -> Option<MacroContract> {
    let bytes = raw.as_bytes();
    let mut cursor = 0usize;
    let mut specs = MacroContract::new();
    while cursor < bytes.len() {
        while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
            cursor += 1;
        }
        if cursor == bytes.len() {
            break;
        }
        let key_start = cursor;
        if !bytes.get(cursor).is_some_and(u8::is_ascii_alphanumeric) {
            return None;
        }
        cursor += 1;
        while bytes
            .get(cursor)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            cursor += 1;
        }
        if cursor - key_start > 64 || bytes.get(cursor) != Some(&b'=') {
            return None;
        }
        let key = std::str::from_utf8(&bytes[key_start..cursor])
            .ok()?
            .to_owned();
        cursor += 1;

        let (mut default, end) = if bytes.get(cursor) == Some(&b'"') {
            let (value, end) = genmf_argument_value(raw, cursor)?;
            (Some(value), end)
        } else {
            let start = cursor;
            while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() {
                if bytes[cursor] == b'"' {
                    return None;
                }
                cursor += 1;
            }
            let value = if cursor > start {
                Some(raw.get(start..cursor)?.to_owned())
            } else {
                None
            };
            (value, cursor)
        };
        cursor = end;

        let mut required = false;
        if let Some(value) = default.as_mut() {
            if value.ends_with("/A") {
                value.truncate(value.len() - 2);
                required = true;
            } else if value.ends_with("/M") {
                // The separately verified include-deps contract admits only
                // fully named arguments. Its /M default is therefore safe to
                // strip without accepting GenMF's bare remainder capture.
                // The four source graph macros keep refusing multiarg forms.
                if !named_multi || key != "deps" {
                    return None;
                }
                value.truncate(value.len() - 2);
            }
        }
        if specs
            .insert(key, MacroArgumentSpec { default, required })
            .is_some()
            || specs.len() > MAX_MACRO_ARGUMENTS
        {
            return None;
        }
    }
    Some(specs)
}

pub(super) fn effective_macro_arguments(
    raw: &str,
    contract: &MacroContract,
    scope: &VarScope,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
    line: usize,
) -> Option<ClosedMacroArguments> {
    let supplied = closed_macro_arguments(raw)?;
    if supplied.keys().any(|key| !contract.contains_key(key))
        || contract
            .iter()
            .any(|(key, spec)| spec.required && !supplied.contains_key(key))
    {
        return None;
    }

    let effective = contract
        .iter()
        .map(|(key, spec)| {
            (
                key.clone(),
                supplied
                    .get(key)
                    .cloned()
                    .or_else(|| spec.default.clone())
                    .unwrap_or_default(),
            )
        })
        .collect::<ClosedMacroArguments>();
    let context = MakeExprContext::new(scope, dirs, line, root, rel_dir);
    for value in effective.values() {
        evaluate_make_expr(value, &context).ok()?;
    }
    Some(effective)
}

const fn macro_contract_identity(index: usize) -> Option<(&'static str, &'static str)> {
    match index {
        0 => Some(("build_prog", BUILD_PROG_SHA256)),
        1 => Some(("rule_compile_multi", COMPILE_MULTI_SHA256)),
        2 => Some(("rule_assemble_multi", ASSEMBLE_MULTI_SHA256)),
        3 => Some(("rule_link_binary", LINK_BINARY_SHA256)),
        _ => None,
    }
}

pub(super) fn verified_macro_contracts(
    root: &Path,
    macros: VerifiedMacros,
) -> [Option<MacroContract>; 4] {
    if let Some(template) = read_native_make_template(root) {
        return std::array::from_fn(|index| {
            if !macros.0[index] {
                return None;
            }
            let (name, hash) = macro_contract_identity(index)?;
            verified_macro_contract(&template, name, hash)
        });
    }

    #[cfg(test)]
    if fs::symlink_metadata(root.join("config/make.tmpl")).is_err() {
        return std::array::from_fn(|index| {
            if !macros.0[index] {
                return None;
            }
            test_macro_contract(index)
        });
    }

    std::array::from_fn(|_| None)
}

#[cfg(test)]
fn test_macro_header(index: usize) -> Option<&'static str> {
    const HEADERS: [&str; 4] = [
        "%define build_prog mmake=/A progname=/A \\\n            files= objcfiles= cxxfiles= alwayscxxlink=no \\\n            asmfiles= objs= objdir=\"$(GENDIR)/$(CURDIR)\" targetdir=\"$(AROSDIR)/$(CURDIR)\" \\\n            cppflags=\"$(CPPFLAGS)\" cflags= dflags= cxxflags= dxxflags= ldflags= \\\n            aflags=\"$(AFLAGS)\" uselibs= usehostlibs= usestartup=yes detach=no nix=no \\\n            includedir= libdir= usetree=no \\\n            compiler=target linker= \\\n            coverageinstr=\"$(TARGET_COVERAGEINSTR)\" funcinstr=\"$(TARGET_FUNCINSTR)\" lto=\"$(TARGET_LTO)\"",
        "%define rule_compile_multi mmake=TMP basenames=/A cppflags=$(CPPFLAGS) cflags=$(CFLAGS) dflags= srcdir= targetdir= \\\n            compiler=target usetree=no incextra=\"$(TOP)/$(CURDIR)\"",
        "%define rule_assemble_multi mmake=TMP cmd=\"$(strip $(CC) $(TARGET_SYSROOT))\"  basenames=/A cppflags=$(CPPFLAGS) aflags=$(AFLAGS) targetdir= suffix=.s",
        "%define rule_link_binary mmake=BD file=/A name=/A objs= files= asmfiles= start=0 ldflags=",
    ];
    HEADERS.get(index).copied()
}

#[cfg(test)]
pub(super) fn test_macro_contract(index: usize) -> Option<MacroContract> {
    // The synthetic headers mirror the hash-bound config/make.tmpl headers.
    let header = test_macro_header(index)?;
    let lines = header.lines().collect::<Vec<_>>();
    parse_macro_header(&lines, 0, macro_contract_identity(index)?.0)
}

#[cfg(test)]
mod source_read_tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("config")).unwrap();
        fs::write(
            root.path().join("config/make.tmpl"),
            "%include helper.tmpl\n",
        )
        .unwrap();
        fs::write(
            root.path().join("config/helper.tmpl"),
            "%define helper name=/A\r\nvalue := %(name)\r\n%end\r\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn reads_a_bounded_regular_template_closure() {
        let root = fixture();
        let (template, definitions) = read_native_template_set(root.path()).unwrap();
        assert_eq!(template, "%include helper.tmpl\n");
        assert_eq!(definitions.len(), 1);
        assert_eq!(definitions["helper"].len(), 1);
        assert_eq!(definitions["helper"][0].body_lines, ["value := %(name)"]);
    }

    #[test]
    fn refuses_noncanonical_oversized_and_invalid_text_inputs() {
        let root = fixture();
        for relative in [
            "../helper.tmpl",
            "nested/../helper.tmpl",
            "/helper.tmpl",
            "helper.mk",
        ] {
            assert!(read_included_native_template(root.path(), Path::new(relative)).is_none());
        }
        fs::write(root.path().join("config/helper.tmpl"), [0xff]).unwrap();
        assert!(read_native_template_set(root.path()).is_none());
        fs::write(
            root.path().join("config/helper.tmpl"),
            vec![b' '; MAX_TEMPLATE_BYTES + 1],
        )
        .unwrap();
        assert!(read_native_template_set(root.path()).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_template_leaf_parent_and_config_symlinks() {
        use std::os::unix::fs::symlink;
        let root = fixture();
        let config = root.path().join("config");
        fs::rename(config.join("helper.tmpl"), root.path().join("helper.tmpl")).unwrap();
        symlink("../helper.tmpl", config.join("helper.tmpl")).unwrap();
        assert!(read_native_template_set(root.path()).is_none());
        fs::remove_file(config.join("helper.tmpl")).unwrap();
        fs::create_dir(root.path().join("templates")).unwrap();
        fs::write(root.path().join("templates/helper.tmpl"), "").unwrap();
        symlink("../templates", config.join("nested")).unwrap();
        assert!(
            read_included_native_template(root.path(), Path::new("nested/helper.tmpl")).is_none()
        );
        fs::rename(config.join("make.tmpl"), root.path().join("make.tmpl")).unwrap();
        symlink("../make.tmpl", config.join("make.tmpl")).unwrap();
        assert!(read_native_make_template(root.path()).is_none());
        fs::rename(&config, root.path().join("real-config")).unwrap();
        symlink("real-config", &config).unwrap();
        assert!(read_native_make_template(root.path()).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_fifo_instead_of_blocking_on_open() {
        let root = fixture();
        let path = root.path().join("config/fifo.tmpl");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        assert!(read_included_native_template(root.path(), Path::new("fifo.tmpl")).is_none());
    }
}

#[cfg(test)]
mod compile_multi_contract_tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let fixture_root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compile-multi-contract");
        fs::create_dir(root.path().join("config")).unwrap();
        fs::create_dir(root.path().join("scripts")).unwrap();
        fs::copy(
            fixture_root.join("config/make.tmpl"),
            root.path().join("config/make.tmpl"),
        )
        .unwrap();
        fs::copy(
            fixture_root.join("scripts/mkdep"),
            root.path().join("scripts/mkdep"),
        )
        .unwrap();
        root
    }

    fn definition(template: &str, name: &str) -> String {
        let prefix = format!("%define {name}");
        let lines = template.lines().collect::<Vec<_>>();
        let start = lines
            .iter()
            .position(|line| {
                line.strip_prefix(&prefix)
                    .is_some_and(|tail| tail.chars().next().is_none_or(char::is_whitespace))
            })
            .unwrap();
        let end = lines[start..]
            .iter()
            .position(|line| line.starts_with("%end"))
            .unwrap()
            + start;
        lines[start..=end].join("\n")
    }

    fn remove_definition(template: &str, name: &str) -> String {
        let prefix = format!("%define {name}");
        let lines = template.lines().collect::<Vec<_>>();
        let start = lines
            .iter()
            .position(|line| {
                line.strip_prefix(&prefix)
                    .is_some_and(|tail| tail.chars().next().is_none_or(char::is_whitespace))
            })
            .unwrap();
        let end = lines[start..]
            .iter()
            .position(|line| line.starts_with("%end"))
            .unwrap()
            + start;
        lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| (!(start..=end).contains(&index)).then_some(*line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn native_dependency_macros_preserve_include_arguments() {
        let root = crate::testing::root();
        let contract = CompileMultiTemplateContract::read(&root).unwrap();
        let args = contract
            .arguments("basenames=example.c incextra=private")
            .unwrap();
        assert_eq!(args["incextra"], "private");
        let (template, definitions) = read_native_template_set(&root).unwrap();
        verified_build_archspecific(&template, &definitions).unwrap();
        let old = fixture();
        let (_, mut old_definitions) = read_native_template_set(old.path()).unwrap();
        let mut mixed = definitions;
        mixed.insert(
            "mkdepend_q".into(),
            old_definitions.remove("mkdepend_q").unwrap(),
        );
        for name in ["rule_compile_multi", "build_archspecific"] {
            assert!(!verified_macro_closure(name, &mixed));
        }
    }

    #[test]
    fn reads_verified_templates_and_returns_raw_source_defaults() {
        let root = fixture();
        let contract = CompileMultiTemplateContract::read(root.path()).unwrap();

        let arguments = contract.arguments("basenames=alpha.c").unwrap();
        assert_eq!(arguments.len(), 10);
        assert_eq!(arguments["mmake"], "TMP");
        assert_eq!(arguments["basenames"], "alpha.c");
        assert_eq!(arguments["cppflags"], "$(CPPFLAGS)");
        assert_eq!(arguments["cflags"], "$(CFLAGS)");
        assert_eq!(arguments["dflags"], "");
        assert_eq!(arguments["srcdir"], "");
        assert_eq!(arguments["targetdir"], "");
        assert_eq!(arguments["compiler"], "target");
        assert_eq!(arguments["usetree"], "no");
        assert_eq!(arguments["incextra"], "$(TOP)/$(CURDIR)");

        let overridden = contract
            .arguments("basenames=alpha.c cflags=\"$(CUSTOM_CFLAGS)\"")
            .unwrap();
        assert_eq!(overridden["cflags"], "$(CUSTOM_CFLAGS)");

        let include_defaults = contract.include_arguments("").unwrap();
        assert_eq!(include_defaults.len(), 2);
        assert_eq!(include_defaults["deps"], "$(DEPS)");
        assert_eq!(include_defaults["depstargets"], "");

        let include_arguments = contract
            .include_arguments("depstargets=\"$(LOCAL_TARGETS)\"")
            .unwrap();
        assert_eq!(include_arguments.len(), 2);
        assert_eq!(include_arguments["deps"], "$(DEPS)");
        assert_eq!(include_arguments["depstargets"], "$(LOCAL_TARGETS)");
    }

    #[test]
    fn refuses_the_diagnostic_test_fallback_without_source_templates() {
        let root = tempfile::tempdir().unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());
    }

    #[test]
    fn rejects_changed_root_helper_include_and_script_contracts() {
        let root = fixture();
        let make = root.path().join("config/make.tmpl");
        let source = fs::read_to_string(&make).unwrap();
        fs::write(
            &make,
            source.replace("%(mmake)_MC_TARGETS", "%(mmake)_MC_TGTCHANGED"),
        )
        .unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());

        let root = fixture();
        let make = root.path().join("config/make.tmpl");
        let source = fs::read_to_string(&make).unwrap();
        fs::write(&make, source.replace("Compiling", "Compilinh")).unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());

        let root = fixture();
        let make = root.path().join("config/make.tmpl");
        let source = fs::read_to_string(&make).unwrap();
        fs::write(
            &make,
            source.replace("-include %(deps)", "-include %(depstargets)"),
        )
        .unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());

        let root = fixture();
        let script = root.path().join("scripts/mkdep");
        let mut contents = fs::read(&script).unwrap();
        contents.push(b'\n');
        fs::write(&script, contents).unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());
    }

    #[test]
    fn rejects_missing_and_duplicate_root_or_helper_definitions() {
        for name in ["rule_compile_multi", "include_deps", "compile_q"] {
            let root = fixture();
            let make = root.path().join("config/make.tmpl");
            let source = fs::read_to_string(&make).unwrap();
            fs::write(&make, remove_definition(&source, name)).unwrap();
            assert!(CompileMultiTemplateContract::read(root.path()).is_err());
        }

        for name in ["rule_compile_multi", "include_deps", "compile_q"] {
            let root = fixture();
            let make = root.path().join("config/make.tmpl");
            let source = fs::read_to_string(&make).unwrap();
            let duplicate = definition(&source, name);
            fs::write(&make, format!("{source}\n{duplicate}\n")).unwrap();
            assert!(CompileMultiTemplateContract::read(root.path()).is_err());
        }
    }

    #[test]
    fn rejects_malformed_unknown_duplicate_and_missing_arguments() {
        let root = fixture();
        let contract = CompileMultiTemplateContract::read(root.path()).unwrap();
        for arguments in [
            "basenames=\"unterminated",
            "basenames=alpha.c surprise=bad",
            "cflags=$(CUSTOM_CFLAGS)",
            "basenames=first.c basenames=second.c",
        ] {
            assert!(
                contract.arguments(arguments).is_err(),
                "accepted {arguments:?}"
            );
        }
        for arguments in [
            "deps=one extra=bad",
            "deps=one deps=two",
            "deps=\"unterminated",
            "depstargets=owner unlabelled.d",
            "deps=one another-unlabelled.d",
        ] {
            assert!(
                contract.include_arguments(arguments).is_err(),
                "accepted {arguments:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_mkdep_leaf_and_parent_symlinks_fifos_and_oversized_files() {
        use std::os::unix::fs::symlink;

        let root = fixture();
        let script = root.path().join("scripts/mkdep");
        let elsewhere = root.path().join("mkdep-copy");
        fs::rename(&script, &elsewhere).unwrap();
        symlink(&elsewhere, &script).unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());

        let root = fixture();
        let scripts = root.path().join("scripts");
        let real_scripts = root.path().join("real-scripts");
        fs::rename(&scripts, &real_scripts).unwrap();
        symlink(&real_scripts, &scripts).unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());

        let root = fixture();
        let script = root.path().join("scripts/mkdep");
        fs::remove_file(&script).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&script)
                .status()
                .unwrap()
                .success()
        );
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());

        let root = fixture();
        fs::write(
            root.path().join("scripts/mkdep"),
            vec![b'x'; MAX_MKDEP_SCRIPT_BYTES + 1],
        )
        .unwrap();
        assert!(CompileMultiTemplateContract::read(root.path()).is_err());
    }
}
