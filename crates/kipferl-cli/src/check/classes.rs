//! Class definitions that Kipferl refuses.
//!
//! `k_choose_base` in `pocketpy/kipferl/vm.c` decides about base classes, and
//! `pocketpy/kipferl/README.md` lists its rules. Change both together.
use std::collections::HashMap;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtClassDef};

use super::names::{Names, Value};
use super::support::Support;

/// Only a circle of classes is longer.
const MAX_DEPTH: usize = 50;

pub enum Bases {
    Supported,
    /// The two classes that do not fit together.
    Several(String, String),
    /// The first class may derive from the second one in another file.
    Unclear(String, String),
}

/// A class and everything it derives from, by name.
struct Line {
    names: Vec<String>,
    /// Whether the source shows all of them.
    complete: bool,
}

/// The classes that one file defines, by name.
pub struct Classes<'a> {
    support: &'a Support,
    defined: HashMap<&'a str, Vec<&'a StmtClassDef>>,
}

impl<'a> Classes<'a> {
    pub fn collect(body: &'a [Stmt], support: &'a Support) -> Self {
        struct Search<'a>(HashMap<&'a str, Vec<&'a StmtClassDef>>);
        impl<'a> Visitor<'a> for Search<'a> {
            fn visit_stmt(&mut self, statement: &'a Stmt) {
                if let Stmt::ClassDef(class) = statement {
                    self.0.entry(class.name.as_str()).or_default().push(class);
                }
                visitor::walk_stmt(self, statement);
            }
            fn visit_expr(&mut self, _expression: &'a Expr) {}
        }
        let mut search = Search(HashMap::new());
        search.visit_body(body);
        Self {
            support,
            defined: search.0,
        }
    }

    /// What happens to the bases of `class`.
    pub fn bases(&self, class: &StmtClassDef, names: &Names, scope: usize) -> Bases {
        let bases = class.bases();
        if bases.len() < 2 || bases.iter().any(Expr::is_starred_expr) {
            return Bases::Supported;
        }
        // Only type checkers need these. The class works the same without them.
        let is_marker = |line: &Line| {
            matches!(
                line.names.first().map(String::as_str),
                Some("typing.Generic" | "typing.Protocol" | "builtins.object")
            )
        };
        let mut others = bases
            .iter()
            .map(|base| (base, self.line(base, names, scope)))
            .filter(|(_, line)| !is_marker(line));
        let Some((chosen, line)) = others.next() else {
            return Bases::Supported;
        };
        let mut unclear = Bases::Supported;
        for (base, other) in others {
            let has = |line: &Line, name: &str| line.names.iter().any(|known| known == name);
            let is_dict = has(&line, TYPED_DICT) && has(&other, TYPED_DICT);
            if is_dict || other.names.first().is_some_and(|name| has(&line, name)) {
                continue;
            }
            let (first, second) = (shown(chosen), shown(base));
            if line.complete && !other.names.is_empty() {
                return Bases::Several(first, second);
            }
            unclear = Bases::Unclear(first, second);
        }
        unclear
    }

    /// Whether `test` is true for one of the classes in this file that `class`
    /// derives from. A built-in exception counts as well: its objects accept
    /// every attribute.
    pub fn any_base(
        &self,
        class: &StmtClassDef,
        names: &Names,
        scope: usize,
        test: &dyn Fn(&'a StmtClassDef) -> bool,
    ) -> bool {
        class.bases().iter().any(|base| {
            self.line(base, names, scope).names.iter().any(|name| {
                name == "builtins.BaseException"
                    || name
                        .strip_suffix(IN_THIS_FILE)
                        .and_then(|name| self.defined.get(name)?.first())
                        .is_some_and(|base| test(base))
            })
        })
    }

    fn line(&self, class: &Expr, names: &Names, scope: usize) -> Line {
        let mut line = Line {
            names: Vec::new(),
            complete: true,
        };
        self.follow(class, names, scope, 0, &mut line);
        line
    }

    fn follow(&self, class: &Expr, names: &Names, scope: usize, depth: usize, line: &mut Line) {
        let class = without_parameters(class);
        if let Value::Named(name) = names.resolve(class, scope)
            && self.support.get(&name).is_some()
        {
            let mut next = Some(name);
            while let Some(name) = next {
                next = parent(&name).map(str::to_owned);
                line.names.push(name);
            }
            return;
        }
        let defined = match class {
            Expr::Name(name) => self.defined.get(name.id.as_str()),
            _ => None,
        };
        // Two classes with one name may be different.
        let Some([defined]) = defined.map(Vec::as_slice) else {
            line.complete = false;
            return;
        };
        line.names.push(format!("{}{IN_THIS_FILE}", defined.name));
        if depth > MAX_DEPTH {
            line.complete = false;
            return;
        }
        for base in defined.bases() {
            self.follow(base, names, scope, depth.saturating_add(1), line);
        }
    }
}

/// `dict` for `dict[str, int]`.
pub fn without_parameters(class: &Expr) -> &Expr {
    match class {
        Expr::Subscript(generic) => &generic.value,
        class => class,
    }
}

/// Whether Python allows classes that extend this one and Kipferl does not.
/// A test in `tests/check.rs` compares the list with the engine.
pub fn is_sealed(class: &str) -> bool {
    class.strip_prefix("builtins.").is_some_and(|name| {
        matches!(
            name,
            "bytearray"
                | "bytes"
                | "classmethod"
                | "complex"
                | "enumerate"
                | "filter"
                | "float"
                | "int"
                | "list"
                | "map"
                | "property"
                | "reversed"
                | "staticmethod"
                | "str"
                | "super"
                | "tuple"
                | "type"
                | "zip"
        )
    })
}

/// Follows the name of a class that is not from a module.
const IN_THIS_FILE: &str = " in this file";
const TYPED_DICT: &str = "typing.TypedDict";

/// The base of a class that programs combine with others. Everything else
/// counts as a class of its own.
fn parent(class: &str) -> Option<&'static str> {
    let name = class.strip_prefix("builtins.").unwrap_or(class);
    Some(match name {
        "KeyError" | "IndexError" => "builtins.LookupError",
        "ZeroDivisionError" | "OverflowError" | "FloatingPointError" => "builtins.ArithmeticError",
        "UnicodeDecodeError" | "UnicodeEncodeError" | "UnicodeTranslateError" => {
            "builtins.UnicodeError"
        }
        "UnicodeError" | "json.JSONDecodeError" => "builtins.ValueError",
        "ConnectionResetError"
        | "ConnectionRefusedError"
        | "ConnectionAbortedError"
        | "BrokenPipeError" => "builtins.ConnectionError",
        "FileNotFoundError" | "FileExistsError" | "PermissionError" | "NotADirectoryError"
        | "IsADirectoryError" | "TimeoutError" | "InterruptedError" | "BlockingIOError"
        | "ChildProcessError" | "ProcessLookupError" | "ConnectionError" => "builtins.OSError",
        "NotImplementedError" | "RecursionError" => "builtins.RuntimeError",
        "ModuleNotFoundError" => "builtins.ImportError",
        "UnboundLocalError" => "builtins.NameError",
        "Exception" | "KeyboardInterrupt" | "SystemExit" | "GeneratorExit" => {
            "builtins.BaseException"
        }
        "StopIteration" | "StopAsyncIteration" | "Warning" => "builtins.Exception",
        name if class.starts_with("builtins.") && name.ends_with("Error") => "builtins.Exception",
        name if class.starts_with("builtins.") && name.ends_with("Warning") => "builtins.Warning",
        "bool" => "builtins.int",
        "collections.OrderedDict" | "collections.defaultdict" | "collections.Counter" => {
            "builtins.dict"
        }
        "enum.IntEnum" | "enum.StrEnum" | "enum.Flag" => "enum.Enum",
        "enum.IntFlag" => "enum.Flag",
        _ => return None,
    })
}

fn shown(class: &Expr) -> String {
    match class {
        Expr::Name(name) => name.id.to_string(),
        Expr::Attribute(attribute) => attribute.attr.to_string(),
        Expr::Subscript(generic) => shown(&generic.value),
        _ => "another class".to_owned(),
    }
}
