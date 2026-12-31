//! Finite wildcard batches with copied cache prerequisites and literal side products.
use super::{HostCompilerRule, InputRoute, safe_relative_directory, safe_target_name, safe_token};
use crate::dirs::DirVars;
use std::{collections::BTreeMap, fmt::Write, path::Path};

#[derive(Debug, Clone)]
pub struct Batch {
    pub(crate) owner: String,
    directory: String,
    tool: String,
    flags: Vec<String>,
    cache: String,
    url: String,
    staged: String,
    products: Vec<Product>,
}
#[derive(Debug, Clone)]
struct Product {
    output: String,
    input: String,
    option: String,
    staged: bool,
}

/// The address from which the tool's Makefile loads `file` into the ports
/// sources, or an empty string if it has no such rule.
fn download_url(makefile: &str, file: &str) -> Result<String, String> {
    let target = format!("$(PORTSSOURCEDIR)/{file}");
    let mut lines = makefile.lines().skip_while(|line| {
        line.split_once(':')
            .is_none_or(|(name, _)| name.trim() != target)
    });
    if lines.next().is_none() {
        return Ok(String::new());
    }
    lines
        .take_while(|line| line.starts_with('\t'))
        .find_map(|line| line.trim().strip_prefix("@curl -o $@ "))
        .filter(|url| {
            url.strip_prefix("https://").is_some_and(|rest| {
                rest.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-+~%".contains(&b))
            })
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("unsupported download rule for {file}"))
}

fn path(value: &str) -> bool {
    value.split('/').all(safe_token)
}
fn destination(dirs: &DirVars, raw: &str) -> Result<String, String> {
    let resolved = dirs
        .expand(raw)
        .ok_or_else(|| format!("unknown batch destination {raw}"))?;
    if !resolved
        .strip_prefix("${AROS_BUILD_DIR}/")
        .is_some_and(path)
    {
        return Err(format!("invalid batch destination {resolved}"));
    }
    Ok(resolved)
}

const LOCAL: &str = "$(SRCDIR)/$(CURDIR)/";
const WILD: &str = "$(basename $(notdir $(call WILDCARD, $(SRCDIR)/$(CURDIR)/";

pub(crate) fn collect(
    content: &str,
    root: &Path,
    rel_dir: &Path,
    dirs: &DirVars,
) -> Result<Option<Batch>, String> {
    if !content.contains("$(PORTSSOURCEDIR)/%")
        || !(content.contains(WILD)
            || content.contains("$(addprefix ") && content.contains("$(addsuffix "))
    {
        return Ok(None);
    }
    let directory = safe_relative_directory(rel_dir)?;
    let source = super::read_source_file(root, &format!("{directory}/mmakefile.src"))?;
    parse(&source, root, directory, dirs).map(Some)
}

fn parse(source: &str, root: &Path, directory: String, dirs: &DirVars) -> Result<Batch, String> {
    let err = "unsupported host data batch";
    let mut vars = BTreeMap::new();
    let mut lines = source
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .peekable();
    if lines.next() != Some("include $(SRCDIR)/config/aros.cfg") {
        return Err(err.into());
    }
    while let Some((key, value)) = lines.peek().and_then(|line| line.split_once(":=")) {
        let key = key.trim();
        if !key.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
            || key.is_empty()
            || vars.insert(format!("$({key})"), value.trim()).is_some()
        {
            return Err(err.into());
        }
        lines.next();
    }
    let (quick, outputs) = lines.next().and_then(|l| l.split_once(" : ")).ok_or(err)?;
    let owner = quick
        .strip_suffix("-quick")
        .filter(|o| safe_target_name(o))
        .ok_or(err)?;
    if !source
        .lines()
        .any(|l| l.trim() == format!("#MM- {owner} : {quick}"))
    {
        return Err(err.into());
    }
    let mut outputs = outputs.split_whitespace();
    let group = outputs.next().ok_or(err)?;
    let (dest, tail) = vars
        .remove(group)
        .and_then(|v| v.strip_prefix("$(addprefix "))
        .and_then(|v| v.split_once("/,$(addsuffix "))
        .ok_or(err)?;
    let (suffix, names) = tail
        .strip_suffix("))")
        .and_then(|v| v.split_once(','))
        .ok_or(err)?;
    let (subdir, ext) = vars
        .remove(names)
        .and_then(|v| v.strip_prefix(WILD))
        .and_then(|v| v.strip_suffix(")))"))
        .and_then(|v| v.split_once("/*"))
        .ok_or(err)?;
    if !path(subdir)
        || ![ext, suffix]
            .iter()
            .all(|v| v.starts_with('.') && safe_token(v))
    {
        return Err(err.into());
    }
    let target = destination(dirs, vars.remove(dest).ok_or(err)?)?;
    let stage = lines.next().and_then(|l| l.strip_suffix(" :")).ok_or(err)?;
    let staging = vars
        .remove(stage)
        .filter(|s| s.starts_with("$(GENDIR)/"))
        .ok_or(err)?;
    let staged = destination(dirs, staging)?;
    if lines.next() != Some("%mkdirs_q $@") {
        return Err(err.into());
    }
    // The recipe may ask the tool's Makefile for a missing ports file. The
    // engine loads it from the address in that Makefile, see `download_url`.
    let fetch_pattern = format!("$(PORTSSOURCEDIR)/%{ext}");
    let fetching_tool = if lines
        .next_if_eq(&format!("{fetch_pattern} :").as_str())
        .is_some()
    {
        let tool = lines
            .next()
            .and_then(|l| l.strip_prefix("@$(MAKE) -C $(SRCDIR)/tools/"))
            .and_then(|l| l.strip_suffix(" SRCDIR=$(SRCDIR) TOP=$(TOP) $@"))
            .ok_or(err)?;
        lines.next_if_eq(&format!(".PRECIOUS : {fetch_pattern}").as_str());
        Some(tool)
    } else {
        None
    };
    if lines.next()
        != Some(&format!(
            "{stage}/%{ext} : $(PORTSSOURCEDIR)/%{ext} | {stage}"
        ))
        || lines.next() != Some("@$(CP) $< $@")
    {
        return Err(err.into());
    }
    let main = lines.peek().ok_or(err)?;
    let parts = main.split_whitespace().collect::<Vec<_>>();
    let [_, _, _, tool_ref, data, "|", _] = parts.as_slice() else {
        return Err(err.into());
    };
    let variable = tool_ref
        .strip_prefix("$(")
        .and_then(|v| v.strip_suffix(')'))
        .filter(|v| safe_target_name(v))
        .ok_or(err)?;
    let tool = variable.to_ascii_lowercase();
    if fetching_tool.is_some_and(|name| name != tool) {
        return Err(err.into());
    }
    let cache = data
        .strip_prefix(&format!("{stage}/"))
        .filter(|v| safe_token(v) && v.ends_with(ext))
        .ok_or(err)?;
    let mut products = vec![];
    for name in std::iter::once(group).chain(outputs) {
        let (lhs, rhs) = lines.next().and_then(|l| l.split_once(" : ")).ok_or(err)?;
        let (output, input) = if name == group {
            if lhs != format!("{dest}/%{suffix}") {
                return Err(err.into());
            }
            (format!("{target}/%{suffix}"), format!("{subdir}/%{ext}"))
        } else {
            if lhs != name {
                return Err(err.into());
            }
            let raw = vars.remove(name).ok_or(err)?;
            let output =
                if let Some(rest) = raw.strip_prefix(&format!("{dest}/")).filter(|s| path(s)) {
                    format!("{target}/{rest}")
                } else {
                    destination(dirs, raw)?
                };
            let input = rhs
                .split_whitespace()
                .next()
                .and_then(|s| s.strip_prefix(LOCAL))
                .unwrap_or("");
            if !input.is_empty() && !path(input) {
                return Err(err.into());
            }
            (output, input.to_owned())
        };
        let uses_data = rhs.split_whitespace().any(|s| s == *data);
        let mut deps = String::new();
        let mut args = String::new();
        if !input.is_empty() {
            write!(deps, "{LOCAL}{input} ").unwrap();
            args.push_str(" $<");
        }
        deps.push_str(tool_ref);
        if uses_data {
            write!(deps, " {data} | {dest}").unwrap();
            args.insert_str(0, &format!(" {stage}"));
        } else if lines.next() != Some("@$(MKDIR) -p $(dir $@)") {
            return Err(err.into());
        }
        if rhs != deps || lines.next() != Some("@$(ECHO) \"Generating $(notdir $@)\"") {
            return Err(err.into());
        }
        let option = lines
            .next()
            .and_then(|s| s.strip_prefix(&format!("@{tool_ref} ")))
            .and_then(|s| s.strip_suffix(&format!("{args} $@")))
            .filter(|s| safe_token(s) && s.starts_with('-'))
            .ok_or(err)?;
        products.push(Product {
            output,
            input,
            option: option.into(),
            staged: uses_data,
        });
    }
    if !vars.is_empty()
        || lines.next() != Some(&format!("%rule_makedirs dirs=\"{dest}\""))
        || lines.next() != Some("%common")
        || lines.next().is_some()
    {
        return Err(err.into());
    }
    let compiler = HostCompilerRule {
        variable: variable.into(),
        source: format!("tools/{tool}/{tool}.c"),
        recipe: format!("tools/{tool}/Makefile"),
    };
    let url = download_url(&super::read_source_file(root, &compiler.recipe)?, cache)?;
    let (_, flags) = compiler.resolve(root, InputRoute::CopyPattern)?;
    if flags.len() > 16
        || !flags
            .iter()
            .all(|f| aros_common::native_host_generator::compile_flag(f))
    {
        return Err("unsupported host C flags".into());
    }
    Ok(Batch {
        owner: owner.into(),
        directory,
        tool,
        flags,
        cache: cache.into(),
        url,
        staged,
        products,
    })
}

impl Batch {
    pub(crate) fn emit(&self, out: &mut String) {
        writeln!(
            out,
            "aros_host_data_batch({} \"${{AROS_SOURCE_DIR}}/{}\" {} \"{}\" {} \"{}\" \"{}\"",
            self.owner,
            self.directory,
            self.tool,
            self.staged,
            self.cache,
            self.url,
            self.flags.join(";")
        )
        .unwrap();
        for p in &self.products {
            writeln!(
                out,
                "  \"{}|{}|{}|{}\"",
                p.output, p.input, p.option, p.staged
            )
            .unwrap();
        }
        out.push_str(")\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_url_follows_the_rule_of_the_requested_file() {
        let makefile = "$(PORTSSOURCEDIR)/a.txt : | $(PORTSSOURCEDIR)\n\
                        \t@$(ECHO) \"Fetching\"\n\
                        \t@curl -o $@ https://example.org/x/a.txt\n\n\
                        $(PORTSSOURCEDIR)/b.txt :\n\
                        \t@curl -o $@ https://example.org/b.txt;touch\n\
                        $(PORTSSOURCEDIR)/c.txt :\n\n\
                        \t@curl -o $@ https://example.org/other\n";
        assert_eq!(
            download_url(makefile, "a.txt").unwrap(),
            "https://example.org/x/a.txt"
        );
        assert!(download_url(makefile, "b.txt").is_err());
        assert!(download_url(makefile, "c.txt").is_err());
        assert_eq!(download_url(makefile, "d.txt").unwrap(), "");
    }

    #[test]
    fn native_batch_preserves_pattern_and_rejects_unproven_recipes() {
        let Some(root) = std::env::var_os("AROS_TEST_SOURCE_ROOT") else {
            return;
        };
        let root = Path::new(&root);
        let dir = "workbench/locale/charsets";
        let source = std::fs::read_to_string(root.join(dir).join("mmakefile.src")).unwrap();
        let dirs = DirVars::load(root);
        let check = |s: &str| parse(s, root, dir.into(), &dirs);
        let batch = check(&source).unwrap();
        assert_eq!(batch.products.len(), 3);
        assert_eq!(
            batch.url,
            "https://www.unicode.org/Public/UCD/latest/ucd/UnicodeData.txt"
        );
        assert_eq!(
            batch.products[0].output,
            "${AROS_BUILD_DIR}/SYS/Locale/Charsets/%.ctbl"
        );
        assert_eq!(
            batch.products[2].output,
            "${AROS_BUILD_DIR}/SYS/Prefs/Env-Archive/SYS/charsets.prefs"
        );
        // Upstream added the fetching rule in 9c6b70d2b8. Both forms are valid.
        let staging = "$(UCD)/%.txt : $(PORTSSOURCEDIR)/%.txt | $(UCD)";
        let fetching = "$(PORTSSOURCEDIR)/%.txt :\n\
            \t@$(MAKE) -C $(SRCDIR)/tools/genctbl SRCDIR=$(SRCDIR) TOP=$(TOP) $@\n";
        let precious = ".PRECIOUS : $(PORTSSOURCEDIR)/%.txt\n";
        let plain = source.replace(fetching, "").replace(precious, "");
        let emitted = |s: &str| {
            let mut out = String::new();
            check(s).unwrap().emit(&mut out);
            out
        };
        let extended = plain.replace(staging, &format!("{fetching}{precious}{staging}"));
        assert_ne!(extended, plain);
        assert_eq!(emitted(&plain), emitted(&extended));
        for (from, to) in [
            ("tools/genctbl", "tools/other"),
            ("$(TOP) $@", "$(TOP) all"),
        ] {
            assert!(check(&extended.replacen(from, to, 1)).is_err(), "{from}");
        }
        for (from, to) in [
            ("$(CP) $< $@", "$(CP) other $@"),
            ("$(GENDIR)/ucd", "$(GENDIR)/../bad"),
            ("--emit-prefs", "--emit-prefs;bad"),
            ("$(GENCTBL) $(UCD)/UnicodeData.txt", "$(GENCTBL)"),
            ("mappings/*.txt", "elsewhere/*.txt"),
        ] {
            assert!(check(&source.replace(from, to)).is_err(), "{from}");
        }
    }
}
