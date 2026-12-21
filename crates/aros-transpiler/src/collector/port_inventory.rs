//! Static source inventories declared by a fetched port.
mod independent;
use super::{owns_fetched_source, TargetContext};
use crate::{
    dirs::DirVars,
    fetch::FetchDecl,
    make_expr::{MakeExprContext, MAX_LIST_ITEMS, MAX_VALUE_BYTES},
    make_vars::{collect_port_scope, ConditionalTruth, VarScope},
    parser::{join_continuations, macro_arg, Invocation, META_RULE_RE},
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

    pub fn generated(
        &self,
        inv: &Invocation,
        sources: &EvaluatedSources,
        rust: Option<&crate::rust_rules::Plan>,
    ) -> Option<Vec<String>> {
        // A generated C++ source is published as `.cpp`, as Mesa's do.
        let required: Vec<_> = sources
            .c
            .iter()
            .filter(|s| is_generated(s))
            .map(|s| format!("{s}.c"))
            .chain(
                sources
                    .cxx
                    .iter()
                    .filter(|s| is_generated(s))
                    .map(|s| format!("{s}.cpp")),
            )
            .collect();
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
        let deps: BTreeSet<_> = self
            .joined
            .lines()
            .zip(self.states)
            .filter(|(_, state)| **state == ConditionalTruth::True)
            .filter_map(|(line, _)| META_RULE_RE.captures(line))
            .filter(|c| c[1] == owner)
            .flat_map(|c| c.get(2).unwrap().as_str().split_whitespace())
            .collect();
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
            if rhs.starts_with('=') {
                continue;
            }
            let name = name.trim();
            let recipe = lines[index + 1..]
                .iter()
                .copied()
                .take_while(|s| s.starts_with('\t'))
                .collect::<Vec<_>>();
            let has_recipe = !recipe.is_empty();
            if let Some(lhs) = name.strip_suffix('&') {
                if !has_recipe || rhs.trim().is_empty() {
                    continue;
                }
                self.grouped_outputs(index, lhs, rhs, &recipe, &mut grouped)?;
            } else if has_recipe && !rhs.trim().is_empty() {
                self.independent_outputs(index, name, rhs, &recipe, &required, &mut grouped)?;
            } else if deps.contains(name) {
                if has_recipe && rhs.trim().is_empty() {
                    for cmd in recipe {
                        self.named_outputs(cmd, name, &mut outputs)?;
                    }
                } else if !has_recipe {
                    for file in crate::evaluate_make_list(rhs, &self.context(index)).ok()? {
                        if file.strip_suffix(".c").is_some() {
                            aggregate.push((file, name));
                        }
                    }
                }
            }
        }
        if !fetched {
            return None;
        }
        for (file, provider) in aggregate {
            if grouped.contains(&file) && outputs.insert(file, provider.to_owned()).is_some() {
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

    fn grouped_outputs(
        &self,
        index: usize,
        lhs: &str,
        rhs: &str,
        recipe: &[&str],
        grouped: &mut BTreeSet<String>,
    ) -> Option<()> {
        let name = lhs.trim();
        let files = crate::evaluate_make_list(name, &self.context(index)).ok()?;
        let count = files.len();
        let files = files.into_iter().collect::<BTreeSet<_>>();
        if files.len() != count {
            return None;
        }
        if !files.iter().any(|f| f.strip_suffix(".c").is_some()) {
            return Some(());
        }
        let inputs = crate::evaluate_make_list(rhs, &self.context(index)).ok()?;
        if !inputs.iter().all(|f| self.verify_input(f)) {
            return None;
        }
        let mut declared = std::collections::BTreeMap::new();
        for &cmd in recipe {
            self.named_outputs(cmd, name, &mut declared)?;
            if let Some(args) = cmd.trim().strip_prefix("$(Q)$(SHELL) ") {
                let mut words = args.split_whitespace();
                let ctx = self.context(usize::MAX);
                let script = crate::evaluate_make_expr(words.next()?, &ctx).ok()?;
                let src = crate::evaluate_make_expr(words.next()?, &ctx).ok()?;
                let out = crate::evaluate_make_expr(words.next()?, &ctx).ok()?;
                if script.strip_suffix(".sh").is_none()
                    || !inputs.contains(&script)
                    || !inputs.iter().any(|f| f.starts_with(&format!("{src}/")))
                    || !is_generated(&out)
                {
                    return None;
                }
                for file in files.iter().filter(|f| f.strip_suffix(".c").is_some()) {
                    if !file.starts_with(&format!("{out}/"))
                        || !files.contains(&format!("{}.h", file.strip_suffix(".c")?))
                        || declared.insert(file.clone(), name.to_owned()).is_some()
                    {
                        return None;
                    }
                }
            }
        }
        for file in files {
            if file.strip_suffix(".c").is_some()
                && (!declared.contains_key(&file) || !grouped.insert(file))
            {
                return None;
            }
        }
        Some(())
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

    // A named recipe may advertise paired C and header output arguments
    // instead of listing them as grouped targets.
    fn named_outputs(
        &self,
        cmd: &str,
        owner: &str,
        outputs: &mut std::collections::BTreeMap<String, String>,
    ) -> Option<()> {
        for command in crate::recipe_commands::split(cmd).ok()? {
            let mut words = command.split_whitespace();
            if !matches!(words.next(), Some("python3" | "$(PYTHON)")) {
                continue;
            }
            let ctx = self.context(usize::MAX);
            let script = crate::evaluate_make_expr(words.next()?, &ctx).ok()?;
            if script.strip_suffix(".py").is_none()
                || !owns_fetched_source(&script, self.fetches)
                || !self.verify_input(&script)
            {
                return None;
            }
            let mut args = words.collect::<Vec<_>>();
            // `> FILE` publishes the script's standard output as one product.
            if let Some(position) = args.iter().position(|word| *word == ">") {
                let [target] = &args[position + 1..] else {
                    return None;
                };
                let file = crate::evaluate_make_expr(target.trim_matches('"'), &ctx).ok()?;
                args.truncate(position);
                if args.iter().any(|word| word.contains(['>', '<', '|'])) {
                    return None;
                }
                if (file.strip_suffix(".c").is_some() || file.strip_suffix(".cpp").is_some())
                    && outputs.insert(file, owner.to_owned()).is_some()
                {
                    return None;
                }
                continue;
            }
            for (index, pair) in args.windows(2).enumerate() {
                let [c_opt, c] = pair else { continue };
                let header_option = if *c_opt == "--out-c" {
                    "--out-h".to_owned()
                } else if let Some(key) = c_opt
                    .strip_prefix("--")
                    .and_then(|v| v.strip_suffix("-src"))
                    .filter(|k| !k.is_empty())
                {
                    format!("--{key}-hdr")
                } else {
                    continue;
                };
                let expand = |s: &str| {
                    crate::evaluate_make_expr(s.strip_prefix('"')?.strip_suffix('"')?, &ctx).ok()
                };
                let file = expand(c)?;
                let stem = file.strip_suffix(".c")?;
                if let Some(position) = args.iter().position(|v| *v == header_option) {
                    if position != index + 2
                        || expand(args.get(position + 1)?)?.strip_suffix(".h")? != stem
                    {
                        return None;
                    }
                } else if *c_opt != "--out-c" || args.iter().any(|a| a.ends_with(".h\"")) {
                    return None;
                }
                if outputs.insert(file, owner.to_owned()).is_some() {
                    return None;
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
#[path = "port_inventory_tests.rs"]
mod tests;
