//! Target-specific flags which a recipe adds to one archive's C objects.
//!
//! `%rule_compile_multi` appends `$(<mmake>_MC_EXTRA_CPPFLAGS)` to the
//! preprocessor flags of every object, so a recipe changes chosen objects with
//! `<objects>: <mmake>_MC_EXTRA_CPPFLAGS := -DNAME`. `CMake` applies flags to a
//! whole target; only an assignment which covers every object is equivalent.

use crate::dirs::DirVars;
use crate::make_expr::{evaluate_make_expr, reference_end, MakeExprContext};
use crate::make_vars::{ConditionalTruth, VarScope};
use std::collections::BTreeSet;
use std::path::Path;

/// The declaration in the scope Make evaluates it in.
#[derive(Clone, Copy)]
struct Declaration<'a> {
    pub joined: &'a str,
    pub scope: &'a VarScope,
    pub states: Option<&'a [ConditionalTruth]>,
    pub line: usize,
    pub args: &'a str,
    pub mmake: &'a str,
}

/// Evaluates [`whole_archive_options`] where the archive takes its flags from.
pub(super) fn archive_options(
    inputs: &super::declaration_context::DeclarationInputs<'_>,
    invocation: &crate::parser::Invocation,
    owner_scope: bool,
) -> Result<Vec<String>, String> {
    let mmake = crate::parser::macro_arg(&invocation.args, "mmake").unwrap_or_default();
    let (joined, scope, states, line) = inputs
        .imported_paths
        .filter(|_| owner_scope)
        .and_then(|paths| paths.declaration(invocation.line))
        .map_or(
            (inputs.joined, inputs.scope, inputs.states, invocation.line),
            |own| (own.0, own.1, Some(own.2), own.3),
        );
    let declaration = Declaration {
        joined,
        scope,
        states,
        line,
        args: &invocation.args,
        mmake: &mmake,
    };
    whole_archive_options(declaration, inputs.dirs, inputs.root, inputs.rel_dir)
}

/// Returns the compile options for the declaration's C sources, or the first
/// assignment which cannot be represented on the whole archive.
fn whole_archive_options(
    declaration: Declaration<'_>,
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
) -> Result<Vec<String>, String> {
    let name = format!("{}_MC_EXTRA_CPPFLAGS", declaration.mmake);
    let mut options = Vec::new();
    if !declaration.joined.contains(&name) {
        return Ok(options);
    }
    let words = |raw: &str, line| {
        let context = MakeExprContext::new(declaration.scope, dirs, line, root, rel_dir);
        evaluate_make_expr(raw, &context)
            .map(|value| {
                value
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<BTreeSet<_>>()
            })
            .map_err(|error| error.to_string())
    };
    for (line, text) in declaration.joined.lines().enumerate() {
        let Some((targets, value)) = target_assignment(text, &name) else {
            continue;
        };
        match declaration.states.and_then(|states| states.get(line)) {
            Some(ConditionalTruth::False) => continue,
            Some(ConditionalTruth::True) => {}
            _ => return Err(format!("$({name})")),
        }
        let targets = words(targets, line)?;
        let argument = |key| crate::parser::macro_arg(declaration.args, key).unwrap_or_default();
        let directory = words(&argument("objdir"), declaration.line)?;
        let files = words(&argument("files"), declaration.line)?;
        let directory = match directory.iter().collect::<Vec<_>>().as_slice() {
            [directory] => directory.trim_end_matches('/').to_owned(),
            _ => return Err(format!("$({name})")),
        };
        let covered = files
            .iter()
            .filter(|file| targets.contains(&format!("{directory}/{file}.o")))
            .count();
        if covered == 0 {
            continue;
        }
        let defines = words(value, line)?;
        if covered != files.len()
            || !defines.iter().all(|word| {
                word.strip_prefix("-D").is_some_and(|define| {
                    !define.is_empty()
                        && define
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'=' | b'.'))
                })
            })
        {
            return Err(format!("$({name})"));
        }
        options.extend(
            defines
                .into_iter()
                .map(|define| format!("$<$<COMPILE_LANGUAGE:C>:{define}>")),
        );
    }
    Ok(options)
}

/// Splits `<targets>: <name> := <value>` for exactly this variable.
fn target_assignment<'a>(line: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    let mut at = 0usize;
    let colon = loop {
        match line.as_bytes().get(at)? {
            b'#' => return None,
            b'$' if matches!(line.as_bytes().get(at + 1), Some(b'(' | b'{')) => {
                at = reference_end(line, at).ok()? + 1;
            }
            b':' => break at,
            _ => at += 1,
        }
    };
    let (targets, tail) = (line[..colon].trim(), line[colon + 1..].trim_start());
    let value = tail.strip_prefix(name)?.trim_start();
    let value = [":=", "+=", "="]
        .into_iter()
        .find_map(|operator| value.strip_prefix(operator))?;
    (!targets.is_empty()).then_some((targets, value.trim()))
}

#[cfg(test)]
mod tests {
    use crate::testing::{target_context, TempTree};
    use crate::{dirs::DirVars, parser::parse_mmakefile_with_dirs_and_context};

    fn options(assignment: &str) -> (Vec<String>, Vec<String>) {
        let tree = TempTree::new();
        let directory = tree.0.join("fixture");
        std::fs::create_dir_all(&directory).unwrap();
        for name in ["one.c", "two.c"] {
            std::fs::write(directory.join(name), "int demo;").unwrap();
        }
        let file = directory.join("mmakefile.src");
        std::fs::write(
            &file,
            format!(
                "FILES := one two\nOBJECTS := $(addprefix $(GENDIR)/demo/,$(addsuffix .o,$(FILES)))\n{assignment}\n%build_linklib mmake=demo libname=demo objdir=$(GENDIR)/demo files=\"$(FILES)\"\n"
            ),
        )
        .unwrap();
        let mut parsed = parse_mmakefile_with_dirs_and_context(
            &file,
            &tree.0,
            &DirVars::load(&tree.0),
            &target_context("x86_64", "pc", ""),
        )
        .unwrap();
        let target = parsed.targets.remove(0);
        (target.compile_options, target.compiler_flags)
    }

    #[test]
    fn an_assignment_to_every_object_applies_to_the_archive() {
        assert_eq!(
            options("$(OBJECTS) $(OBJECTS:.o=.d): demo_MC_EXTRA_CPPFLAGS:=-DWHOLE=1").0,
            ["$<$<COMPILE_LANGUAGE:C>:-DWHOLE=1>"]
        );
    }

    #[test]
    fn partial_foreign_and_inactive_assignments_are_not_widened() {
        for assignment in [
            "$(GENDIR)/demo/one.o: demo_MC_EXTRA_CPPFLAGS := -DPART",
            "$(OBJECTS): other_MC_EXTRA_CPPFLAGS := -DOTHER",
            "$(GENDIR)/elsewhere/one.o: demo_MC_EXTRA_CPPFLAGS := -DELSEWHERE",
            "ifeq (a,b)\n$(OBJECTS): demo_MC_EXTRA_CPPFLAGS := -DINACTIVE\nendif",
            "$(OBJECTS): demo_MC_EXTRA_CPPFLAGS := -include host.h",
            "# $(OBJECTS): demo_MC_EXTRA_CPPFLAGS := -DCOMMENT",
        ] {
            assert!(options(assignment).0.is_empty(), "{assignment}");
        }
    }
}
