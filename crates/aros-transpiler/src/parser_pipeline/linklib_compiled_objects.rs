//! `%build_linklib objs=` fed by a `%rule_compile_multi` of the same recipe.
//!
//! A recipe may compile some of a link library's members itself and hand the
//! objects to `%build_linklib` through `objs=` (libssh's AROS glue). With a
//! native Make configuration the compile-multi batch is modelled as literal
//! compile commands. Without one, its sources become members of the link
//! library, compiled with the library's own flags. That is exactly what the
//! batch does when it keeps the template defaults: `cppflags=$(CPPFLAGS)`,
//! `cflags=$(CFLAGS)` and the target compiler, in the same recipe scope.

use super::{evaluate_make_expr, macro_arg, MakeExprContext};
use crate::parser::Invocation;
use crate::TargetContext;
use std::path::Path;

/// Complete a `%build_linklib`'s member list: root the listed files at
/// `srcdir=`, then add the compile-multi sources behind `objs=` on a target
/// without a native Make configuration. Returns the members it added: they
/// are compiled by the recipe, not declared by `files=`.
pub(super) fn complete_members(
    sources: &mut crate::sources::EvaluatedSources,
    linklib: &Invocation,
    planned_sources: bool,
    invocations: &[Invocation],
    target: Option<&TargetContext>,
    context: &MakeExprContext<'_>,
    (root, rel_dir): (&Path, &Path),
) -> Result<Vec<String>, String> {
    if linklib.name != "build_linklib" {
        return Ok(Vec::new());
    }
    // rule_compile_multi, rule_compile_cxx_multi and rule_compile_objc_multi
    // use srcdir as their source pattern. Assembly has a separate rule.
    if let Some(raw) = macro_arg(&linklib.args, "srcdir")
        .filter(|_| !planned_sources && sources.diagnostics.is_empty())
    {
        let source_root = evaluate_make_expr(&raw, context)
            .map_err(|reason| format!("unresolved srcdir={raw}: {reason}"))?;
        if !source_root.is_empty() && source_root != "." {
            let source_root = source_root.trim_end_matches('/');
            for file in sources
                .c
                .iter_mut()
                .chain(&mut sources.cxx)
                .chain(&mut sources.objc)
            {
                if !file.starts_with("${") && !file.starts_with('/') {
                    *file = format!("{source_root}/{file}");
                }
            }
        }
    }
    let native_configuration = target.is_some_and(|context| {
        !context.make_include_bindings.is_empty() || !context.generated_make_templates.is_empty()
    });
    if native_configuration {
        return Ok(Vec::new());
    }
    let members =
        compiled_object_sources(linklib, invocations, context, root, rel_dir)?.unwrap_or_default();
    sources.c.extend(members.iter().cloned());
    Ok(members)
}

/// The C sources, in link-library source form, behind every object of a
/// `%build_linklib objs=` list.
///
/// `Ok(None)` when the declaration has no `objs=`, or when no default-flag
/// compile-multi batch of this recipe produces any of them. Once one does,
/// every other object needs such a producer too, so the library is never
/// published without a member it names.
pub(super) fn compiled_object_sources(
    linklib: &Invocation,
    invocations: &[Invocation],
    context: &MakeExprContext<'_>,
    root: &Path,
    rel_dir: &Path,
) -> Result<Option<Vec<String>>, String> {
    let Some(raw) = macro_arg(&linklib.args, "objs") else {
        return Ok(None);
    };
    // A list this lane cannot evaluate stays with the capability that models
    // it, as before; only a proven producer changes the member list.
    let Ok(objects) = evaluate_make_expr(&raw, context) else {
        return Ok(None);
    };
    let objects = objects.split_whitespace().collect::<Vec<_>>();
    if objects.is_empty() {
        return Ok(None);
    }
    let mut produced = Vec::<(String, String)>::new();
    for batch in invocations
        .iter()
        .filter(|call| call.name == "rule_compile_multi")
    {
        if !uses_template_defaults(&batch.args) {
            continue;
        }
        let Some(target_dir) = macro_arg(&batch.args, "targetdir") else {
            continue;
        };
        let Some(basenames) = macro_arg(&batch.args, "basenames") else {
            continue;
        };
        let (Ok(target_dir), Ok(basenames)) = (
            evaluate_make_expr(&target_dir, context),
            evaluate_make_expr(&basenames, context),
        ) else {
            continue;
        };
        let target_dir = target_dir.trim_end_matches('/');
        for basename in basenames.split_whitespace() {
            let stem = basename.rsplit('/').next().unwrap_or(basename);
            produced.push((format!("{target_dir}/{stem}.o"), basename.to_owned()));
        }
    }
    // A list no default-flag batch produces belongs to another capability
    // (Mesa compiles its generated members with flags of their own).
    if !objects
        .iter()
        .any(|object| produced.iter().any(|(output, _)| output == object))
    {
        return Ok(None);
    }
    let mut sources = Vec::with_capacity(objects.len());
    for object in objects {
        let mut matching = produced.iter().filter(|(output, _)| output == object);
        let (Some((_, basename)), None) = (matching.next(), matching.next()) else {
            return Err(format!(
                "objs member {object} has no unique default-flag %rule_compile_multi producer"
            ));
        };
        sources.push(library_source(basename, root, rel_dir)?);
    }
    Ok(Some(sources))
}

/// The batch compiles with exactly what a link-library member gets.
fn uses_template_defaults(args: &str) -> bool {
    let default = |key: &str, value: &str| macro_arg(args, key).is_none_or(|raw| raw == value);
    default("cppflags", "$(CPPFLAGS)")
        && default("cflags", "$(CFLAGS)")
        && default("compiler", "target")
        && default("usetree", "no")
        && macro_arg(args, "srcdir").is_none()
}

/// A compile-multi basename (a source path without `.c`) as a link-library
/// source: relative to the declaring directory, and present in the tree.
fn library_source(basename: &str, root: &Path, rel_dir: &Path) -> Result<String, String> {
    let directory = rel_dir.to_string_lossy().replace('\\', "/");
    let relative = basename
        .strip_prefix("${AROS_SOURCE_DIR}/")
        .and_then(|rest| rest.strip_prefix(&format!("{directory}/")))
        .or_else(|| (!basename.contains(['/', '$'])).then_some(basename))
        .ok_or_else(|| {
            format!("compile-multi source {basename} is not below the declaring directory")
        })?;
    if relative
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(format!(
            "compile-multi source {basename} is not a plain path"
        ));
    }
    if !root.join(rel_dir).join(format!("{relative}.c")).is_file() {
        return Err(format!("compile-multi source {relative}.c does not exist"));
    }
    Ok(relative.to_owned())
}

#[cfg(test)]
#[path = "linklib_compiled_objects_tests.rs"]
mod tests;
