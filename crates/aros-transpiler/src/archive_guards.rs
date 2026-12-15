//! A source-local obsolete-member check on a module's own client archives.
//! No path, command or regular expression is passed through from the shell.
use crate::ast::{ModuleMacroForm, TargetDefinition};
use crate::make_vars::VarScope;
use crate::parser::join_continuations;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ArchiveGuard {
    pub owner: String,
    pub module: String,
    pub library: String,
    pub member: String,
    pub file: String,
    pub digest: String,
}

fn identifier(value: &str) -> bool {
    value
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn parse_command(line: &str, lib: &str) -> Option<String> {
    let line = line.strip_prefix("\t@for lib in ")?;
    let command = line.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    let rest = command.strip_prefix(&format!(
        r#"$(AROS_LIB)/lib{lib}.a $(AROS_LIB)/lib{lib}_rel.a; do if [ -f $$lib ] && grep -q ""#
    ))?;
    let (member, rest) = rest.split_once(r#"\.o" $$lib; then $(ECHO) ""#)?;
    let message = rest.strip_suffix(r#" $$lib"; $(RM) $$lib; fi; done"#)?;
    (identifier(member)
        && !message.is_empty()
        && message
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b)))
    .then(|| format!("{member}.o"))
}

pub(crate) fn collect(
    content: &str,
    file: &Path,
    digest: &str,
    targets: &[TargetDefinition],
    scope: &VarScope,
) -> Vec<ArchiveGuard> {
    if !content.contains("grep -q") || !content.contains("$(RM) $$lib") {
        return vec![];
    }
    let joined = join_continuations(content);
    let lines = joined.lines().collect::<Vec<_>>();
    // Reject scoped overrides, active Make evaluation and conditional recipes.
    if scope.raw_at("RM", usize::MAX).as_deref() != Some("rm -rf")
        || scope.raw_at("ECHO", usize::MAX).as_deref() != Some("echo")
        || crate::sdk_text_rules::has_dynamic_ownership(&joined, None, scope)
        || lines.iter().any(|l| {
            let line = l.trim_start();
            !line.starts_with('#')
                && ([
                    "ifeq", "ifneq", "ifdef", "ifndef", "define", "override", "export", "unexport",
                    "undefine",
                ]
                .contains(&line.split_whitespace().next().unwrap_or(""))
                    || (line.contains('=')
                        && ["RM", "ECHO", "AROS_LIB"].iter().any(|name| {
                            line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                                .any(|word| word == *name)
                        })))
        })
    {
        return vec![];
    }
    let mut guards = Vec::new();
    for (i, w) in lines.windows(5).enumerate() {
        let Some(owner) = w[3].strip_suffix(" :") else {
            continue;
        };
        if !identifier(owner)
            || w[2] != "#MM"
            || lines[i + 5..]
                .iter()
                .find(|line| !line.trim().is_empty() && !line.starts_with('#'))
                .is_some_and(|line| line.starts_with('\t'))
            || lines
                .iter()
                .filter(|l| {
                    l.split_once(':')
                        .is_some_and(|(target, _)| target.trim() == owner)
                })
                .count()
                != 1
        {
            continue;
        }
        for target in targets.iter().filter(|t| {
            t.genmodule_abi
                && t.module_macro == Some(ModuleMacroForm::Full)
                && t.linklib_output_dir.is_none()
                && crate::graph::supports_genmodule_client_archives(&t.module_type)
        }) {
            let module = &target.mmake_name;
            let library = target.linklib_name.as_ref().unwrap_or(&target.target_name);
            if !identifier(library)
                || !identifier(module)
                || w[0] != format!("#MM {module}-linklib : {owner}")
                || w[1] != format!("#MM {module} : {owner}")
            {
                continue;
            }
            if let Some(member) = parse_command(w[4], library) {
                guards.push(ArchiveGuard {
                    owner: owner.into(),
                    module: module.clone(),
                    library: library.clone(),
                    member,
                    file: file.to_string_lossy().into_owned(),
                    digest: digest.into(),
                });
            }
        }
    }
    guards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_match_is_literal_and_cleanup_is_local() {
        let good = r#"	@for lib in $(AROS_LIB)/libdemo.a $(AROS_LIB)/libdemo_rel.a; do if [ -f $$lib ] && grep -q "old\.o" $$lib; then $(ECHO) "Removing old $$lib"; $(RM) $$lib; fi; done"#;
        assert_eq!(parse_command(good, "demo").as_deref(), Some("old.o"));
        for bad in [
            good.replace("libdemo_rel", "libother_rel"),
            good.replace("old\\.o", "old.o"),
            good.replace("old\\.o", ".*\\.o"),
            good.replace("Removing", "$(shell true)"),
            good.replace("$(RM) $$lib", "$(RM) $$lib other"),
            good.replace("$(AROS_LIB)", "$(TOP)"),
            format!("{good}; false"),
        ] {
            assert!(parse_command(&bad, "demo").is_none(), "{bad}");
        }
    }
}
