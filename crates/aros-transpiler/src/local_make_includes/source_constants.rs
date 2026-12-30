//! Source-only projection of independent literals from a sibling makefile.
//! Never propagate its flags, defaults or conditional values into the caller.
use super::{
    LocalMakeIncludeLimits, assignment, omit_inactive_lines, parse_include_directive,
    strip_make_comment, validate_fragment,
};
use crate::{TargetContext, make_expr::simple_make_variable_reference, make_vars::VarScope};
use std::{io::Read, path::Path};

/// The fragment's text and the text of the build macros called after it.
struct Sibling {
    body: String,
    macros: String,
}

/// What a build macro of the source tree stands for in `dir`. It must be
/// complete: an include of its own, or a macro without a template, could bind
/// any name.
fn macro_text(call: &str, dir: &Path, rel: &Path) -> Option<String> {
    let root = dir.ancestors().nth(rel.components().count())?;
    let expanded = crate::composite_macros::expand_call(call, dir, root).ok()?;
    let mut text = String::new();
    for line in &expanded.provenance {
        // The templates append a closing block without a call of its own.
        if line.top_level_source_invocation.is_some() {
            text.push_str(&expanded.text[line.output_start_byte..line.output_end_byte]);
        }
    }
    // A call without a template yields no text of its own.
    let complete = !text.is_empty()
        && crate::parser::macro_invocations(&text).is_empty()
        && text
            .lines()
            .all(|line| parse_include_directive(line).is_none());
    complete.then_some(text)
}

fn sibling(prefix: &str, dir: &Path, target: &TargetContext, rel: &Path) -> Option<Sibling> {
    let mut found = None;
    let mut macros = String::new();
    for (pos, line) in prefix.lines().enumerate() {
        let text = strip_make_comment(line).trim();
        if text.is_empty() {
            continue;
        }
        if found.is_some() && text.starts_with('%') {
            macros.push_str(&macro_text(text, dir, rel)?);
            continue;
        }
        let Some(include) = parse_include_directive(line) else {
            // Only a leading unconditional include can provide a constant.
            // Never project through an opaque directive or late override.
            if found.is_none()
                || assignment(text).is_none()
                || super::unsafe_make_function(text).is_some()
            {
                return None;
            }
            continue;
        };
        let path = Path::new(include.path.strip_prefix("$(SRCDIR)/")?);
        if path == Path::new("config/aros.cfg") && found.is_none() {
            continue;
        }
        if include.optional
            || found.is_some()
            || path.parent()? != rel
            || path.extension()? != "mk"
            || !path
                .to_str()?
                .split('/')
                .all(crate::dirs::literal_path_component)
        {
            return None;
        }
        let mut body = String::new();
        let limit = LocalMakeIncludeLimits::default().bytes;
        aros_common::open_regular_file_nofollow(&dir.join(path.file_name()?))
            .ok()?
            .take(limit as u64 + 1)
            .read_to_string(&mut body)
            .ok()?;
        if body.len() > limit {
            return None;
        }
        let before = prefix.lines().take(pos).collect::<Vec<_>>().join("\n");
        let body = omit_inactive_lines(
            &before,
            &body,
            target,
            crate::make_vars::is_make_error_directive,
        );
        validate_fragment(&body, path, false, None).ok()?;
        found = Some(crate::parser::join_continuations(&body));
    }
    found.map(|body| Sibling { body, macros })
}

fn literal<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut result = None;
    let mut depth = 0usize;
    for line in text.lines() {
        let line = strip_make_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some((name, value)) = assignment(line) {
            if name == key {
                if depth != 0
                    || result.is_some()
                    || !line[name.len()..].trim_start().starts_with(":=")
                {
                    return None;
                }
                result = Some(value);
            }
        } else if line == "endif" {
            depth = depth.checked_sub(1)?;
        } else if line.starts_with("if") {
            depth += 1;
        } else if !line.starts_with("else") {
            return None;
        }
    }
    result.filter(|_| depth == 0)
}

pub fn resolve(
    raw: &str,
    prefix: &str,
    dir: &Path,
    rel: &Path,
    target: &TargetContext,
    scope: &VarScope,
    line: usize,
) -> Option<Vec<String>> {
    if !target.native_configuration_inputs.is_empty() || !raw.contains('$') {
        return None;
    }
    let Sibling { body, macros } = sibling(prefix, dir, target, rel)?;
    let mut files = Vec::new();
    for token in raw.split_whitespace() {
        let values = if let Some(name) = simple_make_variable_reference(token) {
            if scope.is_known_local(name)
                || scope.conditionally_assigned_before(name, line)
                || scope.raw_at(name, line).is_some()
                || macros.contains(name)
            {
                return None;
            }
            literal(&body, name)?
        } else {
            token
        };
        if values.is_empty() {
            return None;
        }
        for stem in values.split_whitespace() {
            if !crate::dirs::literal_path_component(stem)
                || stem.starts_with('-')
                || files.iter().any(|f| f == stem)
            {
                return None;
            }
            aros_common::open_regular_file_nofollow(&dir.join(format!("{stem}.c"))).ok()?;
            files.push(stem.to_owned());
        }
    }
    Some(files)
}
