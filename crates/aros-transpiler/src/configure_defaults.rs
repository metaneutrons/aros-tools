//! Values that `configure` substitutes when the user passes no option.

use std::collections::BTreeMap;

/// The defaults that upstream also writes into names of metatargets.
pub const METATARGET_SELECTORS: [&str; 5] = [
    "AROS_TARGET_BOOTLOADER",
    "AROS_TARGET_TOOLCHAIN",
    "FLAVOUR",
    "TARGET_UNITTESTS",
    "TARGET_USELOGRES",
];

/// The Make variables of the standalone build which come from `configure.in`.
#[must_use]
pub fn configure_defaults(
    cpu: Option<&str>,
    platform: Option<&str>,
    variant: Option<&str>,
    bootloader: Option<&str>,
) -> BTreeMap<String, String> {
    // AROS_PROG(ECHO,[echo])
    let mut values = BTreeMap::from([("ECHO".to_owned(), "echo".to_owned())]);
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

    #[test]
    fn preference_set_follows_the_target() {
        let set = |cpu, platform, variant| {
            configure_defaults(Some(cpu), Some(platform), Some(variant), None)["AROS_PREFS_SET"]
                .clone()
        };
        assert_eq!(set("x86_64", "pc", ""), "");
        assert_eq!(set("m68k", "amiga", ""), "classic");
        assert_eq!(set("ppc", "sam440", "classic"), "classic");
    }

    #[test]
    fn bootloader_and_log_follow_the_target() {
        let values = |cpu, platform, bootloader| {
            let values = configure_defaults(Some(cpu), Some(platform), None, bootloader);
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
            configure_defaults(Some(cpu), Some(platform), None, None)
                .get("FLAVOUR")
                .cloned()
        };
        assert_eq!(flavour("x86_64", "pc").as_deref(), Some("standalone"));
        assert_eq!(flavour("m68k", "amiga").as_deref(), Some("standcompat"));
        assert_eq!(flavour("x86_64", "linux"), None);
    }
}
