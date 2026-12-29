//! Fault-injection inputs for tests in debug builds.
//!
//! A test that starts a tool passes these inputs as environment variables. A
//! test inside the same process cannot change its environment safely, so it
//! registers an override here instead. An override takes precedence over the
//! environment variable of the same name. Release builds never read either.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::sync::{Mutex, MutexGuard, PoisonError};

static OVERRIDES: Mutex<BTreeMap<&'static str, OsString>> = Mutex::new(BTreeMap::new());

fn overrides() -> MutexGuard<'static, BTreeMap<&'static str, OsString>> {
    OVERRIDES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Register an override for every thread of this process.
pub fn set(name: &'static str, value: impl Into<OsString>) {
    overrides().insert(name, value.into());
}

/// Remove the override; the environment variable applies again.
pub fn clear(name: &'static str) {
    overrides().remove(name);
}

/// The override of `name`, or its environment variable.
#[must_use]
pub fn var_os(name: &str) -> Option<OsString> {
    let value = overrides().get(name).cloned();
    value.or_else(|| std::env::var_os(name))
}

/// Like [`var_os`]; a value that is not UTF-8 counts as absent.
#[must_use]
pub fn var(name: &str) -> Option<String> {
    var_os(name).and_then(|value| value.into_string().ok())
}

#[cfg(test)]
mod tests {
    #[test]
    fn override_wins_until_it_is_cleared() {
        const NAME: &str = "AROS_TEST_FAULT_UNIT";
        assert_eq!(super::var(NAME), None);
        super::set(NAME, "point");
        let seen = std::thread::spawn(|| super::var(NAME)).join().unwrap();
        assert_eq!(seen.as_deref(), Some("point"));
        super::clear(NAME);
        assert_eq!(super::var_os(NAME), None);
        assert!(super::var_os("PATH").is_some());
    }
}
