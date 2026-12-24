//! Generator groups declared by the recipes of a fetched port.
//!
//! A metatarget either runs generators in its own recipe or depends on files
//! whose rules run them. Both shapes become one output group per metatarget.
//! No recipe text reaches a shell: each command is split into words, and only
//! Python scripts, shell scripts, cbindgen and literal `echo` output are
//! understood. Any other command rejects the group.
use crate::{
    ast::{PythonGeneratorJob, PythonOutputsDecl},
    collector::{owns_fetched_source, port_inventory::Inventory},
    evaluate_make_expr, evaluate_make_list,
    make_vars::ConditionalTruth,
    MakeExprContext,
};
use std::collections::{BTreeMap, BTreeSet};

const GEN: &str = "${AROS_BUILD_DIR}/gen/";
const PORTS: &str = "${AROS_PORTS_DIR}/";
const SOURCE: &str = "${AROS_SOURCE_DIR}/";
/// Marks a path the driver redirects into its private staging directory.
const PRODUCT: &str = "@PRODUCT@/";

const GENERATOR_PROGRAMS: [&str; 4] = ["$(PYTHON)", "python3", "$(SHELL) ", "$(HOST_CBINDGEN)"];

struct Rule<'a> {
    lhs: &'a str,
    rhs: &'a str,
    line: usize,
    grouped: bool,
    recipe: Vec<&'a str>,
}

#[derive(Default)]
struct Command {
    python_path: Vec<String>,
    words: Vec<String>,
    stdout: Option<String>,
}

struct Job {
    script: String,
    outputs: Vec<String>,
    depends: Vec<String>,
    stdout: bool,
    options: Vec<String>,
    tool: &'static str,
    arguments: Vec<String>,
}

/// Reads the active rules of one mmakefile once for all its metatargets.
pub struct Recipes<'a> {
    inv: &'a Inventory<'a>,
    rules: Vec<Rule<'a>>,
    files: BTreeMap<String, Vec<usize>>,
}

struct Group<'r, 'a> {
    recipes: &'r Recipes<'a>,
    jobs: Vec<Job>,
    products: BTreeSet<String>,
    local_inputs: BTreeSet<String>,
    visiting: BTreeSet<String>,
    /// A recipe read so far runs a generator program.
    generates: bool,
}

fn literal(path: &str) -> bool {
    path.split('/').all(crate::dirs::literal_path_component)
}

impl<'a> Recipes<'a> {
    pub fn new(inv: &'a Inventory<'a>) -> Self {
        let lines = inv.joined.lines().collect::<Vec<_>>();
        let mut rules: Vec<Rule<'a>> = Vec::new();
        for (line, text) in lines.iter().copied().enumerate() {
            if text.starts_with(['#', '\t', '%', ' '])
                || inv.states.get(line) != Some(&ConditionalTruth::True)
            {
                continue;
            }
            let Some((lhs, rhs)) = split_rule(text) else {
                continue;
            };
            let recipe = lines[line + 1..]
                .iter()
                .copied()
                .take_while(|text| text.starts_with('\t'))
                .collect();
            let (lhs, grouped) = lhs
                .trim()
                .strip_suffix('&')
                .map_or_else(|| (lhs.trim(), false), |lhs| (lhs.trim(), true));
            rules.push(Rule {
                lhs,
                rhs,
                line,
                grouped,
                recipe,
            });
        }
        let mut recipes = Self {
            inv,
            rules,
            files: BTreeMap::new(),
        };
        for index in 0..recipes.rules.len() {
            let rule = &recipes.rules[index];
            if !rule.lhs.contains('$') {
                continue;
            }
            // A pattern or a target built from unsupported Make text is not a
            // provider. A group that needs it is rejected as unproven.
            let Ok(files) = evaluate_make_list(rule.lhs, &recipes.context(rule.line)) else {
                continue;
            };
            for file in files.into_iter().filter(|file| file.starts_with(GEN)) {
                recipes.files.entry(file).or_default().push(index);
            }
        }
        recipes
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
            visiting: BTreeSet::new(),
            generates: false,
        };
        let result = group.collect(&rules);
        // A copy or archive rule is not generator work, however it reads.
        if !group.generates {
            return None;
        }
        Some(result.and_then(|()| group.finish(owner)))
    }
}

/// Splits `TARGETS : PREREQUISITES`, ignoring assignments and colons inside
/// Make references.
fn split_rule(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'(' | b'{' => depth += 1,
            b')' | b'}' => depth = depth.saturating_sub(1),
            b'=' if depth == 0 => return None,
            b':' if depth == 0 => {
                let rhs = &text[index + 1..];
                // `:=` assigns, and `target: NAME := value` binds a variable.
                return (!rhs.starts_with([':', '=']) && !rhs.contains(":="))
                    .then(|| (&text[..index], rhs));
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
            .filter(|rule| !rule.recipe.is_empty())
            .collect::<Vec<_>>();
        if own.len() > 1 {
            return Err("more than one recipe".into());
        }
        for rule in rules {
            self.prerequisites(rule)?;
        }
        if let [rule] = own.as_slice() {
            self.run(rule, &[], None)?;
        }
        Ok(())
    }

    /// Produces every generated prerequisite of `rule` and returns the list.
    fn prerequisites(&mut self, rule: &Rule<'_>) -> Result<Vec<String>, String> {
        let (normal, order) = rule.rhs.split_once('|').unwrap_or((rule.rhs, ""));
        let context = self.recipes.context(rule.line);
        let list = |text: &str| {
            evaluate_make_list(text, &context).map_err(|e| format!("prerequisites {text}: {e}"))
        };
        let inputs = list(normal)?;
        for file in &inputs {
            if file.starts_with(GEN) {
                self.produce(file)?;
            } else if file.starts_with(PORTS) || file.starts_with(SOURCE) {
                self.input(file)?;
            }
        }
        // An order-only prerequisite is a directory unless a rule makes it.
        for file in list(order)? {
            if self.recipes.files.contains_key(&file) {
                self.produce(&file)?;
            }
        }
        Ok(inputs)
    }

    fn produce(&mut self, file: &str) -> Result<(), String> {
        if self.products.contains(file) {
            return Ok(());
        }
        if !self.visiting.insert(file.to_owned()) {
            return Err(format!("cyclic rule for {file}"));
        }
        let candidates = self.recipes.files.get(file).cloned().unwrap_or_default();
        let recipes = self.recipes;
        let mut provider = None;
        for index in candidates {
            let rule = &recipes.rules[index];
            let inputs = self.prerequisites(rule)?;
            if !rule.recipe.is_empty() && provider.replace((rule, inputs)).is_some() {
                return Err(format!("ambiguous rule for {file}"));
            }
        }
        if let Some((rule, inputs)) = provider {
            // Without `&:` a recipe using `$@` runs once for each target.
            let single = !rule.grouped && rule.recipe.iter().any(|line| line.contains("$@"));
            let outputs = if single {
                vec![file.to_owned()]
            } else {
                evaluate_make_list(rule.lhs, &recipes.context(rule.line))
                    .map_err(|e| e.to_string())?
            };
            self.run(rule, &inputs, Some(&outputs))?;
        }
        self.visiting.remove(file);
        if self.products.contains(file) {
            Ok(())
        } else {
            Err(format!("no generator for {file}"))
        }
    }

    /// Checks one fetched or in-tree file and tracks it when it is in-tree.
    fn input(&mut self, file: &str) -> Result<(), String> {
        if !self.recipes.inv.verify_input(file) {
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
        inputs: &[String],
        outputs: Option<&[String]>,
    ) -> Result<(), String> {
        self.generates |= rule.recipe.iter().any(|line| {
            GENERATOR_PROGRAMS
                .iter()
                .any(|program| line.contains(program))
        });
        let first = self.jobs.len();
        let depends = inputs
            .iter()
            .filter(|file| self.products.contains(*file))
            .cloned()
            .collect::<Vec<_>>();
        for command in self.commands(rule, inputs, outputs)? {
            self.command(command, outputs, &depends)?;
        }
        let Some(outputs) = outputs else {
            return Ok(());
        };
        let made = self.jobs[first..]
            .iter()
            .flat_map(|job| &job.outputs)
            .collect::<BTreeSet<_>>();
        if made != outputs.iter().collect() {
            return Err(format!("{}: targets and products disagree", rule.lhs));
        }
        Ok(())
    }

    fn commands(
        &self,
        rule: &Rule<'_>,
        inputs: &[String],
        outputs: Option<&[String]>,
    ) -> Result<Vec<Command>, String> {
        let lookup = |key: &str| {
            let tool = match key {
                "PYTHON" => "@PYTHON@",
                "SHELL" => "@SHELL@",
                "ECHO" => "@ECHO@",
                "MKDIR" => "@MKDIR@",
                "MV" => "@MV@",
                "HOST_CBINDGEN" => "@CBINDGEN@",
                // Optional and empty unless a recipe sets it.
                "PYTHON_FLAGS" => "",
                _ => return None,
            };
            Some(tool.to_owned())
        };
        // Recipes expand after the whole file has been read.
        let context = self.recipes.context(usize::MAX).with_lookup(&lookup);
        let mut variables = BTreeMap::from([("PYTHONPATH".to_owned(), String::new())]);
        let mut exported = false;
        let mut commands: Vec<Command> = Vec::new();
        for line in &rule.recipe {
            let mut text = line.trim();
            while let Some(rest) = ["@", "+", "$(Q)"].iter().find_map(|p| text.strip_prefix(p)) {
                text = rest.trim_start();
            }
            // Progress messages and directory creation have no product.
            if text.is_empty()
                || text.starts_with("%mkdir")
                || makes_directory(text)
                || text.starts_with("$(ECHO) ") && !text.contains('>')
            {
                continue;
            }
            if let Some((head, tail)) = text.split_once("|| ($(RM) ") {
                if !tail.trim_end().ends_with("; false)") {
                    return Err(format!("unsupported cleanup {tail}"));
                }
                text = head.trim_end();
            }
            for command in crate::recipe_commands::split(text)? {
                let command = automatic(&command, inputs, outputs)?;
                let expanded = evaluate_make_expr(&command, &context)
                    .map_err(|e| format!("{command}: {e}"))?;
                let words = shlex::split(&expanded).ok_or("invalid quoting")?;
                let mut words = words
                    .into_iter()
                    .map(|word| shell_variables(&word, &variables))
                    .collect::<Result<Vec<_>, _>>()?;
                if let [export, name] = words.as_slice() {
                    if export == "export" && name == "PYTHONPATH" {
                        exported = true;
                        continue;
                    }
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
                        _ => return Err(format!("unsupported move {command}")),
                    }
                    continue;
                }
                let python_path = if exported {
                    variables["PYTHONPATH"]
                        .split(':')
                        .filter(|path| !path.is_empty())
                        .map(str::to_owned)
                        .collect()
                } else {
                    Vec::new()
                };
                commands.push(Command {
                    python_path,
                    words,
                    stdout,
                });
            }
        }
        Ok(commands)
    }

    fn command(
        &mut self,
        command: Command,
        declared: Option<&[String]>,
        depends: &[String],
    ) -> Result<(), String> {
        let Command {
            python_path,
            words,
            stdout,
        } = command;
        let mut words = words.into_iter().peekable();
        let program = words.next().ok_or("empty command")?;
        let mut job = Job {
            script: String::new(),
            outputs: Vec::new(),
            depends: depends.to_vec(),
            stdout: stdout.is_some(),
            options: Vec::new(),
            tool: "",
            arguments: Vec::new(),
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
        if job.tool != "text" {
            for word in words {
                let argument = self.argument(&word, declared, &mut job)?;
                job.arguments.push(argument);
            }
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
        let plain = word == "@PYTHON@"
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
            Err(format!("missing generator path {}", path.display()))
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
            requires_flex_bison: false,
            python_packages: crate::capability::python_packages(fetches),
            audited_source_dir: source_root,
            local_patch_files: fetch.local_patches(self.recipes.inv.root),
            consumers: Vec::new(),
            dir_path: self.recipes.inv.rel_dir.into(),
        })
    }
}

/// Replaces `$@`, `$<` and `$^`.
fn automatic(
    command: &str,
    inputs: &[String],
    outputs: Option<&[String]>,
) -> Result<String, String> {
    let mut text = command.to_owned();
    for (name, value) in [
        ("$@", outputs.and_then(|files| files.first()).cloned()),
        ("$<", inputs.first().cloned()),
        ("$^", (!inputs.is_empty()).then(|| inputs.join(" "))),
    ] {
        if text.contains(name) {
            text = text.replace(name, &value.ok_or_else(|| format!("no value for {name}"))?);
        }
    }
    Ok(text)
}

/// The usual guard `if test ! -d DIR ; then mkdir DIR ; else : ; fi`.
fn makes_directory(text: &str) -> bool {
    matches!(
        text.split_whitespace().collect::<Vec<_>>().as_slice(),
        ["$(IF)", "$(TEST)", "!", "-d", dir, ";", "then", "$(MKDIR)", made, ";",
         "else", "$(NOP)", ";", "fi"] if dir == made
    )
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
