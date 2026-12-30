//! The third-party notices delivered with this repository's own programs.
//!
//! One text document covers the Rust crates and the Rust standard library the
//! programs are linked with. It depends on `Cargo.lock` and on the Rust
//! release only, so every host writes the same bytes.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::ContractError;
use crate::collector_notices::crate_notices;
use crate::rust_library_notices::{LIBRARY_NOTICE, rust_library_notices};

/// The document for the programs of `packages`.
///
/// # Errors
///
/// Fails when the lock, a vendored crate or the notices of the Rust library
/// cannot be read completely.
pub fn third_party_notices(
    repository_root: &Path,
    vendor: &Path,
    rust_sysroot: &Path,
    packages: &[&str],
) -> Result<String, ContractError> {
    let root = fs::canonicalize(repository_root)
        .map_err(|_| ContractError::environment("the repository root cannot be resolved"))?;
    let mut document = String::from(
        "Third-party notices for aros-tools\n\n\
         aros-tools itself is covered by the file LICENSE. The programs also\n\
         contain the works of others listed here, in two parts: the Rust crates\n\
         and the Rust standard library.\n\n",
    );
    let rule = "#".repeat(78);
    let _ = write!(document, "{rule}\nPart 1: ");
    document.push_str(&crate_notices(
        &root.join("Cargo.lock"),
        vendor,
        packages,
        "aros-tools",
    )?);

    let mut library = rust_library_notices(rust_sysroot)?;
    let notice = library
        .remove(LIBRARY_NOTICE)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|html| plain_text(&html))
        .ok_or_else(|| {
            ContractError::environment("the Rust library notice is not readable HTML")
        })?;
    let _ = write!(document, "\n{rule}\nPart 2: {}\n", notice.trim());
    for (name, text) in library {
        // The compiler ships texts for all its parts; the library's notice
        // refers to some of them by their license identifier.
        let identifier = Path::new(&name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        if !notice.contains(identifier) {
            continue;
        }
        let text = String::from_utf8(text).map_err(|_| {
            ContractError::environment(format!("the Rust license text `{name}` is not UTF-8"))
        })?;
        let _ = write!(
            document,
            "\n{}\nLicense text of {identifier}\n\n{}\n",
            "=".repeat(78),
            text.trim_end()
        );
    }
    Ok(document)
}

/// The text of the notice's simple HTML. Tags are dropped, `<pre>` keeps its
/// lines, and an unknown entity or an unclosed tag is an error.
fn plain_text(html: &str) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut rest = html.split_once("<body>")?.1.split_once("</body>")?.0;
    let mut preformatted = false;
    while !rest.is_empty() {
        let (text, tag, after) = match rest.split_once('<') {
            None => (rest, "", ""),
            Some((text, tail)) => {
                let (tag, after) = tail.split_once('>')?;
                (text, tag, after)
            }
        };
        for (index, part) in text.split('\n').enumerate() {
            if index > 0 || lines.is_empty() {
                lines.push(String::new());
            }
            let decoded = decode(part)?;
            let line = lines.last_mut()?;
            if preformatted {
                line.push_str(&decoded);
            } else if line.is_empty() {
                line.push_str(decoded.trim_start());
            } else {
                line.push_str(&decoded);
            }
        }
        match tag.split_whitespace().next().unwrap_or_default() {
            "pre" => preformatted = true,
            "/pre" => preformatted = false,
            _ => {}
        }
        rest = after;
    }
    let mut output = String::new();
    let mut blank = false;
    for line in lines {
        let line = line.trim_end();
        if line.is_empty() {
            blank = true;
            continue;
        }
        if blank && !output.is_empty() {
            output.push('\n');
        }
        blank = false;
        output.push_str(line);
        output.push('\n');
    }
    Some(output)
}

fn decode(text: &str) -> Option<String> {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, tail)) = rest.split_once('&') {
        output.push_str(before);
        let (entity, after) = tail.split_once(';')?;
        output.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "nbsp" => ' ',
            _ => char::from_u32(entity.strip_prefix('#')?.parse().ok()?)?,
        });
        rest = after;
    }
    output.push_str(rest);
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_becomes_text_without_losing_a_line() {
        let html = "<head><title>x</title></head><body>\n<h1>Notices</h1>\n\n\n\
                    <p><b>License:</b> MIT</p>\n  <pre>\n  A &#60;a&#64;b&#62;\n\n    \
                    &#34;AS IS&#34; &amp; more\n</pre>\n</body>";
        assert_eq!(
            plain_text(html).unwrap(),
            "Notices\n\nLicense: MIT\n\n  A <a@b>\n\n    \"AS IS\" & more\n"
        );
        for bad in [
            "no body",
            "<body>&unknown;</body>",
            "<body>a & b</body>",
            "<body><p</body>",
        ] {
            assert!(plain_text(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_document_covers_crates_and_library() {
        let directory = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(directory.path()).unwrap();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "Cargo.lock",
            "version = 4\n[[package]]\nname = \"tool\"\nversion = \"1.0.0\"\n\
             dependencies = [\"dep\"]\n[[package]]\nname = \"dep\"\n\
             version = \"2.0.0\"\nsource = \"registry+https://example.invalid\"\n",
        );
        write(
            "vendor/dep-2.0.0/Cargo.toml",
            "[package]\nlicense = \"Zlib\"\n",
        );
        write("vendor/dep-2.0.0/LICENSE", "crate text\n");
        write(
            "sysroot/share/doc/rust/COPYRIGHT-library.html",
            "<body><p>License: MIT</p></body>",
        );
        write("sysroot/share/doc/rust/licenses/MIT.txt", "mit text\n");
        write("sysroot/share/doc/rust/licenses/OFL-1.1.txt", "font text\n");
        let notices = || {
            third_party_notices(
                &root,
                &root.join("vendor"),
                &root.join("sysroot"),
                &["tool"],
            )
        };
        let document = notices().unwrap();
        for text in [
            "- dep 2.0.0: Zlib",
            "crate text",
            "License: MIT",
            "mit text",
        ] {
            assert!(document.contains(text), "{text}");
        }
        assert!(!document.contains("font text"));

        fs::remove_dir_all(root.join("vendor/dep-2.0.0")).unwrap();
        assert!(notices().is_err());
    }
}
