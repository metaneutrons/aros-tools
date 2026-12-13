//! A bounded numeric conversion. No shell, host tools or command evaluation.
use crate::make_vars::{collect_vars_impl_with_forward_locals, is_scoped_variable_name};
use crate::parser::join_continuations;
use crate::TargetContext;
use std::fmt::Write;

pub(super) struct Assignment<'a> {
    pub line: usize,
    pub text: &'a str,
    name: &'a str,
    args: Vec<&'a str>,
}

impl<'a> Assignment<'a> {
    pub fn find(body: &'a str) -> Option<Self> {
        let mut lines = body
            .lines()
            .enumerate()
            .filter(|(_, l)| l.contains("$(shell printf "));
        let (index, text) = lines.next()?;
        if lines.next().is_some()
            || text.starts_with('\t')
            || index > 0 && body.lines().nth(index - 1)?.trim_end().ends_with('\\')
        {
            return None;
        }
        let (name, rhs) = text.split_once(":=")?;
        let name = name.trim();
        if !is_scoped_variable_name(name) {
            return None;
        }
        let inner = rhs
            .trim()
            .strip_prefix("0x$(shell printf \"")?
            .strip_suffix(')')?;
        let (fmt, operands) = inner.split_once("\" ")?;
        let args: Vec<_> = operands.split_ascii_whitespace().collect();
        if !(1..=8).contains(&args.len()) || fmt != "%02x".repeat(args.len()) {
            return None;
        }
        for arg in &args {
            if !is_scoped_variable_name(arg.strip_prefix("$(")?.strip_suffix(')')?) {
                return None;
            }
        }
        Some(Self {
            line: index + 1,
            text,
            name,
            args,
        })
    }

    pub fn render(&self, body: &mut String, prefix: &str, target: &TargetContext) -> bool {
        let Some((before, after)) = body.split_once(self.text) else {
            return false;
        };
        if !before.is_empty() && !before.ends_with('\n')
            || !after.is_empty() && !after.starts_with('\n')
            || after.contains(self.text)
        {
            return false;
        }
        let joined = join_continuations(&format!("{prefix}\n{before}{}", self.text));
        let (scope, states) = collect_vars_impl_with_forward_locals(&joined, Some(target), true);
        if states.last() != Some(&crate::make_vars::ConditionalTruth::True) {
            return false;
        }
        let line = states.len() - 1;
        // A := binding freezes even a reference that is empty at that
        // point. Never let a later assignment supply that argument.
        let empty = std::path::Path::new("");
        let dirs = crate::dirs::DirVars::default();
        let lookup = |name: &str| scope.path_raw_at(name, line);
        let guard = |name: &str| {
            scope
                .path_is_conditional_at(name, line)
                .then(|| "unproven numeric argument".to_owned())
        };
        let context = crate::MakeExprContext::new(&scope, &dirs, line, empty, empty)
            .without_filesystem()
            .with_lookup(&lookup)
            .with_guard(&guard);
        let mut literal = format!("{} := 0x", self.name);
        for arg in &self.args {
            let Ok(value) = crate::evaluate_make_expr(arg, &context) else {
                return false;
            };
            let Ok(byte) = value.parse::<u8>() else {
                return false;
            };
            if value != byte.to_string() {
                return false;
            }
            write!(literal, "{byte:02x}").expect("writing to a string");
        }
        *body = format!("{before}{literal}{after}");
        true
    }
}
