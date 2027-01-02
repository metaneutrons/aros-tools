//! Include path propagation from `mmakefile.src` to CMake.
//!
//! The historic build feeds `USER_INCLUDES` straight into a target's CFLAGS
//! (see `config/make.tmpl`, `%(mmake)_CFLAGS := $(strip $(CFLAGS) $(USER_INCLUDES))`).
//! Individual modules also legitimately put `-I`-style options in
//! `USER_CPPFLAGS` and `USER_CFLAGS`. Without all three sources, modules such
//! as `exec` cannot find their private and architecture-specific headers.
//!
//! Two mechanisms are covered.
//!
//! 1. Plain `USER_INCLUDES`, `USER_CPPFLAGS`, and `USER_CFLAGS` assignments,
//!    including Make variables defined in the same file
//!    (`PRIV_EXEC_INCLUDES`, `KERNEL_INCLUDES`, ...).
//!
//! 2. The `%set_archincludes` / `%get_archincludes` pair. `%set_archincludes`
//!    is declared in the architecture directory that owns the headers and
//!    records a priority and an architecture tag; `%get_archincludes` pulls
//!    every matching declaration into a `TARGET_<X>_INCLUDES` variable. In the
//!    Make build this happens through generated flag files under `$(GENDIR)`;
//!    here the declarations are collected across the whole tree and resolved
//!    statically, leaving the architecture filter to CMake.
//!
//! Tokens whose Make variables cannot be resolved safely are reported rather
//! than guessed at, so an unresolved path shows up as a missing include instead
//! of a wrong one.

use crate::make_vars::VarScope;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// An `%set_archincludes` declaration found in an architecture directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchIncludeDecl {
    /// The `mainmmake=` target these includes belong to.
    pub mainmmake: String,
    /// The `modname=` key that `%get_archincludes` joins on.
    pub modname: String,
    /// `pri=`: lower values are read first by the Make build's wildcard glob.
    pub pri: u32,
    /// `arch=`: the architecture tag this declaration applies to.
    pub tag: String,
    /// Include directory, relative to the source root. Empty for a declaration
    /// that carries only `defines` and `compile_options`.
    pub dir: String,
    /// Preprocessor definitions the declaration's `includes=` carries, without
    /// the `-D`. Make hands them to every compile that requests the include
    /// flags, because they travel inside `TARGET_<X>_INCLUDES`.
    #[serde(default)]
    pub defines: Vec<String>,
    /// Allowlisted compiler options carried the same way.
    #[serde(default)]
    pub compile_options: Vec<String>,
}

/// Include information collected from one `mmakefile.src`.
#[derive(Debug, Clone, Default)]
pub struct IncludeSet {
    /// Resolved include directories, ready to be emitted as CMake paths.
    pub dirs: Vec<String>,
    /// The entries of `dirs` that the recipe names with `-iquote` only. They
    /// serve `#include "x.h"` and never `#include <x.h>`: a port may keep a
    /// `stdint.h` of its own in such a directory.
    pub quote_only: Vec<String>,
    /// The entries of `dirs` that the recipe names with `-idirafter` only. They
    /// are searched behind the SDK: a port may keep its own copy of an SDK
    /// header there, next to headers that only the port has.
    pub after: Vec<String>,
    /// `modname` keys whose architecture includes this file asked for via
    /// `%get_archincludes`.
    pub arch_modules: Vec<String>,
    /// Tokens that referenced a Make variable we deliberately do not resolve.
    pub unresolved: Vec<String>,
}

/// Make variables that carry an include path we can map onto a CMake location.
fn map_known_var(name: &str) -> Option<&'static str> {
    match name {
        "AROS_INCLUDES" => Some("${AROS_SDK_INCLUDE_DIR}"),
        _ => crate::dirs::target_parameter(name).or_else(|| crate::dirs::build_location(name)),
    }
}

pub(crate) fn is_deferred_path_var(name: &str) -> bool {
    name == "OBJDIR" || map_known_var(name).is_some()
}

/// Variables that hold the result of a `%get_archincludes` call.
fn arch_include_var(name: &str) -> Option<String> {
    // TARGET_EXEC_INCLUDES -> exec, TARGET_KERNEL_INCLUDES -> kernel
    let inner = name.strip_prefix("TARGET_")?.strip_suffix("_INCLUDES")?;
    if inner.is_empty() {
        return None;
    }
    Some(inner.to_lowercase())
}

/// Collects `VAR := value` / `VAR = value` / `VAR += value` assignments,
/// preserving path-like values. This is deliberately separate from the file
/// list variables in `parser.rs`, which strip anything containing `/` or `$`.
fn collect_flag_vars(content: &str) -> HashMap<String, Vec<String>> {
    let mut vars: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<(String, bool)> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        let continues = trimmed.ends_with('\\');
        let payload = trimmed.trim_end_matches('\\').trim();

        if let Some((name, append)) = current.take() {
            let toks: Vec<String> = payload.split_whitespace().map(str::to_owned).collect();
            let entry = vars.entry(name.clone()).or_default();
            if append || !entry.is_empty() {
                entry.extend(toks);
            } else {
                *entry = toks;
            }
            if continues {
                current = Some((name, true));
            }
            continue;
        }

        if trimmed.starts_with('#') || trimmed.starts_with('%') {
            continue;
        }

        // Match `NAME :=`, `NAME +=` or `NAME =` at the start of the line.
        let Some((lhs, rhs, append)) =
            crate::make_vars::local_assignment(payload, |name| vars.contains_key(name))
        else {
            continue;
        };
        let name = lhs.trim().to_owned();
        if name.is_empty() || name.contains(char::is_whitespace) {
            continue;
        }

        let toks: Vec<String> = rhs.split_whitespace().map(str::to_owned).collect();
        let entry = vars.entry(name.clone()).or_default();
        if append {
            entry.extend(toks);
        } else {
            *entry = toks;
        }
        if continues {
            current = Some((name, true));
        }
    }

    vars
}

/// Expands `$(VAR)` references inside a raw token list.
fn expand(
    tokens: &[String],
    vars: &HashMap<String, Vec<String>>,
    depth: usize,
    guard: &mut Vec<String>,
    out: &mut Vec<String>,
) {
    if depth == 0 {
        out.extend(tokens.iter().cloned());
        return;
    }
    for tok in tokens {
        // A token that is exactly one variable reference can be substituted.
        if let Some(name) = tok.strip_prefix("$(").and_then(|t| t.strip_suffix(')')) {
            if is_deferred_path_var(name) || arch_include_var(name).is_some() {
                out.push(tok.clone());
                continue;
            }
            if guard.iter().any(|g| g == name) {
                continue; // self-reference, e.g. USER_INCLUDES += $(USER_INCLUDES)
            }
            if let Some(v) = vars.get(name) {
                guard.push(name.to_owned());
                expand(v, vars, depth - 1, guard, out);
                guard.pop();
                continue;
            }
        }
        // A variable can also sit inside a longer token, as in
        // `-I$(ACPICASRCDIR)/source/include`. Substitute those in place, so a
        // path rooted in a local variable still resolves.
        out.push(substitute_inline(tok, vars, depth, guard));
    }
}

/// Replaces `$(VAR)` occurrences inside a token using local assignments.
///
/// Variables with a CMake mapping are left alone; `to_cmake_path` handles those
/// and knows where they point. Unknown ones are left verbatim so the caller can
/// report them instead of emitting a half-substituted path.
fn substitute_inline(
    tok: &str,
    vars: &HashMap<String, Vec<String>>,
    depth: usize,
    guard: &mut Vec<String>,
) -> String {
    if depth == 0 || !tok.contains("$(") {
        return tok.to_owned();
    }
    let mut out = String::with_capacity(tok.len() + 32);
    let mut rest = tok;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find(')') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        let verbatim = &rest[start..=start + 2 + end];

        if is_deferred_path_var(name) || arch_include_var(name).is_some() {
            out.push_str(verbatim);
        } else if guard.iter().any(|g| g == name) {
            // Self-reference; drop it rather than recurse.
        } else if let Some(v) = vars.get(name) {
            // A path-valued variable is a single token in practice.
            if v.len() == 1 {
                guard.push(name.to_owned());
                out.push_str(&substitute_inline(&v[0], vars, depth - 1, guard));
                guard.pop();
            } else {
                out.push_str(verbatim);
            }
        } else {
            out.push_str(verbatim);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Converts one `-I`-style path token into a CMake path.
///
/// Returns `Err(token)` when a Make variable in the token is not one we map.
fn to_cmake_path(raw: &str, rel_dir: &Path) -> Result<String, String> {
    let dir = rel_dir.to_string_lossy().replace('\\', "/");

    // Resolve every $(VAR) occurrence; bail out on the first unknown one.
    let mut resolved = String::with_capacity(raw.len() + 32);
    let mut rest = raw;
    while let Some(start) = rest.find("$(") {
        resolved.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find(')') else {
            return Err(raw.to_owned());
        };
        let name = &after[..end];
        if name == "CURDIR" {
            resolved.push_str(&dir);
        } else if name == "OBJDIR" {
            resolved.push_str(&crate::dirs::object_directory(&dir));
        } else if let Some(m) = map_known_var(name) {
            resolved.push_str(m);
        } else {
            return Err(raw.to_owned());
        }
        rest = &after[end + 1..];
    }
    resolved.push_str(rest);

    // Normalise: make bare relative paths source-relative.
    let path = if resolved.starts_with("${") || resolved.starts_with('/') {
        resolved
    } else if resolved == "." {
        format!("${{AROS_SOURCE_DIR}}/{dir}")
    } else if let Some(stripped) = resolved.strip_prefix("./") {
        format!("${{AROS_SOURCE_DIR}}/{dir}/{stripped}")
    } else {
        format!("${{AROS_SOURCE_DIR}}/{dir}/{resolved}")
    };

    Ok(collapse_dot_dot(&path))
}

/// Resolve one explicit include argument without turning it into a flag list.
/// Empty arguments retain the reference macro's ordinary fallback. Unknown,
/// cyclic or conditionally assigned locals are never guessed.
pub(crate) fn resolve_include_argument_at(
    raw: &str,
    scope: &VarScope,
    line: usize,
    rel_dir: &Path,
) -> Result<Option<String>, String> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    if unsafe_include_argument(raw) {
        return Err(raw.to_owned());
    }
    let expanded = substitute_inline_scoped_impl(raw, scope, line, 8, &mut Vec::new(), true);
    if expanded.trim().is_empty() {
        return Ok(None);
    }
    if unsafe_include_argument(&expanded) {
        return Err(raw.to_owned());
    }
    to_cmake_path(&expanded, rel_dir).map(Some)
}

fn unsafe_include_argument(value: &str) -> bool {
    value.contains([';', '|', '\n', '\r'])
        || value
            .match_indices('$')
            .any(|(at, _)| !value[at..].starts_with("$("))
}

/// Collapses `a/b/../c` into `a/c` so CMake receives tidy paths.
fn collapse_dot_dot(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        if seg == ".." {
            // Never climb past a variable reference or the root.
            if parts
                .last()
                .is_some_and(|p| *p != ".." && !p.starts_with("${") && !p.is_empty())
            {
                parts.pop();
                continue;
            }
        }
        if seg == "." {
            continue;
        }
        parts.push(seg);
    }
    parts.join("/")
}

/// Make variables that can legitimately carry `-I`-style include options.
const INCLUDE_FLAG_VARIABLES: [&str; 3] = ["USER_INCLUDES", "USER_CPPFLAGS", "USER_CFLAGS"];

/// Flags that introduce an include directory as the following token.
pub(crate) const SEPARATE_FLAGS: [&str; 4] = ["-I", "-isystem", "-idirafter", "-iquote"];

/// Keep the same option grammar when comparing imported and local paths.
fn include_operand<'a>(token: &'a str, expect_path: &mut bool) -> Option<&'a str> {
    if std::mem::take(expect_path) {
        return Some(token);
    }
    *expect_path = SEPARATE_FLAGS.contains(&token);
    token.strip_prefix("-I").filter(|path| !path.is_empty())
}

/// Extracts include directories from an expanded token list.
fn tokens_to_dirs(tokens: &[String], rel_dir: &Path, set: &mut IncludeSet) {
    let mut expect_path = false;
    let mut flag = "-I";
    for tok in tokens {
        if let Some(raw) = include_operand(tok, &mut expect_path) {
            push_dir(raw, rel_dir, std::mem::replace(&mut flag, "-I"), set);
            continue;
        }
        flag = tok;
        // A bare $(TARGET_X_INCLUDES) reference asks for architecture includes.
        if let Some(name) = tok.strip_prefix("$(").and_then(|t| t.strip_suffix(')'))
            && let Some(module) = arch_include_var(name)
            && !set.arch_modules.contains(&module)
        {
            set.arch_modules.push(module);
        }
    }
}

fn push_dir(raw: &str, rel_dir: &Path, flag: &str, set: &mut IncludeSet) {
    match to_cmake_path(raw, rel_dir) {
        Ok(p) => {
            // A directory named with two flags keeps the wider lookup.
            if flag != "-iquote" {
                set.quote_only.retain(|known| *known != p);
            }
            if flag != "-idirafter" {
                set.after.retain(|known| *known != p);
            }
            if !set.dirs.contains(&p) {
                match flag {
                    "-iquote" => set.quote_only.push(p.clone()),
                    "-idirafter" => set.after.push(p.clone()),
                    _ => {}
                }
                set.dirs.push(p);
            }
        }
        Err(tok) => {
            if !set.unresolved.contains(&tok) {
                set.unresolved.push(tok);
            }
        }
    }
}

/// Collects the include directories a single `mmakefile.src` contributes.
#[must_use]
pub fn collect_includes(content: &str, rel_dir: &Path) -> IncludeSet {
    let vars = collect_flag_vars(content);
    let mut set = IncludeSet::default();

    for name in INCLUDE_FLAG_VARIABLES {
        let Some(raw) = vars.get(name) else {
            continue;
        };
        let mut expanded = Vec::new();
        let mut guard = vec![name.to_owned()];
        expand(raw, &vars, 8, &mut guard, &mut expanded);
        tokens_to_dirs(&expanded, rel_dir, &mut set);
    }

    collect_get_archincludes(content, &mut set);
    set
}

/// Collects `-I`-style user flags as they stand at one build declaration.
///
/// This is the include-path counterpart of the parser's positional source
/// scope. It prevents a later reassignment in a multi-target mmakefile from
/// changing an earlier target, and it can see a proven-safe local fragment
/// which the declaration-aware parser selected for a fetched port.
#[must_use]
pub(crate) fn collect_includes_at(
    content: &str,
    scope: &VarScope,
    line: usize,
    rel_dir: &Path,
) -> IncludeSet {
    declaration_includes(content, scope, line, rel_dir, None)
}

#[path = "imported_include_paths.rs"]
mod imported_paths;
pub(crate) use imported_paths::ImportedPaths;

fn scoped_include_tokens(scope: &VarScope, name: &str, line: usize) -> Option<Vec<String>> {
    if scope.conditionally_assigned_before(name, line) {
        return None;
    }
    let raw = scope.raw_at(name, line)?;
    let mut tokens = Vec::new();
    let mut guard = vec![name.to_owned()];
    expand_scoped_tokens(&raw, scope, line, 8, &mut guard, &mut tokens);
    Some(tokens)
}

// Unknown appends consisting entirely of standalone defines cannot change
// include directories. Replay simple assignments at their own binding time.
// This projection is never used to resolve compiler options or source paths.
fn invariant_include_tokens(
    content: &str,
    scope: &VarScope,
    name: &str,
    line: usize,
    depth: usize,
) -> Option<Vec<String>> {
    use crate::make_vars::{AssignmentKind, scoped_variable_references, variable_assignment};
    if depth == 0 {
        return None;
    }
    let (raw, at) = if scope.conditional_defines_only(name, line) {
        (scope.raw_at(name, line)?, line)
    } else {
        let (_, assigned) = scope.frozen_raw_at(name, line)?;
        let (key, value, AssignmentKind::SimpleSet) =
            variable_assignment(content.lines().nth(assigned)?)?
        else {
            return None;
        };
        if key != name {
            return None;
        }
        (value.to_owned(), assigned)
    };
    let mut tokens = Vec::new();
    for word in raw.split_whitespace() {
        if let Some(dep) = scoped_variable_references(word)
            .into_iter()
            .find(|dep| scope.path_depends_on_conditional_at(dep, at, depth, &mut Vec::new()))
        {
            if word != format!("$({dep})")
                || tokens.last().is_some_and(|t: &String| {
                    SEPARATE_FLAGS.contains(&t.as_str()) || t == "-include"
                })
            {
                return None;
            }
            tokens.extend(invariant_include_tokens(
                content,
                scope,
                &dep,
                at,
                depth - 1,
            )?);
        } else {
            expand_scoped_tokens(word, scope, at, 8, &mut vec![name.to_owned()], &mut tokens);
        }
    }
    Some(tokens)
}

pub(crate) fn declaration_includes(
    content: &str,
    scope: &VarScope,
    line: usize,
    rel_dir: &Path,
    imports: Option<&ImportedPaths<'_>>,
) -> IncludeSet {
    let mut set = IncludeSet::default();
    for name in INCLUDE_FLAG_VARIABLES {
        let conditional = scope.conditionally_assigned_before(name, line);
        let tokens = if conditional && name != "USER_INCLUDES" {
            invariant_include_tokens(content, scope, name, line, 8)
        } else {
            scoped_include_tokens(scope, name, line)
        };
        if conditional && tokens.is_none() {
            set.unresolved.push(format!("$({name})"));
        } else if let Some(mut tokens) = tokens {
            if let Some(imports) = imports {
                imports.resolve(&mut tokens, name, line, rel_dir);
            }
            tokens_to_dirs(&tokens, rel_dir, &mut set);
        }
    }
    collect_get_archincludes(content, &mut set);
    set
}

fn expand_scoped_tokens(
    raw: &str,
    scope: &VarScope,
    line: usize,
    depth: usize,
    guard: &mut Vec<String>,
    output: &mut Vec<String>,
) {
    if depth == 0 {
        output.extend(raw.split_whitespace().map(str::to_owned));
        return;
    }
    for token in raw.split_whitespace() {
        if let Some(name) = token
            .strip_prefix("$(")
            .and_then(|value| value.strip_suffix(')'))
        {
            if is_deferred_path_var(name) || arch_include_var(name).is_some() {
                output.push(token.to_owned());
                continue;
            }
            if !guard.iter().any(|item| item == name)
                && !scope.conditionally_assigned_before(name, line)
                && let Some(value) = scope.raw_at(name, line)
            {
                guard.push(name.to_owned());
                expand_scoped_tokens(&value, scope, line, depth - 1, guard, output);
                guard.pop();
                continue;
            }
        }
        output.push(substitute_inline_scoped(token, scope, line, depth, guard));
    }
}

fn substitute_inline_scoped(
    token: &str,
    scope: &VarScope,
    line: usize,
    depth: usize,
    guard: &mut Vec<String>,
) -> String {
    substitute_inline_scoped_impl(token, scope, line, depth, guard, false)
}

fn substitute_inline_scoped_impl(
    token: &str,
    scope: &VarScope,
    line: usize,
    depth: usize,
    guard: &mut Vec<String>,
    path_argument: bool,
) -> String {
    if depth == 0 || !token.contains("$(") {
        return token.to_owned();
    }
    let mut output = String::with_capacity(token.len() + 32);
    let mut rest = token;
    while let Some(start) = rest.find("$(") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find(')') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let name = &after[..end];
        let verbatim = &rest[start..=start + 2 + end];
        if is_deferred_path_var(name)
            || arch_include_var(name).is_some()
            || guard.iter().any(|item| item == name)
            || if path_argument {
                scope.path_is_conditional_at(name, line)
            } else {
                scope.conditionally_assigned_before(name, line)
            }
        {
            output.push_str(verbatim);
        } else if let Some(value) = if path_argument {
            scope.path_raw_at(name, line)
        } else {
            scope.raw_at(name, line)
        } {
            // An inline replacement must be one path token. A multi-token
            // value cannot be embedded safely inside another token.
            // A quoted explicit path argument also admits spaces and an empty
            // local. Ordinary flag-token expansion keeps its stricter shape.
            if path_argument || value.split_whitespace().count() == 1 {
                guard.push(name.to_owned());
                output.push_str(&substitute_inline_scoped_impl(
                    &value,
                    scope,
                    line,
                    depth - 1,
                    guard,
                    path_argument,
                ));
                guard.pop();
            } else {
                output.push_str(verbatim);
            }
        } else if path_argument && scope.is_known_local(name) {
            // A local assigned only in a proven-false branch has Make's empty
            // value. Unresolved branches were rejected above.
        } else if scope.expands_to_nothing(name, line) {
            // The path keeps its remaining components, as in Make.
        } else {
            output.push_str(verbatim);
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    output
}

/// Records `%get_archincludes modname=<x>` requests.
fn collect_get_archincludes(content: &str, set: &mut IncludeSet) {
    for raw in directive_bodies(content, "%get_archincludes") {
        if let Some(modname) = arg_value(&raw, "modname")
            && !set.arch_modules.contains(&modname)
        {
            set.arch_modules.push(modname);
        }
    }
}

/// Parses `%set_archincludes` declarations in one `mmakefile.src`.
#[must_use]
pub fn collect_arch_decls(content: &str, rel_dir: &Path) -> Vec<ArchIncludeDecl> {
    let mut out = Vec::new();
    for raw in directive_bodies(content, "%set_archincludes") {
        let Some(mainmmake) = arg_value(&raw, "mainmmake") else {
            continue;
        };
        let Some(modname) = arg_value(&raw, "modname") else {
            continue;
        };
        let Some(tag) = arg_value(&raw, "arch") else {
            continue;
        };
        let pri = arg_value(&raw, "pri")
            .and_then(|p| p.parse::<u32>().ok())
            .unwrap_or(u32::MAX);

        // Every declaration in the tree uses includes="-I$(SRCDIR)/$(CURDIR)",
        // i.e. the directory holding the mmakefile. Resolve it generically all
        // the same, and skip anything we cannot map.
        let includes = arg_value_quoted(&raw, "includes")
            .unwrap_or_else(|| "-I$(SRCDIR)/$(CURDIR)".to_owned());
        let tokens: Vec<String> = includes.split_whitespace().map(str::to_owned).collect();
        let mut set = IncludeSet::default();
        tokens_to_dirs(&tokens, rel_dir, &mut set);

        for dir in set.dirs {
            out.push(ArchIncludeDecl {
                mainmmake: mainmmake.clone(),
                modname: modname.clone(),
                pri,
                tag: tag.clone(),
                dir,
                defines: Vec::new(),
                compile_options: Vec::new(),
            });
        }
    }
    out
}

/// The preprocessor and codegen flags of each `%set_archincludes` declaration.
///
/// `%set_archincludes includes="-I... $(P4_BOARD_CPPFLAGS)"` ends up in
/// `TARGET_<X>_INCLUDES`, which a consumer puts on its compile line as it is.
/// Only the `-I` forms name directories, so `collect_arch_decls` keeps only
/// those; this reads the rest, in the variable scope of the declaration, so a
/// board define selected by an included `board.mk` is not lost. `content` must
/// be the text `scope` was built from. The second value lists tokens that could
/// not be turned into a define or an option, as `unresolved` include tokens.
#[must_use]
pub(crate) fn collect_arch_flag_decls(
    content: &str,
    scope: &VarScope,
) -> (Vec<ArchIncludeDecl>, Vec<String>) {
    let mut decls = Vec::new();
    let mut unresolved = Vec::new();
    for (line, body) in directive_bodies_at(content, "%set_archincludes") {
        let (Some(mainmmake), Some(modname), Some(tag)) = (
            arg_value(&body, "mainmmake"),
            arg_value(&body, "modname"),
            arg_value(&body, "arch"),
        ) else {
            continue;
        };
        let pri = arg_value(&body, "pri")
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(u32::MAX);
        let includes = arg_value_quoted(&body, "includes")
            .unwrap_or_else(|| "-I$(SRCDIR)/$(CURDIR)".to_owned());
        let mut tokens = Vec::new();
        expand_scoped_tokens(&includes, scope, line, 8, &mut Vec::new(), &mut tokens);

        let mut flags = Vec::new();
        let mut expect_path = false;
        for token in tokens {
            if expect_path {
                expect_path = false;
            } else if SEPARATE_FLAGS.contains(&token.as_str()) {
                expect_path = true;
            } else if !token.starts_with("-I") {
                flags.push(token);
            }
        }
        let set = crate::flags::classify_tokens(&flags);
        for name in &set.undefines {
            unresolved.push(format!("%set_archincludes modname={modname}: -U{name}"));
        }
        for token in &set.skipped {
            unresolved.push(format!("%set_archincludes modname={modname}: {token}"));
        }
        if set.defines.is_empty() && set.compile_options.is_empty() {
            continue;
        }
        decls.push(ArchIncludeDecl {
            mainmmake,
            modname,
            pri,
            tag,
            dir: String::new(),
            defines: set.defines,
            compile_options: set.compile_options,
        });
    }
    (decls, unresolved)
}

/// Returns the body of each occurrence of `directive`, joining continuations.
pub(crate) fn directive_bodies_pub(content: &str, directive: &str) -> Vec<String> {
    directive_bodies(content, directive)
}

/// The same bodies, each with the 0-based line the directive starts on.
///
/// A declaration's flags are positional: `arch/i386-all/hidd/gfx` sets
/// `USER_CFLAGS` three times, once before each `%build_archspecific`, and the
/// file-wide value is whichever assignment happens to win. Reading the flags at
/// the declaration's own line is the only way to give the SSE lane `-msse2` and
/// the AVX lane `-mavx2`.
pub(crate) fn directive_bodies_at(content: &str, directive: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut number = 0usize;
    let mut lines = content.lines();
    while let Some(line) = lines.next() {
        let start = number;
        number += 1;
        let trimmed = line.trim();
        if !trimmed.starts_with(directive) {
            continue;
        }
        let mut body = trimmed.trim_end_matches('\\').to_owned();
        let mut cont = trimmed.ends_with('\\');
        while cont {
            let Some(next) = lines.next() else { break };
            number += 1;
            let t = next.trim();
            cont = t.ends_with('\\');
            body.push(' ');
            body.push_str(t.trim_end_matches('\\').trim());
        }
        out.push((start, body));
    }
    out
}

fn directive_bodies(content: &str, directive: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = content.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if !trimmed.starts_with(directive) {
            continue;
        }
        let mut body = trimmed.trim_end_matches('\\').to_owned();
        let mut cont = trimmed.ends_with('\\');
        while cont {
            let Some(next) = lines.next() else { break };
            let t = next.trim();
            cont = t.ends_with('\\');
            body.push(' ');
            body.push_str(t.trim_end_matches('\\').trim());
        }
        out.push(body);
    }
    out
}

/// Reads `key=value` from a directive body, stopping at whitespace.
pub(crate) fn arg_value(body: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=");
    for tok in body.split_whitespace() {
        if let Some(v) = tok.strip_prefix(needle.as_str())
            && !v.is_empty()
        {
            return Some(v.trim_matches('"').to_owned());
        }
    }
    None
}

/// Reads `key="value with spaces"` from a directive body.
///
/// The match must sit at a word boundary: searching for `files="` as a plain
/// substring also hits `linklibfiles="`, and would then return the wrong
/// argument's value.
pub(crate) fn arg_value_quoted(body: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let mut from = 0usize;
    loop {
        let hit = body[from..].find(needle.as_str())? + from;
        let boundary = hit == 0
            || body[..hit]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        if boundary {
            let start = hit + needle.len();
            let rest = &body[start..];
            let end = rest.find('"')?;
            return Some(rest[..end].to_owned());
        }
        from = hit + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dir(p: &str) -> PathBuf {
        PathBuf::from(p)
    }

    #[test]
    fn resolves_exec_private_includes() {
        // Condensed from rom/exec/mmakefile.src.
        let src = r"
%get_archincludes modname=kernel \
    includeflag=TARGET_KERNEL_INCLUDES maindir=rom/kernel

%get_archincludes modname=exec \
    includeflag=TARGET_EXEC_INCLUDES maindir=$(CURDIR)

PRIV_EXEC_INCLUDES = \
    $(TARGET_EXEC_INCLUDES) \
	-I$(SRCDIR)/rom/exec \
	$(TARGET_KERNEL_INCLUDES) \
	-I$(SRCDIR)/rom/kernel

USER_INCLUDES += $(PRIV_EXEC_INCLUDES) -I$(SRCDIR)/rom/debug
";
        let set = collect_includes(src, &dir("rom/exec"));
        assert!(set.dirs.contains(&"${AROS_SOURCE_DIR}/rom/exec".to_owned()));
        assert!(
            set.dirs
                .contains(&"${AROS_SOURCE_DIR}/rom/kernel".to_owned())
        );
        assert!(
            set.dirs
                .contains(&"${AROS_SOURCE_DIR}/rom/debug".to_owned())
        );
        assert!(set.arch_modules.contains(&"exec".to_owned()));
        assert!(set.arch_modules.contains(&"kernel".to_owned()));
        assert!(
            set.unresolved.is_empty(),
            "unresolved: {:?}",
            set.unresolved
        );
    }

    #[test]
    fn parses_set_archincludes() {
        let src = "\
%set_archincludes mainmmake=kernel-exec maindir=rom/exec \\
  modname=exec pri=7 arch=pc \\
  includes=\"-I$(SRCDIR)/$(CURDIR)\"
";
        let decls = collect_arch_decls(src, &dir("arch/all-pc/exec"));
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].mainmmake, "kernel-exec");
        assert_eq!(decls[0].modname, "exec");
        assert_eq!(decls[0].pri, 7);
        assert_eq!(decls[0].tag, "pc");
        assert_eq!(decls[0].dir, "${AROS_SOURCE_DIR}/arch/all-pc/exec");
    }

    #[test]
    fn handles_curdir_and_relative_forms() {
        let src = "USER_INCLUDES := -I$(SRCDIR)/$(CURDIR)/include -I. -I$(GENINCDIR)\n";
        let set = collect_includes(src, &dir("rom/dos"));
        assert!(
            set.dirs
                .contains(&"${AROS_SOURCE_DIR}/rom/dos/include".to_owned())
        );
        assert!(set.dirs.contains(&"${AROS_SOURCE_DIR}/rom/dos".to_owned()));
        assert!(
            set.dirs
                .contains(&"${CMAKE_BINARY_DIR}/GENINCDIR".to_owned())
        );
    }

    #[test]
    fn objdir_is_the_current_mmake_generated_directory() {
        let src = "CLE_GENROOT := $(OBJDIR)/cle-gen\n\
USER_INCLUDES := -iquote $(CLE_GENROOT) -iquote $(CLE_GENROOT)/broadcom\n\
%build_linklib mmake=example libname=example files=example\n";
        let set = collect_includes(src, &dir("workbench/hidds/v3d"));
        let expected = vec![
            "${CMAKE_BINARY_DIR}/gen/workbench/hidds/v3d/cle-gen",
            "${CMAKE_BINARY_DIR}/gen/workbench/hidds/v3d/cle-gen/broadcom",
        ];
        assert_eq!(set.dirs, expected);

        let scope = crate::make_vars::collect_vars(src);
        let positional = collect_includes_at(src, &scope, 2, &dir("workbench/hidds/v3d"));
        assert_eq!(positional.dirs, expected);
    }

    #[test]
    fn handles_separate_flag_forms() {
        let src = "USER_INCLUDES := -I $(SRCDIR)/rom/a -isystem $(SRCDIR)/rom/b -idirafter $(SRCDIR)/rom/c -iquote $(SRCDIR)/rom/d\n";
        let set = collect_includes(src, &dir("x"));
        assert!(set.dirs.contains(&"${AROS_SOURCE_DIR}/rom/a".to_owned()));
        assert!(set.dirs.contains(&"${AROS_SOURCE_DIR}/rom/b".to_owned()));
        assert!(set.dirs.contains(&"${AROS_SOURCE_DIR}/rom/c".to_owned()));
        assert!(set.dirs.contains(&"${AROS_SOURCE_DIR}/rom/d".to_owned()));
        assert_eq!(set.quote_only, ["${AROS_SOURCE_DIR}/rom/d"]);
        assert_eq!(set.after, ["${AROS_SOURCE_DIR}/rom/c"]);
    }

    #[test]
    fn a_directory_named_with_both_flags_is_not_searched_last() {
        for flags in [
            "-idirafter $(SRCDIR)/a -I$(SRCDIR)/a -idirafter $(SRCDIR)/b",
            "-I$(SRCDIR)/a -idirafter $(SRCDIR)/a -idirafter $(SRCDIR)/b",
        ] {
            let set = collect_includes(&format!("USER_INCLUDES := {flags}\n"), &dir("x"));
            assert_eq!(set.dirs, ["${AROS_SOURCE_DIR}/a", "${AROS_SOURCE_DIR}/b"]);
            assert_eq!(set.after, ["${AROS_SOURCE_DIR}/b"]);
        }
    }

    #[test]
    fn a_directory_named_with_both_flags_is_not_quote_only() {
        for flags in [
            "-iquote $(SRCDIR)/a -I$(SRCDIR)/a -iquote $(SRCDIR)/b",
            "-I$(SRCDIR)/a -iquote $(SRCDIR)/a -iquote $(SRCDIR)/b",
        ] {
            let set = collect_includes(&format!("USER_INCLUDES := {flags}\n"), &dir("x"));
            assert_eq!(set.dirs, ["${AROS_SOURCE_DIR}/a", "${AROS_SOURCE_DIR}/b"]);
            assert_eq!(set.quote_only, ["${AROS_SOURCE_DIR}/b"]);
        }
    }

    #[test]
    fn collects_include_flags_from_all_user_flag_bundles() {
        let src = "\
USER_CPPFLAGS := -I$(SRCDIR)/cpp\n\
USER_CFLAGS := -I $(SRCDIR)/c -isystem $(SRCDIR)/system\n";
        let set = collect_includes(src, &dir("x"));
        assert_eq!(
            set.dirs,
            vec![
                "${AROS_SOURCE_DIR}/cpp",
                "${AROS_SOURCE_DIR}/c",
                "${AROS_SOURCE_DIR}/system",
            ]
        );
    }

    #[test]
    fn collects_user_cflags_at_the_declaration_position() {
        let src = "\
USER_CFLAGS := -I$(SRCDIR)/first\n\
%build_module mmake=first modname=first modtype=library files=first\n\
USER_CFLAGS := -I$(SRCDIR)/later\n";
        let scope = crate::make_vars::collect_vars(src);
        let set = collect_includes_at(src, &scope, 1, &dir("x"));
        assert_eq!(set.dirs, vec!["${AROS_SOURCE_DIR}/first"]);
    }

    #[test]
    fn only_standalone_conditional_defines_preserve_frozen_include_paths() {
        let src = "BASE := -I$(SRCDIR)/before\nifeq ($(UNKNOWN),yes)\nBASE += -DOPTION=1\nendif\nFLAGS := $(BASE) -DOTHER\nUSER_CPPFLAGS := $(FLAGS)\nBASE := -I$(SRCDIR)/after\n";
        let collect = |text: &str| {
            let scope =
                crate::make_vars::collect_vars_with_context(text, &crate::TargetContext::default());
            collect_includes_at(text, &scope, text.lines().count(), &dir("x"))
        };
        let set = collect(src);
        assert!(set.unresolved.is_empty(), "{set:?}");
        assert_eq!(set.dirs, vec!["${AROS_SOURCE_DIR}/before"]);
        for changed in [
            src.replace("-DOPTION=1", "-I$(SRCDIR)/maybe"),
            src.replace("-DOPTION=1", "-DVALUE=$(EXTRA)"),
            src.replace("+=", ":="),
            src.replace(":= $(BASE)", ":= -I$(BASE)"),
            src.replace(":= $(BASE)", ":= -iquote $(BASE)"),
            src.replace("FLAGS := $(BASE)", "ALIAS = $(BASE)\nFLAGS := $(ALIAS)"),
        ] {
            assert_eq!(
                collect(&changed).unresolved,
                vec!["$(USER_CPPFLAGS)"],
                "{changed}"
            );
        }
    }

    #[test]
    fn collapses_parent_references() {
        let src = "USER_INCLUDES := -I$(SRCDIR)/$(CURDIR)/../include\n";
        let set = collect_includes(src, &dir("workbench/libs/foo"));
        assert_eq!(set.dirs, vec!["${AROS_SOURCE_DIR}/workbench/libs/include"]);
    }

    #[test]
    fn reports_unresolved_variables_instead_of_guessing() {
        let src = "USER_INCLUDES := -I$(UNKNOWN_EXTERNAL_INCLUDES) -I$(SRCDIR)/rom/ok\n";
        let set = collect_includes(src, &dir("x"));
        assert_eq!(set.dirs, vec!["${AROS_SOURCE_DIR}/rom/ok"]);
        assert_eq!(set.unresolved, vec!["$(UNKNOWN_EXTERNAL_INCLUDES)"]);
    }

    #[test]
    fn self_reference_does_not_recurse() {
        let src = "USER_INCLUDES := -I$(SRCDIR)/a $(USER_INCLUDES)\n";
        let set = collect_includes(src, &dir("x"));
        assert_eq!(set.dirs, vec!["${AROS_SOURCE_DIR}/a"]);
    }

    #[test]
    fn passes_target_parameters_through_as_cmake_vars() {
        let src = "USER_INCLUDES := -I$(SRCDIR)/arch/$(CPU)-$(ARCH)/include\n";
        let set = collect_includes(src, &dir("x"));
        assert_eq!(
            set.dirs,
            vec!["${AROS_SOURCE_DIR}/arch/${AROS_TARGET_CPU}-${AROS_TARGET_PLATFORM}/include"]
        );
    }

    #[test]
    fn resolves_all_supported_target_parameters_in_include_paths() {
        let src = "USER_INCLUDES := -I$(SRCDIR)/arch/$(AROS_TARGET_ARCH)-$(AROS_TARGET_VARIANT)-$(AROS_TARGET_CPU32)-$(AROS_TARGET_ICONSET)\n";
        let set = collect_includes(src, &dir("x"));
        assert_eq!(
            set.dirs,
            [
                "${AROS_SOURCE_DIR}/arch/${AROS_TARGET_PLATFORM}-${AROS_TARGET_VARIANT}-${AROS_TARGET_CPU32}-${AROS_TARGET_ICONSET}"
            ]
        );
        assert!(set.unresolved.is_empty());
    }

    #[test]
    fn guition_kernel_defines_match_native_make_for_both_panels() {
        let root = std::path::PathBuf::from(std::env::var_os("AROS_TEST_SOURCE_ROOT").unwrap());
        let arch = root.join("arch/riscv-esp32p4");
        let board = std::fs::read_to_string(arch.join("board/board.mk")).unwrap();
        let kernel = std::fs::read_to_string(arch.join("kernel/mmakefile.src")).unwrap();
        let include = "include $(SRCDIR)/arch/riscv-esp32p4/board/board.mk";
        assert_eq!(kernel.matches(include).count(), 1);
        let joined = crate::parser::join_continuations(&kernel.replace(include, &board));
        for panel in ["v1", "v2"] {
            let name = format!("jc1060p470c-{panel}");
            let output = std::process::Command::new(crate::testing::gnu_make())
                .current_dir(&arch)
                .args([
                    "-s",
                    "-f",
                    "board/board.mk",
                    "--eval=probe:;@echo $(P4_BOARD_CPPFLAGS)",
                    "probe",
                ])
                .arg(format!("P4_BOARD={name}"))
                .args(["P4_FLASH_LAYOUT=factory", "P4_BOARD_FLASH_MIB=16", "TOP="])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let expected = String::from_utf8(output.stdout)
                .unwrap()
                .split_whitespace()
                .map(|arg| arg.strip_prefix("-D").unwrap().to_owned())
                .collect::<Vec<_>>();
            assert!(expected.contains(&format!("P4_JC1060_PANEL_{}=1", panel.to_uppercase())));
            let context = crate::TargetContext {
                variant: Some("smp".into()),
                make_variables: [
                    ("P4_BOARD".into(), name),
                    ("P4_FLASH_LAYOUT".into(), "factory".into()),
                    ("P4_BOARD_FLASH_MIB".into(), "16".into()),
                ]
                .into(),
                ..crate::TargetContext::default()
            };
            let (scope, _) = crate::make_vars::collect_vars_impl(&joined, Some(&context));
            let (decls, unresolved) = collect_arch_flag_decls(&joined, &scope);
            assert!(unresolved.is_empty(), "{unresolved:?}");
            assert_eq!(decls.len(), 1);
            assert_eq!(decls[0].defines, expected);
        }
    }

    const BOARD_DECLARATION: &str = r#"
P4_BOARD ?= fixture
ifeq ($(P4_BOARD),fixture)
P4_BOARD_CPPFLAGS := -DP4_BOARD_FIXTURE=1
endif

%set_archincludes mainmmake=kernel-kernel maindir=rom/kernel \
  modname=kernel pri=10 arch=esp32p4-riscv \
  includes="-I$(SRCDIR)/$(CURDIR) $(P4_BOARD_CPPFLAGS)"
"#;

    #[test]
    fn an_arch_include_declaration_keeps_the_defines_its_variables_resolve_to() {
        // The contract selects the board; without it the conditional that
        // defines the flag cannot be decided, and the token is reported.
        let undecided = crate::make_vars::collect_vars(BOARD_DECLARATION);
        let (none, reported) = collect_arch_flag_decls(BOARD_DECLARATION, &undecided);
        assert!(none.is_empty());
        assert_eq!(
            reported,
            ["%set_archincludes modname=kernel: $(P4_BOARD_CPPFLAGS)"]
        );

        let context = crate::TargetContext {
            make_variables: [("P4_BOARD".to_owned(), "fixture".to_owned())].into(),
            ..crate::TargetContext::default()
        };
        let (scope, _) = crate::make_vars::collect_vars_impl(BOARD_DECLARATION, Some(&context));
        let (decls, unresolved) = collect_arch_flag_decls(BOARD_DECLARATION, &scope);
        assert!(unresolved.is_empty(), "{unresolved:?}");
        assert_eq!(decls.len(), 1);
        let decl = &decls[0];
        assert_eq!(decl.modname, "kernel");
        assert_eq!(decl.tag, "esp32p4-riscv");
        assert_eq!(decl.pri, 10);
        assert_eq!(decl.defines, ["P4_BOARD_FIXTURE=1"]);
        assert!(decl.dir.is_empty() && decl.compile_options.is_empty());
        // The directory half is untouched by the flag half.
        let dirs = collect_arch_decls(BOARD_DECLARATION, &dir("arch/riscv-esp32p4/kernel"));
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].dir, "${AROS_SOURCE_DIR}/arch/riscv-esp32p4/kernel");
        assert!(dirs[0].defines.is_empty());
    }

    #[test]
    fn a_declaration_with_only_directories_adds_no_flag_declaration() {
        let text = "%set_archincludes mainmmake=k maindir=rom/k modname=kernel pri=1 \\\n  arch=x includes=\"-I$(SRCDIR)/$(CURDIR) -isystem $(SRCDIR)/other\"\n";
        let scope = crate::make_vars::collect_vars(text);
        let (decls, unresolved) = collect_arch_flag_decls(text, &scope);
        assert!(
            decls.is_empty() && unresolved.is_empty(),
            "{decls:?} {unresolved:?}"
        );
    }

    #[test]
    fn an_unusable_token_is_reported_instead_of_dropped() {
        let text = "%set_archincludes mainmmake=k maindir=rom/k modname=kernel pri=1 \\\n  arch=x includes=\"-I$(SRCDIR)/$(CURDIR) $(UNKNOWN_FLAGS) -DKEPT -UGONE -Wl,--gc-sections\"\n";
        let scope = crate::make_vars::collect_vars(text);
        let (decls, unresolved) = collect_arch_flag_decls(text, &scope);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].defines, ["KEPT"]);
        assert!(
            unresolved
                .iter()
                .any(|item| item.ends_with("$(UNKNOWN_FLAGS)"))
        );
        assert!(unresolved.iter().any(|item| item.ends_with("-UGONE")));
        assert!(
            unresolved
                .iter()
                .any(|item| item.ends_with("-Wl,--gc-sections"))
        );
        assert!(
            unresolved
                .iter()
                .all(|item| item.contains("modname=kernel"))
        );
    }
}

#[test]
fn configured_developer_paths_preserve_search_order() {
    let set = collect_includes(
        "USER_INCLUDES := -I$(AROS_CONTRIB_INCLUDES) -I$(AROS_DEVELOPER)/include\n",
        Path::new("x"),
    );
    assert_eq!(
        set.dirs,
        [
            "${AROS_DEVELOPER_SDK_DIR}/Extras/include",
            "${AROS_DEVELOPER_DIR}/include"
        ]
    );
    assert!(set.unresolved.is_empty());
}
