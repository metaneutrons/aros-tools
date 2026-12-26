//! Values a text recipe reads from a second fetched file.
//!
//! ```text
//! @version=`$(SED) -n "s|^version_info='\([0-9:]*\)'.*|\1|p" FILE | tr ':' '.'`; \
//!  if [ -z "$$version" ]; then $(ECHO) "ERROR" >&2 ; exit 1 ; fi; \
//!  $(SED) -e "s|@VERSION@|$$version|" $< >$@
//! ```
//!
//! The value exists only once the port is unpacked. The declaration therefore
//! keeps where it stands, and the build reads it there.

use super::{safe_cmake_path, PORTS_PATH_ROOTS};
use crate::make_expr::{evaluate_make_expr, MakeExprContext};

/// One value taken from the only matching line of a fetched file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkTextValue {
    /// Shell variable of the recipe. A replacement names it as `@{name}`.
    pub name: String,
    /// CMake path of the file below the extraction directory.
    pub file: String,
    /// Literal text between the start of the line and the value.
    pub prefix: String,
    /// Characters the value consists of, as the inside of a bracket expression.
    pub characters: String,
    /// Literal text that follows the value.
    pub suffix: String,
    /// Character to replace in the value and its replacement.
    pub translate: Option<(char, char)>,
}

impl SdkTextValue {
    /// Encodes the value for `aros_transform_sdk_text(VALUES ...)`.
    #[must_use]
    pub fn cmake_argument(&self) -> String {
        let (from, to) = self.translate.map_or_else(Default::default, |(from, to)| {
            (from.to_string(), to.to_string())
        });
        [
            &self.name,
            &self.file,
            &self.prefix,
            &self.characters,
            &self.suffix,
            &from,
            &to,
        ]
        .map(String::as_str)
        .join("|")
    }
}

fn identifier(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Text without a meaning in a `sed` or CMake expression.
fn literal(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"_=:/@%'\" -".contains(&byte))
}

fn bracket_expression(characters: &str) -> bool {
    !characters.is_empty()
        && characters
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
}

/// Splits a recipe into the value it reads and the `sed` command that uses it.
/// The command keeps its leading tab and `@`.
pub(super) fn split_captured_value(
    command: &str,
    context: &MakeExprContext<'_>,
) -> Option<(SdkTextValue, String)> {
    let (name, rest) = command.strip_prefix("\t@")?.split_once("=`")?;
    let (capture, rest) = rest.split_once('`')?;
    if !identifier(name) {
        return None;
    }
    let mut statements = statements(rest.trim_start().strip_prefix(';')?)?.into_iter();
    // The recipe has to fail without a value, because the build does.
    if statements.next()? != format!("if [ -z \"$${name}\" ]") {
        return None;
    }
    let mut statement = statements.next()?.strip_prefix("then ")?.trim().to_owned();
    while statement != "exit 1" {
        let message = statement.strip_prefix("$(ECHO) \"")?.strip_suffix(">&2")?;
        let message = message.trim_end().strip_suffix('"')?;
        if message.contains(['"', '`', '\\']) || message.contains("$$") {
            return None;
        }
        statement = statements.next()?;
    }
    if statements.next()? != "fi" {
        return None;
    }
    let sed = statements.next()?;
    if statements.next().is_some() {
        return None;
    }
    let value = parse_capture(name, capture, context)?;
    Some((value, format!("\t@{sed}")))
}

/// The statements of a command list. Quoted text may contain `;`.
fn statements(text: &str) -> Option<Vec<String>> {
    let mut found = vec![String::new()];
    let mut quote = None;
    for character in text.chars() {
        match (character, quote) {
            (';', None) => {
                found.push(String::new());
                continue;
            }
            ('\'' | '"', None) => quote = Some(character),
            (_, Some(open)) if open == character => quote = None,
            _ => {}
        }
        found.last_mut()?.push(character);
    }
    quote
        .is_none()
        .then(|| found.iter().map(|text| text.trim().to_owned()).collect())
}

/// Reads `$(SED) -n "s|^PREFIX\([CHARACTERS]*\)SUFFIX.*|\1|p" FILE | tr 'A' 'B'`.
fn parse_capture(name: &str, capture: &str, context: &MakeExprContext<'_>) -> Option<SdkTextValue> {
    let (expression, rest) = capture
        .trim()
        .strip_prefix("$(SED) -n \"s|^")?
        .split_once(".*|\\1|p\" ")?;
    let (prefix, tail) = expression.split_once("\\([")?;
    let (characters, suffix) = tail.split_once("]*\\)")?;
    let (file, translate) = match rest.split_once('|') {
        None => (rest, None),
        Some((file, command)) => {
            let words = command.split_whitespace().collect::<Vec<_>>();
            let ["tr", from, to] = words[..] else {
                return None;
            };
            let single = |word: &str| {
                let mut characters = word.strip_prefix('\'')?.strip_suffix('\'')?.chars();
                let character = characters.next()?;
                (characters.next().is_none()
                    && (character.is_ascii_alphanumeric() || "_.:-".contains(character)))
                .then_some(character)
            };
            (file, Some((single(from)?, single(to)?)))
        }
    };
    let file = evaluate_make_expr(file.trim(), context).ok()?;
    (!prefix.is_empty()
        && literal(prefix)
        && !prefix.contains('"')
        && literal(suffix)
        && !suffix.contains('"')
        && bracket_expression(characters)
        && safe_cmake_path(&file, PORTS_PATH_ROOTS)
        && !file.contains(char::is_whitespace))
    .then(|| SdkTextValue {
        name: name.to_owned(),
        file,
        prefix: prefix.to_owned(),
        characters: characters.to_owned(),
        suffix: suffix.to_owned(),
        translate,
    })
}
