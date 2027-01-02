//! Values that `configure` substitutes when the user passes no option.

use aros_common::read_source;
use std::collections::BTreeMap;
use std::path::Path;

/// The defaults that upstream also writes into names of metatargets.
pub const METATARGET_SELECTORS: [&str; 7] = [
    "AROS_TARGET_BOOTLOADER",
    "AROS_TARGET_TOOLCHAIN",
    "FLAVOUR",
    "GLSLANG_BUILD",
    "TARGET_LIBATOMIC",
    "TARGET_UNITTESTS",
    "TARGET_USELOGRES",
];

/// Versions that `configure.in` reads from a file of the source tree. It passes
/// them on through `config/build.cfg.in`, or as the default of an option whose
/// value it appends to the target configuration. The versions in
/// `target.cfg.in` belong to the toolchain and have options of their own.
fn version_defaults(source: &Path) -> BTreeMap<String, String> {
    let read = |path: &str| read_source(&source.join(path)).unwrap_or_default();
    let configure = read("configure.in");
    let default = |name: &str| {
        let start = format!("default_{name}=`cat ${{srcdir}}/");
        let line = configure
            .lines()
            .find_map(|line| line.strip_prefix(&start))?;
        let version = read(line.strip_suffix('`')?).trim().to_owned();
        (!version.is_empty()).then_some(version)
    };
    // `NAME := $variable$export_newline` in the text for the target
    // configuration, and `variable="$default_name"` in AC_ARG_WITH.
    let options = configure.lines().filter_map(|line| {
        let (before, value) = line.split_once(":=")?;
        let variable = value
            .trim_start()
            .strip_prefix('$')?
            .split_once("$export_newline")?
            .0;
        let name = before.trim_end().rsplit(['"', ' ', '\t']).next()?;
        let start = format!("{variable}=\"$default_");
        let default_name = configure
            .lines()
            .filter(|line| line.starts_with("AC_ARG_WITH("))
            .find_map(|line| line.split_once(&start)?.1.split_once('"'))?
            .0;
        Some((name.to_owned(), default(default_name)?))
    });
    read("config/build.cfg.in")
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(":=")?;
            let version = value.trim().strip_prefix("@target_")?.strip_suffix('@')?;
            Some((name.trim().to_owned(), default(version)?))
        })
        .chain(options)
        .collect()
}

/// The Make variables of the standalone build which come from `configure.in`.
#[must_use]
pub fn configure_defaults(
    cpu: Option<&str>,
    platform: Option<&str>,
    variant: Option<&str>,
    bootloader: Option<&str>,
    source: &Path,
) -> BTreeMap<String, String> {
    let mut values = version_defaults(source);
    // AROS_PROG(ECHO,[echo])
    values.insert("ECHO".to_owned(), "echo".to_owned());
    // AC_PATH_PROGS(NASM,[nasm],[]). The build requires no NASM.
    values.insert("NASM".to_owned(), String::new());
    // --with-aros-prefs: empty, or `classic` for the weaker systems.
    let classic = variant == Some("classic") || (platform, cpu) == (Some("amiga"), Some("m68k"));
    values.insert(
        "AROS_PREFS_SET".to_owned(),
        if classic { "classic" } else { "" }.to_owned(),
    );
    let mut set = |name: &str, value: &str| values.insert(name.to_owned(), value.to_owned());
    // --with-theme
    set("AROS_GUI_THEME", "Ice");
    // --with-bootloader. Without a value the platform decides.
    let pc = platform == Some("pc");
    set(
        "AROS_TARGET_BOOTLOADER",
        bootloader.unwrap_or(if pc { "grub2gfx" } else { "" }),
    );
    // The build always uses a complete AROS toolchain, as with
    // --with-aros-toolchain.
    set("AROS_TARGET_TOOLCHAIN", "yes");
    // Its C++ library has all of C++17, which configure probes.
    set("CXX17_STDLIB", "yes");
    // --with-logresource
    let log = pc && cpu == Some("x86_64");
    set("TARGET_USELOGRES", if log { "yes" } else { "no" });
    // --enable-unittests
    set("TARGET_UNITTESTS", "no");
    // aros_flavour of the platforms without a host system
    match (platform, cpu) {
        (Some("amiga"), Some("m68k")) => set("FLAVOUR", "standcompat"),
        (Some("pc" | "efika" | "raspi" | "sbi" | "opensbi" | "esp32p4" | "virt"), _) => {
            set("FLAVOUR", "standalone")
        }
        _ => None,
    };
    // llvm_target_cpu, the LLVM back end of the CPU
    let backend = match cpu {
        Some("i386" | "x86_64") => Some("X86"),
        Some("arm" | "armeb") => Some("ARM"),
        Some("aarch64") => Some("AArch64"),
        Some("riscv" | "riscv32" | "riscv64") => Some("RISCV"),
        Some("ppc") => Some("PowerPC"),
        Some("m68k") => Some("M68k"),
        Some("sparc") => Some("SPARC"),
        _ => None,
    };
    if let Some(backend) = backend {
        set("LLVM_TARGET_CPU", backend);
    }
    // aros_host_arch names the build machine.
    let host = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "mingw32",
        other => other,
    };
    values.insert("AROS_HOST_ARCH".to_owned(), host.to_owned());
    values
}

#[cfg(test)]
mod tests {
    use super::configure_defaults;
    use std::path::Path;

    #[test]
    fn versions_come_from_the_files_configure_reads() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("config")).unwrap();
        for (path, text) in [
            ("tool_def", "2.16\n"),
            (
                "configure.in",
                "default_tool_version=`cat ${srcdir}/tool_def`\n\
                 AC_ARG_WITH(tool,[help],use_tool=\"$withval\",use_tool=\"$default_tool_version\")\n\
                 options+=\"$export_newline\"\"OPT_TOOL   := $use_tool$export_newline\"\n\
                 options+=\"$export_newline\"\"OPT_OTHER  := $other$export_newline\"\n",
            ),
            (
                "config/build.cfg.in",
                "TOOL_VERSION := @target_tool_version@\nOTHER := @target_other@\n",
            ),
        ] {
            std::fs::write(root.path().join(path), text).unwrap();
        }
        let values = configure_defaults(None, None, None, None, root.path());
        assert_eq!(values["TOOL_VERSION"], "2.16");
        assert!(!values.contains_key("OTHER"));
        assert_eq!(values["OPT_TOOL"], "2.16");
        assert!(!values.contains_key("OPT_OTHER"));
    }

    #[test]
    fn preference_set_follows_the_target() {
        let set = |cpu, platform, variant| {
            configure_defaults(
                Some(cpu),
                Some(platform),
                Some(variant),
                None,
                Path::new(""),
            )["AROS_PREFS_SET"]
                .clone()
        };
        assert_eq!(set("x86_64", "pc", ""), "");
        assert_eq!(set("m68k", "amiga", ""), "classic");
        assert_eq!(set("ppc", "sam440", "classic"), "classic");
    }

    #[test]
    fn bootloader_and_log_follow_the_target() {
        let values = |cpu, platform, bootloader| {
            let values =
                configure_defaults(Some(cpu), Some(platform), None, bootloader, Path::new(""));
            ["AROS_TARGET_BOOTLOADER", "TARGET_USELOGRES"].map(|name| values[name].clone())
        };
        assert_eq!(values("x86_64", "pc", None), ["grub2gfx", "yes"]);
        assert_eq!(values("i386", "pc", Some("grub")), ["grub", "no"]);
        assert_eq!(values("aarch64", "raspi", None), ["", "no"]);
        assert_eq!(values("x86_64", "pc", Some("")), ["", "yes"]);
    }

    #[test]
    fn only_a_known_platform_has_a_flavour() {
        let flavour = |cpu, platform| {
            configure_defaults(Some(cpu), Some(platform), None, None, Path::new(""))
                .get("FLAVOUR")
                .cloned()
        };
        assert_eq!(flavour("x86_64", "pc").as_deref(), Some("standalone"));
        assert_eq!(flavour("m68k", "amiga").as_deref(), Some("standcompat"));
        assert_eq!(flavour("x86_64", "linux"), None);
    }

    /// `configure.in` states the back end next to every CPU it selects.
    #[test]
    fn llvm_back_ends_match_configure() {
        let source = crate::testing::root();
        let configure = aros_common::read_source(&source.join("configure.in")).unwrap();
        let mut cpu = None;
        let mut compared = 0;
        for line in configure.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("aros_target_cpu=\"") {
                cpu = value.strip_suffix('"');
            }
            let Some(backend) = line
                .strip_prefix("llvm_target_cpu=\"")
                .and_then(|value| value.strip_suffix('"'))
            else {
                continue;
            };
            // Some platforms choose the CPU only after the back end.
            let Some(cpu) = cpu.take() else { continue };
            let values = configure_defaults(Some(cpu), None, None, None, Path::new(""));
            assert_eq!(
                values.get("LLVM_TARGET_CPU").map(String::as_str),
                Some(backend),
                "{cpu}"
            );
            compared += 1;
        }
        assert!(compared > 20, "{compared}");
    }
}
