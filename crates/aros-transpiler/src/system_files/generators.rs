//! Recipe commands that run a program to make files.
//!
//! The program is a Python script of the source tree or a tool that the build
//! compiles for its host. The command is kept as it is written. For a rule of
//! a file, Make expects that file from it. The recipe of a metatarget names
//! only the directories it writes to, so these stand for the unknown files.

use super::{is_below, is_system, resolve, Automatic, Collector, PORTS, SOURCE};
use crate::ast::SystemGenerator;

const PYTHON: &str = "@PYTHON@";
const TOOLS: &str = "${AROS_BUILD_DIR}/hosttools";

/// The path a word names, also behind an option such as `--output=`.
fn path(word: &str) -> Option<&str> {
    word.find("${").map(|start| &word[start..])
}

impl Collector<'_, '_> {
    /// Whether the build makes `file` as a program for its host.
    pub(super) fn is_tool(&self, file: &str) -> bool {
        is_below(file, TOOLS)
            || self.parsed.targets.iter().any(|target| {
                target.host_compiler && self.builders(file).any(|name| name == target.mmake_name)
            })
    }

    /// Whether a command line starts with a program this module can run.
    pub(super) fn runs_program(&self, words: &[String]) -> bool {
        words.first().is_some_and(|program| {
            program == PYTHON
                || resolve(program, &self.source.directory()).is_ok_and(|path| self.is_tool(&path))
        })
    }

    /// Keeps one command for [`Self::generate`].
    pub(super) fn command(&mut self, directory: &str, words: Vec<String>) -> Result<(), String> {
        if words[0] == PYTHON
            && !words.get(1).is_some_and(|script| {
                resolve(script, directory).is_ok_and(|script| self.is_source(&script, false))
            })
        {
            return Err("the Python script is not a source file".to_owned());
        }
        if let Some(word) = words
            .iter()
            .find(|word| word.contains(|c: char| c.is_control() || matches!(c, ';' | '"' | '\\')))
        {
            return Err(format!("the argument `{word}` is not plain"));
        }
        self.commands.push((directory.to_owned(), words));
        Ok(())
    }

    /// Turns the commands of one finished recipe into a generator.
    pub(super) fn generate(&mut self, automatic: &Automatic<'_>) -> Result<(), String> {
        let commands = std::mem::take(&mut self.commands);
        if commands.is_empty() {
            return Ok(());
        }
        let output = is_system(automatic.target).then(|| automatic.target.to_owned());
        let mut inputs = automatic
            .inputs
            .iter()
            .filter(|input| !self.is_meta(input) && !self.directories.contains(*input))
            .cloned()
            .collect::<Vec<_>>();
        let mut directories = Vec::new();
        let mut created = Vec::new();
        for (at, words) in &commands {
            for word in words {
                let named = match path(word) {
                    Some(path) => resolve(path, at)?,
                    // A plain name is a file only when the source has it.
                    None => match resolve(word, at) {
                        Ok(path) if self.is_source(&path, false) => path,
                        _ => continue,
                    },
                };
                let source =
                    is_below(&named, SOURCE) || PORTS.iter().any(|root| is_below(&named, root));
                if source || self.is_tool(&named) {
                    self.input(&named)?;
                    inputs.push(named);
                } else if !is_system(&named) {
                    return Err(format!("{named} is outside the system image"));
                } else if self.copies.contains_key(&named) || self.texts.contains_key(&named) {
                    inputs.push(named);
                } else {
                    if self.directories.contains(&named) {
                        created.push(named.clone());
                    }
                    if output.is_none() {
                        directories.push(named);
                    }
                }
            }
        }
        if output.is_none() && directories.is_empty() {
            return Err("a command names no file of the system image".to_owned());
        }
        for list in [&mut inputs, &mut directories, &mut created] {
            list.sort();
            list.dedup();
        }
        self.generated.insert(
            automatic.target.to_owned(),
            SystemGenerator {
                output,
                directories,
                created,
                commands,
                inputs,
            },
        );
        Ok(())
    }
}
