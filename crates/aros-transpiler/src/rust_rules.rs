//! Translate explicit rustc file rules. Only named tools and declared
//! output paths are admitted. Make command text is never run by a shell.
use crate::{
    MakeExprContext, ast::TargetDefinition, collector::port_inventory::Inventory,
    evaluate_make_expr, evaluate_make_list, make_vars::ConditionalTruth,
};
mod crates;
mod validate;
use std::collections::{BTreeMap, BTreeSet};

const GEN: &str = "${AROS_BUILD_DIR}/gen/";
const PORTS: &str = "${AROS_PORTS_DIR}/";

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub fetches: Vec<crate::fetch::FetchDecl>,
    pub(crate) rules: Vec<Rule>,
    pub(crate) archives: BTreeMap<String, String>,
    pub(crate) aggregates: BTreeMap<String, Vec<String>>,
    pub(crate) versions: BTreeMap<String, String>,
    pub(crate) triple: String,
    pub(crate) flags: Vec<String>,
    pub(crate) prerequisites: BTreeSet<String>,
}
#[derive(Debug, Clone)]
pub(crate) struct Rule {
    pub outputs: Vec<String>,
    pub byproducts: Vec<String>,
    pub inputs: Vec<String>,
    pub commands: Vec<Vec<String>>,
}
impl Plan {
    pub(crate) fn produces(&self, path: &str) -> bool {
        self.rules
            .iter()
            .any(|r| r.outputs.iter().any(|o| o == path))
    }

    pub(crate) fn bind(&mut self, targets: &mut Vec<TargetDefinition>) {
        let Some(template) = targets.first().cloned() else {
            return;
        };
        self.flags
            .extend(template.defines.iter().map(|d| format!("-D{d}")));
        self.flags
            .extend(template.include_dirs.iter().map(|d| format!("-I{d}")));
        for (owner, file) in &self.archives {
            let (dir, leaf) = file.rsplit_once('/').unwrap();
            let name = leaf
                .strip_prefix("lib")
                .unwrap()
                .strip_suffix(".a")
                .unwrap();
            let mut provider = template.clone();
            provider.mmake_name.clone_from(owner);
            name.clone_into(&mut provider.target_name);
            provider.source_files.clear();
            provider.include_dirs.clear();
            provider.quote_include_dirs.clear();
            provider.late_include_dirs.clear();
            provider.defines.clear();
            provider.compile_options.clear();
            provider.linklib_output_dir = Some(dir.to_owned());
            targets.push(provider);
        }
    }
}

fn generated(file: &str) -> bool {
    file.strip_prefix(GEN).is_some_and(|tail| {
        tail.replace("@DYLIB@", "so")
            .split('/')
            .all(crate::dirs::literal_path_component)
    })
}

pub(crate) fn collect(
    inv: &Inventory<'_>,
    target: &crate::TargetContext,
) -> Result<Option<Plan>, String> {
    if !inv.joined.contains("--crate-type staticlib") {
        return Ok(None);
    }
    let raw = |key: &str| inv.scope.raw_at(key, usize::MAX);
    let triple = raw("RUST_TARGET_TRIPLE")
        .filter(|s| crate::dirs::literal_path_component(s))
        .ok_or("no selected Rust target")?;
    let mut plan = Plan {
        triple,
        ..Plan::default()
    };
    // An omitted release selector takes the native default from rust.cfg.
    let mut configured = target.clone();
    configured.target_rust_ver.get_or_insert_with(String::new);
    let config = crate::make_vars::collect_vars_with_context(inv.joined, &configured);
    for key in [
        "RUST_BINDGEN_VERSION",
        "RUST_CBINDGEN_VERSION",
        "RUST_VERSION",
    ] {
        if key != "RUST_VERSION" && !inv.joined.contains(key) {
            continue;
        }
        let v = config.raw_at(key, usize::MAX).ok_or(key)?;
        if v.split('.').count() != 3 || !v.split('.').all(|part| part.parse::<u32>().is_ok()) {
            return Err(key.to_owned());
        }
        plan.versions.insert(key.to_owned(), v);
    }
    let lookup = |key: &str| match key {
        "CROSSTOOLSDIR" => Some("@CROSS@".into()),
        "PORTSSOURCEDIR" => Some("@CACHE@".into()),
        "TARGET_ISA_CFLAGS" => Some("@ISA@".into()),
        "AROS_INCLUDES" => Some("@SDK@".into()),
        "PYTHON" => Some("@PYTHON@".into()),
        "CP" => Some("@COPY@".into()),
        "SHELL" => Some("@SCRIPT@".into()),
        _ => None,
    };
    let ctx = MakeExprContext::new(inv.scope, inv.dirs, usize::MAX, inv.root, inv.rel_dir)
        .with_lookup(&lookup);
    let expand = |s: &str| evaluate_make_expr(s, &ctx).map_err(|e| format!("{s}: {e}"));
    let mut clang_flags = None;
    let lines = inv.joined.lines().collect::<Vec<_>>();
    let mut providers = BTreeSet::new();
    let mut aliases = BTreeMap::new();
    let mut clang = None;
    for (i, line) in lines.iter().enumerate() {
        if inv.states.get(i) != Some(&ConditionalTruth::True) || line.starts_with(['#', '\t']) {
            continue;
        }
        if let Some((key, value)) = line.split_once(":=") {
            if key.trim() == "RUST_BINDGEN_CLANG_ARGS" {
                let text = value.replace("$(RUST_CLANG_RESOURCE_INC)", "@RESOURCE@");
                let flags =
                    evaluate_make_list(&text, &ctx).map_err(|e| format!("bindgen flags: {e}"))?;
                if clang_flags.replace(flags).is_some() {
                    return Err("duplicate clang arguments".into());
                }
            }
            if value.trim() == "$(RUST_BINDGEN_CLANG_ARGS) $(USER_CPPFLAGS) $(USER_INCLUDES)" {
                clang = Some(format!("$({})", key.trim()));
            }
            continue;
        }
        let line = line.replace("$(RUST_HOST_DYLIB_EXT)", "@DYLIB@");
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        let lhs = lhs.trim();
        if lhs.is_empty() || lhs.contains('=') || rhs.trim().is_empty() {
            continue;
        }
        let cmds = lines[i + 1..]
            .iter()
            .take_while(|l| l.starts_with('\t'))
            .map(|l| l.trim())
            .filter(|s| !s.starts_with("%mkdir_q ") && !s.starts_with("$(Q)$(ECHO) "))
            .collect::<Vec<_>>();
        let inputs = evaluate_make_list(rhs, &ctx).map_err(|e| format!("inputs {rhs}: {e}"))?;
        if cmds.is_empty() && crate::dirs::literal_path_component(lhs) {
            if inputs.iter().all(|s| generated(s))
                && aliases.insert(lhs.to_owned(), inputs).is_some()
            {
                return Err(format!("ambiguous file aggregate {lhs}"));
            }
            continue;
        }
        if !lhs.starts_with("$(") || cmds.is_empty() {
            continue;
        }
        let outputs = evaluate_make_list(lhs, &ctx).map_err(|e| format!("outputs {lhs}: {e}"))?;
        if outputs.is_empty()
            || inputs.is_empty()
            || !outputs
                .iter()
                .all(|s| generated(s) && providers.insert(s.clone()))
        {
            return Err(format!("invalid outputs {outputs:?}"));
        }
        let mut commands = vec![];
        for cmd in cmds {
            let cmd = cmd
                .trim_start_matches('+')
                .strip_prefix("$(Q)")
                .ok_or(cmd)?;
            let cmd = if let Some((head, cleanup)) = cmd.split_once(" || ($(RM) ") {
                let files = cleanup.strip_suffix("; false)").ok_or(cmd)?;
                let files = if files == "$@" {
                    vec![outputs[0].clone()]
                } else {
                    evaluate_make_list(files, &ctx).map_err(|e| e.to_string())?
                };
                if files != outputs {
                    return Err(format!("cleanup does not match {lhs}"));
                }
                head
            } else {
                cmd
            };
            let mut text = cmd
                .replace("\\#", "#")
                .replace("$(RUST_HOST_DYLIB_EXT)", "@DYLIB@");
            if let Some(name) = &clang {
                text = text.replace(name, "@CLANG@");
            }
            let text = text.replace("$@", "@OUT@").replace("$<", "@FIRST@");
            if let Some(loop_body) = text.strip_prefix("$(FOR) ") {
                let (binding, run) = loop_body.split_once("; do").ok_or(cmd)?;
                let (name, values) = binding.split_once(" in ").ok_or(cmd)?;
                let (body, tail) = run.split_once("|| exit 1 ;").ok_or(cmd)?;
                if tail.trim() != "done" || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err(cmd.into());
                }
                for value in evaluate_make_list(values, &ctx).map_err(|e| e.to_string())? {
                    if !crate::dirs::literal_path_component(&value) {
                        return Err(value);
                    }
                    let mut args = vec![];
                    for word in body.split_whitespace() {
                        let word = word.replace(&format!("$${name}"), &value);
                        if word.contains('*') {
                            let files = evaluate_make_list(&format!("$(wildcard {word})"), &ctx)
                                .map_err(|e| e.to_string())?;
                            if files.is_empty() || !files.iter().all(|f| inputs.contains(f)) {
                                return Err(word);
                            }
                            args.extend(files);
                        } else {
                            args.push(expand(&word)?);
                        }
                    }
                    commands.push(args);
                }
                continue;
            }
            let mut expanded = expand(&text)?
                .replace("@OUT@", &outputs[0])
                .replace("@FIRST@", &inputs[0]);
            expanded =
                expanded.replace("LIBCLANG_PATH=@CROSS@/lib @CROSS@/bin/bindgen", "@BINDGEN@");
            let args = shlex::split(&expanded).ok_or("invalid quoting")?;
            commands.push(args);
        }
        plan.rules.push(Rule {
            outputs,
            inputs,
            commands,
            byproducts: vec![],
        });
    }
    for (owner, inputs) in aliases {
        if let [file] = inputs.as_slice()
            && file.strip_suffix(".a").is_some()
            && providers.contains(file)
        {
            plan.archives.insert(owner, file.clone());
            continue;
        }
        if inputs.iter().all(|f| providers.contains(f)) {
            plan.aggregates.insert(owner, inputs);
        }
    }
    if plan
        .rules
        .iter()
        .filter(|r| r.commands.iter().flatten().any(|a| a == "staticlib"))
        .count()
        != plan.archives.len()
    {
        return Err("unpublished or duplicate Rust archive".into());
    }
    if plan.archives.is_empty() {
        return Err("no archive providers".into());
    }
    // A final executable can depend on both a generator and its consumer.
    // Only the local MetaMake aggregate declares generator prerequisites.
    for line in inv.joined.lines() {
        let Some((_, rhs)) = line.strip_prefix("#MM ").and_then(|l| l.split_once(':')) else {
            continue;
        };
        let deps = rhs
            .split_whitespace()
            .filter(|d| *d != "#MM")
            .collect::<BTreeSet<_>>();
        if plan
            .archives
            .keys()
            .all(|owner| deps.contains(owner.as_str()))
        {
            plan.prerequisites
                .extend(deps.into_iter().map(str::to_owned));
        }
    }
    for tool in plan
        .rules
        .iter()
        .flat_map(|r| &r.commands)
        .filter_map(|cmd| cmd.first())
    {
        match tool.as_str() {
            "@BINDGEN@" | "@SCRIPT@"
                if !plan.versions.contains_key("RUST_BINDGEN_VERSION") || clang_flags.is_none() =>
            {
                return Err("missing bindgen contract".into());
            }
            "@CROSS@/bin/cbindgen" if !plan.versions.contains_key("RUST_CBINDGEN_VERSION") => {
                return Err("missing cbindgen contract".into());
            }
            _ => {}
        }
    }
    plan.flags = clang_flags.unwrap_or_default();
    if raw("RUST_CRATESDIR").is_some() {
        plan.fetches = crates::collect(&plan, inv, target)?;
    }
    plan.validate(inv)?;
    Ok(Some(plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const SAMPLE: &str = "RUST_TARGET_TRIPLE := sample-unknown-aros\n\
        RUST_VERSION := 1.2.3\n\
        DRIVER := $(CROSSTOOLSDIR)/bin/rustc\n\
        $(GENDIR)/private/libsample.a : $(SRCDIR)/sample.rs\n\
        \t+$(Q)$(DRIVER) --target $(RUST_TARGET_TRIPLE) --crate-type staticlib --crate-name sample -o $@ $<\n\
        publish : $(GENDIR)/public/libsample.a\n\
        $(GENDIR)/public/libsample.a : $(GENDIR)/private/libsample.a\n\
        \t$(Q)$(CP) $< $@\n";

    fn parse(body: &str) -> Result<Option<Plan>, String> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sample.rs"), "").unwrap();
        let dirs = crate::dirs::DirVars::load(dir.path());
        let target = crate::TargetContext::default();
        let (scope, states) = crate::make_vars::collect_port_scope(body, &target, &dirs);
        collect(
            &Inventory {
                joined: body,
                states: &states,
                scope: &scope,
                root: dir.path(),
                rel_dir: Path::new(""),
                dirs: &dirs,
                fetches: &[],
            },
            &target,
        )
    }

    #[test]
    fn copied_staticlib_requires_a_unique_target_compiler_and_declared_input() {
        let plan = parse(SAMPLE).unwrap().unwrap();
        assert_eq!(plan.archives["publish"], format!("{GEN}public/libsample.a"));
        assert_eq!(plan.rules.len(), 2);
        for bad in [
            SAMPLE.replace("--target $(RUST_TARGET_TRIPLE)", ""),
            SAMPLE.replace("--target $(RUST_TARGET_TRIPLE)", "--target wrong"),
            SAMPLE.replace("sample.rs", "missing.rs"),
            SAMPLE.replace("$(CP) $< $@", "$(CP) $@ $<"),
            SAMPLE.replace("$(CP) $< $@", "$(CP) $< $@ && true"),
            SAMPLE.replace("private/libsample.a", "../outside/libsample.a"),
            SAMPLE.replace("$(DRIVER) --target", "ar --target"),
            SAMPLE.replace(
                " -o $@",
                " --extern sample=$(GENDIR)/private/libsample.a -o $@",
            ),
            format!("{SAMPLE}publish : $(GENDIR)/public/libsample.a\n"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }
}
