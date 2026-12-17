//! Strict GNU Make expression subset used by `%copy_includes`.

use super::ExternalVarLookup;
use crate::make_expr::{EvaluationBudget, MAX_EXPANSION_DEPTH};
use std::collections::HashMap;

pub(super) fn collect_local_assignments(lines: &[&str], vars: &mut HashMap<String, String>) {
    let mut pending: Option<String> = None;
    for line in lines {
        let trimmed = line.trim();
        let continues = trimmed.ends_with('\\');
        let payload = trimmed.trim_end_matches('\\').trim();
        if let Some(name) = pending.take() {
            let entry = vars.entry(name.clone()).or_default();
            if !entry.is_empty() {
                entry.push(' ');
            }
            entry.push_str(payload);
            if continues {
                pending = Some(name);
            }
            continue;
        }
        if line.starts_with('\t') || trimmed.starts_with('#') || trimmed.starts_with('%') {
            continue;
        }
        let Some((lhs, rhs, append)) =
            crate::make_vars::local_assignment(payload, |name| vars.contains_key(name))
        else {
            continue;
        };
        let name = lhs.trim().to_owned();
        if name.is_empty() || name.contains(char::is_whitespace) {
            continue;
        }
        let entry = vars.entry(name.clone()).or_default();
        if append && !entry.is_empty() && !rhs.trim().is_empty() {
            entry.push(' ');
        } else if !append {
            entry.clear();
        }
        entry.push_str(rhs.trim());
        if continues {
            pending = Some(name);
        }
    }
}

/// Make variables that map onto a CMake location.
///
/// `%fetch` unpacks third-party sources under the ports directory, and a module
/// then stages their headers from there: `arch/all-native/acpica` publishes
/// `$(ACPICA_INCLUDES)/*.h` as `acpica/*.h`. Without this mapping the
/// declaration cannot be resolved and `<acpica/actypes.h>` never reaches the
/// SDK, which is what the ACPI-dependent drivers fail on.
pub(super) use crate::dirs::build_location as map_var;

/// Substitutes `$(VAR)` references from `vars`, leaving unknown ones in place.
pub(super) fn substitute(
    raw: &str,
    vars: &HashMap<String, String>,
    external: ExternalVarLookup<'_>,
    depth: usize,
) -> String {
    // Preserve the unresolved expression on exhaustion, never a partial expansion.
    let mut out = String::new();
    if expand_into(
        raw,
        vars,
        external,
        depth,
        &mut EvaluationBudget::default(),
        &mut out,
    )
    .is_some()
    {
        out
    } else {
        raw.to_owned()
    }
}

fn expand_into(
    raw: &str,
    vars: &HashMap<String, String>,
    external: ExternalVarLookup<'_>,
    depth: usize,
    budget: &mut EvaluationBudget,
    out: &mut String,
) -> Option<()> {
    fn append(text: &str, budget: &mut EvaluationBudget, out: &mut String) -> Option<()> {
        budget.charge_emitted(text.len()).ok()?;
        out.push_str(text);
        Some(())
    }
    budget.charge_scanned(raw.len()).ok()?;
    if depth == 0 {
        return append(raw, budget, out);
    }
    let mut rest = raw;
    while let Some(start) = rest.find("$(") {
        budget.charge_work(1).ok()?;
        append(&rest[..start], budget, out)?;
        let Some(end) = matching_paren(rest, start + 1) else {
            return append(&rest[start..], budget, out);
        };
        let name = &rest[start + 2..end];
        let reference = &rest[start..=end];
        if name.contains(' ') {
            append(reference, budget, out)?;
        } else if let Some(mapped) = map_var(name) {
            append(mapped, budget, out)?;
        } else if let Some(value) = vars.get(name) {
            expand_into(value, vars, external, depth - 1, budget, out)?;
        } else if let Some(value) = external.and_then(|lookup| lookup(name)) {
            expand_into(&value, vars, external, depth - 1, budget, out)?;
        } else {
            append(reference, budget, out)?;
        }
        rest = &rest[end + 1..];
    }
    append(rest, budget, out)
}

#[test]
fn excessive_fanout_leaves_the_original_reference() {
    let vars = HashMap::from([("A".to_owned(), "$(A)".repeat(32))]);
    assert_eq!(
        substitute("before$(A)after", &vars, None, 8),
        "before$(A)after"
    );
}

/// Finds the `)` matching the `$(` that starts at `open`, counting nesting.
pub(super) const fn matching_paren(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Expands a bracket character class, e.g. `*.[hi]` into `*.h` and `*.i`.
///
/// CMake's `file(GLOB)` does not understand character classes, so they are
/// turned into separate patterns here.
fn expand_char_classes(pattern: &str, budget: &mut EvaluationBudget) -> Option<Vec<String>> {
    let mut rest = pattern;
    let mut choices = Vec::new();
    let mut total = 1usize;
    while let Some((before, tail)) = rest.split_once('[') {
        if choices.len() >= MAX_EXPANSION_DEPTH {
            return None;
        }
        let (body, next) = tail.split_once(']')?;
        let mut chars = body.bytes().peekable();
        let mut letters = Vec::new();
        while let Some(first) = chars.next() {
            if !first.is_ascii_alphanumeric() && first != b'_' {
                return None;
            }
            let last = if chars.peek() == Some(&b'-') {
                chars.next();
                chars.next()?
            } else {
                first
            };
            if last < first || !(first..=last).all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return None;
            }
            budget.charge_work(usize::from(last - first) + 1).ok()?;
            letters.extend(first..=last);
        }
        if letters.is_empty() {
            return None;
        }
        total = total.checked_mul(letters.len())?;
        choices.push((before, letters));
        rest = next;
    }
    budget.charge_items(total).ok()?;
    budget
        .charge_emitted(total.checked_mul(pattern.len())?)
        .ok()?;
    budget.charge_work(total.checked_mul(choices.len())?).ok()?;
    let mut result = Vec::with_capacity(total);
    for mut index in 0..total {
        let mut divisor = total;
        let mut value = String::with_capacity(pattern.len());
        for (prefix, letters) in &choices {
            divisor /= letters.len();
            value.push_str(prefix);
            value.push(char::from(letters[index / divisor]));
            index %= divisor;
        }
        value.push_str(rest);
        result.push(value);
    }
    Some(result)
}

/// Extracts the file list from an `includes=` value.
///
/// Returns `None` when the list still references a Make variable we cannot
/// resolve, which is the case for the third-party ports whose sources live
/// outside the tree.
#[derive(Debug, Default)]
pub(super) struct ResolvedFileList {
    pub(super) patterns: Vec<String>,
    pub(super) excludes: Vec<String>,
}

pub(super) fn outer_make_function<'a>(expression: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!("$({name}");
    let remainder = expression.strip_prefix(&prefix)?;
    if !remainder.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let end = matching_paren(expression, 1)?;
    if end + 1 != expression.len() {
        return None;
    }
    Some(expression[prefix.len()..end].trim())
}

pub(super) fn split_top_level_comma(expression: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (index, ch) in expression.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => return Some((&expression[..index], &expression[index + 1..])),
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level_arguments(expression: &str) -> Option<Vec<&str>> {
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut out = Vec::new();
    for (index, ch) in expression.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                out.push(expression[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    out.push(expression[start..].trim());
    Some(out)
}

/// Splits a Make word list without cutting whitespace inside `$(...)`.
pub(super) fn split_make_words(expression: &str) -> Option<Vec<&str>> {
    let bytes = expression.as_bytes();
    let mut depth = 0usize;
    let mut start = None;
    let mut words = Vec::new();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if bytes[cursor] == b'$' && bytes.get(cursor + 1) == Some(&b'(') {
            if start.is_none() {
                start = Some(cursor);
            }
            depth += 1;
            cursor += 2;
            continue;
        }
        if bytes[cursor] == b')' && depth > 0 {
            depth -= 1;
        } else if bytes[cursor].is_ascii_whitespace() && depth == 0 {
            if let Some(word_start) = start.take() {
                words.push(&expression[word_start..cursor]);
            }
            cursor += 1;
            continue;
        } else if start.is_none() {
            start = Some(cursor);
        }
        cursor += 1;
    }
    if depth != 0 {
        return None;
    }
    if let Some(word_start) = start {
        words.push(&expression[word_start..]);
    }
    Some(words)
}

pub(super) fn apply_percent_substitution(word: &str, pattern: &str, replacement: &str) -> String {
    let Some((prefix, suffix)) = pattern.split_once('%') else {
        return if word == pattern {
            replacement.to_owned()
        } else {
            word.to_owned()
        };
    };
    let Some(stem) = word
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(suffix))
    else {
        return word.to_owned();
    };
    replacement.replace('%', stem)
}

pub(super) fn resolve_file_list(
    raw: &str,
    vars: &HashMap<String, String>,
    external: ExternalVarLookup<'_>,
) -> Option<ResolvedFileList> {
    resolve_inner(raw, vars, external, &mut EvaluationBudget::default(), 0)
}
fn resolve_inner(
    raw: &str,
    vars: &HashMap<String, String>,
    external: ExternalVarLookup<'_>,
    budget: &mut EvaluationBudget,
    depth: usize,
) -> Option<ResolvedFileList> {
    if depth >= MAX_EXPANSION_DEPTH {
        return None;
    }
    budget.charge_scanned(raw.len()).ok()?;
    let substituted = substitute(raw, vars, external, 8);
    let expression = substituted.trim();
    budget.charge_scanned(expression.len()).ok()?;
    for function in ["addprefix", "addsuffix"] {
        if let Some(arguments) = outer_make_function(expression, function) {
            let (affix, words) = split_top_level_comma(arguments)?;
            let affix = substitute(affix.trim(), vars, external, 8);
            if affix.contains("$(") || affix.contains(char::is_whitespace) {
                return None;
            }
            let mut resolved = resolve_inner(words.trim(), vars, external, budget, depth + 1)?;
            for list in [&mut resolved.patterns, &mut resolved.excludes] {
                for word in list {
                    budget
                        .charge_emitted(word.len().checked_add(affix.len())?)
                        .ok()?;
                    *word = if function == "addprefix" {
                        format!("{affix}{word}")
                    } else {
                        format!("{word}{affix}")
                    };
                }
            }
            return Some(resolved);
        }
    }

    if let Some(arguments) = outer_make_function(expression, "filter") {
        let (raw_filters, raw_words) = split_top_level_comma(arguments)?;
        let filters = resolve_inner(raw_filters.trim(), vars, external, budget, depth + 1)?;
        let mut words = resolve_inner(raw_words.trim(), vars, external, budget, depth + 1)?;
        budget
            .charge_work(
                filters
                    .patterns
                    .len()
                    .checked_mul(words.patterns.len() + words.excludes.len())?,
            )
            .ok()?;
        let matches = |word: &str| {
            filters.patterns.iter().any(|filter| {
                if let Some((prefix, suffix)) = filter.split_once('%') {
                    word.strip_prefix(prefix)
                        .and_then(|rest| rest.strip_suffix(suffix))
                        .is_some()
                } else {
                    word == filter
                }
            })
        };
        words.patterns.retain(|word| matches(word));
        words.excludes.retain(|word| matches(word));
        return Some(words);
    }

    if let Some(arguments) = outer_make_function(expression, "sort") {
        let mut resolved = resolve_inner(arguments, vars, external, budget, depth + 1)?;
        resolved.patterns.sort();
        resolved.patterns.dedup();
        resolved.excludes.sort();
        resolved.excludes.dedup();
        return Some(resolved);
    }

    // GNU Make's lowercase wildcard form is equivalent here to the AROS
    // WILDCARD wrapper: CMake receives the pattern and evaluates it against the
    // source directory. Keeping it declarative also works before a Port fetch.
    if let Some(arguments) = outer_make_function(expression, "wildcard") {
        let expanded = substitute(arguments, vars, external, 8);
        if expanded.contains("$(") {
            return None;
        }
        let mut resolved = ResolvedFileList::default();
        for pattern in expanded.split_whitespace() {
            resolved
                .patterns
                .extend(expand_char_classes(pattern, budget)?);
        }
        return (!resolved.patterns.is_empty()).then_some(resolved);
    }

    if let Some(arguments) = outer_make_function(expression, "patsubst") {
        let arguments = split_top_level_arguments(arguments)?;
        if arguments.len() != 3 {
            return None;
        }
        let pattern = substitute(arguments[0], vars, external, 8);
        let replacement = substitute(arguments[1], vars, external, 8);
        if pattern.contains("$(") || replacement.contains("$(") {
            return None;
        }
        let mut resolved = resolve_inner(arguments[2], vars, external, budget, depth + 1)?;
        for list in [&mut resolved.patterns, &mut resolved.excludes] {
            for word in list.iter_mut() {
                budget
                    .charge_emitted(word.len().checked_add(replacement.len())?)
                    .ok()?;
                *word = apply_percent_substitution(word, &pattern, &replacement);
            }
        }
        return Some(resolved);
    }

    if let Some(arguments) = outer_make_function(expression, "notdir") {
        let mut resolved = resolve_inner(arguments, vars, external, budget, depth + 1)?;
        for list in [&mut resolved.patterns, &mut resolved.excludes] {
            for entry in list.iter_mut() {
                *entry = entry.rsplit('/').next().unwrap_or(entry).to_owned();
            }
        }
        return Some(resolved);
    }

    if let Some(arguments) = outer_make_function(expression, "filter-out") {
        let (filters, words) = split_top_level_comma(arguments)?;
        let filters = resolve_inner(filters.trim(), vars, external, budget, depth + 1)?;
        // Pattern filters would need to be evaluated against the fetched
        // directory at build time.  Keep this deliberately bounded to the
        // literal exclusion form that the header publisher uses; anything
        // broader remains an explicit skipped declaration rather than a guess.
        if filters
            .patterns
            .iter()
            .chain(filters.excludes.iter())
            .any(|entry| entry.contains(['*', '?', '[', '%']))
        {
            return None;
        }
        let mut resolved = resolve_inner(words.trim(), vars, external, budget, depth + 1)?;
        resolved.excludes.extend(filters.patterns);
        resolved.excludes.extend(filters.excludes);
        resolved.excludes.sort();
        resolved.excludes.dedup();
        return Some(resolved);
    }

    let mut resolved = ResolvedFileList::default();
    let mut rest = expression;

    // Pull out every `$(call WILDCARD, <globs>)` group. The closing paren must
    // be matched with nesting in mind: `$(call WILDCARD, $(X)/*.h)` would
    // otherwise be cut short at the inner `)`.
    while let Some(start) = rest.find("$(call") {
        let head = &rest[..start];
        push_plain_tokens(head, &mut resolved.patterns, budget)?;
        // `matching_paren` expects to start on the `(`.
        let end = matching_paren(rest, start + 1)?;
        let inner = &rest[start..end];
        let globs = inner.split_once(',').map_or("", |(_, g)| g);
        for g in globs.split_whitespace() {
            // The glob may itself be rooted in a variable, as in
            // `$(call WILDCARD, $(ACPICA_INCLUDES)/*.h)`. Substitute first; the
            // directory part is dropped later by the `dir=` flattening, so only
            // the trailing pattern matters.
            let g = substitute(g, vars, external, 8);
            // A Make construct that survived substitution means we cannot know
            // what this matches; skip the declaration rather than guess.
            if g.contains("$(") {
                return None;
            }
            resolved.patterns.extend(expand_char_classes(&g, budget)?);
        }
        rest = &rest[end + 1..];
    }
    push_plain_tokens(rest, &mut resolved.patterns, budget)?;

    if resolved.patterns.is_empty() {
        return None;
    }
    Some(resolved)
}

/// Adds literal file names, rejecting anything still holding a Make variable.
fn push_plain_tokens(
    text: &str,
    out: &mut Vec<String>,
    budget: &mut EvaluationBudget,
) -> Option<()> {
    for tok in text.split_whitespace() {
        if tok.contains("$(") {
            return None;
        }
        out.extend(expand_char_classes(tok, budget)?);
    }
    Some(())
}

#[test]
fn checked_globs() {
    let resolve = |raw: &str| resolve_file_list(raw, &HashMap::new(), None);
    assert_eq!(
        resolve("[a-c].[hi]").unwrap().patterns,
        ["a.h", "a.i", "b.h", "b.i", "c.h", "c.i"]
    );
    for input in [
        "[a-z]".repeat(12),
        "[ab]".repeat(10000),
        "[!a]".into(),
        "[z-a]".into(),
        format!("{}x{}", "$(sort ".repeat(120), ")".repeat(120)),
    ] {
        assert!(resolve(&input).is_none());
    }
}
