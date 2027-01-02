//! Which module config each generated SDK header comes from.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// Source directories by the path of the header below the include directory.
#[derive(Default)]
pub struct HeaderOrigins(BTreeMap<String, String>);

impl HeaderOrigins {
    /// Adds the files of one module. Those outside `include` are no SDK headers.
    pub fn add(&mut self, written: Vec<PathBuf>, include: &Path, directory: &Path) {
        for path in written {
            if let Ok(header) = path.strip_prefix(include) {
                self.0.insert(portable(header), portable(directory));
            }
        }
    }
}

fn portable(path: &Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

impl fmt::Display for HeaderOrigins {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (header, directory) in &self.0 {
            writeln!(f, "{header}\t{directory}")?;
        }
        Ok(())
    }
}
