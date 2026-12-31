//! Finds out what a name in the source refers to.
//!
//! The analysis ignores the order of statements. A name that is bound twice to
//! different things is unknown, because guessing would give wrong findings.
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{ExceptHandler, Expr, ExprContext, Operator, Pattern, Stmt};
use ruff_text_size::TextRange;

use super::support::Support;

/// What an expression stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A module, class, function or constant with this full name.
    Named(String),
    /// An object of the class with this full name.
    Instance(String),
    Unknown,
}

enum Binding<'a> {
    Import(String),
    Expression(&'a Expr, usize),
    /// `with expression as name`.
    Entered(&'a Expr, usize),
    Annotation(&'a Expr, usize),
    Opaque,
}

#[derive(Default)]
struct Scope<'a> {
    parent: Option<usize>,
    is_class: bool,
    names: HashMap<&'a str, Vec<Binding<'a>>>,
    /// Modules whose names were imported with `*`.
    stars: Vec<String>,
}

/// All scopes of one file. Scope 0 is the module.
pub struct Names<'a> {
    support: &'a Support,
    scopes: Vec<Scope<'a>>,
    by_node: HashMap<TextRange, usize>,
    /// What a name in a scope means, once known.
    known: RefCell<HashMap<(usize, String), Value>>,
}

/// The names that led to the current one.
#[derive(Default)]
struct Trail {
    names: Vec<(usize, String)>,
    /// Whether a name referred back to one of them.
    circular: bool,
}

impl<'a> Names<'a> {
    pub fn collect(body: &'a [Stmt], support: &'a Support) -> Self {
        let mut collector = Collector {
            names: Self {
                support,
                scopes: vec![Scope::default()],
                by_node: HashMap::new(),
                known: RefCell::default(),
            },
            current: 0,
        };
        collector.visit_body(body);
        collector.names
    }

    /// The scope that a function, class or lambda opens.
    pub fn scope_of(&self, node: TextRange) -> usize {
        self.by_node.get(&node).copied().unwrap_or(0)
    }

    pub fn resolve(&self, expression: &Expr, scope: usize) -> Value {
        self.follow(expression, scope, &mut Trail::default())
            .unwrap_or(Value::Unknown)
    }

    /// `None` means that the expression refers back to a name on the trail, as
    /// in `text = text + "x"`. Such an assignment does not add a meaning.
    fn follow(&self, expression: &Expr, scope: usize, trail: &mut Trail) -> Option<Value> {
        let builtin = |name: &str| Value::Instance(format!("builtins.{name}"));
        Some(match expression {
            Expr::Name(name) => return self.lookup(&name.id, scope, trail),
            Expr::Attribute(attribute) => match self.follow(&attribute.value, scope, trail)? {
                Value::Named(owner)
                    if self.support.is(&owner, "module") || self.support.is(&owner, "class") =>
                {
                    Value::Named(format!("{owner}.{}", attribute.attr))
                }
                Value::Instance(class) => {
                    let name = format!("{class}.{}", attribute.attr);
                    if self.support.is(&name, "attribute") {
                        // The object behind an attribute, where it is known.
                        instance_or_unknown(&name)
                    } else {
                        Value::Named(name)
                    }
                }
                Value::Named(object) => self.object(&object).map_or(Value::Unknown, |class| {
                    Value::Named(format!("{class}.{}", attribute.attr))
                }),
                Value::Unknown => Value::Unknown,
            },
            Expr::Call(call) => match self.follow(&call.func, scope, trail)? {
                Value::Named(name) if matches!(name.as_str(), "builtins.open" | "io.open") => {
                    opened(call.arguments.find_argument_value("mode", 1))
                }
                Value::Named(name) if name == "pathlib.Path.open" => {
                    opened(call.arguments.find_argument_value("mode", 0))
                }
                Value::Named(name) if self.support.is(&name, "class") => Value::Instance(name),
                Value::Named(name) => instance_or_unknown(&name),
                _ => Value::Unknown,
            },
            Expr::BinOp(operation) => match self.follow(&operation.left, scope, trail)? {
                Value::Instance(class)
                    if (operation.op == Operator::Div && class == "pathlib.Path")
                        || (matches!(operation.op, Operator::Add | Operator::Mod)
                            && class == "builtins.str") =>
                {
                    Value::Instance(class)
                }
                _ => Value::Unknown,
            },
            Expr::Named(named) => return self.follow(&named.value, scope, trail),
            Expr::StringLiteral(_) | Expr::FString(_) => builtin("str"),
            Expr::BytesLiteral(_) => builtin("bytes"),
            Expr::List(_) | Expr::ListComp(_) => builtin("list"),
            Expr::Dict(_) | Expr::DictComp(_) => builtin("dict"),
            Expr::Set(_) | Expr::SetComp(_) => builtin("set"),
            Expr::Tuple(_) => builtin("tuple"),
            _ => Value::Unknown,
        })
    }

    /// The one expression that gives a name its value, and the scope to read it
    /// in. A name with several values, or one from outside, has none.
    pub fn definition(&self, expression: &Expr, start: usize) -> Option<(&'a Expr, usize)> {
        let Expr::Name(name) = expression else {
            return None;
        };
        let mut next = Some(start);
        while let Some(index) = next {
            let scope = self.scopes.get(index)?;
            next = scope.parent;
            if scope.is_class && index != start {
                continue;
            }
            match scope.names.get(name.id.as_str()).map(Vec::as_slice) {
                None => {}
                Some([Binding::Expression(value, scope)]) => return Some((value, *scope)),
                Some(_) => return None,
            }
        }
        None
    }

    /// Whether a name gets a whole number from the source somewhere.
    pub fn holds_whole_number(&self, name: &str, scope: usize) -> bool {
        let bindings = self
            .scopes
            .get(scope)
            .and_then(|scope| scope.names.get(name));
        bindings.into_iter().flatten().any(|binding| {
            matches!(binding, Binding::Expression(Expr::NumberLiteral(literal), _)
                if literal.value.is_int())
        })
    }

    /// The class of an object that a module holds, such as `sys.stdout`.
    pub fn object(&self, name: &str) -> Option<&'static str> {
        self.support
            .is(name, "constant")
            .then(|| result_of(name))
            .flatten()
    }

    fn lookup(&self, name: &str, start: usize, trail: &mut Trail) -> Option<Value> {
        let key = (start, name.to_owned());
        if let Some(value) = self.known.borrow().get(&key) {
            return Some(value.clone());
        }
        if trail.names.contains(&key) {
            trail.circular = true;
            return None;
        }
        trail.names.push(key.clone());
        let value = self.search(name, start, trail);
        trail.names.pop();
        // An answer from inside a circle depends on where the search began.
        if !trail.circular || trail.names.is_empty() {
            self.known.borrow_mut().insert(key, value.clone());
        }
        Some(value)
    }

    fn search(&self, name: &str, start: usize, trail: &mut Trail) -> Value {
        let mut next = Some(start);
        while let Some(index) = next {
            let Some(scope) = self.scopes.get(index) else {
                break;
            };
            next = scope.parent;
            // Functions do not see the names of a surrounding class.
            if scope.is_class && index != start {
                continue;
            }
            if let Some(bindings) = scope.names.get(name) {
                return self.agree(bindings, trail);
            }
            for module in &scope.stars {
                let full = format!("{module}.{name}");
                if self.support.get(&full).is_some() {
                    return Value::Named(full);
                }
            }
        }
        let full = format!("builtins.{name}");
        if self.support.get(&full).is_some() {
            Value::Named(full)
        } else {
            Value::Unknown
        }
    }

    /// The one value that all bindings share.
    fn agree(&self, bindings: &[Binding<'a>], trail: &mut Trail) -> Value {
        let mut shared = None;
        for binding in bindings {
            let value = match binding {
                Binding::Import(name) => Some(Value::Named(name.clone())),
                Binding::Expression(expression, scope) => self.follow(expression, *scope, trail),
                Binding::Entered(expression, scope) => {
                    match self.follow(expression, *scope, trail) {
                        Some(Value::Instance(class)) if class == "tempfile.TemporaryDirectory" => {
                            Some(Value::Instance("builtins.str".to_owned()))
                        }
                        value => value,
                    }
                }
                Binding::Annotation(expression, scope) => {
                    match self.follow(expression, *scope, trail) {
                        Some(Value::Named(name)) if self.support.is(&name, "class") => {
                            Some(Value::Instance(name))
                        }
                        _ => Some(Value::Unknown),
                    }
                }
                Binding::Opaque => Some(Value::Unknown),
            };
            match (&shared, value) {
                (_, None) => {}
                (_, Some(Value::Unknown)) => return Value::Unknown,
                (Some(first), Some(value)) if *first != value => return Value::Unknown,
                (_, Some(value)) => shared = Some(value),
            }
        }
        shared.unwrap_or(Value::Unknown)
    }
}

fn instance_or_unknown(name: &str) -> Value {
    result_of(name).map_or(Value::Unknown, |class| Value::Instance(class.to_owned()))
}

/// The file object that `open` returns for a mode.
fn opened(mode: Option<&Expr>) -> Value {
    let binary = match mode {
        None => false,
        Some(Expr::StringLiteral(mode)) => mode.value.to_str().contains('b'),
        Some(_) => return Value::Unknown,
    };
    let class = if binary {
        "builtins.BinaryFile"
    } else {
        "builtins.TextFile"
    };
    Value::Instance(class.to_owned())
}

/// The class of what a function returns or an attribute holds.
///
/// These are facts about Python's standard library, not claims about Kipferl.
/// Classes without a public name have the names that the conformance suite uses.
fn result_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "os.environ" => "os.Environ",
        "sys.stdin" | "sys.stdout" | "sys.stderr" => "sys.TextIO",
        "argparse.ArgumentParser.parse_args" => "argparse.Namespace",
        "argparse.ArgumentParser.add_subparsers" => "argparse.SubParsersAction",
        "argparse.SubParsersAction.add_parser" => "argparse.ArgumentParser",
        "argparse.ArgumentParser.add_argument_group"
        | "argparse.ArgumentParser.add_mutually_exclusive_group" => "argparse.ArgumentGroup",
        "csv.reader" => "csv.Reader",
        "csv.writer" => "csv.Writer",
        "tempfile.NamedTemporaryFile" => "tempfile.TemporaryFileWrapper",
        "subprocess.run" => "subprocess.CompletedProcess",
        "re.compile" => "re.Pattern",
        "datetime.datetime.now"
        | "datetime.datetime.fromisoformat"
        | "datetime.datetime.fromtimestamp"
        | "datetime.datetime.strptime" => "datetime.datetime",
        "datetime.date.today" => "datetime.date",
        "hashlib.md5" | "hashlib.new" | "hashlib.sha1" | "hashlib.sha224" | "hashlib.sha256"
        | "hashlib.sha384" | "hashlib.sha512" | "hashlib.HASH.copy" => "hashlib.HASH",
        "uuid.uuid1" | "uuid.uuid3" | "uuid.uuid4" | "uuid.uuid5" => "uuid.UUID",
        "hmac.new" | "hmac.HMAC.copy" => "hmac.HMAC",
        "logging.getLogger" => "logging.Logger",
        "sqlite3.connect" => "sqlite3.Connection",
        "sqlite3.Connection.cursor" => "sqlite3.Cursor",
        "pathlib.Path.cwd"
        | "pathlib.Path.home"
        | "pathlib.Path.parent"
        | "pathlib.Path.resolve"
        | "pathlib.Path.absolute"
        | "pathlib.Path.expanduser"
        | "pathlib.Path.with_suffix"
        | "pathlib.Path.with_name"
        | "pathlib.Path.joinpath" => "pathlib.Path",
        "builtins.input"
        | "builtins.repr"
        | "builtins.str.strip"
        | "builtins.str.lower"
        | "builtins.str.upper"
        | "builtins.str.replace"
        | "builtins.str.join"
        | "builtins.str.format"
        | "os.getcwd"
        | "os.path.join"
        | "os.path.basename"
        | "os.path.dirname"
        | "os.path.abspath"
        | "pathlib.Path.name"
        | "pathlib.Path.stem"
        | "pathlib.Path.suffix"
        | "pathlib.Path.read_text"
        | "hashlib.HASH.hexdigest"
        | "hmac.HMAC.hexdigest"
        | "json.dumps" => "builtins.str",
        "builtins.str.split" | "builtins.str.splitlines" | "builtins.sorted" => "builtins.list",
        "builtins.str.encode"
        | "hashlib.HASH.digest"
        | "hmac.HMAC.digest"
        | "pathlib.Path.read_bytes" => "builtins.bytes",
        _ => return None,
    })
}

struct Collector<'a> {
    names: Names<'a>,
    current: usize,
}

impl<'a> Collector<'a> {
    fn bind(&mut self, name: &'a str, binding: Binding<'a>) {
        self.bind_in(self.current, name, binding);
    }

    fn bind_in(&mut self, scope: usize, name: &'a str, binding: Binding<'a>) {
        if let Some(scope) = self.names.scopes.get_mut(scope) {
            scope.names.entry(name).or_default().push(binding);
        }
    }

    fn open(&mut self, node: TextRange, is_class: bool) -> usize {
        let index = self.names.scopes.len();
        self.names.scopes.push(Scope {
            parent: Some(self.current),
            is_class,
            ..Scope::default()
        });
        self.names.by_node.insert(node, index);
        std::mem::replace(&mut self.current, index)
    }

    fn bind_parameters(&mut self, parameters: &'a ruff_python_ast::Parameters, outer: usize) {
        for parameter in parameters.iter_non_variadic_params() {
            let binding = parameter
                .parameter
                .annotation
                .as_deref()
                .map_or(Binding::Opaque, |annotation| {
                    Binding::Annotation(annotation, outer)
                });
            self.bind(parameter.parameter.name.as_str(), binding);
        }
        for parameter in [&parameters.vararg, &parameters.kwarg]
            .into_iter()
            .flatten()
        {
            self.bind(parameter.name.as_str(), Binding::Opaque);
        }
    }
}

impl<'a> Visitor<'a> for Collector<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::Import(import) => {
                for alias in &import.names {
                    let full = alias.name.as_str();
                    if let Some(name) = &alias.asname {
                        self.bind(name.as_str(), Binding::Import(full.to_owned()));
                    } else {
                        let root = full.split('.').next().unwrap_or(full);
                        self.bind(root, Binding::Import(root.to_owned()));
                    }
                }
            }
            Stmt::ImportFrom(import) => {
                let module = import.module.as_deref().unwrap_or_default();
                for alias in &import.names {
                    let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
                    if import.level > 0 {
                        self.bind(name, Binding::Opaque);
                    } else if name == "*" {
                        if let Some(scope) = self.names.scopes.get_mut(self.current) {
                            scope.stars.push(module.to_owned());
                        }
                    } else {
                        self.bind(name, Binding::Import(format!("{module}.{}", alias.name)));
                    }
                }
            }
            Stmt::FunctionDef(function) => {
                self.bind(function.name.as_str(), Binding::Opaque);
                let outer = self.open(function.range, false);
                self.bind_parameters(&function.parameters, outer);
                self.visit_body(&function.body);
                self.current = outer;
            }
            Stmt::ClassDef(class) => {
                self.bind(class.name.as_str(), Binding::Opaque);
                let outer = self.open(class.range, true);
                self.visit_body(&class.body);
                self.current = outer;
            }
            Stmt::Assign(assignment) => {
                if let [Expr::Name(target)] = assignment.targets.as_slice() {
                    self.bind(
                        &target.id,
                        Binding::Expression(&assignment.value, self.current),
                    );
                    self.visit_expr(&assignment.value);
                } else {
                    visitor::walk_stmt(self, statement);
                }
            }
            Stmt::AnnAssign(assignment) => {
                if let Expr::Name(target) = &*assignment.target {
                    let binding = Binding::Annotation(&assignment.annotation, self.current);
                    self.bind(&target.id, binding);
                }
                if let Some(value) = &assignment.value {
                    self.visit_expr(value);
                }
            }
            Stmt::With(with) => {
                for item in &with.items {
                    self.visit_expr(&item.context_expr);
                    match item.optional_vars.as_deref() {
                        Some(Expr::Name(target)) => self.bind(
                            &target.id,
                            Binding::Entered(&item.context_expr, self.current),
                        ),
                        Some(target) => self.visit_expr(target),
                        None => {}
                    }
                }
                self.visit_body(&with.body);
            }
            // An assignment elsewhere may change what these names mean.
            Stmt::Global(global) => {
                for name in &global.names {
                    self.bind(name.as_str(), Binding::Opaque);
                    self.bind_in(0, name.as_str(), Binding::Opaque);
                }
            }
            Stmt::Nonlocal(nonlocal) => {
                for name in &nonlocal.names {
                    self.bind(name.as_str(), Binding::Opaque);
                    let mut outer = self.names.scopes.get(self.current).and_then(|s| s.parent);
                    while let Some(index) = outer {
                        if index > 0 {
                            self.bind_in(index, name.as_str(), Binding::Opaque);
                        }
                        outer = self.names.scopes.get(index).and_then(|scope| scope.parent);
                    }
                }
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }

    fn visit_expr(&mut self, expression: &'a Expr) {
        match expression {
            Expr::Name(name) if !matches!(name.ctx, ExprContext::Load) => {
                self.bind(&name.id, Binding::Opaque);
            }
            Expr::Named(named) => {
                if let Expr::Name(target) = &*named.target {
                    self.bind(&target.id, Binding::Expression(&named.value, self.current));
                }
                self.visit_expr(&named.value);
            }
            Expr::Lambda(lambda) => {
                let outer = self.open(lambda.range, false);
                if let Some(parameters) = &lambda.parameters {
                    self.bind_parameters(parameters, outer);
                }
                self.visit_expr(&lambda.body);
                self.current = outer;
            }
            _ => visitor::walk_expr(self, expression),
        }
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(clause) = handler;
        if let Some(name) = &clause.name {
            self.bind(name.as_str(), Binding::Opaque);
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(pattern) => pattern.name.as_ref(),
            Pattern::MatchStar(pattern) => pattern.name.as_ref(),
            Pattern::MatchMapping(pattern) => pattern.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = name {
            self.bind(name.as_str(), Binding::Opaque);
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_annotation(&mut self, _annotation: &'a Expr) {}
}

/// Names that the program defines itself, as functions, classes or attributes.
pub fn defined_members(body: &[Stmt]) -> BTreeSet<String> {
    #[derive(Default)]
    struct Members(BTreeSet<String>);
    impl<'a> Visitor<'a> for Members {
        fn visit_stmt(&mut self, statement: &'a Stmt) {
            match statement {
                Stmt::FunctionDef(function) => {
                    self.0.insert(function.name.to_string());
                }
                Stmt::ClassDef(class) => {
                    for member in &class.body {
                        if let Stmt::AnnAssign(field) = member
                            && let Expr::Name(name) = &*field.target
                        {
                            self.0.insert(name.id.to_string());
                        }
                    }
                }
                _ => {}
            }
            visitor::walk_stmt(self, statement);
        }

        fn visit_expr(&mut self, expression: &'a Expr) {
            if let Expr::Attribute(attribute) = expression
                && !matches!(attribute.ctx, ExprContext::Load)
            {
                self.0.insert(attribute.attr.to_string());
            }
            visitor::walk_expr(self, expression);
        }
    }
    let mut members = Members::default();
    members.visit_body(body);
    members.0
}
