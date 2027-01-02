//! Hand-written rules that make the early boot files of a board.
//!
//! `%link_kickstart` has a counterpart without a macro. A board whose firmware
//! starts one flat image links the same kernel objects itself:
//!
//! ```make
//! $(OSGENDIR)/boot/core.elf: $(KOBJSDIR)/kernel_resource.o $(KOBJSDIR)/exec_library.o
//!     $(TARGET_LD) -T $(SRCDIR)/$(CURDIR)/ldscript.lds -o $@ $^ -L$(AROS_LIB) -lautoinit
//!     $(TARGET_STRIP) --strip-debug $@
//! ```
//!
//! Such a rule is read as a [`PackageDecl`] with a [`CoreLink`]. The second
//! construct is a rule that writes a literal text with `printf`, which is how
//! the configuration file of the board firmware is made.

use serde::{Deserialize, Serialize};

use crate::linked_objects::owner;
use crate::make_expr::{evaluate_make_expr, evaluate_make_list};
use crate::packages::{PackageDecl, declaring_arch, render_output};
use crate::system_files::{Rule, Source, resolve, rules};

/// What the link line of a board core says beyond its objects and libraries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreLink {
    /// The linker script, as a CMake path.
    pub script: String,
    /// Further linker options.
    pub options: Vec<String>,
    /// Options of the strip command, empty when the ELF keeps its symbols.
    pub strip: Vec<String>,
    /// Whether the line names `$(TARGET_C_LIBS)` or libgcc.
    pub compiler_libs: bool,
}

/// A file whose whole text stands in its recipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeText {
    /// Output path, rendered as a CMake expression.
    pub output: String,
    pub lines: Vec<String>,
    /// The architecture directory of the declaring mmakefile.
    pub arch: String,
}

const KOBJS: &str = "$(KOBJSDIR)/";
const LINKERS: [&str; 3] = ["$(TARGET_LD)", "$(KERNEL_LD)", "$(AROS_LD)"];
/// Stand-ins for values that only the recipe or the configured build knows.
const INPUTS: &str = "@inputs@";
const OUTPUT: &str = "@output@";
const COMPILER_LIBS: &str = "@compiler-libs@";

/// The command of a recipe line without the prefixes that only affect output.
fn command(line: &str) -> &str {
    line.trim()
        .trim_start_matches(['@', '-'])
        .trim_start()
        .strip_prefix("$(Q)")
        .unwrap_or_else(|| line.trim().trim_start_matches(['@', '-']))
        .trim_start_matches('@')
        .trim()
}

/// Reads the core links of one mmakefile, and why others were left out.
pub(crate) fn core_links(source: &Source<'_>) -> (Vec<PackageDecl>, Vec<String>) {
    if !source.joined.contains("$(KOBJSDIR)")
        || !LINKERS.iter().any(|linker| source.joined.contains(linker))
    {
        return (Vec::new(), Vec::new());
    }
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let all = rules(source);
    for rule in &all {
        let links = rule.recipe.as_ref().is_some_and(|recipe| {
            recipe.iter().any(|line| {
                LINKERS
                    .iter()
                    .any(|linker| command(line).starts_with(linker))
            })
        });
        if !links {
            continue;
        }
        match core_link(rule, &all, source) {
            Ok(Some(link)) => found.push(link),
            Ok(None) => {}
            Err(reason) => skipped.push(format!(
                "{}:{}: kernel link of {}: {reason}",
                source.file.display(),
                rule.line + 1,
                rule.targets.join(" ")
            )),
        }
    }
    (found, skipped)
}

fn core_link(
    rule: &Rule<'_>,
    all: &[Rule<'_>],
    source: &Source<'_>,
) -> Result<Option<PackageDecl>, String> {
    let context = source.context(rule.line);
    let list = |raw: &str| evaluate_make_list(raw, &context).map_err(|error| error.to_string());
    let directory = evaluate_make_expr(KOBJS, &context).map_err(|error| error.to_string())?;
    let mut members = Vec::new();
    let mut objects = Vec::new();
    for input in list(rule.prerequisites.split('|').next().unwrap_or_default())? {
        if let Some(object) = input.strip_prefix(&directory) {
            let (name, kind) = object
                .strip_suffix(".o")
                .and_then(|object| object.rsplit_once('_'))
                .ok_or_else(|| format!("{object} is not a kernel object"))?;
            members.push((kind.to_owned(), name.to_owned()));
            objects.push(input);
        } else if input.rsplit('.').next().is_some_and(|suffix| suffix == "o") {
            // Another object needs a model of its own.
            return if members.is_empty() {
                Ok(None)
            } else {
                Err(format!("{input} is no kernel object"))
            };
        }
    }
    if members.is_empty() {
        return Ok(None);
    }
    let [target] = &rule.targets[..] else {
        return Err("it has more than one target".to_owned());
    };
    let output = resolve(target, &source.directory())?;
    let mmake = owner(all, &output, source).ok_or("no metatarget asks for it")?;

    let mut core = None;
    for line in rule.recipe.iter().flatten().map(|line| command(line)) {
        if line.is_empty() || line.starts_with("$(ECHO)") || line.starts_with("%mkdir") {
            continue;
        }
        let line = line
            .replace("$(filter %.o,$^)", INPUTS)
            .replace("$^", INPUTS)
            .replace("$@", OUTPUT)
            .replace("$(TARGET_C_LIBS)", COMPILER_LIBS);
        if let Some(arguments) = LINKERS.iter().find_map(|linker| line.strip_prefix(linker)) {
            if core.is_some() {
                return Err("it links twice".to_owned());
            }
            core = Some(link_line(&list(arguments)?, &objects, source)?);
        } else if let (Some(arguments), Some((core, _))) =
            (line.strip_prefix("$(TARGET_STRIP)"), core.as_mut())
        {
            let mut words = list(arguments)?;
            if words.pop().as_deref() != Some(OUTPUT) || !words.iter().all(|word| is_plain(word)) {
                return Err(format!("unknown strip command `{line}`"));
            }
            core.strip = words;
        } else {
            return Err(format!("unknown command `{line}`"));
        }
    }
    let (core, uselibs) = core.ok_or("it does not link")?;
    Ok(Some(PackageDecl {
        file: source.file.display().to_string(),
        mmake,
        output,
        members,
        startup: None,
        uselibs,
        is_kickstart: true,
        core: Some(core),
        resolved: Vec::new(),
        arch: declaring_arch(source.rel_dir),
    }))
}

/// Whether `word` can go into a command without being interpreted.
fn is_plain(word: &str) -> bool {
    !word.contains([
        '$', ';', '"', '\'', '`', '<', '>', '|', '&', '(', ')', '\\', '@', '*',
    ])
}

/// The linker options and the libraries of a link line.
fn link_line(
    words: &[String],
    objects: &[String],
    source: &Source<'_>,
) -> Result<(CoreLink, Vec<String>), String> {
    let mut core = CoreLink::default();
    let mut libraries = Vec::new();
    let mut linked = Vec::new();
    let mut output = None;
    let mut words = words.iter().map(String::as_str);
    while let Some(word) = words.next() {
        match word {
            INPUTS => linked.extend(objects.iter().map(String::as_str)),
            COMPILER_LIBS | "-lgcc" => core.compiler_libs = true,
            "-o" => output = words.next(),
            // The engine writes its own map next to the ELF.
            "-Map" => {
                words.next();
            }
            "-T" => {
                let script = words.next().ok_or("-T names no script")?;
                core.script = resolve(script, &source.directory())?;
            }
            _ if word.starts_with("-L") => {}
            _ if objects.iter().any(|object| object == word) => linked.push(word),
            _ if !is_plain(word) => return Err(format!("unknown word `{word}`")),
            _ => match word.strip_prefix("-l") {
                Some(library) => libraries.push(library.to_owned()),
                None if word.starts_with('-') => core.options.push(word.to_owned()),
                None => return Err(format!("unknown input {word}")),
            },
        }
    }
    if output != Some(OUTPUT) {
        return Err("it does not link its target".to_owned());
    }
    if linked != objects.iter().map(String::as_str).collect::<Vec<_>>() {
        return Err("it does not link its prerequisites in order".to_owned());
    }
    if core.script.is_empty() {
        return Err("it has no linker script".to_owned());
    }
    Ok((core, libraries))
}

/// Reads the rules that write a literal text with `printf "..." > $@`.
pub(crate) fn recipe_texts(source: &Source<'_>) -> Vec<RecipeText> {
    if !source.joined.contains("printf ") {
        return Vec::new();
    }
    rules(source)
        .iter()
        .filter_map(|rule| {
            let ([target], Some([line])) = (&rule.targets[..], rule.recipe.as_deref()) else {
                return None;
            };
            let text = command(line)
                .strip_prefix("printf \"")?
                .strip_suffix("> $@")?
                .trim_end()
                .strip_suffix('"')?;
            // `printf` reads its format, so only plain line breaks are taken.
            let plain = text.replace("\\n", "\n");
            if plain.contains(['%', '\\', '"', '`', ';']) || !plain.ends_with('\n') {
                return None;
            }
            let lines = plain
                .lines()
                .map(|line| render_output(line, source.scope, rule.line).ok())
                .collect::<Option<Vec<_>>>()?;
            Some(RecipeText {
                output: resolve(target, &source.directory()).ok()?,
                lines,
                arch: declaring_arch(source.rel_dir),
            })
        })
        .collect()
}
