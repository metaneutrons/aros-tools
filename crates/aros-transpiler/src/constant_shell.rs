//! Shell calls whose output depends on nothing but their own text.
//!
//! A recipe uses `$(shell printf … | od … | tr …)` to format a constant. The
//! result is worked out here. The host shell is never started.

use std::fmt::Write as _;

/// The output of `command`, or nothing when it is not such a constant.
pub fn output(command: &str) -> Option<String> {
    let mut stages = stages(command)?.into_iter();
    let print = stages.next()?;
    let (program, arguments) = print.split_first()?;
    if program != "printf" {
        return None;
    }
    let (format, values) = arguments.split_first()?;
    let mut text = printf(format, values)?;
    let mut stages = stages.peekable();
    while let Some(stage) = stages.next() {
        let words: Vec<&str> = stage.iter().map(String::as_str).collect();
        if words == ["od", "-An", "-tx1"] {
            // The spacing of `od` differs between hosts, so it has to go.
            let spacing = stages
                .peek()
                .and_then(|next| deleted(next))
                .is_some_and(|set| set.contains(&' ') && set.contains(&'\n'));
            if !spacing {
                return None;
            }
            let mut dump = String::new();
            for byte in text.bytes() {
                write!(dump, " {byte:02x}").ok()?;
            }
            text = dump;
        } else {
            let set = deleted(&stage)?;
            text.retain(|character| !set.contains(&character));
        }
    }
    (!text.contains(['\n', '\0', '$'])).then_some(text)
}

/// The characters `tr -d` removes.
fn deleted(stage: &[String]) -> Option<Vec<char>> {
    let [program, option, set] = stage else {
        return None;
    };
    if program != "tr" || option != "-d" {
        return None;
    }
    let mut characters = Vec::new();
    let mut rest = set.chars();
    while let Some(character) = rest.next() {
        characters.push(match character {
            '\\' => match rest.next()? {
                'n' => '\n',
                't' => '\t',
                _ => return None,
            },
            // A range or a class.
            '-' | '[' => return None,
            other => other,
        });
    }
    (!characters.is_empty()).then_some(characters)
}

/// Formats with `%s` and `%02x`, one value for each.
fn printf(format: &str, values: &[String]) -> Option<String> {
    let mut output = String::new();
    let mut values = values.iter();
    let mut rest = format;
    while let Some((literal, directive)) = rest.split_once('%') {
        output.push_str(literal);
        rest = if let Some(rest) = directive.strip_prefix("02x") {
            let value = values.next()?;
            // A leading zero would be octal.
            if value.len() > 1 && value.starts_with('0') {
                return None;
            }
            write!(output, "{:02x}", value.parse::<u32>().ok()?).ok()?;
            rest
        } else {
            let rest = directive.strip_prefix('s')?;
            output.push_str(values.next()?);
            rest
        };
    }
    output.push_str(rest);
    (values.next().is_none() && !format.contains('\\') && !format.starts_with('-'))
        .then_some(output)
}

/// Splits a pipeline of plain and quoted words.
fn stages(command: &str) -> Option<Vec<Vec<String>>> {
    let mut stages = vec![Vec::new()];
    let mut word: Option<String> = None;
    let mut characters = command.chars();
    while let Some(character) = characters.next() {
        match character {
            quote @ ('\'' | '"') => {
                let word = word.get_or_insert_default();
                loop {
                    match characters.next()? {
                        end if end == quote => break,
                        '$' | '`' | '\\' if quote == '"' => return None,
                        inner => word.push(inner),
                    }
                }
            }
            ' ' | '\t' | '|' => {
                stages.last_mut()?.extend(word.take());
                if character == '|' {
                    stages.push(Vec::new());
                }
            }
            plain
                if plain.is_ascii_alphanumeric()
                    || matches!(plain, '-' | '_' | '.' | '/' | '%' | ':' | '+' | ',') =>
            {
                word.get_or_insert_default().push(plain);
            }
            _ => return None,
        }
    }
    stages.last_mut()?.extend(word);
    Some(stages)
}

#[cfg(test)]
mod tests {
    use super::output;

    #[test]
    fn a_constant_is_formatted_without_a_shell() {
        for (command, expected) in [
            (
                "printf 'radv %s' \"26.3.0\" | od -An -tx1 | tr -d ' \\n'",
                "726164762032362e332e30",
            ),
            ("printf \"%02x%02x\" 23 1", "1701"),
            ("printf %s a-b | tr -d -", ""),
            ("printf '%s\n' one | tr -d '\\n'", "one"),
        ] {
            let found = output(command);
            if expected.is_empty() {
                assert_eq!(found, None, "{command}");
            } else {
                assert_eq!(found.as_deref(), Some(expected), "{command}");
            }
        }
    }

    #[test]
    fn anything_else_stays_open() {
        for command in [
            "",
            "date +%s",
            "printf '%s' \"$(date)\"",
            "printf '%s' $HOME",
            "printf '%s' *",
            "printf '%s' one two",
            "printf '%s'",
            "printf '%d' 1",
            "printf '%02x' 010",
            "printf 'one\\n'",
            "printf 'one' > file",
            "printf 'one'; date",
            "printf 'one' || date",
            "printf 'one",
            "printf one | od -An -tx1",
            "printf one | od -An -tx1 | tr -d ' '",
            "printf one | tr -d 'a-z'",
            "printf one | sh",
        ] {
            assert_eq!(output(command), None, "{command}");
        }
    }
}
