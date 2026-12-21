//! Evidence for ordinary multi-target rules. Each independent invocation
//! must declare the same complete output set without relying on $@.
use super::{Inventory, GENERATED};
use std::collections::BTreeSet;

impl Inventory<'_> {
    pub(super) fn independent_outputs(
        &self,
        index: usize,
        lhs: &str,
        rhs: &str,
        recipe: &[&str],
        required: &[String],
        proven: &mut BTreeSet<String>,
    ) -> Option<()> {
        let [.., command] = recipe else {
            return Some(());
        };
        let mut words = command
            .trim()
            .trim_start_matches("$(Q)")
            .split_whitespace()
            .peekable();
        if !matches!(words.next(), Some("$(PYTHON)" | "python3")) {
            return Some(());
        }
        words.next_if_eq(&"$(PYTHON_FLAGS)");
        // Only claim the short C-output option grammar. Other recipe
        // grammars have their own provider checks, including Rust plans.
        if words.next() != Some("$<") || !words.clone().any(|option| option == "-C") {
            return Some(());
        }
        let ctx = self.context(index);
        let files = crate::evaluate_make_list(lhs, &ctx).ok()?;
        if !files.iter().any(|file| required.contains(file)) {
            return Some(());
        }
        let count = files.len();
        let files: BTreeSet<_> = files.into_iter().collect();
        let inputs = crate::evaluate_make_list(rhs, &ctx).ok()?;
        let script = inputs.first()?;
        if count < 2
            || count != files.len()
            || script.strip_suffix(".py").is_none()
            || !super::owns_fetched_source(script, self.fetches)
            || !inputs.iter().all(|file| self.verify_input(file))
            || !files.iter().all(|file| {
                file.strip_prefix(GENERATED)
                    .is_some_and(|path| path.split('/').all(crate::dirs::literal_path_component))
            })
        {
            return None;
        }
        let late = self.context(usize::MAX);
        for line in &recipe[..recipe.len() - 1] {
            let tokens = line.split_whitespace().collect::<Vec<_>>();
            let ["@$(IF)", "$(TEST)", "!", "-d", dir, ";", "then", "$(MKDIR)", dest, ";", "else", "$(NOP)", ";", "fi"] =
                tokens.as_slice()
            else {
                return None;
            };
            let path = crate::evaluate_make_expr(dir, &late).ok()?;
            if dir != dest
                || !files
                    .iter()
                    .all(|file| file.rsplit_once('/').is_some_and(|(base, _)| base == path))
            {
                return None;
            }
        }
        let mut declared = BTreeSet::new();
        let mut options = BTreeSet::new();
        while let Some(flag) = words.next() {
            if !options.insert(flag) {
                return None;
            }
            let value = crate::evaluate_make_expr(words.next()?, &late).ok()?;
            if flag == "-p" {
                if !inputs.iter().any(|input| input.starts_with(&value)) || !value.ends_with('/') {
                    return None;
                }
                continue;
            }
            let ext = match flag {
                "-C" => ".c",
                "-H" => ".h",
                long if long.starts_with("--")
                    && long.ends_with("-hdr")
                    && long.len() > 6
                    && long.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') =>
                {
                    ".h"
                }
                _ => return None,
            };
            if !value.ends_with(ext) || !declared.insert(value) {
                return None;
            }
        }
        if files != declared {
            return None;
        }
        for file in &files {
            let Some(stem) = file.strip_suffix(".c") else {
                continue;
            };
            if !files.contains(&format!("{stem}.h")) || !proven.insert(file.clone()) {
                return None;
            }
        }
        Some(())
    }
}
