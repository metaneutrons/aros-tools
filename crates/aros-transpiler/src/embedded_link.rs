//! Binary input of a source-bound final ELF link. The package is a file
//! provider, not a C compilation unit. Never forward shell text to CMake.
use super::{
    BUILD_GENERATED_ROOT, ConditionalTruth, DirVars, Rule, SOURCE_ROOT_ALIAS, TargetAssignment,
    VarScope, evaluate_rule_list, variable_guard,
};
use crate::make_expr::{MakeExprContext, evaluate_make_list};
use aros_common::native_build_contract::{
    NativeBuildContract, NativeMediaLayout, NativeResidencyPolicy,
};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedLink {
    pub package: String,
    pub object: String,
    pub format: String,
    pub architecture: String,
    pub rename: String,
}

pub(super) struct Context<'a> {
    pub scope: &'a VarScope,
    pub dirs: &'a DirVars,
    pub root: &'a Path,
    pub rel_dir: &'a Path,
    pub contract: &'a NativeBuildContract,
}

fn commands(rule: &Rule) -> Result<Vec<Vec<&str>>, String> {
    if !rule.valid
        || rule.state != ConditionalTruth::True
        || rule.double_colon
        || rule.order_only.is_some()
        || rule.inline_recipe.is_some()
    {
        return Err("ambiguous or unsupported embedded link rule".into());
    }
    let mut result = Vec::new();
    for recipe in &rule.recipes {
        if recipe.state == ConditionalTruth::False {
            continue;
        }
        if !recipe.valid || recipe.state != ConditionalTruth::True {
            return Err("unresolved command in embedded link".into());
        }
        let text = recipe.text.trim();
        let text = text.strip_prefix('@').unwrap_or(text);
        // Diagnostic lines are not build actions. Accept only simple quoted text.
        if let Some(message) = text
            .strip_prefix("$(ECHO) \"")
            .and_then(|s| s.strip_suffix('"'))
        {
            if message.contains(['"', '`', '\\'])
                || message.contains("$(")
                    && message.split("$(").skip(1).any(|s| {
                        !s.split_once(')')
                            .is_some_and(|(k, _)| super::validate_identifier(k))
                    })
            {
                return Err("unsupported diagnostic expression".into());
            }
            continue;
        }
        result.push(text.split_whitespace().collect());
    }
    Ok(result)
}

impl Context<'_> {
    fn expand(&self, raw: &str, line: usize) -> Result<Vec<String>, String> {
        evaluate_rule_list(raw, self.scope, self.dirs, self.root, self.rel_dir, line)
    }
    fn single(&self, raw: &str, line: usize) -> Result<String, String> {
        let words = self.expand(raw, line)?;
        match words.as_slice() {
            [word] => Ok(word.clone()),
            _ => Err(format!("expected one path for {raw}")),
        }
    }
    pub(super) fn prove(
        &self,
        rules: &[Rule],
        assignments: &[TargetAssignment],
    ) -> Result<(usize, EmbeddedLink), (usize, String)> {
        let active = || {
            rules
                .iter()
                .enumerate()
                .filter(|(_, r)| r.state != ConditionalTruth::False)
        };
        let mut producers = active().filter(|(_, r)| {
            r.recipes
                .iter()
                .any(|c| c.text.contains("$(TARGET_OBJCOPY)"))
        });
        let Some((index, rule)) = producers.next() else {
            return Err((0, "missing binary object producer".into()));
        };
        let fail = |reason: String| (rule.line, reason);
        if producers.next().is_some() || !assignments.is_empty() {
            return Err(fail(
                "ambiguous binary object producer or target-specific override".into(),
            ));
        }
        for name in [
            "TARGET_OBJCOPY",
            "KERNEL_LD",
            "TARGET_OBJDUMP",
            "SHELL",
            "CROSSTOOLSDIR",
            "AROS_LIB",
            "KOBJSDIR",
            "AROSARCHDIR",
            "OSGENDIR",
            "GENDIR",
            "SRCDIR",
            "CURDIR",
            "ECHO",
        ] {
            if self.scope.is_known_local(name) {
                return Err(fail(format!("shadowed native link binding {name}")));
            }
        }
        let link = self.binary(rule).map_err(fail)?;
        let mut consumer = None;
        let mut outputs_seen = std::collections::BTreeSet::new();
        for (i, r) in active() {
            if i == index {
                continue;
            }
            let outputs = self.expand(&r.target, r.line).map_err(fail)?;
            if outputs.iter().any(|p| {
                p.eq_ignore_ascii_case(&link.object)
                    || p.contains('%')
                    || (p.starts_with(BUILD_GENERATED_ROOT)
                        && !outputs_seen.insert(p.to_ascii_lowercase()))
            }) {
                return Err(fail("competing binary object rule".into()));
            }
            if self
                .expand(&r.prerequisites, r.line)
                .map_err(fail)?
                .contains(&link.object)
                && consumer.replace(r).is_some()
            {
                return Err(fail("multiple binary object consumers".into()));
            }
        }
        let elf =
            consumer.ok_or_else(|| fail("no final link consumes the binary object".into()))?;
        self.validate_link(elf, &link).map_err(|e| (elf.line, e))?;
        Ok((index, link))
    }

    fn binary(&self, rule: &Rule) -> Result<EmbeddedLink, String> {
        let object = self.single(&rule.target, rule.line)?;
        let Some((directory, _)) = object.rsplit_once('/') else {
            return Err("missing object directory".into());
        };
        if !super::is_generated_object_path(&object, BUILD_GENERATED_ROOT)
            || !object[BUILD_GENERATED_ROOT.len() + 1..]
                .split('/')
                .all(super::safe_path_component)
        {
            return Err("unsafe generated binary object path".into());
        }
        let sources = self.expand(&rule.prerequisites, rule.line)?;
        let [_, recipe] = sources.as_slice() else {
            return Err("expected package and recipe inputs".into());
        };
        if recipe != &format!("{SOURCE_ROOT_ALIAS}/{}", self.contract.core.recipe) {
            return Err("unbound binary recipe".into());
        }
        let package = crate::packages::render_output(
            rule.prerequisites
                .split_whitespace()
                .next()
                .unwrap_or_default(),
            self.scope,
            rule.line,
        )?;
        let (_, relative) = package.split_once("}/").ok_or("unbound package root")?;
        super::validate_relative_path(relative)?;
        let actions = commands(rule)?;
        let [mkdir, copy] = actions.as_slice() else {
            return Err("unexpected binary object actions".into());
        };
        let ["%mkdirs_q", dir] = mkdir.as_slice() else {
            return Err("expected object directory".into());
        };
        let [
            "$(TARGET_OBJCOPY)",
            "-I",
            "binary",
            "-O",
            format,
            "-B",
            arch,
            "--rename-section",
            rename,
            "\"$<\"",
            "\"$@\"",
        ] = copy.as_slice()
        else {
            return Err("unsupported objcopy transformation".into());
        };
        let NativeMediaLayout::Embedded { bsp_section, .. } = &self.contract.media.layout else {
            return Err("unexpected embedded object".into());
        };
        if self.single(dir, usize::MAX)? != directory
            || *arch != self.contract.abi.source_cpu
            || *format != NativeResidencyPolicy::OBJECT_FORMAT
            || *rename != format!(".data={bsp_section},alloc,load,readonly,data,contents")
        {
            return Err(
                "objcopy destination, architecture or section conflicts with contract".into(),
            );
        }
        Ok(EmbeddedLink {
            package,
            object,
            format: (*format).into(),
            architecture: (*arch).into(),
            rename: (*rename).into(),
        })
    }

    fn validate_link(&self, rule: &Rule, link: &EmbeddedLink) -> Result<(), String> {
        let core = &self.contract.core;
        let output = self.single(&rule.target, rule.line)?;
        super::validate_relative_path(
            output
                .strip_prefix(&format!("{BUILD_GENERATED_ROOT}/"))
                .ok_or("link output outside generated tree")?,
        )?;
        let (directory, name) = output.rsplit_once('/').ok_or("missing link directory")?;
        let stem = name.strip_suffix(".elf").ok_or("expected ELF output")?;
        let script = format!("{SOURCE_ROOT_ALIAS}/{}", core.linker_script);
        let check = format!("{SOURCE_ROOT_ALIAS}/{}", core.residency_check);
        let mut inputs = Vec::new();
        for (members, kind) in [
            (&core.resources, "resource"),
            (&core.libraries, "library"),
            (&core.devices, "device"),
        ] {
            inputs.extend(
                members
                    .iter()
                    .map(|m| format!("{BUILD_GENERATED_ROOT}/kobjs/{m}_{kind}.o")),
            );
        }
        inputs.extend([link.object.clone(), script.clone(), check.clone()]);
        if self.expand(&rule.prerequisites, rule.line)? != inputs {
            return Err("final link inputs or order disagree with the native contract".into());
        }
        let actions = commands(rule)?;
        let [mkdir, ld, verify] = actions.as_slice() else {
            return Err("missing or extra final link action".into());
        };
        let ["%mkdirs_q", dir] = mkdir.as_slice() else {
            return Err("missing link directory".into());
        };
        let [
            "$(KERNEL_LD)",
            "-Map",
            map,
            "-T",
            lds,
            "-o",
            "$@",
            "$(filter",
            "%.o,$^)",
            args @ ..,
        ] = ld.as_slice()
        else {
            return Err("unsupported ordered link arguments".into());
        };
        let ["$(SHELL)", checker, "\"$(TARGET_OBJDUMP)\"", "\"$@\""] = verify.as_slice() else {
            return Err("unbound residency check".into());
        };
        if self.single(dir, usize::MAX)? != directory
            || self.single(map, usize::MAX)? != format!("{directory}/{stem}.map")
            || self.single(lds, usize::MAX)? != script
            || self.single(checker, usize::MAX)? != check
        {
            return Err("link outputs, script or residency check disagree".into());
        }
        self.archives(&args.join(" "))
    }

    fn archives(&self, expression: &str) -> Result<(), String> {
        let lookup = |key: &str| match key {
            "CROSSTOOLSDIR" => Some("toolchain".to_owned()),
            _ => self.scope.path_raw_at(key, usize::MAX),
        };
        let guard = |key: &str| variable_guard(self.scope, key, usize::MAX);
        let context =
            MakeExprContext::new(self.scope, self.dirs, usize::MAX, self.root, self.rel_dir)
                .with_lookup(&lookup)
                .with_guard(&guard);
        let args = evaluate_make_list(expression, &context).map_err(|e| e.to_string())?;
        let mut expected = vec![format!("-L{}", self.single("$(AROS_LIB)", usize::MAX)?)];
        expected.extend(
            self.contract
                .core
                .link_libraries
                .iter()
                .map(|name| format!("-l{name}")),
        );
        let version = self
            .contract
            .make_variables
            .get("TARGET_GCC_VER")
            .ok_or("missing compiler version")?;
        expected.push(format!(
            "-Ltoolchain/lib/gcc/{}/{version}",
            self.contract.abi.target_triple
        ));
        expected.push("-lgcc".into());
        if args != expected {
            return Err(format!(
                "unbound native archive search or order: {args:?} expected {expected:?}"
            ));
        }
        Ok(())
    }
}
