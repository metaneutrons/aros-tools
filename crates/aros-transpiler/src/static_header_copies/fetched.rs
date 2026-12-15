//! Finite SDK header lists with an order-only output directory and one fetch.
use super::{
    ordinary_rule_is_unconditional, rejected, safe_header_relative, safe_owner_name,
    source_shadows_copy_command, static_include_root, CandidateResult, CandidateScanContext,
    HeaderTransformDecl, Rule, MAX_OUTPUTS,
};
use crate::fetch::FetchDecl;
use crate::make_expr::{evaluate_make_expr, evaluate_make_list, MakeExprContext};
use crate::make_vars::ConditionalTruth;
use std::collections::BTreeSet;

pub(super) fn is_candidate(rule: &Rule) -> bool {
    rule.state != ConditionalTruth::False
        && rule.static_pattern.is_none()
        && rule.target.starts_with("$(AROS_INCLUDES)/")
        && rule.target.ends_with("/%.h")
        && rule.prerequisites.contains("/%.h")
        && rule.prerequisites.contains('|')
}

fn single_recipe(rule: &Rule, expected: &str) -> bool {
    ordinary_rule_is_unconditional(rule)
        && matches!(rule.recipes.as_slice(),[r] if r.text==expected)
}

fn safe_dir(value: &str) -> bool {
    value.split('/').all(safe_owner_name)
}

fn source_prefix(rule: &Rule, ctx: &MakeExprContext<'_>, dest: &str) -> Option<String> {
    let (source, order) = rule.prerequisites.split_once('|')?;
    if order.trim() != dest {
        return None;
    }
    let prefix = evaluate_make_expr(source.trim().strip_suffix("/%.h")?, ctx).ok()?;
    safe_dir(prefix.strip_prefix("${AROS_PORTS_DIR}/")?).then_some(prefix)
}

fn fetch_owner<'a>(prefix: &str, fetches: &'a [FetchDecl]) -> Option<&'a str> {
    let mut matches = fetches.iter().filter(|f| {
        let root = f.destination.trim_end_matches('/');
        root.starts_with("${AROS_PORTS_DIR}/")
            && (prefix == root
                || prefix
                    .strip_prefix(root)
                    .is_some_and(|s| s.starts_with('/')))
    });
    let owner = &matches.next()?.name;
    (matches.next().is_none()
        && safe_owner_name(owner)
        && fetches.iter().filter(|f| f.name == *owner).count() == 1)
        .then_some(owner)
}

pub(super) fn scan(
    rule: &Rule,
    scan: &CandidateScanContext<'_>,
    fetches: &[FetchDecl],
    dynamic: bool,
    content: &str,
) -> CandidateResult {
    let dest = rule.target.strip_suffix("/%.h").expect("checked pattern");
    let prefix = format!("$(addprefix {dest}/,");
    let mut owners = scan
        .rules
        .iter()
        .filter(|r| r.state != ConditionalTruth::False && r.prerequisites.starts_with(&prefix));
    let Some(owner) = owners.next() else {
        return rejected(None, "fetched header pattern lacks a finite owner");
    };
    let fail = |reason: &str| rejected(Some(owner.target.clone()), reason);
    if dynamic
        || owners.next().is_some()
        || scan
            .rules
            .iter()
            .filter(|r| r.state != ConditionalTruth::False && r.target == owner.target)
            .count()
            != 1
        || !safe_owner_name(&owner.target)
        || !ordinary_rule_is_unconditional(owner)
        || !owner.recipes.is_empty()
        || owner.static_pattern.is_some()
        || !content
            .lines()
            .nth(owner.source_line)
            .is_some_and(|line| line.starts_with(&owner.target))
        || owner.source_line == 0
        || content.lines().nth(owner.source_line - 1).map(str::trim) != Some("#MM")
    {
        return fail("fetched header list requires one unconditional named #MM owner");
    }
    let Some(subdir) = dest
        .strip_prefix("$(AROS_INCLUDES)/")
        .filter(|d| safe_dir(d))
    else {
        return fail("unsafe SDK header directory");
    };
    let mut directory = scan
        .rules
        .iter()
        .filter(|r| r.state != ConditionalTruth::False && r.target == dest);
    if !directory
        .next()
        .is_some_and(|r| r.prerequisites.is_empty() && single_recipe(r, "%mkdir_q dir=$@"))
        || directory.next().is_some()
        || !single_recipe(rule, "@$(CP) $< $@")
        || source_shadows_copy_command(scan.scope, scan.rules)
    {
        return fail("expected one literal directory and an unmodified header copy");
    }
    let at = |line| {
        MakeExprContext::new(
            scan.scope,
            scan.dirs,
            line,
            scan.expression_root,
            scan.relative_dir,
        )
    };
    let ctx = at(rule.source_line);
    let Some(input) = source_prefix(rule, &ctx, dest) else {
        return fail("unsafe fetched pattern or order-only directory");
    };
    let Some(fetch) = fetch_owner(&input, fetches) else {
        return fail("header pattern lacks one local fetch destination");
    };
    let Ok((_, configured, alias)) = static_include_root("$(AROS_INCLUDES)/%", &ctx, scan.dirs)
    else {
        return fail("unproven SDK include root");
    };
    let Ok(outputs) = evaluate_make_list(&owner.prerequisites, &at(owner.source_line)) else {
        return fail("unresolved header list");
    };
    if outputs.is_empty() || outputs.len() > MAX_OUTPUTS {
        return fail("empty or oversized header list");
    }
    let parent = format!("{configured}/{subdir}/");
    let mut seen = BTreeSet::new();
    let mut declarations = Vec::new();
    for output in &outputs {
        let Some(file) = output
            .strip_prefix(&parent)
            .filter(|f| !f.contains('/') && safe_header_relative(f))
        else {
            return fail("header outside the pattern directory");
        };
        if !seen.insert(file.to_ascii_lowercase()) {
            return fail("duplicate fetched header");
        }
        declarations.push(HeaderTransformDecl {
            name: owner.target.clone(),
            file: scan
                .relative_dir
                .join("mmakefile.src")
                .to_string_lossy()
                .into_owned(),
            line: rule.source_line + 1,
            input: format!("{input}/{file}"),
            output: format!("{alias}/{subdir}/{file}"),
            match_text: String::new(),
            replacement: String::new(),
            copy_only: true,
            replace_whole_line_containing: false,
            substitutions: Vec::new(),
            dependencies: vec![fetch.to_owned()],
            consumers: Vec::new(),
            generated_input_owner: None,
        });
    }
    CandidateResult {
        owner: Some(owner.target.clone()),
        outputs,
        declarations,
        rejection: None,
    }
}
