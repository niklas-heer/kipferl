//! Things that Kipferl accepts and then ignores, or does in another way
//! without an error.
//!
//! These facts are about the engine, not from the conformance data. A test in
//! `tests/check.rs` runs an example of each, so it fails when one is fixed.
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ruff_text_size::TextRange;

use super::analysis::Verdict;
use super::classes::Classes;
use super::names::{Names, Value};

pub const FINALIZER: &str = "syntax.ClassDef.del-method-runs-when-the-object-goes";
pub const SLOTS: &str = "syntax.ClassDef.slots-refuse-other-attributes";

/// What to write instead of `__del__`.
pub const CLEAN_UP: &str = "Clean up with a with statement, contextlib.closing or atexit.";

pub struct Ignored {
    pub range: TextRange,
    pub verdict: Verdict,
    pub name: &'static str,
    pub reason: String,
}

/// Everything in one class, without the classes inside it.
pub fn in_class<'a>(
    class: &'a StmtClassDef,
    classes: &Classes<'a>,
    names: &Names<'a>,
    scope: usize,
) -> Vec<Ignored> {
    let body = Body::of(class);
    let mut found: Vec<_> = body.finalizers().collect();
    found.extend(slots(class, &body, classes, names, scope));
    found
}

/// The statements of a class body, also those in an `if` or a `try`.
struct Body<'a> {
    class: &'a StmtClassDef,
    methods: Vec<&'a ruff_python_ast::StmtFunctionDef>,
    /// Names and what they get.
    values: Vec<(&'a ruff_python_ast::ExprName, &'a Expr)>,
}

impl<'a> Visitor<'a> for Body<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::FunctionDef(function) => self.methods.push(function),
            Stmt::ClassDef(_) => {}
            Stmt::Assign(assignment) => {
                for target in &assignment.targets {
                    if let Expr::Name(name) = target {
                        self.values.push((name, &assignment.value));
                    }
                }
            }
            Stmt::AnnAssign(assignment) => {
                if let (Expr::Name(name), Some(value)) = (&*assignment.target, &assignment.value)
                    && name.id.as_str() == "__slots__"
                {
                    self.values.push((name, value));
                }
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }

    fn visit_expr(&mut self, _expression: &'a Expr) {}
}

impl<'a> Body<'a> {
    fn of(class: &'a StmtClassDef) -> Self {
        let mut body = Self {
            class,
            methods: Vec::new(),
            values: Vec::new(),
        };
        body.visit_body(&class.body);
        body
    }

    fn value(&self, name: &str) -> Option<(TextRange, &'a Expr)> {
        self.values
            .iter()
            .find(|(target, _)| target.id.as_str() == name)
            .map(|(target, value)| (target.range, *value))
    }

    /// `def __del__` with something to do, and `__del__ = close`.
    fn finalizers(&self) -> impl Iterator<Item = Ignored> {
        let methods = self
            .methods
            .iter()
            .filter(|method| method.name.as_str() == "__del__" && !does_nothing(&method.body))
            .map(|method| method.name.range);
        let other_name = self
            .value("__del__")
            .filter(|(_, value)| !value.is_none_literal_expr())
            .map(|(range, _)| range);
        methods.chain(other_name).map(|range| Ignored {
            range,
            verdict: Verdict::Unsupported,
            name: FINALIZER,
            reason: "Kipferl never calls __del__, so this clean-up does not happen.".to_owned(),
        })
    }

    /// Where the class asks for objects without a `__dict__`.
    fn slots(&self, names: &Names<'a>, scope: usize) -> Option<TextRange> {
        if let Some((range, value)) = self.value("__slots__") {
            return (!mentions_dict(value)).then_some(range);
        }
        self.class.decorator_list.iter().find_map(|decorator| {
            let Expr::Call(call) = &decorator.expression else {
                return None;
            };
            let slots = call.arguments.find_keyword("slots")?;
            let is_on = matches!(&slots.value, Expr::BooleanLiteral(value) if value.value);
            (is_on
                && names.resolve(&call.func, scope)
                    == Value::Named("dataclasses.dataclass".to_owned()))
            .then_some(slots.range)
        })
    }
}

fn slots<'a>(
    class: &'a StmtClassDef,
    body: &Body<'a>,
    classes: &Classes<'a>,
    names: &Names<'a>,
    scope: usize,
) -> Option<Ignored> {
    let range = body.slots(names, scope)?;
    // Python accepts every attribute as well when a base class does.
    let is_open = classes.any_base(class, names, scope, &|base| {
        Body::of(base).slots(names, scope).is_none()
    });
    (!is_open).then(|| Ignored {
        range,
        verdict: Verdict::Different,
        name: SLOTS,
        reason: "Kipferl ignores __slots__: an attribute with a mistyped name works, and every object has a __dict__."
            .to_owned(),
    })
}

fn does_nothing(body: &[Stmt]) -> bool {
    body.iter().all(|statement| match statement {
        Stmt::Pass(_) => true,
        Stmt::Expr(expression) => expression.value.is_literal_expr(),
        Stmt::Return(result) => result.value.as_deref().is_none_or(Expr::is_literal_expr),
        _ => false,
    })
}

/// `__slots__ = ("x", "__dict__")` allows every attribute.
fn mentions_dict(value: &Expr) -> bool {
    struct Search(bool);
    impl<'a> Visitor<'a> for Search {
        fn visit_expr(&mut self, expression: &'a Expr) {
            self.0 |= matches!(expression, Expr::StringLiteral(text) if text.value.to_str() == "__dict__");
            visitor::walk_expr(self, expression);
        }
    }
    let mut search = Search(false);
    search.visit_expr(value);
    search.0
}
