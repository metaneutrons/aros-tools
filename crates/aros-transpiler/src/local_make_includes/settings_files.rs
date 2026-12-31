//! Settings files which recipes share through a literal include.
//!
//! A recipe can take settings from a `.mk` file elsewhere in the source tree,
//! for example the board profile of a port. Every reader of the recipe needs
//! these values, so the text takes the place of the include before anything
//! else looks at the recipe.
use super::{
    assignment, parse_include_directive, starts_directive, strip_make_comment, validate_fragment,
};
use std::borrow::Cow;
use std::path::{Component, Path};

/// Replaces the includes of literal `$(SRCDIR)/<path>.mk` files.
///
/// A file beside the recipe belongs to that recipe alone. It keeps its own
/// reader, which takes constants only and reports everything else.
///
/// A file that needs more than assignments, conditionals and `$(error)`
/// guards stays an include.
pub fn inline_settings_files<'a>(content: &'a str, recipe: &Path, root: &Path) -> Cow<'a, str> {
    if !content.contains(".mk") {
        return Cow::Borrowed(content);
    }
    let mut output = String::with_capacity(content.len());
    for chunk in content.split_inclusive('\n') {
        if let Some(text) = settings_text(chunk, recipe, root) {
            output.push_str(&text);
            if !output.ends_with('\n') {
                output.push('\n');
            }
        } else {
            output.push_str(chunk);
        }
    }
    Cow::Owned(output)
}

fn settings_text(line: &str, recipe: &Path, root: &Path) -> Option<String> {
    let file = settings_path(parse_include_directive(line.trim_end())?.path)?;
    if root.join(file).parent() == recipe.parent() {
        return None;
    }
    let root = std::fs::canonicalize(root).ok()?;
    let path = std::fs::canonicalize(root.join(file)).ok()?;
    if !path.starts_with(&root) {
        return None;
    }
    let body = aros_common::text::decode_source_bytes(std::fs::read(path).ok()?);
    let body = without_self_checks(&body);
    let includes = body
        .lines()
        .any(|line| parse_include_directive(line).is_some());
    (!includes && validate_fragment(&body, Path::new(file), true, None).is_ok()).then_some(body)
}

/// The source-relative path of a literal settings file.
fn settings_path(path: &str) -> Option<&str> {
    let relative = path
        .strip_prefix("$(SRCDIR)/")
        .or_else(|| path.strip_prefix("${SRCDIR}/"))?;
    let file = Path::new(relative);
    (file.extension().is_some_and(|extension| extension == "mk")
        && file
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && !relative.starts_with("config/")
        && !relative.contains(['$', '*', '?', '\\'])
        && !relative.contains(char::is_whitespace))
    .then_some(relative)
}

/// Leaves out a command whose result only decides whether Make stops.
///
/// Such a check guards the build directory of the historic build and sets
/// nothing. A command whose result is used in any other way stays, and with
/// it the whole include.
fn without_self_checks(body: &str) -> String {
    let mut lines: Vec<&str> = body.lines().collect();
    let checks: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(at, line)| {
            let (name, value) = assignment(strip_make_comment(line).trim())?;
            (value.starts_with("$(shell ") && !line.ends_with('\\')).then(|| (at, name.to_owned()))
        })
        .collect();
    for (at, name) in checks {
        if let Some(guard) = guard_of(&lines, at, &name) {
            lines[at] = "# Check of the historic build directory";
            for line in &mut lines[guard] {
                *line = "#";
            }
        }
    }
    let mut output = lines.join("\n");
    output.push('\n');
    output
}

/// The lines of the one conditional that uses `name`, when it only stops Make.
fn guard_of(lines: &[&str], at: usize, name: &str) -> Option<std::ops::RangeInclusive<usize>> {
    let start = at + 1;
    let head = strip_make_comment(lines.get(start)?).trim();
    if !(starts_directive(head, "ifeq") || starts_directive(head, "ifneq")) || !head.contains(name)
    {
        return None;
    }
    let length = lines[start + 1..]
        .iter()
        .position(|line| !crate::make_vars::is_make_error_directive(line))?;
    let end = start + 1 + length;
    let elsewhere = lines
        .iter()
        .enumerate()
        .any(|(index, line)| index != at && !(start..=end).contains(&index) && line.contains(name));
    (length > 0 && lines[end].trim() == "endif" && !elsewhere).then_some(start..=end)
}

#[cfg(test)]
mod tests {
    use super::inline_settings_files;
    use crate::make_vars::collect_vars_impl;
    use std::path::Path;

    const SETTINGS: &str = "\
BOARD ?= first
ifeq ($(BOARD),first)
BOARD_CPPFLAGS := -DFIRST=1
else
$(error unknown board)
endif
ifneq ($(strip $(TOP)),)
CHECK := $(shell check-tree \"$(TOP)\")
ifneq ($(strip $(CHECK)),OK)
$(error $(CHECK))
endif
endif
";

    fn tree(settings: &str) -> tempfile::TempDir {
        let tree = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tree.path().join("arch/board")).unwrap();
        std::fs::write(tree.path().join("arch/board/board.mk"), settings).unwrap();
        tree
    }

    fn inline<'a>(recipe: &'a str, root: &Path) -> std::borrow::Cow<'a, str> {
        inline_settings_files(recipe, &root.join("arch/boot/mmakefile.src"), root)
    }

    const RECIPE: &str = "include $(SRCDIR)/arch/board/board.mk\nFLAGS := $(BOARD_CPPFLAGS)\n";

    #[test]
    fn a_recipe_sees_the_settings_of_a_shared_file() {
        let tree = tree(SETTINGS);
        let text = inline(RECIPE, tree.path());
        let context = crate::testing::target_context("riscv32", "board", "");
        let (scope, states) = collect_vars_impl(&text, Some(&context));
        let last = text.lines().count() - 1;
        assert_eq!(
            states[last],
            crate::make_vars::ConditionalTruth::True,
            "{text}"
        );
        assert_eq!(
            scope.snapshot(last + 1).get("FLAGS"),
            Some(&vec!["-DFIRST=1".to_owned()]),
            "{text}"
        );
        assert!(!text.contains("$(shell"));
    }

    #[test]
    fn a_command_that_supplies_a_value_keeps_the_include() {
        for settings in [
            "VALUE := $(shell command)\n",
            "CHECK := $(shell command)\nifneq ($(CHECK),OK)\n$(error bad)\nendif\nX := $(CHECK)\n",
            "CHECK := $(shell command)\nifneq ($(CHECK),OK)\nX := 1\nendif\n",
            "all:\n\tcommand\n",
            "include $(SRCDIR)/other.mk\n",
        ] {
            let tree = tree(settings);
            assert_eq!(inline(RECIPE, tree.path()), RECIPE);
        }
    }

    #[test]
    fn only_a_literal_source_path_is_a_settings_file() {
        let tree = tree(SETTINGS);
        for path in [
            "$(SRCDIR)/arch/$(CPU)/board.mk",
            "$(SRCDIR)/../board.mk",
            "$(TOP)/arch/board/board.mk",
            "$(SRCDIR)/arch/board/missing.mk",
        ] {
            let recipe = format!("include {path}\n");
            assert_eq!(inline(&recipe, tree.path()), recipe);
        }
    }

    #[test]
    fn a_file_beside_the_recipe_keeps_its_own_reader() {
        let tree = tree(SETTINGS);
        let recipe = tree.path().join("arch/board/mmakefile.src");
        assert_eq!(inline_settings_files(RECIPE, &recipe, tree.path()), RECIPE);
    }
}
