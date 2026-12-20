//! Admission for the reviewed Mesa generator recipes. The native recipes
//! supply the argument order and names. No recipe text is passed to a shell:
//! the parser below understands `&&` chains, a stdout redirection into the
//! build tree and literal `for` loops, and rejects any other Python call.
use super::{
    fingerprint, job, profile, require_file_fingerprint, verified_python_packages,
    verify_mesa_fetch, FetchDecl, PythonGeneratorJob, PythonOutputsDecl, TargetContext,
    TargetDefinition, BUILD_ROOT, SOURCE_ROOT,
};
use crate::make_expr::MakeExprContext;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub struct Recipe {
    pub consumer: &'static str,
    owner: &'static str,
    key: &'static str,
    dir: &'static str,
}

pub fn recipe(dir: &Path) -> Option<Recipe> {
    let (consumer, owner, key, dir) = match dir.to_str()? {
        "workbench/libs/mesa/libvulkan_runtime" => (
            "mesa3d-linklib-vulkan-runtime",
            "mesa3d-generate-vulkan-runtime",
            "mesa26-vulkan-runtime-generator",
            "libvulkan_runtime",
        ),
        "workbench/libs/mesa/libvulkan_wsi" => (
            "mesa3d-linklib-vulkan-wsi",
            "mesa3d-generate-vulkan-wsi",
            "mesa26-vulkan-wsi-generator",
            "libvulkan_wsi",
        ),
        "workbench/libs/mesa/liblavapipe" => (
            "mesa3d-linklib-lavapipe",
            "mesa3d-generate-lavapipe",
            "mesa26-lvp-generator",
            "liblavapipe",
        ),
        "workbench/libs/mesa/libnvk" => (
            "mesa3d-linklib-nvk",
            "mesa3d-nvk-generate",
            "mesa26-nvk-generator",
            "libnvk",
        ),
        "workbench/libs/mesa/libamd_common" => (
            "mesa3d-linklib-amd-common",
            "mesa3d-generate-amd-headers",
            "mesa26-amd-common-generator",
            "libamd_common",
        ),
        _ => return None,
    };
    Some(Recipe {
        consumer,
        owner,
        key,
        dir,
    })
}

impl Recipe {
    pub fn outputs(
        &self,
        ctx: &MakeExprContext<'_>,
        joined: &str,
        root: &Path,
        targets: &[TargetDefinition],
        fetches: &[FetchDecl],
        target: Option<&TargetContext>,
    ) -> Result<PythonOutputsDecl, String> {
        profile(target)?.ok_or("missing Mesa profile")?;
        let dir_path = Path::new("workbench/libs/mesa").join(self.dir);
        let recipe = format!("{}/mmakefile.src", dir_path.display());
        require_file_fingerprint(root, &recipe, fingerprint(self.key)?, self.owner)?;
        let [consumer] = targets else {
            return Err(format!("{} requires exactly one archive", self.owner));
        };
        if consumer.mmake_name != self.consumer
            || consumer.module_type != super::ModuleType::LinkLib
        {
            return Err("unexpected generator consumer".into());
        }
        let mut jobs = Vec::new();
        let mut inputs = BTreeSet::new();
        let mut local_inputs = vec![format!("${{AROS_SOURCE_DIR}}/{recipe}")];
        for line in joined.lines().filter(|l| l.starts_with('\t')) {
            for command in recipe_commands(line)? {
                let mut words = command.split_whitespace();
                if matches!(words.next(), Some("python3" | "$(PYTHON)")) {
                    named_jobs(words, ctx, &mut jobs, &mut inputs)?;
                } else if command
                    .split_whitespace()
                    .any(|word| matches!(word, "python3" | "$(PYTHON)"))
                {
                    return Err(format!("unsupported generator command {command}"));
                }
            }
        }
        if self.dir == "libnvk" {
            let path = "workbench/libs/mesa/libnvk/gen-nv-push.sh";
            require_file_fingerprint(
                root,
                path,
                fingerprint("mesa26-nv-push-generator")?,
                self.owner,
            )?;
            local_inputs.push(format!("${{AROS_SOURCE_DIR}}/{path}"));
            let config = "tools/crosstools/rust.cfg";
            let cfg = std::fs::read_to_string(root.join(config)).map_err(|e| e.to_string())?;
            let versions = cfg
                .lines()
                .filter_map(|s| s.strip_prefix("RUST_CBINDGEN_VERSION := "))
                .collect::<Vec<_>>();
            let [version] = versions.as_slice() else {
                return Err("missing or ambiguous cbindgen version".into());
            };
            if version.split('.').count() != 3
                || !version.split('.').all(|v| v.parse::<u32>().is_ok())
            {
                return Err("invalid cbindgen version".into());
            }
            local_inputs.push(format!("${{AROS_SOURCE_DIR}}/{config}"));
            class_jobs(&consumer.source_files, &mut jobs, &mut inputs, version)?;
        }
        let expected = consumer
            .source_files
            .iter()
            .filter_map(|s| s.strip_prefix(BUILD_ROOT))
            .map(|s| format!("{}.c", s.trim_start_matches('/')))
            .collect::<BTreeSet<_>>();
        let actual = jobs
            .iter()
            .filter(|j| j.output.strip_suffix(".c").is_some())
            .map(|j| j.output.clone())
            .collect::<BTreeSet<_>>();
        if expected.is_empty()
            || actual != expected
            || jobs
                .iter()
                .map(|j| &j.output)
                .collect::<BTreeSet<_>>()
                .len()
                != jobs.len()
        {
            return Err(format!(
                "{}: generated sources and products disagree",
                self.owner
            ));
        }
        let mut group = generator_group(self.owner, dir_path, jobs, fetches)?;
        group.consumers.push(self.consumer.into());
        group.source_inputs = inputs.into_iter().collect();
        group.local_inputs = local_inputs;
        Ok(group)
    }
}

fn generator_group(
    owner: &str,
    dir_path: std::path::PathBuf,
    jobs: Vec<PythonGeneratorJob>,
    fetches: &[FetchDecl],
) -> Result<PythonOutputsDecl, String> {
    verify_mesa_fetch(fetches)?;
    Ok(PythonOutputsDecl {
        owner: owner.into(),
        source_root: SOURCE_ROOT.into(),
        build_root: BUILD_ROOT.into(),
        fetch_target: "mesa3d-fetch".into(),
        source_inputs: Vec::new(),
        local_inputs: Vec::new(),
        jobs,
        driver_script: Some("${AROS_CMAKE_ENGINE_DIR}/generators/mesa.py".into()),
        requires_flex_bison: false,
        python_packages: verified_python_packages(fetches)?,
        audited_source_dir: SOURCE_ROOT.into(),
        local_patch_files: vec![super::PATCH.into()],
        consumers: Vec::new(),
        dir_path,
    })
}

fn relative<'a>(path: &'a str, root: &str) -> Result<&'a str, String> {
    path.strip_prefix(root)
        .and_then(|s| s.strip_prefix('/'))
        .filter(|s| s.split('/').all(crate::dirs::literal_path_component))
        .ok_or_else(|| format!("invalid generator path {path}"))
}

/// Splits one recipe line into its commands. A line is either an `&&` chain
/// or one literal loop `for NAME in WORD... ; do COMMAND ; ... done`, whose
/// body is expanded once per word with `$$NAME` replaced. A trailing
/// `|| exit 1` only restates Make's failure rule and is dropped.
fn recipe_commands(line: &str) -> Result<Vec<String>, String> {
    let line = line.trim().trim_start_matches('@').trim_start();
    let Some(rest) = line.strip_prefix("for ") else {
        return Ok(line
            .split("&&")
            .map(|command| command.trim().trim_start_matches('@').trim().to_owned())
            .collect());
    };
    let malformed = || format!("unsupported recipe loop {line}");
    let (name, rest) = rest.trim_start().split_once(' ').ok_or_else(malformed)?;
    let rest = rest
        .trim_start()
        .strip_prefix("in ")
        .ok_or_else(malformed)?;
    let (words, body) = rest.split_once(';').ok_or_else(malformed)?;
    let body = body
        .trim()
        .strip_prefix("do ")
        .and_then(|body| body.trim_end().strip_suffix("done"))
        .ok_or_else(malformed)?;
    let literal = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    let words = words.split_whitespace().collect::<Vec<_>>();
    if !literal(name)
        || name.contains(['-', '.'])
        || words.is_empty()
        || !words.iter().all(|word| literal(word))
        || body.contains(['`', '<'])
    {
        return Err(malformed());
    }
    let mut commands = Vec::new();
    for word in words {
        for command in body.split(';') {
            let command = command.trim();
            let command = command
                .strip_suffix("|| exit 1")
                .map_or(command, str::trim_end);
            if command.is_empty() {
                continue;
            }
            if command.contains("||") || command.contains("&&") {
                return Err(malformed());
            }
            commands.push(substitute(command, name, word));
        }
    }
    Ok(commands)
}

/// Replaces the loop variable `$$NAME` or `$${NAME}` where it is a whole
/// shell word part, so `$$gen` does not match inside `$$generator`.
fn substitute(command: &str, name: &str, word: &str) -> String {
    let braced = format!("$${{{name}}}");
    let plain = format!("$${name}");
    let mut out = String::with_capacity(command.len());
    let mut rest = command;
    while let Some(position) = rest.find("$$") {
        out.push_str(&rest[..position]);
        let tail = &rest[position..];
        if let Some(after) = tail.strip_prefix(braced.as_str()) {
            out.push_str(word);
            rest = after;
        } else if let Some(after) = tail.strip_prefix(plain.as_str()).filter(|after| {
            !after
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        }) {
            out.push_str(word);
            rest = after;
        } else {
            out.push_str("$$");
            rest = &tail[2..];
        }
    }
    out.push_str(rest);
    out
}

fn named_jobs<'a>(
    mut words: impl Iterator<Item = &'a str>,
    ctx: &MakeExprContext<'_>,
    jobs: &mut Vec<PythonGeneratorJob>,
    inputs: &mut BTreeSet<String>,
) -> Result<(), String> {
    let script = crate::evaluate_make_expr(words.next().ok_or("missing script")?, ctx)
        .map_err(|e| e.to_string())?;
    let script = relative(&script, SOURCE_ROOT)?;
    if script.strip_suffix(".py").is_none() {
        return Err("invalid generator".into());
    }
    let mut words = words.collect::<Vec<_>>();
    // `> FILE` publishes the generator's standard output as one product.
    let stdout = match words.iter().position(|word| *word == ">") {
        Some(position) => {
            let [target] = &words[position + 1..] else {
                return Err(format!("{script}: unsupported stdout redirection"));
            };
            let value = crate::evaluate_make_expr(target.trim_matches('"'), ctx)
                .map_err(|e| e.to_string())?;
            let output = relative(&value, BUILD_ROOT)?.to_owned();
            words.truncate(position);
            Some(output)
        }
        None => None,
    };
    if words.iter().any(|word| word.contains(['>', '<', '|'])) {
        return Err(format!("{script}: unsupported shell redirection"));
    }
    let mode = if stdout.is_some() {
        "python-stdout"
    } else {
        "python-products"
    };
    let mut args = vec![mode.to_owned()];
    let mut outputs = Vec::new();
    for token in words {
        let raw = token.trim_matches('"');
        let value = if raw == "$$VK_XML" {
            format!("{SOURCE_ROOT}/src/vulkan/registry/vk.xml")
        } else {
            crate::evaluate_make_expr(raw, ctx).map_err(|e| e.to_string())?
        };
        if value.starts_with(BUILD_ROOT) {
            let output = relative(&value, BUILD_ROOT)?;
            let name = output.rsplit('/').next().ok_or("missing product")?;
            args.push(format!("@PRODUCT:{name}"));
            outputs.push(output.to_owned());
        } else if value.starts_with(SOURCE_ROOT) {
            let path = relative(&value, SOURCE_ROOT)?;
            if args.last().map(String::as_str) != Some("--import-path") {
                inputs.insert(path.into());
            }
            args.push(value);
        } else if value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            args.push(value);
        } else {
            return Err(format!("unsupported generator argument {token}"));
        }
    }
    if let Some(output) = stdout {
        if !outputs.is_empty() {
            return Err(format!("{script}: stdout and named products mixed"));
        }
        let mut product = job(script, &output, &[]);
        product.arguments = args;
        jobs.push(product);
        return Ok(());
    }
    if outputs.is_empty() {
        return Err(format!("{script}: missing generator output"));
    }
    for output in outputs {
        let mut product = job(script, &output, &[]);
        product.arguments.clone_from(&args);
        jobs.push(product);
        if let Some(dir) = output.strip_suffix("/driconf_static.h") {
            jobs.push(job(
                script,
                &format!("{dir}/git_sha1.h"),
                &["mesa-git-sha1"],
            ));
        }
    }
    Ok(())
}

// The reviewed shell loop selects the previous class with the same low
// byte, in manifest order. The inventory, not this adapter, owns the list.
fn class_jobs(
    sources: &[String],
    jobs: &mut Vec<PythonGeneratorJob>,
    inputs: &mut BTreeSet<String>,
    version: &str,
) -> Result<(), String> {
    let dir = "src/nouveau/headers";
    let prefix = format!("{BUILD_ROOT}/{dir}/nv_push_");
    let classes = sources
        .iter()
        .filter_map(|s| s.strip_prefix(&prefix))
        .collect::<Vec<_>>();
    if classes.is_empty() {
        return Err("missing class inventory".into());
    }
    for path in ["meson.build", "util.py"] {
        inputs.insert(format!("{dir}/{path}"));
    }
    let mut previous = BTreeMap::new();
    for &class in &classes {
        let digits = class
            .strip_prefix("cl")
            .filter(|s| s.len() >= 2 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("invalid class")?;
        let input = format!("{dir}/nvidia/classes/{class}.h");
        inputs.insert(input.clone());
        let mut args = vec![
            "python-products".into(),
            "--in-h".into(),
            format!("{SOURCE_ROOT}/{input}"),
        ];
        if let Some(prev) = previous.insert(&digits[digits.len() - 2..], input) {
            args.extend(["--prev-in-h".into(), format!("{SOURCE_ROOT}/{prev}")]);
        }
        for ext in ["h", "c"] {
            args.extend([
                format!("--out-{ext}"),
                format!("@PRODUCT:nv_push_{class}.{ext}"),
            ]);
        }
        for ext in ["h", "c"] {
            let mut product = job(
                &format!("{dir}/class_parser.py"),
                &format!("{dir}/nv_push_{class}.{ext}"),
                &[],
            );
            product.arguments.clone_from(&args);
            jobs.push(product);
        }
    }
    jobs.push(job(
        &format!("{dir}/nv_push_class_dump_h.py"),
        &format!("{dir}/nv_push_class_dump.h"),
        &[
            "python-output",
            "--classes",
            &classes.join(" "),
            "--out-h",
            "@OUTPUT@",
        ],
    ));
    let rust = "src/nouveau/vulkan/rust";
    inputs.insert(format!("{rust}/cbindgen.toml"));
    jobs.push(job(
        &format!("{rust}/lib.rs"),
        "src/nouveau/vulkan/nvk_rust.h",
        &["cbindgen", version],
    ));
    Ok(())
}

/// The exact Make rule imports nir_algebraic from the same archive.
/// Preserve the resolved owner and file edges while providing the verified
/// private Python dependencies used by the other NIR generators.
pub fn nir_group(
    rule: &crate::graph::ResolvedScriptOutput,
    fetches: &[FetchDecl],
) -> Option<Result<PythonOutputsDecl, String>> {
    let script = "src/nouveau/compiler/nak_nir_algebraic.py";
    if rule.script != format!("{SOURCE_ROOT}/{script}") {
        return None;
    }
    Some((|| {
        let product = "src/nouveau/compiler/nak_nir_algebraic.c";
        let directory = BUILD_ROOT.replace("${AROS_BUILD_DIR}", "${CMAKE_BINARY_DIR}");
        let output = format!("{directory}/{product}");
        let nir = format!("{SOURCE_ROOT}/src/compiler/nir");
        if rule.stdout
            || rule.working_directory.is_some()
            || rule.outputs != [output.as_str()]
            || rule.dependency_targets != ["mesa3d-fetch"]
            || rule.depends != [rule.script.as_str()]
            || rule.arguments != ["-p", &nir, "--out", &output]
        {
            return Err("unsupported NIR generator recipe or prerequisites".to_owned());
        }
        let jobs = vec![job(
            script,
            product,
            &["python-output", "-p", &nir, "--out", "@OUTPUT@"],
        )];
        let mut group = generator_group(
            &rule.owner,
            Path::new("workbench/libs/mesa/libnak").into(),
            jobs,
            fetches,
        )?;
        group
            .source_inputs
            .push("src/compiler/nir/nir_algebraic.py".into());
        group.consumers.clone_from(&rule.consumers);
        Ok(group)
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{dirs, root, target_context};

    #[test]
    fn nir_adapter_keeps_exact_owner_and_refuses_missing_packages_and_extra_inputs() {
        let mut target = target_context("x86_64", "pc", "");
        target.mesa_version = Some(super::super::VERSION.into());
        let fetches = super::super::reviewed_fetches(
            &root(),
            Path::new("workbench/libs/mesa"),
            Some(&target),
        )
        .unwrap()
        .unwrap();
        let script = format!("{SOURCE_ROOT}/src/nouveau/compiler/nak_nir_algebraic.py");
        let output = format!("{BUILD_ROOT}/src/nouveau/compiler/nak_nir_algebraic.c")
            .replace("${AROS_BUILD_DIR}", "${CMAKE_BINARY_DIR}");
        let mut rule = crate::graph::ResolvedScriptOutput {
            owner: "gen".into(),
            script: script.clone(),
            arguments: vec![
                "-p".into(),
                format!("{SOURCE_ROOT}/src/compiler/nir"),
                "--out".into(),
                output.clone(),
            ],
            outputs: vec![output],
            depends: vec![script],
            stdout: false,
            working_directory: None,
            dependency_targets: vec!["mesa3d-fetch".into()],
            consumers: vec!["consumer".into()],
        };
        let group = nir_group(&rule, &fetches).unwrap().unwrap();
        assert_eq!(group.owner, rule.owner);
        assert_eq!(group.consumers, rule.consumers);
        assert_eq!(group.python_packages.len(), 2);
        assert!(nir_group(&rule, &fetches[..1]).unwrap().is_err());
        rule.depends.push("additional".into());
        assert!(nir_group(&rule, &fetches).unwrap().is_err());
    }

    #[test]
    fn class_jobs_use_only_the_latest_preceding_same_engine() {
        let sources = ["cl01af", "cl02be", "cl03af", "cl04af"]
            .map(|s| format!("{BUILD_ROOT}/src/nouveau/headers/nv_push_{s}"));
        let mut jobs = Vec::new();
        let mut inputs = BTreeSet::new();
        class_jobs(&sources, &mut jobs, &mut inputs, "0.29.4").unwrap();
        assert_eq!(jobs.len(), 10);
        let prev = |index: usize| {
            jobs[index]
                .arguments
                .windows(2)
                .find(|a| a[0] == "--prev-in-h")
                .map(|a| a[1].rsplit('/').next().unwrap())
        };
        assert_eq!(prev(2), None);
        assert_eq!(prev(4), Some("cl01af.h"));
        assert_eq!(prev(7), Some("cl03af.h"));
        assert!(jobs[8]
            .arguments
            .contains(&"cl01af cl02be cl03af cl04af".to_owned()));
        assert!(class_jobs(&[], &mut jobs, &mut inputs, "0.29.4").is_err());
    }

    #[test]
    fn named_jobs_preserve_output_siblings_and_reject_unowned_paths() {
        let vars = dirs();
        let root = root();
        let (scope, _) = crate::make_vars::collect_port_scope(
            "src := $(PORTSDIR)/mesa/mesa-26.3.0\nout := $(GENDIR)/workbench/libs/mesa/26.3.0\n",
            &target_context("x86_64", "pc", ""),
            &vars,
        );
        let ctx = MakeExprContext::new(&scope, &vars, usize::MAX, &root, Path::new(""))
            .without_filesystem();
        let mut jobs = Vec::new();
        let mut inputs = BTreeSet::new();
        let line = "$(src)/gen.py --out-c $(out)/a.c --out-h $(out)/a.h --out-d $(out)/b.h";
        named_jobs(line.split_whitespace(), &ctx, &mut jobs, &mut inputs).unwrap();
        assert_eq!(
            jobs.iter().map(|j| j.output.as_str()).collect::<Vec<_>>(),
            ["a.c", "a.h", "b.h"]
        );
        assert!(jobs.iter().all(|j| j.arguments == jobs[0].arguments));
        for bad in [
            line.replace("$(src)", "/tmp"),
            line.replace("$(out)", "/tmp"),
            line.replace("a.c", "../a.c"),
        ] {
            assert!(
                named_jobs(bad.split_whitespace(), &ctx, &mut Vec::new(), &mut inputs).is_err()
            );
        }
    }

    #[test]
    fn recipe_commands_expand_literal_loops_and_reject_other_shell() {
        let line = "\t@for gen in gfx11 gfx12 ; do python3 a.py $$gen x > o_$$gen.h || exit 1 ; python3 b.py $${gen} $$generator > p_$$gen.c || exit 1 ; done";
        assert_eq!(
            recipe_commands(line).unwrap(),
            [
                "python3 a.py gfx11 x > o_gfx11.h",
                "python3 b.py gfx11 $$generator > p_gfx11.c",
                "python3 a.py gfx12 x > o_gfx12.h",
                "python3 b.py gfx12 $$generator > p_gfx12.c",
            ]
        );
        assert_eq!(
            recipe_commands("\t@A=1 && @python3 a.py").unwrap(),
            ["A=1", "python3 a.py"]
        );
        for bad in [
            "\tfor gen in ; do python3 a.py ; done",
            "\tfor gen in $(LIST) ; do python3 a.py ; done",
            "\tfor gen in a ; do python3 a.py < in ; done",
            "\tfor gen in a ; do python3 a.py && python3 b.py ; done",
            "\tfor gen in a ; do python3 a.py || true ; done",
            "\tfor gen in a ; python3 a.py",
        ] {
            assert!(recipe_commands(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn named_jobs_publish_a_stdout_redirection_as_one_product() {
        let vars = dirs();
        let root = root();
        let (scope, _) = crate::make_vars::collect_port_scope(
            "src := $(PORTSDIR)/mesa/mesa-26.3.0\nout := $(GENDIR)/workbench/libs/mesa/26.3.0\n",
            &target_context("x86_64", "pc", ""),
            &vars,
        );
        let ctx = MakeExprContext::new(&scope, &vars, usize::MAX, &root, Path::new(""))
            .without_filesystem();
        let mut jobs = Vec::new();
        let mut inputs = BTreeSet::new();
        let line = "$(src)/gen.py $(src)/a.json --guard A_H > $(out)/src/a.h";
        named_jobs(line.split_whitespace(), &ctx, &mut jobs, &mut inputs).unwrap();
        let [job] = jobs.as_slice() else {
            panic!("expected one job, got {jobs:?}");
        };
        assert_eq!(job.output, "src/a.h");
        assert_eq!(job.arguments[0], "python-stdout");
        assert_eq!(job.arguments.len(), 4);
        assert!(inputs.contains("a.json"));
        for bad in [
            line.replace("> $(out)/src/a.h", "> /tmp/a.h"),
            line.replace("> $(out)/src/a.h", "> $(out)/a.h $(out)/b.h"),
            line.replace("--guard A_H", "--out-c $(out)/a.c"),
            line.replace("--guard A_H", "2>err"),
        ] {
            assert!(
                named_jobs(bad.split_whitespace(), &ctx, &mut Vec::new(), &mut inputs).is_err(),
                "{bad}"
            );
        }
    }
}
