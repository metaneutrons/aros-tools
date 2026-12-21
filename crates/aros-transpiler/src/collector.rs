//! Make includes inlined for the collectors, and the port scope that follows.
//!
//! `%fetch` and `%copy_includes` read a variable scope, and a mmakefile may put
//! the values they need behind an `include`. Inlining those includes for the
//! collectors -- and only for them -- keeps the declarations owned by their
//! original file, which is what stops a shared fragment from manufacturing the
//! same target in every file that includes it.
//!
//! The supported path form is bounded on purpose: `SRCDIR` and `CURDIR` only,
//! with `CURDIR` staying the original mmakefile's directory, because Make
//! resolves a relative include against its own source root rather than against
//! the including file.
//!
//! The port scope is the second half. A declaration whose sources all belong to
//! a fetched archive is a port, and it is compiled against that archive's
//! layout rather than the tree's; deciding that needs the fetches, which is why
//! it sits here rather than with the ordinary source resolution.

pub(crate) mod port_inventory;
use crate::includes::collect_includes_at;
use crate::local_make_includes::LocalMakeIncludeScan;
use crate::make_expr::MakeExprContext;
use crate::make_vars::{
    collect_vars_impl_with_forward_locals, strip_make_comment, variable_assignment,
};
use crate::parser::{
    is_concrete_build_invocation, join_continuations, select_target_invocations, TargetContext,
};
use crate::sources::{evaluate_macro_sources, EvaluatedSources};
use aros_common::read_source;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Inlines source-tree Make includes for collector variable evaluation.
///
/// Build declarations remain owned by their original mmakefile.  Only the
/// variable scope used by `%fetch` and `%copy_includes` sees these files; this
/// avoids manufacturing duplicate targets from common included fragments.
/// The supported path form is deliberately bounded to paths made concrete by
/// `SRCDIR` and `CURDIR`.  Includes rooted in the build or fetched sources stay
/// deferred and continue to be reported by the collector that needs them.
/// `CURDIR` remains the original mmakefile directory through recursion, and a
/// relative include stays relative to Make's source/build root rather than to
/// the directory of the including file.
pub(crate) fn inline_collector_make_includes(
    content: &str,
    root: &Path,
    mmake_curdir: &Path,
    visited: &mut HashSet<std::path::PathBuf>,
    depth: usize,
) -> String {
    if depth == 0 {
        return content.to_owned();
    }

    let root_abs = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let rel_text = mmake_curdir.to_string_lossy().replace('\\', "/");
    let mut output = String::with_capacity(content.len());
    for line in content.lines() {
        output.push_str(line);
        output.push('\n');

        let trimmed = line.trim();
        let path_text = trimmed
            .strip_prefix("-include ")
            .or_else(|| trimmed.strip_prefix("include "))
            .map(str::trim);
        let Some(path_text) = path_text else { continue };
        if path_text.is_empty() || path_text.split_whitespace().count() != 1 {
            continue;
        }

        let expanded = path_text
            .replace("$(SRCDIR)", &root_abs.to_string_lossy())
            .replace("$(CURDIR)", &rel_text);
        if expanded.contains('$') {
            continue;
        }
        let candidate = Path::new(&expanded);
        let candidate = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            // GNU Make resolves an include without a directory against its
            // invocation working directory. It does not switch to the
            // directory of the file which contained the include.
            root_abs.join(candidate)
        };
        let Ok(candidate) = fs::canonicalize(candidate) else {
            continue;
        };
        if !candidate.starts_with(&root_abs) || !visited.insert(candidate.clone()) {
            continue;
        }
        let Ok(included) = read_source(&candidate) else {
            continue;
        };
        output.push_str(&inline_collector_make_includes(
            &included,
            &root_abs,
            mmake_curdir,
            visited,
            depth - 1,
        ));
    }
    output
}

/// Marks forward local variables without defining them.  GNU Make expands an
/// as-yet undefined local to the empty string, which is how option defaults
/// such as Mesa's `ifeq ($(OPT_MESAGL),)` become decidable.  The parser already
/// treats commented assignments as local-name declarations, so `?=` retains
/// its correct undefined-variable behaviour.
pub(crate) fn collector_forward_local_prelude(content: &str) -> String {
    let mut names = HashSet::new();
    for line in content.lines() {
        let line = strip_make_comment(line);
        if let Some((name, _, _)) = variable_assignment(line) {
            names.insert(name.to_owned());
        }
    }
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort();
    let mut prelude = String::new();
    for name in names {
        prelude.push_str("# ");
        prelude.push_str(&name);
        prelude.push_str(" =\n");
    }
    prelude
}

/// Whether a broad-but-syntactically-safe local variable fragment may be used
/// for this mmakefile's concrete declarations.
///
/// This is deliberately stricter than enabling `SafeVariableScopes` for every
/// file. The candidate is accepted only for a concrete target profile, only
/// when every build declaration resolves to sources owned by a `%fetch` from
/// the same mmakefile, and only when it makes at least one previously
/// unresolved declaration concrete. Consequently a safe-looking configuration
/// fragment cannot silently affect an unrelated in-tree target or imply an
/// unmodelled source owner.
pub(crate) fn owns_fetched_source(source: &str, fetches: &[crate::fetch::FetchDecl]) -> bool {
    const PORTS_ROOT: &str = "${AROS_PORTS_DIR}";
    if source == PORTS_ROOT || !source.starts_with("${AROS_PORTS_DIR}/") {
        return false;
    }
    fetches.iter().any(|fetch| {
        let destination = fetch.destination.trim_end_matches('/');
        (destination == PORTS_ROOT || destination.starts_with("${AROS_PORTS_DIR}/"))
            && (source == destination
                || source
                    .strip_prefix(destination)
                    .is_some_and(|tail| tail.starts_with('/')))
    })
}

pub(crate) fn all_sources_are_fetch_owned(
    sources: &EvaluatedSources,
    fetches: &[crate::fetch::FetchDecl],
) -> bool {
    !sources.is_empty()
        && sources
            .c
            .iter()
            .chain(&sources.cxx)
            .chain(&sources.objc)
            .chain(&sources.asm)
            .all(|source| owns_fetched_source(source, fetches))
}

/// Replay a single literal owner in the bounded variable-only projection.
/// The caller separately verifies the archive recipe and its source inventory.
pub(crate) fn port_declaration_flags(
    root: &Path,
    dirs: &crate::dirs::DirVars,
    rel_dir: &Path,
    owner: &str,
    target: &TargetContext,
) -> Result<crate::flags::FlagSet, String> {
    use crate::local_make_includes::{
        inline_make_includes, LocalMakeFragmentPolicy, LocalMakeIncludeLimits,
    };
    let relative = rel_dir.join("mmakefile.src");
    let text = read_source(&root.join(&relative)).map_err(|error| error.to_string())?;
    let scan = inline_make_includes(
        &text,
        root,
        &relative,
        LocalMakeIncludeLimits::default(),
        LocalMakeFragmentPolicy::SafeVariableScopes,
        &std::collections::BTreeMap::new(),
        &std::collections::BTreeMap::new(),
        Some(target),
    );
    if let Some(issue) = scan.issues.first() {
        return Err(issue.to_string());
    }
    let joined = join_continuations(&scan.expanded);
    let (scope, states) = crate::make_vars::collect_port_scope(&joined, target, dirs);
    let mut skipped = Vec::new();
    let mut declarations = select_target_invocations(&joined, Some(&states), rel_dir, &mut skipped)
        .into_iter()
        .filter(|inv| {
            is_concrete_build_invocation(&inv.name)
                && crate::parser::macro_arg(&inv.args, "mmake").as_deref() == Some(owner)
        });
    let declaration = declarations
        .next()
        .ok_or_else(|| format!("no active declaration for {owner}"))?;
    if declarations.next().is_some() {
        return Err(format!("ambiguous flag owner {owner}"));
    }
    let mut flags = crate::flags::collect_flags_at(&scope, declaration.line);
    // Only supplement an audited command with warning probes from complete
    // imported groups. Unrelated local and inherited options stay separate.
    let original = join_continuations(&text);
    let (plain, states) = crate::make_vars::collect_port_scope(&original, target, dirs);
    let local = select_target_invocations(&original, Some(&states), rel_dir, &mut skipped)
        .into_iter()
        .filter(|inv| inv.name == declaration.name && inv.args == declaration.args)
        .collect::<Vec<_>>();
    let mut probes = std::collections::BTreeSet::new();
    if let [owner] = local.as_slice() {
        for token in crate::flags::collect_flags_at(&plain, owner.line).skipped {
            if let Some(group) = crate::flags::declarations::selected_group(
                &token,
                &plain,
                owner.line,
                &scope,
                declaration.line,
            ) {
                probes.extend(group.compile_options);
            }
        }
    }
    flags
        .compile_options
        .retain(|v| !crate::flags::declarations::is_warning_probe(v) || probes.contains(v));
    Ok(flags)
}

#[derive(Default)]
pub(crate) struct PortScope {
    pub rules: Vec<String>,
    pub rust: Option<crate::rust_rules::Plan>,
    pub from_manifest: bool,
}

pub(crate) fn declaration_owned_port_scope(
    plain: &LocalMakeIncludeScan,
    candidate: &mut LocalMakeIncludeScan,
    target: Option<&TargetContext>,
    dirs: &crate::dirs::DirVars,
    root: &Path,
    rel_dir: &Path,
    fetches: &[crate::fetch::FetchDecl],
) -> Option<PortScope> {
    let target = target?;
    if candidate.expanded == plain.expanded
        || candidate.fragments.is_empty()
        || !candidate.issues.is_empty()
    {
        return None;
    }

    let from_manifest = port_inventory::expand_manifest(
        &mut candidate.expanded,
        target,
        dirs,
        root,
        rel_dir,
        fetches,
    );
    let plain_joined = join_continuations(&plain.expanded);
    let candidate_joined = join_continuations(&candidate.expanded);
    let (plain_scope, plain_states) =
        collect_vars_impl_with_forward_locals(&plain_joined, Some(target), true);
    let (candidate_scope, candidate_states) =
        crate::make_vars::collect_port_scope(&candidate_joined, target, dirs);
    let mut ignored = Vec::new();
    let plain_invocations =
        select_target_invocations(&plain_joined, Some(&plain_states), rel_dir, &mut ignored)
            .into_iter()
            .filter(|invocation| is_concrete_build_invocation(&invocation.name))
            .collect::<Vec<_>>();
    ignored.clear();
    let candidate_invocations = select_target_invocations(
        &candidate_joined,
        Some(&candidate_states),
        rel_dir,
        &mut ignored,
    )
    .into_iter()
    .filter(|invocation| is_concrete_build_invocation(&invocation.name))
    .collect::<Vec<_>>();

    if candidate_invocations.is_empty()
        || candidate_invocations.len() != plain_invocations.len()
        || candidate_invocations
            .iter()
            .zip(&plain_invocations)
            .any(|(candidate, plain)| candidate.name != plain.name || candidate.args != plain.args)
    {
        return None;
    }

    let mut generated_rules = Vec::new();
    let inventory = port_inventory::Inventory {
        joined: &candidate_joined,
        states: &candidate_states,
        scope: &candidate_scope,
        root,
        rel_dir,
        dirs,
        fetches,
    };
    let rust = match crate::rust_rules::collect(&inventory, target) {
        Ok(graph) => graph,
        Err(reason) => {
            eprintln!(
                "{}: rejected Rust archive graph: {reason}",
                rel_dir.display()
            );
            return None;
        }
    };
    let mut newly_resolved = false;
    for (candidate_invocation, plain_invocation) in
        candidate_invocations.iter().zip(&plain_invocations)
    {
        let candidate_vars = candidate_scope.snapshot(candidate_invocation.line);
        let candidate_context = MakeExprContext::new(
            &candidate_scope,
            dirs,
            candidate_invocation.line,
            root,
            rel_dir,
        );
        let candidate_sources = evaluate_macro_sources(
            &candidate_invocation.args,
            &candidate_vars,
            &candidate_context,
        )
        .ok()?;
        if !candidate_sources.declared || candidate_sources.is_empty() {
            return None;
        }
        let rules = inventory.generated(candidate_invocation, &candidate_sources, rust.as_ref())?;
        let plain_vars = plain_scope.snapshot(plain_invocation.line);
        let plain_context =
            MakeExprContext::new(&plain_scope, dirs, plain_invocation.line, root, rel_dir);
        let plain_sources =
            evaluate_macro_sources(&plain_invocation.args, &plain_vars, &plain_context).ok();
        for source in candidate_sources
            .c
            .iter()
            .chain(&candidate_sources.cxx)
            .chain(&candidate_sources.objc)
            .chain(&candidate_sources.asm)
        {
            if source.starts_with("${AROS_PORTS_DIR}/") {
                if !owns_fetched_source(source, fetches) {
                    return None;
                }
            } else if port_inventory::is_generated(source) {
                if rules.is_empty()
                    || !(candidate_sources.c.contains(source)
                        || candidate_sources.cxx.contains(source))
                {
                    return None;
                }
            } else if !is_existing_in_tree_source(source, root, rel_dir) {
                return None;
            }
            let existed = plain_sources.as_ref().is_some_and(|sources| {
                sources
                    .c
                    .iter()
                    .chain(&sources.cxx)
                    .chain(&sources.objc)
                    .chain(&sources.asm)
                    .any(|plain| plain == source)
            });
            newly_resolved |= !existed;
        }

        generated_rules.extend(rules);
        let candidate_includes = collect_includes_at(
            &candidate_joined,
            &candidate_scope,
            candidate_invocation.line,
            rel_dir,
        );
        if !candidate_includes.unresolved.is_empty() {
            return None;
        }
        let plain_includes =
            collect_includes_at(&plain_joined, &plain_scope, plain_invocation.line, rel_dir);
        for directory in &candidate_includes.dirs {
            if directory.starts_with("${AROS_PORTS_DIR}/") {
                if !owns_fetched_source(directory, fetches) {
                    return None;
                }
                newly_resolved |= !plain_includes.dirs.contains(directory);
            }
        }
    }
    newly_resolved.then_some(PortScope {
        rules: generated_rules,
        rust,
        from_manifest,
    })
}

/// Source extensions an evaluated stem may name in the source tree.
const IN_TREE_SOURCE_EXTENSIONS: [&str; 7] = ["c", "cpp", "cc", "cxx", "m", "s", "S"];

/// Whether an evaluated source names a regular file inside the source tree.
///
/// An in-tree source needs no owning `%fetch`: the tree itself is the
/// modelled owner. It must still exist, so a variable fragment cannot make a
/// declaration concrete with a guessed or generated input. Stems are accepted
/// with any compiled source extension, the way the build macros look them up.
fn is_existing_in_tree_source(source: &str, root: &Path, rel_dir: &Path) -> bool {
    let relative = if let Some(rest) = source.strip_prefix("${AROS_SOURCE_DIR}/") {
        PathBuf::from(rest)
    } else if source.contains("$(") || source.contains("${") || Path::new(source).is_absolute() {
        return false;
    } else {
        rel_dir.join(source)
    };
    let mut normalized = PathBuf::new();
    for component in relative.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return false;
                }
            }
            Component::Normal(part) => normalized.push(part),
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    let path = root.join(&normalized);
    let is_regular = |candidate: &Path| {
        std::fs::symlink_metadata(candidate).is_ok_and(|metadata| metadata.file_type().is_file())
    };
    is_regular(&path)
        || IN_TREE_SOURCE_EXTENSIONS.iter().any(|extension| {
            let mut with_extension = path.clone().into_os_string();
            with_extension.push(".");
            with_extension.push(extension);
            is_regular(Path::new(&with_extension))
        })
}

#[cfg(test)]
mod tests {
    use super::is_existing_in_tree_source;
    use crate::testing::TempTree;
    use std::fs;
    use std::path::Path;

    #[test]
    fn in_tree_sources_must_exist_inside_the_tree() {
        let tree = TempTree::new();
        fs::create_dir_all(tree.0.join("net/stack/bsdsocket/net")).unwrap();
        fs::create_dir_all(tree.0.join("net/stack/modules/demo")).unwrap();
        fs::write(tree.0.join("net/stack/modules/demo/demo.c"), "").unwrap();
        fs::write(tree.0.join("net/stack/bsdsocket/net/glue.c"), "").unwrap();
        let rel_dir = Path::new("net/stack/modules/demo");

        assert!(is_existing_in_tree_source("demo", &tree.0, rel_dir));
        assert!(is_existing_in_tree_source(
            "../../bsdsocket/net/glue",
            &tree.0,
            rel_dir
        ));
        assert!(is_existing_in_tree_source(
            "${AROS_SOURCE_DIR}/net/stack/bsdsocket/net/glue",
            &tree.0,
            rel_dir
        ));
        for absent in [
            "missing",
            "../../../../../etc/passwd",
            "${AROS_BUILD_DIR}/gen/demo",
            "$(GENDIR)/demo",
            "/etc/passwd",
        ] {
            assert!(
                !is_existing_in_tree_source(absent, &tree.0, rel_dir),
                "{absent}"
            );
        }
    }
}
