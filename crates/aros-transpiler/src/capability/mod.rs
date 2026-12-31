//! Capabilities: declarations the transpiler models exactly.
//!
//! Most of the tree is read generically -- a `%build_module` is a module, a
//! `%build_linklib` an archive. A handful of declarations cannot be: they hand
//! a legacy macro an open-ended configure environment, a Python driver or a
//! source manifest, and reproducing them means reproducing decisions that live
//! in the mmakefile rather than in the macro. Each of those is modelled here,
//! and each is gated on a digest of the inputs that were audited, so a changed
//! input means the capability is rejected with an update-required diagnostic.
//! The few remaining digests are documented capability fingerprints, not
//! package pins: `capability-fingerprints.pins`.
//!
//! One module per capability family. They were all in `parser.rs`, which is
//! what the decomposition is taking apart; this module holds what more than one
//! family needs.

pub(crate) mod adflib;
pub mod ahi;
pub mod configure;
pub(crate) mod configure_package;
pub mod external_cmake;
pub mod grub2;
pub mod literal_defines;
pub mod llvm;
pub(crate) mod profile;

use crate::parser::{Invocation, macro_arg, macro_argument_names};
use std::path::Path;

/// Verifies an input whose exact bytes are inseparable from a hard-coded
/// capability implementation.
///
/// This is deliberately reserved for recipe fragments which the transpiler expands into explicit jobs. It must not be used for
/// downloaded archives, ordinary repository files, or local patches. A
/// mismatch is an actionable software-compatibility error, never an invitation
/// to blindly re-pin the value.
pub(crate) fn require_file_fingerprint(
    root: &Path,
    relative: &str,
    expected: &str,
    capability: &str,
) -> std::result::Result<(), String> {
    let path = root.join(relative);
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("{capability}: cannot read {}: {error}", path.display()))?;
    let actual = aros_common::sha256_bytes(&bytes).to_string();
    if actual == expected {
        return Ok(());
    }
    Err(format!(
        "{capability}: unsupported upstream recipe drift in {relative} (expected fingerprint {expected}, found {actual}); the transpiler capability must be reviewed and updated"
    ))
}

/// Admits one of several separately reviewed revisions of an opaque recipe.
/// Every admitted digest must expand to the same capability contract.
pub(crate) fn require_file_fingerprint_one_of(
    root: &Path,
    relative: &str,
    expected: &[&str],
    capability: &str,
) -> std::result::Result<(), String> {
    let path = root.join(relative);
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("{capability}: cannot read {}: {error}", path.display()))?;
    let actual = aros_common::sha256_bytes(&bytes).to_string();
    if expected.contains(&actual.as_str()) {
        return Ok(());
    }
    Err(format!(
        "{capability}: unsupported upstream recipe drift in {relative} (expected one of fingerprints [{}], found {actual}); the transpiler capability must be reviewed and updated",
        expected.join(", ")
    ))
}

pub(crate) fn require_exact_macro_arguments(
    invocation: &Invocation,
    expected: &[(&str, &str)],
) -> std::result::Result<(), String> {
    let names = macro_argument_names(&invocation.args);
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != names.len() {
        return Err("duplicate macro argument".to_owned());
    }
    let mut expected_names = expected
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect::<Vec<_>>();
    expected_names.sort();
    if unique != expected_names {
        return Err(format!(
            "argument set [{}] does not match audited capability [{}]",
            unique.join(", "),
            expected_names.join(", ")
        ));
    }
    for (name, expected_value) in expected {
        // MetaMake accepts a literal empty `key=` argument. `macro_arg`
        // intentionally returns None for it, because ordinary consumers use
        // absence and emptiness equivalently. Closed capabilities sometimes
        // need to distinguish it, however: the name-set check above proves
        // the key exists, and this branch proves it has no value.
        if expected_value.is_empty() {
            if let Some(actual) = macro_arg(&invocation.args, name) {
                return Err(format!(
                    "{name} uses `{actual}`, expected an audited empty argument"
                ));
            }
            continue;
        }
        let actual = macro_arg(&invocation.args, name)
            .ok_or_else(|| format!("missing required {name}= argument"))?;
        if actual != *expected_value {
            return Err(format!(
                "{name} uses `{actual}`, expected audited form `{expected_value}`"
            ));
        }
    }
    Ok(())
}

/// Splits evaluated text into the words a shell would pass on.
pub(crate) fn shell_words(text: &str) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (None, ' ' | '\t' | '\n') => result.extend(word.take()),
            (None, '"' | '\'') => {
                quote = Some(character);
                word.get_or_insert_with(String::new);
            }
            (Some(open), _) if open == character => quote = None,
            (None | Some('"'), '\\') => {
                let next = characters.next().ok_or("a trailing backslash")?;
                word.get_or_insert_with(String::new).push(next);
            }
            (None, '|' | '&' | '<' | '>' | '(' | ')') | (None | Some('"'), '`') => {
                return Err(format!("shell syntax `{character}`"));
            }
            // The engine passes these words on as CMake list items.
            (_, ';') => return Err("a semicolon".to_owned()),
            _ => word.get_or_insert_with(String::new).push(character),
        }
    }
    if quote.is_some() {
        return Err("an open quote".to_owned());
    }
    result.extend(word);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::shell_words;

    #[test]
    fn words_follow_the_shell() {
        assert_eq!(
            shell_words(r#"A="x y" B= --c='d e' f\ g "${ROOT}/h""#).unwrap(),
            ["A=x y", "B=", "--c=d e", "f g", "${ROOT}/h"]
        );
        for text in ["a | b", "`date`", "\"open", "a;b"] {
            assert!(shell_words(text).is_err(), "{text}");
        }
    }
}
