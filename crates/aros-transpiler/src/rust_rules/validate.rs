//! Check output ownership before exposing a file as an archive provider.
use super::{generated, Inventory, Plan, Rule, GEN, PORTS};
use std::collections::{BTreeMap, BTreeSet};

fn option<'a>(cmd: &'a [String], key: &str) -> Option<&'a str> {
    let mut values = cmd.windows(2).filter(|pair| pair[0] == key);
    let value = &values.next()?[1];
    values.next().is_none().then_some(value)
}

fn safe(value: &str) -> bool {
    let mut text = value.to_owned();
    for var in ["AROS_BUILD_DIR", "AROS_PORTS_DIR", "AROS_SOURCE_DIR"] {
        text = text.replace(&format!("${{{var}}}"), "root");
    }
    !text.contains(['$', '\n', '\r', '\0', '`']) && !text.split('/').any(|p| p == "..")
}

fn archive_source(rule: &Rule) -> Option<&str> {
    let [cmd] = rule.commands.as_slice() else {
        return None;
    };
    let [tool, source, dest] = cmd.as_slice() else {
        return None;
    };
    (tool == "@COPY@"
        && rule.inputs == [source.as_str()]
        && rule.outputs == [dest.as_str()]
        && source.rsplit_once('/')?.1 == dest.rsplit_once('/')?.1)
        .then_some(source)
}

fn rustc(cmd: &[String], output: &str, triple: &str) -> bool {
    if option(cmd, "-o") != Some(output)
        || cmd.last().is_none_or(|s| s.strip_suffix(".rs").is_none())
    {
        return false;
    }
    let target = option(cmd, "--target");
    if target.is_none() && cmd.iter().any(|arg| arg == "--target") {
        return false;
    }
    match option(cmd, "--crate-type") {
        Some("staticlib") if output.strip_suffix(".a").is_some() && target == Some(triple) => {}
        Some("rlib")
            if output.strip_suffix(".rlib").is_some() && target.is_none_or(|t| t == triple) => {}
        Some("proc-macro") if output.ends_with(".@DYLIB@") && target.is_none() => {}
        _ => return false,
    }
    let mut args = cmd[1..cmd.len() - 1].iter();
    while let Some(flag) = args.next() {
        if flag == "-O" {
            continue;
        }
        if flag.starts_with("--remap-path-prefix=") {
            continue;
        }
        let Some(value) = args.next() else {
            return false;
        };
        let allowed = match flag.as_str() {
            "--edition" | "--crate-name" | "--crate-type" | "-A" | "--cap-lints" => {
                crate::dirs::literal_path_component(value)
            }
            "--target" => value == triple,
            "-C" => {
                value == "panic=abort"
                    || value
                        .strip_prefix("linker=@CROSS@/bin/")
                        .is_some_and(crate::dirs::literal_path_component)
            }
            "--cfg" => !value.contains([';', ' ']),
            "-o" => value == output,
            "-L" => value.strip_prefix("dependency=").is_some_and(generated),
            "--extern" => value
                .split_once('=')
                .is_some_and(|(_, path)| generated(path)),
            _ => false,
        };
        if !allowed {
            return false;
        }
    }
    true
}

impl Plan {
    pub(super) fn validate(&mut self, inv: &Inventory<'_>) -> Result<(), String> {
        let mut producers = BTreeMap::new();
        for (i, r) in self.rules.iter_mut().enumerate() {
            let dest = &r.outputs[0];
            let dir = dest.rsplit_once('/').ok_or(dest)?.0;
            if !r
                .outputs
                .iter()
                .all(|s| generated(s) && s.rsplit_once('/').is_some_and(|(d, _)| d == dir))
            {
                return Err(format!("invalid sibling products for {dest}"));
            }
            for cmd in &r.commands {
                let Some(tool) = cmd.first() else {
                    return Err("empty recipe".into());
                };
                if !cmd.iter().all(|s| safe(s)) {
                    return Err(format!("unsafe arguments for {dest}"));
                }
                match tool.as_str() {
                    "@CROSS@/bin/rustc"
                        if r.outputs.len() == 1 && rustc(cmd, dest, &self.triple) =>
                    {
                        let src = cmd.last().unwrap();
                        if !r.inputs.contains(src) {
                            r.inputs.push(src.clone());
                        }
                        for pair in cmd.windows(2).filter(|pair| pair[0] == "--extern") {
                            let (_, file) = pair[1].split_once('=').ok_or(dest)?;
                            if !r.inputs.iter().any(|f| f == file) {
                                r.inputs.push(file.into());
                            }
                        }
                    }
                    "@COPY@" if archive_source(r).is_some() => {}
                    "@COPY@" if cmd.len() == 3 && cmd[2] == format!("{dir}/") => {
                        let prefix = cmd[1].strip_suffix("*.rs").ok_or(dest)?;
                        for f in &r.inputs {
                            if let Some(leaf) = f
                                .strip_prefix(prefix)
                                .filter(|f| f.strip_suffix(".rs").is_some())
                            {
                                let copy = format!("{dir}/{leaf}");
                                if !r.outputs.contains(&copy) {
                                    r.byproducts.push(copy);
                                }
                            }
                        }
                        if r.byproducts.is_empty() {
                            return Err(cmd[1].clone());
                        }
                    }
                    "@BINDGEN@"
                        if option(cmd, "-o") == Some(dest)
                            && cmd.ends_with(&["--".into(), "@CLANG@".into()]) =>
                    {
                        if let Some(wrapper) = option(cmd, "--wrap-static-fns-path") {
                            if r.outputs.get(1) != Some(&format!("{wrapper}.c"))
                                || !cmd.iter().any(|a| a == "--wrap-static-fns")
                            {
                                return Err(dest.clone());
                            }
                        } else if r.outputs.len() != 1 {
                            return Err(dest.clone());
                        }
                    }
                    "@CROSS@/bin/cbindgen"
                        if r.outputs.len() == 1
                            && option(cmd, "--output") == Some(dest)
                            && cmd.last().is_some_and(|f| r.inputs.contains(f)) => {}
                    "@SCRIPT@"
                        if cmd.len() == 8
                            && cmd[1] == r.inputs[0]
                            && cmd[1].starts_with("${AROS_SOURCE_DIR}/")
                            && cmd[1].strip_suffix(".sh").is_some()
                            && cmd[3] == dir
                            && cmd[4] == "@PYTHON@"
                            && cmd[5].starts_with("@BINDGEN@ ")
                            && !cmd[5].contains([';', '&', '|', '<', '>'])
                            && cmd[6] == "--"
                            && cmd[7] == "@CLANG@" => {}
                    "@PYTHON@"
                        if cmd.get(1).is_some_and(|f| {
                            f.strip_suffix(".py").is_some() && r.inputs.contains(f)
                        }) =>
                    {
                        for pair in cmd.windows(2).filter(|p| p[0].starts_with("--out")) {
                            let f = &pair[1];
                            if !generated(f) || f.rsplit_once('/').is_none_or(|(d, _)| d != dir) {
                                return Err(f.clone());
                            }
                            if !r.outputs.contains(f) {
                                r.byproducts.push(f.clone());
                            }
                        }
                        if !r.outputs.iter().all(|o| {
                            r.commands.iter().any(|c| {
                                c.windows(2)
                                    .any(|p| p[0].starts_with("--out") && p[1] == *o)
                            })
                        }) {
                            return Err(dest.clone());
                        }
                    }
                    _ => return Err(format!("unsupported {tool} rule for {dest}")),
                }
            }
            for out in r.outputs.iter().chain(&r.byproducts) {
                if !generated(out) || producers.insert(out.clone(), i).is_some() {
                    return Err(format!("ambiguous output {out}"));
                }
            }
        }
        let mut pending = BTreeMap::new();
        for (i, r) in self.rules.iter().enumerate() {
            let mut edges = BTreeSet::new();
            for f in &r.inputs {
                if f.starts_with(GEN) {
                    edges.insert(
                        *producers
                            .get(f)
                            .ok_or_else(|| format!("unowned prerequisite {f}"))?,
                    );
                } else if !(inv.verify_input(f)
                    || (f.starts_with(PORTS)
                        && self.fetches.iter().any(|fetch| {
                            f == &format!("{}/{}/src/lib.rs", fetch.destination, fetch.archive)
                        })))
                {
                    return Err(format!("unverified source {f}"));
                }
            }
            pending.insert(i, edges);
        }
        while !pending.is_empty() {
            let Some((&leaf, _)) = pending.iter().find(|(_, edges)| edges.is_empty()) else {
                return Err("cyclic Rust rules".into());
            };
            pending.remove(&leaf);
            for edges in pending.values_mut() {
                edges.remove(&leaf);
            }
        }
        let mut seen = BTreeSet::new();
        for file in self.archives.values() {
            let source = archive_source(&self.rules[producers[file]]).ok_or(file)?;
            let rule = &self.rules[*producers.get(source).ok_or(source)?];
            if !seen.insert(file)
                || !file
                    .rsplit_once('/')
                    .is_some_and(|(_, name)| name.starts_with("lib") && name.len() > 5)
                || rule.commands.len() != 1
                || option(&rule.commands[0], "--crate-type") != Some("staticlib")
            {
                return Err(format!("no unique rustc staticlib for {file}"));
            }
        }
        Ok(())
    }
}
