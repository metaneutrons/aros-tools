//! A %build_progs aggregate and a %build_prog may share an owner. Check
//! both source locations, the executable name and the aggregate edge before
//! counting the extra emitted ID as the implementation of the declaration.
use super::{Declaration, RefShape};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default)]
pub struct SplitPrograms {
    pub children: BTreeMap<String, String>,
    pub errors: Vec<String>,
}

fn has_program(text: &str, function: &str, id: &str, name: &str, dir: &str) -> bool {
    let line = format!("    MMAKE_ID {id}");
    let directory = format!("    DIRECTORY \"${{AROS_SOURCE_DIR}}/{dir}\"");
    let target = format!("    TARGET {name}");
    text.lines().filter(|l| *l == line).count() == 1
        && text.split("\n)\n").any(|block| {
            let Some((_, body)) = block.rsplit_once(&format!("{function}(\n")) else {
                return false;
            };
            let lines = body.lines().collect::<BTreeSet<_>>();
            [&line, &target, &directory]
                .iter()
                .all(|l| lines.contains(l.as_str()))
        })
}

fn has_edge(text: &str, parent: &str, child: &str) -> bool {
    let start = format!("if(TARGET \"{parent}\")\n    foreach(dep IN ITEMS ");
    let Some((_, rest)) = text.split_once(&start) else {
        return false;
    };
    let Some((items, body)) = rest.split_once(")\n") else {
        return false;
    };
    items.split_ascii_whitespace().any(|item| item == format!("\"{child}\""))
        && body.starts_with(&format!("        if(TARGET \"${{dep}}\")\n            aros_add_target_dependency(\"{parent}\" \"${{dep}}\")\n        endif()\n    endforeach()\nendif()"))
}

pub fn check(
    declarations: &[&Declaration],
    shapes: &BTreeMap<String, RefShape>,
    text: &str,
) -> SplitPrograms {
    let mut result = SplitPrograms::default();
    let mut groups = BTreeMap::<&str, Vec<_>>::new();
    for d in declarations {
        groups.entry(&d.mmake).or_default().push(*d);
    }
    for (owner, members) in &groups {
        let [a, b] = members.as_slice() else { continue };
        let (group, program) = match (a.macro_name.as_str(), b.macro_name.as_str()) {
            ("build_progs", "build_prog") => (a, b),
            ("build_prog", "build_progs") => (b, a),
            _ => continue,
        };
        let Some(expected) = shapes.get(*owner).and_then(|s| s.progname.as_deref()) else {
            result
                .errors
                .push(format!("{owner}: missing reference program name"));
            continue;
        };
        let dir = |d: &Declaration| {
            Path::new(&d.file)
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .display()
                .to_string()
        };
        let program_dir = dir(program);
        let suffix = program_dir
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let child = format!("{owner}-{suffix}");
        if groups.contains_key(child.as_str())
            || !has_program(text, "aros_add_programs", owner, owner, &dir(group))
            || !has_program(text, "aros_add_program", &child, expected, &program_dir)
            || !has_edge(text, owner, &child)
        {
            result.errors.push(format!("{owner}: expected {expected} in {program_dir} as {child} with its aggregate dependency"));
        } else {
            result.children.insert(child, (*owner).to_owned());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn membership_requires_both_programs_and_the_exact_edge() {
        let text = r#"
aros_add_programs(
    TARGET group
    MMAKE_ID group
    DIRECTORY "${AROS_SOURCE_DIR}/tools"
)
aros_add_program(
    TARGET Test
    MMAKE_ID group-sub
    DIRECTORY "${AROS_SOURCE_DIR}/tools/Sub"
)
if(TARGET "group")
    foreach(dep IN ITEMS "group-sub" "includes")
        if(TARGET "${dep}")
            aros_add_target_dependency("group" "${dep}")
        endif()
    endforeach()
endif()
"#;
        let declaration = |kind: &str, dir: &str| Declaration {
            mmake: "group".into(),
            macro_name: kind.into(),
            file: format!("{dir}/mmakefile.src"),
            arguments: String::new(),
        };
        let group = declaration("build_progs", "tools");
        let program = declaration("build_prog", "tools/Sub");
        let shapes = BTreeMap::from([(
            "group".into(),
            RefShape {
                progname: Some("Test".into()),
                is_module: false,
            },
        )]);
        let run = |input: &str| check(&[&group, &program], &shapes, input);
        assert_eq!(run(text).children.len(), 1);
        for changed in [
            text.replace("TARGET Test", "TARGET Other"),
            text.replace("tools/Sub", "wrong"),
            text.replace("ITEMS \"group-sub\"", "ITEMS \"other\""),
            text.replace("aros_add_target_dependency", "unrelated"),
            format!("{text}{text}"),
        ] {
            assert_eq!(run(&changed).errors.len(), 1);
            assert!(run(&changed).children.is_empty());
        }
    }
}
