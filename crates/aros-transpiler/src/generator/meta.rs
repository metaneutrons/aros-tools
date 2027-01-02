use super::{cmake_arg, cmake_literal_arg};
use crate::graph::DependencyGraph;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Emits the banner above the meta-target section.
pub(super) fn emit_meta_banner(out: &mut String) {
    // 2. Meta-Targets derived from #MM and #MM-
    writeln!(
        out,
        "\n# ============================================================================="
    )
    .unwrap();
    writeln!(out, "# Declarative Meta-Targets (#MM and #MM-)").unwrap();
    writeln!(
        out,
        "# =============================================================================\n"
    )
    .unwrap();
}

/// Phase one of the meta targets: declares every meta target.
pub(super) fn emit_meta_declarations(
    out: &mut String,
    all_targets: &HashSet<String>,
    meta_rules: &[(&String, &HashSet<String>)],
) {
    // Phase one declares every meta target. The old single-pass form checked
    // `if(TARGET dep)` while iterating a HashMap, so a meta dependency that was
    // declared later in the random iteration order was permanently omitted.
    for (meta_name, _) in meta_rules {
        // `clean` and `install` are generator-provided target names which
        // CMake refuses in add_custom_target(). They remain valid dependency
        // tokens, but cannot have separately declared utility targets here.
        if !matches!(meta_name.as_str(), "clean" | "install")
            && !all_targets.contains(meta_name.as_str())
        {
            let grub_meta = meta_name.contains("grub2");
            if grub_meta {
                writeln!(out, "if(AROS_GRUB2_HOST_LANES_AVAILABLE)").unwrap();
            }
            writeln!(out, "if(NOT TARGET {})", cmake_arg(meta_name)).unwrap();
            writeln!(out, "    add_custom_target({})", cmake_arg(meta_name)).unwrap();
            writeln!(out, "endif()").unwrap();
            if grub_meta {
                writeln!(out, "endif()").unwrap();
            }
        }
    }
    writeln!(out).unwrap();
}

/// Binds proved dependency-only providers after their targets exist.
pub(super) fn emit_script_output_aggregates(out: &mut String, graph: &DependencyGraph) {
    for aggregate in &graph.script_output_aggregates {
        if aggregate.generators.is_empty() {
            writeln!(
                out,
                "message(FATAL_ERROR {})",
                cmake_arg(&format!(
                    "{}: script aggregate has no concrete generator",
                    aggregate.owner
                ))
            )
            .unwrap();
            continue;
        }
        writeln!(
            out,
            "# Source script aggregate from {}:{}",
            aggregate.file, aggregate.line
        )
        .unwrap();
        writeln!(
            out,
            "add_dependencies({} {})",
            cmake_arg(&aggregate.owner),
            aggregate
                .generators
                .iter()
                .map(|owner| cmake_arg(owner))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .unwrap();
    }
}

/// Emits assembly header rules.
pub(super) fn emit_assembly_header_rules(out: &mut String, graph: &DependencyGraph) {
    for header in &graph.assembly_headers {
        writeln!(
            out,
            "# Source assembly header from {}:{}",
            header.file, header.line
        )
        .unwrap();
        writeln!(out, "aros_generate_assembly_header(").unwrap();
        for (field, value) in [
            ("NAME", &header.owner),
            ("AGGREGATE", &header.aggregate_owner),
            ("SOURCE", &header.source),
            ("ASSEMBLY", &header.assembly_output),
            ("OUTPUT", &header.header_output),
            ("HEADER_ROOT", &header.header_root),
            ("TOKEN", &header.token),
        ] {
            writeln!(out, "    {field} {}", cmake_arg(value)).unwrap();
        }
        if !header.arguments.is_empty() {
            writeln!(out, "    ARGUMENTS").unwrap();
            for argument in &header.arguments {
                writeln!(out, "        {}", cmake_arg(argument)).unwrap();
            }
        }
        let dependencies: Vec<_> = header
            .aggregate_dependencies
            .iter()
            .filter(|dependency| {
                !graph
                    .assembly_headers
                    .iter()
                    .any(|candidate| &candidate.owner == *dependency)
            })
            .collect();
        if !dependencies.is_empty() {
            writeln!(out, "    DEPENDS").unwrap();
            for dependency in dependencies {
                writeln!(out, "        {}", cmake_arg(dependency)).unwrap();
            }
        }
        writeln!(out, ")\n").unwrap();
    }
}

/// Emits architecture endpoint effects.
pub(super) fn emit_arch_endpoint_effects(out: &mut String, graph: &DependencyGraph) {
    // Physical architecture metadata effects are not virtual aliases. Their
    // prerequisite aliases now exist, but their own names were deliberately
    // excluded from phase one's empty-target declarations.
    let mut arch_effects: Vec<_> = graph.arch_endpoint_effects.iter().collect();
    arch_effects.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
    for effect in arch_effects {
        use crate::arch_endpoint_effects::ArchEndpointEffectData;
        writeln!(
            out,
            "# Architecture effect from {}:{}",
            effect.recipe, effect.line
        )
        .unwrap();
        match &effect.data {
            ArchEndpointEffectData::ArchModuleObjects {
                mainmmake,
                module_sources,
                directory,
                ..
            } => {
                writeln!(out, "aros_bind_arch_source_endpoint(\n    ENDPOINT {}\n    OWNER {}\n    INCLUDE_OWNER {}\n    DIRECTORY \"${{AROS_SOURCE_DIR}}/{}\"\n    BASENAMES {}\n)",
                    cmake_arg(&effect.endpoint), cmake_arg(mainmmake), cmake_arg(&effect.dependencies[0]), directory,
                    module_sources.iter().map(|name| cmake_arg(name)).collect::<Vec<_>>().join(" ")).unwrap();
            }
            ArchEndpointEffectData::EmptyLinklibAggregate { .. } => {
                writeln!(
                    out,
                    "aros_empty_arch_linklib(NAME {} INCLUDE_TARGET {})",
                    cmake_arg(&effect.endpoint),
                    cmake_arg(&effect.dependencies[0])
                )
                .unwrap();
            }
            ArchEndpointEffectData::ArchClientLinklibSources {
                mainmmake,
                linklib_sources,
                directory,
                ..
            } => {
                writeln!(out, "aros_bind_arch_linklib_source_endpoint(").unwrap();
                writeln!(out, "    ENDPOINT {}", cmake_arg(&effect.endpoint)).unwrap();
                writeln!(
                    out,
                    "    INCLUDE_OWNER {}",
                    cmake_arg(&effect.dependencies[0])
                )
                .unwrap();
                writeln!(out, "    DIRECTORY \"${{AROS_SOURCE_DIR}}/{directory}\"").unwrap();
                writeln!(
                    out,
                    "    ARCHIVE_TARGETS {} {}",
                    cmake_arg(&format!("{mainmmake}-linklib")),
                    cmake_arg(&format!("{mainmmake}-linklib-rel"))
                )
                .unwrap();
                writeln!(
                    out,
                    "    BASENAMES {}",
                    linklib_sources
                        .iter()
                        .map(|name| cmake_arg(name))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
                .unwrap();
                writeln!(out, ")").unwrap();
            }
            ArchEndpointEffectData::SetArchIncludes {
                tag,
                modname,
                maindir,
                priority_token,
                include_dirs,
                definitions,
                ..
            } => {
                writeln!(out, "aros_set_archincludes_endpoint(\n    NAME {}\n    MODNAME {}\n    MAINDIR {}\n    PRIORITY {}\n    TAG {}",
                    cmake_arg(&effect.endpoint), cmake_arg(modname), cmake_arg(maindir),
                    cmake_arg(priority_token), cmake_arg(tag)).unwrap();
                if !include_dirs.is_empty() {
                    writeln!(
                        out,
                        "    INCLUDE_DIRS {}",
                        include_dirs
                            .iter()
                            .map(|path| cmake_arg(path))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                    .unwrap();
                }
                if !definitions.is_empty() {
                    writeln!(
                        out,
                        "    DEFINITIONS {}",
                        definitions
                            .iter()
                            .map(|value| cmake_arg(value))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                    .unwrap();
                }
                writeln!(out, ")").unwrap();
            }
        }
    }
}

/// The names that `#MM` lines depend on and nothing in the graph provides.
///
/// Most are the optional part of an architecture, which MetaMake ignores too.
/// A name that a macro of `make.tmpl` declares looks the same when that macro is
/// not modelled, and everything behind it is then missing from the system.
#[must_use]
pub fn unknown_meta_dependencies(graph: &DependencyGraph) -> Vec<String> {
    let mut known = super::endpoints::collect_endpoint_names(graph);
    super::external::emit_lane_declarations(&mut String::new(), graph, &mut known);
    known.extend(graph.meta_targets.keys().cloned());
    let mut unknown = std::collections::BTreeMap::<&String, Vec<&String>>::new();
    for (consumer, dependencies) in &graph.meta_targets {
        for dependency in dependencies {
            // `<name>-quick` is the same recipe without its prerequisites. The
            // generated graph has no such shortcut, so the name says nothing.
            if !dependency.ends_with("-quick")
                && !dependency.contains("${")
                && !known.contains(dependency)
            {
                unknown.entry(dependency).or_default().push(consumer);
            }
        }
    }
    unknown
        .into_iter()
        .map(|(name, mut consumers)| {
            consumers.sort();
            let consumers: Vec<_> = consumers.into_iter().map(String::as_str).collect();
            format!("{name} <- {}", consumers.join(" "))
        })
        .collect()
}

/// Phase two of the meta targets: adds the dependency edges.
pub(super) fn emit_meta_dependencies(
    out: &mut String,
    all_targets: &HashSet<String>,
    all_metas: &HashSet<&str>,
    meta_rules: &[(&String, &HashSet<String>)],
    redundant_abi_include_edges: &[(String, String)],
) {
    // Phase two attaches edges after every possible endpoint exists. This also
    // runs for a meta name that is already a concrete/icon target: fourteen
    // icon targets carry their own outputs and #MM children at the same time.
    for (meta_name, deps) in meta_rules {
        let mut valid_deps: Vec<&String> = deps
            .iter()
            .filter(|dep| {
                *dep != *meta_name
                    && (all_targets.contains(dep.as_str())
                        || all_metas.contains(dep.as_str())
                        || dep.contains("${"))
                    && !redundant_abi_include_edges
                        .iter()
                        .any(|(linklib, includes)| linklib == *meta_name && includes == *dep)
            })
            .collect();
        valid_deps.sort();
        if valid_deps.is_empty() {
            continue;
        }
        writeln!(out, "if(TARGET {})", cmake_arg(meta_name)).unwrap();
        writeln!(
            out,
            "    foreach(dep IN ITEMS {})",
            valid_deps
                .iter()
                .map(|s| cmake_arg(s))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .unwrap();
        writeln!(out, "        if(TARGET \"${{dep}}\")").unwrap();
        writeln!(
            out,
            "            aros_add_target_dependency({} \"${{dep}}\")",
            cmake_arg(meta_name)
        )
        .unwrap();
        writeln!(out, "        endif()").unwrap();
        writeln!(out, "    endforeach()").unwrap();
        writeln!(out, "endif()\n").unwrap();
    }
}

/// Emits host-generated headers, binary objects and the kickstart linker script.
pub(super) fn emit_host_headers_and_objects(out: &mut String, graph: &DependencyGraph) {
    // Public headers a host tool writes. Emitted before everything that
    // compiles, because a source may include one.
    if !graph.host_generated_headers.is_empty() {
        writeln!(out, "# ---- Headers written by a host tool ----").unwrap();
        for header in &graph.host_generated_headers {
            writeln!(out, "aros_host_generated_header(").unwrap();
            writeln!(out, "    TOOL {}", cmake_arg(&header.tool)).unwrap();
            writeln!(out, "    SOURCE \"${{AROS_SOURCE_DIR}}/{}\"", header.source).unwrap();
            writeln!(out, "    HEADER {}", cmake_arg(&header.header)).unwrap();
            if !header.arguments.is_empty() {
                let args: Vec<String> = header.arguments.iter().map(|a| cmake_arg(a)).collect();
                writeln!(out, "    ARGUMENTS {}", args.join(" ")).unwrap();
            }
            writeln!(out, ")").unwrap();
        }
        writeln!(out).unwrap();
    }

    // A flat binary wrapped as a relocatable object, and the target that links
    // it. config/make.tmpl:1552.
    if !graph.binary_objects.is_empty() {
        writeln!(
            out,
            "# =============================================================================\n\
             # Flat binaries wrapped as objects (from %rule_link_binary)\n\
             # ============================================================================="
        )
        .unwrap();
        for decl in &graph.binary_objects {
            writeln!(out, "aros_link_binary_object(").unwrap();
            writeln!(out, "    NAME {}", cmake_arg(&decl.name)).unwrap();
            writeln!(out, "    OUTPUT {}", cmake_arg(&decl.output)).unwrap();
            writeln!(
                out,
                "    DIRECTORY \"${{AROS_SOURCE_DIR}}/{}\"",
                decl.directory
            )
            .unwrap();
            let sources: Vec<String> = decl.sources.iter().map(|s| cmake_arg(s)).collect();
            writeln!(out, "    SOURCES {}", sources.join(" ")).unwrap();
            writeln!(out, "    START {}", cmake_arg(&decl.start)).unwrap();
            if !decl.ldflags.is_empty() {
                let flags: Vec<String> = decl.ldflags.iter().map(|f| cmake_arg(f)).collect();
                writeln!(out, "    LDFLAGS {}", flags.join(" ")).unwrap();
            }
            writeln!(out, "    CONSUMER {}", cmake_arg(&decl.consumer)).unwrap();
            if !decl.arch_tag.is_empty() {
                writeln!(out, "    ARCH_TAG {}", cmake_arg(&decl.arch_tag)).unwrap();
            }
            writeln!(out, ")").unwrap();
        }
        writeln!(out).unwrap();
    }

    // Objects a hand-written rule embeds as a byte array into a module's arch
    // object directory. After the meta targets, whose #MM prerequisites the
    // embedded object's compile inherits from its aggregate.
    if !graph.object_arrays.is_empty() {
        writeln!(
            out,
            "# =============================================================================\n\
             # Objects embedded as byte arrays (od | sed into a module's arch objects)\n\
             # ============================================================================="
        )
        .unwrap();
        for decl in &graph.object_arrays {
            let name = decl
                .output
                .rsplit('/')
                .next()
                .and_then(|file| file.strip_suffix(".o"))
                .unwrap_or(&decl.source);
            writeln!(out, "aros_embed_object_array(").unwrap();
            writeln!(out, "    NAME {}", cmake_arg(name)).unwrap();
            writeln!(out, "    OWNER {}", cmake_arg(&decl.owner)).unwrap();
            writeln!(out, "    CONSUMER {}", cmake_arg(&decl.consumer)).unwrap();
            writeln!(
                out,
                "    DIRECTORY \"${{AROS_SOURCE_DIR}}/{}\"",
                decl.directory
            )
            .unwrap();
            writeln!(out, "    SOURCE {}", cmake_arg(&decl.source)).unwrap();
            if !decl.includes.is_empty() {
                let dirs: Vec<String> = decl.includes.iter().map(|d| cmake_arg(d)).collect();
                writeln!(out, "    INCLUDES {}", dirs.join(" ")).unwrap();
            }
            writeln!(out, "    ARRAY_SOURCE {}", cmake_arg(&decl.array_source)).unwrap();
            writeln!(out, "    OUTPUT {}", cmake_arg(&decl.output)).unwrap();
            for (key, lines) in [("PREFIX", &decl.prefix), ("SUFFIX", &decl.suffix)] {
                if lines.is_empty() {
                    continue;
                }
                writeln!(out, "    {key}").unwrap();
                for line in lines {
                    writeln!(out, "        {}", cmake_literal_arg(line)).unwrap();
                }
            }
            writeln!(out, ")").unwrap();
        }
        writeln!(out).unwrap();
    }

    // The section-ordering script a kickstart member's partial link needs.
    // Declared before the package section for the same reason as the default
    // link set: aros_link_kickstart and the member objects it asks for are
    // created while that section is read.
    if !graph.kickstart_kobj_ldscript.is_empty() {
        let tokens: Vec<String> = graph
            .kickstart_kobj_ldscript
            .iter()
            .map(|token| cmake_arg(token))
            .collect();
        writeln!(
            out,
            "aros_set_kickstart_kobj_ldscript({})\n",
            tokens.join(" ")
        )
        .unwrap();
    }
}

/// Emits the default link set of the target compiler.
pub(super) fn emit_default_link_set(out: &mut String, graph: &DependencyGraph) {
    // The compiler spec's default link set, in spec order. Declared before the
    // AHI build and the package section, because aros_build_ahi and
    // aros_link_kickstart resolve it while this file is being read: with the
    // declaration behind them they saw an empty set and linked no libraries. Applied to ordinary targets by CMakeLists.txt once every target
    // exists.
    //
    // Each item is `<name>|<archive target>|<switches that must be absent>|
    // <switches that must be present>`, the switch lists comma-separated.
    if !graph.default_link_set.is_empty() {
        writeln!(out, "aros_set_default_link_set(").unwrap();
        for item in &graph.default_link_set {
            writeln!(
                out,
                "    {}",
                cmake_arg(&format!(
                    "{}|{}|{}|{}",
                    item.name,
                    item.archive,
                    item.require_absent.join(","),
                    item.require_present.join(",")
                ))
            )
            .unwrap();
        }
        writeln!(out, ")\n").unwrap();
    }
}

/// Emits the package declarations.
pub(super) fn emit_packages(out: &mut String, graph: &DependencyGraph) {
    for link in &graph.embedded_links {
        for (role, value) in [
            ("PACKAGE", &link.package),
            ("OBJECT", &link.object),
            ("FORMAT", &link.format),
            ("ARCH", &link.architecture),
            ("SECTION", &link.rename),
        ] {
            writeln!(out, "set(AROS_CORE_BINARY_{role} {})", cmake_arg(value)).unwrap();
        }
    }
    for text in &graph.recipe_texts {
        let lines: Vec<String> = text.lines.iter().map(|line| cmake_arg(line)).collect();
        writeln!(
            out,
            "aros_recipe_text(OUTPUT {} ARCH {} LINES {})",
            cmake_arg(&text.output),
            cmake_arg(&text.arch),
            lines.join(" ")
        )
        .unwrap();
    }
    // Packages and the kickstart link, last: both check whether each member
    // is a configured target that produces a file, so the targets have to
    // exist by the time CMake reaches these calls.
    if !graph.packages.is_empty() {
        writeln!(
            out,
            "# ---- Packages and kickstart, from %make_package / %link_kickstart ----"
        )
        .unwrap();
        for pkg in &graph.packages {
            if pkg.resolved.is_empty() {
                continue;
            }
            let func = if pkg.core.is_some() {
                "aros_link_core"
            } else if pkg.is_kickstart {
                "aros_link_kickstart"
            } else {
                "aros_make_package"
            };
            writeln!(out, "{func}(").unwrap();
            writeln!(out, "    NAME {}", pkg.mmake).unwrap();
            writeln!(out, "    OUTPUT {}", cmake_arg(&pkg.output)).unwrap();
            super::generated::emit_recipe_directory(out, &pkg.file);
            if !pkg.arch.is_empty() {
                writeln!(out, "    ARCH {}", cmake_arg(&pkg.arch)).unwrap();
            }
            if !pkg.uselibs.is_empty() {
                let libs: Vec<String> = pkg.uselibs.iter().map(|l| cmake_arg(l)).collect();
                writeln!(out, "    USELIBS {}", libs.join(" ")).unwrap();
            }
            if let Some(core) = &pkg.core {
                // A core without one of its objects cannot boot.
                if pkg.resolved.len() != pkg.members.len() {
                    writeln!(out, "    INCOMPLETE").unwrap();
                }
                writeln!(out, "    SCRIPT {}", cmake_arg(&core.script)).unwrap();
                for (key, words) in [("OPTIONS", &core.options), ("STRIP", &core.strip)] {
                    if !words.is_empty() {
                        let words: Vec<String> = words.iter().map(|word| cmake_arg(word)).collect();
                        writeln!(out, "    {key} {}", words.join(" ")).unwrap();
                    }
                }
                if core.compiler_libs {
                    writeln!(out, "    COMPILER_LIBS").unwrap();
                }
            }
            let ids: Vec<String> = pkg
                .resolved
                .iter()
                .map(|member| cmake_arg(&member.target))
                .collect();
            writeln!(out, "    MODULES {}", ids.join(" ")).unwrap();
            if !pkg.is_kickstart || pkg.core.is_some() {
                let names: Vec<String> = pkg
                    .resolved
                    .iter()
                    .map(|member| cmake_arg(&member.runtime_name))
                    .collect();
                writeln!(out, "    MEMBER_NAMES {}", names.join(" ")).unwrap();
            }
            writeln!(out, ")").unwrap();
        }
        writeln!(out).unwrap();
    }
}

/// Implicit meta edges to leave out because they close a dependency cycle with
/// edges the recipes declare themselves.
///
/// MetaMake follows a target's dependencies depth-first and skips one that is
/// already being visited, so a cycle such as `kernel-kernel-includes`
/// (implicitly after every module's headers) against
/// `kernel-exec-includes-<arch>` (declared to need the kernel's headers)
/// builds in some order. CMake refuses the cycle outright. A declared edge is
/// a statement of the recipe's author, an implicit one comes from a macro
/// expansion, so the implicit edge yields. Candidates are tried in name order,
/// which makes the result independent of hash order.
pub(super) fn implicit_cycle_edges(
    all_targets: &HashSet<String>,
    all_metas: &HashSet<&str>,
    meta_rules: &[(&String, &HashSet<String>)],
    explicit: &HashSet<(String, String)>,
) -> Vec<(String, String)> {
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (name, _) in meta_rules {
        let next = index.len();
        index.entry(name.as_str()).or_insert(next);
    }
    let mut names = vec![""; index.len()];
    for (name, position) in &index {
        names[*position] = name;
    }
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    for (name, deps) in meta_rules {
        let from = index[name.as_str()];
        for dep in *deps {
            let valid = *dep != **name
                && (all_targets.contains(dep.as_str()) || all_metas.contains(dep.as_str()));
            if let (true, Some(&to)) = (valid, index.get(dep.as_str())) {
                edges[from].push(to);
            }
        }
    }
    let component = strongly_connected_components(&edges);
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for (node, id) in component.iter().enumerate() {
        members.entry(*id).or_default().push(node);
    }
    let mut dropped = Vec::new();
    for nodes in members.values().filter(|nodes| nodes.len() > 1) {
        let inside: HashSet<usize> = nodes.iter().copied().collect();
        let mut kept: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut implicit = Vec::new();
        for &from in nodes {
            for &to in &edges[from] {
                if !inside.contains(&to) {
                    continue;
                }
                if explicit.contains(&(names[from].to_owned(), names[to].to_owned())) {
                    kept.entry(from).or_default().push(to);
                } else {
                    implicit.push((from, to));
                }
            }
        }
        implicit.sort_by(|a, b| (names[a.0], names[a.1]).cmp(&(names[b.0], names[b.1])));
        for (from, to) in implicit {
            if reaches(&kept, to, from) {
                dropped.push((names[from].to_owned(), names[to].to_owned()));
            } else {
                kept.entry(from).or_default().push(to);
            }
        }
    }
    dropped.sort();
    dropped.dedup();
    dropped
}

fn reaches(edges: &HashMap<usize, Vec<usize>>, start: usize, goal: usize) -> bool {
    let mut seen = HashSet::from([start]);
    let mut stack = vec![start];
    while let Some(node) = stack.pop() {
        if node == goal {
            return true;
        }
        for &next in edges.get(&node).into_iter().flatten() {
            if seen.insert(next) {
                stack.push(next);
            }
        }
    }
    false
}

/// Tarjan's algorithm without recursion; the meta graph can be thousands deep.
fn strongly_connected_components(edges: &[Vec<usize>]) -> Vec<usize> {
    let count = edges.len();
    let unvisited = usize::MAX;
    let mut order = vec![unvisited; count];
    let mut low = vec![0; count];
    let mut on_stack = vec![false; count];
    let mut component = vec![unvisited; count];
    let mut stack = Vec::new();
    let mut next_order = 0;
    let mut next_component = 0;
    for root in 0..count {
        if order[root] != unvisited {
            continue;
        }
        let mut work = vec![(root, 0usize)];
        while let Some((node, child)) = work.pop() {
            if child == 0 {
                order[node] = next_order;
                low[node] = next_order;
                next_order += 1;
                stack.push(node);
                on_stack[node] = true;
            }
            if let Some(&next) = edges[node].get(child) {
                work.push((node, child + 1));
                if order[next] == unvisited {
                    work.push((next, 0));
                } else if on_stack[next] {
                    low[node] = low[node].min(order[next]);
                }
                continue;
            }
            if low[node] == order[node] {
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    component[member] = next_component;
                    if member == node {
                        break;
                    }
                }
                next_component += 1;
            }
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[node]);
            }
        }
    }
    component
}
