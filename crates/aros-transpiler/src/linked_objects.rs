//! Programs and modules that a hand-written rule links from macro objects.
//!
//! `%rule_compile` and `%rule_compile_multi` only make objects. A recipe then
//! links them itself, with `$(HOST_CC) $^ -o $@` or with `%link_module_q`.
//! `%build_prog compiler=host` and `%build_module_simple` do the same two
//! steps, so such a rule is read as one of these declarations.

use std::fmt::Write as _;

use crate::make_expr::evaluate_make_list;
use crate::parser::{Invocation, macro_arg, macro_argument_names};
use crate::recipe_generators::stem;
use crate::system_files::{Rule, Source, resolve, rules};

/// One object and the source it is compiled from.
struct Object<'i> {
    path: String,
    source: String,
    call: &'i Invocation,
}

/// Adds the declarations that the link rules of one mmakefile stand for.
pub fn expand(mut invocations: Vec<Invocation>, source: &Source<'_>) -> Vec<Invocation> {
    if !["%link_module_q", "$(HOST_CC)"]
        .iter()
        .any(|link| source.joined.contains(link))
    {
        return invocations;
    }
    let objects = objects(&invocations, source);
    if objects.is_empty() {
        return invocations;
    }
    let rules = rules(source);
    let mut found = Vec::new();
    for rule in &rules {
        let Some(link) = link(rule) else { continue };
        for (target, inputs) in products(rule, &objects, source) {
            let Some(owner) = owner(&rules, &target, source) else {
                continue;
            };
            found.extend(declaration(&link, &owner, &target, &inputs));
        }
    }
    invocations.extend(found);
    invocations
}

enum Link {
    /// The words of the link line besides the compiler, `$^` and `-o $@`.
    HostProgram(String),
    Module,
}

/// The link step, when it is all that the recipe does.
fn link(rule: &Rule<'_>) -> Option<Link> {
    let mut commands = rule.recipe.as_ref()?.iter().map(|line| {
        line.trim_start_matches(['@', '-'])
            .trim_start_matches("$(Q)")
            .trim_start()
    });
    let command = commands.find(|line| !line.starts_with("$(ECHO)"))?;
    if commands.next().is_some() {
        return None;
    }
    if let Some(arguments) = command.strip_prefix("%link_module_q ") {
        let known = ["err", "objs", "module"];
        return (macro_argument_names(arguments)
            .iter()
            .all(|name| known.contains(&name.as_str()))
            && matches!(macro_arg(arguments, "objs").as_deref(), Some("$<" | "$^")))
        .then_some(Link::Module);
    }
    let (before, after) = command.strip_prefix("$(HOST_CC) ")?.split_once("-o $@")?;
    let line = format!("{before} {after}");
    let (before, after) = line.split_once("$^")?;
    let options = format!("{before} {after}");
    // Nothing else that names a file or that a shell would interpret.
    (!options.contains(['>', '<', '|', ';', '&', '`', '"', '\'', '@', '^', '*', '%'])).then(|| {
        // The engine passes the configured host linker flags itself.
        let options = options
            .split_whitespace()
            .filter(|word| *word != "$(HOST_LDFLAGS)")
            .collect::<Vec<_>>();
        Link::HostProgram(options.join(" "))
    })
}

/// The objects that the compile macros of this mmakefile make.
fn objects<'i>(invocations: &'i [Invocation], source: &Source<'_>) -> Vec<Object<'i>> {
    let mut objects = Vec::new();
    for call in invocations {
        let key = match call.name.as_str() {
            "rule_compile" => "basename",
            "rule_compile_multi" => "basenames",
            _ => continue,
        };
        let known = [key, "mmake", "cflags", "cppflags", "targetdir", "compiler"];
        if !macro_argument_names(&call.args)
            .iter()
            .all(|name| known.contains(&name.as_str()))
        {
            continue;
        }
        let context = source.context(call.line);
        let list = |key| {
            macro_arg(&call.args, key).and_then(|raw| evaluate_make_list(&raw, &context).ok())
        };
        let (Some(files), Some(directories)) = (list(key), list("targetdir")) else {
            continue;
        };
        let [directory] = &directories[..] else {
            continue;
        };
        for file in files {
            let name = file.rsplit('/').next().unwrap_or(&file);
            if let Ok(path) = resolve(&format!("{directory}/{name}.o"), &source.directory()) {
                objects.push(Object {
                    path,
                    source: file,
                    call,
                });
            }
        }
    }
    objects
}

/// The files that `rule` links, each with its objects.
fn products<'o, 'i>(
    rule: &Rule<'_>,
    objects: &'o [Object<'i>],
    source: &Source<'_>,
) -> Vec<(String, Vec<&'o Object<'i>>)> {
    let context = source.context(rule.line);
    let normal = rule.prerequisites.split('|').next().unwrap_or_default();
    let (Ok(inputs), [target]) = (evaluate_make_list(normal, &context), &rule.targets[..]) else {
        return Vec::new();
    };
    let absolute = |path: &str| resolve(path, &source.directory()).ok();
    if rule.pattern.is_none() && !target.contains('%') {
        let members = inputs
            .iter()
            .map(|input| {
                let input = absolute(input)?;
                objects.iter().find(|object| object.path == input)
            })
            .collect::<Option<Vec<_>>>();
        return absolute(target)
            .zip(members.filter(|members| !members.is_empty()))
            .into_iter()
            .collect();
    }
    let [input] = &inputs[..] else {
        return Vec::new();
    };
    let Some(input) = absolute(input) else {
        return Vec::new();
    };
    objects
        .iter()
        .filter_map(|object| {
            let stem = stem(&input, &object.path)?;
            Some((absolute(&target.replacen('%', stem, 1))?, vec![object]))
        })
        .collect()
}

/// The metatarget that names `file` as a prerequisite.
pub fn owner(rules: &[Rule<'_>], file: &str, source: &Source<'_>) -> Option<String> {
    rules
        .iter()
        .filter(|rule| matches!(&rule.targets[..], [name] if !name.contains(['/', '$', '%'])))
        .find(|rule| {
            let list = rule.prerequisites.replace('|', " ");
            evaluate_make_list(&list, &source.context(rule.line)).is_ok_and(|inputs| {
                inputs
                    .iter()
                    .any(|input| resolve(input, &source.directory()).as_deref() == Ok(file))
            })
        })
        .map(|rule| rule.targets[0].clone())
}

fn declaration(
    link: &Link,
    owner: &str,
    target: &str,
    objects: &[&Object<'_>],
) -> Option<Invocation> {
    let argument = |object: &Object<'_>, key| macro_arg(&object.call.args, key);
    let first = objects.first()?;
    let compiler = argument(first, "compiler").unwrap_or_else(|| "target".to_owned());
    // One declaration has one set of compiler flags.
    if objects.iter().any(|object| {
        argument(object, "compiler").unwrap_or_else(|| "target".to_owned()) != compiler
            || ["cflags", "cppflags"]
                .iter()
                .any(|key| argument(object, key) != argument(first, key))
    }) {
        return None;
    }
    let (directory, file) = target.rsplit_once('/')?;
    let sources = objects
        .iter()
        .map(|object| object.source.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut args = format!("mmake={owner}-{file} files=\"{sources}\"");
    for key in ["cflags", "cppflags"] {
        if let Some(value) = argument(first, key).filter(|value| !value.is_empty()) {
            let _ = write!(args, " {key}=\"{value}\"");
        }
    }
    let name = match (link, compiler.as_str()) {
        (Link::HostProgram(options), "host") => {
            let _ = write!(
                args,
                " progname={file} targetdir=\"{directory}\" compiler=host ldflags=\"{options}\""
            );
            "build_prog"
        }
        (Link::Module, "target") => {
            let (name, kind) = file.rsplit_once('.')?;
            let _ = write!(
                args,
                " modname={name} modtype={kind} moduledir=\"{directory}\""
            );
            "build_module_simple"
        }
        _ => return None,
    };
    Some(Invocation {
        name: name.to_owned(),
        args,
        // The last compile macro sees the flags of all objects.
        line: objects.iter().map(|object| object.call.line).max()?,
    })
}
