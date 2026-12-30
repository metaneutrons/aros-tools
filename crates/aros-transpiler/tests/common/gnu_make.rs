//! The Make reference shared by unit and integration tests.

use std::process::Command;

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
    reference().0
}

/// Major and minor version of [`gnu_make`], for semantics that changed in 4.x.
///
/// # Panics
///
/// As [`gnu_make`].
#[allow(dead_code, reason = "not every test depends on the minor version")]
#[must_use]
pub fn gnu_make_version() -> (u32, u32) {
    reference().1
}

fn reference() -> (&'static str, (u32, u32)) {
    ["gmake", "make"]
        .into_iter()
        .filter_map(|candidate| Some((candidate, version(candidate)?)))
        .find(|(_, version)| *version >= (4, 0))
        .expect("source-contract tests need GNU Make 4 or newer as `gmake` or `make`")
}

fn version(candidate: &str) -> Option<(u32, u32)> {
    let output = Command::new(candidate).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut parts = text
        .strip_prefix("GNU Make ")?
        .split(|character: char| !character.is_ascii_digit());
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}
