//! Include paths a fragment computes from its own location.
//!
//! A shared configuration fragment may include siblings through a directory
//! variable it sets itself, so that it also works when read outside the build:
//!
//! ```text
//! STACK_BSDSOCKET := $(SRCDIR)/workbench/network/stacks/AROSTCP/bsdsocket
//! STACK_CFG_DIR := $(if $(wildcard $(STACK_BSDSOCKET)/stack.cfg),$(STACK_BSDSOCKET)/,$(dir $(lastword $(MAKEFILE_LIST))))
//! include $(STACK_CFG_DIR)conf/group-resolver.cfg
//! ```
//!
//! Such a path is resolved here, and only here, with a deliberately tiny
//! evaluator: unconditional `:=` assignments made earlier in the same
//! fragment, `$(SRCDIR)`, and the functions `dir`, `lastword`, `if` and
//! `wildcard` over in-tree paths, with `MAKEFILE_LIST` ending in the fragment
//! being read. Anything else leaves the include unresolved. The result is
//! handed back as a literal `$(SRCDIR)/...` path, so the ordinary local
//! candidate and containment rules still decide whether it may be read.

use std::collections::BTreeMap;
use std::path::Path;

/// Maximum nesting of Make references while evaluating one path.
const MAX_DEPTH: usize = 16;

/// Resolves `include_path`, appearing in `fragment` (the text read so far,
/// before the include line), to a literal `$(SRCDIR)/...` path.
pub(super) fn resolve(
    include_path: &str,
    fragment: &str,
    fragment_path: &Path,
    root: &Path,
) -> Option<String> {
    let locals = top_level_simple_assignments(fragment)?;
    let evaluator = Evaluator {
        locals: &locals,
        fragment_path,
        root,
    };
    let expanded = evaluator.expand(include_path.trim(), MAX_DEPTH)?;
    if expanded.contains('$') || expanded.split_whitespace().count() != 1 {
        return None;
    }
    let relative = Path::new(&expanded).strip_prefix(root).ok()?;
    let relative = relative.to_str()?;
    (!relative.is_empty()).then(|| format!("$(SRCDIR)/{relative}"))
}

/// Collects `NAME := value` assignments outside any conditional.
///
/// A name assigned in any other way, or inside a conditional, is recorded as
/// unknown, so a later reference cannot see a value Make might not have.
fn top_level_simple_assignments(fragment: &str) -> Option<BTreeMap<String, Option<String>>> {
    let mut locals = BTreeMap::new();
    let mut depth = 0usize;
    let mut pending = String::new();
    for physical in fragment.lines() {
        let trimmed = physical.trim_end();
        if let Some(head) = trimmed.strip_suffix('\\') {
            pending.push_str(head);
            pending.push(' ');
            continue;
        }
        pending.push_str(trimmed);
        let line = std::mem::take(&mut pending);
        let code = line.split('#').next().unwrap_or("").trim();
        if code.is_empty() || line.starts_with('\t') {
            continue;
        }
        let word = code.split_whitespace().next().unwrap_or("");
        match word {
            "ifeq" | "ifneq" | "ifdef" | "ifndef" => {
                depth += 1;
                continue;
            }
            "endif" => {
                depth = depth.checked_sub(1)?;
                continue;
            }
            "else" => continue,
            _ => {}
        }
        let Some((name, operator, value)) = split_assignment(code) else {
            continue;
        };
        let known = depth == 0 && operator == ":=";
        locals.insert(name.to_owned(), known.then(|| value.to_owned()));
    }
    Some(locals)
}

fn split_assignment(line: &str) -> Option<(&str, &str, &str)> {
    let (at, operator) = ["::=", ":=", "+=", "?=", "="]
        .into_iter()
        .filter_map(|operator| line.find(operator).map(|at| (at, operator)))
        .min_by_key(|(at, _)| *at)?;
    let name = line[..at].trim();
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    valid.then(|| (name, operator, line[at + operator.len()..].trim()))
}

struct Evaluator<'a> {
    locals: &'a BTreeMap<String, Option<String>>,
    fragment_path: &'a Path,
    root: &'a Path,
}

impl Evaluator<'_> {
    fn expand(&self, text: &str, depth: usize) -> Option<String> {
        let depth = depth.checked_sub(1)?;
        let mut output = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("$(") {
            output.push_str(&rest[..start]);
            let close = matching_close(rest, start + 1)?;
            output.push_str(&self.reference(&rest[start + 2..close], depth)?);
            rest = &rest[close + 1..];
        }
        if rest.contains('$') {
            return None;
        }
        output.push_str(rest);
        Some(output)
    }

    fn reference(&self, inner: &str, depth: usize) -> Option<String> {
        if let Some(arguments) = inner.strip_prefix("if ") {
            let [condition, then, otherwise] = split_arguments::<3>(arguments)?;
            let condition = self.expand(condition.trim(), depth)?;
            return if condition.trim().is_empty() {
                self.expand(otherwise.trim(), depth)
            } else {
                self.expand(then.trim(), depth)
            };
        }
        if let Some(argument) = inner.strip_prefix("wildcard ") {
            let path = self.expand(argument.trim(), depth)?;
            return self.wildcard(&path);
        }
        if let Some(argument) = inner.strip_prefix("dir ") {
            let words = self.expand(argument.trim(), depth)?;
            let mut directories = Vec::new();
            for word in words.split_whitespace() {
                directories.push(
                    word.rfind('/')
                        .map_or_else(|| "./".to_owned(), |at| word[..=at].to_owned()),
                );
            }
            return Some(directories.join(" "));
        }
        if let Some(argument) = inner.strip_prefix("lastword ") {
            let words = self.expand(argument.trim(), depth)?;
            return Some(words.split_whitespace().last().unwrap_or("").to_owned());
        }
        match inner {
            // The fragment being read is the last makefile Make has opened.
            "MAKEFILE_LIST" => Some(self.fragment_path.to_str()?.to_owned()),
            "SRCDIR" => Some(self.root.to_str()?.to_owned()),
            name if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                let value = self.locals.get(name)?.as_ref()?;
                self.expand(value, depth)
            }
            _ => None,
        }
    }

    /// `$(wildcard path)` for one literal path inside the source tree.
    fn wildcard(&self, path: &str) -> Option<String> {
        let path = path.trim();
        if path.is_empty()
            || path.contains(['*', '?', '[', '$'])
            || path.split_whitespace().count() != 1
            || path.split('/').any(|component| component == "..")
            || !Path::new(path).starts_with(self.root)
        {
            return None;
        }
        Some(if Path::new(path).exists() {
            path.to_owned()
        } else {
            String::new()
        })
    }
}

fn matching_close(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, character) in text[open..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits exactly `N` top-level, comma-separated arguments.
fn split_arguments<const N: usize>(text: &str) -> Option<[&str; N]> {
    let mut parts = Vec::with_capacity(N);
    let mut depth = 0usize;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::resolve;
    use crate::testing::TempTree;
    use std::fs;

    fn tree() -> TempTree {
        let tree = TempTree::new();
        fs::create_dir_all(tree.0.join("net/stack/conf")).unwrap();
        fs::write(tree.0.join("net/stack/stack.cfg"), "").unwrap();
        tree
    }

    const SELF_LOCATING: &str = "\
BASE := $(SRCDIR)/net/stack
CFG_DIR := $(if $(wildcard $(BASE)/stack.cfg),$(BASE)/,$(dir $(lastword $(MAKEFILE_LIST))))
";

    #[test]
    fn a_self_locating_directory_variable_resolves_to_a_literal_source_path() {
        let tree = tree();
        let fragment = tree.0.join("net/stack/stack.cfg");
        assert_eq!(
            resolve(
                "$(CFG_DIR)conf/group.cfg",
                SELF_LOCATING,
                &fragment,
                &tree.0
            )
            .as_deref(),
            Some("$(SRCDIR)/net/stack/conf/group.cfg")
        );
    }

    #[test]
    fn the_makefile_list_branch_names_the_fragment_directory() {
        let tree = tree();
        fs::remove_file(tree.0.join("net/stack/stack.cfg")).unwrap();
        let fragment = tree.0.join("net/stack/stack.cfg");
        assert_eq!(
            resolve(
                "$(CFG_DIR)conf/group.cfg",
                SELF_LOCATING,
                &fragment,
                &tree.0
            )
            .as_deref(),
            Some("$(SRCDIR)/net/stack/conf/group.cfg")
        );
    }

    #[test]
    fn conditional_deferred_or_unknown_values_stay_unresolved() {
        let tree = tree();
        let fragment = tree.0.join("net/stack/stack.cfg");
        for text in [
            "ifeq ($(X),y)\nCFG_DIR := $(SRCDIR)/net/stack/\nendif\n",
            "CFG_DIR = $(SRCDIR)/net/stack/\n",
            "CFG_DIR ?= $(SRCDIR)/net/stack/\n",
            "CFG_DIR := $(shell pwd)/\n",
            "CFG_DIR := $(OTHER)/\n",
            "CFG_DIR := $(wildcard $(SRCDIR)/net/*/)\n",
        ] {
            assert_eq!(
                resolve("$(CFG_DIR)conf/group.cfg", text, &fragment, &tree.0),
                None,
                "{text}"
            );
        }
    }

    #[test]
    fn paths_outside_the_source_tree_stay_unresolved() {
        let tree = tree();
        let fragment = tree.0.join("net/stack/stack.cfg");
        assert_eq!(resolve("/etc/group.cfg", "", &fragment, &tree.0), None);
    }
}
