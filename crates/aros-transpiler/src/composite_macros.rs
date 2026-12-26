//! Macros that only combine other macros, replaced by what they stand for.
//!
//! `%fetch_and_build` names variables, writes `#MM` rules and then calls
//! `%fetch` and `%build_with_configure`. Its text is taken from the source
//! tree's own templates, so the parser meets the same inner macros a recipe
//! could have written itself and needs no second model of the outer one.

use crate::genmf_projection::{expand_text, ExpandedText, Limits, MacroExpansionFrame};
use crate::parser::{join_continuations, macro_arg, macro_invocations};
use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::Path;

/// The combining macros of `config/make-autotools.tmpl`.
const COMPOSITES: [&str; 3] = [
    "fetch_and_build",
    "fetch_and_build_gnu",
    "fetch_and_build_gnu_development",
];

/// Expands one macro call of a recipe in `directory` with the templates of
/// the source tree.
pub fn expand_call(call: &str, directory: &Path, root: &Path) -> Result<ExpandedText, String> {
    // The expander accepts no path with a symbolic link.
    let resolve = |path: &Path| {
        std::fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    expand_text(
        &format!("{}\n", call.trim()),
        &resolve(directory)?.join("mmakefile.src"),
        &resolve(root)?.join("config/make.tmpl"),
        Limits::default(),
    )
    .map_err(|error| error.to_string())
}

/// Replaces the combining macros of `content`.
///
/// Packages for the build machine stay as they are. They make up the
/// historic cross toolchain, which this build receives ready-made. A call
/// that the templates cannot expand stays as well.
pub fn inline<'a>(content: &'a str, file: &Path, root: &Path) -> Cow<'a, str> {
    if !content.contains("%fetch_and_build") {
        return Cow::Borrowed(content);
    }
    let joined = join_continuations(content);
    let mut calls = macro_invocations(&joined)
        .into_iter()
        .filter(|call| {
            COMPOSITES.contains(&call.name.as_str())
                && macro_arg(&call.args, "compiler").as_deref() != Some("host")
        })
        .filter_map(|call| {
            Some((
                call.line,
                expand(joined.lines().nth(call.line)?, file, root)?,
            ))
        })
        .peekable();
    if calls.peek().is_none() {
        return Cow::Borrowed(content);
    }
    let mut output = String::with_capacity(content.len());
    for (line, text) in joined.lines().enumerate() {
        if let Some((_, expansion)) = calls.next_if(|(at, _)| *at == line) {
            output.push_str(&expansion);
        } else {
            output.push_str(text);
            output.push('\n');
        }
    }
    Cow::Owned(output)
}

fn expand(call: &str, file: &Path, root: &Path) -> Option<String> {
    let expanded = expand_call(call, file.parent()?, root).ok()?;
    let mut output = String::new();
    let mut inner: Option<&[MacroExpansionFrame]> = None;
    for line in &expanded.provenance {
        // The templates append a closing block without a call of its own.
        if line.top_level_source_invocation.is_none() {
            continue;
        }
        let depth = line
            .macro_stack
            .iter()
            .position(|frame| !COMPOSITES.contains(&frame.name.as_str()));
        let Some(depth) = depth else {
            inner = None;
            output.push_str(&expanded.text[line.output_start_byte..line.output_end_byte]);
            continue;
        };
        let frames = &line.macro_stack[..=depth];
        if inner == Some(frames) {
            continue;
        }
        inner = Some(frames);
        let frame = &frames[depth];
        write!(output, "%{}", frame.name).ok()?;
        for (name, value) in &frame.arguments {
            let Some(value) = value else { continue };
            if value.contains(['"', '\n']) {
                return None;
            }
            write!(output, " {name}=\"{value}\"").ok()?;
        }
        output.push('\n');
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const TEMPLATES: &str = "\
%define fetch mmake=/A archive=/A
%(mmake) :
\tfetch %(archive)
%end
%define build_with_configure mmake=/A srcdir= compiler=target
%(mmake)-srcdir := %(srcdir)
%end
%define fetch_and_build mmake=/A package=/A version=/A compiler=target
#MM- %(mmake)-quick : %(mmake)--quick
%(mmake)-archbase ?= %(package)-%(version)
%fetch mmake=\"%(mmake)--fetch\" archive=\"$(%(mmake)-archbase)\"
%build_with_configure mmake=\"%(mmake)-\" srcdir=\"$(PORTSDIR)/$(%(mmake)-archbase)\" compiler=\"%(compiler)\"
%end
";

    fn tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("config")).unwrap();
        fs::write(root.path().join("config/make.tmpl"), TEMPLATES).unwrap();
        root
    }

    #[test]
    fn a_combining_macro_becomes_its_inner_macros() {
        let root = tree();
        let text = "A := 1\n%fetch_and_build mmake=tool package=tool \\\n  version=$(V)\nB := 2\n";
        assert_eq!(
            inline(text, &root.path().join("mmakefile.src"), root.path()),
            "A := 1\n\
             #MM- tool-quick : tool--quick\n\
             tool-archbase ?= tool-$(V)\n\
             %fetch archive=\"$(tool-archbase)\" mmake=\"tool--fetch\"\n\
             %build_with_configure compiler=\"target\" mmake=\"tool-\" \
             srcdir=\"$(PORTSDIR)/$(tool-archbase)\"\n\
             B := 2\n"
        );
    }

    #[test]
    fn packages_for_the_build_machine_stay() {
        let root = tree();
        let text = "%fetch_and_build mmake=gcc package=gcc version=1 compiler=host\n";
        let kept = inline(text, &root.path().join("mmakefile.src"), root.path());
        assert!(matches!(kept, Cow::Borrowed(same) if same == text));
    }
}
