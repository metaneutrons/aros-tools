//! The small part of the shell that copy recipes use.
//!
//! `if`, `for`, `cd`, `test`, `mkdir`, `echo` and `cp` are evaluated against
//! the source tree and against what the recipe has copied so far, as in a
//! build that starts with an empty image.

use super::{Collector, resolve};
use crate::make_expr::evaluate_make_expr;
use std::collections::BTreeMap;

/// Stands for `$$` while Make references are expanded.
const DOLLAR: char = '\u{1}';
/// Ends the name of a shell variable.
const END: char = '\u{2}';

#[derive(Clone, Default)]
struct Word {
    text: String,
    /// Contains an unquoted `*`, `?` or `[`.
    glob: bool,
    /// Has a quoted part, so it is no keyword.
    quoted: bool,
}

#[derive(Clone)]
enum Token {
    Word(Word),
    /// `;`
    Next,
    /// `&&`
    And,
    /// `>`, or `>>` when it appends.
    Into {
        append: bool,
    },
}

fn tool(name: &str) -> Option<String> {
    let tool = match name {
        "CP" => "cp",
        "MKDIR" => "mkdir -p",
        "ECHO" => "echo",
        "TEST" => "test",
        "IF" => "if",
        "FOR" => "for",
        "NOP" => ":",
        "PYTHON" => "@PYTHON@",
        "Q" => "",
        _ => return None,
    };
    Some(tool.to_owned())
}

/// Whether a line only prints. The Make functions in the text do not matter
/// then, as long as nothing outside them and outside quotes is an operator.
fn is_message(text: &str) -> bool {
    let Some(text) = text.strip_prefix("$(ECHO) ") else {
        return false;
    };
    let mut depth = 0_usize;
    let mut quote = None;
    let mut previous = ' ';
    for character in text.chars() {
        match character {
            '(' if previous == '$' || depth > 0 => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            '\\' | '`' => return false,
            _ if quote == Some(character) => quote = None,
            _ if quote.is_some() => {}
            '"' | '\'' => quote = Some(character),
            '>' | '<' | '|' | '&' | ';' => return false,
            _ => {}
        }
        previous = character;
    }
    true
}

/// Evaluates one recipe line of the rule at `line`.
pub(super) fn run(
    collector: &mut Collector<'_, '_>,
    text: &str,
    line: usize,
) -> Result<(), String> {
    let mut text = text.trim();
    while let Some(rest) = ["@", "+", "$(Q)"].iter().find_map(|p| text.strip_prefix(p)) {
        text = rest.trim_start();
    }
    // A comment for the shell, or a message of whatever content.
    if text.starts_with('#') || is_message(text) {
        return Ok(());
    }
    let text = if let Some(call) = text.strip_prefix('%') {
        let (name, arguments) = call.split_once(char::is_whitespace).unwrap_or((call, ""));
        match name {
            "mkdir_q" | "mkdirs_q" => {
                let arguments = arguments.trim();
                let list = ["dir=", "dirs="]
                    .iter()
                    .find_map(|name| arguments.strip_prefix(name))
                    .unwrap_or(arguments);
                format!("mkdir -p {}", list.trim_matches('"'))
            }
            // Prints a message.
            "fileactionmsg" => return Ok(()),
            _ => return Err(format!("macro %{name} is not understood")),
        }
    } else {
        text.to_owned()
    };
    let context = collector.source.context(line).with_lookup(&tool);
    let text = evaluate_make_expr(&text.replace("$$", &DOLLAR.to_string()), &context)
        .map_err(|error| format!("recipe line `{text}`: {error}"))?;
    let tokens = tokens(&text)?;
    let directory = collector.source.directory();
    Shell {
        collector,
        tokens: &tokens,
        at: 0,
        variables: BTreeMap::new(),
        directory,
    }
    .list(&[], true)
    .map(|_| ())
}

/// Splits a line into words. Pipes, substitutions and redirections other than
/// `>` and `>>` of the standard output fail.
fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut word: Option<Word> = None;
    let mut quote = None;
    let mut characters = text.chars().peekable();
    while let Some(c) = characters.next() {
        if quote == Some(c) {
            quote = None;
        } else if c == DOLLAR {
            if quote == Some('\'') {
                return Err("a quoted dollar sign is not understood".to_owned());
            }
            let braces = characters.next_if_eq(&'{').is_some();
            let mut name = String::new();
            while let Some(c) = characters.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
                name.push(c);
            }
            if name.is_empty() || braces && characters.next() != Some('}') {
                return Err("a shell expansion is not understood".to_owned());
            }
            let word = word.get_or_insert_default();
            word.text.extend([DOLLAR]);
            word.text.push_str(&name);
            word.text.push(END);
            // The value of an unquoted variable could be split or be a pattern.
            word.glob |= quote.is_none();
        } else if quote == Some('\'') {
            word.get_or_insert_default().text.push(c);
        } else if c == '\\' {
            let next = characters.next().ok_or("a line ends with a backslash")?;
            let word = word.get_or_insert_default();
            if quote.is_some() && !matches!(next, '"' | '\\' | '`') {
                word.text.push(c);
            }
            word.text.push(next);
        } else if c == '`' {
            return Err("command substitution is not understood".to_owned());
        } else if quote.is_some() {
            word.get_or_insert_default().text.push(c);
        } else if matches!(c, '"' | '\'') {
            word.get_or_insert_default().quoted = true;
            quote = Some(c);
        } else if c.is_whitespace() || c == ';' || c == '&' {
            tokens.extend(word.take().map(Token::Word));
            if c == ';' {
                tokens.push(Token::Next);
            } else if c == '&' {
                if characters.next() != Some('&') {
                    return Err("a background command is not understood".to_owned());
                }
                tokens.push(Token::And);
            }
        } else if c == '$' {
            // A CMake reference such as `${AROS_SOURCE_DIR}`.
            let word = word.get_or_insert_default();
            word.text.push(c);
            for c in characters.by_ref() {
                word.text.push(c);
                if c == '}' {
                    break;
                }
            }
        } else if c == '>' {
            if word
                .as_ref()
                .is_some_and(|word| word.text.bytes().all(|byte| byte.is_ascii_digit()))
            {
                return Err("a redirection of a numbered file is not understood".to_owned());
            }
            tokens.extend(word.take().map(Token::Word));
            let append = characters.next_if_eq(&'>').is_some();
            tokens.push(Token::Into { append });
        } else if matches!(c, '|' | '<' | '(' | ')') {
            return Err(format!("`{c}` in a recipe line is not understood"));
        } else {
            let word = word.get_or_insert_default();
            word.glob |= matches!(c, '*' | '?' | '[');
            word.text.push(c);
        }
    }
    if quote.is_some() {
        return Err("a quote is not closed".to_owned());
    }
    tokens.extend(word.map(Token::Word));
    Ok(tokens)
}

struct Shell<'t, 'c, 's, 'a> {
    collector: &'c mut Collector<'s, 'a>,
    tokens: &'t [Token],
    at: usize,
    variables: BTreeMap<String, String>,
    directory: String,
}

impl Shell<'_, '_, '_, '_> {
    /// The keyword or command name at the current position.
    fn keyword(&self) -> Option<&str> {
        match self.tokens.get(self.at) {
            Some(Token::Word(word)) if !word.quoted => Some(&word.text),
            _ => None,
        }
    }

    fn expect(&mut self, keyword: &str) -> Result<(), String> {
        while matches!(self.tokens.get(self.at), Some(Token::Next)) {
            self.at += 1;
        }
        if self.keyword() != Some(keyword) {
            return Err(format!("`{keyword}` is missing in a shell statement"));
        }
        self.at += 1;
        Ok(())
    }

    /// Runs commands up to one of the `stop` words and returns the last
    /// status. With `active` unset it only skips them.
    fn list(&mut self, stop: &[&str], active: bool) -> Result<bool, String> {
        let mut status = true;
        let mut chained = true;
        loop {
            match self.tokens.get(self.at) {
                None if stop.is_empty() => return Ok(status),
                None => return Err("a shell statement is not finished".to_owned()),
                Some(Token::Next) => {
                    self.at += 1;
                    chained = true;
                    continue;
                }
                Some(Token::And) => {
                    self.at += 1;
                    chained = status;
                    continue;
                }
                Some(Token::Word(_)) => {}
                Some(Token::Into { .. }) => {
                    return Err("a redirection without a command".to_owned());
                }
            }
            if self.keyword().is_some_and(|word| stop.contains(&word)) {
                return Ok(status);
            }
            let active = active && chained;
            let result = self.command(active)?;
            if active {
                status = result;
            }
        }
    }

    fn command(&mut self, active: bool) -> Result<bool, String> {
        match self.keyword() {
            Some("if") => {
                self.at += 1;
                let condition = self.list(&["then"], active)?;
                self.expect("then")?;
                self.list(&["else", "elif", "fi"], active && condition)?;
                if self.keyword() == Some("else") {
                    self.at += 1;
                    self.list(&["fi"], active && !condition)?;
                }
                self.expect("fi")?;
                Ok(true)
            }
            Some("for") => {
                self.at += 1;
                self.repeat(active)?;
                Ok(true)
            }
            _ => {
                let mut words = Vec::new();
                let mut output = None;
                loop {
                    match self.tokens.get(self.at) {
                        Some(Token::Word(word)) => words.push(word.clone()),
                        Some(Token::Into { append }) => {
                            self.at += 1;
                            let Some(Token::Word(file)) = self.tokens.get(self.at) else {
                                return Err("a redirection without a file".to_owned());
                            };
                            if output.replace((file.clone(), *append)).is_some() {
                                return Err("a command with two outputs".to_owned());
                            }
                        }
                        _ => break,
                    }
                    self.at += 1;
                }
                if !active {
                    return Ok(true);
                }
                match output {
                    Some((file, append)) => self.write(&words, &file, append).map(|()| true),
                    None => self.simple(&words),
                }
            }
        }
    }

    fn repeat(&mut self, active: bool) -> Result<(), String> {
        let name = self.keyword().unwrap_or_default().to_owned();
        self.at += 1;
        self.expect("in")?;
        let mut items = Vec::new();
        while let Some(Token::Word(word)) = self.tokens.get(self.at) {
            if active {
                items.extend(self.files(word)?);
            }
            self.at += 1;
        }
        self.expect("do")?;
        let body = self.at;
        if items.is_empty() {
            self.list(&["done"], false)?;
        }
        for item in items {
            self.at = body;
            self.variables.insert(name.clone(), item);
            self.list(&["done"], true)?;
        }
        self.expect("done")
    }

    /// Replaces the shell variables of a word.
    fn text(&self, word: &Word) -> Result<String, String> {
        let mut text = String::new();
        let mut rest = word.text.as_str();
        while let Some((before, after)) = rest.split_once(DOLLAR) {
            let (name, after) = after.split_once(END).unwrap_or((after, ""));
            let value = self
                .variables
                .get(name)
                .ok_or_else(|| format!("shell variable {name} is not set"))?;
            if word.glob && value.contains(|c: char| c.is_whitespace() || "*?[".contains(c)) {
                return Err(format!("the unquoted value `{value}` would be split"));
            }
            text.push_str(before);
            text.push_str(value);
            rest = after;
        }
        text.push_str(rest);
        Ok(text)
    }

    /// Expands a pattern below the source tree. Any other word is one item.
    fn files(&self, word: &Word) -> Result<Vec<String>, String> {
        let text = self.text(word)?;
        if !word.glob || !text.contains(['*', '?', '[']) {
            return Ok(vec![text]);
        }
        let pattern = resolve(&text, &self.directory)?;
        let Some(relative) = pattern.strip_prefix(super::SOURCE) else {
            return Err(format!("the pattern {text} is outside the source tree"));
        };
        let root = self.collector.source.root;
        let full = format!(
            "{}{relative}",
            glob::Pattern::escape(&root.to_string_lossy())
        );
        let options = glob::MatchOptions {
            case_sensitive: true,
            require_literal_separator: true,
            require_literal_leading_dot: true,
        };
        let below = |path: &std::path::Path| {
            path.strip_prefix(root)
                .ok()
                .map(|path| format!("{}/{}", super::SOURCE, path.to_string_lossy()))
        };
        let mut files = glob::glob_with(&full, options)
            .map_err(|error| format!("pattern {text}: {error}"))?
            .filter_map(Result::ok)
            .filter_map(|path| below(&path))
            .collect::<Vec<_>>();
        files.sort();
        // The shell keeps a relative pattern relative.
        if !text.starts_with("${") {
            let prefix = format!("{}/", self.directory);
            for file in &mut files {
                if let Some(relative) = file.strip_prefix(&prefix) {
                    *file = relative.to_owned();
                }
            }
        }
        Ok(files)
    }

    fn simple(&mut self, words: &[Word]) -> Result<bool, String> {
        let Some((name, arguments)) = words.split_first() else {
            return Ok(true);
        };
        match name.text.as_str() {
            ":" | "true" | "echo" => Ok(true),
            "mkdir" => {
                for word in arguments.iter().filter(|word| word.text != "-p") {
                    let path = resolve(&self.text(word)?, &self.directory)?;
                    if !self.collector.installs(&path) {
                        return Err(format!("directory {path} is outside the system image"));
                    }
                    self.collector.directories.insert(path);
                }
                Ok(true)
            }
            "cd" => {
                let [word] = arguments else {
                    return Err("`cd` without one directory".to_owned());
                };
                let path = resolve(&self.text(word)?, &self.directory)?;
                if !self.collector.is_source(&path, true) && !self.collector.installs(&path) {
                    return Err(format!("{path} is not a source directory"));
                }
                self.directory = path;
                Ok(true)
            }
            "[" => match arguments.split_last() {
                Some((end, arguments)) if end.text == "]" => self.test(arguments),
                _ => Err("`[` without `]`".to_owned()),
            },
            "test" => self.test(arguments),
            "cp" => self.copy(arguments).map(|()| true),
            other => {
                let words = words
                    .iter()
                    .map(|word| self.text(word))
                    .collect::<Result<Vec<_>, _>>()?;
                if !self.collector.runs_program(&words) {
                    return Err(format!("command `{other}` is not understood"));
                }
                self.collector
                    .command(&self.directory, words)
                    .map(|()| true)
            }
        }
    }

    /// `echo text > file`. The output of any other command is unknown.
    fn write(&mut self, words: &[Word], file: &Word, append: bool) -> Result<(), String> {
        let Some((name, words)) = words.split_first().filter(|(name, _)| name.text == "echo")
        else {
            return Err("`>` after a command other than `echo` is not understood".to_owned());
        };
        let mut texts = Vec::new();
        for word in words {
            let text = self.text(word)?;
            // Shells differ in what `echo` does with these.
            if text.contains('\\') || texts.is_empty() && text.starts_with('-') {
                return Err(format!("`{} {text}` is not plain text", name.text));
            }
            if word.glob && text.contains(['*', '?', '[']) {
                return Err(format!("the pattern {text} in a text is not understood"));
            }
            texts.push(text);
        }
        let file = resolve(&self.text(file)?, &self.directory)?;
        self.collector.write(&file, &texts.join(" "), append)
    }

    fn test(&self, words: &[Word]) -> Result<bool, String> {
        let texts = words
            .iter()
            .map(|word| self.text(word))
            .collect::<Result<Vec<_>, _>>()?;
        let texts = texts.iter().map(String::as_str).collect::<Vec<_>>();
        match texts.as_slice() {
            ["!", _, ..] => self.test(&words[1..]).map(|result| !result),
            [kind @ ("-d" | "-e" | "-f"), path] => {
                let path = resolve(path, &self.directory)?;
                let collector = &*self.collector;
                let file = collector.is_source(&path, false)
                    || collector.has(&path)
                    // A built file is there when the copy runs.
                    || collector.builders(&path).next().is_some()
                    || collector.fetches(&path).next().is_some();
                let directory =
                    collector.is_source(&path, true) || collector.directories.contains(&path);
                Ok(match *kind {
                    "-d" => directory,
                    "-f" => file,
                    _ => file || directory,
                })
            }
            [left, operator @ ("=" | "!="), right]
                if !left.contains("${") && !right.contains("${") =>
            {
                Ok((left == right) == (*operator == "="))
            }
            _ => Err(format!("test `{}` is not understood", texts.join(" "))),
        }
    }

    fn copy(&mut self, words: &[Word]) -> Result<(), String> {
        let words = words
            .iter()
            .filter(|word| !matches!(word.text.as_str(), "-a" | "-f" | "-p"))
            .collect::<Vec<_>>();
        if let Some(option) = words.iter().find(|word| word.text.starts_with('-')) {
            return Err(format!("`cp {}` is not understood", option.text));
        }
        let Some((target, sources)) = words.split_last().filter(|(_, s)| !s.is_empty()) else {
            return Err("`cp` without a source and a target".to_owned());
        };
        let target = self.text(target)?;
        let path = resolve(&target, &self.directory)?;
        let mut files = Vec::new();
        for word in sources {
            let found = self.files(word)?;
            if found.is_empty() {
                return Err(format!("no file matches {}", word.text));
            }
            files.extend(found);
        }
        // `cp a b dir`, and in a loop `cp "$file" dir`: a second file would
        // otherwise overwrite the first.
        let repeated =
            !self.variables.is_empty() && words.last().is_some_and(|w| !w.text.contains(DOLLAR));
        let directory = files.len() > 1
            || target.ends_with('/')
            || repeated
            || self.collector.is_directory(&path);
        for file in files {
            let file = resolve(&file, &self.directory)?;
            if self.collector.is_source(&file, true) {
                return Err(format!("{file} is a directory"));
            }
            let destination = if directory {
                format!("{path}/{}", file.rsplit('/').next().unwrap_or(&file))
            } else {
                path.clone()
            };
            self.collector.copy(&file, &destination)?;
        }
        Ok(())
    }
}
