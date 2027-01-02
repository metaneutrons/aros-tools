//! Generator groups declared by the recipes of a fetched port.
//!
//! A metatarget either runs generators in its own recipe or depends on files
//! whose rules run them. Both shapes become one output group per metatarget.
//! No recipe text reaches a shell: each command is split into words, and only
//! Python scripts, shell scripts, cbindgen, Flex, Bison and literal `echo` or
//! `printf` output are understood. Any other command rejects the group.
use crate::{
    MakeExprContext,
    ast::{PythonGeneratorJob, PythonOutputsDecl},
    collector::{owns_fetched_source, port_inventory::Inventory},
    evaluate_make_expr, evaluate_make_list,
    make_vars::ConditionalTruth,
};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
};

#[path = "recipe_generators/text.rs"]
mod text;
use text::{Recipe, shell_if};
pub use text::{is_conditional, stem, target_variable};

const GEN: &str = "${AROS_BUILD_DIR}/gen/";
const PORTS: &str = "${AROS_PORTS_DIR}/";
const SOURCE: &str = "${AROS_SOURCE_DIR}/";
/// Programs that the build makes for the build machine.
const HOST_TOOLS: &str = "${AROS_HOST_TOOL_DIR}/";
/// Marks a path the driver redirects into its private staging directory.
const PRODUCT: &str = "@PRODUCT@/";

const GENERATOR_PROGRAMS: [&str; 10] = [
    "$(PYTHON)",
    "@PYTHON@",
    "python3",
    "$(SHELL) ",
    "$(HOST_CBINDGEN)",
    "$(LEX)",
    "$(FLEX)",
    "$(BISON)",
    "printf '",
    "printf \"",
];

struct Rule<'a> {
    lhs: &'a str,
    rhs: &'a str,
    line: usize,
    grouped: bool,
    recipe: Recipe,
}

#[derive(Default)]
struct Command {
    python_path: Vec<String>,
    environment: Vec<String>,
    words: Vec<String>,
    stdout: Option<String>,
    /// Directories the cleanup of a failed command removes with its targets.
    trees: Vec<String>,
}

struct Job {
    script: String,
    outputs: Vec<String>,
    depends: Vec<String>,
    stdout: bool,
    options: Vec<String>,
    tool: &'static str,
    arguments: Vec<String>,
    /// Directories whose files the generator makes without naming them.
    trees: Vec<String>,
}

/// Reads the active rules of one mmakefile once for all its metatargets.
pub struct Recipes<'a> {
    inv: &'a Inventory<'a>,
    rules: Vec<Rule<'a>>,
    files: BTreeMap<String, Vec<usize>>,
    /// Rules whose target has one `%`, in file order.
    patterns: Vec<(String, usize)>,
    /// Target-specific variables, expanded where they are assigned.
    variables: BTreeMap<String, BTreeMap<String, String>>,
    /// Targets without a recipe that only name another file. Make expects the
    /// recipe of that file to write them too.
    companions: BTreeMap<String, Vec<String>>,
    /// Search directories of the active `vpath PATTERN DIRS` lines.
    search: Vec<(String, Vec<String>)>,
}

struct Group<'r, 'a> {
    recipes: &'r Recipes<'a>,
    jobs: Vec<Job>,
    products: BTreeSet<String>,
    local_inputs: BTreeSet<String>,
    /// Targets whose recipe only creates a directory.
    directories: BTreeSet<String>,
    visiting: BTreeSet<String>,
    /// A recipe read so far runs a generator program.
    generates: bool,
    /// A missing input belongs to a port that is not unpacked yet.
    awaits_port: Cell<bool>,
}

fn literal(path: &str) -> bool {
    path.split('/').all(crate::dirs::literal_path_component)
}

impl<'a> Recipes<'a> {
    pub fn new(inv: &'a Inventory<'a>) -> Self {
        let lines = inv.joined.lines().collect::<Vec<_>>();
        let definitions = text::definitions(&lines, inv.states);
        let mut recipes = Self {
            inv,
            rules: Vec::new(),
            files: BTreeMap::new(),
            patterns: Vec::new(),
            variables: BTreeMap::new(),
            companions: BTreeMap::new(),
            search: Vec::new(),
        };
        for (line, text) in lines.iter().copied().enumerate() {
            if text.starts_with(['#', '\t', '%', ' '])
                || inv.states.get(line) != Some(&ConditionalTruth::True)
            {
                continue;
            }
            if let Some(search) = text.strip_prefix("vpath ") {
                let words = evaluate_make_list(search, &recipes.context(line)).unwrap_or_default();
                if let Some((pattern, directories)) = words.split_first() {
                    recipes.search.push((pattern.clone(), directories.to_vec()));
                }
                continue;
            }
            let Some((lhs, rhs)) = split_rule(text) else {
                continue;
            };
            if let Some((name, value)) = target_variable(rhs) {
                recipes.bind(lhs, name, value, line);
                continue;
            }
            // A static pattern rule or an assignment that is not understood.
            if rhs.contains(":=") {
                continue;
            }
            let (lhs, grouped) = lhs
                .trim()
                .strip_suffix('&')
                .map_or_else(|| (lhs.trim(), false), |lhs| (lhs.trim(), true));
            recipes.rules.push(Rule {
                lhs,
                rhs,
                line,
                grouped,
                recipe: text::recipe(&lines, inv.states, line + 1, &definitions),
            });
        }
        for index in 0..recipes.rules.len() {
            let rule = &recipes.rules[index];
            if !rule.lhs.contains('$') {
                continue;
            }
            // A target built from unsupported Make text is not a provider. A
            // group that needs it is rejected as unproven.
            let Ok(files) = evaluate_make_list(rule.lhs, &recipes.context(rule.line)) else {
                continue;
            };
            for file in files.into_iter().filter(|file| file.starts_with(GEN)) {
                if file.contains('%') {
                    recipes.patterns.push((file, index));
                } else {
                    recipes.files.entry(file).or_default().push(index);
                }
            }
        }
        recipes.find_companions();
        recipes
    }

    fn bind(&mut self, targets: &str, name: &str, value: Option<&str>, line: usize) {
        let context = self.context(line).with_lookup(&tool);
        let Ok(files) = evaluate_make_list(targets, &context) else {
            return;
        };
        // An unsupported value stays visible, so that a command using it fails.
        let value = value
            .and_then(|value| evaluate_make_expr(value, &context).ok())
            .unwrap_or_else(|| "`unsupported`".to_owned());
        for file in files.into_iter().filter(|file| file.starts_with(GEN)) {
            self.variables
                .entry(file)
                .or_default()
                .insert(name.to_owned(), value.clone());
        }
    }

    fn find_companions(&mut self) {
        let mut companions = BTreeMap::<String, Vec<String>>::new();
        for (file, rules) in &self.files {
            let [index] = rules.as_slice() else { continue };
            let rule = &self.rules[*index];
            if rule.recipe.present || rule.recipe.uncertain {
                continue;
            }
            let Ok(inputs) = evaluate_make_list(rule.rhs, &self.context(rule.line)) else {
                continue;
            };
            if let [input] = inputs.as_slice()
                && input.starts_with(GEN)
            {
                companions
                    .entry(input.clone())
                    .or_default()
                    .push(file.clone());
            }
        }
        self.companions = companions;
    }

    /// The pattern rule with the shortest stem whose prerequisites exist.
    fn pattern(&self, file: &str) -> Option<(usize, String)> {
        let mut found = self
            .patterns
            .iter()
            .filter_map(|(pattern, index)| Some((stem(pattern, file)?, *index)))
            .filter(|(stem, index)| {
                self.inputs(&self.rules[*index], Some(stem))
                    .is_ok_and(|(inputs, _)| {
                        inputs.iter().all(|input| {
                            self.files.contains_key(input) || self.inv.verify_input(input)
                        })
                    })
            })
            .collect::<Vec<_>>();
        found.sort_by_key(|(stem, _)| stem.len());
        found
            .first()
            .map(|(stem, index)| (*index, (*stem).to_owned()))
    }

    /// The normal and the order-only prerequisites of a rule.
    fn inputs(
        &self,
        rule: &Rule<'_>,
        stem: Option<&str>,
    ) -> Result<(Vec<String>, Vec<String>), String> {
        let (normal, order) = rule.rhs.split_once('|').unwrap_or((rule.rhs, ""));
        let context = self.context(rule.line);
        let list = |text: &str| {
            let files = evaluate_make_list(text, &context)
                .map_err(|e| format!("prerequisites {text}: {e}"))?;
            Ok::<_, String>(match stem {
                Some(stem) => files
                    .into_iter()
                    .map(|file| self.searched(file.replacen('%', stem, 1)))
                    .collect(),
                None => files,
            })
        };
        Ok((list(normal)?, list(order)?))
    }

    /// Resolves a relative prerequisite through the `vpath` directories.
    fn searched(&self, file: String) -> String {
        if file.starts_with("${") || file.starts_with('/') {
            return file;
        }
        self.search
            .iter()
            .filter(|(pattern, _)| *pattern == file || text::stem(pattern, &file).is_some())
            .flat_map(|(_, directories)| directories)
            .map(|directory| format!("{}/{file}", directory.trim_end_matches('/')))
            .find(|path| self.inv.verify_input(path))
            .unwrap_or(file)
    }

    const fn context(&self, line: usize) -> MakeExprContext<'_> {
        MakeExprContext::new(
            self.inv.scope,
            self.inv.dirs,
            line,
            self.inv.root,
            self.inv.rel_dir,
        )
    }

    /// The generators `owner` runs, `None` when it declares no such work.
    pub fn group(&self, owner: &str) -> Option<Result<PythonOutputsDecl, String>> {
        let rules = self
            .rules
            .iter()
            .filter(|rule| rule.lhs == owner)
            .collect::<Vec<_>>();
        if rules.is_empty() {
            return None;
        }
        let mut group = Group {
            recipes: self,
            jobs: Vec::new(),
            products: BTreeSet::new(),
            local_inputs: BTreeSet::new(),
            directories: BTreeSet::new(),
            visiting: BTreeSet::new(),
            generates: false,
            awaits_port: Cell::new(false),
        };
        let result = group.collect(&rules);
        // A copy or archive rule is not generator work, however it reads. A
        // port that is not unpacked yet says nothing about its recipe.
        if !group.generates || result.is_err() && group.awaits_port.get() {
            return None;
        }
        Some(result.and_then(|()| group.finish(owner)))
    }

    /// The group of the metatarget whose generators make `file`.
    pub fn group_making(&self, file: &str) -> Option<PythonOutputsDecl> {
        self.files.get(file)?;
        self.rules
            .iter()
            .map(|rule| rule.lhs)
            .filter(|name| crate::dirs::literal_path_component(name))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|name| self.group(name)?.ok())
            .find(|group| group.files().any(|made| made == file))
    }
}

/// Splits `TARGETS : PREREQUISITES`, ignoring assignments and colons inside
/// Make references.
pub fn split_rule(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'(' | b'{' => depth += 1,
            b')' | b'}' => depth = depth.saturating_sub(1),
            b'=' if depth == 0 => return None,
            b':' if depth == 0 => {
                let rhs = &text[index + 1..];
                return (!rhs.starts_with([':', '='])).then(|| (&text[..index], rhs));
            }
            _ => {}
        }
    }
    None
}

impl Group<'_, '_> {
    fn collect(&mut self, rules: &[&Rule<'_>]) -> Result<(), String> {
        let own = rules
            .iter()
            .filter(|rule| rule.recipe.present || rule.recipe.uncertain)
            .collect::<Vec<_>>();
        if own.len() > 1 {
            return Err("more than one recipe".into());
        }
        for rule in rules {
            self.prerequisites(rule, None)?;
        }
        if let [rule] = own.as_slice() {
            self.run(rule, &Automatic::default(), None)?;
        }
        Ok(())
    }

    /// Produces every generated prerequisite of `rule` and returns the list.
    fn prerequisites(
        &mut self,
        rule: &Rule<'_>,
        stem: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let (inputs, order) = self.recipes.inputs(rule, stem)?;
        for file in &inputs {
            if file.starts_with(GEN) {
                self.produce(file)?;
            } else if file.starts_with(PORTS) || file.starts_with(SOURCE) {
                self.input(file)?;
            }
        }
        // An order-only prerequisite is a directory unless a rule makes it.
        for file in order {
            if self.recipes.files.contains_key(&file) {
                self.produce(&file)?;
            }
        }
        Ok(inputs)
    }

    fn produce(&mut self, file: &str) -> Result<(), String> {
        if self.products.contains(file) || self.directories.contains(file) {
            return Ok(());
        }
        if !self.visiting.insert(file.to_owned()) {
            return Err(format!("cyclic rule for {file}"));
        }
        let candidates = self.recipes.files.get(file).cloned().unwrap_or_default();
        let recipes = self.recipes;
        let mut provider = None;
        for index in &candidates {
            let rule = &recipes.rules[*index];
            let inputs = self.prerequisites(rule, None)?;
            let has_recipe = rule.recipe.present || rule.recipe.uncertain;
            if has_recipe && provider.replace((rule, inputs, None)).is_some() {
                return Err(format!("ambiguous rule for {file}"));
            }
        }
        if provider.is_none()
            && !self.products.contains(file)
            && let Some((index, stem)) = recipes.pattern(file)
        {
            let rule = &recipes.rules[index];
            let inputs = self.prerequisites(rule, Some(&stem))?;
            provider = Some((rule, inputs, Some(stem)));
        }
        if let Some((rule, inputs, stem)) = provider {
            // Without `&:` a recipe using `$@` runs once for each target.
            let single = stem.is_some()
                || !rule.grouped
                    && rule
                        .recipe
                        .lines
                        .iter()
                        .any(|line| line.contains("$@") || line.contains("$(@"));
            let outputs = if single {
                vec![file.to_owned()]
            } else {
                evaluate_make_list(rule.lhs, &recipes.context(rule.line))
                    .map_err(|e| e.to_string())?
            };
            let automatic = Automatic {
                target: Some(file.to_owned()),
                inputs,
                stem,
            };
            self.run(rule, &automatic, Some(&outputs))?;
        }
        self.visiting.remove(file);
        if self.products.contains(file) || self.directories.contains(file) {
            Ok(())
        } else {
            Err(format!("no generator for {file}"))
        }
    }

    /// Checks one fetched or in-tree file and tracks it when it is in-tree.
    fn input(&mut self, file: &str) -> Result<(), String> {
        if !self.recipes.inv.verify_input(file) {
            self.note_absent_port(file);
            return Err(format!("missing or unowned input {file}"));
        }
        if file.starts_with(SOURCE) {
            self.local_inputs.insert(file.to_owned());
        }
        Ok(())
    }

    /// Reads one recipe. `outputs` are the targets of a file rule, which must
    /// all be produced. A metatarget's own recipe declares no outputs, so
    /// every generated file it names first is one.
    fn run(
        &mut self,
        rule: &Rule<'_>,
        automatic: &Automatic,
        outputs: Option<&[String]>,
    ) -> Result<(), String> {
        let recipes = self.recipes;
        let variables = automatic
            .target
            .as_ref()
            .and_then(|target| recipes.variables.get(target));
        self.generates |= rule
            .recipe
            .lines
            .iter()
            .chain(variables.into_iter().flat_map(BTreeMap::values))
            .any(|line| {
                GENERATOR_PROGRAMS
                    .iter()
                    .any(|program| line.contains(program))
            });
        if rule.recipe.uncertain {
            return Err(format!("{}: undecided conditional in the recipe", rule.lhs));
        }
        let first = self.jobs.len();
        let depends = automatic
            .inputs
            .iter()
            .filter(|file| self.products.contains(*file))
            .cloned()
            .collect::<Vec<_>>();
        // The recipe may also write the targets that only name one of these.
        let declared = outputs.map(|outputs| {
            outputs
                .iter()
                .chain(
                    outputs
                        .iter()
                        .filter_map(|file| recipes.companions.get(file))
                        .flatten(),
                )
                .cloned()
                .collect::<Vec<_>>()
        });
        for command in self.commands(rule, automatic, variables)? {
            self.command(command, declared.as_deref(), &depends)?;
        }
        let Some(outputs) = outputs else {
            return Ok(());
        };
        if self.jobs.len() == first && rule.recipe.lines.iter().all(|line| creates_directory(line))
        {
            self.directories.extend(outputs.iter().cloned());
            return Ok(());
        }
        let made = self.jobs[first..]
            .iter()
            .flat_map(|job| &job.outputs)
            .collect::<BTreeSet<_>>();
        if !outputs.iter().all(|file| made.contains(file)) {
            return Err(format!("{}: targets and products disagree", rule.lhs));
        }
        Ok(())
    }

    fn commands(
        &self,
        rule: &Rule<'_>,
        automatic: &Automatic,
        target: Option<&BTreeMap<String, String>>,
    ) -> Result<Vec<Command>, String> {
        let lookup = |key: &str| {
            automatic
                .value(key)
                .or_else(|| target.and_then(|values| values.get(key)).cloned())
                .or_else(|| tool(key))
        };
        // Recipes expand after the whole file has been read.
        let context = self.recipes.context(usize::MAX).with_lookup(&lookup);
        let expand = |text: &str| {
            let text = automatic.replace(text)?;
            evaluate_make_expr(&text, &context).map_err(|e| format!("{text}: {e}"))
        };
        let mut variables = BTreeMap::from([("PYTHONPATH".to_owned(), String::new())]);
        let mut exported = false;
        let mut commands: Vec<Command> = Vec::new();
        for line in &rule.recipe.lines {
            let text = match shell_if(line) {
                Some(statement) => self.taken(&statement, &expand)?,
                None => line.clone(),
            };
            let mut text = text.as_str();
            if text.is_empty() {
                continue;
            }
            let mut trees = Vec::new();
            if let Some((head, tail)) = text.split_once("|| ($(RM) ") {
                let removed = tail
                    .trim_end()
                    .strip_suffix("; false)")
                    .ok_or_else(|| format!("unsupported cleanup {tail}"))?;
                text = head.trim_end();
                // What a failed recipe removes as a directory is its product
                // as well, although no target names the files.
                if let Some(removed) = removed.trim_start().strip_prefix("-r ") {
                    trees = expand(removed)?
                        .split_whitespace()
                        .filter(|path| Some(*path) != automatic.target.as_deref())
                        .map(str::to_owned)
                        .collect();
                }
            }
            for command in crate::recipe_commands::split(text)? {
                let expanded = expand(&command)?;
                let words = shlex::split(&expanded).ok_or("invalid quoting")?;
                let mut words = words
                    .into_iter()
                    .map(|word| shell_variables(&word, &variables))
                    .collect::<Result<Vec<_>, _>>()?;
                if let [export, name] = words.as_slice()
                    && export == "export"
                    && name == "PYTHONPATH"
                {
                    exported = true;
                    continue;
                }
                if words.iter().all(|word| assignment(word).is_some()) {
                    for (name, value) in words.iter().filter_map(|word| assignment(word)) {
                        variables.insert(name.to_owned(), value.to_owned());
                    }
                    continue;
                }
                let mut stdout = None;
                if let Some(at) = words.iter().position(|word| word == ">") {
                    if at + 2 != words.len() {
                        return Err(format!("unsupported redirection in {command}"));
                    }
                    stdout = words.pop();
                    words.pop();
                }
                // `cmd > FILE.tmp && mv FILE.tmp FILE` publishes FILE.
                if matches!(words[0].as_str(), "@MV@" | "mv") {
                    words.retain(|word| word != "-f");
                    let [_, from, to] = words.as_slice() else {
                        return Err(format!("unsupported move {command}"));
                    };
                    match commands.last_mut().and_then(|last| last.stdout.as_mut()) {
                        Some(file) if file == from => file.clone_from(to),
                        // The file of an earlier rule is published under a
                        // second name.
                        _ if self.products.contains(from) => commands.push(Command {
                            words: vec!["@COPY@".into(), from.clone()],
                            stdout: Some(to.clone()),
                            ..Command::default()
                        }),
                        _ => return Err(format!("unsupported move {command}")),
                    }
                    continue;
                }
                let mut python_path = String::new();
                if exported {
                    python_path.clone_from(&variables["PYTHONPATH"]);
                }
                // `NAME=value program` sets the variable for this program.
                let mut environment = Vec::new();
                while let Some((name, value)) = assignment(&words[0]) {
                    if name == "PYTHONPATH" {
                        value.clone_into(&mut python_path);
                    } else {
                        environment.push(format!("{name}={value}"));
                    }
                    words.remove(0);
                }
                commands.push(Command {
                    python_path: python_path
                        .split(':')
                        .filter(|path| !path.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    environment,
                    words,
                    stdout,
                    trees: Vec::new(),
                });
            }
            if !trees.is_empty() {
                commands
                    .last_mut()
                    .ok_or("cleanup without a command")?
                    .trees = trees;
            }
        }
        Ok(commands)
    }

    /// The branch of a shell `if` that Make would run. Only a test for a file
    /// of the port or the source tree can be decided here, because neither
    /// changes during the build. `if ! cmp -s A B; then mv A B; else rm A; fi`
    /// moves A to B.
    fn taken(
        &self,
        statement: &text::ShellIf<'_>,
        expand: &dyn Fn(&str) -> Result<String, String>,
    ) -> Result<String, String> {
        let unsupported = || format!("unsupported shell condition {}", statement.condition);
        let words = |text: &str| {
            Ok::<_, String>(
                expand(text)?
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        let condition = words(statement.condition)?;
        let condition = condition.iter().map(String::as_str).collect::<Vec<_>>();
        if let ["!", "cmp", "-s", from, to] = condition[..] {
            let moves = words(statement.then)?;
            let removes = words(statement.otherwise)?;
            return if matches!(&moves[..], [mv, a, b] if matches!(mv.as_str(), "mv" | "@MV@") && a == from && b == to)
                && matches!(&removes[..], [rm, a] if matches!(rm.as_str(), "rm" | "@RM@") && a == from)
            {
                Ok(statement.then.to_owned())
            } else {
                Err(unsupported())
            };
        }
        let (negated, kind, path) = match condition[..] {
            ["test", kind, path] => (false, kind, path),
            ["test", "!", kind, path] => (true, kind, path),
            _ => return Err(unsupported()),
        };
        let inv = self.recipes.inv;
        let fetched = path
            .strip_prefix(PORTS)
            .filter(|_| owns_fetched_source(path, inv.fetches));
        let path = fetched
            .map_or_else(
                || path.strip_prefix(SOURCE).map(|tail| inv.root.join(tail)),
                |tail| {
                    inv.dirs
                        .materialized_path("AROS_PORTS_DIR")
                        .map(|base| base.join(tail))
                },
            )
            .filter(|path| !path.components().any(|part| part.as_os_str() == ".."))
            .ok_or_else(unsupported)?;
        let holds = match kind {
            "-d" => path.is_dir(),
            "-f" => path.is_file(),
            "-e" => path.exists(),
            _ => return Err(unsupported()),
        };
        Ok(if holds == negated {
            statement.otherwise
        } else {
            statement.then
        }
        .to_owned())
    }

    fn command(
        &mut self,
        command: Command,
        declared: Option<&[String]>,
        depends: &[String],
    ) -> Result<(), String> {
        let Command {
            python_path,
            environment,
            words,
            stdout,
            trees,
        } = command;
        let mut words = words.into_iter().peekable();
        let program = words.next().ok_or("empty command")?;
        if matches!(program.as_str(), "sed" | "@SED@") {
            if stdout.is_some() || !environment.is_empty() {
                return Err("unsupported sed redirection or environment".into());
            }
            return self.edit(&words.collect::<Vec<_>>());
        }
        let mut job = Job {
            script: String::new(),
            outputs: Vec::new(),
            depends: depends.to_vec(),
            stdout: stdout.is_some(),
            options: Vec::new(),
            tool: "",
            arguments: Vec::new(),
            trees,
        };
        match program.as_str() {
            "@MKDIR@" | "mkdir" => return Ok(()),
            "@ECHO@" | "echo" => {
                if stdout.is_none() {
                    return Ok(());
                }
                // The recipe itself is the source of a literal product.
                job.tool = "text";
                job.script = self.recipe_file();
                job.arguments = vec![words.by_ref().collect::<Vec<_>>().join(" ")];
            }
            "printf" => {
                let format = words.next().ok_or("missing printf format")?;
                let template = driver_format(&format)
                    .filter(|_| stdout.is_some())
                    .ok_or_else(|| format!("unsupported printf {format}"))?;
                job.tool = "printf";
                job.arguments.push(template);
            }
            "@COPY@" => {
                job.tool = "copy";
                job.script = self.recipe_file();
            }
            "@FLEX@" => job.tool = "flex",
            "@BISON@" => job.tool = "bison",
            "@PYTHON@" | "python3" | "@SHELL@" | "sh" => {
                let python = matches!(program.as_str(), "@PYTHON@" | "python3");
                while words
                    .next_if(|word| python && matches!(word.as_str(), "-B" | "-s"))
                    .is_some()
                {}
                job.tool = if python { "python" } else { "sh" };
                job.script = words.next().ok_or("missing script")?;
                let extension = if python { ".py" } else { ".sh" };
                if job.script.strip_suffix(extension).is_none() {
                    return Err(format!("unsupported script {}", job.script));
                }
                self.input(&job.script)?;
                for path in python_path {
                    self.owned_path(&path)?;
                    job.options.push(format!("--python-path={path}"));
                }
            }
            "@CBINDGEN@" => {
                job.tool = "cbindgen";
                let version = evaluate_make_expr(
                    "$(RUST_CBINDGEN_VERSION)",
                    &self.recipes.context(usize::MAX),
                )
                .map_err(|e| e.to_string())?;
                if version.split('.').count() != 3
                    || !version.split('.').all(|part| part.parse::<u32>().is_ok())
                {
                    return Err(format!("invalid cbindgen version {version}"));
                }
                job.options.push(format!("--tool-version={version}"));
            }
            _ => return Err(format!("unsupported generator command {program}")),
        }
        for variable in environment {
            if !variable
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" -_.,=+@".contains(&b))
            {
                return Err(format!("unsupported environment {variable}"));
            }
            job.options.push(format!("--env={variable}"));
        }
        if job.tool != "text" {
            for word in words {
                let argument = self.argument(&word, declared, &mut job)?;
                job.arguments.push(argument);
            }
        }
        if job.tool == "bison" {
            self.bison_header(declared, &mut job)?;
        }
        if job.script.is_empty() && job.tool == "printf" {
            job.script = self.recipe_file();
        }
        if let Some(file) = stdout {
            if !job.outputs.is_empty() {
                return Err("standard output and named products mixed".into());
            }
            self.claim(&file, declared, &mut job)?;
        }
        if job.outputs.is_empty() {
            return Err(format!("{}: missing generator output", job.script));
        }
        if job.script.is_empty() {
            return Err("missing generator input".into());
        }
        self.jobs.push(job);
        Ok(())
    }

    /// `sed -i '/TEXT/i LINES' FILE` changes the file the previous command
    /// wrote. The driver inserts the lines before it publishes the file.
    fn edit(&mut self, words: &[String]) -> Result<(), String> {
        let unsupported = || format!("unsupported sed command {}", words.join(" "));
        let [option, script, file] = words else {
            return Err(unsupported());
        };
        let inserted = (option == "-i")
            .then(|| inserted_lines(script))
            .flatten()
            .ok_or_else(unsupported)?;
        let job = self
            .jobs
            .last_mut()
            .filter(|job| matches!(job.outputs.as_slice(), [only] if only == file))
            .ok_or_else(|| {
                format!("sed changes {file}, which the previous command did not make")
            })?;
        job.options.push(format!("--insert={inserted}"));
        Ok(())
    }

    /// Bison's `-d` writes a header beside the parser without naming it.
    fn bison_header(&mut self, declared: Option<&[String]>, job: &mut Job) -> Result<(), String> {
        let named = ["--defines=", "--header="];
        if job
            .arguments
            .iter()
            .any(|word| named.iter().any(|n| word.starts_with(n)))
            || !job
                .arguments
                .iter()
                .any(|word| matches!(word.as_str(), "-d" | "--defines" | "--header"))
        {
            return Ok(());
        }
        let header = job.outputs.first().and_then(|parser| {
            [
                (".c", ".h"),
                (".cc", ".hh"),
                (".cpp", ".hpp"),
                (".cxx", ".hxx"),
            ]
            .into_iter()
            .find_map(|(source, header)| Some(format!("{}{header}", parser.strip_suffix(source)?)))
        });
        match header {
            Some(header) if declared.is_none_or(|files| files.contains(&header)) => {
                self.claim(&header, declared, job)
            }
            _ => Ok(()),
        }
    }

    /// Classifies one word: a product, a generated input, an input below the
    /// port or the source tree, or a plain value.
    fn argument(
        &mut self,
        word: &str,
        declared: Option<&[String]>,
        job: &mut Job,
    ) -> Result<String, String> {
        if let Some(at) = word.find(GEN) {
            let (option, path) = word.split_at(at);
            let path = path.trim_end_matches('/');
            if !is_option(option) {
                return Err(format!("unsupported generator argument {word}"));
            }
            if self.products.contains(path) && !job.outputs.iter().any(|o| o == path) {
                if !job.depends.iter().any(|file| file == path) {
                    job.depends.push(path.to_owned());
                }
                return Ok(word.to_owned());
            }
            // A directory stands for the targets declared below it.
            let below = declared
                .unwrap_or_default()
                .iter()
                .filter(|file| file.strip_prefix(path).is_some_and(|f| f.starts_with('/')))
                .cloned()
                .collect::<Vec<_>>();
            if below.is_empty() {
                self.claim(path, declared, job)?;
            }
            for file in below {
                self.claim(&file, declared, job)?;
            }
            return Ok(format!("{option}{PRODUCT}{path}"));
        }
        if let Some(at) = [PORTS, SOURCE].iter().filter_map(|p| word.find(p)).min() {
            let (option, path) = word.split_at(at);
            if !is_option(option) {
                return Err(format!("unsupported generator argument {word}"));
            }
            if self.owned_path(path)? {
                self.input(path)?;
                if job.script.is_empty() {
                    path.clone_into(&mut job.script);
                }
            }
            return Ok(word.to_owned());
        }
        if word.strip_prefix(HOST_TOOLS).is_some_and(literal) {
            return Ok(word.to_owned());
        }
        let plain = word == "@PYTHON@"
            || word == "/dev/stdout" && job.stdout
            || !word.starts_with('/')
                && word
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" -_.,:=+/%".contains(&b));
        if !plain || word.split('/').any(|part| part == "..") {
            return Err(format!("unsupported generator argument {word}"));
        }
        Ok(word.to_owned())
    }

    fn claim(
        &mut self,
        file: &str,
        declared: Option<&[String]>,
        job: &mut Job,
    ) -> Result<(), String> {
        let named = file
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains('.'));
        if !file.strip_prefix(GEN).is_some_and(literal)
            || !named
            || declared.is_some_and(|files| !files.iter().any(|f| f == file))
        {
            return Err(format!("undeclared or unsafe product {file}"));
        }
        if !self.products.insert(file.to_owned()) {
            return Err(format!("{file} is produced twice"));
        }
        job.outputs.push(file.to_owned());
        Ok(())
    }

    /// Whether an owned path is a regular file. A directory is allowed as an
    /// import root, a missing or foreign path is not.
    fn owned_path(&self, path: &str) -> Result<bool, String> {
        let inv = self.recipes.inv;
        let clean = path.trim_end_matches('/');
        let (base, tail) = if let Some(tail) = clean.strip_prefix(PORTS) {
            if !owns_fetched_source(clean, inv.fetches) {
                return Err(format!("unowned generator path {path}"));
            }
            (inv.dirs.materialized_path("AROS_PORTS_DIR"), tail)
        } else {
            let tail = clean
                .strip_prefix(SOURCE)
                .ok_or_else(|| format!("unowned generator path {path}"))?;
            (Some(inv.root), tail)
        };
        let path = base
            .filter(|_| literal(tail))
            .ok_or_else(|| format!("invalid generator path {path}"))?
            .join(tail);
        if path.is_file() {
            Ok(true)
        } else if path.is_dir() {
            Ok(false)
        } else {
            self.note_absent_port(clean);
            Err(format!("missing generator path {}", path.display()))
        }
    }

    /// Remembers that a missing file belongs to a port that is not unpacked.
    fn note_absent_port(&self, file: &str) {
        let inv = self.recipes.inv;
        let unpacked = || {
            let ports = inv.dirs.materialized_path("AROS_PORTS_DIR")?;
            let tail = file.strip_prefix(PORTS)?;
            Some(crate::make_expr::is_inside_unpacked_port(
                ports,
                &ports.join(tail),
            ))
        };
        if owns_fetched_source(file, inv.fetches) && unpacked() != Some(true) {
            self.awaits_port.set(true);
        }
    }

    fn recipe_file(&self) -> String {
        format!(
            "{SOURCE}{}/mmakefile.src",
            self.recipes.inv.rel_dir.display()
        )
    }

    fn finish(mut self, owner: &str) -> Result<PythonOutputsDecl, String> {
        let fetches = self.recipes.inv.fetches;
        // One unpacked port owns every script and input of a group.
        let mut owners = BTreeSet::new();
        let mut directories = BTreeSet::new();
        for word in self.jobs.iter().flat_map(|job| {
            std::iter::once(&job.script)
                .chain(&job.arguments)
                .chain(&job.options)
        }) {
            let Some(at) = word.find(PORTS) else { continue };
            let path = &word[at..];
            let (index, below) = fetches
                .iter()
                .enumerate()
                .find_map(|(index, fetch)| {
                    let base = fetch.destination.trim_end_matches('/');
                    Some((index, path.strip_prefix(base)?.strip_prefix('/')?))
                })
                .ok_or_else(|| format!("unowned generator path {path}"))?;
            owners.insert(index);
            directories.insert(below.split_once('/').map(|(directory, _)| directory));
        }
        let mut owners = owners.into_iter();
        let (Some(index), None) = (owners.next(), owners.next()) else {
            return Err("a generator group requires exactly one fetched port".into());
        };
        let fetch = &fetches[index];
        let mut source_root = fetch.destination.trim_end_matches('/').to_owned();
        // An archive usually unpacks into one directory of its own.
        if let [Some(directory)] = directories.into_iter().collect::<Vec<_>>().as_slice() {
            source_root = format!("{source_root}/{directory}");
        }
        let build_root = common_directory(&self.products).ok_or("no private build directory")?;
        let relative = |file: &str, root: &str| {
            file.strip_prefix(root)
                .and_then(|tail| tail.strip_prefix('/'))
                .map(str::to_owned)
        };
        self.local_inputs.insert(self.recipe_file());
        let mut source_inputs = BTreeSet::new();
        let mut jobs = Vec::new();
        for job in &self.jobs {
            for word in &job.arguments {
                let Some(at) = word.find(PORTS) else { continue };
                if self.owned_path(&word[at..])? {
                    source_inputs.extend(relative(&word[at..], &source_root));
                }
            }
            let mut arguments = job.options.clone();
            if job.stdout {
                arguments.push("--stdout".into());
            }
            for tree in &job.trees {
                let path = relative(tree, &build_root)
                    .filter(|path| literal(path))
                    .ok_or_else(|| format!("unsafe product directory {tree}"))?;
                arguments.push(format!("--tree={path}"));
            }
            arguments.push(job.tool.into());
            arguments.extend(job.arguments.iter().map(|word| {
                word.replace(&format!("{PRODUCT}{build_root}/"), PRODUCT)
                    .replace(&format!("{PRODUCT}{build_root}"), &format!("{PRODUCT}."))
            }));
            let mut outputs = job
                .outputs
                .iter()
                .filter_map(|file| relative(file, &build_root));
            let local_script = job.script.starts_with(SOURCE);
            jobs.push(PythonGeneratorJob {
                script: if local_script {
                    job.script.clone()
                } else {
                    relative(&job.script, &source_root).ok_or("script outside the port")?
                },
                local_script,
                output: outputs.next().ok_or("missing product")?,
                siblings: outputs.collect(),
                arguments,
                depends_on_outputs: job
                    .depends
                    .iter()
                    .filter_map(|file| relative(file, &build_root))
                    .collect(),
            });
        }
        Ok(PythonOutputsDecl {
            owner: owner.into(),
            source_root: source_root.clone(),
            build_root,
            fetch_target: fetch.name.clone(),
            source_inputs: source_inputs.into_iter().collect(),
            local_inputs: self.local_inputs.into_iter().collect(),
            jobs,
            driver_script: Some("${AROS_CMAKE_ENGINE_DIR}/generators/recipe.py".into()),
            requires_flex_bison: self
                .jobs
                .iter()
                .any(|job| matches!(job.tool, "flex" | "bison")),
            python_packages: crate::python_packages::declarations(),
            audited_source_dir: source_root,
            local_patch_files: fetch.local_patches(self.recipes.inv.root),
            consumers: Vec::new(),
            dir_path: self.recipes.inv.rel_dir.into(),
        })
    }
}

/// Make's automatic variables for one run of a recipe.
#[derive(Default)]
struct Automatic {
    target: Option<String>,
    inputs: Vec<String>,
    stem: Option<String>,
}

impl Automatic {
    fn value(&self, name: &str) -> Option<String> {
        match name {
            "@" => self.target.clone(),
            "<" => self.inputs.first().cloned(),
            "^" => (!self.inputs.is_empty()).then(|| self.inputs.join(" ")),
            "*" => self.stem.clone(),
            _ => None,
        }
    }

    /// Replaces `$@`, `$<`, `$^` and `$*`. The form `$(@:a=b)` is a variable
    /// reference and is looked up instead.
    fn replace(&self, command: &str) -> Result<String, String> {
        let mut text = command.to_owned();
        for name in ["@", "<", "^", "*"] {
            let reference = format!("${name}");
            if text.contains(&reference) {
                let value = self
                    .value(name)
                    .ok_or_else(|| format!("no value for {reference}"))?;
                text = text.replace(&reference, &value);
            }
        }
        Ok(text)
    }
}

/// Host programs a recipe names through a Make variable.
fn tool(key: &str) -> Option<String> {
    let tool = match key {
        "PYTHON" => "@PYTHON@",
        "SHELL" => "@SHELL@",
        "ECHO" => "@ECHO@",
        "MKDIR" => "@MKDIR@",
        "MV" => "@MV@",
        "RM" => "@RM@",
        "TEST" => "test",
        "AWK" => "@AWK@",
        "SED" => "@SED@",
        "LEX" | "FLEX" => "@FLEX@",
        "BISON" => "@BISON@",
        "HOST_CBINDGEN" => "@CBINDGEN@",
        // Optional and empty unless a recipe sets it.
        "PYTHON_FLAGS" => "",
        _ => return None,
    };
    Some(tool.to_owned())
}

fn creates_directory(line: &str) -> bool {
    line.starts_with("$(MKDIR) ") || line.starts_with("mkdir ")
}

/// Rewrites a `printf` format for the driver, or refuses what it does not
/// implement. CMake lists cannot hold a backslash safely, so an escape becomes
/// a conversion: `%n` a line feed, `%t` a tab and `%b` a backslash.
fn driver_format(format: &str) -> Option<String> {
    let mut result = String::new();
    let mut characters = format.chars();
    while let Some(character) = characters.next() {
        match character {
            '%' => match characters.next()? {
                's' => result.push_str("%s"),
                '%' => result.push_str("%%"),
                _ => return None,
            },
            '\\' => match characters.next()? {
                'n' => result.push_str("%n"),
                't' => result.push_str("%t"),
                '"' => result.push('"'),
                '\\' => result.push_str("%b"),
                _ => return None,
            },
            _ => result.push(character),
        }
    }
    Some(result)
}

/// Reads the sed script `/TEXT/i LINES` as `TEXT%nLINES`, with the escapes of
/// [`driver_format`]. TEXT may start with `^` or end with `$`. Other regular
/// expressions are refused, because the host's sed would decide their meaning.
fn inserted_lines(script: &str) -> Option<String> {
    let (pattern, lines) = script.strip_prefix('/')?.split_once("/i ")?;
    let text = pattern.strip_prefix('^').unwrap_or(pattern);
    let text = text.strip_suffix('$').unwrap_or(text);
    if text.is_empty() || text.contains(['\\', '/', '.', '*', '[', ']', '^', '$', '\n']) {
        return None;
    }
    let mut result = format!("{}%n", pattern.replace('%', "%%"));
    let mut characters = lines.trim_start().chars();
    while let Some(character) = characters.next() {
        match character {
            '%' => result.push_str("%%"),
            '\n' => return None,
            '\\' => match characters.next()? {
                'n' => result.push_str("%n"),
                't' => result.push_str("%t"),
                '\\' => result.push_str("%b"),
                _ => return None,
            },
            _ => result.push(character),
        }
    }
    Some(result)
}

/// Text before a path in one word: nothing, or `--option=`.
fn is_option(text: &str) -> bool {
    text.is_empty() || text.starts_with('-') && text.ends_with('=')
}

fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let mut bytes = name.bytes();
    (bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    .then_some((name, value))
}

/// Replaces `$NAME` by the value an earlier command of the recipe assigned.
/// `${NAME}` is left alone: here it is a deferred build path.
fn shell_variables(word: &str, values: &BTreeMap<String, String>) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = word;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if rest.starts_with('{') {
            out.push('$');
            continue;
        }
        let end = rest
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || b == b'_'))
            .unwrap_or(rest.len());
        let value = values
            .get(&rest[..end])
            .ok_or_else(|| format!("unsupported shell expansion in {word}"))?;
        out.push_str(value);
        rest = &rest[end..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The deepest directory below the generated tree that holds every product.
fn common_directory(files: &BTreeSet<String>) -> Option<String> {
    let mut files = files.iter().map(|file| file.rsplit_once('/').unwrap().0);
    let mut common = files.next()?.split('/').collect::<Vec<_>>();
    for directory in files {
        let shared = common
            .iter()
            .zip(directory.split('/'))
            .take_while(|(a, b)| **a == *b)
            .count();
        common.truncate(shared);
    }
    let common = common.join("/");
    common.starts_with(GEN).then_some(common)
}

#[cfg(test)]
#[path = "recipe_generators_tests.rs"]
mod tests;
