//! Values that `configure` substitutes when the user passes no option.

use std::collections::BTreeMap;

/// The Make variables of the standalone build which come from `configure.in`.
#[must_use]
pub fn configure_defaults(
    cpu: Option<&str>,
    platform: Option<&str>,
    variant: Option<&str>,
) -> BTreeMap<String, String> {
    // AROS_PROG(ECHO,[echo])
    let mut values = BTreeMap::from([("ECHO".to_owned(), "echo".to_owned())]);
    // --with-aros-prefs: empty, or `classic` for the weaker systems.
    let classic = variant == Some("classic") || (platform, cpu) == (Some("amiga"), Some("m68k"));
    values.insert(
        "AROS_PREFS_SET".to_owned(),
        if classic { "classic" } else { "" }.to_owned(),
    );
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
            configure_defaults(Some(cpu), Some(platform), Some(variant))["AROS_PREFS_SET"].clone()
        };
        assert_eq!(set("x86_64", "pc", ""), "");
        assert_eq!(set("m68k", "amiga", ""), "classic");
        assert_eq!(set("ppc", "sam440", "classic"), "classic");
    }
}
