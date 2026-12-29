//! Optional, independent comparisons of recorded actions and installed files.
//! No command from either compilation database is ever executed.
use anyhow::{Context, Result, bail, ensure};
use aros_common::{measure_regular_file_bounded, measure_regular_file_digest_bounded};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(clap::Args, Debug)]
pub struct Inputs {
    /// Native compilation database, including link commands when available.
    #[arg(long, requires = "cmake_commands")]
    native_commands: Option<PathBuf>,
    /// CMake compilation database for the same selected targets.
    #[arg(long, requires = "native_commands")]
    cmake_commands: Option<PathBuf>,
    /// Paired build directories. Only complete path prefixes are rewritten.
    #[arg(long, requires_all = ["cmake_build_root", "native_commands"])]
    native_build_root: Option<PathBuf>,
    #[arg(long, requires_all = ["native_build_root", "cmake_commands"])]
    cmake_build_root: Option<PathBuf>,
    /// LLVM bin directory. Report ordered members and externally defined
    /// symbols for every installed static archive in addition to its hash.
    #[arg(long, requires = "native_install")]
    archive_tools: Option<PathBuf>,
    /// Native installation subtree to compare byte for byte.
    #[arg(long, requires = "cmake_install")]
    native_install: Option<PathBuf>,
    /// Corresponding CMake installation subtree.
    #[arg(long, requires = "native_install")]
    cmake_install: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Entry {
    directory: PathBuf,
    file: String,
    arguments: Option<Vec<String>>,
    command: Option<String>,
    output: Option<String>,
}

#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct Action {
    directory: String,
    file: String,
    output: Option<String>,
    arguments: Vec<String>,
}

#[derive(Serialize, PartialEq, Eq)]
struct Product {
    sha256: String,
    size: u64,
    executable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    archive: Option<Archive>,
}

#[derive(Serialize)]
struct Difference<T> {
    key: String,
    native: Option<T>,
    cmake: Option<T>,
}

fn compare<T: PartialEq>(
    left: BTreeMap<String, T>,
    mut right: BTreeMap<String, T>,
) -> Vec<Difference<T>> {
    let mut differences = Vec::new();
    for (key, value) in left {
        let other = right.remove(&key);
        if other.as_ref() != Some(&value) {
            differences.push(Difference {
                key,
                native: Some(value),
                cmake: other,
            });
        }
    }
    differences.extend(right.into_iter().map(|(key, value)| Difference {
        key,
        native: None,
        cmake: Some(value),
    }));
    differences
}

// Keep defines, substrings and sibling directories literal. Relative argv
// entries retain their exact spelling and are interpreted with directory.
fn relocate(value: &str, root: Option<&Path>) -> Result<String> {
    let Some(root) = root else {
        return Ok(value.to_owned());
    };
    let root = root.to_str().context("non-UTF8 build directory")?;
    ensure!(!value.contains("<BUILD>"), "reserved build marker in input");
    for flag in [
        "",
        "-I",
        "-L",
        "-isystem",
        "-iquote",
        "-idirafter",
        "--sysroot=",
        "-o",
    ] {
        if let Some(tail) = value
            .strip_prefix(flag)
            .and_then(|path| path.strip_prefix(root))
        {
            if tail.is_empty() || tail.starts_with('/') {
                return Ok(format!("{flag}<BUILD>{tail}"));
            }
        }
    }
    Ok(value.to_owned())
}

fn actions(path: &Path, root: Option<&Path>) -> Result<BTreeMap<String, Vec<Action>>> {
    let (_, bytes) = measure_regular_file_bounded(path, 256 * 1024 * 1024)?
        .context("missing command database")?;
    let entries: Vec<Entry> = serde_json::from_slice(&bytes)?;
    ensure!(!entries.is_empty(), "empty command database");
    let mut result = BTreeMap::<String, Vec<Action>>::new();
    for entry in entries {
        ensure!(
            entry.directory.is_absolute() && !entry.file.is_empty(),
            "missing directory or file identity"
        );
        let arguments = match (entry.arguments, entry.command) {
            (Some(args), None) => args,
            (None, Some(command)) => shlex::split(&command).context("invalid command quoting")?,
            _ => bail!("expected exactly one of command and arguments"),
        };
        ensure!(
            arguments.len() > 1 && !arguments[0].is_empty(),
            "empty command"
        );
        ensure!(
            !arguments
                .iter()
                .any(|a| a.starts_with('@') || a.contains(",@") || a.contains('\0')),
            "unexpanded response file or invalid argument"
        );
        let directory = relocate(
            entry.directory.to_str().context("non-UTF8 directory")?,
            root,
        )?;
        let file = relocate(&entry.file, root)?;
        result.entry(file.clone()).or_default().push(Action {
            directory,
            file,
            output: entry
                .output
                .as_deref()
                .map(|s| relocate(s, root))
                .transpose()?,
            arguments: arguments
                .iter()
                .map(|s| relocate(s, root))
                .collect::<Result<_>>()?,
        });
    }
    // Scheduling may differ. Preserve duplicate actions, argv order and
    // repeated libraries within each action.
    for group in result.values_mut() {
        group.sort();
    }
    Ok(result)
}

#[derive(Serialize, PartialEq, Eq)]
struct Archive {
    members: Vec<String>,
    exports: Vec<String>,
}

fn inspect_archive(bin: &Path, path: &Path) -> Result<Archive> {
    let read = |tool: &str, options: &[&str]| -> Result<String> {
        let exe = bin.join(tool);
        ensure!(
            exe.is_absolute() && exe.is_file(),
            "missing absolute tool path {}",
            exe.display()
        );
        let mut cmd = std::process::Command::new(exe);
        cmd.env("LC_ALL", "C").args(options).arg(path);
        let output = aros_common::run_output_with_timeout(
            &mut cmd,
            16 * 1024 * 1024,
            std::time::Duration::from_secs(30),
        )?;
        ensure!(
            !output.timed_out && output.status.success(),
            "{tool} failed for {}",
            path.display()
        );
        let errors = output
            .stderr
            .exact_bytes()
            .context("truncated archive diagnostics")?;
        ensure!(
            errors.is_empty(),
            "{tool}: {}",
            String::from_utf8_lossy(errors)
        );
        Ok(std::str::from_utf8(
            output
                .stdout
                .exact_bytes()
                .context("truncated archive inventory")?,
        )?
        .to_owned())
    };
    let members = read("llvm-ar", &["t"])?
        .lines()
        .map(str::to_owned)
        .collect();
    let symbols = read(
        "llvm-nm",
        &["--extern-only", "--defined-only", "--format=posix"],
    )?;
    let mut exports = Vec::new();
    for line in symbols
        .lines()
        .filter(|s| !s.is_empty() && !s.ends_with(':'))
    {
        let mut fields = line.split_whitespace();
        let name = fields.next().context("missing archive symbol")?;
        let kind = fields.next().context("missing archive symbol type")?;
        ensure!(kind.len() == 1, "invalid llvm-nm record {line}");
        exports.push(format!("{name} {kind}"));
    }
    exports.sort();
    Ok(Archive { members, exports })
}

fn products(root: &Path, tools: Option<&Path>) -> Result<BTreeMap<String, Product>> {
    ensure!(
        root.symlink_metadata()?.is_dir(),
        "expected a real installation directory"
    );
    let root = root.canonicalize()?;
    let mut result = BTreeMap::new();
    for item in walkdir::WalkDir::new(&root).follow_links(false) {
        let item = item?;
        if item.file_type().is_dir() {
            continue;
        }
        ensure!(
            item.file_type().is_file(),
            "unsupported installation entry {}",
            item.path().display()
        );
        let key = item
            .path()
            .strip_prefix(&root)?
            .to_str()
            .context("non-UTF8 installed path")?
            .to_owned();
        let (_, hash) = measure_regular_file_digest_bounded(item.path(), u64::MAX)?;
        #[cfg(unix)]
        let executable = {
            use walkdir::os::unix::PermissionsExt;
            item.metadata()?.permissions().mode() & 0o111 != 0
        };
        #[cfg(not(unix))]
        let executable = false;
        let archive = tools
            .filter(|_| {
                item.path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("a"))
            })
            .map(|bin| inspect_archive(bin, item.path()))
            .transpose()?;
        result.insert(
            key,
            Product {
                sha256: hash.digest.to_string(),
                size: hash.size,
                executable,
                archive,
            },
        );
    }
    ensure!(!result.is_empty(), "empty installation tree");
    Ok(result)
}

fn pair<T: PartialEq>(
    native: &Path,
    cmake: &Path,
    read: impl Fn(&Path) -> Result<BTreeMap<String, T>>,
) -> Result<Vec<Difference<T>>> {
    ensure!(
        native.canonicalize()? != cmake.canonicalize()?,
        "cannot compare an input with itself"
    );
    Ok(compare(
        read(native).with_context(|| native.display().to_string())?,
        read(cmake).with_context(|| cmake.display().to_string())?,
    ))
}

fn publish(report: &Path, data: &serde_json::Value) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(report)?;
    serde_json::to_writer_pretty(&mut file, data)?;
    file.persist(report.join("contract-differences.json"))?;
    Ok(())
}

pub fn invalidate(report: &Path) -> Result<()> {
    // Consumers must not see an old empty difference set when parsing a
    // later invocation fails, or the inventory walk is interrupted.
    publish(report, &serde_json::json!({"schema":1,"complete":false}))
}

impl Inputs {
    pub(super) fn check(&self, report: &Path) -> Result<bool> {
        let roots = self
            .native_build_root
            .as_deref()
            .zip(self.cmake_build_root.as_deref())
            .map(|(a, b)| -> Result<_> {
                let (a, b) = (a.canonicalize()?, b.canonicalize()?);
                ensure!(
                    a.is_dir() && b.is_dir() && !a.starts_with(&b) && !b.starts_with(&a),
                    "build roots must be distinct, non-overlapping directories"
                );
                Ok((a, b))
            })
            .transpose()?;
        let actions = self
            .native_commands
            .as_deref()
            .zip(self.cmake_commands.as_deref())
            .map(|(a, b)| {
                pair(a, b, |path| {
                    let root = roots.as_ref().map(|(left, right)| {
                        if path == a {
                            left.as_path()
                        } else {
                            right.as_path()
                        }
                    });
                    actions(path, root)
                })
            })
            .transpose()?;
        let installs = self
            .native_install
            .as_deref()
            .zip(self.cmake_install.as_deref())
            .map(|(a, b)| pair(a, b, |root| products(root, self.archive_tools.as_deref())))
            .transpose()?;
        let failed = actions.as_ref().is_some_and(|d| !d.is_empty())
            || installs.as_ref().is_some_and(|d| !d.is_empty());
        let path = report.join("contract-differences.json");
        publish(
            report,
            &serde_json::json!({
                "schema":1, "complete":true, "actions":actions,"installed_files":installs,
                "archive_inventory":self.archive_tools.is_some()
            }),
        )?;
        if failed {
            aros_common::outputln!("   differences   {}", path.display());
        }
        Ok(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn root_mapping_is_boundary_sensitive() {
        let map = |v: &str| relocate(v, Some(Path::new("/out/a")));
        assert_eq!(map("-I/out/a/lib").unwrap(), "-I<BUILD>/lib");
        assert_eq!(map("/out/a").unwrap(), "<BUILD>");
        for raw in ["-I/out/abc", "-DNAME=/out/a", "/other/out/a"] {
            assert_eq!(map(raw).unwrap(), raw);
        }
        assert!(map("<BUILD>/lib").is_err());
    }
    #[test]
    fn command_order_duplicates_and_unavailable_inputs_are_observable() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let record = r#"{"directory":"/src","file":"a.c","command":"cc -Ione -Itwo -la -lb a.c"}"#;
        fs::write(&a, format!("[{record}]")).unwrap();
        for other in [
            record.replace("-Ione -Itwo", "-Itwo -Ione"),
            record.replace("-la -lb", "-lb -la"),
            format!("{record},{record}"),
        ] {
            fs::write(&b, format!("[{other}]")).unwrap();
            assert_eq!(pair(&a, &b, |p| actions(p, None)).unwrap().len(), 1);
        }
        for invalid in [
            "[]".to_owned(),
            format!("[{}]", record.replace("-la", "@flags")),
        ] {
            fs::write(&b, invalid).unwrap();
            assert!(pair(&a, &b, |p| actions(p, None)).is_err());
        }
        assert!(pair(&a, &a, |p| actions(p, None)).is_err());
    }
    #[test]
    fn installation_requires_matching_nonempty_trees() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        assert!(products(a.path(), None).is_err());
        for dir in [&a, &b] {
            fs::write(dir.path().join("api.h"), "v1").unwrap();
        }
        assert!(
            pair(a.path(), b.path(), |root| products(root, None))
                .unwrap()
                .is_empty()
        );
        fs::write(b.path().join("api.h"), "v2").unwrap();
        fs::write(a.path().join("only.h"), "v1").unwrap();
        assert_eq!(
            pair(a.path(), b.path(), |root| products(root, None))
                .unwrap()
                .len(),
            2
        );
    }
}
