//! `$(shell find …)` over directories of the source tree.
//!
//! A recipe lists the files below a directory this way, often relative to it:
//! `cd DIR && find . -type f | sed 's|^\./||'`. The listing is made here. The
//! host shell is never started.

use std::path::Path;

const SOURCE: &str = "${AROS_SOURCE_DIR}";
const MAX_FILES: usize = 4096;
const MAX_DEPTH: usize = 32;

/// One understood command.
#[derive(Debug, PartialEq, Eq)]
pub struct Find<'a> {
    /// The directory of a leading `cd`.
    directory: Option<&'a str>,
    paths: Vec<&'a str>,
    /// Whether a leading `./` is removed from each file.
    relative: bool,
    /// Whether a missing directory is no error.
    quiet: bool,
}

/// Reads `command`, in which all Make references are expanded.
pub fn parse(command: &str) -> Option<Find<'_>> {
    let command = command.trim();
    let (directory, command) = match command.strip_prefix("cd ") {
        Some(rest) => {
            let (directory, rest) = rest.split_once(" && ")?;
            (Some(directory.trim()), rest)
        }
        None => (None, command),
    };
    let mut stages = command.split(" | ");
    let mut words = stages.next()?.split_whitespace().peekable();
    if words.next()? != "find" {
        return None;
    }
    let mut paths = Vec::new();
    while let Some(path) = words.next_if(|word| !word.starts_with('-')) {
        paths.push(path);
    }
    if paths.is_empty() || words.next()? != "-type" || words.next()? != "f" {
        return None;
    }
    let quiet = match words.next() {
        None => false,
        Some("2>/dev/null") => true,
        Some(_) => return None,
    };
    if words.next().is_some() {
        return None;
    }
    let mut relative = false;
    for stage in stages {
        match stage.trim() {
            r"sed 's|^\./||'" => relative = true,
            // The listing is sorted anyway.
            "sort" => {}
            _ => return None,
        }
    }
    Some(Find {
        directory,
        paths,
        relative,
        quiet,
    })
}

impl Find<'_> {
    /// The files in a fixed order, as the command prints them.
    pub fn list(&self, root: &Path) -> Result<Vec<String>, String> {
        let mut output = Vec::new();
        for path in &self.paths {
            let full = match self.directory {
                Some(directory) if !path.starts_with("${") => match *path {
                    "." => directory.to_owned(),
                    path => format!("{directory}/{}", path.trim_start_matches("./")),
                },
                _ => (*path).to_owned(),
            };
            let relative = full
                .strip_prefix(SOURCE)
                .and_then(|rest| rest.strip_prefix('/'))
                .map(|rest| rest.trim_end_matches('/'))
                .filter(|rest| rest.split('/').all(crate::dirs::literal_path_component))
                .ok_or_else(|| format!("find in {full}, which is no source directory"))?;
            let directory = root.join(relative);
            if !directory.is_dir() {
                if self.quiet {
                    continue;
                }
                return Err(format!("find in {full}, which does not exist"));
            }
            let mut files = Vec::new();
            walk(&directory, path.trim_end_matches('/'), 0, &mut files)?;
            files.sort();
            output.extend(files);
        }
        if self.relative {
            for file in &mut output {
                if let Some(rest) = file.strip_prefix("./") {
                    *file = rest.to_owned();
                }
            }
        }
        Ok(output)
    }
}

fn walk(
    directory: &Path,
    shown: &str,
    depth: usize,
    files: &mut Vec<String>,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("{shown} is nested too deeply"));
    }
    let error = |failure: std::io::Error| format!("{shown}: {failure}");
    for entry in std::fs::read_dir(directory).map_err(error)? {
        let entry = entry.map_err(error)?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .filter(|name| !name.contains(|c: char| c.is_whitespace() || c == '$' || c == '%'))
            .ok_or_else(|| format!("{shown} holds a file whose name Make cannot use"))?;
        let path = format!("{shown}/{name}");
        // Neither `find` nor this follows a link.
        let kind = entry.file_type().map_err(error)?;
        if kind.is_dir() {
            walk(&entry.path(), &path, depth + 1, files)?;
        } else if kind.is_file() {
            if files.len() >= MAX_FILES {
                return Err(format!("{shown} holds too many files"));
            }
            files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn files_are_listed_as_the_command_prints_them() {
        let tree = tempfile::tempdir().unwrap();
        for file in ["m/inc/b.h", "m/inc/a/z.h", "m/src/c.c"] {
            let file = tree.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        let list = |command: &str| parse(command).unwrap().list(tree.path());
        assert_eq!(
            list(r"cd ${AROS_SOURCE_DIR}/m/inc && find . -type f | sed 's|^\./||'").unwrap(),
            ["a/z.h", "b.h"]
        );
        assert_eq!(
            list("cd ${AROS_SOURCE_DIR}/m && find ./inc src -type f | sort").unwrap(),
            ["./inc/a/z.h", "./inc/b.h", "src/c.c"]
        );
        assert_eq!(
            list("find ${AROS_SOURCE_DIR}/m/none ${AROS_SOURCE_DIR}/m/src -type f 2>/dev/null")
                .unwrap(),
            ["${AROS_SOURCE_DIR}/m/src/c.c"]
        );
        for command in [
            "find ${AROS_SOURCE_DIR}/m/none -type f",
            "find ${AROS_SOURCE_DIR}/../m -type f",
            "find ${AROS_BUILD_DIR}/m -type f",
            "find /usr -type f",
            "find . -type f",
        ] {
            assert!(list(command).is_err(), "{command}");
        }
    }

    #[test]
    fn other_commands_are_not_understood() {
        for command in [
            "find",
            "find . ",
            "find . -type d",
            "find . -type f -delete",
            "find . -type f | xargs rm",
            "find . -type f | sed 's|a|b|'",
            "cd x; find . -type f",
            "ls x",
        ] {
            assert_eq!(parse(command), None, "{command}");
        }
    }
}
