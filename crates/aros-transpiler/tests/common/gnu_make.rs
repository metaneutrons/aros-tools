//! The Make reference shared by unit and integration tests.

/// The GNU Make that serves as the reference for Make semantics.
///
/// AROS needs GNU Make 4. macOS ships 3.81 as `make`, which lacks `--eval` and
/// orders implicit rules differently, so it is no valid reference.
///
/// # Panics
///
/// Panics when neither `gmake` nor `make` is GNU Make 4 or newer.
#[must_use]
pub fn gnu_make() -> &'static str {
    ["gmake", "make"]
        .into_iter()
        .find(|candidate| {
            std::process::Command::new(candidate)
                .arg("--version")
                .output()
                .is_ok_and(|output| {
                    String::from_utf8_lossy(&output.stdout)
                        .strip_prefix("GNU Make ")
                        .and_then(|version| version.split('.').next()?.parse::<u32>().ok())
                        .is_some_and(|major| major >= 4)
                })
        })
        .expect("source-contract tests need GNU Make 4 or newer as `gmake` or `make`")
}
