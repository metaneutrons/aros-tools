//! Evaluates the variables which an expanded macro assigns.
//!
//! The text of one macro call is read as Make reads it: line by line, with
//! `:=` expanded at once and with each conditional decided when it is
//! reached. A conditional that cannot be decided leaves the variables of its
//! branches unknown. They are an error only for a caller that needs them.

use crate::make_vars::{
    directive_tail, variable_assignment, AssignmentKind, ConditionalFrame,
    ConditionalTruth as Truth,
};
use crate::{evaluate_make_expr, MakeExprContext, MakeExprError};
use std::collections::BTreeMap;

enum Value {
    /// Expanded when it was assigned.
    Simple(String),
    /// Expanded at each use.
    Recursive(String),
    Unknown,
}

/// Answers with the text of a variable that is still to be expanded.
pub type Lookup<'a> = dyn Fn(&str) -> Option<String> + 'a;

pub struct MacroVariables<'a> {
    values: BTreeMap<String, Value>,
    recipe: MakeExprContext<'a>,
    outer: &'a Lookup<'a>,
}

impl<'a> MacroVariables<'a> {
    /// `text` has joined continuation lines. `outer` answers for names the
    /// macro does not assign, before the recipe does.
    pub fn read(text: &str, recipe: MakeExprContext<'a>, outer: &'a Lookup<'a>) -> Self {
        let mut this = Self {
            values: BTreeMap::new(),
            recipe,
            outer,
        };
        let mut open: Vec<ConditionalFrame> = Vec::new();
        for line in text.lines().filter(|line| !line.starts_with('\t')) {
            if this.conditional(line.trim(), &mut open) {
                continue;
            }
            let state = open.last().map_or(Truth::True, |frame| frame.current);
            if state != Truth::False {
                if let Some((name, value, kind)) = variable_assignment(line) {
                    this.assign(name, value, kind, state == Truth::True);
                }
            }
        }
        this
    }

    pub fn evaluate(&self, raw: &str) -> Result<String, MakeExprError> {
        let lookup = |name: &str| match self.values.get(name) {
            Some(Value::Simple(value)) => Some(value.replace('$', "$$")),
            Some(Value::Recursive(value)) => Some(value.clone()),
            Some(Value::Unknown) => None,
            None => (self.outer)(name),
        };
        let guard = |name: &str| {
            matches!(self.values.get(name), Some(Value::Unknown))
                .then(|| "assigned under an undecided condition".to_owned())
        };
        evaluate_make_expr(raw, &self.recipe.with_lookup(&lookup).with_guard(&guard))
    }

    fn conditional(&self, line: &str, open: &mut Vec<ConditionalFrame>) -> bool {
        if let Some(condition) = self.condition(line) {
            let parent = open.last().map_or(Truth::True, |frame| frame.current);
            open.push(ConditionalFrame::new(parent, condition));
        } else if let Some(rest) = directive_tail(line, "else") {
            if let Some(frame) = open.last_mut() {
                frame.else_if(self.condition(rest).unwrap_or(Truth::True));
            }
        } else if directive_tail(line, "endif").is_some() {
            open.pop();
        } else {
            return false;
        }
        true
    }

    /// `None` when the line is no conditional.
    fn condition(&self, line: &str) -> Option<Truth> {
        let truth = |value: bool| if value { Truth::True } else { Truth::False };
        for (word, equal) in [("ifeq", true), ("ifneq", false)] {
            if let Some(rest) = directive_tail(line, word) {
                let sides = operands(rest).and_then(|(left, right)| {
                    Some((self.evaluate(left).ok()?, self.evaluate(right).ok()?))
                });
                return Some(sides.map_or(Truth::Unknown, |(left, right)| {
                    truth((left == right) == equal)
                }));
            }
        }
        for (word, defined) in [("ifdef", true), ("ifndef", false)] {
            if let Some(rest) = directive_tail(line, word) {
                let value = self.evaluate(&format!("$({rest})"));
                return Some(
                    value.map_or(Truth::Unknown, |value| truth(value.is_empty() != defined)),
                );
            }
        }
        None
    }

    fn assign(&mut self, name: &str, raw: &str, kind: AssignmentKind, decided: bool) {
        let Ok(name) = self.evaluate(name) else {
            return;
        };
        let raw = raw.trim();
        let simple = |this: &Self| this.evaluate(raw).map_or(Value::Unknown, Value::Simple);
        let outside =
            |this: &Self| (this.outer)(&name).or_else(|| this.recipe.safe_local_raw(&name));
        let value = match kind {
            _ if !decided => Value::Unknown,
            AssignmentKind::SimpleSet => simple(self),
            AssignmentKind::RecursiveSet => Value::Recursive(raw.to_owned()),
            AssignmentKind::SetIfUnset => {
                if self.values.contains_key(&name) || outside(self).is_some_and(|v| !v.is_empty()) {
                    return;
                }
                Value::Recursive(raw.to_owned())
            }
            AssignmentKind::Append => match self.values.get(&name) {
                Some(Value::Unknown) => Value::Unknown,
                Some(Value::Simple(old)) => match simple(self) {
                    Value::Simple(new) => Value::Simple(format!("{old} {new}")),
                    other => other,
                },
                Some(Value::Recursive(old)) => Value::Recursive(format!("{old} {raw}")),
                None => Value::Recursive(
                    outside(self).map_or_else(|| raw.to_owned(), |old| format!("{old} {raw}")),
                ),
            },
            AssignmentKind::Undefine => Value::Simple(String::new()),
        };
        self.values.insert(name, value);
    }
}

/// The two sides of `(a,b)`, `"a" "b"` or `'a' 'b'`.
fn operands(text: &str) -> Option<(&str, &str)> {
    if let Some(inner) = text
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
    {
        let mut depth = 0usize;
        let comma = inner.char_indices().find_map(|(at, character)| {
            match character {
                '(' | '{' => depth += 1,
                ')' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => return Some(at),
                _ => {}
            }
            None
        })?;
        return Some((inner[..comma].trim_end(), inner[comma + 1..].trim_start()));
    }
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let (left, rest) = text[1..].split_once(quote)?;
    let right = rest.trim().strip_prefix(quote)?.strip_suffix(quote)?;
    Some((left, right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dirs::DirVars;
    use crate::make_vars::collect_vars_with_source;
    use std::path::Path;

    #[test]
    fn conditionals_see_the_values_assigned_before_them() {
        let text = "\
A := one
ifeq ($(A),one)
B := yes
A := two
else
B := no
endif
C = $(A)
ifneq ($(OUTER),)
D := $(OUTER)/d
else ifeq ($(A),two)
D := wrong
endif
A += three
E ?= default
E ?= later
ifeq ($(NOBODY),x)
F := x
endif
\tG := recipe
";
        let (scope, _) = collect_vars_with_source("", None, Path::new(""), None);
        let dirs = DirVars::default();
        let recipe = MakeExprContext::new(&scope, &dirs, 0, Path::new(""), Path::new(""));
        let outer = |name: &str| (name == "OUTER").then(|| "$${ROOT}".to_owned());
        let variables = MacroVariables::read(text, recipe, &outer);
        let value = |raw: &str| variables.evaluate(raw).unwrap();
        assert_eq!(value("$(B)"), "yes");
        assert_eq!(value("$(C)"), "two three");
        assert_eq!(value("$(D)"), "${ROOT}/d");
        assert_eq!(value("$(E)"), "default");
        assert!(variables.evaluate("$(F)").is_err());
        assert!(variables.evaluate("$(G)").is_err());
    }
}
