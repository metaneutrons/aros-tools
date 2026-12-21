//! Positional operands and language-specific compiler options.
use super::{classify, classify_cxx, cxx_only, push_unique, split_flags, FlagSet, VarScope};

fn forced_header(
    word: &str,
    scope: &VarScope,
    line: usize,
    dir: &std::path::Path,
) -> Option<String> {
    if word.starts_with(['-', '/']) || word.contains(['"', '\'', '\\', ';', '\x60', '|', ' ']) {
        return None;
    }
    // Bare headers use the compiler's include search path.
    let path = if word.contains('$') {
        crate::includes::resolve_include_argument_at(word, scope, line, dir).ok()??
    } else {
        word.to_owned()
    };
    let relative = path
        .strip_prefix("${AROS_SOURCE_DIR}/")
        .or_else(|| path.strip_prefix("${AROS_BUILD_DIR}/"))
        .unwrap_or(&path);
    (!relative.is_empty()
        && !relative.starts_with('/')
        && !relative.split('/').any(|p| p == "..")
        && relative
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.+-".contains(&b)))
    .then_some(path)
}

pub(super) fn classify_compiler_words(
    expanded: &str,
    key: &str,
    scope: &VarScope,
    line: usize,
    directory: Option<&std::path::Path>,
    set: &mut FlagSet,
) {
    let mut tokens = split_flags(expanded).into_iter().peekable();
    while let Some(tok) = tokens.next() {
        if key != "USER_CXXFLAGS" && crate::includes::SEPARATE_FLAGS.contains(&tok) {
            // The include collector owns both words, including diagnostics.
            if tokens.peek().is_some_and(|word| !word.starts_with('-')) {
                tokens.next();
            } else {
                push_unique(&mut set.skipped, tok.to_owned());
            }
        } else if tok == "-include" {
            let path = tokens
                .peek()
                .and_then(|word| forced_header(word, scope, line, directory?));
            if let Some(path) = path {
                tokens.next();
                // SHELL keeps each pair together through CMake de-duplication.
                let opt = format!("SHELL:-include \"{path}\"");
                let opt = match key {
                    "USER_CXXFLAGS" => cxx_only(&opt),
                    "USER_CFLAGS" => format!("$<$<COMPILE_LANGUAGE:C>:{opt}>"),
                    _ => opt,
                };
                push_unique(&mut set.compile_options, opt);
            } else {
                push_unique(&mut set.skipped, tok.to_owned());
            }
        } else if matches!(tok, "-ffloat-store" | "-fno-tree-loop-distribute-patterns")
            && scope.raw_at("AROS_TOOLCHAIN", 0).as_deref() == Some("gnu")
        {
            // These are mandatory literal GNU switches, not optional
            // configure features. A file-local assignment cannot opt in.
            let opt = if key == "USER_CXXFLAGS" {
                cxx_only(tok)
            } else {
                tok.to_owned()
            };
            push_unique(&mut set.compile_options, opt);
        } else if key == "USER_CXXFLAGS" {
            classify_cxx(tok, set);
        } else {
            classify(tok, set);
        }
    }
}
