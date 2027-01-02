//! `%build_module` family declarations.

use super::declaration_context::{DeclarationInputs, DeclarationOutputs};
use super::{
    EvaluatedSources, GenmoduleConfigFacts, GenmoduleLinklibs, MakeExprContext, ModuleType, Path,
    TargetDefinition, capability_diagnostic_with_owner, declaration_global_link_options,
    evaluate_linklib_list, evaluate_make_expr, evaluate_name, exact_mmake_target, expand_file_list,
    implicit_module_meta_rules, is_explicit_genmodule_only, macro_arg, map_linklib_object_sources,
    read_genmodule_linklib_config, read_genmodule_linklib_config_files,
    record_partial_source_lists, render_meta_token, resolve_module_suffix,
    resolve_module_target_dir, resolve_no_argument, resolve_yes_argument,
    safe_build_tree_output_directory, sanitize_ident, wildcard_c_sources,
};
use crate::ast::{ModuleMacroForm, PrivateSdk};
use crate::graph::{explicit_client_builder, supports_genmodule_client_archives};
use crate::module_paths::implicit_module_header_meta_rules;

#[expect(
    clippy::too_many_lines,
    reason = "the declaration pass is one ordered scope transaction lifted unchanged out of the pipeline function; the file-size gate bounds it"
)]
pub(super) fn collect_modules(inputs: DeclarationInputs<'_>, outputs: DeclarationOutputs<'_>) {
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
        re_libs,
        opts_arch_includes,
        opts_include_dirs,
        capture_kobj_inputs,
        ..
    } = inputs;
    let DeclarationOutputs {
        flag_report,
        meta_rules,
        targets,
        capability_errors,
        skipped_programs,
        skipped_client_archives,
        unresolved_output_paths,
        partial_source_lists,
        source_inventory_patterns,
        source_inventory_needs,
        source_inventory_targets,
        ..
    } = outputs;
    // 1. Extract module definitions
    for inv in invocations.iter().filter(|i| {
        matches!(
            i.name.as_str(),
            "build_module" | "build_module_abi" | "build_module_library"
        )
    }) {
        // The three spellings wrap the same %build_module_core, but the ABI
        // form deliberately has no runtime compilation (make.tmpl:2828).
        let Some(mmake_raw) = macro_arg(&inv.args, "mmake") else {
            continue;
        };
        let Some(mod_raw) = macro_arg(&inv.args, "modname") else {
            continue;
        };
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
        let (declaration_includes, owner_scope) = inputs.owner_scope_at(inv.line, rel_dir);
        let declaration_flags = flags.at(
            inv,
            rel_dir,
            flag_report,
            inputs.imported_paths,
            owner_scope,
        );
        let mmake_name = sanitize_ident(&mmake_raw);
        let mmake_owner = exact_mmake_target(&mmake_raw);
        let runtime = if inv.name == "build_module_abi" || target.is_none() {
            Ok(())
        } else {
            verify_local_runtime_inputs(parent_dir, &inv.args, joined, inputs.states)
        };
        flag_report.check_projection(&declaration_flags);
        let headers_projection = if let Err(reason) = runtime {
            capability_errors.push(capability_diagnostic_with_owner(
                relative_path,
                Some(inv.line + 1),
                mmake_owner.as_deref(),
                format!(
                    "%{} mmake={mmake_raw} cannot provide runtime products: {reason}",
                    inv.name
                ),
            ));
            skipped_programs.push(format!(
                "{}:{}: %{} mmake={mmake_raw} runtime skipped: {reason}",
                rel_dir.display(),
                inv.line + 1,
                inv.name
            ));
            if inv.name != "build_module" {
                continue;
            }
            true
        } else {
            false
        };
        let mod_name = if mod_raw.contains('$') {
            match evaluate_name(&mod_raw, &expression_context) {
                Ok(name) => name,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} modname={mod_raw} is unresolved: {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            }
        } else {
            sanitize_ident(&mod_raw)
        };
        let mod_type_owned = macro_arg(&inv.args, "modtype").unwrap_or_default();
        let mod_type_str = mod_type_owned.as_str();
        let rest = inv.args.as_str();
        let is_abi = inv.name == "build_module_abi";

        let module_type = if headers_projection {
            ModuleType::ModuleHeaders
        } else if is_abi {
            ModuleType::Abi
        } else {
            match mod_type_str {
                "library" => ModuleType::Library,
                "device" => ModuleType::Device,
                "resource" => ModuleType::Resource,
                "hidd" => ModuleType::Hidd,
                "datatype" => ModuleType::Datatype,
                "gadget" => ModuleType::Gadget,
                "mcc" => ModuleType::Mcc,
                _ => ModuleType::Custom,
            }
        };
        let genmodule_only =
            !headers_projection && is_explicit_genmodule_only(&inv.name, rest, mod_type_str);
        let linklib_name = match macro_arg(rest, "linklibname") {
            Some(raw) if !raw.is_empty() => match evaluate_name(&raw, &expression_context) {
                Ok(name) => Some(name),
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} linklibname={raw} is unresolved: {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            },
            _ => None,
        };

        // Make expands an unset optional variable to empty. Keep opaque
        // assignments, cycles and incomplete composite values diagnostic.
        let version_extra = match macro_arg(rest, "version")
            .filter(|raw| {
                let Some(name) = raw.strip_prefix("$(").and_then(|v| v.strip_suffix(')')) else {
                    return true;
                };
                !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    || scope.path_is_conditional_at(name, inv.line)
                    || scope.raw_at(name, inv.line).is_some()
                    || dirs.expand_with(raw, &|_| None).is_ok()
            })
            .map(|raw| dirs.expand_with(&raw, &|name| scope.raw_at(name, inv.line)))
            .transpose()
        {
            Ok(value) => value.filter(|v| !v.is_empty()),
            Err(missing) => {
                skipped_programs.push(format!(
                    "{}:{}: %{} mmake={mmake_raw} unresolved version= {}",
                    rel_dir.display(),
                    inv.line + 1,
                    inv.name,
                    missing.join(", ")
                ));
                continue;
            }
        };
        let arch_specific = match resolve_yes_argument(rest, "archspecific", scope, dirs, inv.line)
        {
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
        };
        // build_module_core defaults nostartup to yes. Handlers supply
        // their own entry even with that default (config/make.tmpl).
        let resident_entry = !headers_projection
            && !is_abi
            && mod_type_str != "handler"
            && match resolve_no_argument(rest, "nostartup", scope, dirs, inv.line) {
                Ok(disabled) => !disabled,
                Err(reason) => {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                }
            };
        let always_cxx_link =
            match resolve_yes_argument(rest, "alwayscxxlink", scope, dirs, inv.line) {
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
            };
        let target_dir = match resolve_module_target_dir(
            rest,
            scope,
            dirs,
            inv.line,
            mod_type_str,
            true,
            arch_specific,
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
        };
        let mod_suffix = match resolve_module_suffix(rest, scope, dirs, inv.line, mod_type_str) {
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
        };
        // An ABI skeleton has no implementation sources, and the one explicit
        // genmodule-only library is implemented entirely by generated start/end
        // files. Every other empty result keeps the existing strict source-list
        // handling: unresolved lists may never turn into generated-only modules.
        let (sources, source_inventory_only) = if is_abi || genmodule_only || headers_projection {
            (EvaluatedSources::default(), false)
        } else {
            let mut sources =
                match inputs.evaluate_sources(rest, inv.line, &vars, &expression_context, None) {
                    Ok(sources) => sources,
                    Err(reason) => {
                        skipped_programs.push(format!(
                            "{}:{}: %{} mmake={mmake_raw} modname={mod_raw} {reason}",
                            rel_dir.display(),
                            inv.line + 1,
                            inv.name
                        ));
                        continue;
                    }
                };
            record_partial_source_lists(
                partial_source_lists,
                source_inventory_patterns,
                source_inventory_needs,
                &sources,
                relative_path,
                inv,
                &mmake_raw,
            );
            let source_inventory_only =
                sources.is_empty() && !sources.deferred_wildcards.is_empty();
            if sources.is_empty() && !source_inventory_only {
                if sources.declared {
                    skipped_programs.push(format!(
                        "{}: %{} mmake={mmake_raw} modname={mod_raw} has an unresolved file list",
                        rel_dir.display(),
                        inv.name
                    ));
                    continue;
                }
                sources.c = wildcard_c_sources(parent_dir);
                if sources.is_empty() {
                    skipped_programs.push(format!(
                        "{}: %{} mmake={mmake_raw} modname={mod_raw} declares no sources",
                        rel_dir.display(),
                        inv.name
                    ));
                    continue;
                }
            }
            (sources, source_inventory_only)
        };

        let use_libs: Vec<String> = re_libs.captures(rest).map_or_else(Vec::new, |lcap| {
            let libs_str = lcap
                .get(1)
                .or_else(|| lcap.get(2))
                .map_or("", |m| m.as_str());
            expand_file_list(libs_str, &vars)
        });
        let declared_mod_type = matches!(
            module_type,
            ModuleType::Abi | ModuleType::Custom | ModuleType::ModuleHeaders
        )
        .then(|| mod_type_owned.clone());

        // `conffile=` names the genmodule config, and 81 of the 83 declarations
        // that state one give a file whose stem is not modname:
        // con_handler.conf for modname=con, VMM_Handler.conf for modname=VMM.
        // Without carrying it, CMake derives `<modname>.conf`, finds nothing and
        // generates no scaffolding at all -- silently, because a module with no
        // config is a legitimate hand-written one.
        let config_arg = macro_arg(&inv.args, "conffile");
        let own_developer = match own_developer_directory(&inv.args, &expression_context) {
            Ok(directory) => directory,
            Err(reason) => {
                skipped_programs.push(format!(
                    "{}:{}: %{} mmake={mmake_raw} {reason}",
                    rel_dir.display(),
                    inv.line + 1,
                    inv.name
                ));
                continue;
            }
        };
        let private_sdk = match macro_arg(&inv.args, "includedir") {
            None => own_developer.as_ref().map(|developer| PrivateSdk {
                include_dir: format!("{developer}/include"),
                fd_dir: format!("{developer}/SDK/fd"),
            }),
            Some(raw) => match evaluate_make_expr(raw.trim_matches('"'), &expression_context) {
                Ok(path) if path == "${AROS_SDK_INCLUDE_DIR}" => None,
                Ok(path)
                    if path.starts_with("${AROS_BUILD_DIR}/gen/")
                        && safe_build_tree_output_directory(&path) =>
                {
                    // make.tmpl puts the description into `includedir/../fd`.
                    let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
                    Some(PrivateSdk {
                        fd_dir: format!("{parent}/fd"),
                        include_dir: path,
                    })
                }
                _ => {
                    skipped_programs.push(format!("{}:{}: %{} mmake={mmake_raw} includedir={raw} lacks a safe generated directory",rel_dir.display(),inv.line+1,inv.name));
                    continue;
                }
            },
        };
        let config_file = config_arg.as_ref().and_then(|raw| {
            let raw = raw.trim().trim_matches('"');
            match evaluate_make_expr(raw, &expression_context) {
                Ok(value) => {
                    let value = value
                        .trim()
                        .trim_matches('"')
                        .trim_start_matches("./")
                        .to_owned();
                    if value.is_empty() || value.contains(char::is_whitespace) {
                        skipped_programs.push(format!(
                            "{}: %{} mmake={mmake_raw} conffile={raw} is not one path",
                            rel_dir.display(),
                            inv.name
                        ));
                        None
                    } else if value.starts_with("${") || value.starts_with('/') {
                        Some(value)
                    } else {
                        // Relative to the declaring directory, as Make reads it.
                        Some(format!(
                            "${{AROS_SOURCE_DIR}}/{}/{value}",
                            rel_dir.display()
                        ))
                    }
                }
                Err(error) => {
                    skipped_programs.push(format!(
                        "{}: %{} mmake={mmake_raw} conffile={raw} cannot be \
                         evaluated: {error}",
                        rel_dir.display(),
                        inv.name
                    ));
                    None
                }
            }
        });
        if headers_projection && config_arg.is_some() && config_file.is_none() {
            continue;
        }
        let config_override_arg = macro_arg(&inv.args, "confoverride").filter(|arg| {
            !arg.trim_matches('"')
                .strip_prefix("$(")
                .and_then(|value| value.strip_suffix(')'))
                .is_some_and(|name| scope.inactive_local_before(name, inv.line))
        });
        let config_override_file = config_override_arg.as_ref().and_then(|raw| {
            let raw = raw.trim().trim_matches('"');
            match evaluate_make_expr(raw, &expression_context) {
                Ok(value) => {
                    let value = value
                        .trim()
                        .trim_matches('"')
                        .trim_start_matches("./")
                        .to_owned();
                    if value.is_empty() || value.contains(char::is_whitespace) {
                        skipped_programs.push(format!(
                            "{}: %{} mmake={mmake_raw} confoverride={raw} is not one path",
                            rel_dir.display(),
                            inv.name
                        ));
                        None
                    } else if value.starts_with("${") || value.starts_with('/') {
                        Some(value)
                    } else {
                        Some(format!(
                            "${{AROS_SOURCE_DIR}}/{}/{value}",
                            rel_dir.display()
                        ))
                    }
                }
                Err(error) => {
                    skipped_programs.push(format!(
                        "{}: %{} mmake={mmake_raw} confoverride={raw} cannot be \
                         evaluated: {error}",
                        rel_dir.display(),
                        inv.name
                    ));
                    None
                }
            }
        });
        // An invalid override must not silently produce a module with the
        // wrong allocated base type or resident priority.
        if config_override_arg.is_some() && config_override_file.is_none() {
            continue;
        }

        // Upstream creates the client archive when `<mod>_LINKLIB` is
        // non-empty, and make.tmpl derives that from the file set, not from
        // `linklibname=`:
        //
        //   config/make.tmpl:2270  _LINKLIB is empty exactly when
        //                          _LINKLIBFILES, _LINKLIBAFILES,
        //                          linklibfiles= and _ARCHNLIBFILES are all
        //                          empty; linklibname= only renames it
        //   tools/genmodule/writemakefile.c:78
        //                          _LINKLIBFILES gets <mod>_getlibbase for
        //                          every LIBRARY, <mod>_autoinit under
        //                          OPTION_AUTOINIT and the stubs under
        //                          OPTION_STUBS
        //   tools/genmodule/config.c:797
        //                          a LIBRARY defaults to OPTION_AUTOINIT,
        //                          every other module type to NOAUTOINIT
        //
        // So every modtype=library module has a client archive, and so does
        // any other module whose config states `options stubs` or
        // `options autoinit` (rom/timer is the one such case in the tree).
        // Keying it on linklibname= left 100 library archives unbuilt, which
        // is what the symbol audit sees as undefined DOSBase, UtilityBase and
        // the rest: the base is defined by AROS_LIBSET in <mod>_autoinit.c
        // (compiler/include/aros/symbolsets.h:118), and that object lives in
        // exactly this archive.
        let source_path = |value: &str| {
            value
                .strip_prefix("${AROS_SOURCE_DIR}/")
                .map(|relative| root.join(relative))
                .or_else(|| {
                    Path::new(value)
                        .is_absolute()
                        .then(|| Path::new(value).to_path_buf())
                })
        };
        let config_path = config_file.as_deref().and_then(source_path);
        let override_path = config_override_file.as_deref().and_then(source_path);
        let config_facts = match config_path.map_or_else(
            || read_genmodule_linklib_config(parent_dir, &mod_name, override_path.as_deref()),
            |config_path| {
                read_genmodule_linklib_config_files(&config_path, override_path.as_deref())
            },
        ) {
            Ok(facts) => facts,
            Err(reason) => {
                capability_errors.push(capability_diagnostic_with_owner(
                    relative_path,
                    Some(inv.line + 1),
                    mmake_owner.as_deref(),
                    reason,
                ));
                continue;
            }
        };
        // Only readable, exact source paths can enter the header projection.
        // Genmodule still validates their complete syntax and exported products;
        // this is not proof that the runtime or a client archive is buildable.
        if headers_projection && config_facts.is_none() {
            continue;
        }
        let config_relative_libraries = config_facts
            .as_ref()
            .map_or_default(|facts| facts.relative_libraries.clone());
        let genmodule_abi = inv.name != "build_module_library" && config_facts.is_some();
        if !supports_genmodule_client_archives(&module_type)
            && module_type != ModuleType::ModuleHeaders
            && let Some(facts) = config_facts.as_ref()
            && facts.forces_client_archive
        {
            skipped_client_archives.push(format!(
                "{}:{}: %{} mmake={mmake_raw} modname={mod_raw} modtype={mod_type_owned}: \
                         config states `options stubs` or `options autoinit`, so upstream builds \
                        lib{mod_name}.a; the generated client sources are unsupported for \
                         this module builder",
                rel_dir.display(),
                inv.line + 1,
                inv.name
            ));
        }
        // A runtime-only declaration cannot request generated client code.
        // Only libraries inherit genmodule's stub and autoinit defaults.
        let client_builder = supports_genmodule_client_archives(&module_type)
            && (!explicit_client_builder(&module_type)
                || (genmodule_abi
                    && (linklib_name.is_some()
                        || config_facts
                            .as_ref()
                            .is_some_and(|facts| facts.forces_client_archive)
                        || ["linklibfiles", "linklibobjs"].iter().any(|key| {
                            macro_arg(rest, key).is_some_and(|value| !value.is_empty())
                        }))));
        // make.tmpl:2562-2580 puts plain libraries in the SDK library
        // directory, but non-library module types in $(GENDIR)/$(CURDIR) by
        // default. A library with modsuffix= is private there as well; an
        // explicit libdir= overrides either default.
        let linklib_output_dir = if client_builder {
            let requested = match macro_arg(rest, "libdir") {
                Some(raw) if !raw.is_empty() => Some(raw),
                _ if module_type != ModuleType::Library => Some("$(GENDIR)/$(CURDIR)".to_owned()),
                _ if mod_suffix.is_some() => Some("$(GENDIR)/$(CURDIR)".to_owned()),
                _ => own_developer
                    .as_ref()
                    .map(|developer| format!("{developer}/lib")),
            };
            requested.and_then(|raw| match evaluate_make_expr(&raw, &expression_context) {
                Ok(directory) if safe_build_tree_output_directory(&directory) => Some(directory),
                Ok(directory) => {
                    unresolved_output_paths.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} client archive directory {raw} resolves outside the build tree ({directory})",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    None
                }
                Err(reason) => {
                    unresolved_output_paths.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} client archive directory {raw} is unresolved: {reason}",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    None
                }
            })
        } else {
            None
        };
        let genmodule_linklibs = if client_builder {
            config_facts.map(
                |GenmoduleConfigFacts {
                     has_relative,
                     relative_libraries,
                     forces_client_archive,
                 }| {
                    let mut inputs_exact = true;
                    let source_files = match evaluate_linklib_list(
                        rest,
                        "linklibfiles",
                        &vars,
                        &expression_context,
                    ) {
                        Ok(files) => files,
                        Err(error) => {
                            partial_source_lists.push(format!(
                                "{}:{}: %{} mmake={mmake_raw} {error}",
                                rel_dir.display(),
                                inv.line + 1,
                                inv.name
                            ));
                            inputs_exact = false;
                            Vec::new()
                        }
                    };
                    let object_sources = match evaluate_linklib_list(
                        rest,
                        "linklibobjs",
                        &vars,
                        &expression_context,
                    ) {
                        Ok(objects) => match map_linklib_object_sources(&objects, &sources.c) {
                            Ok(mapped) => mapped,
                            Err(error) => {
                                partial_source_lists.push(format!(
                                    "{}:{}: %{} mmake={mmake_raw} {error}",
                                    rel_dir.display(),
                                    inv.line + 1,
                                    inv.name
                                ));
                                inputs_exact = false;
                                Vec::new()
                            }
                        },
                        Err(error) => {
                            partial_source_lists.push(format!(
                                "{}:{}: %{} mmake={mmake_raw} {error}",
                                rel_dir.display(),
                                inv.line + 1,
                                inv.name
                            ));
                            inputs_exact = false;
                            Vec::new()
                        }
                    };
                    GenmoduleLinklibs {
                        enabled: linklib_name.is_some()
                            || forces_client_archive
                            || !explicit_client_builder(&module_type)
                            || !source_files.is_empty()
                            || !object_sources.is_empty(),
                        // make.tmpl also builds the relative archive when the
                        // module has client sources of its own.
                        has_relative: has_relative || !source_files.is_empty(),
                        relative_libraries,
                        source_files,
                        object_sources,
                        inputs_exact,
                    }
                },
            )
        } else {
            None
        };

        // All three %build_module* forms expand the implicit MetaMake
        // aliases and architecture endpoints.  `genmodule_only` describes
        // only how sources are materialised; using it as a guard here made
        // ordinary sourceful modules lose their upstream prerequisite graph.
        let include_set = match macro_arg(rest, "include_set") {
            Some(raw) => {
                let Some(rendered) = render_meta_token(&raw) else {
                    skipped_programs.push(format!(
                        "{}:{}: %{} mmake={mmake_raw} include_set={raw} contains an unmapped Make variable",
                        rel_dir.display(),
                        inv.line + 1,
                        inv.name
                    ));
                    continue;
                };
                rendered
            }
            None => "includes-all".to_owned(),
        };
        if headers_projection {
            meta_rules.extend(implicit_module_header_meta_rules(
                &mmake_name,
                &mod_name,
                &include_set,
            ));
        } else {
            meta_rules.extend(implicit_module_meta_rules(
                &mmake_name,
                &mod_name,
                &include_set,
                &use_libs,
                inv.name != "build_module_library",
                inv.name != "build_module_abi",
                is_abi || genmodule_only,
            ));
        }

        let kobj_scoped_inputs = (!is_abi && !headers_projection)
            .then(|| capture_kobj_inputs(inv, &mod_name))
            .flatten();
        let mut parsed_target = TargetDefinition {
            mmake_name,
            target_name: mod_name,
            module_type,
            host_compiler: false,
            host_link_libs: Vec::new(),
            host_link_options: Vec::new(),
            module_macro: Some(match inv.name.as_str() {
                "build_module" => ModuleMacroForm::Full,
                "build_module_library" => ModuleMacroForm::RuntimeOnly,
                "build_module_abi" => ModuleMacroForm::AbiOnly,
                _ => unreachable!("filtered to module-producing macro spellings"),
            }),
            kobj_scoped_inputs,
            genmodule_only,
            genmodule_abi,
            empty_archive: false,
            source_files: sources.c,
            cxx_source_files: sources.cxx,
            always_cxx_link,
            no_startup: false,
            resident_entry,
            version_extra,
            detach: false,
            objc_source_files: sources.objc,
            asm_source_files: sources.asm,
            use_libs,
            dependencies: Vec::new(),
            dir_path: rel_dir.clone(),
            target_dir,
            link_libs: Vec::new(),
            variant_32bit: false,
            declared_mod_type,
            mod_suffix,
            linklib_name,
            config_file,
            config_override_file,
            private_sdk,
            genmodule_linklibs,
            config_relative_libraries,
            canonical_linklib_output: false,
            canonical_linklib_eligible: false,
            linklib_output_dir,
            compiler_flags: Vec::new(),
            include_dirs: {
                let mut d = declaration_includes.dirs.clone();
                d.extend(opts_include_dirs.iter().cloned());
                d
            },
            quote_include_dirs: declaration_includes
                .quote_only
                .iter()
                .filter(|dir| !opts_include_dirs.contains(dir))
                .cloned()
                .collect(),
            late_include_dirs: declaration_includes
                .after
                .iter()
                .filter(|dir| !opts_include_dirs.contains(dir))
                .cloned()
                .collect(),
            arch_modules: declaration_includes.arch_modules,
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
        if headers_projection {
            parsed_target.project_to_module_headers();
        }
        flag_report.bind_cxx_runtime(&mut parsed_target, flags.scope(), dirs);
        if source_inventory_only {
            source_inventory_targets.push((&parsed_target).into());
        } else {
            targets.push(parsed_target);
        }
    }
}

/// A literal local C file needs a source or a producer. Leave generated,
/// path-qualified and expression-based inventories to source resolution.
fn verify_local_runtime_inputs(
    dir: &std::path::Path,
    args: &str,
    content: &str,
    states: Option<&[crate::make_vars::ConditionalTruth]>,
) -> std::result::Result<(), String> {
    let Some(files) = macro_arg(args, "files") else {
        return Ok(());
    };
    if files.contains('$')
        || macro_arg(args, "srcdir").is_some()
        || macro_arg(args, "archspecific").is_some()
    {
        return Ok(());
    }
    for stem in files.split_whitespace() {
        if !stem
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            continue;
        }
        let source = format!("{stem}.c");
        if !dir.join(&source).is_file()
            && !crate::make_lines::logical_lines(content, states)
                .iter()
                .any(|line| {
                    if line.state != crate::make_vars::ConditionalTruth::True
                        || line.text.starts_with('\t')
                    {
                        return false;
                    }
                    let statement = line.text.split('#').next().unwrap_or_default();
                    statement.split_once(':').is_some_and(|(lhs, rhs)| {
                        !rhs.starts_with('=')
                            && !lhs.contains('=')
                            && lhs.split_whitespace().any(|target| {
                                target == source
                                    || target.strip_prefix("./") == Some(source.as_str())
                            })
                    })
                })
        {
            return Err(format!(
                "missing local runtime source {source} without a declared producer"
            ));
        }
    }
    Ok(())
}

#[test]
fn runtime_source_requires_an_active_exact_rule() {
    use crate::make_vars::ConditionalTruth::{False, True};
    let temp = tempfile::tempdir().unwrap();
    let check = |line: &str, state| {
        verify_local_runtime_inputs(temp.path(), "files=sample", line, Some(&[state]))
    };
    for line in [
        "# sample.c:",
        "notsample.c:",
        "sample.c:=value",
        "\techo sample.c:",
        "OTHER = sample.c:",
        "other/sample.c:",
    ] {
        assert!(check(line, True).is_err(), "{line}");
    }
    assert!(check("sample.c:", False).is_err());
    assert!(check("other.c ./sample.c: input", True).is_ok());
}

/// The `Developer` directory below a `prefix=` that is not the system itself.
fn own_developer_directory(
    args: &str,
    context: &MakeExprContext<'_>,
) -> Result<Option<String>, String> {
    let Some(raw) = macro_arg(args, "prefix").filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };
    let raw = raw.trim_matches('"');
    let evaluate = |text: &str| {
        evaluate_make_expr(text, context)
            .map_err(|reason| format!("prefix={raw} is unresolved: {reason}"))
    };
    let own = evaluate(&format!("{raw}/$(AROS_DIR_DEVELOPER)"))?;
    if own == evaluate("$(AROS_DEVELOPER)")? {
        return Ok(None);
    }
    if !safe_build_tree_output_directory(&own) {
        return Err(format!(
            "prefix={raw} resolves outside the build tree ({own})"
        ));
    }
    Ok(Some(own))
}
