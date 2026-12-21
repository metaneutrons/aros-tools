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
//! Only unconditional simple assignments available before the include are
//! evaluated. The common Make expression evaluator uses the current fragment
//! as the last entry in MAKEFILE_LIST. The caller still applies the ordinary
//! rules for reading local configuration fragments.

use crate::dirs::DirVars;
use crate::make_vars::collect_vars;
use crate::{evaluate_make_expr, MakeExprContext};
use std::collections::BTreeMap;
use std::path::{Component, Path};

/// A parent mmakefile can contain recipes and arbitrary Make code. Resolve
/// only includes rooted in one local, unconditional simple assignment. The
/// assignment prefix and include expression both pass through the bounded
/// Make evaluator, then the resulting path is constrained to the source root.
/// Do not infer bindings across an unmodelled directive.
pub(super) fn resolve_parent(
    include: &str,
    prefix: &str,
    source: &Path,
    root: &Path,
    curdir: &Path,
) -> Option<String> {
    let variable = include.trim().strip_prefix("$(")?.split_once(")/")?.0;
    if matches!(variable, "SRCDIR" | "CURDIR" | "TOP")
        || !crate::make_vars::is_scoped_variable_name(variable)
    {
        return None;
    }

    let relative = evaluate_path(include, prefix, source, root, curdir, true)?;
    // Only the current directory can own a local inventory. Shared literal
    // configuration files still pass through the normal source-root policy.
    if let Ok(local) = Path::new(&relative).strip_prefix(curdir) {
        return Some(format!("$(SRCDIR)/$(CURDIR)/{}", local.to_str()?));
    }
    Some(format!("$(SRCDIR)/{relative}"))
}

/// Resolves an include in a fragment to a literal source-relative path.
pub(super) fn resolve(
    include_path: &str,
    fragment: &str,
    fragment_path: &Path,
    root: &Path,
    curdir: &Path,
) -> Option<String> {
    let relative_fragment = fragment_path.strip_prefix(root).ok()?;
    let relative = evaluate_path(
        include_path,
        fragment,
        relative_fragment,
        root,
        curdir,
        false,
    )?;
    Some(format!("$(SRCDIR)/{relative}"))
}

fn evaluate_path(
    include_path: &str,
    fragment: &str,
    source: &Path,
    root: &Path,
    curdir: &Path,
    parent: bool,
) -> Option<String> {
    let makefile = format!(
        "${{AROS_SOURCE_DIR}}/{}",
        source.to_str().filter(|s| !s.is_empty())?
    );
    let scope = collect_vars("");
    let dirs = DirVars::default();
    let context = MakeExprContext::new(&scope, &dirs, 0, root, curdir);
    let context = if parent {
        context
    } else {
        context.with_literal_source_wildcards()
    };
    let mut locals = BTreeMap::new();
    let evaluate = |raw: &str, locals: &BTreeMap<String, Option<String>>| {
        let lookup = |name: &str| match name {
            "MAKEFILE_LIST" => Some(makefile.clone()),
            name => locals.get(name).cloned().flatten(),
        };
        evaluate_make_expr(raw, &context.with_lookup(&lookup)).ok()
    };
    for (name, value) in top_level_simple_assignments(fragment, parent)? {
        let expanded = value
            .and_then(|raw| evaluate(&raw, &locals))
            .filter(|value| !value.replace("${AROS_SOURCE_DIR}", "").contains('$'));
        locals.insert(name, expanded);
    }

    let expanded = evaluate(include_path.trim(), &locals)?;
    let relative = expanded.strip_prefix("${AROS_SOURCE_DIR}/")?;
    let path = Path::new(relative);
    if relative.is_empty()
        || relative.contains('$')
        || relative.contains(char::is_whitespace)
        || path.is_absolute()
        || path.components().any(|part| part == Component::ParentDir)
    {
        return None;
    }
    Some(relative.to_owned())
}

/// Collects `NAME := value` assignments outside any conditional.
///
/// A name assigned in any other way, or inside a conditional, is recorded as
/// unknown, so a later reference cannot see a value Make might not have.
fn top_level_simple_assignments(
    fragment: &str,
    parent: bool,
) -> Option<Vec<(String, Option<String>)>> {
    let mut assignments = Vec::new();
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
        let code = super::strip_make_comment(&line).trim();
        if parent && line.starts_with('\t') {
            return None;
        }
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
            "include" | "-include" | "sinclude" if parent => {
                assignments.clear();
                continue;
            }
            "else" if depth > 0 => continue,
            _ => {}
        }
        let Some((name, operator, value)) = split_assignment(code) else {
            if parent {
                return None;
            }
            continue;
        };
        let known = depth == 0 && operator == ":=";
        assignments.push((name.to_owned(), known.then(|| value.to_owned())));
    }
    (!parent || (depth == 0 && pending.is_empty())).then_some(assignments)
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

#[cfg(test)]
mod tests {
    use super::resolve;
    use crate::testing::TempTree;
    use std::fs;
    use std::path::Path;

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
                &tree.0,
                Path::new("")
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
                &tree.0,
                Path::new("")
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
                resolve(
                    "$(CFG_DIR)conf/group.cfg",
                    text,
                    &fragment,
                    &tree.0,
                    Path::new("")
                ),
                None,
                "{text}"
            );
        }
    }

    #[test]
    fn simple_assignments_keep_the_value_at_their_declaration() {
        let tree = tree();
        let fragment = tree.0.join("net/stack/stack.cfg");
        let text = "\
BASE := $(SRCDIR)/net
CFG_DIR := $(addsuffix /stack/,$(BASE))
BASE := $(SRCDIR)/elsewhere
";
        assert_eq!(
            resolve(
                "$(CFG_DIR)conf/group.cfg",
                text,
                &fragment,
                &tree.0,
                Path::new("")
            )
            .as_deref(),
            Some("$(SRCDIR)/net/stack/conf/group.cfg")
        );
    }

    #[test]
    fn paths_outside_the_source_tree_stay_unresolved() {
        let tree = tree();
        let fragment = tree.0.join("net/stack/stack.cfg");
        assert_eq!(
            resolve("/etc/group.cfg", "", &fragment, &tree.0, Path::new("")),
            None
        );
    }
}
