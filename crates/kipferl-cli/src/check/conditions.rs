//! Decides which branch of a question about the system Kipferl takes.
//!
//! Kipferl says that it is Python 3.12 and runs on Linux and macOS. Code behind
//! `sys.version_info >= (3, 10)` therefore always runs, while a branch for
//! Windows never does.
use ruff_python_ast::{BoolOp, CmpOp, Expr, Number, UnaryOp};

use super::names::{Names, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// The program decides, or the operating system.
    Open,
    Always,
    Never,
    /// The program asks for a feature, so it handles the absence itself.
    Feature,
}

/// `sys.version_info` in Kipferl. What follows the third number is larger than
/// any number that a program compares it with.
const VERSION: [i64; 4] = [3, 12, 0, i64::MAX];

pub fn evaluate(test: &Expr, names: &Names, scope: usize) -> Condition {
    let known = |expression: &Expr| match names.resolve(expression, scope) {
        Value::Named(name) => name,
        _ => String::new(),
    };
    match test {
        Expr::UnaryOp(not) if not.op == UnaryOp::Not => {
            match evaluate(&not.operand, names, scope) {
                Condition::Always => Condition::Never,
                Condition::Never => Condition::Always,
                other => other,
            }
        }
        Expr::BoolOp(operation) => {
            let mut parts = operation
                .values
                .iter()
                .map(|value| evaluate(value, names, scope));
            let (decides, neutral) = match operation.op {
                BoolOp::And => (Condition::Never, Condition::Always),
                BoolOp::Or => (Condition::Always, Condition::Never),
            };
            parts
                .try_fold(neutral, |all, part| match (all, part) {
                    (_, part) if part == decides => None,
                    (all, part) if part == neutral => Some(all),
                    (Condition::Feature, _) | (_, Condition::Feature) => Some(Condition::Feature),
                    _ => Some(Condition::Open),
                })
                .unwrap_or(decides)
        }
        Expr::Compare(comparison) => {
            let ([operator], [left, right]) = (&*comparison.ops, &*comparison.operands) else {
                return asks(test, names, scope);
            };
            version(left, *operator, right, &known)
                .or_else(|| system(left, *operator, right, &known))
                .unwrap_or_else(|| asks(test, names, scope))
        }
        Expr::Call(call) => {
            if let Expr::Attribute(method) = &*call.func
                && method.attr.as_str() == "startswith"
                && let Some(systems) = systems(&method.value, &known)
                && let [Expr::StringLiteral(start)] = &*call.arguments.args
            {
                return decide(systems.map(|name| name.starts_with(start.value.to_str())));
            }
            asks(test, names, scope)
        }
        Expr::Name(_) | Expr::Attribute(_) if known(test) == "typing.TYPE_CHECKING" => {
            Condition::Never
        }
        _ => asks(test, names, scope),
    }
}

/// One answer for each operating system.
const fn decide(answers: [bool; 2]) -> Condition {
    match answers {
        [true, true] => Condition::Always,
        [false, false] => Condition::Never,
        _ => Condition::Open,
    }
}

/// What a name says about the system, on Linux and on macOS.
fn systems(expression: &Expr, known: &dyn Fn(&Expr) -> String) -> Option<[&'static str; 2]> {
    let (expression, is_call) = match expression {
        Expr::Call(call) if call.arguments.is_empty() => (&*call.func, true),
        expression => (expression, false),
    };
    Some(match (known(expression).as_str(), is_call) {
        ("sys.platform", false) => ["linux", "darwin"],
        ("os.name", false) => ["posix", "posix"],
        ("platform.system", true) => ["Linux", "Darwin"],
        _ => return None,
    })
}

fn system(
    left: &Expr,
    operator: CmpOp,
    right: &Expr,
    known: &dyn Fn(&Expr) -> String,
) -> Option<Condition> {
    let systems = systems(left, known)?;
    let texts: Vec<_> = match right {
        Expr::Tuple(items) => items.elts.iter().collect(),
        Expr::List(items) => items.elts.iter().collect(),
        Expr::Set(items) => items.elts.iter().collect(),
        text => vec![text],
    };
    let texts: Vec<_> = texts
        .into_iter()
        .map(|text| match text {
            Expr::StringLiteral(text) => Some(text.value.to_str()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let is_listed = systems.map(|name| texts.contains(&name));
    Some(match operator {
        CmpOp::Eq if right.is_string_literal_expr() => decide(is_listed),
        CmpOp::NotEq if right.is_string_literal_expr() => decide(is_listed.map(|found| !found)),
        CmpOp::In if !right.is_string_literal_expr() => decide(is_listed),
        CmpOp::NotIn if !right.is_string_literal_expr() => decide(is_listed.map(|found| !found)),
        _ => return None,
    })
}

fn version(
    left: &Expr,
    operator: CmpOp,
    right: &Expr,
    known: &dyn Fn(&Expr) -> String,
) -> Option<Condition> {
    let is_version = |expression: &Expr| known(expression) == "sys.version_info";
    let part = |index: usize| VERSION.get(index..index.saturating_add(1));
    let left = match left {
        Expr::Subscript(part_of) if is_version(&part_of.value) => match &*part_of.slice {
            Expr::Slice(slice) if slice.lower.is_none() && slice.step.is_none() => {
                VERSION.get(..usize::try_from(number(slice.upper.as_deref()?)?).ok()?)?
            }
            index => part(usize::try_from(number(index)?).ok()?)?,
        },
        Expr::Attribute(field) if is_version(&field.value) => part(match field.attr.as_str() {
            "major" => 0,
            "minor" => 1,
            _ => return None,
        })?,
        whole if is_version(whole) => &VERSION,
        _ => return None,
    };
    let right = match right {
        Expr::Tuple(numbers) => numbers
            .elts
            .iter()
            .map(number)
            .collect::<Option<Vec<_>>>()?,
        one => vec![number(one)?],
    };
    let order = left.cmp(right.as_slice());
    let holds = match operator {
        CmpOp::Eq => order.is_eq(),
        CmpOp::NotEq => order.is_ne(),
        CmpOp::Lt => order.is_lt(),
        CmpOp::LtE => order.is_le(),
        CmpOp::Gt => order.is_gt(),
        CmpOp::GtE => order.is_ge(),
        _ => return None,
    };
    Some(decide([holds, holds]))
}

fn number(expression: &Expr) -> Option<i64> {
    match expression {
        Expr::NumberLiteral(literal) => match &literal.value {
            Number::Int(value) => value.as_i64(),
            _ => None,
        },
        _ => None,
    }
}

/// Whether any other condition looks at the system or a feature.
fn asks(test: &Expr, names: &Names, scope: usize) -> Condition {
    let found = ruff_python_ast::helpers::any_over_expr(test, |expression| {
        matches!(
            names.resolve(expression, scope),
            Value::Named(name) if matches!(
                name.as_str(),
                "sys.version_info"
                    | "sys.platform"
                    | "sys.implementation"
                    | "os.name"
                    | "platform.system"
                    | "builtins.hasattr"
            )
        )
    });
    if found {
        Condition::Feature
    } else {
        Condition::Open
    }
}
