//! Static source inventories declared by a fetched port.
use super::{owns_fetched_source, TargetContext};
use crate::{
    ast::PythonOutputsDecl,
    dirs::DirVars,
    fetch::FetchDecl,
    make_expr::{MakeExprContext, MAX_LIST_ITEMS, MAX_VALUE_BYTES},
    make_vars::{collect_port_scope, ConditionalTruth, VarScope},
    parser::{join_continuations, macro_arg, Invocation, META_RULE_RE},
    recipe_generators::Recipes,
    sources::EvaluatedSources,
};
use regex::Regex;
use std::{collections::BTreeSet, path::Path, sync::LazyLock};

// Parse a literal range selection, quoted hexadecimal identifiers and quote
// removal. No stage is executed, and no input is compiled as a regex.
static SELECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"^([a-zA-Z_][a-zA-Z_0-9]*) *:= *\$\(shell \$\(SED\) -n "#,
        r#""/\^([a-zA-Z_][a-zA-Z_0-9]*) = \\\[\/,/\^\\\]/p" "#,
        r#"(\$\([a-zA-Z_][a-zA-Z_0-9]*\)/[a-zA-Z0-9_./+-]+) "#,
        r#"\| grep -o "'([a-zA-Z_][a-zA-Z_0-9]*)\[0-9a-f\]\*'" \| tr -d "'"\)$"#,
    ))
    .unwrap()
});

fn quoted_list(body: &str, key: &str, prefix: &str) -> Option<Vec<String>> {
    let start = format!("{key} = [");
    let mut lines = body.lines();
    // sed starts at the first matching prefix, even if it is not a
    // supported literal declaration. Never skip ahead to a later array.
    if lines.find(|l| l.starts_with(&start))? != start {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut items = Vec::new();
    for line in lines.by_ref() {
        if line == "]" {
            return (!items.is_empty() && !lines.any(|l| l.starts_with(&start))).then_some(items);
        }
        let item = line.trim().strip_prefix('\'')?.strip_suffix("',")?;
        let digits = item.strip_prefix(prefix)?;
        if digits.is_empty()
            || !digits
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
            || !seen.insert(item)
            || items.len() >= MAX_LIST_ITEMS
        {
            return None;
        }
        items.push(item.to_owned());
    }
    None
}

pub(super) fn expand_manifest(
    body: &mut String,
    target: &TargetContext,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
    fetches: &[FetchDecl],
) -> bool {
    if !body.contains("$(shell $(SED)") {
        return false;
    }
    let mut lines = body
        .lines()
        .enumerate()
        .filter_map(|(i, l)| SELECT.captures(l).map(|cap| (i, l, cap)));
    let Some((index, line, cap)) = lines.next() else {
        return false;
    };
    if lines.next().is_some()
        || index > 0
            && body
                .lines()
                .nth(index - 1)
                .is_some_and(|s| s.trim_end().ends_with('\\'))
    {
        return false;
    }
    let joined = join_continuations(body);
    let Some(position) = joined.lines().position(|l| l == line) else {
        return false;
    };
    let (scope, states) = collect_port_scope(&joined, target, dirs);
    if scope.is_known_local("SED") || states.get(position) != Some(&ConditionalTruth::True) {
        return false;
    }
    let context = MakeExprContext::new(&scope, dirs, position, root, rel_dir).without_filesystem();
    let Ok(path) = crate::evaluate_make_expr(&cap[3], &context) else {
        return false;
    };
    let Some(relative) = path.strip_prefix("${AROS_PORTS_DIR}/") else {
        return false;
    };
    if !relative.split('/').all(crate::dirs::literal_path_component)
        || !owns_fetched_source(&path, fetches)
    {
        return false;
    }
    let Some(ports) = dirs.materialized_path("AROS_PORTS_DIR") else {
        return false;
    };
    let Ok(Some((_, bytes))) =
        aros_common::measure_regular_file_bounded(&ports.join(relative), MAX_VALUE_BYTES as u64)
    else {
        return false;
    };
    let Some(items) = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| quoted_list(text, &cap[2], &cap[4]))
    else {
        return false;
    };
    let replacement = format!("{} := {}", &cap[1], items.join(" "));
    let start = body
        .split_inclusive('\n')
        .take(index)
        .map(str::len)
        .sum::<usize>();
    body.replace_range(start..start + line.len(), &replacement);
    true
}

const GENERATED: &str = "${AROS_BUILD_DIR}/gen/";

pub(super) fn is_generated(s: &str) -> bool {
    s.starts_with(GENERATED)
}

/// The generated files a source list names. A generated C++ source is
/// published as `.cpp`, as Mesa's do.
fn generated_files(sources: &EvaluatedSources) -> Vec<String> {
    let named = |stems: &[String], extension: &str| {
        stems
            .iter()
            .filter(|stem| is_generated(stem))
            .map(|stem| format!("{stem}.{extension}"))
            .collect::<Vec<_>>()
    };
    let mut files = named(&sources.c, "c");
    files.extend(named(&sources.cxx, "cpp"));
    files
}

pub enum RejectedInventory {
    Cold(String),
    Incomplete,
}

/// A partial plain list cannot stand in for a rejected mixed port. Use the
/// aligned scope only to identify the fetch needed for a second pass.
pub fn rejected_inventory(
    paths: &crate::includes::ImportedPaths<'_>,
    inv: &Invocation,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
) -> Option<RejectedInventory> {
    let (scope, line, owners) = paths.diagnostic_scope(inv.line)?;
    let ctx = MakeExprContext::new(scope, dirs, line, root, rel_dir).without_filesystem();
    let sources =
        crate::sources::evaluate_macro_sources(&inv.args, &scope.snapshot(line), &ctx).ok()?;
    if !sources.c.iter().any(|s| is_generated(s)) {
        return None;
    }
    let stem = sources.c.iter().find(|s| owns_fetched_source(s, owners))?;
    let path = stem.strip_prefix("${AROS_PORTS_DIR}/")?;
    if !path.split('/').all(crate::dirs::literal_path_component)
        || dirs
            .materialized_path("AROS_PORTS_DIR")
            .is_some_and(|base| base.join(format!("{path}.c")).try_exists().unwrap_or(true))
    {
        return Some(RejectedInventory::Incomplete);
    }
    Some(RejectedInventory::Cold(format!("{stem}.c")))
}

/// A metatarget whose recipe runs generators in a form that is not understood.
pub struct RejectedRecipe {
    pub metatarget: String,
    pub consumer: String,
    pub reason: String,
}

/// Native output declarations are inventory evidence, never authority to
/// execute a recipe. The CMake producer gate remains independent.
pub struct Inventory<'a> {
    pub joined: &'a str,
    pub states: &'a [ConditionalTruth],
    pub scope: &'a VarScope,
    pub root: &'a Path,
    pub rel_dir: &'a Path,
    pub dirs: &'a DirVars,
    pub fetches: &'a [FetchDecl],
}

impl Inventory<'_> {
    const fn context(&self, line: usize) -> MakeExprContext<'_> {
        MakeExprContext::new(self.scope, self.dirs, line, self.root, self.rel_dir)
            .without_filesystem()
    }

    /// Metatargets the active `#MM` lines of `owner` lead to, also through
    /// other metatargets of this file. A metatarget that builds something
    /// itself ends the search: what it needs is its own affair.
    fn prerequisites(&self, owner: &str) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        let mut open = vec![owner];
        while let Some(name) = open.pop() {
            for (line, _) in self
                .joined
                .lines()
                .zip(self.states)
                .filter(|(_, state)| **state == ConditionalTruth::True)
            {
                let Some(rule) = META_RULE_RE.captures(line).filter(|c| &c[1] == name) else {
                    continue;
                };
                for next in rule.get(2).unwrap().as_str().split_whitespace() {
                    if next != owner && found.insert(next) && !self.is_built(next) {
                        open.push(next);
                    }
                }
            }
        }
        found
    }

    /// Whether a build macro of this file declares `name`.
    fn is_built(&self, name: &str) -> bool {
        self.joined
            .lines()
            .filter(|line| line.starts_with("%build_"))
            .any(|line| macro_arg(line, "mmake").as_deref() == Some(name))
    }

    /// The generator groups the metatarget of `inv` depends on, and why a
    /// recipe that runs generators could not be read. A listed source which
    /// none of them makes is Make's own business: the file rule of the same
    /// mmakefile makes it, so the group with that rule is needed as well.
    pub fn groups(
        &self,
        inv: &Invocation,
        sources: &EvaluatedSources,
        recipes: &Recipes<'_>,
        rust: Option<&crate::rust_rules::Plan>,
    ) -> (Vec<PythonOutputsDecl>, Vec<RejectedRecipe>) {
        let mut groups = Vec::new();
        let mut rejected = Vec::new();
        let Some(owner) = macro_arg(&inv.args, "mmake") else {
            return (groups, rejected);
        };
        for name in self.prerequisites(&owner) {
            if rust.is_some_and(|plan| plan.aggregates.contains_key(name)) {
                continue;
            }
            match recipes.group(name) {
                Some(Ok(mut group)) => {
                    group.consumers.push(owner.clone());
                    groups.push(group);
                }
                Some(Err(reason)) => rejected.push(RejectedRecipe {
                    metatarget: name.to_owned(),
                    consumer: owner.clone(),
                    reason,
                }),
                None => {}
            }
        }
        for file in generated_files(sources) {
            let made_by_rust =
                rust.is_some_and(|plan| plan.rules.iter().any(|rule| rule.outputs.contains(&file)));
            if made_by_rust
                || groups
                    .iter()
                    .any(|group| group.files().any(|made| made == file))
            {
                continue;
            }
            if let Some(mut group) = recipes.group_making(&file) {
                group.consumers.push(owner.clone());
                groups.push(group);
            }
        }
        (groups, rejected)
    }

    pub fn generated(
        &self,
        inv: &Invocation,
        sources: &EvaluatedSources,
        rust: Option<&crate::rust_rules::Plan>,
        groups: &[PythonOutputsDecl],
    ) -> Option<Vec<String>> {
        let required = generated_files(sources);
        if required.is_empty() {
            return Some(Vec::new());
        }
        let mut fetched = sources
            .c
            .iter()
            .chain(&sources.cxx)
            .any(|s| owns_fetched_source(s, self.fetches));
        if sources
            .objc
            .iter()
            .chain(&sources.asm)
            .any(|s| is_generated(s))
            || inv.name != "build_linklib"
            || !sources.diagnostics.is_empty()
            || !sources.deferred_wildcards.is_empty()
            || !sources.c.iter().all(|s| self.verify_c_stem(s))
            || !sources.cxx.iter().all(|stem| {
                if let Some(path) = stem.strip_prefix(GENERATED) {
                    return path.split('/').all(crate::dirs::literal_path_component);
                }
                ["cpp", "cc", "cxx"]
                    .iter()
                    .any(|ext| self.verify_input(&format!("{stem}.{ext}")))
            })
        {
            return None;
        }
        let owner = macro_arg(&inv.args, "mmake")?;
        let deps = self.prerequisites(&owner);
        let mut grouped = BTreeSet::new();
        // A generated-only archive needs a validated producer with an
        // actual fetched input and an active aggregate edge to this owner.
        if let Some(plan) = rust {
            for rule in &plan.rules {
                for file in rule.outputs.iter().filter(|f| required.contains(f)) {
                    if !rule.inputs.iter().any(|input| {
                        owns_fetched_source(input, self.fetches) && self.verify_input(input)
                    }) || !deps.iter().any(|dep| {
                        plan.aggregates
                            .get(*dep)
                            .is_some_and(|files| files.contains(file))
                    }) || !grouped.insert(file.clone())
                    {
                        return None;
                    }
                    fetched = true;
                }
            }
        }
        let mut outputs = std::collections::BTreeMap::new();
        for group in groups {
            for file in group.files() {
                if outputs.insert(file, group.owner.clone()).is_some() {
                    return None;
                }
            }
            fetched = true;
        }
        let mut aggregate = Vec::new();
        let lines = self.joined.lines().collect::<Vec<_>>();
        for (index, line) in lines.iter().enumerate() {
            if line.starts_with(['#', '\t'])
                || self.states.get(index) != Some(&ConditionalTruth::True)
            {
                continue;
            }
            let Some((name, rhs)) = line.split_once(':') else {
                continue;
            };
            if rhs.starts_with('=') || rhs.trim().is_empty() {
                continue;
            }
            let name = name.trim();
            let has_recipe = lines
                .get(index + 1)
                .is_some_and(|next| next.starts_with('\t'));
            if !has_recipe && deps.contains(name) {
                for file in crate::evaluate_make_list(rhs, &self.context(index)).ok()? {
                    if file.strip_suffix(".c").is_some() {
                        aggregate.push((file, name));
                    }
                }
            }
        }
        if !fetched {
            return None;
        }
        for (file, provider) in aggregate {
            if grouped.contains(&file)
                && outputs
                    .insert(file, provider.to_owned())
                    .is_some_and(|previous| previous != provider)
            {
                return None;
            }
        }
        required
            .iter()
            .map(|file| {
                Some(format!(
                    "{file} <- {} (native source inventory for {owner})",
                    outputs.get(file)?
                ))
            })
            .collect()
    }

    fn verify_c_stem(&self, stem: &str) -> bool {
        if let Some(path) = stem.strip_prefix(GENERATED) {
            return path.split('/').all(crate::dirs::literal_path_component);
        }
        self.verify_input(&format!("{stem}.c"))
    }

    pub(crate) fn verify_input(&self, stem: &str) -> bool {
        let (base, path) = if let Some(path) = stem.strip_prefix("${AROS_PORTS_DIR}/") {
            let Some(base) = self.dirs.materialized_path("AROS_PORTS_DIR") else {
                return false;
            };
            if !owns_fetched_source(stem, self.fetches) {
                return false;
            }
            (base, path)
        } else if let Some(path) = stem.strip_prefix("${AROS_SOURCE_DIR}/") {
            (self.root, path)
        } else {
            return false;
        };
        path.split('/').all(crate::dirs::literal_path_component)
            && aros_common::open_regular_file_nofollow(&base.join(path)).is_ok()
    }
}

#[cfg(test)]
#[path = "port_inventory_tests.rs"]
mod tests;
