//! Closed source-generator admission and final target adjustments.

use super::{
    capability_diagnostics_for_targets, render_meta_token, Diagnostic, FetchDecl, MetaTargetRule,
    Path, TargetContext, TargetDefinition,
};
use crate::capability::graphics::{self, admission};
use crate::parser::{join_mm_continuations, META_RULE_RE};

pub(super) struct PythonOutputContext<'a> {
    pub(super) root: &'a Path,
    pub(super) rel_dir: &'a Path,
    pub(super) relative_path: &'a Path,
    pub(super) target: Option<&'a TargetContext>,
    pub(super) invocation_owners: &'a std::collections::BTreeMap<String, usize>,
    pub(super) targets: &'a mut Vec<TargetDefinition>,
    pub(super) ownership_fetches: &'a [FetchDecl],
    pub(super) capability_errors: &'a mut Vec<Diagnostic>,
    pub(super) skipped_programs: &'a mut Vec<String>,
}

pub(super) fn collect_python_outputs(
    context: PythonOutputContext<'_>,
) -> Vec<crate::ast::PythonOutputsDecl> {
    let PythonOutputContext {
        root,
        rel_dir,
        relative_path,
        target,
        invocation_owners,
        targets,
        ownership_fetches,
        capability_errors,
        skipped_programs,
    } = context;
    let admission = admission::admit_generators(admission::GeneratorContext {
        root,
        rel_dir,
        invocation_owners,
        targets,
        ownership_fetches,
        target,
    });
    apply_admission(
        admission,
        relative_path,
        targets,
        capability_errors,
        skipped_programs,
    )
}

/// Adds the generator groups read from the recipes. A group whose files all
/// have an ordinary script rule stays with those rules. Otherwise the group
/// is the only producer. Returns a diagnostic for each consumer of a recipe
/// that could not be read.
pub(super) fn adopt_recipe_groups(
    (groups, rejected): (
        Vec<crate::ast::PythonOutputsDecl>,
        Vec<crate::collector::port_inventory::RejectedRecipe>,
    ),
    relative_path: &Path,
    python_outputs: &mut Vec<crate::ast::PythonOutputsDecl>,
    script_outputs: &mut Vec<crate::copy_includes::ScriptOutputDecl>,
) -> Vec<Diagnostic> {
    for group in groups {
        let files = group.files().collect::<std::collections::BTreeSet<_>>();
        // A closed capability that already makes a file keeps the whole group.
        if python_outputs
            .iter()
            .flat_map(crate::ast::PythonOutputsDecl::files)
            .any(|file| files.contains(&file))
        {
            continue;
        }
        let made = |rule: &crate::copy_includes::ScriptOutputDecl| {
            std::iter::once(&rule.output)
                .chain(&rule.additional_outputs)
                .filter(|file| {
                    // Script rules name the build directory as CMake does.
                    files.contains(&file.replace("${CMAKE_BINARY_DIR}", "${AROS_BUILD_DIR}"))
                })
                .count()
        };
        if script_outputs.iter().map(made).sum::<usize>() == files.len() {
            continue;
        }
        script_outputs.retain(|rule| made(rule) == 0);
        python_outputs.push(group);
    }
    unread_recipes(rejected, relative_path, python_outputs)
}

/// Reports each consumer of a generator recipe that could not be read, unless
/// a capability provides that metatarget.
fn unread_recipes(
    rejected: Vec<crate::collector::port_inventory::RejectedRecipe>,
    relative_path: &Path,
    python_outputs: &[crate::ast::PythonOutputsDecl],
) -> Vec<Diagnostic> {
    rejected
        .into_iter()
        .filter(|recipe| {
            !python_outputs
                .iter()
                .any(|group| group.owner == recipe.metatarget)
        })
        .flat_map(|recipe| {
            capability_diagnostics_for_targets(
                relative_path,
                None,
                vec![recipe.consumer],
                format!(
                    "generator recipe {} is not understood: {}",
                    recipe.metatarget, recipe.reason
                ),
            )
        })
        .collect()
}

pub(super) fn apply_admission(
    admission: admission::StageResult,
    relative_path: &Path,
    targets: &mut Vec<TargetDefinition>,
    capability_errors: &mut Vec<Diagnostic>,
    skipped_programs: &mut Vec<String>,
) -> Vec<crate::ast::PythonOutputsDecl> {
    for removal in admission.removals {
        match removal {
            admission::TargetRemoval::Mmake(mmake) => {
                targets.retain(|candidate| candidate.mmake_name != mmake);
            }
            admission::TargetRemoval::Directory(directory) => {
                targets.retain(|candidate| candidate.dir_path != directory);
            }
        }
    }
    for failure in admission.failures {
        capability_errors.extend(capability_diagnostics_for_targets(
            relative_path,
            None,
            failure.owners,
            failure.message,
        ));
        if let Some(skipped) = failure.skipped_program {
            skipped_programs.push(skipped);
        }
    }
    admission.outputs
}

/// A sealed MetaMake project owns its entire namespace. For standalone
/// builds project only typed selectors and SDK toolchain gates, never
/// arbitrary recipe variables or host environment strings.
fn meta_globals(
    target: &TargetContext,
) -> std::borrow::Cow<'_, std::collections::BTreeMap<String, String>> {
    if !target.native_metamake_globals.is_empty() || !target.native_configuration_inputs.is_empty()
    {
        return std::borrow::Cow::Borrowed(&target.native_metamake_globals);
    }
    let mut globals = crate::make_vars::initial_make_configuration(Some(target));
    globals.retain(|name, value| {
        if name.ends_with("_TOOLCHAINSUPPORT") {
            return true;
        }
        // AROS_TOOLCHAIN retains its CMake placeholder in standalone builds.
        name != "AROS_TOOLCHAIN"
            && aros_common::native_build_contract::NATIVE_RESERVED_MAKE_VARIABLES
                .contains(&name.as_str())
            && !value.is_empty()
    });
    if crate::capability::profile::LlvmAbi::selected(target).is_some() {
        for (name, value) in aros_common::target::sdk_toolchain_prefixes() {
            globals.entry(name.clone()).or_insert_with(|| value.clone());
        }
    }
    // Never sanitize a configured value into a different dependency.
    globals.retain(|_, value| crate::parser::sanitize_ident(value) == *value);
    std::borrow::Cow::Owned(globals)
}

pub(super) fn collect_meta_rules_and_apply_llvm(
    content: &str,
    rel_dir: &Path,
    target: Option<&TargetContext>,
    targets: &mut [TargetDefinition],
    meta_rules: &mut Vec<MetaTargetRule>,
    skipped_meta_rules: &mut Vec<String>,
    make_meta_providers: &mut Vec<String>,
) -> Vec<Diagnostic> {
    let mut unresolved_rules = Vec::new();
    let selected = target.map_or_else(std::borrow::Cow::default, meta_globals);
    let globals = selected.as_ref();
    // A dependency word that is exactly one policy global with an empty value
    // expands to nothing, as in MetaMake's word list.
    let empty_global = |raw: &str| {
        raw.strip_prefix("$(")
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|name| globals.get(name).is_some_and(String::is_empty))
    };
    let mm_content = join_mm_continuations(content);
    for cap in META_RULE_RE.captures_iter(&mm_content) {
        let raw_meta = &cap[1];
        let Some(meta_name) = crate::parser::render_meta_token_with(raw_meta, globals) else {
            skipped_meta_rules.push(format!(
                "{}: #MM target {raw_meta} contains an unmapped Make variable",
                rel_dir.display()
            ));
            continue;
        };
        let deps_str = &cap[2];
        let dep_words = deps_str
            .split_whitespace()
            .filter(|raw| !empty_global(raw))
            .collect::<Vec<_>>();
        let mut deps = Vec::new();
        for raw_dep in dep_words.iter().copied() {
            match crate::parser::render_meta_token_with(raw_dep, globals) {
                Some(dep) => deps.push(dep),
                None => skipped_meta_rules.push(format!(
                    "{}: #MM {raw_meta} dependency {raw_dep} contains an unmapped Make variable",
                    rel_dir.display()
                )),
            }
        }

        if deps.len() != dep_words.len() {
            unresolved_rules.push(super::source_meta_provider_diagnostic(
                &rel_dir.join("mmakefile.src"),
                &meta_name,
                format!("MetaMake provider {meta_name} has unresolved prerequisites; a concrete endpoint cannot discard source dependencies"),
            ));
        }

        let virtual_target = cap[0].starts_with("#MM-");
        if !virtual_target {
            make_meta_providers.push(meta_name.clone());
        }
        if (virtual_target || !deps.is_empty()) && deps.len() == dep_words.len() {
            meta_rules.push(MetaTargetRule {
                name: meta_name,
                dependencies: deps,
            });
        }
    }

    // A program whose `mmake=` name other makefiles declare as well was given
    // its own target id by the declaration parser. MetaMake lets several
    // makefiles provide one target, so the shared name keeps building every
    // such program, and the program inherits the rules written for the name.
    if let Some(context) = target {
        for original in &context.shared_program_mmake_names {
            let derived = crate::parser::shared_program_id(original, rel_dir);
            if &derived == original
                || !targets
                    .iter()
                    .any(|declaration| declaration.mmake_name == derived)
            {
                continue;
            }
            let inherited: Vec<_> = meta_rules
                .iter()
                .filter(|rule| &rule.name == original)
                .map(|rule| rule.dependencies.clone())
                .collect();
            for dependencies in inherited {
                meta_rules.push(MetaTargetRule {
                    name: derived.clone(),
                    dependencies,
                });
            }
            meta_rules.push(MetaTargetRule {
                name: original.clone(),
                dependencies: vec![derived.clone()],
            });
            if make_meta_providers.contains(original) {
                make_meta_providers.push(derived);
            }
        }
    }

    // A bare #MM marker names the ordinary Make target on the next line.
    // MetaMake treats that provider as nonvirtual even when its prerequisites
    // are empty. Record its existence without inventing an executable recipe.
    let mut marker = false;
    for line in mm_content.lines() {
        if marker {
            if let Some((name, _)) = line.split_once(':') {
                if let Some(name) = name.split_whitespace().next().and_then(render_meta_token) {
                    make_meta_providers.push(name);
                }
            }
        }
        if let Some(name) = line.trim().strip_prefix("#MM ") {
            // A named no-colon marker is also a nonvirtual Make provider.
            // The closed aggregate scanner verifies its unique source-local
            // ordinary rule; only the bare marker requires the next line.
            if !name.contains(':') {
                if let Some(name) = render_meta_token(name.trim()) {
                    make_meta_providers.push(name);
                }
            }
        }
        marker = line.trim() == "#MM";
    }

    graphics::apply_llvm_links(rel_dir, target, targets);

    unresolved_rules
}

pub(super) fn filter_generated_file_templates(
    generated_files: &mut Vec<String>,
    python_outputs: &[crate::ast::PythonOutputsDecl],
) {
    // A pattern recipe is a template, not a literal missing output. When a
    // closed Python-output capability instantiates concrete products matching
    // that template (V3D's version wrappers are the current case), keep the
    // template out of the residual generated-file report.
    let capability_outputs = python_outputs
        .iter()
        .flat_map(|declaration| {
            declaration.jobs.iter().map(|job| {
                format!(
                    "{}/{}",
                    declaration.build_root.trim_end_matches('/'),
                    job.output.trim_start_matches('/')
                )
                .replace("${AROS_BUILD_DIR}", "${CMAKE_BINARY_DIR}")
            })
        })
        .collect::<Vec<_>>();
    generated_files.retain(|report| {
        let Some((target, _)) = report.split_once(" <- ") else {
            return true;
        };
        let target = target.replace("${AROS_BUILD_DIR}", "${CMAKE_BINARY_DIR}");
        let Some((prefix, suffix)) = target.split_once('%') else {
            return true;
        };
        !capability_outputs.iter().any(|output| {
            output
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(suffix))
                .is_some()
        })
    });
}

/// Programs installed in the Developer SDK's `bin` directory, from parsed
/// targets and source-inventory targets alike.
pub(super) fn sdk_program_outputs(
    dirs: &crate::dirs::DirVars,
    targets: &[crate::ast::TargetDefinition],
    inventory: &[crate::ast::InventoryTargetIdentity],
) -> Vec<crate::graph::SdkProgramOutput> {
    use crate::ast::ModuleType;
    let Some(bin) = dirs.expand("$(AROS_DEVELOPER)/bin") else {
        return Vec::new();
    };
    let parsed = targets.iter().map(|target| {
        let module = (&target.module_type, &target.target_dir, &target.mmake_name);
        (module, &target.target_name, &target.dir_path)
    });
    let listed = inventory.iter().map(|target| {
        let module = (&target.module_type, &target.target_dir, &target.mmake_name);
        (module, &target.target_name, &target.dir_path)
    });
    let mut outputs: Vec<_> = parsed
        .chain(listed)
        .filter(|((module_type, target_dir, _), _, _)| {
            **module_type == ModuleType::Program && target_dir.as_ref() == Some(&bin)
        })
        .map(
            |((_, _, owner), name, directory)| crate::graph::SdkProgramOutput {
                owner: owner.clone(),
                output: format!("${{AROS_DEVELOPER_BIN_DIR}}/{name}"),
                directory: directory.clone(),
            },
        )
        .collect();
    outputs.sort_by(|a, b| (&a.owner, &a.output).cmp(&(&b.owner, &b.output)));
    outputs.dedup();
    outputs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unresolved_meta_prerequisite_retains_only_source_proven_selector_owner() {
        let mut rules = Vec::new();
        let mut skipped = Vec::new();
        let mut providers = Vec::new();
        let failures = collect_meta_rules_and_apply_llvm(
            "#MM- workbench-linux-$(CPU) : known $(UNKNOWN_DEPENDENCY)\n",
            Path::new("arch/all-linux"),
            None,
            &mut [],
            &mut rules,
            &mut skipped,
            &mut providers,
        );
        assert!(rules.is_empty(), "a partial edge list is not a provider");
        assert!(providers.is_empty());
        assert_eq!(failures.len(), 1);
        assert_eq!(
            failures[0].context.as_ref().unwrap().target.as_deref(),
            Some("workbench-linux-${AROS_TARGET_CPU}")
        );
        assert!(failures[0].message.contains("unresolved prerequisites"));
        assert!(!skipped.is_empty());
    }

    #[test]
    fn standalone_meta_selectors_distinguish_empty_missing_and_disabled() {
        let project = |ctx: &TargetContext| {
            let mut rules = Vec::new();
            let errors = collect_meta_rules_and_apply_llvm(
                "#MM- root : api-$(OPT_MESAGL) driver-$(EXAMPLE_TOOLCHAINSUPPORT)$(CPU) optional-$(TARGET_RUST)\n",
                Path::new("fixture"), Some(ctx), &mut [], &mut rules, &mut Vec::new(), &mut Vec::new(),
            );
            if errors.is_empty() {
                assert_eq!(rules.len(), 1);
                Some(rules.remove(0).dependencies)
            } else {
                assert!(rules.is_empty());
                None
            }
        };
        let mut ctx = TargetContext {
            mesa_version: Some("26.3.0".into()),
            target_rust: Some("yes".into()),
            ..TargetContext::default()
        };
        assert_eq!(project(&ctx), None);
        let key = "EXAMPLE_TOOLCHAINSUPPORT".to_owned();
        ctx.make_variables.insert(key.clone(), String::new());
        assert_eq!(
            project(&ctx).unwrap(),
            ["api-26.3.0", "driver-${AROS_TARGET_CPU}", "optional-yes"]
        );
        ctx.make_variables.insert(key.clone(), "no".into());
        ctx.target_rust = Some("no".into());
        assert_eq!(
            project(&ctx).unwrap(),
            ["api-26.3.0", "driver-no${AROS_TARGET_CPU}", "optional-no"]
        );
        ctx.make_variables.insert(key.clone(), "bad;name".into());
        assert_eq!(project(&ctx), None);
        ctx.make_variables.insert(key, String::new());
        ctx.native_metamake_globals
            .insert("OTHER".into(), "x".into());
        assert_eq!(project(&ctx), None);
        ctx.native_metamake_globals.clear();
        ctx.make_variables
            .insert("TARGET_RUST".into(), "yes".into());
        for v in [None, Some(String::new()), Some("yes other".into())] {
            ctx.target_rust = v;
            assert_eq!(project(&ctx), None);
        }
    }

    #[test]
    fn native_policy_globals_resolve_meta_names_and_empty_words() {
        let source = "#MM- linklibs-x-includes : sdk-includes-$(AROS_TOOLCHAIN_RELEASE) $(CROSSTOOLS_PORTS_INCLUDES) $(UNBOUND)\n#MM- linklibs-y : sdk-includes-$(AROS_TOOLCHAIN_RELEASE) $(CROSSTOOLS_PORTS_INCLUDES)\n";
        let context = TargetContext {
            native_metamake_globals: [
                ("AROS_TOOLCHAIN_RELEASE".to_owned(), "0".to_owned()),
                ("CROSSTOOLS_PORTS_INCLUDES".to_owned(), String::new()),
            ]
            .into(),
            ..TargetContext::default()
        };
        let mut rules = Vec::new();
        let mut skipped = Vec::new();
        let mut providers = Vec::new();
        let failures = collect_meta_rules_and_apply_llvm(
            source,
            Path::new("compiler/x"),
            Some(&context),
            &mut [],
            &mut rules,
            &mut skipped,
            &mut providers,
        );
        // A variable the policy does not bind stays unresolved.
        assert_eq!(failures.len(), 1);
        assert_eq!(
            failures[0].context.as_ref().unwrap().target.as_deref(),
            Some("linklibs-x-includes")
        );
        // The empty global contributes no word; the bound one its value.
        assert_eq!(
            rules
                .iter()
                .find(|rule| rule.name == "linklibs-y")
                .map(|rule| rule.dependencies.clone()),
            Some(vec!["sdk-includes-0".to_owned()])
        );

        // Without a native policy nothing changes: both rules are unresolved.
        let mut rules = Vec::new();
        let failures = collect_meta_rules_and_apply_llvm(
            source,
            Path::new("compiler/x"),
            None,
            &mut [],
            &mut rules,
            &mut Vec::new(),
            &mut Vec::new(),
        );
        assert_eq!(failures.len(), 2);
        assert!(rules.is_empty());
    }
}
