//! `%build_with_configure` for a package of the target system.
//!
//! The macro computes the configure options, the environment and the install
//! variables in Make. This module expands the macro with the templates of
//! the source tree and evaluates those variables, so a change upstream needs
//! no change here. The compiler and its tools come from the engine, which
//! also owns the order of configure, build and installation.

use crate::ast::{ConfigureBuildDecl, ConfigurePackage, MetaTargetRule};
use crate::composite_macros::expand_call;
use crate::fetch::FetchDecl;
use crate::macro_variables::MacroVariables;
use crate::make_vars::collect_vars_with_source;
use crate::parser::{join_continuations, Invocation, TargetContext};
use crate::MakeExprContext;
use std::collections::BTreeMap;
use std::path::Path;

/// The macro's target that does all the work.
const BUILD_TARGET: &str = "-build_and_install-quick";

/// The macro's own metatargets, which lead to that target. The template also
/// lets the packing step and the build require each other. That step is not
/// built, so its rule stays out.
pub fn meta_rules(builds: &[ConfigureBuildDecl]) -> Vec<MetaTargetRule> {
    builds
        .iter()
        .filter(|build| build.package.is_some())
        .filter_map(|build| {
            let mmake = build.mmake_name.strip_suffix(BUILD_TARGET)?;
            Some(["", "-target", "-quick"].map(|suffix| MetaTargetRule {
                name: format!("{mmake}{suffix}"),
                dependencies: vec![build.mmake_name.clone()],
            }))
        })
        .flatten()
        .collect()
}

/// The recipe that contains the call.
pub struct Recipe<'a> {
    pub root: &'a Path,
    pub relative_dir: &'a Path,
    /// The recipe with joined continuation lines.
    pub text: &'a str,
    pub dirs: &'a crate::dirs::DirVars,
    pub target: Option<&'a TargetContext>,
    pub fetches: &'a [FetchDecl],
}

/// What the engine provides for a tool variable of `config/target.cfg.in`.
///
/// `${...}` stands for a CMake variable. The compiler already knows the target,
/// the system headers and the default libraries, so the variables that hold
/// those flags are empty.
fn toolchain(name: &str) -> Option<&'static str> {
    Some(match name {
        "TARGET_CC" | "TARGET_CXX" => "${AROS_CONFIGURE_CC}",
        "TARGET_CPP" => "${AROS_CONFIGURE_CC} -E",
        "TARGET_AS" => "${AROS_CONFIGURE_CC} -c",
        "TARGET_LD" => "${AROS_CONFIGURE_LD}",
        "AR_PLAIN" => "${CMAKE_AR}",
        "NM_PLAIN" => "${CMAKE_NM}",
        "RANLIB" => "${CMAKE_RANLIB}",
        "OBJCOPY" | "TARGET_OBJCOPY" => "${CMAKE_OBJCOPY}",
        "STRIP_PLAIN" | "TARGET_STRIP" => "${CMAKE_STRIP}",
        "HOST_CC" | "HOST_DEF_CC" => "${AROS_CONFIGURE_HOST_CC}",
        "HOST_CXX" => "${AROS_CONFIGURE_HOST_CXX}",
        "HOST_LD" => "ld",
        "AROS_HOST_CPU" => "${CMAKE_HOST_SYSTEM_PROCESSOR}",
        "TARGET_CFLAGS" | "TARGET_CXXFLAGS" => "$(OPTIMIZATION_CFLAGS) $(USER_CFLAGS)",
        "OPTIMIZATION_CFLAGS" | "HOST_CFLAGS" | "HOST_CXXFLAGS" => "-O2",
        "TARGET_SYSROOT" | "TARGET_LDFLAGS" | "TARGET_AFLAGS" | "TARGET_C_LIBS"
        | "TARGET_ISA_CFLAGS" | "TARGET_ISA_LDFLAGS" | "BASE_CFLAGS" | "BASE_CXXFLAGS"
        | "BASE_CPPFLAGS" | "KERNEL_ISA_CFLAGS" | "HOST_ISA_CFLAGS" | "HOST_CPPFLAGS"
        | "HOST_LDFLAGS" | "AFLAGS" | "USER_CFLAGS" | "USER_CXXFLAGS" | "USER_CPPFLAGS"
        | "USER_LDFLAGS" | "USER_INCLUDES" => "",
        _ => return None,
    })
}

/// Splits evaluated text into the words a shell would pass on.
fn words(text: &str) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (None, ' ' | '\t' | '\n') => result.extend(word.take()),
            (None, '"' | '\'') => {
                quote = Some(character);
                word.get_or_insert_with(String::new);
            }
            (Some(open), _) if open == character => quote = None,
            (None | Some('"'), '\\') => {
                let next = characters.next().ok_or("a trailing backslash")?;
                word.get_or_insert_with(String::new).push(next);
            }
            (None, '|' | '&' | '<' | '>' | '(' | ')') | (None | Some('"'), '`') => {
                return Err(format!("shell syntax `{character}`"));
            }
            // The engine passes these words on as CMake list items.
            (_, ';') => return Err("a semicolon".to_owned()),
            _ => word.get_or_insert_with(String::new).push(character),
        }
    }
    if quote.is_some() {
        return Err("an open quote".to_owned());
    }
    result.extend(word);
    Ok(result)
}

pub fn parse(invocation: &Invocation, recipe: &Recipe<'_>) -> Result<ConfigureBuildDecl, String> {
    let target = recipe
        .target
        .filter(|target| target.native_configuration_inputs.is_empty())
        .ok_or("a configure package needs a selected target")?;
    if target.toolchain.as_deref() != Some("llvm") {
        return Err("a configure package needs the LLVM toolchain".to_owned());
    }
    let expanded = expand_call(
        &format!("%{} {}", invocation.name, invocation.args),
        &recipe.root.join(recipe.relative_dir),
        recipe.root,
    )?;
    let arguments = expanded
        .provenance
        .iter()
        .find_map(|line| line.macro_stack.first())
        .map(|frame| frame.resolved_arguments.clone())
        .ok_or("the macro has no template")?;

    let text = join_continuations(&expanded.text);
    evaluate(&arguments, &text, invocation.line, recipe, target)
}

fn evaluate(
    arguments: &BTreeMap<String, String>,
    text: &str,
    line: usize,
    recipe: &Recipe<'_>,
    target: &TargetContext,
) -> Result<ConfigureBuildDecl, String> {
    let argument = |name: &str| arguments.get(name).map_or("", |value| value.trim());
    if argument("compiler") != "target" {
        return Err(format!(
            "compiler={} is not a package of the target system",
            argument("compiler")
        ));
    }
    if argument("nix") == "yes" {
        return Err("nix=yes needs the Unix path layer at link time".to_owned());
    }
    let (scope, _) = collect_vars_with_source(recipe.text, Some(target), recipe.root, None);
    let context = MakeExprContext::new(&scope, recipe.dirs, line, recipe.root, recipe.relative_dir);
    let lookup = |name: &str| {
        if scope.raw_at(name, line).is_some() {
            return None;
        }
        toolchain(name)
            .map(|value| value.replace("${", "$${"))
            .or_else(|| target.value_of(name))
            // Make expands a name that nothing defines to nothing. That
            // holds for the package's own names and for names that no
            // configuration template mentions.
            .or_else(|| {
                (name.starts_with(argument("mmake")) || recipe.dirs.configuration_never_names(name))
                    .then(String::new)
            })
    };
    let variables = MacroVariables::read(text, context, &lookup);
    let value = |raw: &str| {
        variables
            .evaluate(raw)
            .map_err(|error| format!("{raw}: {error}"))
    };
    let list = |raw: &str| {
        let text = value(raw)?;
        words(&text).map_err(|reason| format!("{raw} contains {reason}"))
    };
    let mmake = value(argument("mmake"))?;
    let own = |name: &str| format!("$({mmake}-{name})");

    // A step between configure, build and installation would need an order
    // inside the package. The one upstream always names packs an archive
    // and does nothing unless a recipe asks for it.
    for step in ["preconfigure", "postconfigure", "postinstall"] {
        if let Some(name) = list(argument(step))?
            .iter()
            .find(|name| !name.ends_with("-make-package"))
        {
            return Err(format!("{step}={name} runs between the steps of the build"));
        }
    }
    let mut configure_options = list(&own("config_opts"))?;
    configure_options.extend(list(argument("extraoptions"))?);
    let environment = list(&own("cfg-env"))?;
    if let Some(entry) = environment.iter().find(|entry| {
        entry.split_once('=').is_none_or(|(name, _)| {
            name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    }) {
        return Err(format!("`{entry}` is not an environment entry"));
    }
    let source_dir = value(argument("srcdir"))?.trim().to_owned();
    let fetch_targets = recipe
        .fetches
        .iter()
        .filter(|fetch| Path::new(&source_dir).starts_with(&fetch.destination))
        .map(|fetch| fetch.name.clone())
        .collect();
    Ok(ConfigureBuildDecl {
        mmake_name: format!("{mmake}{BUILD_TARGET}"),
        mode: "package".to_owned(),
        source_dir,
        binary_dir: value(&own("pkgdir"))?.trim().to_owned(),
        install_prefix: value(&own("prefix"))?.trim().to_owned(),
        input_manifest: String::new(),
        private_products: Vec::new(),
        install_products: Vec::new(),
        // `<mmake>-target` in the template.
        dependency_targets: vec!["includes".to_owned(), "core-linklibs".to_owned()],
        provided_library: None,
        provider_target: None,
        package: Some(ConfigurePackage {
            fetch_targets,
            configure_options,
            build_environment: argument("use_build_env") == "yes",
            environment,
            install_options: list(&own("install_opts"))?,
            install_prog_dir: format!("{}/", value(&own("PROGDIR"))?.trim()),
            install_target: value(argument("install_target"))?.trim().to_owned(),
            touch: argument("touch") == "yes",
        }),
        dir_path: recipe.relative_dir.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn words_follow_the_shell() {
        assert_eq!(
            words(r#"A="x y" B= --c='d e' f\ g "${ROOT}/h""#).unwrap(),
            ["A=x y", "B=", "--c=d e", "f g", "${ROOT}/h"]
        );
        for text in ["a | b", "`date`", "\"open", "a;b"] {
            assert!(words(text).is_err(), "{text}");
        }
    }
}
