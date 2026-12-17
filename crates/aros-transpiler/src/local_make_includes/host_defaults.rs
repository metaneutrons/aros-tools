//! Isolate an optional host discovery default from source inventory.
//! Never execute the command or supply its value to another declaration.
use super::{assignment, strip_make_comment};
use std::collections::BTreeSet;

pub(super) struct Projection {
    pub body: String,
    affected: BTreeSet<String>,
}

impl Projection {
    pub fn isolated(&self, expanded: &str) -> bool {
        let Some((before, after)) = expanded.split_once(&self.body) else {
            return false;
        };
        let clean = |text: &str| {
            !text.contains("$($")
                && !text.contains("${$")
                && self.affected.iter().all(|name| !text.contains(name))
        };
        clean(before) && clean(after)
    }
}

pub(super) fn project(body: &str) -> Option<Projection> {
    let mut lines: Vec<_> = body.lines().collect();
    let mut offsets = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains("$(shell "));
    let (at, line) = offsets.next()?;
    if offsets.next().is_some() || line.starts_with('\t') || line.ends_with('\\') {
        return None;
    }
    let (key, rhs) = assignment(line.trim())?;
    if line.split_once(":=")?.0.trim() != key
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !rhs.starts_with("$(shell ")
        || rhs[8..].contains("$(")
        || rhs.contains("${")
        || crate::make_expr::reference_end(rhs, 0).ok()? + 1 != rhs.len()
        || lines.get(at.checked_sub(1)?)?.trim() != format!("ifeq ($({key}),)")
        || lines.get(at + 1)?.trim() != "endif"
    {
        return None;
    }

    // Compute the transitive consumers, including assignments in a conditional
    // controlled by the probe. Do not guess through further includes.
    let mut affected = BTreeSet::from([key.to_owned()]);
    let joined = crate::parser::join_continuations(body);
    for _ in 0..32 {
        let before = affected.len();
        let mut guards = Vec::new();
        for line in joined.lines() {
            let text = strip_make_comment(line).trim();
            if text.is_empty() {
                continue;
            }
            if super::parse_include_directive(text).is_some()
                || text.contains("$($")
                || text.contains("${$")
            {
                return None;
            }
            // Bare names in ifdef/ifndef and nested function arguments count too.
            let used = text
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|word| affected.contains(word));
            if let Some((name, _)) = assignment(text) {
                if used || guards.contains(&true) {
                    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                        return None;
                    }
                    affected.insert(name.to_owned());
                }
            } else if text == "endif" {
                guards.pop()?;
            } else if text.starts_with("else") {
                *guards.last_mut()? |= used;
            } else if text.starts_with("if") {
                guards.push(used);
            } else {
                return None;
            }
        }
        if affected.len() == before {
            if !guards.is_empty() || affected.iter().any(|name| name.starts_with("USER_")) {
                return None;
            }
            lines[at] = "# Unconsumed host discovery omitted from source inventory";
            return Some(Projection {
                body: lines.join("\n") + "\n",
                affected,
            });
        }
    }
    None
}
