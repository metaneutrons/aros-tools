//! Closed numeric idioms in configure-selected Make branches. Never invoke
//! the host shell, or feed arbitrary command text to the expression evaluator.
use super::VarScope;

fn decimal(text: &str) -> Option<i64> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

pub(super) fn version_field(rhs: &str, scope: &VarScope, line: usize) -> Option<String> {
    let (input, field) = rhs
        .strip_prefix("$(shell echo \"")?
        .strip_suffix(')')?
        .split_once("\" | cut -d\".\" -f")?;
    if input.trim() != input {
        return None;
    }
    let name = crate::make_expr::simple_make_variable_reference(input)?;
    if scope.path_is_conditional_at(name, line) {
        return None;
    }
    let version = scope.raw_at(name, line)?;
    if !version.contains('.') || !version.split('.').all(|part| decimal(part).is_some()) {
        return None;
    }
    let index = usize::try_from(decimal(field)?).ok()?.checked_sub(1)?;
    Some(version.split('.').nth(index)?.to_owned())
}

pub(super) fn compare(left: i64, operator: &str, right: i64) -> Option<bool> {
    Some(match operator {
        "-eq" => left == right,
        "-ne" => left != right,
        "-gt" => left > right,
        "-ge" => left >= right,
        "-lt" => left < right,
        "-le" => left <= right,
        _ => return None,
    })
}

pub(super) fn bracket(args: &str, scope: &VarScope, line: usize) -> Option<String> {
    let test = args.strip_prefix("[ ")?.strip_suffix(" && echo true")?;
    let test = test
        .strip_suffix(" 2>/dev/null")
        .unwrap_or(test)
        .strip_suffix(" ]")?;
    let mut parts = test.split_ascii_whitespace();
    let left = parts.next()?;
    let operator = parts.next()?;
    let right = decimal(parts.next()?)?;
    if parts.next().is_some() || test.contains(['\n', '\r']) {
        return None;
    }
    let input = left.strip_prefix('0').unwrap_or(left);
    let name = crate::make_expr::simple_make_variable_reference(input)?;
    if scope.path_is_conditional_at(name, line) {
        return None;
    }
    let raw = scope.raw_at(name, line)?;
    // A recursive field extraction can be interpreted at use time when
    // both the original and the current binding prove the same number.
    // Never let a late definition repair a previously unknown snapshot.
    let left = decimal(&raw).or_else(|| {
        let (at, _) = scope
            .raw
            .get(name)?
            .iter()
            .rev()
            .find(|(at, _)| *at < line)?;
        let field = version_field(&raw, scope, line)?;
        if version_field(&raw, scope, *at)? != field {
            return None;
        }
        decimal(&field)
    })?;
    Some(
        if compare(left, operator, right)? {
            "true"
        } else {
            ""
        }
        .into(),
    )
}
