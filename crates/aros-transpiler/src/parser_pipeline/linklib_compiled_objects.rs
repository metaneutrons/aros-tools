//! `%build_linklib objs=` fed by a `%rule_compile_multi` of the same recipe.
//!
//! A recipe may compile some of a link library's members itself and hand the
//! objects to `%build_linklib` through `objs=` (libssh's AROS glue). With a
//! native Make configuration the compile-multi batch is modelled as literal
//! compile commands. Without one, its sources become members of the link
//! library, compiled with the library's own flags. That is exactly what the
//! batch does when it keeps the template defaults: `cppflags=$(CPPFLAGS)`,
//! `cflags=$(CFLAGS)` and the target compiler, in the same recipe scope. A
//! batch may also name the library's flags, `$(<mmake>_CPPFLAGS)`, which the
//! `%build_linklib` template defines.

use crate::parser::{macro_arg, Invocation};
use crate::{evaluate_make_expr, MakeExprContext, TargetContext};
use std::path::Path;

/// Complete a `%build_linklib`'s member list: root the listed files at
/// `srcdir=`, then add the compile-multi sources behind `objs=` on a target
/// without a native Make configuration. Returns the members it added: they
/// are compiled by the recipe, not declared by `files=`.
pub fn complete_members(
    sources: &mut crate::sources::EvaluatedSources,
    linklib: &Invocation,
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
    if let Some(raw) = macro_arg(&linklib.args, "srcdir").filter(|_| sources.diagnostics.is_empty())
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
                    *file = crate::sources::without_parent_parts(format!("{source_root}/{file}"));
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
    let library = macro_arg(&linklib.args, "mmake").unwrap_or_default();
    let mut produced = Vec::<(String, String)>::new();
    for batch in invocations
        .iter()
        .filter(|call| call.name == "rule_compile_multi")
    {
        if !uses_library_flags(&batch.args, &library) {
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
        let source_dir = match macro_arg(&batch.args, "srcdir")
            .map(|raw| evaluate_make_expr(&raw, context))
            .transpose()
        {
            Ok(directory) => directory.unwrap_or_default(),
            Err(_) => continue,
        };
        let tree = macro_arg(&batch.args, "usetree").is_some_and(|value| value == "yes");
        for basename in basenames.split_whitespace() {
            // `usetree=yes` keeps the directories below `srcdir=`.
            let stem = if tree {
                basename
                    .strip_prefix(source_dir.as_str())
                    .map_or(basename, |tail| tail.trim_start_matches('/'))
            } else {
                basename.rsplit('/').next().unwrap_or(basename)
            };
            produced.push((format!("{target_dir}/{stem}.o"), basename.to_owned()));
        }
    }
    // A list no such batch produces belongs to another capability.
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
fn uses_library_flags(args: &str, library: &str) -> bool {
    let flags = |key: &str, name: &str| {
        macro_arg(args, key)
            .is_none_or(|raw| raw == format!("$({name})") || raw == format!("$({library}_{name})"))
    };
    flags("cppflags", "CPPFLAGS")
        && flags("cflags", "CFLAGS")
        && macro_arg(args, "compiler").is_none_or(|raw| raw == "target")
}

/// A compile-multi basename (a source path without `.c`) as a link-library
/// source: a generated file, or a file of the declaring directory. The caller
/// checks that a generated file has a producer.
fn library_source(basename: &str, root: &Path, rel_dir: &Path) -> Result<String, String> {
    if let Some(generated) = basename.strip_prefix("${AROS_BUILD_DIR}/gen/") {
        return if generated
            .split('/')
            .all(crate::dirs::literal_path_component)
        {
            Ok(basename.to_owned())
        } else {
            Err(format!(
                "compile-multi source {basename} is not a plain path"
            ))
        };
    }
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
