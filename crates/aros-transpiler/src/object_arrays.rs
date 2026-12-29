//! Objects embedded in a module as C byte arrays by hand-written rules.
//!
//! A module can carry a second, separately compiled object as data, for
//! instance a CAMD driver it writes to `DEVS:Midi/` for `camd.library` to
//! `LoadSeg()`. The reference build does this with three ordinary Make rules
//! in a helper directory and no build macro:
//!
//! ```text
//! $(OBJDIR)/%.o : $(SRCDIR)/$(CURDIR)/%.c ... | $(OBJDIR)
//!     %compile_q
//! $(OBJDIR)/<name>_blob.c : $(OBJDIR)/<name>.o | $(OBJDIR)
//!     $(Q)( $(ECHO) "..."; od -An -v -tx1 $< | $(SED) -e '...'; $(ECHO) "..." ) > $@
//! <module objdir>/arch/<name>.bin.o : $(OBJDIR)/<name>_blob.c | ...
//!     %compile_q
//! <aggregate> : <module objdir>/arch/<name>.bin.o
//! ```
//!
//! The last object lands in the module's arch object directory, which
//! `config/make.tmpl` (`build_module_core`) links with
//! `$(wildcard $(<mmake>_OBJDIR)/arch/*.o)`. That directory is
//! `$(OBJDIR)/<defname>`, `<defname>` being `modname` or `modname_flavour`,
//! unless the declaration passes `objdir=`.
//!
//! This collector admits exactly that rule shape: a `%compile_q` pattern rule
//! for a source object, a byte-array recipe made of literal `echo` lines around
//! one fixed `od | sed` pipeline, a `%compile_q` rule for the generated source,
//! and an aggregate that names only such objects. Anything else in a rule that
//! touches these outputs is reported, never guessed.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::dirs::DirVars;
use crate::make_expr::{MakeExprContext, evaluate_make_expr, evaluate_make_list};
use crate::make_vars::{ConditionalTruth, VarScope, strip_make_comment, variable_assignment};

const SOURCE_ALIAS: &str = "${AROS_SOURCE_DIR}";
const GENERATED_ALIAS: &str = "${AROS_BUILD_DIR}/gen";
/// The only conversion admitted, compared after collapsing whitespace. `od`
/// prints sixteen bytes per line as ` xx`; the `sed` expression turns each
/// into `0xxx,`. The engine's WriteObjectArray.cmake reproduces that text.
const OD_PIPELINE: &str = "od -An -v -tx1 $< | $(SED) -e 's/ *\\([0-9a-f][0-9a-f]\\)/0x\\1,/g'";
/// Module macros whose objects include `$(<mmake>_OBJDIR)/arch/*.o`.
const ARCH_OBJECT_MODULE_MACROS: [&str; 3] =
    ["build_module", "build_module_abi", "build_module_library"];

/// The arch object directory of one module declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleObjectDir {
    /// `mmake=` of the declaration.
    pub mmake: String,
    /// `$(<mmake>_OBJDIR)`, lexically normalized, below `${AROS_BUILD_DIR}/gen`.
    pub objdir: String,
}

/// One object embedded as a byte array into another module's arch objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectArrayDecl {
    /// The local aggregate target that names the embedded object.
    pub owner: String,
    /// Source-relative mmakefile path.
    pub file: String,
    /// One-based line of the byte-array rule.
    pub line: usize,
    /// Directory of the embedded object's source, relative to the source root.
    pub directory: String,
    /// Base name of that source, without `.c`.
    pub source: String,
    /// Include directories of the declaring mmakefile, as CMake paths.
    pub includes: Vec<String>,
    /// The generated C file holding the bytes.
    pub array_source: String,
    /// Literal lines written before the bytes.
    pub prefix: Vec<String>,
    /// Literal lines written after the bytes.
    pub suffix: Vec<String>,
    /// The compiled array, inside `<module objdir>/arch/`.
    pub output: String,
    /// The module object directory holding that `arch/` directory.
    pub module_objdir: String,
    /// The module whose link takes the object; empty until the graph binds it.
    pub consumer: String,
    /// Zero-based, continuation-joined lines of the three modelled rules.
    #[serde(skip)]
    pub rule_lines: Vec<usize>,
}

#[derive(Debug, Clone)]
struct Rule {
    line: usize,
    targets: String,
    prerequisites: String,
    order_only: String,
    recipes: Vec<String>,
}

/// Collects the arch object directory of every module declaration in a file.
#[must_use]
pub(crate) fn collect_module_object_dirs(
    joined: &str,
    scope: &VarScope,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
) -> Vec<ModuleObjectDir> {
    let mut out = Vec::new();
    for invocation in crate::parser::macro_invocations(joined) {
        if !ARCH_OBJECT_MODULE_MACROS.contains(&invocation.name.as_str()) {
            continue;
        }
        let context = MakeExprContext::new(scope, dirs, invocation.line, root, rel_dir);
        let evaluate = |raw: &str| evaluate_make_expr(raw, &context).ok();
        let arg = |key: &str| {
            crate::parser::macro_arg(&invocation.args, key)
                .and_then(|raw| evaluate(&raw))
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let (Some(mmake), Some(modname)) = (arg("mmake"), arg("modname")) else {
            continue;
        };
        let objdir = if let Some(explicit) = arg("objdir") {
            explicit
        } else {
            let base = if scope.raw_at("OBJDIR", invocation.line).is_some() {
                match evaluate("$(OBJDIR)") {
                    Some(value) => value.trim().to_owned(),
                    None => continue,
                }
            } else {
                format!("{GENERATED_ALIAS}/{}", path_text(rel_dir))
            };
            let defname = arg("flavour")
                .map_or_else(|| modname.clone(), |flavour| format!("{modname}_{flavour}"));
            format!("{base}/{defname}")
        };
        if let Some(objdir) = normalize(&objdir).filter(|dir| below(dir, GENERATED_ALIAS)) {
            out.push(ModuleObjectDir { mmake, objdir });
        }
    }
    out
}

/// Collects the byte-array embeddings of one mmakefile.
///
/// Returns the declarations and, for reporting, every relevant rule that is
/// outside the admitted shape. Nothing is dropped silently.
#[must_use]
pub(crate) fn collect_object_arrays(
    joined: &str,
    scope: &VarScope,
    states: Option<&[ConditionalTruth]>,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
) -> (Vec<ObjectArrayDecl>, Vec<String>) {
    let directory = path_text(rel_dir);
    let file = if directory.is_empty() {
        "mmakefile.src".to_owned()
    } else {
        format!("{directory}/mmakefile.src")
    };
    let rules = parse_rules(joined);
    let arrays: Vec<&Rule> = rules
        .iter()
        .filter(|rule| {
            rule.recipes.iter().any(|recipe| {
                recipe
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(OD_PIPELINE)
            })
        })
        .collect();
    if arrays.is_empty() {
        return (Vec::new(), Vec::new());
    }
    if let Err(reason) = crate::source_compile_rules::compile_q_template(root) {
        return (
            Vec::new(),
            arrays
                .iter()
                .map(|rule| format!("{file}:{}: {reason}", rule.line + 1))
                .collect(),
        );
    }
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    for rule in arrays {
        match object_array(
            rule, &rules, joined, scope, states, dirs, root, rel_dir, &file,
        ) {
            Ok(found_decl) => found.push(found_decl),
            Err(reason) => skipped.push(format!("{file}:{}: {reason}", rule.line + 1)),
        }
    }
    // An aggregate may name only embedded objects; anything else it builds is
    // outside this model, and so is the aggregate.
    let mut out = Vec::new();
    for (decl, owner_prerequisites) in &found {
        let modelled: BTreeSet<&str> = found
            .iter()
            .filter(|(other, _)| other.owner == decl.owner)
            .map(|(other, _)| other.output.as_str())
            .collect();
        match owner_prerequisites
            .iter()
            .find(|prerequisite| !modelled.contains(prerequisite.as_str()))
        {
            Some(other) => skipped.push(format!(
                "{file}:{}: aggregate `{}` also builds `{other}`, which is not an embedded object",
                decl.line, decl.owner
            )),
            None => out.push(decl.clone()),
        }
    }
    (out, skipped)
}

#[allow(clippy::too_many_arguments)]
fn object_array(
    rule: &Rule,
    rules: &[Rule],
    joined: &str,
    scope: &VarScope,
    states: Option<&[ConditionalTruth]>,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
    file: &str,
) -> Result<(ObjectArrayDecl, Vec<String>), String> {
    let at = |line: usize| MakeExprContext::new(scope, dirs, line, root, rel_dir);
    let list = |raw: &str, line: usize| -> Result<Vec<String>, String> {
        evaluate_make_list(raw, &at(line))
            .map_err(|error| format!("cannot evaluate `{raw}`: {error}"))
            .map(|words| words.iter().filter_map(|word| normalize(word)).collect())
    };
    let unconditional = |rule: &Rule| {
        states
            .and_then(|states| states.get(rule.line).copied())
            .unwrap_or(ConditionalTruth::True)
            == ConditionalTruth::True
    };
    if !unconditional(rule) {
        return Err("byte-array rule is conditional or has unknown line state".into());
    }

    // The byte-array rule: one generated .c from one object.
    let array_source = single(&list(&rule.targets, rule.line)?, "byte-array target")?;
    let local_generated = format!("{GENERATED_ALIAS}/{}", path_text(rel_dir));
    if !below(&array_source, &local_generated) || !has_extension(&array_source, "c") {
        return Err(format!(
            "byte-array target `{array_source}` is not a .c file below {local_generated}"
        ));
    }
    let object = single(&list(&rule.prerequisites, rule.line)?, "byte-array input")?;
    check_order_only(&list(&rule.order_only, rule.line)?, &array_source)?;
    let (prefix, suffix) = byte_array_recipe(&rule.recipes, &at(usize::MAX))?;

    // The input object comes from the file's `%compile_q` pattern rule.
    let (directory, source, includes, pattern_line) = source_object(
        &object,
        rules,
        &list,
        &unconditional,
        (joined, scope),
        root,
        rel_dir,
    )?;

    // The array is compiled into a module's arch object directory.
    let compiles: Vec<&Rule> = rules
        .iter()
        .filter(|candidate| candidate.line != rule.line && !candidate.targets.contains('%'))
        .filter(|candidate| {
            list(&candidate.prerequisites, candidate.line)
                .is_ok_and(|prerequisites| prerequisites.contains(&array_source))
        })
        .collect();
    let [compile] = compiles.as_slice() else {
        return Err(format!(
            "`{array_source}` needs exactly one compile rule, found {}",
            compiles.len()
        ));
    };
    if !unconditional(compile) {
        return Err("array compile rule is conditional or has unknown line state".into());
    }
    let output = single(&list(&compile.targets, compile.line)?, "array object")?;
    if list(&compile.prerequisites, compile.line)? != [array_source.clone()] {
        return Err(format!("`{output}` must depend on `{array_source}` alone"));
    }
    check_order_only(&list(&compile.order_only, compile.line)?, &output)?;
    if compile.recipes != ["%compile_q"] {
        return Err(format!(
            "`{output}` must be built by one plain `%compile_q`"
        ));
    }
    let arch_dir = parent(&output).ok_or("array object has no directory")?;
    let module_objdir = arch_dir
        .strip_suffix("/arch")
        .filter(|dir| below(dir, GENERATED_ALIAS))
        .ok_or_else(|| format!("`{output}` is not in a module's arch object directory"))?
        .to_owned();
    if !has_extension(&output, "o") {
        return Err(format!("array object `{output}` is not a .o file"));
    }

    // A local aggregate names the object, and nothing it does not model.
    let owners: Vec<&Rule> = rules
        .iter()
        .filter(|candidate| {
            list(&candidate.prerequisites, candidate.line)
                .is_ok_and(|prerequisites| prerequisites.contains(&output))
        })
        .collect();
    let [owner_rule] = owners.as_slice() else {
        return Err(format!(
            "`{output}` needs exactly one aggregate target, found {}",
            owners.len()
        ));
    };
    let owner = owner_rule.targets.trim();
    if !unconditional(owner_rule)
        || owner.is_empty()
        || owner.contains(['$', '/', ' ', '%'])
        || !owner_rule.recipes.is_empty()
        || !owner_rule.order_only.trim().is_empty()
    {
        return Err(format!(
            "aggregate of `{output}` must be one literal target without a recipe"
        ));
    }

    let owner_prerequisites = list(&owner_rule.prerequisites, owner_rule.line)?;
    let decl = ObjectArrayDecl {
        owner: owner.to_owned(),
        file: file.to_owned(),
        line: rule.line + 1,
        directory,
        source,
        includes,
        array_source,
        prefix,
        suffix,
        output,
        module_objdir,
        consumer: String::new(),
        rule_lines: vec![pattern_line, rule.line, compile.line],
    };
    Ok((decl, owner_prerequisites))
}

/// Finds the pattern rule that builds `object` and returns the source
/// directory, the source base name and the file's include directories.
type ListFn<'a> = dyn Fn(&str, usize) -> Result<Vec<String>, String> + 'a;

fn source_object(
    object: &str,
    rules: &[Rule],
    list: &ListFn<'_>,
    unconditional: &dyn Fn(&Rule) -> bool,
    (joined, scope): (&str, &VarScope),
    root: &Path,
    rel_dir: &Path,
) -> Result<(String, String, Vec<String>, usize), String> {
    let object_dir = parent(object).ok_or("array input has no directory")?;
    let stem = object
        .rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".o"))
        .filter(|stem| safe_name(stem))
        .ok_or_else(|| format!("array input `{object}` is not a plain .o file"))?;
    let patterns: Vec<&Rule> = rules
        .iter()
        .filter(|rule| {
            list(&rule.targets, rule.line)
                .is_ok_and(|targets| targets == [format!("{object_dir}/%.o")])
        })
        .collect();
    let [pattern] = patterns.as_slice() else {
        return Err(format!(
            "`{object}` needs exactly one `{object_dir}/%.o` pattern rule, found {}",
            patterns.len()
        ));
    };
    if !unconditional(pattern) {
        return Err("object pattern rule is conditional or has unknown line state".into());
    }
    if pattern.recipes != ["%compile_q"] {
        return Err("object pattern rule must be built by one plain `%compile_q`".into());
    }
    check_order_only(
        &list(&pattern.order_only, pattern.line)?,
        &format!("{object_dir}/x"),
    )?;
    let prerequisites = list(&pattern.prerequisites, pattern.line)?;
    let (first, extra) = prerequisites
        .split_first()
        .ok_or("object pattern rule has no source prerequisite")?;
    let source_dir = first
        .strip_suffix("/%.c")
        .and_then(|dir| dir.strip_prefix(&format!("{SOURCE_ALIAS}/")))
        .ok_or_else(|| format!("object pattern source `{first}` is not `<source dir>/%.c`"))?;
    let source_path = root.join(source_dir).join(format!("{stem}.c"));
    if !source_path.is_file() {
        return Err(format!("source `{source_dir}/{stem}.c` does not exist"));
    }
    for header in extra {
        // Header prerequisites only order the compile, which the compiler's
        // own dependency file already does; they must still be real sources.
        let relative = header
            .strip_prefix(&format!("{SOURCE_ALIAS}/"))
            .ok_or_else(|| format!("object prerequisite `{header}` is outside the source tree"))?;
        if header.contains('%') || !root.join(relative).is_file() {
            return Err(format!(
                "object prerequisite `{header}` is not an existing source file"
            ));
        }
    }
    let set = crate::includes::collect_includes_at(joined, scope, pattern.line, rel_dir);
    if !set.unresolved.is_empty() {
        return Err(format!(
            "include path(s) of the object cannot be resolved: {}",
            set.unresolved.join(" ")
        ));
    }
    Ok((
        source_dir.to_owned(),
        stem.to_owned(),
        set.dirs,
        pattern.line,
    ))
}

fn byte_array_recipe(
    recipes: &[String],
    context: &MakeExprContext<'_>,
) -> Result<(Vec<String>, Vec<String>), String> {
    let command = match recipes {
        [command] => command,
        [message, command] if is_message(message) => command,
        _ => {
            return Err(
                "byte-array recipe must be one subshell, optionally after a message".into(),
            );
        }
    };
    let body = command
        .strip_prefix("$(Q)")
        .unwrap_or(command)
        .trim()
        .strip_prefix('(')
        .and_then(|rest| {
            let rest = rest.trim_end();
            let rest = rest.strip_suffix("$@")?.trim_end().strip_suffix('>')?;
            rest.trim_end().strip_suffix(')')
        })
        .ok_or("byte-array recipe must be `( ... ) > $@`")?;
    let mut prefix = Vec::new();
    let mut suffix = Vec::new();
    let mut seen_od = false;
    for part in split_commands(body)? {
        let part = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if part.is_empty() {
            continue;
        }
        if part == OD_PIPELINE {
            if seen_od {
                return Err("byte-array recipe runs `od` twice".into());
            }
            seen_od = true;
            continue;
        }
        let text = part
            .strip_prefix("$(ECHO) \"")
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or_else(|| format!("byte-array recipe command `{part}` is not admitted"))?;
        if text.contains(['"', '\\', '`']) {
            return Err(format!("echo text `{text}` needs shell interpretation"));
        }
        let value = evaluate_make_expr(text, context)
            .map_err(|error| format!("cannot evaluate echo text `{text}`: {error}"))?;
        if value.contains(['$', '`', '\\', '"', '\n']) {
            return Err(format!("echo text `{value}` needs shell interpretation"));
        }
        if seen_od { &mut suffix } else { &mut prefix }.push(value);
    }
    if !seen_od {
        return Err("byte-array recipe has no admitted `od` pipeline".into());
    }
    Ok((prefix, suffix))
}

fn is_message(recipe: &str) -> bool {
    recipe
        .strip_prefix("$(Q)$(ECHO) \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .is_some_and(|text| !text.contains(['"', '`', ';', '>', '|', '\\']))
}

/// Splits a shell list at `;` outside quotes. Make references such as
/// `$(ECHO)` are copied whole; they are expanded before the shell runs.
fn split_commands(body: &str) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '$' && matches!(chars.peek(), Some('<' | '@')) {
            current.push(ch);
            current.extend(chars.next());
            continue;
        }
        if ch == '$' && chars.peek() == Some(&'(') {
            let mut depth = 0usize;
            current.push(ch);
            for inner in chars.by_ref() {
                current.push(inner);
                match inner {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if depth != 0 {
                return Err("byte-array recipe has an unterminated Make reference".into());
            }
            continue;
        }
        match (quote, ch) {
            (None, '"' | '\'') => {
                quote = Some(ch);
                current.push(ch);
            }
            (Some(open), _) if ch == open => {
                quote = None;
                current.push(ch);
            }
            (None, ';') => parts.push(std::mem::take(&mut current)),
            (None, '(' | ')' | '&' | '>' | '<') => {
                return Err(format!("byte-array recipe uses `{ch}` inside the subshell"));
            }
            _ => current.push(ch),
        }
    }
    if quote.is_some() {
        return Err("byte-array recipe has an unterminated quote".into());
    }
    parts.push(current);
    Ok(parts)
}

fn check_order_only(order_only: &[String], target: &str) -> Result<(), String> {
    let directory = parent(target).unwrap_or_default();
    if order_only.iter().all(|entry| *entry == directory) {
        Ok(())
    } else {
        Err(format!(
            "order-only prerequisites of `{target}` must name its own directory"
        ))
    }
}

fn single(words: &[String], what: &str) -> Result<String, String> {
    match words {
        [word] => Ok(word.clone()),
        _ => Err(format!(
            "{what} must be exactly one path, found {}",
            words.len()
        )),
    }
}

/// Scans plain rules: header line, then tab-indented recipe lines.
fn parse_rules(joined: &str) -> Vec<Rule> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut active = false;
    for (line, raw) in joined.lines().enumerate() {
        if let Some(recipe) = raw.strip_prefix('\t') {
            if active {
                if let Some(rule) = rules.last_mut() {
                    let recipe = recipe.trim();
                    if !recipe.is_empty() {
                        rule.recipes.push(recipe.to_owned());
                    }
                }
            }
            continue;
        }
        active = false;
        let clean = strip_make_comment(raw).trim();
        if clean.is_empty()
            || clean.starts_with('%')
            || clean.starts_with('#')
            || variable_assignment(clean).is_some()
            || clean.split_whitespace().next().is_some_and(|word| {
                matches!(
                    word,
                    "include"
                        | "-include"
                        | "sinclude"
                        | "ifeq"
                        | "ifneq"
                        | "ifdef"
                        | "ifndef"
                        | "else"
                        | "endif"
                        | "define"
                        | "endef"
                        | "export"
                        | "override"
                        | "undefine"
                        | "vpath"
                )
            })
        {
            continue;
        }
        let Some(colon) = top_level_colon(clean) else {
            continue;
        };
        let (targets, rest) = (clean[..colon].trim(), &clean[colon + 1..]);
        if rest.starts_with(':') || rest.starts_with('=') {
            continue;
        }
        let (prerequisites, order_only) = rest.split_once('|').unwrap_or((rest, ""));
        rules.push(Rule {
            line,
            targets: targets.to_owned(),
            prerequisites: prerequisites.trim().to_owned(),
            order_only: order_only.trim().to_owned(),
            recipes: Vec::new(),
        });
        active = true;
    }
    rules
}

fn top_level_colon(line: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, ch) in line.char_indices() {
        match ch {
            '(' | '{' => depth += 1,
            ')' | '}' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

/// Resolves `.` and `..` lexically. `None` when a path climbs above its first
/// component, which keeps `${AROS_BUILD_DIR}` and `${AROS_SOURCE_DIR}` fixed.
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." if !parts.is_empty() => {}
            ".." => {
                if parts.len() <= 1 {
                    return None;
                }
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn below(path: &str, root: &str) -> bool {
    path.strip_prefix(root)
        .is_some_and(|rest| rest.len() > 1 && rest.starts_with('/'))
}

fn parent(path: &str) -> Option<String> {
    path.rsplit_once('/').map(|(dir, _)| dir.to_owned())
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+'))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Binds every declaration to the one module whose arch object directory
/// holds its output. Returns a report line for each that matches none or
/// several.
pub fn bind_consumers(
    decls: &mut [ObjectArrayDecl],
    module_dirs: &[ModuleObjectDir],
) -> Vec<String> {
    let mut gaps = Vec::new();
    for decl in decls {
        let matches: BTreeSet<&str> = module_dirs
            .iter()
            .filter(|dir| dir.objdir == decl.module_objdir)
            .map(|dir| dir.mmake.as_str())
            .collect();
        match matches.iter().collect::<Vec<_>>().as_slice() {
            [only] => decl.consumer = (**only).to_owned(),
            other => gaps.push(format!(
                "{}:{}: `{}` is in {}/arch, which {} module declarations use",
                decl.file,
                decl.line,
                decl.output,
                decl.module_objdir,
                other.len()
            )),
        }
    }
    gaps
}

/// One mmakefile's object arrays and module object directories.
pub(crate) struct Scan {
    pub(crate) declarations: Vec<ObjectArrayDecl>,
    pub(crate) skipped: Vec<String>,
    pub(crate) module_dirs: Vec<ModuleObjectDir>,
}

/// Collects both halves of the model from one continuation-joined mmakefile.
pub(crate) fn scan(
    joined: &str,
    scope: &VarScope,
    states: Option<&[ConditionalTruth]>,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
) -> Scan {
    let (declarations, skipped) = collect_object_arrays(joined, scope, states, dirs, root, rel_dir);
    let module_dirs = collect_module_object_dirs(joined, scope, dirs, root, rel_dir);
    Scan {
        declarations,
        skipped,
        module_dirs,
    }
}

impl Scan {
    /// Whether an aggregate is modelled here; this model reports its own
    /// refusals, so the literal-object collector's refusal does not apply.
    pub(crate) fn claims(&self, owner: &str) -> bool {
        self.declarations
            .iter()
            .any(|declaration| declaration.owner == owner)
    }

    /// Removes the modelled rules from the unrepresented generated-file report,
    /// which anchors each rule at its physical line.
    pub(crate) fn drop_claimed_rules(
        &self,
        content: &str,
        joined: &str,
        relative_path: &Path,
        generated_files: &mut Vec<String>,
    ) {
        let (physical_joined, physical_origins) =
            crate::parser::join_continuations_with_origins(content);
        if physical_joined != joined {
            return;
        }
        let claimed: Vec<String> = self
            .declarations
            .iter()
            .flat_map(|declaration| &declaration.rule_lines)
            .filter_map(|line| physical_origins.get(*line))
            .map(|physical| format!("({}:{})", relative_path.display(), physical + 1))
            .collect();
        generated_files.retain(|report| {
            !claimed
                .iter()
                .any(|anchor| report.ends_with(anchor.as_str()))
        });
    }
}

/// Make matches file names case-sensitively; `.C` is C++ to the compiler.
fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|actual| actual == extension)
}

#[cfg(test)]
#[path = "object_arrays_tests.rs"]
mod tests;
