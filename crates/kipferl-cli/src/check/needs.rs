//! Decides what a missing module means for the program that imports it.
//!
//! `build`, `run` and `check` share this answer. Python looks for a module when
//! it reaches the import, so the place of the import decides.
use std::collections::HashMap;

use ruff_python_ast::statement_visitor::{self, StatementVisitor};
use ruff_python_ast::{ExceptHandler, Expr, ModModule, Stmt, StmtIf, WithItem};
use ruff_python_parser::{ParseOptions, parse_unchecked};
use ruff_text_size::Ranged;

use super::conditions::{self, Condition};
use super::names::{Names, Value};
use super::support::Support;

/// How much the program needs an import, from least to most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// Kipferl never gets there, as with `if TYPE_CHECKING:`.
    Never,
    /// The program handles the absence itself.
    Handled,
    /// The program fails if it gets there. It may not, because the import
    /// belongs to a function or to an `except` clause.
    Later,
    /// The program fails when it starts.
    Start,
}

impl Need {
    /// The need of an import with `self` in a file that is needed like `file`.
    pub const fn within(self, file: Self) -> Self {
        match (file, self) {
            (Self::Never, _) => Self::Never,
            // It runs together with the import of the file.
            (_, Self::Start) => file,
            // A function runs after that import, outside of its `try`.
            _ => self,
        }
    }

    /// Whether the program works without the module.
    pub fn is_optional(self) -> bool {
        self <= Self::Handled
    }
}

/// The need of each import statement, by the offset where it starts.
pub type Needs = HashMap<usize, Need>;

pub fn of_source(source: &str, support: &Support) -> Needs {
    let parsed = parse_unchecked(source, ParseOptions::from(ruff_python_parser::Mode::Module));
    parsed
        .syntax()
        .as_module()
        .map_or_else(Needs::new, |ModModule { body, .. }| {
            of_body(body, &Names::collect(body, support))
        })
}

pub fn of_body(body: &[Stmt], names: &Names) -> Needs {
    let mut finder = Finder {
        names,
        scope: 0,
        need: Need::Start,
        found: Needs::new(),
    };
    finder.visit_body(body);
    finder.found
}

/// Whether an `except` for this class catches the error of a missing module.
fn catches_absence(class: &Expr, names: &Names, scope: usize) -> bool {
    matches!(
        names.resolve(class, scope),
        Value::Named(name) if matches!(
            name.as_str(),
            "builtins.ImportError"
                | "builtins.ModuleNotFoundError"
                | "builtins.Exception"
                | "builtins.BaseException"
        )
    )
}

/// Whether one of the handlers catches the error of a missing module. With
/// `attributes`, also the error of a missing attribute.
pub fn handles_absence(
    handlers: &[ExceptHandler],
    names: &Names,
    scope: usize,
    attributes: bool,
) -> bool {
    let caught = |expression: &Expr| {
        catches_absence(expression, names, scope)
            || attributes
                && names.resolve(expression, scope)
                    == Value::Named("builtins.AttributeError".to_owned())
    };
    handlers.iter().any(|handler| {
        let ExceptHandler::ExceptHandler(handler) = handler;
        match handler.type_.as_deref() {
            None => true,
            Some(Expr::Tuple(types)) => types.elts.iter().any(caught),
            Some(expression) => caught(expression),
        }
    })
}

struct Finder<'a> {
    names: &'a Names<'a>,
    scope: usize,
    need: Need,
    found: Needs,
}

impl Finder<'_> {
    /// Walk statements that are needed like `need` at most.
    fn at_most(&mut self, need: Need, body: &[Stmt]) {
        let outer = self.need;
        self.need = outer.min(need);
        self.visit_body(body);
        self.need = outer;
    }

    /// Whether this is `contextlib.suppress(ImportError)` or the like.
    fn suppresses(&self, item: &WithItem) -> bool {
        let Expr::Call(call) = &item.context_expr else {
            return false;
        };
        self.names.resolve(&call.func, self.scope) == Value::Named("contextlib.suppress".to_owned())
            && call
                .arguments
                .args
                .iter()
                .any(|class| catches_absence(class, self.names, self.scope))
    }

    fn branches(&mut self, branch: &StmtIf) {
        let evaluate = |test| match conditions::evaluate(test, self.names, self.scope) {
            Condition::Never => (Need::Never, Condition::Never),
            Condition::Feature => (Need::Handled, Condition::Feature),
            other => (Need::Start, other),
        };
        let (need, mut before) = evaluate(&branch.test);
        let mut bodies = vec![(need, &branch.body)];
        for clause in &branch.elif_else_clauses {
            let need = match (&clause.test, before) {
                (_, Condition::Always) => Need::Never,
                (Some(test), _) => {
                    let (need, condition) = evaluate(test);
                    if matches!(condition, Condition::Always | Condition::Feature) {
                        before = condition;
                    }
                    need
                }
                (None, Condition::Feature) => Need::Handled,
                (None, _) => Need::Start,
            };
            bodies.push((need, &clause.body));
        }
        for (need, body) in bodies {
            self.at_most(need, body);
        }
    }
}

impl<'a> StatementVisitor<'a> for Finder<'_> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::Import(_) | Stmt::ImportFrom(_) => {
                self.found.insert(statement.start().to_usize(), self.need);
            }
            Stmt::FunctionDef(function) => {
                let outer = std::mem::replace(&mut self.scope, self.names.scope_of(function.range));
                // An outer `try` is over when the function runs.
                let need = match self.need {
                    Need::Never => Need::Never,
                    _ => Need::Later,
                };
                let around = std::mem::replace(&mut self.need, need);
                self.visit_body(&function.body);
                self.need = around;
                self.scope = outer;
            }
            Stmt::ClassDef(class) => {
                let outer = std::mem::replace(&mut self.scope, self.names.scope_of(class.range));
                self.visit_body(&class.body);
                self.scope = outer;
            }
            Stmt::If(branch) => self.branches(branch),
            Stmt::With(with) if with.items.iter().any(|item| self.suppresses(item)) => {
                self.at_most(Need::Handled, &with.body);
            }
            Stmt::Try(attempt) => {
                if handles_absence(&attempt.handlers, self.names, self.scope, false) {
                    self.at_most(Need::Handled, &attempt.body);
                } else {
                    self.visit_body(&attempt.body);
                }
                for handler in &attempt.handlers {
                    let ExceptHandler::ExceptHandler(handler) = handler;
                    self.at_most(Need::Later, &handler.body);
                }
                self.visit_body(&attempt.orelse);
                self.visit_body(&attempt.finalbody);
            }
            _ => statement_visitor::walk_stmt(self, statement),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Need, of_source};

    /// The need of the import of `x`.
    fn need(source: &str) -> Need {
        let support = crate::check::embedded().expect("data");
        let offset = source
            .find("import x")
            .or_else(|| source.find("from x"))
            .expect("import");
        of_source(source, &support)[&offset]
    }

    #[track_caller]
    fn assert_needs(cases: &[(&str, Need)]) {
        for (source, expected) in cases {
            assert_eq!(need(source), *expected, "{source}");
        }
    }

    #[test]
    fn a_handler_makes_an_import_optional() {
        assert_needs(&[
            ("import x", Need::Start),
            ("class A:\n    import x", Need::Start),
            ("if ready:\n    import x", Need::Start),
            ("for i in y:\n    import x", Need::Start),
            (
                "try:\n    import x\nexcept ImportError: pass",
                Need::Handled,
            ),
            (
                "try:\n    from x import y\nexcept ImportError: pass",
                Need::Handled,
            ),
            (
                "try:\n    import x\nexcept ModuleNotFoundError as e: pass",
                Need::Handled,
            ),
            ("try:\n    import x\nexcept Exception: pass", Need::Handled),
            (
                "try:\n    import x\nexcept BaseException: pass",
                Need::Handled,
            ),
            ("try:\n    import x\nexcept: pass", Need::Handled),
            (
                "try:\n    import x\nexcept (OSError, ImportError): pass",
                Need::Handled,
            ),
            (
                "try:\n    import x\nexcept OSError: pass\nexcept ImportError: pass",
                Need::Handled,
            ),
            (
                "import builtins\ntry:\n    import x\nexcept builtins.ImportError: pass",
                Need::Handled,
            ),
            (
                "try:\n    if ready:\n        import x\nexcept ImportError: pass",
                Need::Handled,
            ),
            (
                "try:\n    class A:\n        import x\nexcept ImportError: pass",
                Need::Handled,
            ),
            (
                "def f():\n    try:\n        import x\n    except ImportError: pass",
                Need::Handled,
            ),
            (
                "try:\n    try:\n        import x\n    finally: pass\nexcept ImportError: pass",
                Need::Handled,
            ),
        ]);
    }

    #[test]
    fn suppress_works_like_a_handler() {
        assert_needs(&[
            (
                "from contextlib import suppress\nwith suppress(ImportError):\n    import x",
                Need::Handled,
            ),
            (
                "import contextlib\nwith contextlib.suppress(OSError, ModuleNotFoundError):\n    import x",
                Need::Handled,
            ),
            (
                "import contextlib as c\nwith open('a') as f, c.suppress(Exception):\n    from x import y",
                Need::Handled,
            ),
            (
                "from contextlib import suppress\nwith suppress(ImportError):\n    def f():\n        import x",
                Need::Later,
            ),
            (
                "from contextlib import suppress\nwith suppress(OSError):\n    import x",
                Need::Start,
            ),
            (
                "from contextlib import suppress\nwith suppress():\n    import x",
                Need::Start,
            ),
            (
                "from contextlib import suppress\nwith suppress(ImportError):\n    pass\nimport x",
                Need::Start,
            ),
            (
                "def suppress(error): return open('a')\nwith suppress(ImportError):\n    import x",
                Need::Start,
            ),
        ]);
    }

    #[test]
    fn an_import_outside_of_the_protected_part_is_needed() {
        assert_needs(&[
            // These handlers do not catch it.
            ("try:\n    import x\nexcept OSError: pass", Need::Start),
            (
                "try:\n    import x\nexcept AttributeError: pass",
                Need::Start,
            ),
            ("try:\n    import x\nfinally: pass", Need::Start),
            (
                "class ImportError(Exception): pass\ntry:\n    import x\nexcept ImportError: pass",
                Need::Start,
            ),
            // The other parts of the statement are not protected.
            (
                "try:\n    pass\nexcept ImportError: pass\nelse:\n    import x",
                Need::Start,
            ),
            (
                "try:\n    pass\nexcept ImportError: pass\nfinally:\n    import x",
                Need::Start,
            ),
        ]);
    }

    #[test]
    fn functions_and_handlers_import_later() {
        assert_needs(&[
            (
                "try:\n    import json\nexcept ImportError:\n    import x",
                Need::Later,
            ),
            ("def f():\n    import x", Need::Later),
            ("async def f():\n    import x", Need::Later),
            ("class A:\n    def f(self):\n        import x", Need::Later),
            // The function runs after the `try`.
            (
                "try:\n    def f():\n        import x\nexcept ImportError: pass",
                Need::Later,
            ),
        ]);
    }

    #[test]
    fn branches_that_kipferl_skips_need_nothing() {
        assert_needs(&[
            (
                "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import x",
                Need::Never,
            ),
            (
                "import typing as t\nif t.TYPE_CHECKING:\n    import x",
                Need::Never,
            ),
            (
                "from typing import TYPE_CHECKING\nif not TYPE_CHECKING:\n    pass\nelse:\n    import x",
                Need::Never,
            ),
            (
                "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    pass\nelse:\n    import x",
                Need::Start,
            ),
            (
                "from typing import TYPE_CHECKING\ndef f():\n    if TYPE_CHECKING:\n        import x",
                Need::Never,
            ),
            (
                "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    def f():\n        import x",
                Need::Never,
            ),
            (
                "import sys\nif sys.platform == 'win32':\n    import x",
                Need::Never,
            ),
            (
                "import sys\nif sys.platform == 'darwin':\n    import x",
                Need::Start,
            ),
            (
                "import sys\nif sys.version_info < (3, 11):\n    import x",
                Need::Never,
            ),
            (
                "import sys\nif sys.version_info >= (3, 11):\n    pass\nelse:\n    import x",
                Need::Never,
            ),
            (
                "import os\nif hasattr(os, 'fork'):\n    import x",
                Need::Handled,
            ),
        ]);
    }

    #[test]
    fn a_file_passes_its_own_need_on() {
        for file in [Need::Never, Need::Handled, Need::Later, Need::Start] {
            assert_eq!(Need::Start.within(file), file);
            assert_eq!(Need::Never.within(file), Need::Never);
        }
        assert_eq!(Need::Later.within(Need::Handled), Need::Later);
        assert_eq!(Need::Handled.within(Need::Start), Need::Handled);
        assert_eq!(Need::Later.within(Need::Never), Need::Never);
    }
}
