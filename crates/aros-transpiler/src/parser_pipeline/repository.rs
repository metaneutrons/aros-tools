//! Resolve the source tree's repository metadata queries without executing Make shell text.
use super::TargetContext;
use crate::make_vars::{collect_vars_impl, variable_assignment, AssignmentKind, ConditionalTruth};
use std::path::Path;

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .ok()?;
    output.status.success().then(|| {
        String::from_utf8(output.stdout)
            .ok()
            .map(|s| s.trim().to_owned())
    })?
}

// Do not export local paths, credentials, query strings or Make/CMake syntax.
fn public_remote(url: &str) -> bool {
    let Some(path) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("git@"))
    else {
        return false;
    };
    path.contains('/')
        && path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"./_:-".contains(&c))
}

pub(super) fn resolve_queries(joined: &mut String, root: &Path, context: &TargetContext) {
    if !joined.contains("$(shell $(SRCDIR)/scripts/repo_") || !root.join(".git").exists() {
        return;
    }
    let (scope, states) = collect_vars_impl(joined, Some(context));
    let mut result = String::with_capacity(joined.len());
    for (line, text) in joined.split_inclusive('\n').enumerate() {
        let replacement = variable_assignment(text).and_then(|(name, rhs, kind)| {
            if kind != AssignmentKind::SimpleSet
                || states.get(line) != Some(&ConditionalTruth::True)
                || scope.raw_at("REPODIR", line).as_deref() != Some("$(SRCDIR)")
                || scope.path_is_conditional_at("REPODIR", line)
            {
                return None;
            }
            let value = match rhs {
                "$(shell $(SRCDIR)/scripts/repo_type.sh $(REPODIR))" => "Git".to_owned(),
                "$(shell $(SRCDIR)/scripts/repo_rev.sh $(REPODIR))" => {
                    git(root, &["rev-parse", "--short", "HEAD"])
                        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_hexdigit()))?
                }
                "$(shell $(SRCDIR)/scripts/repo_id.sh $(REPODIR))" => {
                    git(root, &["config", "--get", "remote.origin.url"])
                        .filter(|s| public_remote(s))?
                }
                _ => return None,
            };
            Some(format!(
                "{name} := {value}{}",
                if text.ends_with('\n') { "\n" } else { "" }
            ))
        });
        result.push_str(replacement.as_deref().unwrap_or(text));
    }
    *joined = result;
}

#[test]
fn repository_urls_exclude_local_and_private_data() {
    assert!(public_remote("https://example.org/org/source.git"));
    for url in [
        "/tmp/source",
        "https://user@example.org/org/source",
        "https://example.org/a?x",
        "https://example.org/$(X)",
    ] {
        assert!(!public_remote(url));
    }
}

#[test]
fn repository_define_follows_the_selected_scope() {
    let tree = crate::testing::TempTree::new();
    let root = &tree.0;
    std::fs::create_dir(root.join(".git")).unwrap();
    let mut text = r#"REPODIR ?= $(SRCDIR)
REPOTYPE := $(shell $(SRCDIR)/scripts/repo_type.sh $(REPODIR))
META := -DFOO
ifneq ($(REPOTYPE),)
META += -DREPOTYPE=\"$(REPOTYPE)\"
endif
USER_CPPFLAGS := $(META)
"#
    .to_owned();
    let context = crate::testing::target_context("riscv", "esp32p4", "smp");
    resolve_queries(&mut text, root, &context);
    let (scope, _) = collect_vars_impl(&text, Some(&context));
    let flags = crate::flags::collect_flags_at(&scope, 9);
    assert_eq!(flags.defines, ["FOO", "REPOTYPE=\"Git\""], "{text}");
}
