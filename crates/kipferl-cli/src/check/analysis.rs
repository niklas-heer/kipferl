//! Walks one parsed file and compares what it uses with what Kipferl supports.
use std::collections::BTreeSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Alias, Arguments, Comprehension, ExceptHandler, Expr, ExprCall, ExprContext,
    InterpolatedStringElement, Mod, Number, Operator, Pattern, PythonVersion, Stmt, StmtClassDef,
    StmtIf, StmtImportFrom, TypeParam, UnaryOp,
};
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};
use ruff_text_size::{Ranged, TextRange};
use serde::Serialize;

use super::advice;
use super::classes::{self, Bases, Classes};
use super::conditions::{self, Condition};
use super::ignored;
use super::names::{Names, Value, defined_members};
use super::needs::{self, Needs};
use super::support::{Difference, Entry, Status, Support};
use super::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Not Python 3.12, so nothing else in the file was checked.
    Invalid,
    /// Fails in Kipferl.
    Unsupported,
    /// Works, with a known difference from Python.
    Different,
    /// Cannot be decided by reading the source.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Syntax,
    Module,
    Name,
    Argument,
    Dynamic,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub range: TextRange,
    pub verdict: Verdict,
    pub kind: Kind,
    /// `asyncio`, `pathlib.Path.walk` or `syntax.Nonlocal`.
    pub name: String,
    pub reason: String,
    pub suggestion: Option<String>,
    /// What has to happen before the difference shows, if the suite knows.
    pub condition: Option<String>,
    /// Nothing in the file hints at that condition.
    pub rare: bool,
    /// What differs, without the name. Several names can share it.
    pub about: Option<String>,
    /// The program checks for this itself, for example with `except ImportError`.
    pub guarded: bool,
    /// Only one example of this syntax was tried, so ask the compiler.
    pub from_example: bool,
}

/// How an imported module is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A file of the program.
    Local,
    /// A file that no import statement names, so `build` leaves it out.
    Unpacked,
    /// Installed with `kipferl add`.
    Package,
    Elsewhere,
}

#[derive(Debug, Default)]
pub struct Analysis {
    pub findings: Vec<Finding>,
    /// Modules the file imports, for following local ones. Relative imports
    /// keep their leading dots.
    pub imports: BTreeSet<String>,
    /// Names used here that exist in Kipferl but have no conformance case yet.
    pub untested: BTreeSet<String>,
}

pub fn analyze(source: &str, support: &Support, origin: &dyn Fn(&str) -> Origin) -> Analysis {
    let options = ParseOptions::from(Mode::Module).with_target_version(PythonVersion::PY312);
    let parsed = parse_unchecked(source, options);
    let mut errors: Vec<_> = parsed
        .errors()
        .iter()
        .map(|error| (error.location, error.error.to_string()))
        .chain(
            parsed
                .unsupported_syntax_errors()
                .iter()
                .map(|error| (error.range, error.to_string())),
        )
        .collect();
    errors.sort_by_key(|(range, _)| range.start());
    let Mod::Module(module) = parsed.syntax() else {
        return Analysis::default();
    };
    if let Some((range, reason)) = errors.into_iter().next() {
        return Analysis {
            findings: vec![Finding {
                range,
                verdict: Verdict::Invalid,
                kind: Kind::Syntax,
                name: "syntax".to_owned(),
                reason: sentence(&reason),
                suggestion: advice::for_invalid(source, range.start().to_usize())
                    .map(str::to_owned),
                condition: None,
                rare: false,
                about: None,
                guarded: false,
                from_example: false,
            }],
            ..Analysis::default()
        };
    }
    let names = Names::collect(&module.body, support);
    let mut checker = Checker {
        support,
        origin,
        needs: needs::of_body(&module.body, &names),
        names,
        classes: Classes::collect(&module.body, support),
        members: defined_members(&module.body),
        words: words::collect(&module.body),
        result: Analysis::default(),
        scope: 0,
        guards: 0,
        unsupported_async: 0,
        in_function: false,
        keeps_annotations: keeps_annotations(&module.body),
    };
    checker.visit_body(&module.body);
    let mut result = checker.result;
    result
        .findings
        .sort_by_key(|finding| (finding.range.start(), finding.verdict, finding.name.clone()));
    result
}

struct Checker<'a> {
    support: &'a Support,
    origin: &'a dyn Fn(&str) -> Origin,
    names: Names<'a>,
    /// What it means when an imported module is missing.
    needs: Needs,
    classes: Classes<'a>,
    members: BTreeSet<String>,
    /// Attributes and keywords of the file, which hint at rare differences.
    words: BTreeSet<&'a str>,
    result: Analysis,
    scope: usize,
    /// How many surrounding statements handle a missing feature.
    guards: usize,
    /// How many surrounding functions are already reported as `async def`.
    unsupported_async: usize,
    /// Whether the current statements belong to a function, not to a class in it.
    in_function: bool,
    /// Whether annotations stay text because of `from __future__ import annotations`.
    keeps_annotations: bool,
}

impl<'a> Checker<'a> {
    fn report(
        &mut self,
        range: TextRange,
        verdict: Verdict,
        kind: Kind,
        name: &str,
        reason: String,
    ) {
        self.result.findings.push(Finding {
            range,
            verdict,
            kind,
            name: name.to_owned(),
            suggestion: (verdict == Verdict::Unsupported)
                .then(|| advice::suggest(name, self.support))
                .flatten(),
            reason,
            condition: None,
            rare: false,
            about: None,
            guarded: self.guards > 0,
            from_example: kind == Kind::Syntax && !name.contains('-'),
        });
    }

    /// Report each known difference of a name on its own, because one of them
    /// may be rare and another may not.
    fn differences(
        &mut self,
        range: TextRange,
        kind: Kind,
        name: &str,
        what: &str,
        differences: &[Difference],
    ) {
        for difference in differences {
            let is_hinted = difference
                .words
                .iter()
                .any(|word| self.words.contains(word.as_str()));
            self.result.findings.push(Finding {
                range,
                verdict: Verdict::Different,
                kind,
                name: name.to_owned(),
                reason: format!("{what} differs from Python: {}.", difference.about),
                suggestion: None,
                condition: difference.when.clone(),
                rare: difference.when.is_some() && !is_hinted,
                about: Some(difference.about.clone()),
                guarded: self.guards > 0,
                from_example: false,
            });
        }
    }

    /// Look at an import statement. Its place alone decides whether the program
    /// handles a missing module, because no `try` around a function helps.
    fn import(&mut self, statement: &Stmt, walk: impl FnOnce(&mut Self)) {
        let need = self.needs.get(&statement.start().to_usize());
        let is_optional = need.is_some_and(|need| need.is_optional());
        let outer = std::mem::replace(&mut self.guards, usize::from(is_optional));
        walk(self);
        self.guards = outer;
    }

    fn guarded(&mut self, walk: impl FnOnce(&mut Self)) {
        self.guards = self.guards.saturating_add(1);
        walk(self);
        self.guards = self.guards.saturating_sub(1);
    }

    /// Look up a syntax element. Returns false when Kipferl lacks it.
    fn syntax(&mut self, node: &str, range: TextRange) -> bool {
        let name = format!("syntax.{node}");
        let Some(entry) = self.support.get(&name) else {
            return true;
        };
        match (entry.status, describe_syntax(node)) {
            (Status::Missing, Some(what)) => self.report(
                range,
                Verdict::Unsupported,
                Kind::Syntax,
                &name,
                format!("Kipferl does not support {what} yet."),
            ),
            // The compiler explains the others in its own words, and
            // `behaviour` finds the differences that show only in a run.
            (Status::Missing | Status::Different, _) => {}
            _ => self.used(&name),
        }
        entry.status != Status::Missing
    }

    /// Report differences that matter where a class stands for itself: in
    /// `isinstance`, in `except` and as a base class. Calling it hides them.
    fn identity(&mut self, expression: &'a Expr) {
        if let Expr::Tuple(classes) = expression {
            for class in &classes.elts {
                self.identity(class);
            }
            return;
        }
        let Value::Named(name) = self.names.resolve(expression, self.scope) else {
            return;
        };
        let Some(entry) = self.support.get(&name) else {
            return;
        };
        self.differences(
            expression.range(),
            Kind::Name,
            &name,
            &describe(&name, &entry.kind),
            &entry.identity,
        );
    }

    /// Report a use of one behaviour that a case proves to be different.
    fn behaviour(&mut self, name: &str, what: &str, range: TextRange) {
        if let Some(reason) = self.support.failing(name) {
            self.report(
                range,
                Verdict::Unsupported,
                Kind::Syntax,
                name,
                format!("Kipferl does not support {what} yet: {reason}."),
            );
        }
    }

    /// Report `int(x.hexdigest(), 16)`, which needs at least 128 bits.
    fn long_digest(&mut self, range: TextRange) {
        if self.support.failing(BIG_INTEGERS).is_none() {
            return;
        }
        self.report(
            range,
            Verdict::Unsupported,
            Kind::Name,
            BIG_INTEGERS,
            "Kipferl does not support whole numbers over 64 bits yet, and a whole digest is longer than that.".to_owned(),
        );
        if let Some(finding) = self.result.findings.last_mut() {
            finding.suggestion = Some(
                "Use a part of the digest, for example its first 15 characters: hexdigest()[:15]."
                    .to_owned(),
            );
        }
    }

    /// Remember a name that the suite never compared with `CPython`.
    fn used(&mut self, name: &str) {
        // Claims are about behaviours, never about a whole module.
        if self.support.get(name).is_some_and(|entry| {
            matches!(entry.status, Status::Unknown | Status::Untested)
                && !entry.compared
                && entry.kind != "module"
        }) {
            self.result.untested.insert(name.to_owned());
        }
    }

    /// Report a name that the conformance data describes. Returns false when
    /// Kipferl lacks it.
    fn known(&mut self, name: &str, kind: Kind, range: TextRange) -> bool {
        let Some(entry) = self.support.get(name) else {
            return true;
        };
        let what = describe(name, &entry.kind);
        if entry.status == Status::Missing {
            self.report(
                range,
                Verdict::Unsupported,
                kind,
                name,
                format!("Kipferl does not support {what} yet."),
            );
            return false;
        }
        self.differences(range, kind, name, &what, &entry.reasons);
        self.used(name);
        true
    }

    /// Check an import. Returns whether its names can be looked up.
    fn module(&mut self, name: &str, range: TextRange) -> bool {
        self.result.imports.insert(name.to_owned());
        if matches!((self.origin)(name), Origin::Local | Origin::Unpacked) {
            return false;
        }
        if self.support.get(name).is_some() {
            // `import a.b` needs both, but the outermost gap explains both.
            if let Some(parent) = self.support.missing_parent(name).map(str::to_owned) {
                return self.known(&parent, Kind::Module, range);
            }
            return self.known(name, Kind::Module, range);
        }
        if (self.origin)(name) == Origin::Package {
            return false;
        }
        if self.support.cpython.is_none() {
            self.report(
                range,
                Verdict::Unknown,
                Kind::Module,
                name,
                format!("This build of Kipferl has no data about the module {name}."),
            );
            return false;
        }
        // The data does not list what is inside a missing package.
        if let Some(parent) = self.support.missing_parent(name).map(str::to_owned) {
            return self.known(&parent, Kind::Module, range);
        }
        let root = name.split('.').next().unwrap_or(name);
        let reason = if root != name && self.support.get(root).is_some() {
            format!("Kipferl has {root}, but no module {name}.")
        } else {
            format!("The module {name} is not part of Kipferl and not a file of this program.")
        };
        self.report(range, Verdict::Unsupported, Kind::Module, name, reason);
        false
    }

    fn import_from(&mut self, import: &'a StmtImportFrom) {
        let module = import.module.as_deref().unwrap_or_default();
        if import.level > 0 {
            let dots = ".".repeat(usize::try_from(import.level).unwrap_or(1));
            self.result.imports.insert(format!("{dots}{module}"));
            for alias in &import.names {
                let separator = if module.is_empty() { "" } else { "." };
                self.result
                    .imports
                    .insert(format!("{dots}{module}{separator}{}", alias.name));
            }
            return;
        }
        let range = import
            .module
            .as_ref()
            .map_or(import.range, |module| module.range);
        let searchable = self.module(module, range);
        if module == "__future__" && searchable {
            // A future import is a request to the compiler. All but these two
            // are part of every Python 3, so they change nothing.
            let changes =
                |alias: &&Alias| matches!(alias.name.as_str(), "annotations" | "barry_as_FLUFL");
            for alias in import.names.iter().filter(changes) {
                self.known(
                    &format!("__future__.{}", alias.name),
                    Kind::Name,
                    alias.range,
                );
            }
        }
        for alias in &import.names {
            self.imported_name(module, alias, searchable);
        }
    }

    fn imported_name(&mut self, module: &str, alias: &'a Alias, searchable: bool) {
        let full = format!("{module}.{}", alias.name);
        if !searchable {
            // `from package import module` may name a file.
            self.result.imports.insert(full);
        } else if alias.name.as_str() == "*" || module == "__future__" {
        } else if self.support.is(&full, "module") {
            self.module(&full, alias.range);
        } else {
            self.name(&full, alias.range);
        }
    }

    /// Check one name of a module or class that the data covers.
    fn name(&mut self, full: &str, range: TextRange) {
        if self.support.missing_parent(full).is_some() {
            return;
        }
        if self.support.get(full).is_some() {
            self.known(full, Kind::Name, range);
            return;
        }
        let Some((owner, member)) = full.rsplit_once('.') else {
            return;
        };
        let Some(entry) = self.support.get(owner) else {
            return;
        };
        // Objects may have attributes that no list can contain.
        if entry.kind != "module" || member.starts_with("__") || !self.support.describes(owner) {
            return;
        }
        let native = entry.status == Status::Native;
        let (verdict, reason) = if native {
            (
                Verdict::Unsupported,
                format!("Kipferl's module {owner} has no name {member}."),
            )
        } else if member.starts_with('_') {
            (
                Verdict::Unknown,
                format!("{full} is private in Python, so it is not checked."),
            )
        } else {
            (
                Verdict::Unknown,
                format!("{owner} has no public name {member} in Python 3.12."),
            )
        };
        self.report(range, verdict, Kind::Name, full, reason);
    }

    fn call(&mut self, call: &'a ExprCall) {
        let Value::Named(name) = self.names.resolve(&call.func, self.scope) else {
            return;
        };
        self.dynamic(call, &name);
        if self.support.missing_parent(&name).is_some() {
            return;
        }
        let Some(entry) = self.support.get(&name) else {
            return;
        };
        if entry.status == Status::Missing {
            return;
        }
        self.positional(call, &name, entry);
        for keyword in &call.arguments.keywords {
            let Some(argument) = &keyword.arg else {
                if !entry.missing_keywords.is_empty() {
                    let list = entry.missing_keywords.join(", ");
                    self.report(
                        keyword.range,
                        Verdict::Unknown,
                        Kind::Argument,
                        &name,
                        format!("Kipferl's {name} does not accept {list}. Whether this call passes one of them is decided at run time."),
                    );
                }
                continue;
            };
            let rejected = entry
                .missing_keywords
                .iter()
                .any(|missing| missing == argument.as_str());
            let unlisted = entry
                .keywords
                .as_ref()
                .is_some_and(|keywords| !keywords.iter().any(|known| known == argument.as_str()));
            if rejected || unlisted {
                self.report(
                    TextRange::new(argument.start(), argument.end()),
                    Verdict::Unsupported,
                    Kind::Argument,
                    &format!("{name}({argument}=)"),
                    format!("Kipferl's {name} does not accept the argument {argument}."),
                );
            }
        }
    }

    /// Check how many positional arguments a call passes.
    fn positional(&mut self, call: &'a ExprCall, name: &str, entry: &Entry) {
        let arguments = &call.arguments.args;
        // `str.upper(text)` passes the object itself as well.
        let unbound = entry.kind == "method"
            && matches!(&*call.func, Expr::Attribute(function)
                if matches!(self.names.resolve(&function.value, self.scope), Value::Named(_)));
        if unbound
            || arguments.iter().any(Expr::is_starred_expr)
            || !entry.missing_counts.contains(&arguments.len())
        {
            return;
        }
        let count = arguments.len();
        let noun = if count == 1 { "argument" } else { "arguments" };
        self.report(
            call.func.range(),
            Verdict::Unsupported,
            Kind::Argument,
            name,
            format!("Kipferl's {name} does not accept a call with {count} positional {noun}."),
        );
    }

    /// Code and names that exist only while the program runs.
    fn dynamic(&mut self, call: &'a ExprCall, name: &str) {
        let argument = |index: usize| call.arguments.args.get(index);
        let text = |expression: Option<&Expr>| match expression {
            Some(Expr::StringLiteral(text)) => Some(text.value.to_str().to_owned()),
            _ => None,
        };
        let unknown = |checker: &mut Self, reason: String| {
            checker.report(
                call.func.range(),
                Verdict::Unknown,
                Kind::Dynamic,
                name,
                reason,
            );
        };
        match name {
            "builtins.isinstance" | "builtins.issubclass" => {
                if let Some(classes) = argument(1) {
                    self.identity(classes);
                }
            }
            "builtins.int" | "builtins.int.from_bytes"
                if argument(0).is_some_and(is_whole_digest) =>
            {
                self.long_digest(call.range());
            }
            "importlib.import_module" | "builtins.__import__" => match text(argument(0)) {
                Some(module) if (self.origin)(&module) == Origin::Unpacked => unknown(
                    self,
                    format!(
                        "kipferl build packs {module} only when an import statement names it, so it was not checked."
                    ),
                ),
                Some(module) if !module.starts_with('.') => {
                    self.module(&module, call.range());
                }
                _ => unknown(
                    self,
                    "The imported module is chosen at run time.".to_owned(),
                ),
            },
            "builtins.exec" | "builtins.eval" | "builtins.compile" => {
                let function = describe(name, "");
                unknown(
                    self,
                    format!(
                        "{function}() runs code that exists only while the program runs, so the check could not read it."
                    ),
                );
            }
            "builtins.getattr" => {
                let Some(target) = argument(0) else { return };
                let Value::Named(owner) = self.names.resolve(target, self.scope) else {
                    return;
                };
                if !self.support.is(&owner, "module") {
                    return;
                }
                match text(argument(1)) {
                    // A default means that the program expects a gap.
                    Some(member) if argument(2).is_some() => {
                        self.guarded(|checker| {
                            checker.name(&format!("{owner}.{member}"), call.range());
                        });
                    }
                    Some(member) => self.name(&format!("{owner}.{member}"), call.range()),
                    None => unknown(
                        self,
                        format!("The name taken from {owner} is chosen at run time."),
                    ),
                }
            }
            _ => {}
        }
    }

    fn attribute(&mut self, attribute: &'a ruff_python_ast::ExprAttribute) {
        let member = attribute.attr.as_str();
        let owner = match self.names.resolve(&attribute.value, self.scope) {
            Value::Named(owner)
                if self.support.is(&owner, "module") || self.support.is(&owner, "class") =>
            {
                owner
            }
            Value::Instance(class) => {
                let full = format!("{class}.{member}");
                if self.support.is(&full, "attribute")
                    && self.support.missing_parent(&full).is_none()
                    && self
                        .support
                        .get(&full)
                        .is_some_and(|entry| entry.status == Status::Missing)
                {
                    // The measurement looks at the class. Many attributes
                    // exist only on its objects.
                    self.report(
                        attribute.attr.range,
                        Verdict::Unknown,
                        Kind::Name,
                        &full,
                        format!("Kipferl's class {class} does not list the attribute {member}. Its objects may still have it."),
                    );
                    return;
                }
                class
            }
            Value::Named(object) => match self.names.object(&object) {
                Some(class) => class.to_owned(),
                None => return,
            },
            Value::Unknown => {
                let imports = &self.result.imports;
                let full = self.support.missing_members(member).iter().find(|full| {
                    let owner = full.rsplit_once('.').map_or("", |(owner, _)| owner);
                    // A class that the file never names is an unlikely guess.
                    owner.starts_with("builtins.")
                        || imports
                            .iter()
                            .any(|import| import.split('.').next() == owner.split('.').next())
                });
                if !self.members.contains(member)
                    && let Some(full) = full.cloned()
                {
                    self.report(
                        attribute.attr.range,
                        Verdict::Unknown,
                        Kind::Name,
                        &full,
                        format!("If this is {full}, Kipferl does not support it yet. The type of the object is not clear from the source."),
                    );
                }
                return;
            }
        };
        if matches!((self.origin)(&owner), Origin::Local | Origin::Unpacked) {
            return;
        }
        self.name(&format!("{owner}.{member}"), attribute.attr.range);
    }

    fn number(&mut self, expression: &'a Expr) {
        // Report the step that leaves the range, not everything around it.
        let too_large = match expression {
            Expr::NumberLiteral(literal) => {
                matches!(&literal.value, Number::Int(value) if value.as_i64().is_none())
            }
            Expr::BinOp(operation) => {
                match (constant(&operation.left), constant(&operation.right)) {
                    (Some(left), Some(right)) => {
                        calculated(left, operation.op, right) == Some(None)
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if too_large {
            self.behaviour(
                BIG_INTEGERS,
                "whole numbers over 64 bits",
                expression.range(),
            );
        }
    }

    fn branches(&mut self, branch: &'a StmtIf) {
        // What the conditions so far say about the remaining branches.
        let mut before = self.conditional(&branch.test, &branch.body);
        for clause in &branch.elif_else_clauses {
            match (&clause.test, before) {
                (test, Condition::Always) => self.guarded(|checker| {
                    if let Some(test) = test {
                        checker.visit_expr(test);
                    }
                    checker.visit_body(&clause.body);
                }),
                (Some(test), _) => match self.conditional(test, &clause.body) {
                    Condition::Open | Condition::Never => {}
                    decided => before = decided,
                },
                (None, Condition::Feature) => {
                    self.guarded(|checker| checker.visit_body(&clause.body));
                }
                (None, _) => self.visit_body(&clause.body),
            }
        }
    }

    fn conditional(&mut self, test: &'a Expr, body: &'a [Stmt]) -> Condition {
        self.visit_expr(test);
        let condition = conditions::evaluate(test, &self.names, self.scope);
        match condition {
            // These imports and names are for type checkers.
            Condition::Never if self.is_type_checking(test) => {}
            Condition::Never | Condition::Feature => {
                self.guarded(|checker| checker.visit_body(body));
            }
            Condition::Always | Condition::Open => self.visit_body(body),
        }
        condition
    }

    /// `if TYPE_CHECKING:` never runs.
    fn is_type_checking(&self, test: &Expr) -> bool {
        self.names.resolve(test, self.scope) == Value::Named("typing.TYPE_CHECKING".to_owned())
    }

    /// Report base classes and a metaclass that Kipferl refuses.
    fn class_header(&mut self, class: &'a StmtClassDef, arguments: &'a Arguments) {
        let name = "syntax.ClassDef.several-bases";
        let range = class.name.range;
        match self.classes.bases(class, &self.names, self.scope) {
            Bases::Supported => self.closed_bases(arguments),
            Bases::Several(first, second) => self.report(
                range,
                Verdict::Unsupported,
                Kind::Syntax,
                name,
                format!("Kipferl does not support classes with several bases yet, here {first} and {second}."),
            ),
            Bases::Unclear(first, second) => self.report(
                range,
                Verdict::Unknown,
                Kind::Syntax,
                name,
                format!("Kipferl supports the bases {first} and {second} only if {first} derives from {second}, which this file does not show."),
            ),
        }
        if let Some(metaclass) = arguments.find_keyword("metaclass")
            && self.names.resolve(&metaclass.value, self.scope)
                != Value::Named("builtins.type".to_owned())
        {
            self.report(
                metaclass.range,
                Verdict::Unsupported,
                Kind::Syntax,
                "syntax.ClassDef.metaclass",
                "Kipferl does not support metaclasses yet.".to_owned(),
            );
        }
    }

    /// Report built-in classes that only Python can extend.
    fn closed_bases(&mut self, arguments: &'a Arguments) {
        for base in &arguments.args {
            if let Value::Named(base_name) = self
                .names
                .resolve(classes::without_parameters(base), self.scope)
                && classes::is_sealed(&base_name)
            {
                self.report(
                    base.range(),
                    Verdict::Unsupported,
                    Kind::Syntax,
                    "syntax.ClassDef.builtin-base",
                    format!(
                        "Kipferl does not support classes that extend {} yet.",
                        describe(&base_name, "")
                    ),
                );
            }
        }
    }

    /// Report what a class asks for and Kipferl ignores.
    fn ignored_in_class(&mut self, class: &'a StmtClassDef) {
        for found in ignored::in_class(class, &self.classes, &self.names, self.scope) {
            self.report(
                found.range,
                found.verdict,
                Kind::Syntax,
                found.name,
                found.reason,
            );
        }
    }

    fn statement_header(&mut self, statement: &'a Stmt) -> bool {
        let range = statement.range();
        let (node, range) = match statement {
            Stmt::FunctionDef(function) => (
                if function.is_async {
                    "AsyncFunctionDef"
                } else {
                    "FunctionDef"
                },
                // The statement starts at its first decorator, which is not
                // what the finding is about.
                if function.decorator_list.is_empty() {
                    TextRange::new(range.start(), function.name.end())
                } else {
                    function.name.range
                },
            ),
            Stmt::ClassDef(class) => ("ClassDef", class.name.range),
            Stmt::For(statement) if statement.is_async => ("AsyncFor", range),
            Stmt::With(statement) if statement.is_async => ("AsyncWith", range),
            Stmt::Try(statement) if statement.is_star => ("TryStar", range),
            Stmt::Return(_) => ("Return", range),
            Stmt::Delete(_) => ("Delete", range),
            Stmt::TypeAlias(_) => ("TypeAlias", range),
            Stmt::Assign(_) => ("Assign", range),
            Stmt::AugAssign(_) => ("AugAssign", range),
            Stmt::AnnAssign(_) => ("AnnAssign", range),
            Stmt::For(_) => ("For", range),
            Stmt::While(_) => ("While", range),
            Stmt::If(_) => ("If", range),
            Stmt::With(_) => ("With", range),
            Stmt::Match(_) => ("Match", range),
            Stmt::Raise(_) => ("Raise", range),
            Stmt::Try(_) => ("Try", range),
            Stmt::Assert(_) => ("Assert", range),
            Stmt::Import(_) => ("Import", range),
            Stmt::ImportFrom(_) => ("ImportFrom", range),
            Stmt::Global(_) => ("Global", range),
            Stmt::Nonlocal(_) => ("Nonlocal", range),
            Stmt::Expr(_) => ("Expr", range),
            Stmt::Pass(_) => ("Pass", range),
            Stmt::Break(_) => ("Break", range),
            Stmt::Continue(_) => ("Continue", range),
            Stmt::IpyEscapeCommand(_) => return true,
        };
        if self.unsupported_async > 0 && node.starts_with("Async") {
            return true;
        }
        self.syntax(node, range)
    }
}

impl<'a> Visitor<'a> for Checker<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        let supported = self.statement_header(statement);
        match statement {
            Stmt::Import(import) => {
                self.import(statement, |checker| {
                    for alias in &import.names {
                        checker.module(alias.name.as_str(), alias.name.range);
                    }
                });
            }
            Stmt::ImportFrom(import) => {
                self.import(statement, |checker| checker.import_from(import));
            }
            Stmt::FunctionDef(function) => {
                for decorator in &function.decorator_list {
                    self.visit_decorator(decorator);
                }
                if let Some(parameters) = &function.type_params {
                    self.visit_type_params(parameters);
                }
                self.visit_parameters(&function.parameters);
                if let Some(returns) = &function.returns {
                    self.visit_annotation(returns);
                }
                let around = std::mem::replace(&mut self.in_function, true);
                let outer = std::mem::replace(&mut self.scope, self.names.scope_of(function.range));
                let nested = usize::from(function.is_async && !supported);
                self.unsupported_async = self.unsupported_async.saturating_add(nested);
                self.visit_body(&function.body);
                self.unsupported_async = self.unsupported_async.saturating_sub(nested);
                self.scope = outer;
                self.in_function = around;
            }
            Stmt::ClassDef(class) => {
                for decorator in &class.decorator_list {
                    self.visit_decorator(decorator);
                }
                if let Some(parameters) = &class.type_params {
                    self.visit_type_params(parameters);
                }
                if let Some(arguments) = &class.arguments {
                    for base in &arguments.args {
                        self.identity(base);
                    }
                    self.visit_arguments(arguments);
                    self.class_header(class, arguments);
                }
                self.ignored_in_class(class);
                let around = std::mem::replace(&mut self.in_function, false);
                let outer = std::mem::replace(&mut self.scope, self.names.scope_of(class.range));
                self.visit_body(&class.body);
                self.scope = outer;
                self.in_function = around;
            }
            Stmt::AnnAssign(assignment) => {
                if let Some(value) = &assignment.value {
                    self.visit_expr(value);
                }
                // Python never looks at the annotation of a local variable.
                if !self.in_function {
                    self.visit_annotation(&assignment.annotation);
                }
                self.visit_expr(&assignment.target);
            }
            Stmt::If(branch) => self.branches(branch),
            Stmt::Try(attempt) => {
                if needs::handles_absence(&attempt.handlers, &self.names, self.scope, true) {
                    self.guarded(|checker| checker.visit_body(&attempt.body));
                } else {
                    self.visit_body(&attempt.body);
                }
                for handler in &attempt.handlers {
                    self.visit_except_handler(handler);
                }
                self.visit_body(&attempt.orelse);
                self.visit_body(&attempt.finalbody);
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }

    /// Annotations run when the function or class is defined.
    fn visit_annotation(&mut self, annotation: &'a Expr) {
        if !self.keeps_annotations {
            self.visit_expr(annotation);
        }
    }

    fn visit_expr(&mut self, expression: &'a Expr) {
        let range = expression.range();
        let node = match expression {
            Expr::BoolOp(_) => "BoolOp",
            Expr::Named(_) => "NamedExpr",
            Expr::BinOp(operation) if operation.op == Operator::MatMult => "MatMult",
            Expr::BinOp(_) => "BinOp",
            Expr::UnaryOp(_) => "UnaryOp",
            Expr::Lambda(_) => "Lambda",
            Expr::If(_) => "IfExp",
            Expr::Dict(_) => "Dict",
            Expr::Set(_) => "Set",
            Expr::ListComp(_) => "ListComp",
            Expr::SetComp(_) => "SetComp",
            Expr::DictComp(_) => "DictComp",
            Expr::Generator(_) => "GeneratorExp",
            Expr::Await(_) if self.unsupported_async == 0 => "Await",
            Expr::Yield(_) => "Yield",
            Expr::YieldFrom(_) => "YieldFrom",
            Expr::Compare(_) => "Compare",
            Expr::Call(_) => "Call",
            Expr::FString(_) => "JoinedStr",
            Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_) => "Constant",
            Expr::Attribute(_) => "Attribute",
            Expr::Subscript(_) => "Subscript",
            Expr::Starred(_) => "Starred",
            Expr::List(_) => "List",
            Expr::Tuple(_) => "Tuple",
            Expr::Slice(_) => "Slice",
            _ => "",
        };
        if !node.is_empty() {
            self.syntax(node, range);
        }
        self.number(expression);
        match expression {
            Expr::Name(name) if matches!(name.ctx, ExprContext::Load) => {
                // Imported names were checked where they were imported.
                if let Value::Named(full) = self.names.resolve(expression, self.scope)
                    && full == format!("builtins.{}", name.id)
                {
                    self.known(&full, Kind::Name, range);
                }
            }
            Expr::Attribute(attribute) => {
                self.attribute(attribute);
                self.visit_expr(&attribute.value);
            }
            Expr::Call(call) => {
                self.call(call);
                visitor::walk_expr(self, expression);
            }
            // The smallest number has no positive counterpart.
            Expr::UnaryOp(minus) if minus.op == UnaryOp::USub && is_two_to_63(&minus.operand) => {}
            Expr::Lambda(lambda) => {
                if let Some(parameters) = &lambda.parameters {
                    self.visit_parameters(parameters);
                }
                let outer = std::mem::replace(&mut self.scope, self.names.scope_of(lambda.range));
                self.visit_expr(&lambda.body);
                self.scope = outer;
            }
            _ => visitor::walk_expr(self, expression),
        }
    }

    fn visit_comprehension(&mut self, comprehension: &'a Comprehension) {
        if comprehension.is_async && self.unsupported_async == 0 {
            self.syntax("AsyncFor", comprehension.range);
        }
        visitor::walk_comprehension(self, comprehension);
    }

    fn visit_interpolated_string_element(&mut self, element: &'a InterpolatedStringElement) {
        if let InterpolatedStringElement::Interpolation(field) = element {
            self.syntax("FormattedValue", field.range);
            if field.debug_text.is_some() {
                self.behaviour(DEBUG_SPECIFIER, "f\"{name=}\"", field.range);
            }
        }
        visitor::walk_interpolated_string_element(self, element);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let node = match pattern {
            Pattern::MatchValue(_) => "MatchValue",
            Pattern::MatchSingleton(_) => "MatchSingleton",
            Pattern::MatchSequence(_) => "MatchSequence",
            Pattern::MatchMapping(_) => "MatchMapping",
            Pattern::MatchClass(_) => "MatchClass",
            Pattern::MatchStar(_) => "MatchStar",
            Pattern::MatchAs(_) => "MatchAs",
            Pattern::MatchOr(_) => "MatchOr",
        };
        self.syntax(node, pattern.range());
        if let Pattern::MatchClass(class) = pattern {
            self.identity(&class.cls);
        }
        if let Pattern::MatchMapping(mapping) = pattern
            && (mapping.rest.is_some() || mapping.patterns.iter().any(captures))
        {
            self.behaviour(
                MAPPING_CAPTURES,
                "names in a mapping pattern",
                pattern.range(),
            );
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_type_param(&mut self, parameter: &'a TypeParam) {
        let node = match parameter {
            TypeParam::TypeVar(_) => "TypeVar",
            TypeParam::TypeVarTuple(_) => "TypeVarTuple",
            TypeParam::ParamSpec(_) => "ParamSpec",
        };
        self.syntax(node, parameter.range());
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        self.syntax("ExceptHandler", handler.range());
        let ExceptHandler::ExceptHandler(caught) = handler;
        if let Some(classes) = &caught.type_ {
            self.identity(classes);
        }
        visitor::walk_except_handler(self, handler);
    }
}

/// Whether a file contains `from __future__ import annotations`. It must come
/// before all other statements, so it never hides in a block.
fn keeps_annotations(body: &[Stmt]) -> bool {
    body.iter().any(|statement| {
        matches!(statement, Stmt::ImportFrom(import)
            if import.module.as_deref() == Some("__future__")
                && import.names.iter().any(|alias| alias.name.as_str() == "annotations"))
    })
}

/// Differences that show only in a run and that the source gives away.
const BIG_INTEGERS: &str = "builtins.int.keeps-values-over-64-bits";
const DEBUG_SPECIFIER: &str = "syntax.FormattedValue.equals-sign-shows-expression";
const MAPPING_CAPTURES: &str = "syntax.MatchMapping.captures-values";

/// Behaviours that are reported where they occur, so not for every use of the
/// name they belong to.
pub fn is_located(behaviour: &str) -> bool {
    matches!(behaviour, BIG_INTEGERS | DEBUG_SPECIFIER | MAPPING_CAPTURES)
}

/// Whether this is `digest()` or `hexdigest()` as a whole. The shortest one in
/// `hashlib` has 128 bits. A slice of it may fit into 64.
fn is_whole_digest(expression: &Expr) -> bool {
    matches!(expression, Expr::Call(call)
        if call.arguments.is_empty()
            && matches!(&*call.func, Expr::Attribute(method)
                if matches!(method.attr.as_str(), "digest" | "hexdigest")))
}

/// The value of a whole number that the source spells out.
fn constant(expression: &Expr) -> Option<i64> {
    match expression {
        Expr::NumberLiteral(literal) => match &literal.value {
            Number::Int(value) => value.as_i64(),
            _ => None,
        },
        Expr::UnaryOp(operation) => match operation.op {
            UnaryOp::USub if is_two_to_63(&operation.operand) => Some(i64::MIN),
            UnaryOp::USub => constant(&operation.operand)?.checked_neg(),
            UnaryOp::UAdd => constant(&operation.operand),
            UnaryOp::Invert => constant(&operation.operand).map(|value| !value),
            UnaryOp::Not => None,
        },
        Expr::BinOp(operation) => calculated(
            constant(&operation.left)?,
            operation.op,
            constant(&operation.right)?,
        )?,
        _ => None,
    }
}

fn is_two_to_63(expression: &Expr) -> bool {
    matches!(expression, Expr::NumberLiteral(literal)
        if matches!(&literal.value, Number::Int(value) if value.as_u64() == Some(1 << 63)))
}

/// The result of an operation, `Some(None)` when it needs more than 64 bits.
#[expect(
    clippy::option_option,
    reason = "An operation without a whole result and one that is too large mean different things"
)]
fn calculated(left: i64, operator: Operator, right: i64) -> Option<Option<i64>> {
    Some(match operator {
        Operator::Add => left.checked_add(right),
        Operator::Sub => left.checked_sub(right),
        Operator::Mult => left.checked_mul(right),
        // Every larger exponent gives the same answer for these three.
        Operator::Pow if right >= 0 && (-1..=1).contains(&left) => {
            left.checked_pow(if right == 0 {
                0
            } else if right % 2 == 0 {
                2
            } else {
                1
            })
        }
        Operator::Pow if right >= 0 => u32::try_from(right)
            .ok()
            .and_then(|right| left.checked_pow(right)),
        Operator::LShift if right >= 0 && left == 0 => Some(0),
        // More than 63 places never fit, and the wide type holds the others.
        Operator::LShift if right >= 0 => u32::try_from(right.min(64))
            .ok()
            .and_then(|places| i128::from(left).checked_mul(2_i128.checked_pow(places)?))
            .and_then(|value| i64::try_from(value).ok()),
        _ => return None,
    })
}

/// Whether a pattern gives a value a name.
fn captures(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::MatchAs(pattern) => pattern.name.is_some(),
        Pattern::MatchStar(pattern) => pattern.name.is_some(),
        Pattern::MatchMapping(pattern) => pattern.patterns.iter().any(captures),
        Pattern::MatchSequence(pattern) => pattern.patterns.iter().any(captures),
        Pattern::MatchOr(pattern) => pattern.patterns.iter().any(captures),
        _ => false,
    }
}

/// Some messages of the parser start with a small letter, and none has a stop.
fn sentence(message: &str) -> String {
    let mut characters = message.trim_end_matches('.').chars();
    let first = characters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(characters).chain(['.']).collect()
}

/// How a person would say the name.
fn describe(name: &str, kind: &str) -> String {
    match kind {
        "module" => format!("the module {name}"),
        _ => name.trim_start_matches("builtins.").to_owned(),
    }
}

/// Syntax that is one feature as a whole. A class or an f-string is not: a gap
/// there concerns one of its parts.
fn describe_syntax(node: &str) -> Option<&'static str> {
    Some(match node {
        "AsyncFor" => "async for",
        "AsyncFunctionDef" => "async def",
        "AsyncWith" => "async with",
        "Await" => "await",
        "MatMult" => "the @ operator",
        "Match" => "match",
        "NamedExpr" => "the := operator",
        "Nonlocal" => "nonlocal",
        "ParamSpec" | "TypeVar" | "TypeVarTuple" => "type parameters",
        "TryStar" => "except*",
        "TypeAlias" => "the type statement",
        "YieldFrom" => "yield from",
        _ => return None,
    })
}
