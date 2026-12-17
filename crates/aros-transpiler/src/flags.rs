//! Preprocessor and codegen flag propagation from `mmakefile.src` to CMake.
//!
//! The historic build folds `USER_CPPFLAGS`, `USER_CFLAGS` and
//! `USER_CXXFLAGS` into the flags handed to each matching compile (see
//! `config/make.tmpl`, the
//! `%compile_q` definition). Modules rely on this for semantics, not just for
//! tuning: `rom/devs/ahci` sets `-D__OOP_NOMETHODBASES__`, and its library base
//! struct declares the method-base fields only inside
//! `#if defined(__OOP_NOMETHODBASES__)`. Without the define, every use of those
//! fields fails to compile.
//!
//! Scope is deliberately narrow. Flags can change code generation, so the
//! collector preserves only forms with explicit, portable Make semantics:
//!
//! * `-D` / `-U` in their simple forms, i.e. a plain identifier with an
//!   optional unquoted value. These carry meaning the source cannot do without.
//! * Explicit source language modes, C++ exception/RTTI modes, supported
//!   instruction-set switches, and lexically safe literal warning options.
//! * A small map of well-known Make variables with stable meanings, such as
//!   `$(CFLAGS_GENERAL_REGS_ONLY)` for x86_64 interrupt code.
//!
//! Everything else is skipped and reported. Aggregate warning variables
//! (`$(NOWARN_FLAGS)`, `$(PARANOIA_CFLAGS)`) are not imported wholesale;
//! defines built with `$(shell ...)` would make output non-reproducible; and
//! quoted values are frequently not compiler defines at all but arguments for
//! a nested CMake build.
//!
//! The standalone file summary describes the final assignments. Build
//! declarations consume snapshots taken at their individual invocation lines.

mod compiler_words;
#[cfg(test)]
mod declaration_tests;
pub(crate) mod declarations;
mod features;
use compiler_words::classify_compiler_words;
pub(crate) use declarations::{DeclarationFlags, FlagReport};

use crate::make_vars::VarScope;
use serde::{Deserialize, Serialize};

/// Flags collected from one `mmakefile.src`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FlagSet {
    /// Preprocessor definitions without the `-D`, e.g. `FOO` or `BAR=1`.
    pub defines: Vec<String>,
    /// Names to undefine, without the `-U`.
    pub undefines: Vec<String>,
    /// Allowlisted codegen options, verbatim.
    pub compile_options: Vec<String>,
    /// Driver-level link options from `USER_LDFLAGS`.
    #[serde(default)]
    pub link_options: Vec<String>,
    /// Compiler-spec switches from `USER_LDFLAGS` which select or suppress part
    /// of the default link set. They are driver switches, so they must never
    /// reach ld.lld; they are carried as facts instead.
    #[serde(default)]
    pub spec_switches: Vec<String>,

    /// Flag tokens that were not propagated, for reporting.
    pub skipped: Vec<String>,
    /// A file summary cannot distinguish reassigned module flags. After
    /// declaration evaluation this records unresolved replacement scopes.
    pub ambiguous: bool,
    /// Definitions that apply only to one architecture, as `(tag, define)`.
    pub arch_defines: Vec<(String, String)>,
    /// Codegen options that apply only to one architecture.
    pub arch_compile_options: Vec<(String, String)>,
    /// Conditions whose flags were dropped because the condition is not a
    /// simple architecture test.
    pub skipped_conditions: Vec<String>,
}

/// Maps a Make conditional onto an architecture tag, if it is a plain test on a
/// target parameter.
///
/// `ifeq ($(AROS_TARGET_CPU),x86_64)` guards
/// `USER_CFLAGS += $(CFLAGS_GENERAL_REGS_ONLY)` in both rom/exec and
/// rom/kernel. Applying that unconditionally puts -mgeneral-regs-only on
/// aarch64 too, where the kernel's inline assembly needs the FP registers and
/// the build fails with "instruction requires: fp-armv8".
fn condition_tag(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("ifeq")?.trim_start();
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    let (lhs, rhs) = inner.split_once(',')?;
    let var = lhs.trim().strip_prefix("$(")?.strip_suffix(')')?;
    let value = rhs.trim();
    if value.is_empty() || value.contains('$') {
        return None;
    }
    match var {
        // The CPU and the platform are both tag forms in their own right.
        "AROS_TARGET_CPU" | "CPU" | "AROS_TARGET_PLATFORM" | "ARCH" => {
            Some(value.trim_matches('"').to_owned())
        }
        _ => None,
    }
}

/// Make variables usable inside a define name or value.
fn map_var(name: &str) -> Option<&'static str> {
    match name {
        // config/make.cfg.in composes this relative path from the fixed
        // `boot` directory and the target architecture. The supported target
        // contract keeps AROS_TARGET_SUFFIX empty.
        "AROS_DIR_BOOTARCH" => Some("boot/${AROS_TARGET_PLATFORM}"),
        _ => crate::dirs::target_parameter(name),
    }
}

/// Make variables that expand to a codegen flag we are willing to pass on.
fn map_flag_var(name: &str) -> Option<&'static str> {
    match name {
        // rom/exec needs this on x86_64: interrupt-context code must not touch
        // SSE registers.
        "CFLAGS_GENERAL_REGS_ONLY" => Some("-mgeneral-regs-only"),
        // config/compiler.cfg.in exposes each supported C language mode as a
        // named Make variable. These names have direct, toolchain-independent
        // spellings, so retain the requested mode without reading generated
        // host configuration.
        "CFLAGS_C89" => Some("-std=c89"),
        "CFLAGS_GNU89" => Some("-std=gnu89"),
        "CFLAGS_C99" => Some("-std=c99"),
        "CFLAGS_GNU99" => Some("-std=gnu99"),
        "CFLAGS_C11" => Some("-std=c11"),
        "CFLAGS_GNU11" => Some("-std=gnu11"),
        "CFLAGS_C17" => Some("-std=c17"),
        "CFLAGS_GNU17" => Some("-std=gnu17"),
        // Mesa deliberately relies on type-punning. Keep the build-system
        // spelling instead of trusting a declaration-local reassignment of
        // this global toolchain variable.
        "CFLAGS_NO_BUILTIN" => Some("-fno-builtin"),
        "CFLAGS_NO_STRICT_ALIASING" => Some("-fno-strict-aliasing"),
        _ => None,
    }
}

fn map_cxx_flag_var(name: &str) -> Option<&'static str> {
    match name {
        // config/compiler.cfg.in exposes these standard modes as named Make
        // variables. Preserve the requested mode and scope it to C++ below.
        "CXXFLAGS_CXX98" => Some("-std=c++98"),
        "CXXFLAGS_GNU98" => Some("-std=gnu++98"),
        "CXXFLAGS_CXX03" => Some("-std=c++03"),
        "CXXFLAGS_GNU03" => Some("-std=gnu++03"),
        "CXXFLAGS_CXX11" => Some("-std=c++11"),
        "CXXFLAGS_GNU11" => Some("-std=gnu++11"),
        "CXXFLAGS_CXX14" => Some("-std=c++14"),
        "CXXFLAGS_GNU14" => Some("-std=gnu++14"),
        "CXXFLAGS_CXX17" => Some("-std=c++17"),
        "CXXFLAGS_GNU17" => Some("-std=gnu++17"),
        "CXXFLAGS_GNU20" => Some("-std=gnu++20"),
        "CXXFLAGS_CXX20" => Some("-std=c++20"),
        "CXXFLAGS_CXX23" => Some("-std=c++23"),
        "CXXFLAGS_GNU23" => Some("-std=gnu++23"),
        // These feature variables are tested by configure and have a shared
        // GCC/Clang spelling. In C++ flags they preserve the declaration's
        // exception and RTTI mode.
        "CFLAGS_EXCEPTIONS" => Some("-fexceptions"),
        "CFLAGS_NO_EXCEPTIONS" => Some("-fno-exceptions"),
        "CFLAGS_RTTI" => Some("-frtti"),
        "CFLAGS_NO_RTTI" => Some("-fno-rtti"),
        // Moira requires this exact compatibility diagnostic policy with
        // current Clang while its integer if-constexpr conditions remain.
        "NOWARN_NARROWING" => Some("-Wno-c++11-narrowing"),
        _ => None,
    }
}

pub(crate) fn declared_cxx_standard(scope: &VarScope) -> Result<String, String> {
    let mut modes = collect_flags_at(scope, usize::MAX)
        .compile_options
        .into_iter()
        .filter(|option| option.starts_with("$<$<COMPILE_LANGUAGE:CXX>:-std="));
    match (modes.next(), modes.next()) {
        (Some(mode), None) => Ok(mode),
        _ => Err("expected one declared C++ language standard".into()),
    }
}

fn cxx_only(option: &str) -> String {
    format!("$<$<COMPILE_LANGUAGE:CXX>:{option}>")
}

/// Whether one warning-policy token can be forwarded without invoking a shell
/// or changing the target/ABI. GNU Make passes USER_*FLAGS as compiler argv;
/// preserving literal `-W...` tokens is therefore part of the declaration's
/// semantics, not a toolchain guess. Keep the alphabet narrower than Clang's
/// option grammar so separators, quoting and generator syntax fail closed.
fn safe_warning_option(option: &str) -> bool {
    option.starts_with("-W")
        && option.len() > 2
        && option.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '+' | '_' | '.' | '=')
        })
}

/// Make roots accepted in a direct-linker `-L` option.
///
/// A private archive is useful only inside this build tree. Mapping the roots
/// here also prevents a local assignment such as `GENDIR := /tmp/other` from
/// smuggling an arbitrary host directory into the generated link command.
fn map_link_dir_var(name: &str) -> Option<&'static str> {
    match name {
        "AROS_LIB" | "AROS_CONTRIB_LIB" | "AROS_DEVELOPER" | "AROS_DIR_DEVELOPER"
        | "AROS_TESTS" | "AROS_DEBUG" => crate::dirs::build_location(name),
        "TOP" | "TARGETDIR" => Some("${AROS_BUILD_DIR}"),
        "GENDIR" => Some("${AROS_BUILD_DIR}/gen"),
        _ => None,
    }
}

/// Resolves `$(VAR)` occurrences in a define name or value.
///
/// Returns `None` if any variable is not one we map, so the caller can skip the
/// token rather than emit a half-substituted define.
fn resolve_vars(text: &str) -> Option<String> {
    if !text.contains("$(") {
        return Some(text.to_owned());
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find(')')?;
        let name = &after[..end];
        out.push_str(map_var(name)?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Recognises the Make spellings of a string-literal define value.
///
/// `"\"pc\""` and `\"C:\"` yield `pc` and `C:` respectively.  The first
/// form protects the complete compiler argument with shell quotes; the second
/// is the ordinary AROS spelling when the value itself contains no spaces.
/// Splits a flag list on whitespace, but keeps a `$(...)` call together.
///
/// `-DISODATE="\"$(shell date '+%Y-%m-%d')\""` is one flag containing two
/// spaces. Splitting on whitespace alone cut it into three fragments, and the
/// define was reported as unsupported instead of being carried over.
fn split_flags(raw: &str) -> Vec<&str> {
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    let mut quoted_command = false;

    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\x60' => quoted_command = !quoted_command,
            b'(' | b'{' => depth += 1,
            b')' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if b.is_ascii_whitespace() && depth == 0 && !quoted_command {
            if let Some(st) = start.take() {
                out.push(&raw[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        out.push(&raw[st..]);
    }
    out
}

/// Maps `$(shell date '+<fmt>')` onto a CMake variable holding that date.
///
/// 52 mmakefiles stamp a build date into a define this way, all but one as
/// ADATE with `%d.%m.%Y`; rom/dos uses ISODATE with `%Y-%m-%d`, and without it
/// banner.c does not compile. The formats are strftime, which is also what
/// CMake's string(TIMESTAMP) takes, so AROS.cmake fills these in at configure
/// time. An unlisted format returns None and is reported as a skipped flag
/// rather than guessed at.
fn map_shell_date(value: &str) -> Option<String> {
    let start = value.find("$(shell ")?;
    let rest = &value[start..];
    let end = rest.find(')')?;
    let call = &rest[8..end].trim();

    let fmt = call
        .strip_prefix("date")?
        .trim()
        .trim_matches(|c| c == '\'' || c == '"')
        .trim()
        .trim_matches(|c| c == '\'' || c == '"')
        .strip_prefix('+')?;

    let var = match fmt {
        "%d.%m.%Y" => "${AROS_BUILD_DATE_DMY}",
        "%Y-%m-%d" => "${AROS_BUILD_DATE_ISO}",
        _ => return None,
    };

    let mut out = String::with_capacity(value.len());
    out.push_str(&value[..start]);
    out.push_str(var);
    out.push_str(&rest[end + 1..]);
    Some(out)
}

fn string_literal_value(raw: &str) -> Option<String> {
    let t = raw.trim();
    if let Some(inner) = t.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return inner
            .strip_prefix("\\\"")
            .and_then(|v| v.strip_suffix("\\\""))
            .map(ToOwned::to_owned);
    }
    if let Some(inner) = t
        .strip_prefix("\\\"")
        .and_then(|value| value.strip_suffix("\\\""))
    {
        return Some(inner.to_owned());
    }
    t.strip_prefix('\'')
        .and_then(|v| v.strip_suffix('\''))
        .and_then(|v| v.strip_prefix('"'))
        .and_then(|v| v.strip_suffix('"'))
        .map(ToOwned::to_owned)
}

/// Whether a name is usable as a C identifier once CMake substitutes any
/// variable reference in it.
fn is_identifier_shaped(name: &str) -> bool {
    let bare = name
        .replace("${AROS_TARGET_PLATFORM}", "x")
        .replace("${AROS_TARGET_LEGACY_PLATFORM}", "x")
        .replace("${AROS_TARGET_CPU}", "x")
        .replace("${AROS_TARGET_CPU32}", "x")
        .replace("${AROS_TARGET_FAMILY}", "x");
    let bare = bare
        .replace("${AROS_TARGET_VARIANT}", "x")
        .replace("${AROS_TARGET_ICONSET}", "x");
    !bare.is_empty()
        && bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !bare.starts_with(|c: char| c.is_ascii_digit())
}

/// Removes one simple shell-quote pair around a flag token.
///
/// MetaMake uses this for the imported FreeBSD `__FBSDID` no-op macro:
/// `'-D__FBSDID(x)='`. Keep the recognition deliberately narrow: a quoted
/// argument containing whitespace, another quote, or an escape sequence is
/// not a standalone compiler flag we can safely reinterpret here.
fn unquote_simple_shell_token(token: &str) -> Option<&str> {
    let bytes = token.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    let quote = bytes[0];
    if !matches!(quote, b'\'' | b'"') || bytes.last().copied() != Some(quote) {
        return None;
    }

    let inner = &token[1..token.len() - 1];
    if inner.contains(char::is_whitespace) || inner.contains(quote as char) || inner.contains('\\')
    {
        return None;
    }
    Some(inner)
}

/// Recognises a safe no-op function-like preprocessor definition.
///
/// CMake deliberately drops function-like definitions supplied through
/// `target_compile_definitions()`. The only portable route is a raw `-D`
/// compiler option, which is safe to preserve only for an empty replacement
/// and ordinary C identifiers in the macro name and parameter list.
fn empty_function_like_define(body: &str) -> bool {
    let Some((name, parameters_and_value)) = body.split_once('(') else {
        return false;
    };
    let Some(parameters) = parameters_and_value.strip_suffix(")=") else {
        return false;
    };

    let identifier = |value: &str| {
        !value.is_empty()
            && !value.starts_with(|c: char| c.is_ascii_digit())
            && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };

    identifier(name) && (parameters.is_empty() || parameters.split(',').all(identifier))
}

/// Accepts only the simple define forms: an identifier, optionally followed by
/// `=` and an unquoted value.
fn simple_define(body: &str) -> Option<String> {
    if body.is_empty() {
        return None;
    }
    let (name, value) = match body.split_once('=') {
        Some((n, v)) => (n, Some(v)),
        None => (body, None),
    };

    // A string-literal define is written `NAME="\"value\""` in Make, e.g.
    // rom/kernel's -DAROS_ARCHITECTURE. Reduce it to NAME="value" and let CMake
    // do the escaping. Anything else containing quotes is refused: the same
    // shape appears in arguments meant for a nested CMake build, such as
    // -DCMAKE_CXX_FLAGS="...".
    if let Some(v) = value {
        if let Some(inner) = string_literal_value(v) {
            let name = resolve_vars(name)?;
            if !is_identifier_shaped(&name) {
                return None;
            }
            // A build-date stamp is the one $(shell ...) form worth carrying
            // over; everything else stays unresolved and gets reported.
            let inner = if inner == "\x60date +%-d.%-m.%Y\x60" {
                "${AROS_BUILD_DATE_DMY_SHORT}".to_owned()
            } else if inner.contains("$(shell ") {
                map_shell_date(&inner)?
            } else {
                resolve_vars(&inner)?
            };
            // CMake passes compile definitions without a shell, but semicolon
            // still separates list elements and `$` can begin a generator
            // expression.  Keep the accepted payload printable and literal;
            // paths, URLs and Amiga volume names legitimately use `/` and `:`.
            let probe = inner
                .replace("${AROS_TARGET_PLATFORM}", "x")
                .replace("${AROS_TARGET_LEGACY_PLATFORM}", "x")
                .replace("${AROS_TARGET_CPU}", "x")
                .replace("${AROS_TARGET_CPU32}", "x")
                .replace("${AROS_TARGET_FAMILY}", "x")
                .replace("${AROS_TARGET_VARIANT}", "x")
                .replace("${AROS_TARGET_ICONSET}", "x")
                .replace("${AROS_BUILD_DATE_DMY}", "x")
                .replace("${AROS_BUILD_DATE_DMY_SHORT}", "x")
                .replace("${AROS_BUILD_DATE_ISO}", "x");
            if probe.contains(['"', '\\', ';', '$', '`'])
                || probe.contains(char::is_whitespace)
                || probe.chars().any(char::is_control)
            {
                return None;
            }
            return Some(format!("{name}=\"{inner}\""));
        }
    }

    // Quotes and backslashes otherwise mean shell/Make quoting we will not
    // reproduce.
    if body.contains('"') || body.contains('\'') || body.contains('\\') {
        return None;
    }

    let name = resolve_vars(name)?;
    if !is_identifier_shaped(&name) {
        return None;
    }

    match value {
        None => Some(name),
        Some(v) => {
            let v = resolve_vars(v)?;
            // Keep values simple: identifiers, numbers, dots.
            let probe = v
                .replace("${AROS_TARGET_PLATFORM}", "x")
                .replace("${AROS_TARGET_LEGACY_PLATFORM}", "x")
                .replace("${AROS_TARGET_CPU}", "x")
                .replace("${AROS_TARGET_CPU32}", "x")
                .replace("${AROS_TARGET_FAMILY}", "x")
                .replace("${AROS_TARGET_VARIANT}", "x")
                .replace("${AROS_TARGET_ICONSET}", "x");
            // An empty replacement is a valid object-like macro (`-DNAME=`),
            // used by AROS to make optional calling-convention annotations
            // disappear on targets that do not need them.
            if !probe.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '+' | ':' | '=')
            }) {
                return None;
            }
            Some(format!("{name}={v}"))
        }
    }
}

/// Retain architecture tags only while the assignment that contributed them
/// is in scope. A replacement of one lane must not reset the other lane.
fn collect_conditional(
    joined: &str,
    scope: &VarScope,
    line: usize,
) -> (Vec<(String, String)>, Vec<String>) {
    use crate::make_vars::{assignment_tokens, AssignmentKind};
    let mut out: Vec<(&str, String, String)> = Vec::new();
    let mut skipped = Vec::new();
    let mut stack = Vec::new();
    for (at, raw) in joined.lines().take(line).enumerate() {
        if raw.starts_with('\t') {
            continue;
        }
        let text = raw.trim();
        if crate::make_lines::is_conditional_open(text) {
            let tag = condition_tag(text);
            if tag.is_none() && stack.is_empty() {
                skipped.push(text.to_owned());
            }
            stack.push(tag);
        } else if text == "else" || text.starts_with("else ") {
            if let Some(active) = stack.last_mut() {
                *active = None;
            }
        } else if text.split('#').next().is_some_and(|s| s.trim() == "endif") {
            stack.pop();
        } else if let Some((key, value, kind)) = assignment_tokens(text) {
            if !matches!(key, "USER_CPPFLAGS" | "USER_CFLAGS") {
                continue;
            }
            if stack.is_empty()
                && matches!(
                    kind,
                    AssignmentKind::SimpleSet | AssignmentKind::RecursiveSet
                )
            {
                out.retain(|(name, _, _)| *name != key);
            }
            if let [Some(tag)] = stack.as_slice() {
                let binding = if kind == AssignmentKind::SimpleSet {
                    at
                } else {
                    line
                };
                out.push((
                    key,
                    tag.clone(),
                    expand_scoped(value, scope, binding, key, 8),
                ));
            }
        } else if stack.is_empty() {
            if let Ok(Some(key)) = crate::make_vars::undefine_directive(text) {
                out.retain(|(name, _, _)| *name != key);
            }
        }
    }
    (
        out.into_iter()
            .map(|(_, tag, value)| (tag, value))
            .collect(),
        skipped,
    )
}

/// Collects the flags one `mmakefile.src` contributes.
#[must_use]
pub fn collect_flags(content: &str) -> FlagSet {
    collect_flags_in(content, None)
}

pub(crate) fn collect_flags_in(content: &str, directory: Option<&std::path::Path>) -> FlagSet {
    let joined = crate::parser::join_continuations(content);
    let scope = unconditional_scope(&joined);
    let mut set = collect_flags_at_in(&scope, usize::MAX, directory);
    let mut seen = std::collections::HashSet::new();
    set.ambiguous = content.matches("%build_module").count() > 1
        && joined
            .lines()
            .filter_map(crate::make_vars::variable_assignment)
            .any(|(key, _, _)| {
                matches!(key, "USER_CPPFLAGS" | "USER_CFLAGS" | "USER_CXXFLAGS")
                    && !seen.insert(key)
            });
    attach_conditional(&mut set, &joined, &scope, usize::MAX);
    set.defines.dedup();
    set.undefines.dedup();
    set.compile_options.dedup();
    set.link_options.dedup();
    set.spec_switches.dedup();
    set.skipped.dedup();
    set
}

fn unconditional_scope(joined: &str) -> VarScope {
    // This unprofiled API publishes conditional contributions separately.
    // Keep toolchain and directory bindings symbolic until classification.
    let mut base = String::new();
    for line in crate::make_lines::logical_lines(joined, None) {
        let symbolic =
            crate::make_vars::assignment_tokens(&line.text).is_some_and(|(name, _, _)| {
                map_var(name).is_some()
                    || features::candidates(name).is_some()
                    || map_flag_var(name).is_some()
                    || map_cxx_flag_var(name).is_some()
                    || map_link_dir_var(name).is_some()
            });
        if !line.conditional_syntax && !line.text.starts_with('\t') && !symbolic {
            base.push_str(&line.text);
        }
        // Keep the invocation offsets of the continuation-joined input.
        base.push('\n');
    }
    crate::make_vars::collect_vars(&base)
}

fn attach_conditional(set: &mut FlagSet, content: &str, scope: &VarScope, line: usize) {
    let (conditional, skipped_conditions) = collect_conditional(content, scope, line);
    set.skipped_conditions = skipped_conditions;
    for (tag, raw) in conditional {
        let mut bucket = FlagSet::default();
        for tok in split_flags(&raw) {
            classify(tok, &mut bucket);
        }
        for d in bucket.defines {
            let entry = (tag.clone(), d);
            if !set.arch_defines.contains(&entry) {
                set.arch_defines.push(entry);
            }
        }
        for o in bucket.compile_options {
            let entry = (tag.clone(), o);
            if !set.arch_compile_options.contains(&entry) {
                set.arch_compile_options.push(entry);
            }
        }
        // Anything the classifier could not use is already accounted for by the
        // unconditional pass's report.
    }
}

/// Collects compiler and linker flags as they stand at one build declaration.
///
/// GNU Make freezes the `USER_*` values into the build macro at its invocation
/// line. Reading the file's final assignment leaks later flags into earlier
/// targets when one mmakefile declares several variants. A concrete target
/// context has already selected every decidable conditional assignment in
/// [`VarScope`]. An unresolved conditional append cannot invalidate the known
/// prefix accumulated outside the branch, while an unresolved replacement
/// makes the variable unusable.
#[must_use]
pub(crate) fn collect_flags_at(scope: &VarScope, line: usize) -> FlagSet {
    collect_flags_at_in(scope, line, None)
}

fn compiler_flags_at(
    scope: &VarScope,
    line: usize,
    directory: Option<&std::path::Path>,
) -> FlagSet {
    compiler_flags_with(scope, line, directory, |_, _, _| None)
}

fn compiler_flags_with(
    scope: &VarScope,
    line: usize,
    directory: Option<&std::path::Path>,
    mut project: impl FnMut(&str, &str, &str) -> Option<String>,
) -> FlagSet {
    let mut set = FlagSet::default();

    for key in ["USER_CPPFLAGS", "USER_CFLAGS", "USER_CXXFLAGS"] {
        // Keep independently valid literals in a frozen assignment, even
        // when individual references cannot be resolved.
        let (raw, binding) = if conditionally_replaced_before(scope, key, line) {
            let Some(snapshot) = scope.frozen_raw_at(key, line) else {
                set.skipped.push(format!("$({key})"));
                continue;
            };
            snapshot
        } else if let Some(raw) = scope.raw_at(key, line) {
            (raw, line)
        } else {
            continue;
        };
        let expanded = expand_scoped(&raw, scope, binding, key, 8);
        let selected = project(key, &raw, &expanded).unwrap_or(expanded);
        classify_compiler_words(&selected, key, scope, binding, directory, &mut set);
    }

    set
}

pub(crate) fn collect_flags_at_in(
    scope: &VarScope,
    line: usize,
    directory: Option<&std::path::Path>,
) -> FlagSet {
    finish_flags(
        compiler_flags_at(scope, line, directory),
        scope,
        line,
        directory,
    )
}

fn finish_flags(
    mut set: FlagSet,
    scope: &VarScope,
    line: usize,
    directory: Option<&std::path::Path>,
) -> FlagSet {
    let link_flags = collect_named_link_flags_at(scope, line, "USER_LDFLAGS", directory);
    set.link_options.extend(link_flags.link_options);
    set.spec_switches.extend(link_flags.spec_switches);
    set.skipped.extend(link_flags.skipped);

    set.defines.dedup();
    set.undefines.dedup();
    set.compile_options.dedup();
    set.link_options.dedup();
    set.spec_switches.dedup();
    set.skipped.dedup();
    set
}

/// Collects the linker flags stored in one named Make variable at a build
/// declaration.
///
/// Module templates add `<modname>_LDFLAGS` after their ordinary global link
/// flags. That is the native way for a file containing several declarations
/// to alter only one link; reading only `USER_LDFLAGS` loses that distinction.
#[must_use]
pub(crate) fn collect_named_link_flags_at(
    scope: &VarScope,
    line: usize,
    name: &str,
    directory: Option<&std::path::Path>,
) -> FlagSet {
    let mut set = FlagSet::default();
    if conditionally_replaced_before(scope, name, line) {
        set.skipped.push(format!("$({name})"));
    } else if let Some(raw) = scope.raw_at(name, line) {
        let expanded = expand_scoped(&raw, scope, line, name, 8);
        let words = split_flags(&expanded);
        // Keep only a closed group of distinct, literal archive operands.
        let whole = archive_range(&words, false, false);
        let group = archive_range(&words, true, whole);
        let mut tokens = words.into_iter().peekable();
        while let Some(tok) = tokens.next() {
            if archive_group_prefix(tok).is_some() {
                set.link_options.push(tok.to_owned());
                continue;
            }
            if (whole && matches!(tok, "-Wl,--whole-archive" | "-Wl,--no-whole-archive"))
                || (group && matches!(tok, "-Wl,--start-group" | "-Wl,--end-group"))
            {
                set.link_options.push(tok[4..].to_owned());
                continue;
            }
            if tok == "-L" {
                if let Some(directory) = tokens
                    .peek()
                    .and_then(|path| safe_link_directory(path, directory))
                {
                    push_unique(&mut set.link_options, format!("-L{directory}"));
                    tokens.next();
                    continue;
                }
            }
            classify_link(tok, &mut set, directory);
        }
    }
    set.link_options.dedup();
    set.spec_switches.dedup();
    set.skipped.dedup();
    set
}

/// Keep the declared target archive pattern symbolic until the complete
/// graph is available. Never expand against a possibly stale SDK directory.
pub(crate) fn archive_group_prefix(token: &str) -> Option<&str> {
    let name = token
        .strip_prefix("$(wildcard $(AROS_DEVELOPER)/lib/lib")?
        .strip_suffix("*.a)")?;
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then_some(name)
}

fn literal_library(tok: &str) -> bool {
    tok.strip_prefix("-l").is_some_and(|name| {
        !name.is_empty()
            && name.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.' | '+')
            })
    })
}

// A rescan may contain a separately proven whole-archive range. Do not
// erase the inner range when an outer operand cannot be resolved.
fn archive_range(words: &[&str], rescan: bool, nested_whole: bool) -> bool {
    let (begin, finish) = if rescan {
        ("-Wl,--start-group", "-Wl,--end-group")
    } else {
        ("-Wl,--whole-archive", "-Wl,--no-whole-archive")
    };
    let mut controls = words.iter().copied().enumerate().filter(|(_, w)| {
        if rescan {
            w.contains("start-group") || w.contains("end-group")
        } else {
            w.contains("whole-archive")
        }
    });
    let (Some((start, open)), Some((end, close)), None) =
        (controls.next(), controls.next(), controls.next())
    else {
        return false;
    };
    if (open, close) != (begin, finish) {
        return false;
    }
    let members = &words[start + 1..end];
    if members.is_empty()
        || !members.iter().all(|w| {
            literal_library(w)
                || (rescan && archive_group_prefix(w).is_some())
                || (nested_whole && matches!(*w, "-Wl,--whole-archive" | "-Wl,--no-whole-archive"))
        })
    {
        return false;
    }
    let mut seen = std::collections::BTreeSet::new();
    let repeated = words
        .iter()
        .filter(|w| !seen.insert(**w))
        .collect::<std::collections::BTreeSet<_>>();
    members.iter().all(|w| !repeated.contains(w))
}

/// Whether an unresolved conditional can replace, rather than merely extend,
/// the value known at `line`.
fn conditionally_replaced_before(scope: &VarScope, name: &str, line: usize) -> bool {
    scope.conditionally_assigned_before(name, line)
        && !scope.conditionally_appended_only_before(name, line)
}

pub(crate) fn expand_scoped(
    raw: &str,
    scope: &VarScope,
    line: usize,
    self_name: &str,
    depth: usize,
) -> String {
    if depth == 0 || !raw.contains("$(") {
        return raw.to_owned();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        let Ok(close) = crate::make_expr::reference_end(rest, start) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &rest[start + 2..close];
        let verbatim = &rest[start..=close];
        rest = &rest[close + 1..];
        let compiler = matches!(self_name, "USER_CPPFLAGS" | "USER_CFLAGS" | "USER_CXXFLAGS");
        if compiler
            && scope.optional_flag_absent(name, line)
            && (out.is_empty() || out.ends_with(char::is_whitespace))
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            continue;
        }
        if compiler
            && matches!(
                name.split_once(' ').map(|p| p.0),
                Some("foreach" | "firstword" | "word" | "subst" | "strip")
            )
        {
            // Loops may only depend on their own bindings. Pure string
            // functions may also read unambiguous positional variables.
            let dirs = crate::dirs::DirVars::default();
            let empty = std::path::Path::new("");
            let guard = |variable: &str| {
                let scalar = !name.starts_with("foreach ")
                    && !verbatim.contains("$(foreach ")
                    && !scope.path_is_conditional_at(variable, line)
                    && scope.raw_at(variable, line).is_some_and(|rhs| {
                        crate::make_expr::simple_make_variable_reference(&rhs).is_some()
                            || (!rhs.is_empty()
                                && rhs.bytes().all(|b| {
                                    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')
                                }))
                    });
                (!scalar).then(|| "unproven scalar in compiler expression".into())
            };
            let context = crate::MakeExprContext::new(scope, &dirs, line, empty, empty)
                .without_filesystem()
                .with_guard(&guard);
            match crate::evaluate_make_expr(verbatim, &context) {
                Ok(value) => out.push_str(&value),
                Err(_) => out.push_str(verbatim),
            }
            continue;
        }
        if name == self_name
            || name == "CURDIR"
            || name.starts_with("shell")
            || name.contains(' ')
            || map_var(name).is_some()
            || features::candidates(name).is_some()
            || map_flag_var(name).is_some()
            || map_cxx_flag_var(name).is_some()
            || map_link_dir_var(name).is_some()
        {
            out.push_str(verbatim);
        } else if conditionally_replaced_before(scope, name, line) {
            if let Some((value, assigned)) = scope.frozen_flag_rhs(name, line).filter(|_| compiler)
            {
                out.push_str(&expand_scoped(value, scope, assigned, self_name, depth - 1));
            } else {
                out.push_str(verbatim);
            }
        } else if let Some(value) = scope.raw_at(name, line) {
            out.push_str(&expand_scoped(&value, scope, line, self_name, depth - 1));
        } else {
            out.push_str(verbatim);
        }
    }
    out.push_str(rest);
    out
}

/// Classifies bare flag tokens that arrive without a variable of their own,
/// such as the non-path part of an architecture include declaration.
pub(crate) fn classify_tokens(tokens: &[String]) -> FlagSet {
    let mut set = FlagSet::default();
    for token in tokens {
        classify(token, &mut set);
    }
    set
}

fn classify(tok: &str, set: &mut FlagSet) {
    // Exactly one assembler symbol and one unsigned literal. Do not admit
    // further comma-separated options or arbitrary assembler expressions.
    if tok
        .strip_prefix("-Wa,--defsym,")
        .and_then(|pair| pair.split_once('='))
        .is_some_and(|(symbol, value)| {
            !symbol.contains('$')
                && is_identifier_shaped(symbol)
                && value.parse::<u64>().is_ok()
                && value.bytes().all(|b| b.is_ascii_digit())
        })
    {
        push_unique(&mut set.compile_options, tok.to_owned());
        return;
    }
    // CMake drops function-like preprocessor definitions in
    // target_compile_definitions(), so preserve only a strictly safe no-op
    // form as a raw compiler option. The classic stdc math import spells this
    // as `'-D__FBSDID(x)='`; the shell quotes must not become part of the
    // compiler argument.
    let unquoted = unquote_simple_shell_token(tok).unwrap_or(tok);
    if let Some(body) = unquoted.strip_prefix("-D") {
        if empty_function_like_define(body) {
            push_unique(&mut set.compile_options, unquoted.to_owned());
            return;
        }
    }

    // A bare variable reference: only an allowlisted codegen flag survives.
    if let Some(name) = tok.strip_prefix("$(").and_then(|t| t.strip_suffix(')')) {
        if let Some(flag) = features::option(name, "C") {
            push_unique(&mut set.compile_options, flag);
        } else if let Some(flag) = map_flag_var(name) {
            push_unique(&mut set.compile_options, flag.to_owned());
        } else {
            push_unique(&mut set.skipped, tok.to_owned());
        }
        return;
    }

    if let Some(body) = tok.strip_prefix("-D") {
        match simple_define(body) {
            Some(d) => push_unique(&mut set.defines, d),
            None => push_unique(&mut set.skipped, tok.to_owned()),
        }
        return;
    }
    if let Some(body) = tok.strip_prefix("-U") {
        match resolve_vars(body) {
            Some(u) if !u.is_empty() && !u.contains('"') => {
                push_unique(&mut set.undefines, u);
            }
            _ => push_unique(&mut set.skipped, tok.to_owned()),
        }
        return;
    }

    // Include flags are the include collector's business; reporting them here
    // too would be noise, and a report full of noise gets ignored.
    if tok.starts_with("-I") || tok == "-isystem" || tok == "-idirafter" || tok == "-iquote" {
        return;
    }

    // This driver switch selects the standard-C header namespace rather than
    // POSIX C. Keep its compile provenance separate from USER_LDFLAGS: the
    // engine consumes it as include policy, not as an arbitrary Clang option.
    if matches!(tok, "-noposixc" | "-no-posixc") {
        push_unique(&mut set.compile_options, "-noposixc".to_owned());
        return;
    }

    // Explicit, portable driver switches. Configure-selected aliases can be
    // empty for an individual toolchain and must be resolved separately.
    if matches!(
        tok,
        "-ffreestanding"
            | "-nostdinc"
            | "-fhosted"
            | "-fno-builtin"
            | "-fbuiltin"
            | "-fno-common"
            | "-fcommon"
            | "-fno-delete-null-pointer-checks"
            | "-fno-math-errno"
            | "-fomit-frame-pointer"
            | "-fno-omit-frame-pointer"
            | "-fstrict-aliasing"
            | "-fno-strict-aliasing"
            | "-Os"
            | "-g3"
    ) {
        push_unique(&mut set.compile_options, tok.to_owned());
        return;
    }

    // Architecture selection materially changes which intrinsics are legal.
    // Keep the plain driver spelling, but reject quoting, variables and other
    // shell syntax rather than forwarding an arbitrary command fragment.
    if tok.starts_with("-march=")
        && tok.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.' | '+' | '=')
        })
    {
        push_unique(&mut set.compile_options, tok.to_owned());
        return;
    }

    // An instruction-set feature switch, for the same reason -march= is kept:
    // it decides which intrinsics compile at all. arch/i386-all/hidd/gfx builds
    // rgbconv_sse.c with -msse2 and rgbconv_avx.c with -mavx2, and without the
    // flag neither translation unit compiles.
    //
    // A vocabulary rather than a shape, and deliberately: `-m` also spells
    // switches that change the ABI or the target rather than the instruction set
    // -- -m32, -mabi=, -mcmodel=, -mno-red-zone -- and importing one of those
    // for a single lane silently changes what its objects are. An unlisted
    // spelling stays in the skipped-flags report, which fails loudly. The four
    // the tree uses today are -msse2, -mavx, -mavx2 and -m68020.
    if matches!(
        tok,
        "-mmmx"
            | "-msse"
            | "-msse2"
            | "-msse3"
            | "-mssse3"
            | "-msse4"
            | "-msse4.1"
            | "-msse4.2"
            | "-mavx"
            | "-mavx2"
            | "-mavx512f"
            | "-mno-mmx"
            | "-mno-sse"
            | "-mno-sse2"
            | "-mno-sse3"
            | "-mno-ssse3"
            | "-mno-sse4"
            | "-mno-avx"
            | "-mno-avx2"
            | "-m68000"
            | "-m68010"
            | "-m68020"
            | "-m68030"
            | "-m68040"
            | "-m68060"
    ) {
        push_unique(&mut set.compile_options, tok.to_owned());
        return;
    }

    // Warning policy is a literal, deterministic part of USER_*FLAGS. It is
    // safe to preserve after lexical validation and is sometimes required by
    // newer Clang versions for otherwise accepted third-party sources.
    if tok == "-W" || safe_warning_option(tok) {
        push_unique(&mut set.compile_options, tok.to_owned());
        return;
    }

    // The Make declaration selects a C language mode explicitly. Preserve the
    // standard as written; unknown and C++ standards still fail closed.
    if matches!(
        tok,
        "-std=c89"
            | "-std=gnu89"
            | "-std=c99"
            | "-std=gnu99"
            | "-std=c11"
            | "-std=gnu11"
            | "-std=c17"
            | "-std=gnu17"
    ) || tok == "-fno-strict-aliasing"
    {
        push_unique(&mut set.compile_options, tok.to_owned());
        return;
    }

    // Anything else is a compiler option we do not second-guess.
    if tok.starts_with('-') {
        push_unique(&mut set.skipped, tok.to_owned());
    }
}

fn classify_cxx(tok: &str, set: &mut FlagSet) {
    if let Some(name) = tok.strip_prefix("$(").and_then(|t| t.strip_suffix(')')) {
        if let Some(flag) = map_cxx_flag_var(name) {
            push_unique(&mut set.compile_options, cxx_only(flag));
        } else if let Some(flag) = features::option(name, "CXX") {
            push_unique(&mut set.compile_options, flag);
        } else {
            push_unique(&mut set.skipped, tok.to_owned());
        }
        return;
    }

    if matches!(
        tok,
        "-std=c++11"
            | "-std=c++98"
            | "-std=c++03"
            | "-std=c++14"
            | "-std=c++17"
            | "-std=c++20"
            | "-std=c++23"
            | "-std=gnu++98"
            | "-std=gnu++03"
            | "-std=gnu++11"
            | "-std=gnu++14"
            | "-std=gnu++17"
            | "-std=gnu++20"
            | "-std=gnu++23"
    ) {
        push_unique(&mut set.compile_options, cxx_only(tok));
        return;
    }

    // Keep the requested C++ exception and RTTI policy local to C++ sources.
    // These options have the same meaning and spelling in GCC and Clang.
    if matches!(
        tok,
        "-fexceptions" | "-fno-exceptions" | "-frtti" | "-fno-rtti"
    ) {
        push_unique(&mut set.compile_options, cxx_only(tok));
        return;
    }

    if tok == "-W" || safe_warning_option(tok) {
        push_unique(&mut set.compile_options, cxx_only(tok));
        return;
    }

    // Definitions are language-independent even when upstream happened to put
    // them in USER_CXXFLAGS. Reuse the strict define classifier; all other C++
    // flags remain visible in the skipped-flags report.
    if tok.starts_with("-D") || tok.starts_with("-U") {
        classify(tok, set);
    } else if tok.starts_with('-') || tok.starts_with("$(") {
        push_unique(&mut set.skipped, tok.to_owned());
    }
}

fn classify_link(tok: &str, set: &mut FlagSet, directory: Option<&std::path::Path>) {
    // The default link set is assembled by the compiler driver. The external
    // wrapper expresses it in `config/elf-specs.in:19`:
    //
    //   %(autolib) %{!nostdc:%{!noposixc:-lposixc} -lstdcio -lstdc}
    //   %{!nosysbase:-lexec} %{nostdc:-lstdc.static}
    //
    // AROS' native GCC and Clang drivers additionally make -static select
    // libstdc.static while suppressing posixc/stdcio/stdc (see their AROS
    // patches under tools/crosstools). A declaration that suppresses part of
    // the set does so with the other three switches. Recording all four keeps
    // the compiler-driver decision in the source rather than a target list.
    if matches!(
        tok,
        "--static" | "-static" | "-nostdc" | "-noposixc" | "-nosysbase"
    ) {
        push_unique(
            &mut set.spec_switches,
            tok.trim_start_matches('-').to_owned(),
        );
        return;
    }
    // The generated AROS rules invoke ld.lld directly. `-pthread` is a
    // compiler-driver switch and must never reach that command; an explicit
    // `-lpthread` is an ordinary linker library and is safe here.
    if let Some(symbol) = tok
        .strip_prefix("-Wl,--wrap=")
        .filter(|name| is_identifier_shaped(name))
    {
        push_unique(&mut set.link_options, format!("--wrap={symbol}"));
    } else if literal_library(tok) {
        push_unique(&mut set.link_options, tok.to_owned());
    } else if let Some(raw_directory) = tok.strip_prefix("-L") {
        match safe_link_directory(raw_directory, directory) {
            Some(directory) => {
                push_unique(&mut set.link_options, format!("-L{directory}"));
            }
            None => push_unique(&mut set.skipped, tok.to_owned()),
        }
    } else if !tok.is_empty() {
        // Driver options land here too, and rightly: for every declaration but
        // a standalone-executable link they are dropped. The parser collects
        // them separately for that one path, where they are reproduced, and it
        // is the parser rather than this collector because only it can render
        // the path a `-Wl,-T,` or `-Wl,-Map,` carries.
        push_unique(&mut set.skipped, tok.to_owned());
    }
}

/// Whether a token is a driver-level link option this build can reproduce.
///
/// Deliberately an allowlist. Anything outside it stays in the skipped report,
/// because a standalone link that silently loses a switch produces an image
/// that looks built and is not loadable.
pub(crate) fn is_driver_link_option(tok: &str) -> bool {
    if tok.starts_with("-Wl,") {
        // A comma list reaching the linker verbatim. `${...}` is the rendered
        // CMake form of a resolved path and is expected; an unresolved Make
        // `$(...)`, a shell substitution or a quote is not.
        return !tok.contains("$(") && !tok.contains([';', '`', '"', '\'']) && !tok.contains("$'");
    }
    matches!(
        tok,
        "-m32"
            | "-m64"
            | "-nostdlib"
            | "-nostartfiles"
            | "-static"
            | "-static-libgcc"
            | "-static-libstdc++"
    ) || tok.starts_with("--target=")
        || tok.starts_with("-march=")
        || tok.starts_with("-mtune=")
}

/// Resolves one private link search path and proves it stays below the build
/// tree. This intentionally accepts no absolute host path, shell syntax,
/// parent traversal or unrecognised variable.
fn safe_link_directory(raw: &str, directory: Option<&std::path::Path>) -> Option<String> {
    // The first Make reference must own the directory. Only accept roots
    // mapped by this compiler, never an equivalent-looking CMake expression
    // supplied by the input. Later references may contribute literal segments.
    let (name, suffix) = raw.strip_prefix("$(")?.split_once(')')?;
    let root = map_link_dir_var(name)?;
    if !root.starts_with("${") {
        return None;
    }
    if suffix.is_empty() {
        return (root != "${AROS_BUILD_DIR}").then(|| root.to_owned());
    }
    let mut rendered = root.to_owned();
    for component in suffix.strip_prefix('/')?.split('/') {
        // MetaMake supplies CURDIR relative to the source root.
        if component == "$(CURDIR)" {
            let relative = directory?.to_str()?;
            if !relative.split('/').all(crate::dirs::literal_path_component) {
                return None;
            }
            rendered.push('/');
            rendered.push_str(relative);
            continue;
        }
        let value = if let Some(variable) = component
            .strip_prefix("$(")
            .and_then(|s| s.strip_suffix(')'))
        {
            map_link_dir_var(variable)?
        } else {
            component
        };
        if !crate::dirs::literal_path_component(value) {
            return None;
        }
        rendered.push('/');
        rendered.push_str(value);
    }
    Some(rendered)
}

fn push_unique(v: &mut Vec<String>, s: String) {
    if !v.contains(&s) {
        v.push(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_vars::collect_vars_with_context;
    use crate::parser::{join_continuations, TargetContext};

    fn collect_target_flags(content: &str) -> FlagSet {
        let joined = join_continuations(content);
        let scope = collect_vars_with_context(
            &joined,
            &TargetContext {
                cpu: Some("aarch64".to_owned()),
                platform: Some("raspi".to_owned()),
                ..TargetContext::default()
            },
        );
        collect_flags_at(&scope, usize::MAX)
    }

    #[test]
    fn only_a_closed_literal_archive_range_reaches_the_direct_linker() {
        let flags = |s: &str| collect_flags(&format!("USER_LDFLAGS := {s}\n")).link_options;
        assert_eq!(
            flags("-lfirst -Wl,--whole-archive -lx -ly -Wl,--no-whole-archive -llast"),
            [
                "-lfirst",
                "--whole-archive",
                "-lx",
                "-ly",
                "--no-whole-archive",
                "-llast"
            ]
        );
        for rejected in [
            "-Wl,--whole-archive -lx",
            "-Wl,--no-whole-archive -lx",
            "-Wl,--whole-archive -lx -lx -Wl,--no-whole-archive",
            "-Wl,--whole-archive -lx $(UNKNOWN) -Wl,--no-whole-archive",
        ] {
            assert!(flags(rejected).iter().all(|w| !w.contains("whole-archive")));
        }
    }

    #[test]
    fn direct_linker_options_reject_compiler_driver_switches() {
        let flags = collect_flags("USER_LDFLAGS := -lpthread -pthread -Wl,-dead_strip\n");
        // Only a real linker library reaches the ld.lld module rule.
        assert_eq!(flags.link_options, ["-lpthread"]);
        // `-pthread` is a driver switch nothing here can reproduce, so it stays
        // in the report. `-Wl,` is a driver switch a standalone-executable link
        // *can* reproduce, so it no longer counts as discarded; the parser
        // collects it, because only there can the path such an option carries be
        // rendered. is_driver_link_option is the shared predicate.
        assert_eq!(flags.skipped, ["-pthread", "-Wl,-dead_strip"]);
        assert!(is_driver_link_option("-Wl,-dead_strip"));
        assert!(is_driver_link_option("-m32"));
        assert!(!is_driver_link_option("-pthread"));
        // An unresolved Make expression or shell syntax is refused.
        assert!(!is_driver_link_option("-Wl,-T,$(SRCDIR)/x.lds"));
        assert!(!is_driver_link_option("-Wl,-Map,`date`"));
        // The rendered CMake form is expected and accepted.
        assert!(is_driver_link_option("-Wl,-T,${AROS_SOURCE_DIR}/x.lds"));
    }

    #[test]
    fn static_is_a_default_link_set_switch() {
        let flags = collect_flags("USER_LDFLAGS := -static -nosysbase\n");
        assert_eq!(flags.spec_switches, ["static", "nosysbase"]);
        assert!(flags.link_options.is_empty());
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn posix_header_selection_is_compile_local() {
        let flags = collect_flags("USER_CFLAGS := -no-posixc\nUSER_LDFLAGS := -nostdc\n");
        assert_eq!(flags.compile_options, ["-noposixc"]);
        assert_eq!(flags.spec_switches, ["nostdc"]);
        assert!(flags.skipped.is_empty());
        let link_only = collect_flags("USER_LDFLAGS := -noposixc\n");
        assert!(link_only.compile_options.is_empty());
        assert_eq!(link_only.spec_switches, ["noposixc"]);
    }

    #[test]
    fn private_link_directories_are_build_rooted_and_literal() {
        let flags = collect_flags(
            "GENDIR := /tmp/host-override\n\
             USER_LDFLAGS := -L$(GENDIR)/lib/mesa20.0.8 -lgallium_i915 \
                 -L$(UNKNOWN)/lib -L$(GENDIR)/../escape -L/opt/host\n",
        );
        assert_eq!(
            flags.link_options,
            ["-L${AROS_BUILD_DIR}/gen/lib/mesa20.0.8", "-lgallium_i915"]
        );
        assert_eq!(
            flags.skipped,
            ["-L$(UNKNOWN)/lib", "-L$(GENDIR)/../escape", "-L/opt/host"]
        );
    }

    #[test]
    fn private_link_paths_use_the_declaration_directory() {
        let input = "CURDIR := injected
USER_LDFLAGS = -L$(GENDIR)/$(CURDIR)/lib";
        let flags = collect_flags_in(input, Some(std::path::Path::new("tools/example")));
        assert_eq!(
            flags.link_options,
            ["-L${AROS_BUILD_DIR}/gen/tools/example/lib"]
        );
        for directory in ["../escape", "/absolute", "foo bar", "foo;bar"] {
            let flags = collect_flags_in(input, Some(std::path::Path::new(directory)));
            assert!(flags.link_options.is_empty());
            assert_eq!(flags.skipped, ["-L$(GENDIR)/$(CURDIR)/lib"]);
        }
    }

    #[test]
    fn sdk_search_paths_require_mapped_roots_and_literal_segments() {
        let flags = collect_flags("USER_LDFLAGS := -L $(GENDIR)/lib -L$(AROS_LIB) -L$(AROS_CONTRIB_LIB) -L$(AROS_TESTS)/Library/$(AROS_DIR_DEVELOPER)/lib -lfoo");
        assert_eq!(
            flags.link_options,
            [
                "-L${AROS_BUILD_DIR}/gen/lib",
                "-L${AROS_DEVELOPER_LIB_DIR}",
                "-L${AROS_DEVELOPER_SDK_DIR}/Extras/lib",
                "-L${AROS_DEVELOPER_DIR}/Debug/Tests/Library/Developer/lib",
                "-lfoo"
            ]
        );
        assert!(flags.skipped.is_empty());
        for path in [
            "${AROS_BUILD_DIR}/lib",
            "$(AROS_LIB)extra",
            "$(TOP)",
            "$(AROS_LIB)/$(AROS_LIB)",
            "$(AROS_TESTS)/../escape",
            "$(AROS_DEBUG)/a;b",
            "$(AROS_LIB)//nested",
            "$(AROS_DIR_DEVELOPER)/lib",
        ] {
            assert!(safe_link_directory(path, None).is_none(), "{path}");
        }
    }

    #[test]
    fn mapped_c_standard_variables_keep_their_declared_mode() {
        let flags = collect_flags(
            "CFLAGS_NO_STRICT_ALIASING := -fstrict-aliasing\n\
             CFLAGS_GNU11 := -std=gnu17\n\
             USER_CFLAGS := $(CFLAGS_GNU11) $(CFLAGS_NO_STRICT_ALIASING) \
                 -Wno-unused-value -Wno-unused-variable -Wno-strict-aliasing \
                 -std=gnu17 -Wno-unused-parameter\n",
        );
        assert_eq!(
            flags.compile_options,
            [
                "-std=gnu11",
                "-fno-strict-aliasing",
                "-Wno-unused-value",
                "-Wno-unused-variable",
                "-Wno-strict-aliasing",
                "-std=gnu17",
                "-Wno-unused-parameter"
            ]
        );
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn literal_warning_options_are_preserved_and_language_scoped() {
        let flags = collect_flags(
            "USER_CFLAGS := -Werror=implicit-function-declaration\n\
             USER_CXXFLAGS := -Wno-c++11-narrowing -Wno-unsafe;option\n",
        );
        assert_eq!(
            flags.compile_options,
            [
                "-Werror=implicit-function-declaration",
                "$<$<COMPILE_LANGUAGE:CXX>:-Wno-c++11-narrowing>",
            ]
        );
        assert_eq!(flags.skipped, ["-Wno-unsafe;option"]);
    }

    #[test]
    fn mesa_keeps_the_known_prefix_of_conditionally_appended_base_flags() {
        let flags = collect_target_flags(
            "MESA_STDC_FLAGS := -D__STDC_CONSTANT_MACROS -D__STDC_FORMAT_MACROS\n\
             MESA_POSIXC_FLAGS := -D_GNU_SOURCE -DHAVE_PTHREAD\n\
             MESA_BASEFLAGS := $(MESA_STDC_FLAGS) $(MESA_POSIXC_FLAGS) -DHAVE_ZLIB\n\
             ifneq ($(CFLAGS_NO_BUILTIN_FFS),)\n\
             MESA_BASEFLAGS += -DHAVE___BUILTIN_FFS\n\
             endif\n\
             ifneq ($(CFLAGS_NO_BUILTIN_BSWAP32),)\n\
             MESA_BASEFLAGS += -DHAVE___BUILTIN_BSWAP32\n\
             endif\n\
             USER_CPPFLAGS = $(MESA_BASEFLAGS) -DMAPI_MODE_GLAPI\n",
        );

        assert_eq!(
            flags.defines,
            [
                "__STDC_CONSTANT_MACROS",
                "__STDC_FORMAT_MACROS",
                "_GNU_SOURCE",
                "HAVE_PTHREAD",
                "HAVE_ZLIB",
                "MAPI_MODE_GLAPI",
            ]
        );
        assert!(!flags.defines.contains(&"HAVE___BUILTIN_FFS".to_owned()));
        assert!(!flags.defines.contains(&"HAVE___BUILTIN_BSWAP32".to_owned()));
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn a_conditionally_appended_user_flag_keeps_its_known_prefix() {
        let flags = collect_target_flags(
            "USER_CFLAGS := -std=gnu11 -DKNOWN\n\
             ifneq ($(OPTIONAL_FLAGS),)\n\
             USER_CFLAGS += -DOPTIONAL\n\
             endif\n",
        );

        assert_eq!(flags.compile_options, ["-std=gnu11"]);
        assert_eq!(flags.defines, ["KNOWN"]);
        assert!(!flags.defines.contains(&"OPTIONAL".to_owned()));
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn frozen_compiler_bundles_keep_only_proven_flags_at_assignment() {
        for (op, expected) in [("+=", vec!["BASE", "A=0", "B=0"]), (":=", vec![])] {
            let flags = collect_target_flags(&format!(
                "BASE := -DBASE\nifneq ($(UNKNOWN),)\nBASE {op} -DOPTION\nendif\n\
                 FLAGS := $(BASE) $(foreach i,A B,-D$(i)=0)\n\
                 BASE := -DLATE\nUSER_CPPFLAGS = $(FLAGS)\n"
            ));
            assert_eq!(flags.defines, expected);
            if op == "+=" {
                assert!(flags.skipped.is_empty());
            } else {
                assert_eq!(flags.skipped, ["$(FLAGS)"]);
            }
        }
    }

    #[test]
    fn unknown_conditional_replacements_reject_a_nested_flag_bundle() {
        for operator in ["=", ":=", "::=", "?="] {
            let flags = collect_target_flags(&format!(
                "BASE_FLAGS := -DKNOWN\n\
                 ifneq ($(OPTIONAL_FLAGS),)\n\
                 BASE_FLAGS {operator} -DREPLACED\n\
                 endif\n\
                 USER_CPPFLAGS = $(BASE_FLAGS) -DOUTER\n"
            ));

            assert_eq!(flags.defines, ["OUTER"], "operator {operator}");
            assert_eq!(flags.skipped, ["$(BASE_FLAGS)"], "operator {operator}");
        }
    }

    #[test]
    fn unknown_conditional_replacements_reject_a_user_flag_value() {
        for operator in ["=", ":=", "::=", "?="] {
            let flags = collect_target_flags(&format!(
                "USER_CPPFLAGS := -DKNOWN\n\
                 ifneq ($(OPTIONAL_FLAGS),)\n\
                 USER_CPPFLAGS {operator} -DREPLACED\n\
                 endif\n"
            ));

            assert!(flags.defines.is_empty(), "operator {operator}");
            assert_eq!(flags.skipped, ["$(USER_CPPFLAGS)"], "operator {operator}");
        }
    }

    #[test]
    fn propagates_the_ahci_case() {
        // rom/devs/ahci relies on this define for its library base layout.
        let src = "USER_CPPFLAGS := -D__OOP_NOMETHODBASES__ -D__OOP_NOATTRBASES__\n";
        let f = collect_flags(src);
        assert_eq!(
            f.defines,
            vec!["__OOP_NOMETHODBASES__", "__OOP_NOATTRBASES__"]
        );
        assert!(f.skipped.is_empty());
    }

    #[test]
    fn handles_multiline_and_append() {
        let src = "\
USER_CPPFLAGS := \\
               -DUSE_EXEC_DEBUG \\
               -D__OOP_NOLIBBASE__
USER_CPPFLAGS += -DINTUITION_INLINE_NEWOBJECT
";
        let f = collect_flags(src);
        assert_eq!(
            f.defines,
            vec![
                "USE_EXEC_DEBUG",
                "__OOP_NOLIBBASE__",
                "INTUITION_INLINE_NEWOBJECT"
            ]
        );
    }

    #[test]
    fn keeps_simple_values() {
        let f = collect_flags("USER_CPPFLAGS := -DDEBUG=0 -DAROS_ABI_V1\n");
        assert_eq!(f.defines, vec!["DEBUG=0", "AROS_ABI_V1"]);
    }

    #[test]
    fn preserves_empty_object_like_defines() {
        // AROS uses empty replacement macros for optional calling-convention
        // annotations on targets that do not need them.
        let flags = collect_flags("USER_CPPFLAGS := -DADDR_FASTCALL= -DKEEP\n");
        assert_eq!(flags.defines, ["ADDR_FASTCALL=", "KEEP"]);
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn substitutes_target_variables() {
        let f = collect_flags("USER_CPPFLAGS := -DHOST_OS_$(ARCH) -DAROS_ARCH_$(CPU)\n");
        assert_eq!(
            f.defines,
            vec![
                "HOST_OS_${AROS_TARGET_PLATFORM}",
                "AROS_ARCH_${AROS_TARGET_CPU}"
            ]
        );
    }

    #[test]
    fn substitutes_cmake_target_parameters_in_defines() {
        let flags = collect_flags(
            "USER_CPPFLAGS := -DARCH_$(AROS_TARGET_ARCH) \\\n             -DVARIANT_$(AROS_TARGET_VARIANT) -DCPU32_$(AROS_TARGET_CPU32) \\\n             -DICONSET_$(AROS_TARGET_ICONSET)\n",
        );
        assert_eq!(
            flags.defines,
            [
                "ARCH_${AROS_TARGET_PLATFORM}",
                "VARIANT_${AROS_TARGET_VARIANT}",
                "CPU32_${AROS_TARGET_CPU32}",
                "ICONSET_${AROS_TARGET_ICONSET}",
            ]
        );
        assert!(flags.skipped.is_empty());

        let bootarch = collect_flags("USER_CPPFLAGS := -DARCH=\"\\\"$(AROS_DIR_BOOTARCH)\\\"\"\n");
        assert_eq!(bootarch.defines, ["ARCH=\"boot/${AROS_TARGET_PLATFORM}\""]);
        assert!(bootarch.skipped.is_empty());
    }

    #[test]
    fn retains_requested_c_standard_modes() {
        let flags =
            collect_flags("USER_CFLAGS := $(CFLAGS_C89) $(CFLAGS_GNU99) -std=c17 -std=gnu17\n");
        assert_eq!(
            flags.compile_options,
            ["-std=c89", "-std=gnu99", "-std=c17", "-std=gnu17"]
        );
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn carries_over_a_build_date_stamp() {
        // 52 mmakefiles stamp the date in this way. The value becomes a CMake
        // variable rather than being resolved here, so it is evaluated per
        // configure and not baked into the transpiler's output.
        let f = collect_flags(
            "USER_CPPFLAGS := -DADATE=\"\\\"$(shell date '+%d.%m.%Y')\\\"\" -DKEEP=1\n",
        );
        assert_eq!(
            f.defines,
            vec!["ADATE=\"${AROS_BUILD_DATE_DMY}\"", "KEEP=1"]
        );
    }

    #[test]
    fn refuses_an_unknown_date_format() {
        // Guessing a format would silently stamp the wrong string; it is
        // reported instead so the format can be added deliberately.
        let f =
            collect_flags("USER_CPPFLAGS := -DADATE=\"\\\"$(shell date '+%s')\\\"\" -DKEEP=1\n");
        assert_eq!(f.defines, vec!["KEEP=1"]);
        assert!(!f.skipped.is_empty(), "the unknown format must be reported");
    }

    #[test]
    fn refuses_other_shell_built_defines() {
        let f = collect_flags(
            "USER_CPPFLAGS := -DREV=\"\\\"$(shell git rev-parse HEAD)\\\"\" -DKEEP=1\n",
        );
        assert_eq!(f.defines, vec!["KEEP=1"]);
        assert!(!f.skipped.is_empty(), "the shell define must be reported");
    }

    #[test]
    fn a_flag_containing_spaces_stays_one_token() {
        // Splitting on whitespace alone cut $(shell date '+%d.%m.%Y') into
        // three fragments, and the define was dropped as unsupported.
        let toks = split_flags("-DA=\"$(shell date '+%d.%m.%Y')\" -DB=1");
        assert_eq!(toks.len(), 2);
        assert_eq!(toks[1], "-DB=1");
    }

    #[test]
    fn carries_quoted_empty_function_macro_as_compile_option() {
        // compiler/crt/stdc imports FreeBSD math sources that invoke
        // __FBSDID() before any header can define it. CMake rejects such a
        // function-like definition in target_compile_definitions(), so it
        // must remain a raw compiler option.
        let f = collect_flags("USER_CPPFLAGS := -Dlint '-D__FBSDID(x)='\n");
        assert_eq!(f.defines, vec!["lint"]);
        assert_eq!(f.compile_options, vec!["-D__FBSDID(x)="]);
        assert!(f.skipped.is_empty());
    }

    #[test]
    fn refuses_function_macro_with_a_replacement() {
        let f = collect_flags("USER_CPPFLAGS := -DFOO(x)=value\n");
        assert!(f.compile_options.is_empty());
        assert_eq!(f.skipped, vec!["-DFOO(x)=value"]);
    }

    #[test]
    fn refuses_quoted_values() {
        let f = collect_flags("USER_CPPFLAGS := -DAROS_ARCHITECTURE=\"pc\" -DOK\n");
        assert_eq!(f.defines, vec!["OK"]);
        assert_eq!(f.skipped.len(), 1);
    }

    #[test]
    fn skips_unknown_variables_but_keeps_allowlisted_codegen_flag() {
        let src = "USER_CFLAGS := $(NOWARN_FLAGS) $(CFLAGS_GENERAL_REGS_ONLY)\n";
        let f = collect_flags(src);
        assert_eq!(f.compile_options, vec!["-mgeneral-regs-only"]);
        assert_eq!(f.skipped, vec!["$(NOWARN_FLAGS)"]);
    }

    #[test]
    fn declared_dialect_preserves_iso_and_gnu_and_rejects_ambiguous_modes() {
        let select = |value: &str| {
            declared_cxx_standard(&crate::make_vars::collect_vars(&format!(
                "USER_CXXFLAGS := {value}\n"
            )))
        };
        assert_eq!(select("$(CXXFLAGS_CXX17)").unwrap(), cxx_only("-std=c++17"));
        assert_eq!(
            select("$(CXXFLAGS_GNU17)").unwrap(),
            cxx_only("-std=gnu++17")
        );
        assert!(select("-fno-rtti").is_err());
        assert!(select("$(CXXFLAGS_CXX17) $(CXXFLAGS_GNU17)").is_err());
    }

    #[test]
    fn keeps_cxx_standard_language_scoped() {
        let src = "USER_CXXFLAGS := $(NOWARN_CXXFLAGS) $(CXXFLAGS_GNU20) -DONLY_CXX_BUILD=1\n";
        let f = collect_flags(src);
        assert_eq!(f.defines, ["ONLY_CXX_BUILD=1"]);
        assert_eq!(
            f.compile_options,
            ["$<$<COMPILE_LANGUAGE:CXX>:-std=gnu++20>"]
        );
        assert_eq!(f.skipped, ["$(NOWARN_CXXFLAGS)"]);
    }

    #[test]
    fn resolves_current_upstream_moira_cxx_contract() {
        let flags = collect_flags("USER_CXXFLAGS := $(CXXFLAGS_CXX20) $(NOWARN_NARROWING)\n");
        assert_eq!(
            flags.compile_options,
            [
                "$<$<COMPILE_LANGUAGE:CXX>:-std=c++20>",
                "$<$<COMPILE_LANGUAGE:CXX>:-Wno-c++11-narrowing>",
            ]
        );
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn retains_requested_cxx_standards_and_feature_modes() {
        let flags = collect_flags(
            "CFLAGS_NO_RTTI := -frtti\n\
             USER_CXXFLAGS := $(CXXFLAGS_CXX03) $(CXXFLAGS_GNU23) \\\n                 $(CFLAGS_NO_EXCEPTIONS) $(CFLAGS_RTTI) -fno-rtti\n",
        );
        assert_eq!(
            flags.compile_options,
            [
                "$<$<COMPILE_LANGUAGE:CXX>:-std=c++03>",
                "$<$<COMPILE_LANGUAGE:CXX>:-std=gnu++23>",
                "$<$<COMPILE_LANGUAGE:CXX>:-fno-exceptions>",
                "$<$<COMPILE_LANGUAGE:CXX>:-frtti>",
                "$<$<COMPILE_LANGUAGE:CXX>:-fno-rtti>",
            ]
        );
        assert!(flags.skipped.is_empty());
    }

    #[test]
    fn resolves_local_variables() {
        let src = "\
MY_DEFS := -DONE -DTWO
USER_CPPFLAGS := $(MY_DEFS) -DTHREE
";
        let f = collect_flags(src);
        assert_eq!(f.defines, vec!["ONE", "TWO", "THREE"]);
    }

    #[test]
    fn self_reference_does_not_recurse() {
        let src = "USER_CPPFLAGS := -DA\nUSER_CPPFLAGS := $(USER_CPPFLAGS) -DB\n";
        let f = collect_flags(src);
        assert!(f.defines.contains(&"DB".to_owned()) || f.defines.contains(&"B".to_owned()));
    }

    #[test]
    fn collects_defines_from_user_cflags_too() {
        let f = collect_flags("USER_CFLAGS := -DFROM_CFLAGS -Wno-attributes\n");
        assert_eq!(f.defines, vec!["FROM_CFLAGS"]);
        assert_eq!(f.compile_options, vec!["-Wno-attributes"]);
        assert!(f.skipped.is_empty());
    }

    #[test]
    fn flags_a_file_that_reassigns_and_builds_several_modules() {
        let src = "\
USER_CPPFLAGS := -DA
%build_module mmake=one modname=one modtype=library files=\"a\"
USER_CPPFLAGS := -DB
%build_module mmake=two modname=two modtype=library files=\"b\"
";
        let f = collect_flags(src);
        assert!(
            f.ambiguous,
            "per-module flag differences must be reported, not guessed"
        );
    }

    #[test]
    fn single_module_with_reassignment_is_not_ambiguous() {
        let src = "\
USER_CPPFLAGS := -DA
USER_CPPFLAGS := -DB
%build_module mmake=one modname=one modtype=library files=\"a\"
";
        let f = collect_flags(src);
        assert!(!f.ambiguous);
        // The last := wins, matching Make.
        assert_eq!(f.defines, vec!["B"]);
    }

    #[test]
    fn undefine_is_carried_through() {
        let f = collect_flags("USER_CPPFLAGS := -UNDEBUG\n");
        assert_eq!(f.undefines, vec!["NDEBUG"]);
    }

    #[test]
    fn a_cpu_guarded_flag_does_not_leak_to_other_architectures() {
        // rom/exec and rom/kernel both wrap this in ifeq on the CPU. Applying
        // it unconditionally puts -mgeneral-regs-only on aarch64, where the
        // kernel's inline assembly needs FP registers.
        let src = "\
USER_CPPFLAGS := -DAROS_ARCH_pc
ifeq ($(AROS_TARGET_CPU),x86_64)
USER_CFLAGS += $(CFLAGS_GENERAL_REGS_ONLY)
endif
";
        let f = collect_flags(src);
        assert!(
            !f.compile_options
                .contains(&"-mgeneral-regs-only".to_owned()),
            "must not be unconditional: {:?}",
            f.compile_options
        );
        assert_eq!(
            f.arch_compile_options,
            vec![("x86_64".to_owned(), "-mgeneral-regs-only".to_owned())]
        );
        // The unconditional define is still picked up.
        assert_eq!(f.defines, vec!["AROS_ARCH_pc"]);
    }

    #[test]
    fn a_cpu_guarded_define_becomes_architecture_conditional() {
        let src = "\
ifeq ($(AROS_TARGET_CPU),m68k)
USER_CPPFLAGS += -DM68K_ONLY
endif
";
        let f = collect_flags(src);
        assert!(f.defines.is_empty(), "defines: {:?}", f.defines);
        assert_eq!(
            f.arch_defines,
            vec![("m68k".to_owned(), "M68K_ONLY".to_owned())]
        );
    }

    #[test]
    fn an_unmappable_condition_drops_its_flags_and_reports() {
        let src = "\
ifeq ($(AROS_TOOLCHAIN),llvm)
USER_CPPFLAGS += -DTOOLCHAIN_SPECIFIC
endif
";
        let f = collect_flags(src);
        assert!(f.defines.is_empty());
        assert!(f.arch_defines.is_empty());
        assert_eq!(f.skipped_conditions.len(), 1);
        assert!(f.skipped_conditions[0].contains("AROS_TOOLCHAIN"));
    }

    #[test]
    fn an_else_branch_is_not_treated_as_a_tag() {
        let src = "\
ifeq ($(AROS_TARGET_CPU),x86_64)
USER_CPPFLAGS += -DIS_X86
else
USER_CPPFLAGS += -DNOT_X86
endif
";
        let f = collect_flags(src);
        assert_eq!(
            f.arch_defines,
            vec![("x86_64".to_owned(), "IS_X86".to_owned())]
        );
        assert!(
            !f.arch_defines.iter().any(|(_, d)| d == "NOT_X86"),
            "the negation of an architecture test is not a tag"
        );
        assert!(f.defines.is_empty());
    }

    #[test]
    fn string_literal_defines_are_propagated() {
        // rom/kernel: -DAROS_ARCHITECTURE="\"$(AROS_TARGET_PLATFORM)\""
        let f = collect_flags(
            "USER_CPPFLAGS := -DAROS_ARCHITECTURE=\"\\\"$(AROS_TARGET_PLATFORM)\\\"\"\n",
        );
        assert_eq!(
            f.defines,
            vec!["AROS_ARCHITECTURE=\"${AROS_TARGET_LEGACY_PLATFORM}\""]
        );
        assert!(f.skipped.is_empty(), "skipped: {:?}", f.skipped);

        // DHCP and several libraries escape only the quotes which must reach
        // the preprocessor.  No outer shell-quote pair is needed because the
        // payload contains no whitespace.
        let f = collect_flags(
            "USER_CPPFLAGS := -DCLIENT_PATH=\\\"C:\\\" \\\n+             -DUNICODE_VERSION=\\\"17.0.0\\\" \\\n+             -DPACKAGE_BUGREPORT=\\\"https://bugs.example.invalid/new\\\"\n",
        );
        assert_eq!(
            f.defines,
            vec![
                "CLIENT_PATH=\"C:\"",
                "UNICODE_VERSION=\"17.0.0\"",
                "PACKAGE_BUGREPORT=\"https://bugs.example.invalid/new\"",
            ]
        );
        assert!(f.skipped.is_empty(), "skipped: {:?}", f.skipped);

        // mbedTLS uses shell single quotes around the C string literal.
        let f =
            collect_flags("USER_CPPFLAGS := -DMBEDTLS_CONFIG_FILE='\"mbedtls_aros_config.h\"'\n");
        assert_eq!(
            f.defines,
            vec!["MBEDTLS_CONFIG_FILE=\"mbedtls_aros_config.h\""]
        );
        assert!(f.skipped.is_empty(), "skipped: {:?}", f.skipped);
    }

    #[test]
    fn a_quoted_flag_list_is_still_refused() {
        // Not a compiler define but an argument for a nested CMake build.
        let f = collect_flags("USER_CPPFLAGS := -DCMAKE_CXX_FLAGS=\"-O2 -g\"\n");
        assert!(f.defines.is_empty(), "defines: {:?}", f.defines);
        // The value splits on whitespace, so more than one token is reported;
        // what matters is that none of them became a define.
        assert!(!f.skipped.is_empty());
    }
}

#[cfg(test)]
#[path = "flags_switch_tests.rs"]
mod switch_tests;
