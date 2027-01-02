//! Hand-written rules that put files into the system image.
//!
//! Many recipes install data without a macro: a rule per file, a pattern rule
//! such as `$(FONTSDIR)/% : %`, or a shell loop in the recipe of the
//! metatarget itself. They end in `$(CP)`, write a text with `$(ECHO)` or run a
//! [generator](generators).
//! This module follows the prerequisites of a metatarget the way Make does and
//! works out which file each recipe makes from what. No recipe text is executed
//! here: the shell subset in [`shell`] is evaluated against the source tree, and
//! a recipe with any other command is reported and left out as a whole.
//!
//! A recipe is only read for a metatarget that nothing else produces, so one with
//! a dedicated model keeps it. A rule without a recipe adds prerequisites to the
//! recipe of a macro, and Make makes those files too.

use crate::ast::{MetaTargetRule, ParsedMmakefile, SystemFilesDecl, SystemGenerator};
use crate::make_expr::{MakeExprContext, evaluate_make_expr, evaluate_source_list};
use crate::make_vars::{ConditionalTruth, VarScope};
use crate::native_meta_providers::RejectedProvider;
use crate::recipe_generators::{split_rule, stem, target_variable};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod generators;
mod shell;

const SOURCE: &str = "${AROS_SOURCE_DIR}";
const SYSTEM: &str = "${AROS_BUILD_DIR}/SYS";
/// The SDK has models of its own.
const DEVELOPER: &str = "${AROS_BUILD_DIR}/SYS/Developer";
/// Tests and debugging aids, which only lie in the same directory.
const DEBUG: &str = "${AROS_BUILD_DIR}/SYS/Developer/Debug";
const PORTS: [&str; 2] = ["${AROS_PORTS_DIR}", "${AROS_PORTS_SOURCE_DIR}"];
/// The headers of the SDK.
const INCLUDES: &str = "${AROS_BUILD_DIR}/SYS/Developer/include";
/// The headers of the build, as the configuration of the source tree names
/// their directory and as the engine does.
const BUILD_INCLUDES: [&str; 2] = ["${AROS_BUILD_DIR}/gen/include", "${AROS_GENINC_DIR}"];
const MAX_FILES: usize = 4096;

/// One mmakefile as the parser read it.
pub struct Source<'a> {
    pub joined: &'a str,
    pub states: Option<&'a [ConditionalTruth]>,
    pub scope: &'a VarScope,
    pub dirs: &'a crate::dirs::DirVars,
    pub root: &'a Path,
    pub rel_dir: &'a Path,
    /// Source-relative path of the mmakefile, for reports.
    pub file: &'a Path,
}

impl Source<'_> {
    pub const fn context(&self, line: usize) -> MakeExprContext<'_> {
        MakeExprContext::new(self.scope, self.dirs, line, self.root, self.rel_dir)
    }

    pub fn directory(&self) -> String {
        format!(
            "{SOURCE}/{}",
            self.rel_dir.to_string_lossy().replace('\\', "/")
        )
    }
}

/// Whether `path` is `directory` or lies below it.
fn is_below(path: &str, directory: &str) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether `path` belongs to the system image without its SDK.
fn is_system(path: &str) -> bool {
    is_below(path, SYSTEM) && (!is_below(path, DEVELOPER) || is_below(path, DEBUG))
}

/// Makes `path` absolute and removes `.` and `..`.
pub fn resolve(path: &str, directory: &str) -> Result<String, String> {
    if path.starts_with('/') {
        return Err(format!("{path} is an absolute host path"));
    }
    let full = if path.starts_with("${") {
        path.to_owned()
    } else {
        format!("{directory}/{path}")
    };
    let mut parts = Vec::new();
    for part in full.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            ".." => return Err(format!("{path} leaves its root directory")),
            _ if part.contains(|c: char| c.is_control() || matches!(c, ';' | '"' | '\\')) => {
                return Err(format!("{path} is not a plain file name"));
            }
            _ => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

pub struct Rule<'a> {
    /// The metatarget or the evaluated files, possibly with one `%`.
    pub targets: Vec<String>,
    /// The target pattern of a static pattern rule.
    pub pattern: Option<String>,
    pub prerequisites: &'a str,
    pub line: usize,
    /// Active recipe lines, `None` when a Make conditional is undecided.
    pub recipe: Option<Vec<&'a str>>,
}

/// Reads all active rules and their recipes.
pub fn rules<'a>(source: &Source<'a>) -> Vec<Rule<'a>> {
    let lines = source.joined.lines().collect::<Vec<_>>();
    let state = |line: usize| {
        source.states.map_or(ConditionalTruth::True, |states| {
            states
                .get(line)
                .copied()
                .unwrap_or(ConditionalTruth::Unknown)
        })
    };
    let mut rules = Vec::new();
    for (line, text) in lines.iter().copied().enumerate() {
        if text.starts_with(['#', '\t', '%', ' ']) || state(line) != ConditionalTruth::True {
            continue;
        }
        let Some((targets, rest)) = split_rule(text) else {
            continue;
        };
        if target_variable(rest).is_some() {
            continue;
        }
        let (pattern, prerequisites) = match split_rule(rest) {
            Some((pattern, rest)) => (Some(pattern), rest),
            None => (None, rest),
        };
        let context = source.context(line);
        let Ok(targets) = evaluate_source_list(targets, &context) else {
            continue;
        };
        let pattern = match pattern.map(|pattern| evaluate_make_expr(pattern, &context)) {
            Some(Ok(pattern)) => Some(pattern.trim().to_owned()),
            Some(Err(_)) => continue,
            None => None,
        };
        let mut recipe = Some(Vec::new());
        for (at, text) in lines.iter().copied().enumerate().skip(line + 1) {
            if text.starts_with('\t') {
                match state(at) {
                    ConditionalTruth::True => {
                        if let Some(recipe) = &mut recipe {
                            recipe.push(text.trim());
                        }
                    }
                    ConditionalTruth::False => {}
                    ConditionalTruth::Unknown => recipe = None,
                }
            } else if !text.trim().is_empty()
                && !text.starts_with('#')
                && !crate::recipe_generators::is_conditional(text)
            {
                break;
            }
        }
        rules.push(Rule {
            targets,
            pattern,
            prerequisites,
            line,
            recipe,
        });
    }
    rules
}

/// The values of `$@`, `$<`, `$^`, `$?` and `$*` in one recipe.
#[derive(Default)]
struct Automatic<'a> {
    target: &'a str,
    inputs: &'a [String],
    stem: Option<&'a str>,
}

impl Automatic<'_> {
    fn replace(&self, line: &str) -> String {
        let first = self.inputs.first().map_or("", String::as_str);
        let split = |path: &str| {
            let (directory, file) = path.rsplit_once('/').unwrap_or((".", path));
            (directory.to_owned(), file.to_owned())
        };
        let (target_dir, target_file) = split(self.target);
        let (first_dir, first_file) = split(first);
        [
            ("$(@D)", target_dir.as_str()),
            ("$(@F)", &target_file),
            ("$(<D)", &first_dir),
            ("$(<F)", &first_file),
            ("$@", self.target),
            ("$<", first),
            ("$^", &self.inputs.join(" ")),
            // A file that does not exist yet is older than every input.
            ("$?", &self.inputs.join(" ")),
            ("$*", self.stem.unwrap_or_default()),
        ]
        .into_iter()
        .fold(line.to_owned(), |line, (name, value)| {
            line.replace(name, value)
        })
    }
}

/// Follows the prerequisites of one metatarget and collects its copies.
struct Collector<'s, 'a> {
    source: &'s Source<'a>,
    parsed: &'s ParsedMmakefile,
    rules: &'s [Rule<'a>],
    /// Destination to source.
    copies: BTreeMap<String, String>,
    /// File to its whole text.
    texts: BTreeMap<String, String>,
    directories: BTreeSet<String>,
    /// Whether headers of the SDK are read as well. A metatarget that something
    /// else produces gets them from there.
    headers: bool,
    /// Directories that `%rule_makedirs` creates.
    made: &'s BTreeSet<String>,
    /// Commands of the recipe that is being read, with their directory.
    commands: Vec<(String, Vec<String>)>,
    /// Per file or metatarget, how its recipe generates it.
    generated: BTreeMap<String, SystemGenerator>,
    /// Targets that build or fetch an input.
    producers: BTreeSet<String>,
    /// Other metatargets named as prerequisites.
    metas: BTreeSet<String>,
    done: BTreeSet<String>,
}

impl<'a> Collector<'_, 'a> {
    /// Whether the recipes that are read may make `path`.
    fn installs(&self, path: &str) -> bool {
        is_system(path)
            || self.headers && (is_below(path, INCLUDES) || is_below(path, BUILD_INCLUDES[0]))
    }

    fn owner(&mut self, owner: &str) -> Result<(), String> {
        let rules = self.rules;
        for rule in rules.iter().filter(|rule| rule.targets == [owner]) {
            let inputs = self.prerequisites(rule, None)?;
            self.run(
                rule,
                &Automatic {
                    target: owner,
                    inputs: &inputs,
                    stem: None,
                },
            )?;
        }
        Ok(())
    }

    /// Provides every prerequisite of `rule` and returns the normal ones.
    fn prerequisites(
        &mut self,
        rule: &Rule<'a>,
        stem: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let (normal, order) = self.inputs(rule, stem)?;
        for input in &normal {
            self.provide(input)?;
        }
        for directory in order {
            // An order-only prerequisite is a directory unless a rule in this
            // file makes it a file.
            if self.installs(&directory) && self.provider(&directory)?.is_none() {
                self.directories.insert(directory);
            } else {
                self.provide(&directory)?;
            }
        }
        Ok(normal)
    }

    fn inputs(
        &self,
        rule: &Rule<'a>,
        stem: Option<&str>,
    ) -> Result<(Vec<String>, Vec<String>), String> {
        let (normal, order) = rule
            .prerequisites
            .split_once('|')
            .unwrap_or((rule.prerequisites, ""));
        let context = self.source.context(rule.line);
        let list = |text: &str| -> Result<Vec<String>, String> {
            evaluate_source_list(text, &context)
                .map_err(|error| format!("prerequisites `{}`: {error}", text.trim()))?
                .into_iter()
                .map(|file| {
                    let file =
                        stem.map_or_else(|| file.clone(), |stem| file.replacen('%', stem, 1));
                    if self.is_meta(&file) {
                        Ok(file)
                    } else {
                        resolve(&file, &self.source.directory())
                    }
                })
                .collect()
        };
        Ok((list(normal)?, list(order)?))
    }

    /// Whether `name` is a metatarget of this mmakefile and not a source file.
    fn is_meta(&self, name: &str) -> bool {
        !name.contains(['/', '$'])
            && (self.parsed.make_meta_providers.iter().any(|m| m == name)
                || self.parsed.meta_rules.iter().any(|rule| rule.name == name)
                || self.parsed.copy_directories.iter().any(|c| c.name == name)
                || self.parsed.targets.iter().any(|t| t.mmake_name == name))
            && !self.is_source(&format!("{}/{name}", self.source.directory()), false)
    }

    /// Whether `path` is a regular file, or a directory, of the source tree.
    fn is_source(&self, path: &str, directory: bool) -> bool {
        let Some(relative) = path.strip_prefix(SOURCE) else {
            return false;
        };
        let path = self.source.root.join(relative.trim_start_matches('/'));
        std::fs::symlink_metadata(path).is_ok_and(|metadata| {
            if directory {
                metadata.is_dir()
            } else {
                metadata.is_file()
            }
        })
    }

    /// Makes sure that a prerequisite exists when the copy runs.
    fn provide(&mut self, file: &str) -> Result<(), String> {
        if self.is_meta(file) {
            self.metas.insert(file.to_owned());
            return Ok(());
        }
        if !self.installs(file) {
            return self.input(file);
        }
        if self.made.contains(file) {
            self.directories.insert(file.to_owned());
        }
        if self.directories.contains(file) || !self.done.insert(file.to_owned()) {
            return Ok(());
        }
        let rules = self.rules;
        let Some((index, stem)) = self.provider(file)? else {
            return self.input(file);
        };
        let rule = &rules[index];
        let inputs = self.prerequisites(rule, stem.as_deref())?;
        let made = self.copies.len() + self.texts.len();
        self.run(
            rule,
            &Automatic {
                target: file,
                inputs: &inputs,
                stem: stem.as_deref(),
            },
        )?;
        // `if [ -f $< ]` skips a directory that a wildcard found.
        let skipped = inputs
            .first()
            .is_some_and(|input| self.is_source(input, true));
        // Make does not check that a recipe writes its target. One that writes
        // other files is complete.
        let others = self.copies.len() + self.texts.len() > made;
        if self.has(file) || self.directories.contains(file) || skipped || others {
            Ok(())
        } else {
            Err(format!("the recipe of {file} does not write it"))
        }
    }

    /// The rule Make would use for `file`, with the stem of a pattern.
    fn provider(&self, file: &str) -> Result<Option<(usize, Option<String>)>, String> {
        let mut explicit = None;
        let mut implicit: Option<(usize, String)> = None;
        for (index, rule) in self.rules.iter().enumerate() {
            if let Some(pattern) = &rule.pattern {
                if rule.targets.iter().any(|target| target == file) {
                    let stem = stem(pattern, file)
                        .ok_or_else(|| format!("{file} does not match its pattern {pattern}"))?;
                    explicit = Some((index, Some(stem.to_owned())));
                }
            } else if rule.targets.iter().any(|target| target == file) {
                // It only adds prerequisites. Make looks for the recipe in
                // another rule.
                if rule.recipe.as_ref().is_some_and(Vec::is_empty) {
                    continue;
                }
                if explicit.replace((index, None)).is_some() {
                    return Err(format!("{file} has more than one rule"));
                }
            } else {
                for target in &rule.targets {
                    let Some(stem) = stem(target, file) else {
                        continue;
                    };
                    // Make takes the first pattern with the shortest stem
                    // whose prerequisites exist.
                    let shorter = implicit
                        .as_ref()
                        .is_none_or(|(_, known)| stem.len() < known.len());
                    if shorter
                        && self.inputs(rule, Some(stem)).is_ok_and(|(inputs, _)| {
                            inputs.iter().all(|input| {
                                self.is_source(input, false)
                                    || self.is_source(input, true)
                                    || self.fetches(input).next().is_some()
                                    || self.is_tool(input)
                            })
                        })
                    {
                        implicit = Some((index, stem.to_owned()));
                    }
                }
            }
        }
        Ok(explicit.or_else(|| implicit.map(|(index, stem)| (index, Some(stem)))))
    }

    /// The `%fetch` declarations of this mmakefile that provide `path`.
    fn fetches<'p>(&'p self, path: &'p str) -> impl Iterator<Item = &'p str> {
        self.parsed
            .fetches
            .iter()
            .filter(move |fetch| {
                [&fetch.destination, &fetch.location]
                    .into_iter()
                    .map(|directory| directory.trim_end_matches('/'))
                    // Everything lies below the roots, so they prove nothing.
                    .any(|directory| {
                        !directory.is_empty()
                            && !PORTS.contains(&directory)
                            && is_below(path, directory)
                    })
            })
            .map(|fetch| fetch.name.as_str())
    }

    /// The programs and modules of this mmakefile that are linked as `file`.
    fn builders<'p>(&'p self, file: &'p str) -> impl Iterator<Item = &'p str> {
        self.parsed
            .targets
            .iter()
            .filter(move |target| {
                file.rsplit_once('/').is_some_and(|(directory, name)| {
                    target
                        .target_dir
                        .as_ref()
                        .is_none_or(|known| known.trim_end_matches('/') == directory)
                        && crate::graph::target_file_name(target).as_deref() == Some(name)
                })
            })
            .map(|target| target.mmake_name.as_str())
    }

    /// Accepts `file` as something that can be copied.
    fn input(&mut self, file: &str) -> Result<(), String> {
        if self.is_source(file, false) || self.is_source(file, true) {
            return Ok(());
        }
        if self.has(file) {
            return Ok(());
        }
        let producers = if PORTS.iter().any(|root| is_below(file, root)) {
            self.fetches(file).map(str::to_owned).collect::<Vec<_>>()
        } else {
            self.builders(file).map(str::to_owned).collect()
        };
        if producers.is_empty() && !self.is_tool(file) {
            return Err(format!("nothing provides {file}"));
        }
        self.producers.extend(producers);
        Ok(())
    }

    /// Whether a recipe read so far makes `file`.
    fn has(&self, file: &str) -> bool {
        self.copies.contains_key(file)
            || self.texts.contains_key(file)
            || self.generated.contains_key(file)
    }

    /// Whether the recipes read so far do nothing.
    const fn is_empty(&self) -> bool {
        self.copies.is_empty()
            && self.texts.is_empty()
            && self.directories.is_empty()
            && self.generated.is_empty()
            && self.producers.is_empty()
    }

    fn declaration(self, owner: &str, line: usize) -> SystemFilesDecl {
        let place = |path: String| {
            if is_below(&path, BUILD_INCLUDES[0]) {
                path.replacen(BUILD_INCLUDES[0], BUILD_INCLUDES[1], 1)
            } else {
                path
            }
        };
        SystemFilesDecl {
            owner: owner.to_owned(),
            file: self.source.file.display().to_string(),
            line,
            copies: self
                .copies
                .into_iter()
                .map(|(destination, source)| (source, place(destination)))
                .collect(),
            texts: self.texts.into_iter().collect(),
            directories: self.directories.into_iter().map(place).collect(),
            generated: self.generated.into_values().collect(),
            producers: self.producers.into_iter().collect(),
            dependencies: self.metas.into_iter().collect(),
        }
    }

    fn is_directory(&self, path: &str) -> bool {
        self.directories.contains(path)
            || self
                .copies
                .keys()
                .any(|file| file != path && is_below(file, path))
            || self
                .parsed
                .copy_directories
                .iter()
                .any(|copy| is_below(copy.destination.trim_end_matches('/'), path))
    }

    fn run(&mut self, rule: &Rule<'a>, automatic: &Automatic<'_>) -> Result<(), String> {
        let recipe = rule
            .recipe
            .as_ref()
            .ok_or("a Make conditional in the recipe is undecided")?;
        let copies = self.copies.len();
        for line in recipe {
            shell::run(self, &automatic.replace(line), rule.line)?;
        }
        if !self.commands.is_empty() && self.copies.len() != copies {
            return Err("a recipe both copies files and runs a program".to_owned());
        }
        self.generate(automatic)
    }

    /// Puts one line of text into a file.
    fn write(&mut self, file: &str, line: &str, append: bool) -> Result<(), String> {
        if !is_system(file) || self.is_directory(file) {
            return Err(format!("{file} is not a file of the system image"));
        }
        if self.copies.contains_key(file) || !append && self.texts.contains_key(file) {
            return Err(format!("{file} is written twice"));
        }
        let text = self.texts.entry(file.to_owned()).or_default();
        text.push_str(line);
        text.push('\n');
        Ok(())
    }

    fn copy(&mut self, source: &str, destination: &str) -> Result<(), String> {
        if !self.installs(destination) || destination == SYSTEM {
            return Err(format!("{destination} is outside the system image"));
        }
        if self.copies.len() >= MAX_FILES {
            return Err("too many files".to_owned());
        }
        if self.texts.contains_key(destination) {
            return Err(format!("{destination} is written twice"));
        }
        self.input(source)?;
        match self
            .copies
            .insert(destination.to_owned(), source.to_owned())
        {
            Some(known) if known != source => Err(format!(
                "{destination} is copied from {known} and from {source}"
            )),
            _ => Ok(()),
        }
    }
}

/// The directories that `%rule_makedirs` creates in the system image.
fn made_directories(source: &Source<'_>) -> BTreeSet<String> {
    crate::parser::macro_invocations(source.joined)
        .iter()
        .filter(|call| {
            call.name == "rule_makedirs"
                && source.states.is_none_or(|states| {
                    states.get(call.line).copied() == Some(ConditionalTruth::True)
                })
        })
        .filter_map(|call| {
            let list = crate::parser::macro_arg(&call.args, "dirs")?;
            evaluate_source_list(&list, &source.context(call.line)).ok()
        })
        .flatten()
        .filter_map(|directory| resolve(&directory, &source.directory()).ok())
        .filter(|directory| is_system(directory))
        .collect()
}

/// The `#MM` dependencies of the metatargets whose rules name `owner`.
///
/// `MetaMake` builds them before it starts Make for the outer metatarget, so
/// they are ready when Make reaches `owner`.
fn outer_dependencies(parsed: &ParsedMmakefile, rules: &[Rule<'_>], owner: &str) -> Vec<String> {
    rules
        .iter()
        .filter(|rule| {
            rule.prerequisites
                .split_whitespace()
                .any(|word| word == owner)
        })
        .flat_map(|rule| &rule.targets)
        .flat_map(|outer| {
            parsed
                .meta_rules
                .iter()
                .filter(move |rule| rule.name == *outer)
        })
        .flat_map(|rule| rule.dependencies.iter().cloned())
        .collect()
}

/// Whether `owner` is the metatarget of the headers that genmodule writes for a
/// module. A rule of the same name adds more headers to them, unless one of the
/// models of the SDK reads it.
fn is_module_includes(parsed: &ParsedMmakefile, owner: &str) -> bool {
    owner
        .strip_suffix("-includes")
        .is_some_and(|module| parsed.targets.iter().any(|t| t.mmake_name == module))
        && !parsed.copy_includes.iter().any(|copy| copy.name == owner)
        && !parsed.header_transforms.iter().any(|h| h.name == owner)
        && !parsed.define_headers.iter().any(|h| h.owner == owner)
}

/// The metatargets with a producer that a rule without a recipe gives more files
/// of the system image.
fn extended<'r>(
    collector: &Collector<'_, '_>,
    missing: &[RejectedProvider],
    rules: &'r [Rule<'_>],
) -> Vec<&'r Rule<'r>> {
    rules
        .iter()
        .filter(|rule| {
            let [owner] = rule.targets.as_slice() else {
                return false;
            };
            rule.pattern.is_none()
                && rule.recipe.as_ref().is_some_and(Vec::is_empty)
                && collector.is_meta(owner)
                && !missing.iter().any(|provider| provider.owner == *owner)
                && match collector.inputs(rule, None) {
                    Ok((inputs, _)) => inputs.iter().any(|file| {
                        (is_system(file)
                            || collector.installs(file)
                                && is_module_includes(collector.parsed, owner))
                            && matches!(collector.provider(file), Ok(Some(_)))
                    }),
                    // Nothing else would report these headers.
                    Err(_) => is_module_includes(collector.parsed, owner),
                }
        })
        .collect()
}

/// Collects the files of the metatargets in `missing` and removes those that
/// now have a producer. Other metatargets get the files that extra rules add.
pub fn adopt(
    parsed: &mut ParsedMmakefile,
    missing: &mut Vec<RejectedProvider>,
    source: &Source<'_>,
) {
    let rules = rules(source);
    let made = made_directories(source);
    let collector = |headers| Collector {
        source,
        headers,
        parsed,
        rules: &rules,
        copies: BTreeMap::new(),
        texts: BTreeMap::new(),
        directories: BTreeSet::new(),
        made: &made,
        commands: Vec::new(),
        generated: BTreeMap::new(),
        producers: BTreeSet::new(),
        metas: BTreeSet::new(),
        done: BTreeSet::new(),
    };
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let mut linked = Vec::new();
    let mut aliases = Vec::new();
    let mut adopt = |owner: &str, rule: &Rule<'_>, mut collector: Collector<'_, '_>, result| {
        let line = rule.line + 1;
        match result {
            Ok(()) if collector.is_empty() => {
                // `outer : inner` without files of its own only orders `inner`.
                collector.metas.remove(owner);
                if collector.metas.is_empty() {
                    return false;
                }
                aliases.push(MetaTargetRule {
                    name: owner.to_owned(),
                    dependencies: collector.metas.into_iter().collect(),
                });
                true
            }
            Ok(()) => {
                collector
                    .metas
                    .extend(outer_dependencies(parsed, &rules, owner));
                collector.metas.remove(owner);
                found.push(collector.declaration(owner, line));
                true
            }
            Err(reason) => {
                // Only a rule that reaches the image leaves a gap in it.
                if !collector.is_empty()
                    || collector.done.iter().any(|file| is_system(file))
                    || is_module_includes(parsed, owner)
                {
                    let file = source.file.display();
                    skipped.push(format!("{file}:{line}: {owner} is not staged: {reason}"));
                }
                false
            }
        }
    };
    for rule in extended(&collector(true), missing, &rules) {
        let mut collector = collector(is_module_includes(parsed, &rule.targets[0]));
        let result = collector.prerequisites(rule, None).map(|_| ());
        adopt(&rule.targets[0], rule, collector, result);
    }
    missing.retain(|provider| {
        let owner = provider.owner.as_str();
        let Some(rule) = rules.iter().find(|rule| rule.targets == [owner]) else {
            return true;
        };
        let mut collector = collector(true);
        let result = collector.owner(owner);
        !adopt(owner, rule, collector, result)
    });
    for declaration in &found {
        // A linked program or module has no `#MM` line of its own.
        let prefix = format!("{}-", declaration.owner);
        for producer in declaration.producers.iter().filter(|name| {
            name.starts_with(&prefix) && !parsed.meta_rules.iter().any(|rule| rule.name == **name)
        }) {
            let mut dependencies = declaration.dependencies.clone();
            dependencies.extend(
                parsed
                    .meta_rules
                    .iter()
                    .filter(|rule| rule.name == declaration.owner)
                    .flat_map(|rule| rule.dependencies.iter().cloned()),
            );
            linked.push(MetaTargetRule {
                name: producer.clone(),
                dependencies,
            });
        }
    }
    parsed.meta_rules.extend(linked);
    parsed.meta_rules.extend(aliases);
    parsed.system_files = found;
    parsed.skipped_copy_directories.extend(skipped);
}
