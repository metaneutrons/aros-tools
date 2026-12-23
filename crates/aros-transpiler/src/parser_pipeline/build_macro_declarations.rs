//! Remaining build-macro declarations (`%build_progs`, `%build_linklib`, `%build_module_simple`, ...).

use super::declaration_context::{host_compiler_options, DeclarationInputs, DeclarationOutputs};
use super::{
    all_sources_are_fetch_owned, capability_diagnostic_with_owner, declaration_global_link_options,
    evaluate_make_expr, evaluate_name, evaluate_output_directory, exact_mmake_target,
    expand_file_list, macro_arg, merge_named_link_flags, record_partial_source_lists,
    resolve_generated_linklib_sources, resolve_module_suffix, resolve_module_target_dir,
    resolve_no_argument, resolve_yes_argument, safe_build_tree_output_directory, sanitize_ident,
    wildcard_c_sources, MakeExprContext, ModuleType, TargetDefinition,
};
use crate::ast::ModuleMacroForm;
use crate::capability::graphics;
use crate::collector::port_inventory::{rejected_inventory, RejectedInventory};

pub(super) fn collect_build_macros(inputs: DeclarationInputs<'_>, outputs: DeclarationOutputs<'_>) {
    let DeclarationInputs {
        root,
        dirs,
        target,
        rel_dir,
        relative_path,
        parent_dir,
        joined,
        scope,
        flags,
        invocations,
        fetches,
        opts_arch_includes,
        opts_include_dirs,
        capture_kobj_inputs,
        ..
    } = inputs;
    let DeclarationOutputs {
        flag_report,
        targets,
        capability_errors,
        skipped_programs,
        unresolved_output_paths,
        partial_source_lists,
        source_inventory_patterns,
        source_inventory_needs,
        source_inventory_targets,
        ..
    } = outputs;
    // 2b. The remaining build macros.
    //
    // All four share the compile model and differ only in what they link:
    // %build_prog one executable, %build_progs one per file, %build_linklib a
    // static library, %build_module_simple a module without the genmodule
    // chain. Only the link kind and the name argument change here.
    for inv in invocations {
        let (module_type, name_arg) = match inv.name.as_str() {
            "build_progs" => (ModuleType::ProgramGroup, None),
            "build_linklib" => (ModuleType::LinkLib, Some("libname")),
            "build_module_simple" => (ModuleType::SimpleModule, Some("modname")),
            _ => continue,
        };

        let Some(mmake_raw) = macro_arg(&inv.args, "mmake") else {
            continue;
        };
        let host_compiler = module_type == ModuleType::LinkLib
            && macro_arg(&inv.args, "compiler").as_deref() == Some("host");
        let vars = scope.snapshot(inv.line);
        let expression_context = MakeExprContext::new(scope, dirs, inv.line, root, rel_dir);
        let isa_link_options = declaration_global_link_options(
            "TARGET_ISA_LDFLAGS",
            scope,
            dirs,
            root,
            rel_dir,
            inv.line,
        );
        let driver_link_options =
            declaration_global_link_options("USER_LDFLAGS", scope, dirs, root, rel_dir, inv.line);
        let mut declaration_includes = inputs.includes_at(inv.line);
        let mmake_name = sanitize_ident(&mmake_raw);
        let mmake_owner = exact_mmake_target(&mmake_raw);
        let plan = match graphics::archive_plan(
            root,
            dirs,
            rel_dir,
            &mmake_name,
            target,
            &format!("%{} mmake={mmake_raw}", inv.name),
        ) {
            Ok(plan) => plan,
            Err(error) => {
                capability_errors.push(capability_diagnostic_with_owner(
                    relative_path,
                    Some(inv.line + 1),
                    mmake_owner.as_deref(),
                    error.diagnostic,
                ));
                if let Some(skipped) = error.skipped {
                    skipped_programs.push(format!(
                        "{}:{}: {skipped}",
                        rel_dir.display(),
                        inv.line + 1
                    ));
                }
                continue;
            }
        };
        let inherited = inputs
            .imported_paths
            .filter(|_| inv.name == "build_linklib" && plan.compile.is_none())
            .and_then(|paths| {
                paths.archive_compiler_scope(flags.scope(), inv.line, &declaration_includes.dirs)
            });
        let has_archive_compile_contract = plan.compile.is_some() || inherited.is_some();
        let mut declaration_flags =
            flags.at(inv, rel_dir, flag_report, inputs.imported_paths, inherited);
        if host_compiler {
            match host_compiler_options(&inv.args, scope, dirs, root, rel_dir, inv.line) {
                Ok(options) => declaration_flags.compile_options.extend(options),
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        }
        if let Some(contract) = plan.compile {
            contract.apply(&mut declaration_flags, &mut declaration_includes);
        } else if inherited.is_some() {
            declaration_includes.dirs.splice(
                0..0,
                [
                    "${AROS_SDK_INCLUDE_DIR}/aros/posixc".to_owned(),
                    "${AROS_SDK_INCLUDE_DIR}/aros/stdc".to_owned(),
                ],
            );
        }
        if matches!(module_type, ModuleType::LinkLib) {
            optimize_kernel_archive(&mut declaration_flags);
        }
        if has_archive_compile_contract {
            flag_report.check_archive(&declaration_flags, flags.scope(), inputs.imported_paths);
        }
        // %build_progs has no name of its own: each source file names its own
        // executable, so the mmake id carries the group.
        let target_name = match name_arg {
            None => mmake_name.clone(),
            Some(key) => {
                let Some(raw) = macro_arg(&inv.args, key) else {
                    skipped_programs.push(format!(
                        "{}: %{} mmake={mmake_raw} has no {key}",
                        rel_dir.display(),
                        inv.name
                    ));
                    continue;
                };
                match evaluate_name(&raw, &expression_context) {
                    Ok(name) => name,
                    Err(reason) => {
                        skipped_programs.push(format!(
                            "{}:{}: %{} mmake={mmake_raw} {key}={raw} is unresolved: {reason}",
                            rel_dir.display(),
                            inv.line + 1,
                            inv.name
                        ));
                        continue;
                    }
                }
            }
        };
        if matches!(module_type, ModuleType::SimpleModule) {
            // config/make.tmpl appends `<modname>_LDFLAGS` only to this bare
            // module's link. Preserve that scope instead of forcing a
            // file-global USER_LDFLAGS change onto neighbouring modules.
            merge_named_link_flags(
                rel_dir,
                &mut declaration_flags,
                scope,
                inv.line,
                &format!("{target_name}_LDFLAGS"),
            );
        }

        let resolved_generated_files = if module_type == ModuleType::LinkLib {
            match macro_arg(&inv.args, "files") {
                Some(files) => {
                    match resolve_generated_linklib_sources(&files, joined, rel_dir, |name| {
                        expression_context.safe_local_raw(name)
                    }) {
                        Ok(Some(generated)) => Some(generated.sources),
                        Ok(None) => None,
                        Err(reason) => {
                            skipped_programs.push(format!(
                                "{}:{}: %{} mmake={mmake_raw} {reason}",
                                rel_dir.display(),
                                inv.line + 1,
                                inv.name
                            ));
                            continue;
                        }
                    }
                }
                None => None,
            }
        } else {
            None
        };
        let planned_sources = plan.sources.is_some();
        let mut sources = if let Some(sources) = plan.sources {
            sources
        } else {
            match inputs.evaluate_sources(
                &inv.args,
                inv.line,
                &vars,
                &expression_context,
                resolved_generated_files.as_deref(),
            ) {
                Ok(sources) => sources,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        };
        let compiled_members = match super::linklib_compiled_objects::complete_members(
            &mut sources,
            inv,
            planned_sources,
            invocations,
            target,
            &expression_context,
            (root, rel_dir),
        ) {
            Ok(members) => members,
            Err(reason) => {
                skipped_programs.push(format!(
                    "{}:{}: %build_linklib mmake={mmake_raw} {reason}",
                    rel_dir.display(),
                    inv.line + 1
                ));
                continue;
            }
        };
        let rejected = inputs
            .imported_paths
            .filter(|_| inv.name == "build_linklib" && !sources.diagnostics.is_empty())
            .and_then(|paths| rejected_inventory(paths, inv, dirs, root, rel_dir));
        if let Some(RejectedInventory::Cold(ref input)) = rejected {
            sources = crate::sources::EvaluatedSources {
                declared: true,
                diagnostics: sources.diagnostics,
                deferred_wildcards: vec![input.clone()],
                ..Default::default()
            };
        }
        record_partial_source_lists(
            partial_source_lists,
            source_inventory_patterns,
            source_inventory_needs,
            &sources,
            relative_path,
            inv,
            &mmake_raw,
        );
        if matches!(rejected, Some(RejectedInventory::Incomplete)) {
            skipped_programs.push(format!(
                "{}:{}: %build_linklib mmake={mmake_raw} incomplete generated source inventory",
                rel_dir.display(),
                inv.line + 1
            ));
            continue;
        }
        // An audited inventory does not grant compile authority. Preserve
        // source diagnostics and provider checks even outside the product.
        if graphics::admission::excludes_directory(rel_dir, target) {
            continue;
        }
        let source_inventory_only = sources.is_empty() && !sources.deferred_wildcards.is_empty();
        if sources.is_empty() && !plan.allow_empty && !source_inventory_only {
            if sources.declared {
                skipped_programs.push(format!(
                    "{}: %{} mmake={mmake_raw} has an unresolved file list",
                    rel_dir.display(),
                    inv.name
                ));
                continue;
            }
            // %build_module_simple defaults files to every *.c in the
            // directory. The others have no default, and %build_progs even
            // declares files=/A, so a declaration without sources is
            // malformed.
            if matches!(module_type, ModuleType::SimpleModule) {
                sources.c = wildcard_c_sources(parent_dir);
            }
            if sources.is_empty() {
                skipped_programs.push(format!(
                    "{}: %{} mmake={mmake_raw} declares no sources",
                    rel_dir.display(),
                    inv.name
                ));
                continue;
            }
        }

        let use_libs =
            macro_arg(&inv.args, "uselibs").map_or_else(Vec::new, |l| expand_file_list(&l, &vars));
        let is_simple_module = matches!(module_type, ModuleType::SimpleModule);
        let always_cxx_link = if is_simple_module {
            match resolve_yes_argument(&inv.args, "alwayscxxlink", scope, dirs, inv.line) {
                Ok(value) => value,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        } else {
            false
        };
        let declared_mod_type = if is_simple_module {
            macro_arg(&inv.args, "modtype")
        } else {
            None
        };
        let is_program_group = matches!(module_type, ModuleType::ProgramGroup);
        let no_startup = if is_program_group {
            match resolve_no_argument(&inv.args, "usestartup", scope, dirs, inv.line) {
                Ok(value) => value,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        } else {
            false
        };
        let detach = if is_program_group {
            match resolve_yes_argument(&inv.args, "detach", scope, dirs, inv.line) {
                Ok(value) => value,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        } else {
            false
        };
        let target_dir = if is_simple_module {
            match resolve_module_target_dir(
                &inv.args,
                scope,
                dirs,
                inv.line,
                declared_mod_type.as_deref().unwrap_or_default(),
                false,
                false,
            ) {
                Ok(value) => value,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        } else if is_program_group {
            match evaluate_output_directory(&inv.args, &expression_context) {
                Ok(directory) => directory,
                Err(reason) => {
                    unresolved_output_paths.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    None
                }
            }
        } else {
            None
        };
        let mod_suffix = if is_simple_module {
            match resolve_module_suffix(
                &inv.args,
                scope,
                dirs,
                inv.line,
                declared_mod_type.as_deref().unwrap_or_default(),
            ) {
                Ok(value) => value,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        } else {
            None
        };
        // The 32-bit flavour is told apart by where it writes, not by its
        // name: libdir=$(GENDIR)/lib32 and objdir=.../32bit.
        let variant_32bit = ["libdir", "objdir"].iter().any(|k| {
            macro_arg(&inv.args, k).is_some_and(|v| v.contains("lib32") || v.contains("32bit"))
        });
        let canonical_linklib_eligible = matches!(module_type, ModuleType::LinkLib)
            && macro_arg(&inv.args, "libdir").is_none()
            && macro_arg(&inv.args, "compiler").is_none_or(|value| value == "target")
            && !variant_32bit;
        // Members compiled by the recipe itself (objs=) do not decide
        // whether the declared library is the fetched port's.
        // complete_members appended them last.
        let declared_len = sources.c.len().saturating_sub(compiled_members.len());
        let compiled_tail = if sources.c[declared_len..] == compiled_members[..] {
            sources.c.split_off(declared_len)
        } else {
            Vec::new()
        };
        let declared_fetch_owned = all_sources_are_fetch_owned(&sources, fetches);
        sources.c.extend(compiled_tail);
        let canonical_linklib_output = canonical_linklib_eligible && declared_fetch_owned;
        let linklib_output_dir = if host_compiler {
            // Host linklibs share the native tool prefix managed by CMake.
            // Their `libdir=$(CROSSTOOLSDIR)/lib` is represented by that
            // builder and must not be interpreted as a target SDK output.
            None
        } else {
            plan.private_dir.map(str::to_owned).or_else(|| {
                if !matches!(module_type, ModuleType::LinkLib) {
                    return None;
                }
                match linklib_directory(&inv.args, &expression_context) {
                    Ok(directory) => directory,
                    Err(reason) => {
                        unresolved_output_paths.push(format!(
                            "{}:{}: %{} mmake={mmake_raw} {reason}",
                            rel_dir.display(),
                            inv.line + 1,
                            inv.name
                        ));
                        None
                    }
                }
            })
        };

        let kobj_scoped_inputs = is_simple_module
            .then(|| capture_kobj_inputs(inv, &target_name))
            .flatten();
        let mut parsed_target = TargetDefinition {
            mmake_name,
            target_name,
            module_type,
            host_compiler,
            host_link_libs: Vec::new(),
            host_link_options: Vec::new(),
            module_macro: is_simple_module.then_some(ModuleMacroForm::Simple),
            kobj_scoped_inputs,
            genmodule_only: false,
            genmodule_abi: false,
            empty_archive: plan.allow_empty,
            source_files: sources.c,
            cxx_source_files: sources.cxx,
            always_cxx_link,
            no_startup,
            resident_entry: false,
            version_extra: None,
            detach,
            objc_source_files: sources.objc,
            asm_source_files: sources.asm,
            use_libs,
            dependencies: Vec::new(),
            dir_path: rel_dir.clone(),
            target_dir,
            link_libs: Vec::new(),
            variant_32bit,
            declared_mod_type,
            mod_suffix,
            linklib_name: None,
            config_file: None,
            config_override_file: None,
            module_include_dir: None,
            genmodule_linklibs: None,
            config_relative_libraries: Vec::new(),
            canonical_linklib_output,
            canonical_linklib_eligible,
            has_archive_compile_contract,
            linklib_output_dir,
            compiler_flags: Vec::new(),
            include_dirs: {
                let mut d = declaration_includes.dirs.clone();
                d.extend(opts_include_dirs.iter().cloned());
                d
            },
            arch_modules: declaration_includes.arch_modules.clone(),
            arch_includes: opts_arch_includes.clone(),
            defines: declaration_flags.defines,
            undefines: declaration_flags.undefines,
            compile_options: declaration_flags.compile_options,
            link_options: declaration_flags.link_options,
            spec_switches: declaration_flags.spec_switches.clone(),
            driver_link_options,
            isa_link_options,
            arch_sources: Vec::new(),
            arch_defines: declaration_flags.arch_defines,
            arch_compile_options: declaration_flags.arch_compile_options,
            arch_source_options: Vec::new(),
            selection_headers_only: false,
        };
        flag_report.bind_cxx_runtime(&mut parsed_target, flags.scope(), dirs);
        if source_inventory_only {
            source_inventory_targets.push((&parsed_target).into());
        } else {
            targets.push(parsed_target);
        }
    }
}

/// Archives of ported Linux code define `__KERNEL__`. That code is only
/// supported optimized: `BUILD_BUG_ON` needs constant folding. MetaMake always
/// passes its `-O2`, so keep it where the CMake configuration does not optimize.
fn optimize_kernel_archive(flags: &mut crate::flags::FlagSet) {
    let kernel = flags
        .defines
        .iter()
        .any(|define| define == "__KERNEL__" || define.starts_with("__KERNEL__="));
    if kernel
        && !flags
            .compile_options
            .iter()
            .any(|option| option.starts_with("-O"))
    {
        flags
            .compile_options
            .insert(0, "$<$<OR:$<CONFIG:>,$<CONFIG:Debug>>:-O2>".to_owned());
    }
}

fn linklib_directory(args: &str, context: &MakeExprContext<'_>) -> Result<Option<String>, String> {
    let Some(raw) = macro_arg(args, "libdir") else {
        return Ok(None);
    };
    let directory = evaluate_make_expr(&raw, context)
        .map_err(|reason| format!("libdir={raw} is unresolved: {reason}"))?;
    if !safe_build_tree_output_directory(&directory) {
        return Err(format!(
            "libdir={raw} resolves outside the build tree ({directory})"
        ));
    }
    Ok(Some(directory))
}
