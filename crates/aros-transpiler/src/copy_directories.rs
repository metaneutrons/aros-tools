//! `%copy_dir_recursive`: staging a whole directory into the build tree.
//!
//! The recipe names a source and a destination, and both have to be checked
//! rather than trusted. A source may be an in-tree directory or one of a fixed
//! set of roots that map to stable CMake variables; an arbitrary host path would
//! make the configuration non-reproducible, and a destination outside the build
//! tree would let a declaration write anywhere. Anything that does not fit is
//! reported and staged by nobody.

use crate::ast::CopyDirectoryDecl;
use crate::make_expr::{
    evaluate_make_expr, evaluate_make_list, MakeExprContext, MAX_EXPANSION_DEPTH,
};
use crate::make_vars::{ConditionalTruth, VarScope};
use crate::parser::{macro_arg, macro_argument_names, Invocation};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};

/// The directory roots which map to stable CMake locations in a generated
/// copy target.  A `%copy_dir_recursive` recipe runs below the source tree;
/// accepting an arbitrary host path here would make the generated graph both
/// non-reproducible and unsafe to configure.
const COPY_DIRECTORY_CMAKE_ROOTS: &[&str] = &[
    "${AROS_SOURCE_DIR}",
    "${CMAKE_BINARY_DIR}",
    "${AROS_BUILD_DIR}",
    "${AROS_PORTS_DIR}",
    "${AROS_PORTS_SOURCE_DIR}",
    "${AROS_SDK_INCLUDE_DIR}",
    "${AROS_GENINC_DIR}",
];

/// Maps the two historic staging roots to the CMake roots which actually feed
/// compilation.  `AROS_INCLUDES` is the target SDK bootstrap tree in this
/// build, while `GENINCDIR` is the host-tool header tree; expanding the legacy
/// config literally would otherwise point at its unused `gen/include` and
/// `SYS/Developer/include` layouts.
fn normalize_copy_directory_root_alias(path: &str) -> String {
    for (legacy, cmake) in [
        ("${AROS_BUILD_DIR}/gen/include", "${AROS_GENINC_DIR}"),
        (
            "${AROS_BUILD_DIR}/SYS/Developer/include",
            "${AROS_SDK_INCLUDE_DIR}",
        ),
    ] {
        if path == legacy {
            return cmake.to_owned();
        }
        if let Some(tail) = path
            .strip_prefix(legacy)
            .filter(|tail| tail.starts_with('/'))
        {
            return format!("{cmake}{tail}");
        }
    }
    path.to_owned()
}

/// Accepts only ordinary path components.  CMake receives every path quoted,
/// but rejecting list separators, quotes, newlines and deferred variables here
/// keeps a declaration from changing CMake syntax or from acquiring a
/// machine-local meaning later.
fn safe_copy_directory_component(component: &str) -> bool {
    !component.is_empty()
        && component.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '_' | '-' | '.' | ' ' | '+' | '@')
        })
}

/// Normalises a path already rooted in one CMake variable.
fn normalize_cmake_copy_directory_path(raw: &str) -> Option<String> {
    let raw = normalize_copy_directory_root_alias(raw.trim());
    let root = COPY_DIRECTORY_CMAKE_ROOTS.iter().find(|root| {
        raw == ***root
            || raw
                .strip_prefix(**root)
                .is_some_and(|tail| tail.starts_with('/'))
    })?;
    let tail = raw.strip_prefix(*root).unwrap_or_default();
    let mut components = Vec::new();
    for component in tail.split('/') {
        match component {
            "" | "." => {}
            // A CMake-rooted path has no lexical source-tree owner above its
            // root.  Rejecting this is both stricter and clearer than relying
            // on CMake's normalisation after a variable expansion.
            ".." => return None,
            value if safe_copy_directory_component(value) => components.push(value),
            _ => return None,
        }
    }
    if components.is_empty() {
        Some((*root).to_owned())
    } else {
        Some(format!("{root}/{}", components.join("/")))
    }
}

/// Normalises one path relative to the declaring mmakefile directory.
fn normalize_relative_copy_directory_path(raw: &str, relative_dir: &Path) -> Option<String> {
    let mut components = Vec::new();
    for component in relative_dir.components() {
        let Component::Normal(value) = component else {
            return None;
        };
        components.push(value.to_str()?.to_owned());
    }
    for component in raw.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                components.pop()?;
            }
            value if safe_copy_directory_component(value) => components.push(value.to_owned()),
            _ => return None,
        }
    }
    if components.is_empty() {
        Some("${AROS_SOURCE_DIR}".to_owned())
    } else {
        Some(format!("${{AROS_SOURCE_DIR}}/{}", components.join("/")))
    }
}

/// Renders a `%copy_dir_recursive` path at the declaration site.
pub(crate) fn render_copy_directory_path(
    raw: &str,
    context: &MakeExprContext<'_>,
    relative_dir: &Path,
) -> std::result::Result<String, String> {
    let value = evaluate_make_expr(raw, context)
        .map_err(|error| format!("cannot evaluate `{raw}`: {error}"))?;
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("`{raw}` expands to an empty path"));
    }
    if value.starts_with("${") {
        return normalize_cmake_copy_directory_path(value)
            .ok_or_else(|| format!("`{value}` is not a safe CMake-rooted path"));
    }
    if value.starts_with('/') || value.contains('$') {
        return Err(format!("`{value}` is not a safe source-tree-relative path"));
    }
    normalize_relative_copy_directory_path(value, relative_dir)
        .ok_or_else(|| format!("`{value}` escapes or is not a safe source-tree-relative path"))
}

fn copy_directory_source_is_owned_path(path: &str) -> bool {
    ["${AROS_SOURCE_DIR}", "${AROS_PORTS_DIR}"]
        .iter()
        .any(|root| {
            path == *root
                || path
                    .strip_prefix(root)
                    .is_some_and(|tail| tail.starts_with('/'))
        })
}

/// Ensures that a source-tree copy names a real directory below the checked
/// out tree.  Port paths deliberately cannot be tested here: their owner is
/// fetched at build time and may be absent during a clean configure.
fn in_tree_copy_directory_source_is_safe(path: &str, source_root: &Path) -> bool {
    let Some(tail) = path.strip_prefix("${AROS_SOURCE_DIR}") else {
        return true;
    };
    if !tail.is_empty() && !tail.starts_with('/') {
        return false;
    }
    let Ok(root) = fs::canonicalize(source_root) else {
        return false;
    };
    let Ok(candidate) = fs::canonicalize(root.join(tail.trim_start_matches('/'))) else {
        return false;
    };
    candidate.is_dir() && candidate.starts_with(root)
}

fn copy_directory_destination_is_build_path(path: &str) -> bool {
    [
        "${CMAKE_BINARY_DIR}",
        "${AROS_BUILD_DIR}",
        "${AROS_SDK_INCLUDE_DIR}",
        "${AROS_GENINC_DIR}",
    ]
    .iter()
    .any(|root| {
        path == *root
            || path
                .strip_prefix(root)
                .is_some_and(|tail| tail.starts_with('/'))
    })
}

fn valid_copy_directory_target_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        })
}

/// Extracts the bounded `%copy_dir_recursive` capability.
///
/// The legacy macro accepts a general recursive copy and therefore could
/// receive arbitrary source/destination text.  Only declarations whose paths
/// reduce to a source-tree or known fetched-port root and to a build-owned
/// destination are admitted.  This means the CMake graph has a concrete owner
/// for every product rather than a configure-time host leak.
pub(crate) fn collect(
    invocations: &[Invocation],
    scope: &VarScope,
    dirs: &crate::dirs::DirVars,
    root: &Path,
    relative_dir: &Path,
    line_states: Option<&[ConditionalTruth]>,
    source_snapshot: &str,
) -> (Vec<CopyDirectoryDecl>, Vec<String>) {
    let file = if relative_dir.as_os_str().is_empty() {
        "mmakefile.src".to_owned()
    } else {
        format!("{}/mmakefile.src", relative_dir.display())
    };
    let mut declarations = Vec::new();
    let mut skipped = Vec::new();

    for invocation in invocations
        .iter()
        .filter(|invocation| invocation.name == "copy_dir_recursive")
    {
        match line_states
            .and_then(|states| states.get(invocation.line))
            .copied()
            .unwrap_or(ConditionalTruth::Unknown)
        {
            ConditionalTruth::False => continue,
            ConditionalTruth::Unknown => {
                skipped.push(format!(
                    "{}:{}: %copy_dir_recursive is guarded by an unresolved Make conditional",
                    file,
                    invocation.line + 1
                ));
                continue;
            }
            ConditionalTruth::True => {}
        }

        let names = macro_argument_names(&invocation.args);
        let mut unique_names = names.clone();
        unique_names.sort();
        unique_names.dedup();
        let has_only_supported_arguments = unique_names
            .iter()
            .all(|name| matches!(name.as_str(), "mmake" | "src" | "dst" | "excludefiles"));
        if names.len() != unique_names.len() || !has_only_supported_arguments {
            skipped.push(format!(
                "{}:{}: %copy_dir_recursive has unsupported or duplicate arguments",
                file,
                invocation.line + 1
            ));
            continue;
        }

        let Some(name) = macro_arg(&invocation.args, "mmake") else {
            skipped.push(format!(
                "{}:{}: %copy_dir_recursive has no concrete mmake= owner",
                file,
                invocation.line + 1
            ));
            continue;
        };
        if !valid_copy_directory_target_name(&name) {
            skipped.push(format!(
                "{}:{}: %copy_dir_recursive mmake={name} is not a concrete target name",
                file,
                invocation.line + 1
            ));
            continue;
        }
        let source_raw = macro_arg(&invocation.args, "src").unwrap_or_else(|| ".".to_owned());
        let Some(destination_raw) = macro_arg(&invocation.args, "dst") else {
            skipped.push(format!(
                "{}:{}: %copy_dir_recursive mmake={name} has no dst=",
                file,
                invocation.line + 1
            ));
            continue;
        };
        let context = MakeExprContext::new(scope, dirs, invocation.line, root, relative_dir);
        let excluded_raw = macro_arg(&invocation.args, "excludefiles").unwrap_or_default();
        let exclude_files =
            match evaluate_data_file_list(&excluded_raw, &context, scope, invocation.line) {
                Ok(files) => files,
                Err(reason) => {
                    skipped.push(format!(
                    "{}:{}: %copy_dir_recursive mmake={name} excludefiles={excluded_raw}: {reason}",
                    file,
                    invocation.line + 1
                ));
                    continue;
                }
            };
        let source = match render_copy_directory_path(&source_raw, &context, relative_dir) {
            Ok(value) if !copy_directory_source_is_owned_path(&value) => {
                skipped.push(format!(
                    "{}:{}: %copy_dir_recursive mmake={name} source {value} has no source-tree or port owner",
                    file,
                    invocation.line + 1
                ));
                continue;
            }
            Ok(value) if !in_tree_copy_directory_source_is_safe(&value, root) => {
                skipped.push(format!(
                    "{}:{}: %copy_dir_recursive mmake={name} source {value} is not a real in-tree directory",
                    file,
                    invocation.line + 1
                ));
                continue;
            }
            Ok(value) => value,
            Err(reason) => {
                skipped.push(format!(
                    "{}:{}: %copy_dir_recursive mmake={name} src={source_raw} {reason}",
                    file,
                    invocation.line + 1
                ));
                continue;
            }
        };
        let destination = match render_copy_directory_path(&destination_raw, &context, relative_dir)
        {
            Ok(value) if copy_directory_destination_is_build_path(&value) => value,
            Ok(value) => {
                skipped.push(format!(
                    "{}:{}: %copy_dir_recursive mmake={name} destination {value} is not build-owned",
                    file,
                    invocation.line + 1
                ));
                continue;
            }
            Err(reason) => {
                skipped.push(format!(
                    "{}:{}: %copy_dir_recursive mmake={name} dst={destination_raw} {reason}",
                    file,
                    invocation.line + 1
                ));
                continue;
            }
        };

        declarations.push(CopyDirectoryDecl {
            name,
            source,
            destination,
            file: file.clone(),
            line: invocation.line + 1,
            dependencies: Vec::new(),
            files: Vec::new(),
            exclude_files,
        });
    }

    collect_system_file_copies(
        invocations,
        scope,
        dirs,
        root,
        relative_dir,
        line_states,
        source_snapshot,
        &file,
        &mut declarations,
        &mut skipped,
    );

    (declarations, skipped)
}

/// A destination is part of the system image when it renders below `SYS`.
const SYSTEM_IMAGE_ROOT: &str = "${AROS_BUILD_DIR}/SYS/";

/// Where recipes keep files that belong to the build.
const GENERATED_ROOT: &str = "${AROS_BUILD_DIR}/gen/";

/// `%copy_files_q` into the system image: a finite list of data files that a
/// MetaMake build installs next to the programs, such as the `db` directory of
/// AROSTCP. The Developer destinations belong to `sdk_file_copies`; everything
/// else that does not fit is reported, because a declaration that is dropped
/// without a word leaves a file missing from the image and nobody knows why.
#[allow(clippy::too_many_arguments)]
fn collect_system_file_copies(
    invocations: &[Invocation],
    scope: &VarScope,
    dirs: &crate::dirs::DirVars,
    root: &Path,
    relative_dir: &Path,
    line_states: Option<&[ConditionalTruth]>,
    source_snapshot: &str,
    file: &str,
    declarations: &mut Vec<CopyDirectoryDecl>,
    skipped: &mut Vec<String>,
) {
    for invocation in invocations
        .iter()
        .filter(|invocation| invocation.name == "copy_files_q")
    {
        let context = MakeExprContext::new(scope, dirs, invocation.line, root, relative_dir);
        let Some(destination_raw) = macro_arg(&invocation.args, "dst") else {
            continue;
        };
        if crate::sdk_file_copies::is_developer_destination(&destination_raw, &context) {
            continue;
        }
        // A copy inside a rule recipe belongs to a hand-written rule.
        if source_snapshot
            .lines()
            .nth(invocation.line)
            .is_some_and(|line| line.starts_with('\t'))
        {
            continue;
        }
        let at = invocation.line + 1;
        let name = macro_arg(&invocation.args, "mmake").unwrap_or_default();
        let note = |reason: String| {
            format!("{file}:{at}: %copy_files_q mmake={name} is not staged: {reason}")
        };
        match line_states
            .and_then(|states| states.get(invocation.line))
            .copied()
            .unwrap_or(ConditionalTruth::Unknown)
        {
            ConditionalTruth::False => continue,
            ConditionalTruth::Unknown => {
                skipped.push(note(
                    "it is guarded by an unresolved Make conditional".into(),
                ));
                continue;
            }
            ConditionalTruth::True => {}
        }
        match system_file_copy(
            invocation,
            &name,
            &destination_raw,
            &context,
            scope,
            root,
            relative_dir,
            file,
        ) {
            Ok(declaration) => declarations.push(declaration),
            Err(reason) => skipped.push(note(reason)),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn system_file_copy(
    invocation: &Invocation,
    name: &str,
    destination_raw: &str,
    context: &MakeExprContext<'_>,
    scope: &VarScope,
    root: &Path,
    relative_dir: &Path,
    file: &str,
) -> Result<CopyDirectoryDecl, String> {
    let names = macro_argument_names(&invocation.args);
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    if names.len() != unique.len()
        || !unique
            .iter()
            .all(|argument| matches!(argument.as_str(), "mmake" | "files" | "src" | "dst"))
    {
        return Err("it has unsupported or duplicate arguments".into());
    }
    if !valid_copy_directory_target_name(name) {
        return Err("it has no concrete mmake= owner".into());
    }
    let source_raw = macro_arg(&invocation.args, "src").unwrap_or_else(|| ".".to_owned());
    let source = render_copy_directory_path(&source_raw, context, relative_dir)
        .map_err(|reason| format!("src={source_raw} {reason}"))?;
    // A `%fetch` may put a plain file into the build tree.
    // `resolve_copy_directories` finds it.
    let fetched = source.starts_with(GENERATED_ROOT);
    if !fetched
        && (!source.starts_with("${AROS_SOURCE_DIR}")
            || !in_tree_copy_directory_source_is_safe(&source, root))
    {
        return Err(format!(
            "source {source} is not a real directory of the source tree"
        ));
    }
    let destination = render_copy_directory_path(destination_raw, context, relative_dir)
        .map_err(|reason| format!("dst={destination_raw} {reason}"))?;
    if !destination.starts_with(SYSTEM_IMAGE_ROOT) {
        return Err(format!(
            "destination {destination} is not below the system image"
        ));
    }
    // The macro itself declares `files="$(FILES)"` as its default.
    let raw_files = macro_arg(&invocation.args, "files").unwrap_or_else(|| "$(FILES)".to_owned());
    let directory = root.join(
        source
            .trim_start_matches("${AROS_SOURCE_DIR}")
            .trim_start_matches('/'),
    );
    let files = evaluate_data_file_list(&raw_files, context, scope, invocation.line)?;
    if files.is_empty() {
        return Err(format!("its file list `{raw_files}` names no file"));
    }
    for entry in files.iter().filter(|_| !fetched) {
        let is_regular = fs::symlink_metadata(directory.join(entry))
            .is_ok_and(|metadata| metadata.file_type().is_file());
        if !is_regular {
            return Err(format!("`{entry}` is not a regular file of {source}"));
        }
    }
    Ok(CopyDirectoryDecl {
        name: name.to_owned(),
        source,
        destination,
        file: file.to_owned(),
        line: invocation.line + 1,
        dependencies: Vec::new(),
        files,
        exclude_files: Vec::new(),
    })
}

/// How many files one data copy may name. The largest list upstream, the
/// country flags, has about 200.
const MAX_DATA_FILES: usize = 1024;

/// The list functions of Make that only rearrange names. `call` is admitted
/// for the `WILDCARD` macro of `config/make.cfg.in` alone.
const DATA_LIST_FUNCTIONS: &[&str] = &[
    "addprefix",
    "addsuffix",
    "basename",
    "filter",
    "filter-out",
    "notdir",
    "patsubst",
    "sort",
    "strip",
    "wildcard",
];

/// Evaluates the file list of a data copy as Make does, wildcards included.
///
/// Every variable it reads must have one certain value in the recipe, and
/// every resulting name must be a plain basename. An empty list is returned as
/// such, because it means something different for each argument.
fn evaluate_data_file_list(
    raw: &str,
    context: &MakeExprContext<'_>,
    scope: &VarScope,
    line: usize,
) -> Result<Vec<String>, String> {
    prove_data_list(raw, scope, line, &mut Vec::new())?;
    let mut files: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    for file in evaluate_make_list(raw, context)
        .map_err(|error| format!("cannot resolve the file list: {error}"))?
    {
        if files.contains(&file) {
            continue;
        }
        if !crate::sdk_file_copies::safe_basename(&file) || !seen.insert(file.to_ascii_lowercase())
        {
            return Err(format!("`{file}` is not a unique safe basename"));
        }
        files.push(file);
    }
    if files.len() > MAX_DATA_FILES {
        return Err(format!("the list names more than {MAX_DATA_FILES} files"));
    }
    Ok(files)
}

/// Refuses a list whose value depends on something the recipe does not settle.
/// `visiting` holds the variables being expanded, against a cycle.
fn prove_data_list(
    raw: &str,
    scope: &VarScope,
    line: usize,
    visiting: &mut Vec<String>,
) -> Result<(), String> {
    let mut rest = raw;
    while let Some(at) = rest.find('$') {
        let reference = &rest[at..];
        let (inner, length) = balanced_reference(reference)
            .ok_or_else(|| format!("unsupported Make reference near `{reference}`"))?;
        rest = &reference[length..];
        if let Some((function, arguments)) = inner.split_once(char::is_whitespace) {
            let arguments = if function == "call" {
                arguments
                    .trim_start()
                    .strip_prefix("WILDCARD")
                    .and_then(|tail| tail.trim_start().strip_prefix(','))
            } else if DATA_LIST_FUNCTIONS.contains(&function) {
                Some(arguments)
            } else {
                None
            };
            let arguments = arguments
                .ok_or_else(|| format!("unsupported Make function in the list: `$({inner})`"))?;
            prove_data_list(arguments, scope, line, visiting)?;
            continue;
        }
        if visiting.iter().any(|name| name == inner) || visiting.len() >= MAX_EXPANSION_DEPTH {
            return Err(format!("variable `{inner}` is part of a cycle"));
        }
        let value = crate::sdk_file_copies::certain_list_variable(inner, scope, line, "data copy")?;
        visiting.push(inner.to_owned());
        prove_data_list(&value, scope, line, visiting)?;
        visiting.pop();
    }
    Ok(())
}

/// The text inside the `$(...)` or `${...}` that `text` starts with, and the
/// length of the whole reference.
fn balanced_reference(text: &str) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let (open, close) = match bytes.get(1)? {
        b'(' => (b'(', b')'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    let mut depth = 0usize;
    for (at, byte) in bytes.iter().enumerate().skip(1) {
        if *byte == open {
            depth += 1;
        } else if *byte == close {
            depth -= 1;
            if depth == 0 {
                return Some((&text[2..at], at + 1));
            }
        }
    }
    None
}
