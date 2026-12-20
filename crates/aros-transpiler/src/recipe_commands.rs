//! Shell forms accepted in reviewed generator recipes.
//!
//! A recipe line is never passed to a shell. It is split into the commands a
//! shell would run, so a caller can match each Python call against its
//! closed contract. Only `&&` chains, a leading `cd DIR` and literal `for`
//! loops are understood.

/// Splits one recipe line into its commands. A line is either an `&&` chain
/// or one literal loop `for NAME in WORD... ; do COMMAND ; ... done`, whose
/// body is expanded once per word with `$$NAME` replaced. A trailing
/// `|| exit 1` only restates Make's failure rule and is dropped.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    let line = line.trim().trim_start_matches('@').trim_start();
    let Some(rest) = line.strip_prefix("for ") else {
        return chain(line);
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

/// Splits an `&&` chain. `cd DIR` changes where a later relative Python script
/// is found: `cd D && python3 x.py` becomes `python3 D/x.py`. The generator
/// itself still runs in the job's working directory, so the reviewed recipe
/// must not depend on it otherwise.
fn chain(line: &str) -> Result<Vec<String>, String> {
    let mut commands = Vec::new();
    let mut directory: Option<String> = None;
    for command in line.split("&&") {
        let command = command.trim().trim_start_matches('@').trim();
        let mut words = command.split_whitespace();
        if words.next() == Some("cd") {
            let [target] = words.collect::<Vec<_>>()[..] else {
                return Err(format!("unsupported directory change {command}"));
            };
            directory = Some(target.trim_end_matches('/').to_owned());
            continue;
        }
        let mut words = command.split_whitespace();
        match (words.next(), words.next(), &directory) {
            (Some(python @ ("python3" | "$(PYTHON)")), Some(script), Some(directory))
                if !script.starts_with(['/', '$', '-']) =>
            {
                let rest = words.collect::<Vec<_>>().join(" ");
                commands.push(
                    format!("{python} {directory}/{script} {rest}")
                        .trim_end()
                        .to_owned(),
                );
            }
            _ => commands.push(command.to_owned()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_commands_expand_literal_loops_and_reject_other_shell() {
        let line = "\t@for gen in gfx11 gfx12 ; do python3 a.py $$gen x > o_$$gen.h || exit 1 ; python3 b.py $${gen} $$generator > p_$$gen.c || exit 1 ; done";
        assert_eq!(
            split(line).unwrap(),
            [
                "python3 a.py gfx11 x > o_gfx11.h",
                "python3 b.py gfx11 $$generator > p_gfx11.c",
                "python3 a.py gfx12 x > o_gfx12.h",
                "python3 b.py gfx12 $$generator > p_gfx12.c",
            ]
        );
        assert_eq!(
            split("\t@A=1 && @python3 a.py").unwrap(),
            ["A=1", "python3 a.py"]
        );
        assert_eq!(
            split("\t@cd $(src)/x/ && python3 a.py > $(out)/a.h").unwrap(),
            ["python3 $(src)/x/a.py > $(out)/a.h"]
        );
        assert_eq!(
            split("\tcd $(src) && python3 $(src)/a.py && python3 -m b").unwrap(),
            ["python3 $(src)/a.py", "python3 -m b"]
        );
        assert!(split("\tcd a b && python3 a.py").is_err());
        for bad in [
            "\tfor gen in ; do python3 a.py ; done",
            "\tfor gen in $(LIST) ; do python3 a.py ; done",
            "\tfor gen in a ; do python3 a.py < in ; done",
            "\tfor gen in a ; do python3 a.py && python3 b.py ; done",
            "\tfor gen in a ; do python3 a.py || true ; done",
            "\tfor gen in a ; python3 a.py",
        ] {
            assert!(split(bad).is_err(), "{bad}");
        }
    }
}
