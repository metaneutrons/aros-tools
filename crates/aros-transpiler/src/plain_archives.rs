//! Link libraries a mmakefile archives by hand.
//!
//! The recipe names a public archive and compiles its members with the
//! default command from the C sources beside it:
//!
//! ```text
//! $(AROS_LIB)/libsample.a : $(OBJS)
//!     %mklib_q from=$^
//! $(OBJDIR)/%.o : %.c
//!     %compile_q
//! ```
//!
//! That is what `%build_linklib` does, so the archive becomes the same target.
//! A recipe with user flags or other members stays in the report of
//! hand-written rules.

use crate::ast::TargetDefinition;
use crate::dirs::DirVars;
use crate::make_vars::{strip_make_comment, ConditionalTruth, VarScope};
use crate::source_archive_rules::{collect_from_snapshot, ArchiveMembers};
use std::path::Path;

/// Whether every object of the directory is compiled with the default command.
fn compiles_c_sources_plainly(content: &str) -> bool {
    let lines: Vec<&str> = content.lines().collect();
    let squeezed = |line: &str| -> String {
        strip_make_comment(line)
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    };
    let patterns: Vec<usize> = (0..lines.len())
        .filter(|&index| squeezed(lines[index]).contains("%.o:"))
        .collect();
    let [pattern] = patterns[..] else {
        return false;
    };
    let recipe = |offset: usize| {
        lines
            .get(pattern + offset)
            .filter(|line| line.starts_with('\t'))
            .map(|line| line.trim())
    };
    squeezed(lines[pattern]) == "$(OBJDIR)/%.o:%.c"
        && recipe(1) == Some("%compile_q")
        && recipe(2).is_none()
        && !lines.iter().any(|line| {
            ["USER_", "CFLAGS", "CPPFLAGS"]
                .iter()
                .any(|prefix| line.trim_start().starts_with(prefix))
        })
}

/// The hand-archived public link libraries of one mmakefile.
pub fn collect(
    content: &str,
    scope: &VarScope,
    line_states: &[ConditionalTruth],
    dirs: &DirVars,
    root: &Path,
    rel_dir: &Path,
) -> Vec<TargetDefinition> {
    if !content.contains("%mklib_q") || !compiles_c_sources_plainly(content) {
        return Vec::new();
    }
    let (archives, _) =
        collect_from_snapshot(content, scope, dirs, root, rel_dir, Some(line_states));
    let objects = format!(
        "{}/",
        crate::dirs::object_directory(&rel_dir.to_string_lossy())
    )
    .replace("${CMAKE_BINARY_DIR}", "${AROS_BUILD_DIR}");
    let library = dirs.expand("$(AROS_LIB)").unwrap_or_default();
    archives
        .into_iter()
        .filter_map(|archive| {
            let name = archive
                .output
                .strip_prefix(&library)?
                .strip_prefix("/lib")?
                .strip_suffix(".a")?;
            let ArchiveMembers::Exact(members) = &archive.members else {
                return None;
            };
            let sources = members
                .iter()
                .map(|member| {
                    let stem = member.strip_prefix(&objects)?.strip_suffix(".o")?;
                    root.join(rel_dir)
                        .join(format!("{stem}.c"))
                        .is_file()
                        .then(|| stem.to_owned())
                })
                .collect::<Option<Vec<_>>>()?;
            Some(TargetDefinition::public_link_library(
                &archive.owner,
                name,
                rel_dir,
                sources,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_vars::collect_vars_impl;

    const RECIPE: &str = "SAMPLE_LIB := $(AROS_LIB)/libsample.a\n\
        #MM- linklibs-sample : linklibs-sample-quick\n\
        #MM\n\
        linklibs-sample-quick : $(SAMPLE_LIB)\n\
        OBJS := $(foreach f,first second,$(OBJDIR)/$(f).o)\n\
        $(SAMPLE_LIB) : $(OBJS)\n\
        \t%mklib_q from=$^\n\
        $(OBJDIR)/%.o : %.c\n\
        \t%compile_q\n";

    fn targets(recipe: &str) -> Vec<TargetDefinition> {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("sample");
        std::fs::create_dir_all(root.path().join("config")).unwrap();
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            root.path().join("config/make.cfg.in"),
            "OBJDIR = $(GENDIR)/$(CURDIR)\nAROS_LIB := ${AROS_BUILD_DIR}/SYS/Developer/lib\n",
        )
        .unwrap();
        for source in ["first.c", "second.c"] {
            std::fs::write(directory.join(source), "int sample;\n").unwrap();
        }
        std::fs::write(directory.join("mmakefile.src"), recipe).unwrap();
        let dirs = DirVars::load(root.path());
        let (scope, states) = collect_vars_impl(recipe, None);
        collect(
            recipe,
            &scope,
            &states,
            &dirs,
            root.path(),
            Path::new("sample"),
        )
    }

    #[test]
    fn a_hand_archived_library_is_an_ordinary_link_library() {
        let targets = targets(RECIPE);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].mmake_name, "linklibs-sample-quick");
        assert_eq!(targets[0].target_name, "sample");
        assert_eq!(targets[0].source_files, ["first", "second"]);
        assert!(targets[0].canonical_linklib_output);
    }

    #[test]
    fn own_flags_and_missing_sources_stay_in_the_report() {
        assert!(targets(&format!("USER_CFLAGS := -DOWN\n{RECIPE}")).is_empty());
        assert!(targets(&RECIPE.replace("first second", "first absent")).is_empty());
        assert!(targets(&RECIPE.replace("%compile_q", "%compile_q opt=-O0")).is_empty());
    }
}
