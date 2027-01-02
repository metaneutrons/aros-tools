use super::*;
use aros_common::media_tree::measure_media_tree;
use serde_json::{Value, json};

/// A source tree, a build directory with its record, and the finished tree.
struct Fixture {
    root: tempfile::TempDir,
    records: Vec<Value>,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for directory in ["source", "build/SYS"] {
            fs::create_dir_all(root.path().join(directory)).unwrap();
        }
        let mut fixture = Self {
            root,
            records: Vec::new(),
        };
        fixture.records.push(json!({
            "kind": "build", "format_version": 1,
            "source_root": fixture.path("source"), "build_root": fixture.path("build"),
            "built": ["used", "libs"],
        }));
        fixture
    }

    fn path(&self, path: &str) -> PathBuf {
        self.root.path().canonicalize().unwrap().join(path)
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn files(&mut self, target: &str, files: &[&str], sources: &[&str]) {
        let paths = |paths: &[&str]| paths.iter().map(|p| self.path(p)).collect::<Vec<_>>();
        let record = json!({
            "kind": "files", "target": target, "directory": format!("dir/{target}"),
            "archive": null, "files": paths(files), "sources": paths(sources), "members": [],
        });
        self.records.push(record);
    }

    fn tree(&mut self, target: &str, source: &str, below: &str, only: &[&str], except: &[&str]) {
        let record = json!({
            "kind": "tree", "target": target, "directory": "dir/tree",
            "source": self.path(source), "destination": self.path(below),
            "only": only, "except": except,
        });
        self.records.push(record);
    }

    fn module(&mut self, target: &str, file: &str, config: &str) {
        let name = Path::new(file).file_name().unwrap().to_str().unwrap();
        let path = format!("source/{name}.conf");
        self.write(&path, format!("##begin config\n{config}\n##end config\n"));
        let record = json!({
            "kind": "linked", "target": target, "directory": "dir/modules",
            "file": self.path(file), "sources": [], "module": name,
            "config": self.path(&path), "config_override": null,
        });
        self.records.push(record);
    }

    fn join(&self) -> Result<Vec<OriginFile>> {
        let lines: Vec<String> = self.records.iter().map(Value::to_string).collect();
        self.write(&format!("build/{RECORD}"), lines.join("\n"));
        join(
            &self.path("build"),
            &measure_media_tree(&self.path("build/SYS")).unwrap(),
        )
    }
}

fn targets(files: &[OriginFile], path: &str) -> Vec<String> {
    let file = files.iter().find(|file| file.path == path).unwrap();
    let target = |origin: &Origin| origin.target.clone().unwrap_or_default();
    file.origins.iter().map(target).collect()
}

fn find<'a>(files: &'a [OriginFile], path: &str) -> &'a OriginFile {
    files.iter().find(|file| file.path == path).unwrap()
}

#[test]
fn recipes_the_build_leaves_out_count_only_without_another() {
    let mut fixture = Fixture::new();
    for file in ["C/both", "C/spare", "C/two", "C/none"] {
        fixture.write(&format!("build/SYS/{file}"), file);
    }
    fixture.files("used", &["build/SYS/C/both", "build/SYS/C/two"], &[]);
    fixture.files("quick", &["build/SYS/C/both", "build/SYS/C/spare"], &[]);
    fixture.files("libs", &["build/SYS/C/two"], &[]);
    let files = fixture.join().unwrap();
    assert_eq!(targets(&files, "C/both"), ["used"]);
    assert_eq!(targets(&files, "C/spare"), ["quick"]);
    assert_eq!(targets(&files, "C/two"), ["libs", "used"]);
    assert!(targets(&files, "C/none").is_empty());
    assert_eq!(
        find(&files, "C/both").origins[0].source.as_deref(),
        Some("dir/used")
    );
}

#[test]
fn a_copied_directory_claims_only_the_files_it_copies() {
    let mut fixture = Fixture::new();
    for file in ["a.txt", "sub/b.txt", "sub/c.bak"] {
        fixture.write(&format!("source/in/{file}"), file);
        fixture.write(&format!("build/SYS/Docs/{file}"), file);
    }
    fixture.write("build/SYS/Docs/other", "other");
    fixture.write("build/SYS/Docs.info", "icon");
    fixture.write("source/in/one", "one");
    fixture.write("build/SYS/one", "one");
    fixture.write("build/SYS/a.txt", "not copied");
    fixture.tree("used", "source/in", "build/SYS/Docs", &[], &[".bak"]);
    fixture.tree("libs", "source/in", "build/SYS", &["one"], &[]);
    let files = fixture.join().unwrap();
    assert_eq!(targets(&files, "Docs/a.txt"), ["used"]);
    assert_eq!(targets(&files, "Docs/sub/b.txt"), ["used"]);
    assert_eq!(targets(&files, "one"), ["libs"]);
    for path in ["Docs/sub/c.bak", "Docs/other", "Docs.info", "a.txt"] {
        assert!(targets(&files, path).is_empty(), "{path}");
    }
}

#[test]
fn a_generator_claims_what_no_other_recipe_names() {
    let mut fixture = Fixture::new();
    for file in ["Devs/a", "Devs/deep/b", "Devs/known", "disk.info"] {
        fixture.write(&format!("build/SYS/{file}"), file);
    }
    for (target, below) in [
        ("used", "build/SYS/Devs"),
        ("libs", "build/SYS/Devs/deep"),
        ("libs", "build/SYS/disk.info"),
    ] {
        let record = json!({
            "kind": "generated", "target": target, "directory": null,
            "destination": fixture.path(below),
        });
        fixture.records.push(record);
    }
    fixture.files("libs", &["build/SYS/Devs/known"], &[]);
    let files = fixture.join().unwrap();
    assert_eq!(targets(&files, "Devs/a"), ["used"]);
    assert_eq!(targets(&files, "Devs/deep/b"), ["libs"]);
    assert_eq!(targets(&files, "Devs/known"), ["libs"]);
    assert_eq!(targets(&files, "disk.info"), ["libs"]);
}

#[test]
fn a_header_the_engine_makes_has_a_source_but_no_target() {
    let mut fixture = Fixture::new();
    for header in ["own.h", "both.h"] {
        fixture.write(&format!("build/SYS/include/{header}"), header);
        let record = json!({
            "kind": "generated", "target": null, "directory": "compiler/include",
            "destination": fixture.path(&format!("build/SYS/include/{header}")),
        });
        fixture.records.push(record);
    }
    fixture.files("used", &["build/SYS/include/both.h"], &[]);
    let files = fixture.join().unwrap();
    assert_eq!(
        find(&files, "include/own.h").origins,
        [Origin {
            target: None,
            source: Some("compiler/include".into()),
        }]
    );
    assert_eq!(targets(&files, "include/both.h"), ["used"]);
}

#[test]
fn an_installation_claims_the_files_it_lists() {
    let mut fixture = Fixture::new();
    for file in ["lib/a.mod", "lib/other"] {
        fixture.write(&format!("build/SYS/{file}"), file);
    }
    for (target, manifest) in [("used", "build/installed"), ("libs", "build/never-built")] {
        let record = json!({
            "kind": "installed", "target": target, "directory": "arch/boot",
            "manifest": fixture.path(manifest), "source": fixture.path("build/Ports/grub/grub-2.16"),
        });
        fixture.records.push(record);
    }
    let archive = json!({
        "kind": "archive", "name": "grub-2.16", "port": "grub",
        "destination": fixture.path("build/Ports/grub"),
    });
    fixture.records.push(archive);
    let list = ["build/SYS/lib/a.mod", "build/SYS/lib/gone", "elsewhere"]
        .map(|path| fixture.path(path).to_str().unwrap().to_owned());
    fixture.write("build/installed", list.join("\n"));
    let files = fixture.join().unwrap();
    assert_eq!(targets(&files, "lib/a.mod"), ["used"]);
    assert_eq!(find(&files, "lib/a.mod").archives[0].name, "grub-2.16");
    assert!(targets(&files, "lib/other").is_empty());
}

#[test]
fn archives_follow_from_the_place_of_the_sources() {
    let mut fixture = Fixture::new();
    for (name, port, destination) in [
        ("grub-0.97", Some("grub"), "build/Ports/grub"),
        ("grub-2.16", Some("grub"), "build/Ports/grub"),
        ("v1.1.3", Some("heif"), "build/Ports/heif"),
        ("pci.ids", None, "build/src/pci.ids"),
    ] {
        let record = json!({
            "kind": "archive", "name": name, "port": port,
            "destination": fixture.path(destination),
        });
        fixture.records.push(record);
    }
    for (file, source) in [
        ("grub", "build/Ports/grub/grub-2.16/a.c"),
        ("heif", "build/Ports/heif/libheif-1.1.3/b.c"),
        ("pci", "build/src/pci.ids"),
        ("own", "build/src/other"),
    ] {
        fixture.write(&format!("build/SYS/{file}"), file);
        fixture.files("used", &[&format!("build/SYS/{file}")], &[source]);
    }
    let files = fixture.join().unwrap();
    let archive = |path| find(&files, path).archives.clone();
    assert_eq!(
        archive("grub"),
        [Archive::new("grub-2.16", Some("grub".into()))]
    );
    let heif = archive("heif");
    assert_eq!(heif[0].port.as_deref(), Some("heif"));
    assert_eq!(heif[0].version.as_deref(), Some("1.1.3"));
    assert_eq!(archive("pci"), [Archive::new("pci.ids", None)]);
    assert!(archive("own").is_empty());
}

/// A little-endian ELF64 object with one data section and absolute symbols.
fn elf(data: &[u8], symbols: &[(&str, u8)]) -> Vec<u8> {
    const HEADER: usize = 64;
    let mut names = vec![0_u8];
    let mut table = vec![0_u8; 24];
    for (name, binding) in symbols {
        let at = u32::try_from(names.len()).unwrap();
        names.extend(name.as_bytes());
        names.push(0);
        table.extend(at.to_le_bytes());
        table.extend([binding << 4, 0]);
        table.extend(0xfff1_u16.to_le_bytes());
        table.extend([0; 16]);
    }
    let parts: [(&[u8], u32, u64, u32, u64); 3] = [
        (data, 1, 2, 0, 0),
        (&table, 2, 0, 3, 24),
        (&names, 3, 0, 0, 0),
    ];
    let mut body: Vec<u8> = Vec::new();
    let mut sections = vec![0_u8; 64];
    for (bytes, kind, flags, link, entry_size) in parts {
        let offset = (HEADER + body.len()) as u64;
        body.extend(bytes);
        sections.extend(0_u32.to_le_bytes());
        sections.extend(kind.to_le_bytes());
        for value in [flags, 0, offset, bytes.len() as u64] {
            sections.extend(value.to_le_bytes());
        }
        sections.extend(link.to_le_bytes());
        sections.extend(1_u32.to_le_bytes());
        sections.extend(1_u64.to_le_bytes());
        sections.extend(entry_size.to_le_bytes());
    }
    let mut file = b"\x7fELF\x02\x01\x01\x0f\x01".to_vec();
    file.resize(16, 0);
    file.extend(1_u16.to_le_bytes());
    file.extend(62_u16.to_le_bytes());
    file.extend(1_u32.to_le_bytes());
    file.extend([0; 16]);
    file.extend(((HEADER + body.len()) as u64).to_le_bytes());
    file.extend([0; 4]);
    for value in [64_u16, 0, 0, 64, 4, 3] {
        file.extend(value.to_le_bytes());
    }
    file.extend(body);
    file.extend(sections);
    file
}

#[test]
fn a_program_names_the_libraries_it_needs_and_those_it_mentions() {
    let mut fixture = Fixture::new();
    let weak = 2;
    fixture.write(
        "build/SYS/Libs/tool.library",
        elf(
            b"tool.library\0dos.library\0SYS:Classes/png.datatype\0\
              cannot open asl.library\0%s.library\0$VER: tool.library 3.4\0intuition.library v39\0",
            &[
                ("__aros_libreq_DOSBase.0", weak),
                ("__aros_libreq_DOSBase.9", weak),
                ("__aros_libreq_DOSBase.36", weak),
                ("__aros_libreq_ToolBase.3", weak),
                ("__aros_libreq_GoneBase.1", weak),
                ("__aros_libreq_LocalBase.1", 0),
                ("__aros_libreq_DOSBase.x", weak),
            ],
        ),
    );
    fixture.write("build/SYS/boot/core.pkg", "package");
    fixture.write("build/SYS/C/broken", b"\x7fELF");
    fixture.module(
        "used",
        "build/SYS/Libs/tool.library",
        "basename Tool\nversion 3.4",
    );
    fixture.module("libs", "build/gen/dos.library", "libbase DOSBase");
    fixture.module("used", "build/SYS/Tools/dos.sysexp", "libbase DOSBase");
    // Another build of the same library that the build leaves out.
    fixture.module("spare", "build/gen/dos-debug.library", "libbase DOSBase");
    let package = json!({
        "kind": "files", "target": "libs", "directory": "arch", "archive": null,
        "files": [fixture.path("build/SYS/boot/core.pkg")], "sources": [],
        "members": ["dos.library", "exec.library"],
    });
    fixture.records.push(package);

    let files = fixture.join().unwrap();
    let tool = find(&files, "Libs/tool.library");
    let module = tool.module.as_ref().unwrap();
    assert_eq!(module.lib_base, "ToolBase");
    assert_eq!((module.version, module.revision), (Some(3), Some(4)));
    let expected = [
        ("DOSBase", 36, vec![("dos.library", vec!["boot/core.pkg"])]),
        ("GoneBase", 1, vec![]),
    ]
    .map(|(lib_base, version, providers)| Requirement {
        lib_base: lib_base.into(),
        version,
        providers: providers
            .into_iter()
            .map(|(name, files)| Provider {
                name: name.into(),
                files: files.into_iter().map(Into::into).collect(),
            })
            .collect(),
    });
    assert_eq!(tool.required, expected);
    assert_eq!(tool.named, ["png.datatype"]);
    assert_eq!(
        find(&files, "boot/core.pkg").members,
        ["dos.library", "exec.library"]
    );
    assert!(find(&files, "C/broken").required.is_empty());
}

#[test]
fn a_missing_or_foreign_record_is_refused() {
    let mut fixture = Fixture::new();
    let tree = measure_media_tree(&fixture.path("build/SYS")).unwrap();
    let error = join(&fixture.path("build"), &tree).unwrap_err();
    assert!(error.to_string().contains(RECORD), "{error}");
    assert!(fixture.join().is_ok());
    fixture.records[0]["format_version"] = json!(2);
    assert!(fixture.join().is_err());
    fixture.records.clear();
    assert!(fixture.join().is_err());
}
