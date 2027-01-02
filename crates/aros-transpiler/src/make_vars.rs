//! Make variables, as GNU Make would see them at a given line.
//!
//! A declaration's arguments are expanded where the declaration stands, so
//! reading a file-global value for each name is wrong: `arch/m68k-amiga/c`
//! assigns `FILES` twice with a `%build_progs` between the two, and taking the
//! last value made both declarations build the same program. Sixteen
//! declarations across nine mmakefiles read a variable that is reassigned later
//! in the same file, so the scope keeps every assignment in file order and
//! answers per line.
//!
//! Conditionals are evaluated rather than skipped, with three outcomes instead
//! of two: true, false, and unknown, the last for a condition on something this
//! transpiler cannot decide. An unknown branch contributes nothing and is
//! reported, which is what keeps a guessed value out of the build.
//!
//! Eight modules read this vocabulary -- includes, flags, icons, catalogs,
//! arch_sources, local_make_includes and two capability families -- so it was
//! already the crate's Make-variable layer while it lived in `parser.rs`.

mod numeric;
use crate::parser::TargetContext;

/// How deep an immediately-expanded assignment may recurse before the value is
/// treated as unresolvable.
const MAX_DEPTH_FOR_IMMEDIATE_EXPANSION: usize = 16;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const CLOSED_TARGET_MAKE_SELECTORS: &[&str] =
    aros_common::native_build_contract::NATIVE_RESERVED_MAKE_VARIABLES;

pub(crate) fn initial_make_configuration(
    context: Option<&TargetContext>,
) -> std::collections::BTreeMap<String, String> {
    let Some(context) = context else {
        return std::collections::BTreeMap::new();
    };

    let mut configuration = context.make_variables.clone();
    for selector in CLOSED_TARGET_MAKE_SELECTORS {
        // These names are closed target selectors, not user-provided make.cfg
        // values. If the target context does not know one, leave it absent.
        configuration.remove(*selector);
        if let Some(value) = context.value_of(selector) {
            configuration.insert((*selector).to_owned(), value);
        }
    }
    configuration
}

/// Variable assignments in the order the file makes them.
///
/// Make expands a declaration's arguments where the declaration stands.
/// `%build_progs files=$(FILES)` therefore takes the value FILES held at that
/// line, because the macro emits `<mmake>_FILES := %(files)` -- a simple
/// assignment, evaluated in place (config/make.tmpl:1868).
///
/// Reading one file-global value instead gave every declaration the file's last
/// assignment. arch/m68k-amiga/c declares `FILES := gdbstub`, a %build_progs,
/// `FILES := gdbstop`, and a second %build_progs; both came out building
/// gdbstop, two targets claimed the output SYS/C/.../gdbstop, and Ninja refused
/// to generate the build at all. 16 declarations across 9 mmakefiles read a
/// variable that is reassigned later in the same file.
pub struct VarScope {
    /// Source tree in which file tests may inspect literal source paths.
    condition_source_root: Option<PathBuf>,
    condition_ports_root: Option<PathBuf>,
    /// Literal source configuration loaded before this file, not command-line
    /// overrides. Local assignment history shadows these defaults.
    configuration: std::collections::BTreeMap<String, String>,
    /// Per name, the assignments in file order as (line, values).
    assignments: HashMap<String, Vec<(usize, Vec<String>)>>,
    /// Per name, the right-hand side as written, in file order.
    ///
    /// A list is not enough for a path. `EXEDIR := $(AROS_TOOLS)/QuickPart` is
    /// one word either way, but `dir=$(AROS_PRESETS)/Icons/Gorilla/Small/$(AROS_DIR_AROS)`
    /// has to keep its slashes and its references, so path resolution reads
    /// this instead of the word list.
    raw: HashMap<String, Vec<(usize, String)>>,
    /// Source undefine events. Raw and list histories hold an empty value for
    /// expansion, while this history preserves undefined status for later ?=.
    undefinitions: HashMap<String, Vec<usize>>,
    /// Effective source values whose contents cannot be known because a `+=`
    /// depended on an unproven Make flavor, or because a simple assignment
    /// froze such a value. A later replacing assignment clears the state.
    flavor_uncertainties: HashMap<String, Vec<(usize, Option<String>)>>,
    /// Scalar path history with declaration-time Make assignment semantics;
    /// the legacy general collector remains unchanged for its other consumers.
    path_raw: HashMap<String, Vec<(usize, String)>>,
    /// Assignments made inside a Make conditional, by source line.
    ///
    /// The legacy list collector intentionally retains its historical
    /// last-assignment behaviour because the icon collector evaluates
    /// condition branches separately. Generic expression evaluation must be
    /// stricter: using the last textual branch would silently merge or select
    /// architecture-specific source lists without knowing the condition.
    define_appends: HashSet<usize>,
    conditional_assignments: HashMap<String, Vec<(usize, AssignmentKind)>>,
    /// Active or possibly active `define NAME` assignments whose multiline
    /// value is intentionally not evaluated by this scanner.
    opaque_assignments: HashMap<String, Vec<usize>>,
    /// A define header with an unsupported dynamic name may shadow any local.
    opaque_all_assignments: Vec<usize>,
    /// Proven replacement assignments; an unconditional `=` or `:=` supersedes
    /// earlier unknown branches and opaque definitions for a local scalar path.
    path_replacements: HashMap<String, Vec<usize>>,
    /// Simply-expanded paths whose RHS read an unresolved branch. Preserve
    /// that uncertainty even when the legacy raw collector freezes a value.
    uncertain_path_values: HashMap<String, Vec<usize>>,
    // Before immediate substitution, so flag resolution can distinguish
    // unknown replacements from optional additions at the definition line.
    frozen_rhs: HashMap<usize, String>,
    /// Names introduced as file-local switches, including an assignment in a
    /// branch proven false and explicitly commented-out `#NAME=value` feature
    /// toggles. Once seen, absence of an active assignment has GNU Make's
    /// ordinary empty value. Names never introduced by the file remain unknown
    /// because they may come from an included configuration fragment.
    local_names: HashSet<String>,
    inactive_assignments: HashMap<String, usize>,
    optional_flags: HashSet<String>,
    verified_flag_imports: HashSet<usize>,
    flag_resets: HashMap<String, Vec<(usize, bool)>>,
    /// The standard AROS configuration wrapper imports the source-derived
    /// global Make scope represented by `DirVars`.
    configuration_imports: Vec<usize>,
    /// Other includes still present in the scanned file may define variables
    /// that are absent from this positional scope. They block empty-value
    /// inference until an owning collector expands them.
    unresolved_include_imports: Vec<usize>,
    /// Referenced names which no configuration template can supply.
    unconfigured_names: HashSet<String>,
}

impl VarScope {
    fn has_opaque_assignment_before(&self, name: &str, line: usize) -> bool {
        let latest_opaque = self
            .opaque_assignments
            .get(name)
            .and_then(|history| history.iter().rev().find(|at| **at < line).copied())
            .into_iter()
            .chain(
                self.opaque_all_assignments
                    .iter()
                    .rev()
                    .find(|at| **at < line)
                    .copied(),
            )
            .max();
        let reset = self
            .path_replacements
            .get(name)
            .and_then(|history| history.iter().rev().find(|at| **at < line).copied());
        latest_opaque.is_some_and(|opaque| reset.is_none_or(|reset| opaque > reset))
    }

    fn has_uncertain_path_value_before(&self, name: &str, line: usize) -> bool {
        let reset = self
            .path_replacements
            .get(name)
            .and_then(|history| history.iter().rev().find(|at| **at < line).copied());
        self.uncertain_path_values.get(name).is_some_and(|history| {
            history
                .iter()
                .any(|at| *at < line && reset.is_none_or(|reset| *at >= reset))
        })
    }

    /// Whether a scalar path still depends on an unresolved conditional or
    /// opaque definition. Appends and `?=` cannot erase it; a replacement can.
    pub(crate) fn path_is_conditional_at(&self, name: &str, line: usize) -> bool {
        let reset = self
            .path_replacements
            .get(name)
            .and_then(|history| history.iter().rev().find(|at| **at < line).copied());
        self.has_opaque_assignment_before(name, line)
            || self
                .conditional_assignments
                .get(name)
                .is_some_and(|history| {
                    history
                        .iter()
                        .any(|(at, _)| *at < line && reset.is_none_or(|reset| *at > reset))
                })
            || self.has_uncertain_path_value_before(name, line)
    }

    /// Optional macro arguments may be omitted only when an earlier
    /// assignment was explicitly excluded and no other definition is possible.
    pub(crate) fn inactive_local_before(&self, name: &str, line: usize) -> bool {
        self.inactive_assignments
            .get(name)
            .is_some_and(|at| *at < line)
            && !self.is_defined_before(name, line)
            && !self.path_is_conditional_at(name, line)
    }

    pub(crate) fn bind_optional_flags(&mut self, dirs: &crate::dirs::DirVars) {
        self.optional_flags.extend(
            self.inactive_assignments
                .keys()
                .filter(|name| dirs.excludes_flag_input(name))
                .cloned(),
        );
    }

    pub(crate) fn bind_flag_imports(&mut self, lines: impl Iterator<Item = usize>) {
        self.verified_flag_imports.extend(lines);
    }

    pub(crate) fn unshadowed_configuration(&self, name: &str, line: usize) -> bool {
        self.configuration_imports.iter().any(|at| *at < line)
            && !self.undefinitions.contains_key(name)
            && !self.is_defined_before(name, line)
            && !self.path_is_conditional_at(name, line)
            && self
                .unresolved_include_imports
                .iter()
                .all(|at| *at >= line || self.verified_flag_imports.contains(at))
    }

    pub(crate) fn optional_flag_absent(&self, name: &str, line: usize) -> bool {
        self.optional_flags.contains(name)
            && self.inactive_local_before(name, line)
            && (self.proves_make_undefined_before(name, line)
                || self.unshadowed_configuration(name, line))
    }

    // A reference left symbolic by := must never borrow a later value
    // from an imported fragment. Appends to simple variables inherit
    // that flavor, so use the earlier boundary conservatively.
    pub(crate) fn flag_binding_line(&self, name: &str, line: usize) -> usize {
        self.flag_resets
            .get(name)
            .and_then(|v| v.iter().rev().find(|(at, _)| *at < line))
            .filter(|(_, simple)| *simple)
            .map_or(line, |(at, _)| *at)
    }

    pub(crate) fn only_appended_before(&self, name: &str, line: usize) -> bool {
        !self.configuration.contains_key(name)
            && !self.path_is_conditional_at(name, line)
            && self
                .flag_resets
                .get(name)
                .is_none_or(|v| v.iter().all(|(at, _)| *at >= line))
            && self
                .raw
                .get(name)
                .is_some_and(|history| history.iter().any(|(at, _)| *at < line))
    }

    pub(crate) fn is_known_local(&self, name: &str) -> bool {
        self.local_names.contains(name)
    }

    pub(crate) fn path_depends_on_conditional_at(
        &self,
        name: &str,
        line: usize,
        depth: usize,
        guard: &mut Vec<String>,
    ) -> bool {
        if self.path_is_conditional_at(name, line)
            || depth == 0
            || guard.iter().any(|item| item == name)
        {
            return true;
        }
        let Some(value) = self.path_raw_at(name, line) else {
            return false;
        };
        guard.push(name.to_owned());
        let uncertain = scalar_references(&value).any(|dependency| {
            self.path_depends_on_conditional_at(dependency, line, depth - 1, guard)
        });
        guard.pop();
        uncertain
    }

    /// The variable state as Make would see it at `line`.
    ///
    /// A declaration on line N sees every assignment made before it and none of
    /// those made after.
    pub(crate) fn snapshot(&self, line: usize) -> HashMap<String, Vec<String>> {
        let mut snapshot: HashMap<_, _> = self
            .configuration
            .iter()
            .map(|(name, value)| {
                (
                    name.clone(),
                    value.split_whitespace().map(str::to_owned).collect(),
                )
            })
            .collect();
        snapshot.extend(self.assignments.iter().filter_map(|(name, history)| {
            history
                .iter()
                .rev()
                .find(|(at, _)| *at < line)
                .map(|(_, values)| (name.clone(), values.clone()))
        }));
        snapshot.retain(|name, _| {
            self.is_defined_before(name, line)
                && !self.has_opaque_assignment_before(name, line)
                && !self.has_uncertain_path_value_before(name, line)
        });
        snapshot
    }

    /// The right-hand side of `name` as written, as of `line`.
    #[must_use]
    pub fn raw_at(&self, name: &str, line: usize) -> Option<String> {
        self.raw_ref_at(name, line).map(str::to_owned)
    }

    fn raw_ref_at(&self, name: &str, line: usize) -> Option<&str> {
        if self.has_opaque_assignment_before(name, line)
            || self.has_uncertain_path_value_before(name, line)
        {
            return None;
        }
        let binding = self
            .raw
            .get(name)
            .and_then(|history| history.iter().rev().find(|(at, _)| *at < line));
        // An unread import may rebind a previously undefined name. Do not
        // propagate its synthetic empty assignment across that boundary.
        if let Some((at, _)) = binding
            && self
                .undefinitions
                .get(name)
                .is_some_and(|history| history.contains(at))
            && self
                .unresolved_include_imports
                .iter()
                .any(|import| at < import && *import < line)
        {
            return None;
        }
        binding
            .map(|(_, v)| v.as_str())
            .or_else(|| self.configuration.get(name).map(String::as_str))
    }

    /// A simple (`:=`) assignment that froze a reference to a variable which
    /// was unresolved at that point: its text as written and the line it was
    /// assigned on. `raw_at` refuses such a value, which is right for a path
    /// but loses every literal token of a flag string. A caller expanding the
    /// text at the assignment line keeps those tokens and still sees the
    /// unresolved reference as unresolved. A conditional or opaque assignment
    /// of the variable itself is never returned.
    pub(crate) fn frozen_raw_at(&self, name: &str, line: usize) -> Option<(String, usize)> {
        if self.has_opaque_assignment_before(name, line)
            || !self.has_uncertain_path_value_before(name, line)
        {
            return None;
        }
        let reset = self
            .path_replacements
            .get(name)
            .and_then(|history| history.iter().rev().find(|at| **at < line).copied());
        let conditional = self
            .conditional_assignments
            .get(name)
            .is_some_and(|history| {
                history
                    .iter()
                    .any(|(at, _)| *at < line && reset.is_none_or(|reset| *at > reset))
            });
        if conditional {
            return None;
        }
        self.raw
            .get(name)
            .and_then(|history| history.iter().rev().find(|(at, _)| *at < line))
            .map(|(at, value)| (value.clone(), *at))
    }

    pub(crate) fn frozen_flag_rhs(&self, name: &str, line: usize) -> Option<(&str, usize)> {
        let (_, assigned) = self.frozen_raw_at(name, line)?;
        Some((self.frozen_rhs.get(&assigned)?.as_str(), assigned))
    }

    pub(crate) fn path_raw_at(&self, name: &str, line: usize) -> Option<String> {
        if self.has_opaque_assignment_before(name, line)
            || self.has_uncertain_path_value_before(name, line)
        {
            return None;
        }
        self.path_raw
            .get(name)
            .and_then(|history| history.iter().rev().find(|(at, _)| *at < line))
            .map(|(_, value)| value.clone())
            .or_else(|| self.configuration.get(name).cloned())
    }

    /// Whether `name` has an unresolved conditional, opaque definition, or
    /// frozen path uncertainty before `line`.
    ///
    /// Callers must reject such a value rather than borrowing a stale local or
    /// configured fallback.
    #[must_use]
    pub fn conditionally_assigned_before(&self, name: &str, line: usize) -> bool {
        self.path_is_conditional_at(name, line)
    }

    /// Whether every unresolved conditional assignment before `line` merely
    /// appends to the known value accumulated outside those branches.
    ///
    /// This is useful for flag bundles: their unconditional prefix remains a
    /// sound lower bound when optional feature probes only add flags. An
    /// unresolved replacement (`=`, `:=` or `?=`) invalidates the whole value.
    #[must_use]
    pub(crate) fn conditionally_appended_only_before(&self, name: &str, line: usize) -> bool {
        let Some(assignments) = self.conditional_assignments.get(name) else {
            return false;
        };
        let mut assignments = assignments.iter().filter(|(at, _)| *at < line).peekable();
        assignments.peek().is_some() && assignments.all(|(_, kind)| *kind == AssignmentKind::Append)
    }

    pub(crate) fn conditional_defines_only(&self, name: &str, line: usize) -> bool {
        self.conditionally_appended_only_before(name, line)
            && self.conditional_assignments[name]
                .iter()
                .filter(|(at, _)| *at < line)
                .all(|(at, _)| self.define_appends.contains(at))
    }

    /// Why the effective source value at `line` may differ depending on an
    /// unrecorded variable flavor. Context configuration supplies values but
    /// not GNU Make's recursive/simple flavor, so a source `+=` with references
    /// cannot safely choose one expansion time.
    pub(crate) fn flavor_uncertainty_reason_at(&self, name: &str, line: usize) -> Option<String> {
        self.flavor_uncertainty_reason_inner(name, line, 16, &mut HashSet::new())
    }

    fn flavor_uncertainty_reason_inner(
        &self,
        name: &str,
        line: usize,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<String> {
        if let Some(reason) = self
            .flavor_uncertainties
            .get(name)
            .and_then(|history| history.iter().rev().find(|(at, _)| *at < line))
            .and_then(|(_, reason)| reason.as_ref())
        {
            return Some(reason.clone());
        }
        if depth == 0 || !visiting.insert(name.to_owned()) {
            return None;
        }
        let reason = self.raw_at(name, line).and_then(|value| {
            scoped_variable_references(&value)
                .into_iter()
                .find_map(|dependency| {
                    self.flavor_uncertainty_reason_inner(&dependency, line, depth - 1, visiting)
                        .map(|reason| {
                            format!(
                                "{name} depends on {dependency}, whose value is uncertain: {reason}"
                            )
                        })
                })
        });
        visiting.remove(name);
        reason
    }

    /// The most recent raw value of `name` while the assignment scan is in
    /// progress. Appending is defined in terms of the value accumulated so
    /// far, not merely the last right-hand side.
    fn latest_raw(&self, name: &str) -> Option<&str> {
        self.raw_ref_at(name, usize::MAX)
    }

    /// The value an append (`+=`) extends. An earlier `:=` that froze a
    /// reference to an unresolved configuration value is still the text the
    /// append adds to: dropping it would leave only the appended tokens, as
    /// `USER_CPPFLAGS += -DSTDC_LIB32` once lost every flag assigned before it.
    /// Readers that need a decided value keep refusing that text through
    /// `raw_at`; only an opaque definition leaves nothing to extend.
    fn latest_raw_for_append(&self, name: &str) -> Option<&str> {
        if self.has_opaque_assignment_before(name, usize::MAX) {
            return None;
        }
        self.raw
            .get(name)
            .and_then(|h| h.last())
            .map(|(_, value)| value.as_str())
            .or_else(|| self.configuration.get(name).map(String::as_str))
    }

    fn is_defined_before(&self, name: &str, line: usize) -> bool {
        if self.has_opaque_assignment_before(name, line) {
            return true;
        }
        let last_source_value = self
            .raw
            .get(name)
            .and_then(|history| history.iter().rev().find(|(at, _)| *at < line));
        let last_undefine = self
            .undefinitions
            .get(name)
            .and_then(|history| history.iter().rev().find(|at| **at < line));
        match (last_source_value, last_undefine) {
            (Some((set_at, _)), Some(undefine_at)) => set_at > undefine_at,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => self.configuration.contains_key(name),
        }
    }

    /// Whether Make expands `name` to nothing here: neither this file, its
    /// inlined fragments nor any configuration template assigns it.
    pub(crate) fn expands_to_nothing(&self, name: &str, line: usize) -> bool {
        self.unconfigured_names.contains(name) && self.proves_make_undefined_before(name, line)
    }

    /// Whether an absent name is explicitly undefined or is absent from a
    /// complete, recognized source configuration scope at this position.
    pub(crate) fn proves_make_undefined_before(&self, name: &str, line: usize) -> bool {
        if self.is_defined_before(name, line) || self.path_is_conditional_at(name, line) {
            return false;
        }

        !self.unresolved_include_imports.iter().any(|at| *at < line)
            && (self.configuration_imports.iter().any(|at| *at < line)
                || self
                    .undefinitions
                    .get(name)
                    .is_some_and(|history| history.iter().any(|at| *at < line)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignmentKind {
    SimpleSet,
    RecursiveSet,
    SetIfUnset,
    Append,
    Undefine,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VariableFlavor {
    Simple,
    Recursive,
    Unknown,
}

/// Splits a plain Make variable assignment without mistaking a rule for one.
///
/// The tree uses `::=`, `:=`, `=`, `?=` and `+=`. Keeping the operator is important:
/// two icon lists are built incrementally, and treating their `+=` lines as
/// either invalid or ordinary assignments silently drops 118 generated files.
pub(crate) fn variable_assignment(line: &str) -> Option<(&str, &str, AssignmentKind)> {
    let (name, value, kind) = assignment_tokens(line)?;
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some((name, value, kind))
}

/// Read the first assignment operator. Collectors that allow dotted names
/// still reject rules and target-specific bindings here.
pub(crate) fn assignment_tokens(line: &str) -> Option<(&str, &str, AssignmentKind)> {
    let trimmed = strip_make_comment(line).trim();
    let (at, width, kind) = [
        ("::=", AssignmentKind::SimpleSet),
        (":=", AssignmentKind::SimpleSet),
        ("+=", AssignmentKind::Append),
        ("?=", AssignmentKind::SetIfUnset),
        ("=", AssignmentKind::RecursiveSet),
    ]
    .into_iter()
    .filter_map(|(op, kind)| trimmed.find(op).map(|at| (at, op.len(), kind)))
    .min_by_key(|(at, _, _)| *at)?;

    let name = trimmed[..at].trim();
    if name.is_empty() || name.contains([':', '!']) || name.contains(char::is_whitespace) {
        return None;
    }
    Some((name, trimmed[at + width..].trim(), kind))
}

pub(crate) fn local_assignment(
    line: &str,
    defined: impl FnOnce(&str) -> bool,
) -> Option<(&str, &str, bool)> {
    let (name, value, kind) = assignment_tokens(line)?;
    if matches!(kind, AssignmentKind::SetIfUnset) && defined(name) {
        return None;
    }
    Some((name, value, matches!(kind, AssignmentKind::Append)))
}

/// Parses the literal undefine NAME form supported by source-scoped Make
/// evaluation. Ok(None) means this is not an undefine directive; Err(()) means
/// the directive has a missing, dynamic, or otherwise unsupported name.
pub(crate) fn undefine_directive(line: &str) -> Result<Option<&str>, ()> {
    let trimmed = strip_make_comment(line).trim();
    if variable_assignment(trimmed).is_some() {
        return Ok(None);
    }
    let Some(tail) = directive_tail(trimmed, "undefine") else {
        return Ok(None);
    };
    let name = tail.trim();
    if !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
    {
        Ok(Some(name))
    } else {
        Err(())
    }
}

/// Removes an unescaped GNU Make comment from one logical line.
///
/// A `#` starts a comment even when it is attached to the preceding word.
/// Keeping it in an assignment made `FILES := a b #disabled` compile a bogus
/// source named `#disabled`. An odd run of backslashes escapes the marker.
pub(crate) fn strip_make_comment(line: &str) -> &str {
    for (at, character) in line.char_indices() {
        if character != '#' {
            continue;
        }
        let escaped = line[..at]
            .bytes()
            .rev()
            .take_while(|byte| *byte == b'\\')
            .count()
            % 2
            == 1;
        if !escaped {
            return &line[..at];
        }
    }
    line
}

/// Freezes local variable references in a simply-expanded (`:=`) assignment.
///
/// Global/configured variables remain as Make references for [`DirVars`] to
/// render later. Function calls are retained too, but their nested local
/// arguments are frozen now, which preserves the source-order semantics the
/// bounded evaluator needs at the declaration line.
fn expand_immediate_locals(raw: &str, scope: &VarScope, depth: usize) -> String {
    expand_immediate_locals_impl(raw, scope, depth, None)
}

fn expand_immediate_locals_impl(
    raw: &str,
    scope: &VarScope,
    depth: usize,
    path_names: Option<&HashSet<String>>,
) -> String {
    if depth == 0 || !raw.contains('$') {
        return raw.to_owned();
    }

    let mut output = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let Some(relative) = raw[cursor..].find('$') else {
            output.push_str(&raw[cursor..]);
            break;
        };
        let dollar = cursor + relative;
        output.push_str(&raw[cursor..dollar]);
        let Some(next) = raw.as_bytes().get(dollar + 1) else {
            output.push('$');
            break;
        };
        if *next == b'$' {
            output.push('$');
            cursor = dollar + 2;
            continue;
        }
        let (open, close) = match *next {
            b'(' => (b'(', b')'),
            b'{' => (b'{', b'}'),
            _ => {
                output.push('$');
                cursor = dollar + 1;
                continue;
            }
        };

        let mut nesting = 1usize;
        let mut end = dollar + 2;
        while end < raw.len() {
            let byte = raw.as_bytes()[end];
            if byte == b'$' && raw.as_bytes().get(end + 1) == Some(&open) {
                nesting += 1;
                end += 2;
                continue;
            }
            if byte == close {
                nesting -= 1;
                if nesting == 0 {
                    break;
                }
            }
            end += 1;
        }
        if end == raw.len() {
            output.push_str(&raw[dollar..]);
            break;
        }

        let body = &raw[dollar + 2..end];
        let simple_name = (!body.is_empty()
            && body.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            }))
        .then_some(body);
        // These are configured/built-in Make path variables. In particular,
        // OBJDIR is $(GENDIR)/$(CURDIR), and CURDIR comes from GNU Make rather
        // than an assignment in an mmakefile. A collector prelude may know the
        // name while holding no physical current-directory value; freezing
        // that provisional state would turn $(OBJDIR)/x into $(GENDIR)/x.
        let local_value = simple_name
            .filter(|name| {
                !matches!(*name, "CURDIR" | "OBJDIR")
                    && (path_names.is_none() || !crate::includes::is_deferred_path_var(name))
            })
            .and_then(|name| {
                if path_names.is_some() {
                    scope
                        .path_raw
                        .get(name)
                        .and_then(|history| history.last())
                        .map(|(_, value)| value.as_str())
                        .or_else(|| scope.configuration.get(name).map(String::as_str))
                } else {
                    scope.latest_raw(name)
                }
            });
        if let Some(value) = local_value {
            output.push_str(&expand_immediate_locals_impl(
                value,
                scope,
                depth - 1,
                path_names,
            ));
        } else if simple_name.is_some_and(|name| {
            name != "CURDIR"
                && !crate::includes::is_deferred_path_var(name)
                && path_names.is_some_and(|names| names.contains(name))
        }) {
            // A file-local variable absent now is empty even if assigned later.
            // Any unresolved conditional dependency is separately recorded.
        } else {
            output.push('$');
            output.push(open as char);
            output.push_str(&expand_immediate_locals_impl(
                body,
                scope,
                depth - 1,
                path_names,
            ));
            output.push(close as char);
        }
        cursor = end + 1;
    }
    output
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConditionalTruth {
    False,
    True,
    Unknown,
}

impl ConditionalTruth {
    const fn not(self) -> Self {
        match self {
            Self::False => Self::True,
            Self::True => Self::False,
            Self::Unknown => Self::Unknown,
        }
    }

    const fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, Self::True) => Self::True,
            _ => Self::Unknown,
        }
    }

    const fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ConditionalFrame {
    pub(crate) parent: ConditionalTruth,
    pub(crate) matched: ConditionalTruth,
    pub(crate) current: ConditionalTruth,
}

impl ConditionalFrame {
    pub(crate) const fn new(parent: ConditionalTruth, condition: ConditionalTruth) -> Self {
        Self {
            parent,
            matched: condition,
            current: parent.and(condition),
        }
    }

    pub(crate) const fn else_if(&mut self, condition: ConditionalTruth) {
        self.current = self.parent.and(self.matched.not()).and(condition);
        self.matched = self.matched.or(condition);
    }

    pub(crate) const fn otherwise(&mut self) {
        self.current = self.parent.and(self.matched.not());
        self.matched = ConditionalTruth::True;
    }
}

pub(crate) fn directive_tail<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let tail = line.strip_prefix(word)?;
    (tail.is_empty()
        || tail
            .chars()
            .next()
            .is_some_and(|character| character.is_whitespace() || character == '('))
    .then(|| tail.trim())
}

fn make_include_path(line: &str) -> Option<&str> {
    let trimmed = strip_make_comment(line).trim();
    ["-sinclude", "sinclude", "-include", "include"]
        .into_iter()
        .find_map(|directive| directive_tail(trimmed, directive))
}

fn is_standard_configuration_include(path: &str) -> bool {
    matches!(
        path.trim(),
        "$(SRCDIR)/config/aros.cfg" | "${SRCDIR}/config/aros.cfg"
    )
}

fn split_top_level_comma(raw: &str) -> Option<(&str, &str)> {
    let mut paren_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut quote = None;
    for (at, character) in raw.char_indices() {
        if let Some(delimiter) = quote {
            if character == delimiter {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            ',' if paren_depth == 0 && brace_depth == 0 => {
                return Some((&raw[..at], &raw[at + 1..]));
            }
            _ => {}
        }
    }
    None
}

fn take_condition_word(raw: &str) -> Option<(&str, &str)> {
    let raw = raw.trim_start();
    let first = raw.chars().next()?;
    if matches!(first, '\'' | '"') {
        let after_quote = &raw[first.len_utf8()..];
        let end = after_quote.find(first)?;
        let word = &raw[..end + 2];
        return Some((word, &after_quote[end + 1..]));
    }
    let end = raw.find(char::is_whitespace).unwrap_or(raw.len());
    Some((&raw[..end], &raw[end..]))
}

fn equality_operands(raw: &str) -> Option<(&str, &str)> {
    let raw = raw.trim();
    if raw.starts_with('(') && raw.ends_with(')') {
        return split_top_level_comma(&raw[1..raw.len() - 1]);
    }
    let (left, rest) = take_condition_word(raw)?;
    let (right, trailing) = take_condition_word(rest)?;
    // Quotes delimit operands only in the quoted directive form. In the
    // parenthesized form and in expanded variable values they are data.
    trailing.trim().is_empty().then_some((
        unquote_condition_value(left),
        unquote_condition_value(right),
    ))
}

fn unquote_condition_value(raw: &str) -> &str {
    let raw = raw.trim();
    if raw.len() >= 2 {
        let bytes = raw.as_bytes();
        if matches!(bytes[0], b'\'' | b'"') && bytes[0] == bytes[raw.len() - 1] {
            return &raw[1..raw.len() - 1];
        }
    }
    raw
}

fn condition_pattern_matches(pattern: &str, word: &str) -> bool {
    let Some(percent) = pattern.find('%') else {
        return pattern == word;
    };
    let prefix = &pattern[..percent];
    let suffix = &pattern[percent + 1..];
    word.len() >= prefix.len() + suffix.len() && word.starts_with(prefix) && word.ends_with(suffix)
}

fn expand_condition_function(
    body: &str,
    scope: &VarScope,
    context: &TargetContext,
    depth: usize,
    line: usize,
) -> Option<String> {
    let split = body.find(char::is_whitespace)?;
    let name = body[..split].trim();
    let args = body[split..].trim();
    match name {
        "strip" => Some(
            expand_condition_operand(args, scope, context, depth - 1, line)?
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        ),
        "findstring" => {
            let (needle, haystack) = split_top_level_comma(args)?;
            let needle = expand_condition_operand(needle, scope, context, depth - 1, line)?;
            let haystack = expand_condition_operand(haystack, scope, context, depth - 1, line)?;
            Some(if haystack.contains(&needle) {
                needle
            } else {
                String::new()
            })
        }
        "filter" | "filter-out" => {
            let (patterns, words) = split_top_level_comma(args)?;
            let patterns = expand_condition_operand(patterns, scope, context, depth - 1, line)?;
            let words = expand_condition_operand(words, scope, context, depth - 1, line)?;
            let keep_matches = name == "filter";
            Some(
                words
                    .split_whitespace()
                    .filter(|word| {
                        let matches = patterns
                            .split_whitespace()
                            .any(|pattern| condition_pattern_matches(pattern, word));
                        matches == keep_matches
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        }
        "if" | "word" | "words" | "subst" => {
            evaluate_condition_expression(&format!("$({body})"), scope, context, line)
        }
        "wildcard" => {
            if let Some(root) = scope.condition_ports_root.as_deref() {
                let dirs = crate::dirs::DirVars::from_config_text("");
                let pattern = evaluate_with_dirs(args, scope, context, line, &dirs)?;
                if pattern.starts_with("${AROS_PORTS_DIR}/") {
                    // A missing intermediate component proves absence only
                    // below a known materialised directory variable.
                    let anchor = args.trim().split_once('/').and_then(|(base, _)| {
                        evaluate_with_dirs(base, scope, context, line, &dirs)
                    });
                    return port_file_test(root, &pattern, anchor.as_deref());
                }
            }
            scope.condition_source_root.as_ref()?;
            evaluate_condition_expression(&format!("$({body})"), scope, context, line)
        }
        "shell" => numeric_test_exit_status(args, scope, context, line)
            .or_else(|| numeric::bracket(args, scope, line)),
        _ => None,
    }
}

// A missing literal file is evidence only inside a materialized directory.
// Never infer that a cold port selected a fallback inventory.
fn port_file_test(root: &Path, pattern: &str, anchor: Option<&str>) -> Option<String> {
    let relative = pattern.strip_prefix("${AROS_PORTS_DIR}/")?;
    if relative.contains(['*', '?', '[', '$', '\\'])
        || relative.contains(char::is_whitespace)
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
    {
        return None;
    }
    let mut path = root.canonicalize().ok()?;
    let anchor = anchor.and_then(|value| value.strip_prefix("${AROS_PORTS_DIR}/"));
    let mut materialized = false;
    let mut prefix = std::path::PathBuf::new();
    for component in Path::new(relative).parent()?.components() {
        path.push(component);
        prefix.push(component);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_dir() => {
                materialized |= anchor.is_some_and(|base| prefix == Path::new(base));
            }
            Err(err) if materialized && err.kind() == std::io::ErrorKind::NotFound => {
                return Some(String::new());
            }
            _ => return None,
        }
    }
    path.push(Path::new(relative).file_name()?);
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() || meta.is_dir() => Some(pattern.to_owned()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        _ => None,
    }
}

// Interpret the exit status of a numeric test directly. Other shell forms,
// including file/string tests and arbitrary commands, remain unknown.
fn numeric_test_exit_status(
    args: &str,
    scope: &VarScope,
    context: &TargetContext,
    line: usize,
) -> Option<String> {
    let (test, echo) = args.split_once(';')?;
    if !echo.split_whitespace().eq(["echo", "$$?"]) {
        return None;
    }
    let test = test.trim().strip_prefix("test ")?;
    let expanded = evaluate_condition_expression(test, scope, context, line)?;
    let words = expanded.split_whitespace().collect::<Vec<_>>();
    let [left, operator, right] = words.as_slice() else {
        return None;
    };
    let left = left.parse::<i64>().ok()?;
    let right = right.parse::<i64>().ok()?;
    let success = numeric::compare(left, operator, right)?;
    Some(if success { "0" } else { "1" }.to_owned())
}

fn evaluate_condition_expression(
    raw: &str,
    scope: &VarScope,
    context: &TargetContext,
    line: usize,
) -> Option<String> {
    evaluate_with_dirs(raw, scope, context, line, &crate::dirs::DirVars::default())
}

fn evaluate_with_dirs(
    raw: &str,
    scope: &VarScope,
    context: &TargetContext,
    line: usize,
    dirs: &crate::dirs::DirVars,
) -> Option<String> {
    let empty_path = Path::new("");
    let lookup = |name: &str| {
        scope
            .raw_at(name, line)
            .or_else(|| context.value(name))
            .or_else(|| scope.local_names.contains(name).then(String::new))
    };
    let guard = |name: &str| {
        scope
            .path_is_conditional_at(name, line)
            .then(|| "assigned inside an unevaluated Make conditional".to_owned())
    };
    let root = scope.condition_source_root.as_deref();
    let expression =
        crate::MakeExprContext::new(scope, dirs, line, root.unwrap_or(empty_path), empty_path)
            .with_lookup(&lookup)
            .with_guard(&guard);
    let expression = if root.is_some() {
        expression.with_literal_source_wildcards()
    } else {
        expression.without_filesystem()
    };
    crate::evaluate_make_expr(raw, &expression).ok()
}

fn expand_condition_reference(
    body: &str,
    scope: &VarScope,
    context: &TargetContext,
    depth: usize,
    line: usize,
) -> Option<String> {
    let body = body.trim();
    if !body.is_empty()
        && body.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
    {
        if scope.path_is_conditional_at(body, line) {
            return None;
        }
        if let Some(value) = scope.raw_at(body, line) {
            return expand_condition_operand(&value, scope, context, depth - 1, line);
        }
        if let Some(value) = context.value(body) {
            return Some(value);
        }
        return scope.local_names.contains(body).then(String::new);
    }
    expand_condition_function(body, scope, context, depth, line)
}

fn expand_condition_operand(
    raw: &str,
    scope: &VarScope,
    context: &TargetContext,
    depth: usize,
    line: usize,
) -> Option<String> {
    if depth == 0 {
        return None;
    }
    let mut output = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let Some(relative) = raw[cursor..].find('$') else {
            output.push_str(&raw[cursor..]);
            break;
        };
        let dollar = cursor + relative;
        output.push_str(&raw[cursor..dollar]);
        let next = *raw.as_bytes().get(dollar + 1)?;
        if next == b'$' {
            output.push('$');
            cursor = dollar + 2;
            continue;
        }
        let (open, close) = match next {
            b'(' => (b'(', b')'),
            b'{' => (b'{', b'}'),
            _ => return None,
        };
        let mut nesting = 1usize;
        let mut end = dollar + 2;
        while end < raw.len() {
            let byte = raw.as_bytes()[end];
            if byte == b'$' && raw.as_bytes().get(end + 1) == Some(&open) {
                nesting += 1;
                end += 2;
                continue;
            }
            if byte == close {
                nesting -= 1;
                if nesting == 0 {
                    break;
                }
            }
            end += 1;
        }
        if end == raw.len() {
            return None;
        }
        output.push_str(&expand_condition_reference(
            &raw[dollar + 2..end],
            scope,
            context,
            depth - 1,
            line,
        )?);
        cursor = end + 1;
    }
    Some(output.trim().to_owned())
}

// A variable whose value is an unknown directory followed by a literal
// subpath is never empty. This proves only emptiness, not the directory.
fn has_literal_subpath(
    operand: &str,
    scope: &VarScope,
    context: &TargetContext,
    line: usize,
) -> bool {
    let Some(name) = operand.strip_prefix("$(").and_then(|s| s.strip_suffix(')')) else {
        return false;
    };
    if !is_scoped_variable_name(name) || scope.path_is_conditional_at(name, line) {
        return false;
    }
    let Some(raw) = scope
        .path_raw_at(name, line)
        .or_else(|| context.value(name))
    else {
        return false;
    };
    // A configured value may name a directory of the CMake build.
    let split = raw
        .strip_prefix("$(")
        .and_then(|rest| rest.split_once(")/"))
        .or_else(|| {
            raw.strip_prefix("${")
                .and_then(|rest| rest.split_once("}/"))
        });
    let Some((root, suffix)) = split else {
        return false;
    };
    is_scoped_variable_name(root) && suffix.split('/').all(crate::dirs::literal_path_component)
}

pub(crate) fn evaluate_conditional(
    directive: &str,
    args: &str,
    scope: &VarScope,
    context: &TargetContext,
    line: usize,
) -> ConditionalTruth {
    let value = match directive {
        "ifeq" | "ifneq" => equality_operands(args).and_then(|(left, right)| {
            if (left.is_empty() && has_literal_subpath(right, scope, context, line))
                || (right.is_empty() && has_literal_subpath(left, scope, context, line))
            {
                return Some(false);
            }
            Some(
                expand_condition_operand(
                    left,
                    scope,
                    context,
                    MAX_DEPTH_FOR_IMMEDIATE_EXPANSION,
                    line,
                )? == expand_condition_operand(
                    right,
                    scope,
                    context,
                    MAX_DEPTH_FOR_IMMEDIATE_EXPANSION,
                    line,
                )?,
            )
        }),
        "ifdef" | "ifndef" => {
            let name = args.trim();
            // A configured default cannot hide an unresolved source write.
            // Respect reset writes before this condition, never later ones.
            if scope.path_is_conditional_at(name, line) {
                return ConditionalTruth::Unknown;
            }
            let value = scope.raw_at(name, line).or_else(|| context.value(name));
            value.map(|value| !value.is_empty())
        }
        _ => None,
    };
    let Some(value) = value else {
        return ConditionalTruth::Unknown;
    };
    let value = if matches!(directive, "ifneq" | "ifndef") {
        !value
    } else {
        value
    };
    if value {
        ConditionalTruth::True
    } else {
        ConditionalTruth::False
    }
}

/// Reads every variable assignment from continuation-joined mmakefile text.
#[must_use]
pub fn collect_vars(joined: &str) -> VarScope {
    collect_vars_impl(joined, None).0
}

/// Reads variable assignments while selecting every Make conditional that the
/// concrete target context makes decidable.
///
/// Assignments in a false branch are discarded. Assignments in an unknown
/// branch are also kept out of the value history, but are recorded as unsafe so
/// expression evaluation reports the unresolved lane instead of silently
/// treating it as empty or merging it with its alternative.
#[must_use]
pub fn collect_vars_with_context(joined: &str, context: &TargetContext) -> VarScope {
    collect_vars_impl(joined, Some(context)).0
}

pub(crate) fn collect_vars_impl(
    joined: &str,
    context: Option<&TargetContext>,
) -> (VarScope, Vec<ConditionalTruth>) {
    collect_vars_impl_with_forward_locals(joined, context, false)
}

pub(crate) fn collect_vars_with_source(
    joined: &str,
    context: Option<&TargetContext>,
    source: &Path,
    ports: Option<&Path>,
) -> (VarScope, Vec<ConditionalTruth>) {
    collect_vars_in_scope(joined, context, false, Some(source), ports)
}

#[derive(Clone, Debug)]
enum DefineBinding {
    Known(String),
    Unknown,
}

struct DefineScan {
    suppressed: Vec<bool>,
    headers: Vec<Option<DefineBinding>>,
}

fn make_define_directive(line: &str) -> Option<(&str, &str)> {
    let line = strip_make_comment(line.trim_start()).trim_start();
    let mut words = line.splitn(2, char::is_whitespace);
    let mut word = words.next().unwrap_or_default();
    let mut rest = words.next().unwrap_or_default().trim();
    let mut modifiers = 0;
    while matches!(word, "override" | "export" | "private") && modifiers < 3 {
        modifiers += 1;
        let mut modifier_words = rest.splitn(2, char::is_whitespace);
        word = modifier_words.next().unwrap_or_default();
        rest = modifier_words.next().unwrap_or_default().trim();
    }
    if matches!(word, "define" | "endef") {
        Some((word, rest))
    } else if modifiers == 3 && matches!(word, "override" | "export" | "private") {
        // More than the three known modifiers is malformed or unsupported.
        // Treat it as an opaque open define so its following body cannot leak.
        Some(("define", ""))
    } else {
        None
    }
}

fn define_variable_name(arguments: &str) -> Option<String> {
    let arguments = arguments.trim();
    let name = variable_assignment(arguments).map_or(arguments, |(name, _, _)| name);
    is_scoped_variable_name(name).then(|| name.to_owned())
}

/// Marks GNU Make `define` directives and their bodies as inert for the source
/// variable scan. A define body is data until expanded by `eval`; assignments
/// and conditionals in it must not affect the surrounding declaration scope.
/// Nested definitions are counted so an inner `endef` cannot expose the rest
/// of an outer body to the scanner. An unclosed or malformed body stays
/// suppressed through EOF.
fn scan_define_bodies(lines: &[&str]) -> DefineScan {
    let mut suppressed = Vec::with_capacity(lines.len());
    let mut headers = Vec::with_capacity(lines.len());
    let mut depth = 0usize;

    for raw_line in lines {
        if raw_line.starts_with('\t') {
            suppressed.push(depth > 0);
            headers.push(None);
            continue;
        }

        let directive = make_define_directive(raw_line);
        let inside_define = depth > 0;
        suppressed.push(inside_define || directive.is_some());
        headers.push(match directive {
            Some(("define", arguments)) if !inside_define => Some(
                define_variable_name(arguments)
                    .map_or(DefineBinding::Unknown, DefineBinding::Known),
            ),
            _ => None,
        });
        match directive {
            Some(("define", _)) => depth = depth.saturating_add(1),
            // GNU Make's endef has no arguments. Treat malformed terminators
            // as body text and fail closed by keeping the remainder inert.
            Some(("endef", "")) if inside_define => depth -= 1,
            _ => {}
        }
    }

    DefineScan {
        suppressed,
        headers,
    }
}

/// A top-level `$(error ...)` call: GNU Make stops reading the makefile when
/// it expands one.
pub(crate) fn is_make_error_directive(line: &str) -> bool {
    let line = line.trim();
    line.strip_prefix("$(error")
        .is_some_and(|rest| rest.starts_with([' ', '\t', ')']) && line.ends_with(')'))
}

pub(crate) fn collect_vars_impl_with_forward_locals(
    joined: &str,
    context: Option<&TargetContext>,
    forward_locals: bool,
) -> (VarScope, Vec<ConditionalTruth>) {
    collect_vars_in_scope(joined, context, forward_locals, None, None)
}

pub(crate) fn collect_port_scope(
    joined: &str,
    target: &TargetContext,
    dirs: &crate::dirs::DirVars,
) -> (VarScope, Vec<ConditionalTruth>) {
    let (mut scope, states) = collect_vars_in_scope(
        joined,
        Some(target),
        true,
        None,
        dirs.materialized_path("AROS_PORTS_DIR"),
    );
    scope.unconfigured_names = joined
        .lines()
        .flat_map(scoped_variable_references)
        .filter(|name| dirs.configuration_never_names(name))
        .collect();
    (scope, states)
}

/// `-include $(GENDIR)/...` reads a file an earlier build left behind. Make
/// goes on without it, and in a clean build it does not exist.
fn is_optional_build_include(line: &str) -> bool {
    line.strip_prefix("-include")
        .is_some_and(|path| path.trim_start().starts_with("$(GENDIR)/"))
}

fn collect_vars_in_scope(
    joined: &str,
    context: Option<&TargetContext>,
    forward_locals: bool,
    source: Option<&Path>,
    ports: Option<&Path>,
) -> (VarScope, Vec<ConditionalTruth>) {
    let mut scope = VarScope {
        condition_source_root: source.map(Path::to_owned),
        condition_ports_root: ports.map(Path::to_owned),
        configuration: initial_make_configuration(context),
        assignments: HashMap::new(),
        raw: HashMap::new(),
        undefinitions: HashMap::new(),
        flavor_uncertainties: HashMap::new(),
        path_raw: HashMap::new(),
        define_appends: HashSet::new(),
        conditional_assignments: HashMap::new(),
        opaque_assignments: HashMap::new(),
        opaque_all_assignments: Vec::new(),
        path_replacements: HashMap::new(),
        uncertain_path_values: HashMap::new(),
        frozen_rhs: HashMap::new(),
        local_names: HashSet::new(),
        inactive_assignments: HashMap::new(),
        optional_flags: HashSet::new(),
        verified_flag_imports: HashSet::new(),
        flag_resets: HashMap::new(),
        configuration_imports: Vec::new(),
        unresolved_include_imports: Vec::new(),
        unconfigured_names: HashSet::new(),
    };
    let lines = joined.lines().collect::<Vec<_>>();
    let define_scan = scan_define_bodies(&lines);
    let define_suppressed = define_scan.suppressed.as_slice();
    let path_names: HashSet<String> = lines
        .iter()
        .zip(define_suppressed)
        .filter(|(line, suppressed)| !**suppressed && !line.starts_with('\t'))
        .filter_map(|(line, _)| {
            let line = line
                .trim_start()
                .strip_prefix('#')
                .map_or(*line, str::trim_start);
            variable_assignment(strip_make_comment(line)).map(|(name, _, _)| name.to_owned())
        })
        .collect();
    if context.is_some() && forward_locals {
        for (raw_line, suppressed) in lines.iter().zip(define_suppressed) {
            if *suppressed || raw_line.starts_with('\t') {
                continue;
            }
            let commented = raw_line.trim_start().strip_prefix('#').map(str::trim_start);
            let assignment = commented
                .and_then(variable_assignment)
                .or_else(|| variable_assignment(strip_make_comment(raw_line)));
            if let Some((name, _, _)) = assignment {
                scope.local_names.insert(name.to_owned());
            }
        }
    }
    let mut conditional_depth = 0usize;
    let mut conditional_stack: Vec<ConditionalFrame> = Vec::new();
    let mut flavors: HashMap<String, VariableFlavor> = HashMap::new();
    let mut line_states = Vec::with_capacity(lines.len());
    // Set once an $(error) may have run. Make stops there, so with a selected
    // target nothing after it is proven, whatever the later conditionals say.
    let mut halted = false;

    for (line_no, raw_line) in lines.iter().copied().enumerate() {
        let unselected_state = if conditional_depth > 0 {
            ConditionalTruth::Unknown
        } else {
            ConditionalTruth::True
        };
        let branch_state = context.map_or(unselected_state, |_| {
            if halted {
                ConditionalTruth::Unknown
            } else {
                conditional_stack
                    .last()
                    .map_or(ConditionalTruth::True, |frame| frame.current)
            }
        });
        line_states.push(branch_state);

        if let Some(binding) = define_scan.headers[line_no].as_ref()
            && branch_state != ConditionalTruth::False
        {
            match binding {
                DefineBinding::Known(name) => scope
                    .opaque_assignments
                    .entry(name.clone())
                    .or_default()
                    .push(line_no),
                DefineBinding::Unknown => scope.opaque_all_assignments.push(line_no),
            }
        }

        // The define line, every body line, and its matching endef are data
        // or structural markers. In particular, body conditionals must not
        // change the branch state used by subsequent declarations.
        if define_suppressed[line_no] {
            continue;
        }

        // GNU Make's default recipe prefix is a tab. A shell command named
        // `else`, `endif`, or `NAME=...` is not a Make control/assignment and
        // must not change the proof for subsequent source declarations.
        if raw_line.starts_with('\t') {
            continue;
        }

        if context.is_some() {
            let commented = raw_line.trim_start().strip_prefix('#').map(str::trim_start);
            if let Some((name, _, _)) = commented.and_then(variable_assignment) {
                scope.local_names.insert(name.to_owned());
            }
        }
        let line = strip_make_comment(raw_line);
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with('%') {
            continue;
        }
        if let Some(include_path) = make_include_path(trimmed) {
            if branch_state != ConditionalTruth::False {
                if branch_state == ConditionalTruth::True
                    && is_standard_configuration_include(include_path)
                {
                    scope.configuration_imports.push(line_no);
                } else if ports.is_none() || !is_optional_build_include(trimmed) {
                    scope.unresolved_include_imports.push(line_no);
                }
            }
            continue;
        }
        if context.is_some()
            && branch_state != ConditionalTruth::False
            && is_make_error_directive(trimmed)
        {
            halted = true;
            continue;
        }

        if let Some((directive, args)) = ["ifeq", "ifneq", "ifdef", "ifndef"]
            .into_iter()
            .find_map(|word| directive_tail(trimmed, word).map(|tail| (word, tail)))
        {
            if let Some(context) = context {
                let parent = conditional_stack
                    .last()
                    .map_or(ConditionalTruth::True, |frame| frame.current);
                let condition = evaluate_conditional(directive, args, &scope, context, line_no);
                conditional_stack.push(ConditionalFrame::new(parent, condition));
            } else {
                conditional_depth += 1;
            }
            continue;
        }
        if trimmed == "endif" {
            if context.is_some() {
                conditional_stack.pop();
            } else {
                conditional_depth = conditional_depth.saturating_sub(1);
            }
            continue;
        }
        if trimmed == "else" || trimmed.starts_with("else ") {
            if let Some(context) = context
                && let Some(frame) = conditional_stack.last_mut()
            {
                let tail = trimmed.strip_prefix("else").unwrap().trim();
                if tail.is_empty() {
                    frame.otherwise();
                } else if let Some((directive, args)) = ["ifeq", "ifneq", "ifdef", "ifndef"]
                    .into_iter()
                    .find_map(|word| directive_tail(tail, word).map(|args| (word, args)))
                {
                    let condition = evaluate_conditional(directive, args, &scope, context, line_no);
                    frame.else_if(condition);
                } else {
                    frame.else_if(ConditionalTruth::Unknown);
                }
            }
            continue;
        }

        // Make has five assignment spellings here and the tree uses them.
        // Reading only `:=` lost every list written with `=` or `?=`:
        // rom/hidds/pci/pcitool declares `FILES = main pciids support locale`
        // that way, while the icon sets append to two lists with `+=`.
        let assignment = variable_assignment(line);
        let undefine = undefine_directive(line).ok().flatten();
        let (var_name, value, kind) = if let Some((name, value, kind)) = assignment {
            (name, value, kind)
        } else if let Some(name) = undefine {
            (name, "", AssignmentKind::Undefine)
        } else {
            continue;
        };
        scope.local_names.insert(var_name.to_owned());
        if branch_state == ConditionalTruth::False && kind != AssignmentKind::Undefine {
            scope
                .inactive_assignments
                .entry(var_name.to_owned())
                .or_insert(line_no);
        }

        if branch_state == ConditionalTruth::Unknown {
            if kind == AssignmentKind::Append
                && value.split_whitespace().all(|word| {
                    word.strip_prefix("-D").is_some_and(|definition| {
                        !definition.is_empty()
                            && definition
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'='))
                    })
                })
            {
                scope.define_appends.insert(line_no);
            }
            scope
                .conditional_assignments
                .entry(var_name.to_owned())
                .or_default()
                .push((line_no, kind));
        }
        if context.is_some() && branch_state != ConditionalTruth::True {
            continue;
        }

        if kind != AssignmentKind::Append && var_name.starts_with("USER_") {
            scope
                .flag_resets
                .entry(var_name.to_owned())
                .or_default()
                .push((line_no, kind == AssignmentKind::SimpleSet));
        }
        if kind == AssignmentKind::SetIfUnset && scope.is_defined_before(var_name, line_no) {
            continue;
        }

        if kind == AssignmentKind::Undefine {
            scope
                .undefinitions
                .entry(var_name.to_owned())
                .or_default()
                .push(line_no);
        }

        if branch_state == ConditionalTruth::True
            && matches!(
                kind,
                AssignmentKind::SimpleSet | AssignmentKind::RecursiveSet | AssignmentKind::Undefine
            )
        {
            scope
                .path_replacements
                .entry(var_name.to_owned())
                .or_default()
                .push(line_no);
        }

        let flavor = match kind {
            AssignmentKind::SimpleSet => VariableFlavor::Simple,
            AssignmentKind::RecursiveSet
            | AssignmentKind::SetIfUnset
            | AssignmentKind::Undefine => VariableFlavor::Recursive,
            AssignmentKind::Append => flavors.get(var_name).copied().unwrap_or_else(|| {
                if scope.configuration.contains_key(var_name) {
                    VariableFlavor::Unknown
                } else {
                    VariableFlavor::Recursive
                }
            }),
        };
        let version = if flavor == VariableFlavor::Simple && context.is_some() {
            numeric::version_field(value, &scope, line_no)
        } else {
            None
        };
        let value = version.as_deref().unwrap_or(value);
        let flavor_uncertainty = if kind == AssignmentKind::Append
            && flavor == VariableFlavor::Unknown
            && value.contains('$')
        {
            Some(format!(
                "{var_name} appends Make references to a configuration value whose recursive/simple flavor is unknown"
            ))
        } else if matches!(kind, AssignmentKind::SimpleSet | AssignmentKind::Append)
            && flavor == VariableFlavor::Simple
        {
            scoped_variable_references(value)
                .into_iter()
                .find_map(|dependency| {
                    scope
                        .flavor_uncertainty_reason_at(&dependency, line_no)
                        .map(|reason| {
                            format!(
                                "{var_name} freezes a value from {dependency} with uncertain Make flavor: {reason}"
                            )
                        })
                })
        } else {
            None
        };
        match kind {
            AssignmentKind::SimpleSet
            | AssignmentKind::RecursiveSet
            | AssignmentKind::Undefine
            | AssignmentKind::SetIfUnset => {
                scope
                    .flavor_uncertainties
                    .entry(var_name.to_owned())
                    .or_default()
                    .push((line_no, flavor_uncertainty));
            }
            AssignmentKind::Append => {
                if let Some(reason) = flavor_uncertainty {
                    scope
                        .flavor_uncertainties
                        .entry(var_name.to_owned())
                        .or_default()
                        .push((line_no, Some(reason)));
                }
            }
        }
        if flavor == VariableFlavor::Simple
            && scalar_references(value).any(|name| {
                scope.path_depends_on_conditional_at(
                    name,
                    line_no,
                    MAX_DEPTH_FOR_IMMEDIATE_EXPANSION,
                    &mut Vec::new(),
                )
            })
        {
            if kind == AssignmentKind::SimpleSet
                && scalar_references(value).all(|name| {
                    !scope.path_is_conditional_at(name, line_no)
                        || (scope.conditionally_appended_only_before(name, line_no)
                            && scope.raw_at(name, line_no).is_some())
                })
            {
                scope.frozen_rhs.insert(line_no, value.to_owned());
            }
            scope
                .uncertain_path_values
                .entry(var_name.to_owned())
                .or_default()
                .push(line_no);
        }
        let path_rhs = if flavor == VariableFlavor::Simple {
            expand_immediate_locals_impl(
                value,
                &scope,
                MAX_DEPTH_FOR_IMMEDIATE_EXPANSION,
                Some(&path_names),
            )
        } else {
            value.to_owned()
        };
        let path_value = if kind == AssignmentKind::Append {
            let previous = scope
                .path_raw
                .get(var_name)
                .and_then(|history| history.last())
                .map(|(_, value)| value.as_str())
                .or_else(|| scope.configuration.get(var_name).map(String::as_str))
                .unwrap_or("");
            format!("{previous} {path_rhs}").trim().to_owned()
        } else {
            path_rhs
        };
        scope
            .path_raw
            .entry(var_name.to_owned())
            .or_default()
            .push((line_no, path_value));
        let expanded_rhs = if flavor == VariableFlavor::Simple {
            expand_immediate_locals(value, &scope, MAX_DEPTH_FOR_IMMEDIATE_EXPANSION)
        } else {
            value.to_owned()
        };
        let expanded = if kind == AssignmentKind::Append {
            match scope.latest_raw_for_append(var_name) {
                Some(old) if !old.is_empty() && !expanded_rhs.is_empty() => {
                    format!("{old} {expanded_rhs}")
                }
                Some(old) if !old.is_empty() => old.to_owned(),
                _ => expanded_rhs,
            }
        } else {
            expanded_rhs
        };

        let values: Vec<String> = expanded
            .split_whitespace()
            .filter(|s| *s != "\\")
            .map(|s| s.replace(['"', '\\'], "").trim().to_owned())
            .filter(|s| keep_list_item(s))
            .collect();
        scope
            .raw
            .entry(var_name.to_owned())
            .or_default()
            .push((line_no, expanded.trim().to_owned()));
        scope
            .assignments
            .entry(var_name.to_owned())
            .or_default()
            .push((line_no, values));
        flavors.insert(var_name.to_owned(), flavor);
    }

    (scope, line_states)
}

/// Returns the bounded variable names nested in Make references. Function and
/// substitution bodies are scanned recursively so uncertainty can propagate
/// through a simply-expanded assignment without evaluating Make functions.
pub(crate) fn scoped_variable_references(value: &str) -> Vec<String> {
    fn collect(value: &str, depth: usize, names: &mut Vec<String>) {
        if depth == 0 {
            return;
        }
        let mut cursor = 0usize;
        while cursor < value.len() {
            let Some(relative) = value[cursor..].find('$') else {
                return;
            };
            let dollar = cursor + relative;
            let Some(open) = value.as_bytes().get(dollar + 1).copied() else {
                return;
            };
            if open == b'$' {
                cursor = dollar + 2;
                continue;
            }
            let close = match open {
                b'(' => b')',
                b'{' => b'}',
                _ => {
                    cursor = dollar + 1;
                    continue;
                }
            };
            let mut closing = vec![close];
            let mut end = dollar + 2;
            while end < value.len() {
                if value.as_bytes()[end] == b'$' {
                    match value.as_bytes().get(end + 1) {
                        Some(b'(') => {
                            closing.push(b')');
                            end += 2;
                            continue;
                        }
                        Some(b'{') => {
                            closing.push(b'}');
                            end += 2;
                            continue;
                        }
                        _ => {}
                    }
                }
                if value.as_bytes()[end] == *closing.last().expect("reference delimiter") {
                    closing.pop();
                    if closing.is_empty() {
                        break;
                    }
                }
                end += 1;
            }
            if end == value.len() {
                return;
            }
            let body = value[dollar + 2..end].trim();
            if is_scoped_variable_name(body) {
                names.push(body.to_owned());
            } else if let Some((name, suffix)) = body.split_once(':') {
                let name = name.trim();
                if is_scoped_variable_name(name) {
                    names.push(name.to_owned());
                    collect(suffix, depth - 1, names);
                } else {
                    collect(body, depth - 1, names);
                }
            } else {
                collect(body, depth - 1, names);
            }
            cursor = end + 1;
        }
    }

    let mut names = Vec::new();
    collect(value, 16, &mut names);
    names.sort();
    names.dedup();
    names
}

pub(crate) fn is_scoped_variable_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
}

/// Both Make spellings can be frozen by a simply-expanded assignment. Nested
/// references are visited too; unsupported function syntax remains unresolved.
fn scalar_references(value: &str) -> impl Iterator<Item = &str> {
    value.match_indices('$').filter_map(|(at, _)| {
        let reference = &value[at + 1..];
        let close = match reference.as_bytes().first() {
            Some(b'(') => ')',
            Some(b'{') => '}',
            _ => return None,
        };
        reference[1..].split_once(close).map(|(name, _)| name)
    })
}

/// Whether a word from a Make list is usable as a list item.
///
/// A slash used to disqualify one, which threw away most of what these lists
/// hold: a source name is routinely a path relative to the mmakefile, as in
/// `libudis86/decode` or `../locale`. 58 declarations came out with an empty
/// file list for that reason alone. An unresolved `$(...)` is still dropped,
/// since substituting nothing would silently compile the wrong set.
pub(crate) fn keep_list_item(s: &str) -> bool {
    if s.is_empty() || s.contains(',') {
        return false;
    }
    // A whole `$(VAR)` reference is kept, so expand_file_list can follow it:
    // `FILES := $(FILES) $(CLASSFILES)` has to survive collection or the list
    // it names is lost. A fragment carrying a stray paren is Make syntax the
    // tokeniser split apart and cannot be resolved.
    if s.starts_with("$(") && s.ends_with(')') && !s[2..s.len() - 1].contains(')') {
        return true;
    }
    !s.contains('$') && !s.contains(')')
}

#[cfg(test)]
mod configuration_tests;
