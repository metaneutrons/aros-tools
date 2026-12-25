//! Recipe text before any command is read: `define` bodies, conditionals
//! between recipe lines, progress messages and shell `if` statements.
use crate::make_vars::ConditionalTruth;
use std::collections::BTreeMap;

/// The recipe that follows one rule line.
#[derive(Default)]
pub(super) struct Recipe {
    /// Lines that can make a file, without prefixes and messages.
    pub lines: Vec<String>,
    /// The rule has recipe lines, even if they only create a directory.
    pub present: bool,
    /// A Make conditional around a line could not be decided.
    pub uncertain: bool,
}

/// The bodies of the active `define NAME` blocks. The last one wins.
pub(super) fn definitions<'a>(
    lines: &[&'a str],
    states: &[ConditionalTruth],
) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut definitions = BTreeMap::new();
    let mut at = 0;
    while at < lines.len() {
        let name = lines[at].strip_prefix("define ").map(str::trim);
        let active = states.get(at) == Some(&ConditionalTruth::True);
        at += 1;
        let Some(name) = name else { continue };
        let length = lines[at..]
            .iter()
            .position(|line| line.trim() == "endef")
            .unwrap_or(lines.len() - at);
        if active {
            definitions.insert(name, lines[at..at + length].to_vec());
        }
        at += length + 1;
    }
    definitions
}

/// Reads the recipe that starts at `first`. Conditional directives, blank
/// lines and comments may stand between its lines.
pub(super) fn recipe(
    lines: &[&str],
    states: &[ConditionalTruth],
    first: usize,
    definitions: &BTreeMap<&str, Vec<&str>>,
) -> Recipe {
    let mut recipe = Recipe::default();
    for (at, line) in lines.iter().enumerate().skip(first) {
        if line.starts_with('\t') {
            match states.get(at) {
                Some(ConditionalTruth::True) => {
                    recipe.present = true;
                    for line in called(line.trim(), definitions) {
                        recipe.lines.extend(effective(&line));
                    }
                }
                Some(ConditionalTruth::False) => {}
                _ => recipe.uncertain = true,
            }
        } else if !line.trim().is_empty() && !line.starts_with('#') && !is_conditional(line) {
            break;
        }
    }
    recipe
}

fn is_conditional(line: &str) -> bool {
    matches!(
        line.split([' ', '\t', '(']).find(|word| !word.is_empty()),
        Some("ifeq" | "ifneq" | "ifdef" | "ifndef" | "else" | "endif")
    )
}

/// Replaces a line `$(call NAME,ARGS)` by the body of `define NAME`.
fn called(line: &str, definitions: &BTreeMap<&str, Vec<&str>>) -> Vec<String> {
    let body = line
        .strip_prefix("$(call ")
        .and_then(|call| call.strip_suffix(')'))
        .and_then(|call| {
            let mut words = call.split(',');
            let body = definitions.get(words.next()?.trim())?;
            Some((body, words.collect::<Vec<_>>()))
        });
    let Some((body, arguments)) = body else {
        return vec![line.to_owned()];
    };
    body.iter()
        .map(|line| {
            (1..=9).fold(line.trim().to_owned(), |text, number| {
                let value = arguments.get(number - 1).copied().unwrap_or_default();
                text.replace(&format!("$({number})"), value)
                    .replace(&format!("${number}"), value)
            })
        })
        .collect()
}

/// Drops prefixes, progress messages and the creation of directories.
fn effective(line: &str) -> Option<String> {
    let mut text = line.trim();
    while let Some(rest) = ["@", "+", "$(Q)"].iter().find_map(|p| text.strip_prefix(p)) {
        text = rest.trim_start();
    }
    let idle = text.is_empty()
        || text.starts_with("%mkdir")
        || makes_directory(text)
        || text.starts_with("$(ECHO) ") && !text.contains('>');
    (!idle).then(|| text.to_owned())
}

/// The usual guard `if test ! -d DIR ; then mkdir DIR ; else : ; fi`.
fn makes_directory(text: &str) -> bool {
    matches!(
        text.split_whitespace().collect::<Vec<_>>().as_slice(),
        ["$(IF)", "$(TEST)", "!", "-d", dir, ";", "then", "$(MKDIR)", made, ";",
         "else", "$(NOP)", ";", "fi"] if dir == made
    )
}

/// A shell `if CONDITION; then COMMANDS; [else COMMANDS;] fi`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ShellIf<'a> {
    pub condition: &'a str,
    pub then: &'a str,
    pub otherwise: &'a str,
}

pub(super) fn shell_if(text: &str) -> Option<ShellIf<'_>> {
    let words = shell_words(text);
    let mut depth = 0usize;
    let (mut then, mut otherwise, mut end) = (None, None, None);
    for (at, &(start, word)) in words.iter().enumerate() {
        match word {
            "$(IF)" | "if" => depth += 1,
            "then" if depth == 1 && then.is_none() => then = Some(start),
            "else" if depth == 1 && otherwise.is_none() => otherwise = Some(start),
            "fi" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    // Nothing may follow the statement.
                    if at + 1 != words.len() {
                        return None;
                    }
                    end = Some(start);
                }
            }
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    let (then, end) = (then?, end?);
    let first = words.first()?;
    let part = |from: usize, to: usize| text[from..to].trim().trim_end_matches(';').trim();
    Some(ShellIf {
        condition: part(first.0 + first.1.len(), then),
        then: part(then + "then".len(), otherwise.unwrap_or(end)),
        otherwise: otherwise.map_or("", |at| part(at + "else".len(), end)),
    })
}

/// Unquoted words with their positions. `;` separates words.
fn shell_words(text: &str) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    let mut start = None;
    let mut quote = None;
    let mut escaped = false;
    for (at, byte) in text.bytes().enumerate() {
        let separates = quote.is_none() && !escaped && (byte == b';' || byte.is_ascii_whitespace());
        if separates {
            if let Some(start) = start.take() {
                words.push((start, &text[start..at]));
            }
        } else {
            start.get_or_insert(at);
        }
        if escaped {
            escaped = false;
        } else if byte == b'\\' && quote != Some(b'\'') {
            escaped = true;
        } else if quote == Some(byte) {
            quote = None;
        } else if quote.is_none() && matches!(byte, b'"' | b'\'') {
            quote = Some(byte);
        }
    }
    if let Some(start) = start {
        words.push((start, &text[start..]));
    }
    words
}

/// Splits `NAME := VALUE` behind a rule's colon. An append is not supported
/// and yields no value.
pub(super) fn target_variable(text: &str) -> Option<(&str, Option<&str>)> {
    let text = text.trim();
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    let (name, rest) = text.split_at(end);
    let rest = rest.trim_start();
    let value = if let Some(value) = rest.strip_prefix(":=").or_else(|| rest.strip_prefix('=')) {
        Some(value.trim())
    } else if rest.starts_with("+=") || rest.starts_with("?=") {
        None
    } else {
        return None;
    };
    (!name.is_empty()).then_some((name, value))
}

/// Matches `text` against a Make pattern with one `%` and returns the stem.
pub(super) fn stem<'a>(pattern: &str, text: &'a str) -> Option<&'a str> {
    let (prefix, suffix) = pattern.split_once('%')?;
    text.strip_prefix(prefix)?
        .strip_suffix(suffix)
        .filter(|stem| !stem.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_statements_keep_their_own_branches() {
        let text = "$(IF) $(TEST) -d $(S)/.git; then $(IF) which git; then git log | sed 's/;/ /' > a ; fi else $(ECHO) \"x; fi\" > $@ ; fi";
        assert_eq!(
            shell_if(text),
            Some(ShellIf {
                condition: "$(TEST) -d $(S)/.git",
                then: "$(IF) which git; then git log | sed 's/;/ /' > a ; fi",
                otherwise: "$(ECHO) \"x; fi\" > $@",
            })
        );
        assert_eq!(shell_if("$(ECHO) if then fi"), None);
        assert_eq!(shell_if("if a; then b; fi; c"), None);
    }

    #[test]
    fn a_called_definition_receives_its_arguments() {
        let lines = ["define gen", "\t@tool -o $@ $(@:$1=.h) $(2)", "endef"];
        let states = [ConditionalTruth::True; 3];
        let definitions = definitions(&lines, &states);
        assert_eq!(
            called("$(call gen,.c, $<)", &definitions),
            ["@tool -o $@ $(@:.c=.h)  $<"]
        );
        assert_eq!(called("$(call other)", &definitions), ["$(call other)"]);
    }

    #[test]
    fn target_variables_are_not_prerequisites() {
        assert_eq!(target_variable(" A := b c"), Some(("A", Some("b c"))));
        assert_eq!(target_variable(" A += b"), Some(("A", None)));
        assert_eq!(target_variable(" $(DIR)/a b=c"), None);
        assert_eq!(stem("dir/v42_%.c", "dir/v42_draw.c"), Some("draw"));
        assert_eq!(stem("dir/v42_%.c", "dir/v71_draw.c"), None);
    }
}
