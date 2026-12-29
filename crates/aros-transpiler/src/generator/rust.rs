//! File-level build edges for validated Rust rules. The static library is
//! produced by rustc, never by archiving an empty C target.
use super::{DependencyGraph, cmake_arg};
use crate::rust_rules::{Plan, Rule};
use std::fmt::Write;

fn quote(value: &str) -> String {
    if value == "@ISA@" {
        return "${_rust_isa}".into();
    }
    cmake_arg(
        &value
            .replace("@RESOURCE@", "${_rust_resource}")
            .replace("@SDK@", "${AROS_SDK_INCLUDE_DIR}")
            .replace("@DYLIB@", "${_rust_ext}")
            .replace("@CROSS@", "${AROS_RUST_TOOLCHAIN_ROOT}")
            .replace("@CACHE@", "${AROS_PORTS_SOURCE_DIR}")
            .replace("@PYTHON@", "${Python3_EXECUTABLE}")
            .replace("@BINDGEN@", "${AROS_BINDGEN_EXECUTABLE}")
            .replace("\\#", "#"),
    )
}
fn args(out: &mut String, items: &[String]) {
    for item in items {
        write!(out, " {}", quote(item)).unwrap();
    }
}

pub(super) fn emit(out: &mut String, graph: &DependencyGraph) {
    for plan in &graph.rust_plans {
        writeln!(
            out,
            "include(\"${{AROS_CMAKE_ENGINE_DIR}}/RustRules.cmake\")"
        )
        .unwrap();
        let packages = super::generated::python_packages(graph, |root| {
            plan.rules.iter().any(|r| {
                r.inputs
                    .iter()
                    .any(|input| input.starts_with(&format!("{root}/")))
            })
        });
        let mut local = plan.clone();
        local.prerequisites.retain(|dep| {
            graph.targets.get(dep).is_some_and(|t| {
                t.module_type == crate::ast::ModuleType::LinkLib
                    && !plan.archives.contains_key(dep)
                    && !t
                        .source_files
                        .iter()
                        .any(|f| plan.produces(&format!("{f}.c")))
            })
        });
        let plan = &local;
        let paths = packages.values().cloned().collect::<Vec<_>>().join(":");
        writeln!(out, "set(_rust_pythonpath {})", cmake_arg(&paths)).unwrap();
        out.push_str("set(_rust_python_deps)\n");
        for name in packages.keys() {
            writeln!(out,"aros_fetch_completion_stamp(_stamp \"{name}\")\nlist(APPEND _rust_python_deps \"${{_stamp}}\")").unwrap();
        }
        for rule in &plan.rules {
            if graph.script_outputs.iter().any(|s| {
                s.outputs
                    .iter()
                    .map(|o| o.replace("${CMAKE_BINARY_DIR}", "${AROS_BUILD_DIR}"))
                    .eq(rule.outputs.iter().cloned())
            }) {
                continue;
            }
            out.push_str("set(_rust_fetches)\n");
            let mut rule = rule.clone();
            for fetch in &graph.fetches {
                let root = format!("{}/{}/", fetch.destination, fetch.archive);
                if rule
                    .commands
                    .iter()
                    .flatten()
                    .chain(&rule.inputs)
                    .any(|s| s.starts_with(&root))
                {
                    writeln!(
                        out,
                        "aros_fetch_completion_stamp(_stamp \"{}\")",
                        fetch.name
                    )
                    .unwrap();
                    rule.inputs
                        .retain(|f| !f.starts_with(&root) || !fetch.suffixes.eq("crate"));
                    out.push_str("list(APPEND _rust_fetches \"${_stamp}\")\n");
                }
            }
            emit_rule(out, &rule, plan);
        }
        for (owner, outputs) in &plan.aggregates {
            write!(out, "add_custom_target({owner} DEPENDS").unwrap();
            args(out, outputs);
            out.push_str(")\n");
        }
        for (owner, path) in &plan.archives {
            let target = &graph.targets[owner];
            writeln!(
                out,
                "_aros_claim_linklib_archive({owner} {} {})\nadd_custom_target({owner} DEPENDS {})",
                quote(target.linklib_output_dir.as_ref().unwrap()),
                quote(&target.target_name),
                quote(path)
            )
            .unwrap();
            writeln!(
                out,
                "set_property(TARGET {owner} PROPERTY AROS_GENERATED_ARCHIVE {})",
                quote(path)
            )
            .unwrap();
        }
    }
}

fn emit_rule(out: &mut String, r: &Rule, p: &Plan) {
    let directory = r.outputs[0].rsplit_once('/').unwrap().0;
    for file in &r.outputs {
        writeln!(out, "aros_register_rust_output({})", quote(file)).unwrap();
    }
    out.push_str("add_custom_command(OUTPUT");
    args(out, &r.outputs);
    if !r.byproducts.is_empty() {
        out.push_str(" BYPRODUCTS");
        args(out, &r.byproducts);
    }
    writeln!(
        out,
        "\n  COMMAND \"${{CMAKE_COMMAND}}\" -E make_directory {}",
        quote(directory)
    )
    .unwrap();
    let mut python = false;
    let mut depfile = None;
    let mut deps = vec![];
    for cmd in &r.commands {
        let tool = cmd[0].as_str();
        let check = match tool {
            "@SCRIPT@" | "@BINDGEN@" => Some((
                "${AROS_BINDGEN_EXECUTABLE}",
                p.versions["RUST_BINDGEN_VERSION"].as_str(),
            )),
            "@CROSS@/bin/cbindgen" => Some((
                "${AROS_CBINDGEN_EXECUTABLE}",
                p.versions["RUST_CBINDGEN_VERSION"].as_str(),
            )),
            "@CROSS@/bin/rustc" => Some((
                "${AROS_RUST_TOOLCHAIN_ROOT}/bin/rustc",
                p.versions["RUST_VERSION"].as_str(),
            )),
            _ => None,
        };
        if let Some((exe, version)) = check {
            deps.push(exe.to_owned());
            deps.push("${AROS_CMAKE_ENGINE_DIR}/RustRules.cmake".into());
            let triple = if cmd.iter().any(|a| a == "--target") {
                p.triple.as_str()
            } else {
                ""
            };
            writeln!(out,"  COMMAND \"${{CMAKE_COMMAND}}\" \"-DTOOL={exe}\" \"-DEXPECTED={version}\" \"-DTRIPLE={triple}\" -P \"${{AROS_CMAKE_ENGINE_DIR}}/RustRules.cmake\"").unwrap();
        }
        out.push_str("  COMMAND ");
        if matches!(tool, "@SCRIPT@" | "@PYTHON@" | "@BINDGEN@") {
            python = true;
            out.push_str("\"${CMAKE_COMMAND}\" -E env --unset=BINDGEN_EXTRA_CLANG_ARGS \"LIBCLANG_PATH=${AROS_RUST_LIBCLANG_DIR}\" \"PYTHONPATH=${_rust_pythonpath}\" PYTHONNOUSERSITE=1 PYTHONDONTWRITEBYTECODE=1 ");
        }
        match tool {
            "@COPY@" => {
                out.push_str("\"${CMAKE_COMMAND}\" -E copy_if_different");
                if let Some(prefix) = cmd[1].strip_suffix("*.rs") {
                    for input in &r.inputs {
                        if input.starts_with(prefix) && input.strip_suffix(".rs").is_some() {
                            write!(out, " {}", quote(input)).unwrap();
                        }
                    }
                    write!(out, " {}", quote(&cmd[2])).unwrap();
                } else {
                    args(out, &cmd[1..]);
                }
                out.push('\n');
                continue;
            }
            "@SCRIPT@" => out.push_str("sh"),
            "@CROSS@/bin/cbindgen" => out.push_str("\"${AROS_CBINDGEN_EXECUTABLE}\""),
            _ => out.push_str(&quote(tool)),
        }
        // The configure-time header scan watches generated C sources. Publishing
        // an unchanged wrapper with a fresh timestamp would retrigger configure.
        let wrapper = if tool == "@BINDGEN@" {
            let path = quote(&format!("{}.d", r.outputs[0]));
            write!(out, " --depfile {path}").unwrap();
            depfile = Some(path);
            cmd.windows(2)
                .find(|a| a[0] == "--wrap-static-fns-path")
                .map(|a| &a[1])
        } else {
            None
        };
        for arg in &cmd[1..] {
            if arg == "@CLANG@" {
                args(out, &p.flags);
                deps.extend(p.prerequisites.iter().cloned());
            } else if Some(arg) == wrapper {
                write!(out, " {}", quote(&format!("{arg}_staged"))).unwrap();
            } else {
                write!(out, " {}", quote(arg)).unwrap();
            }
        }
        out.push('\n');
        if let Some(prefix) = wrapper {
            let staged = quote(&format!("{prefix}_staged.c"));
            let dest = quote(&format!("{prefix}.c"));
            writeln!(
                out,
                "  COMMAND \"${{CMAKE_COMMAND}}\" -E copy_if_different {staged} {dest}"
            )
            .unwrap();
            writeln!(out, "  COMMAND \"${{CMAKE_COMMAND}}\" -E rm -f {staged}").unwrap();
        }
    }
    out.push_str("  DEPENDS ${_rust_fetches}");
    args(out, &r.inputs);
    deps.sort();
    deps.dedup();
    args(out, &deps);
    if python {
        out.push_str(" ${_rust_python_deps}");
    }
    if let Some(path) = depfile {
        write!(out, "\n  DEPFILE {path}").unwrap();
    }
    out.push_str("\n  VERBATIM)\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindgen_tracks_headers_and_publishes_only_changed_c_wrappers() {
        let mut plan = Plan::default();
        plan.versions
            .insert("RUST_BINDGEN_VERSION".into(), "1.2.3".into());
        let rule = Rule {
            outputs: vec!["gen/api.rs".into(), "gen/api.c".into()],
            byproducts: vec![],
            inputs: vec!["api.h".into()],
            commands: vec![
                [
                    "@BINDGEN@",
                    "api.h",
                    "-o",
                    "gen/api.rs",
                    "--wrap-static-fns",
                    "--wrap-static-fns-path",
                    "gen/api",
                    "--",
                    "@CLANG@",
                ]
                .map(String::from)
                .to_vec(),
            ],
        };
        let mut out = String::new();
        emit_rule(&mut out, &rule, &plan);
        for expected in [
            r#"--depfile "gen/api.rs.d""#,
            r#"DEPFILE "gen/api.rs.d""#,
            r#""--wrap-static-fns-path" "gen/api_staged""#,
            r#"copy_if_different "gen/api_staged.c" "gen/api.c""#,
            r#"DEPENDS ${_rust_fetches} "api.h" "${AROS_BINDGEN_EXECUTABLE}""#,
        ] {
            assert!(out.contains(expected), "{out}");
        }
    }
}
