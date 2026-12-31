//! Walks one parsed file and compares what it uses with what Kipferl supports.
use std::collections::{BTreeMap, BTreeSet, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Alias, Arguments, Comprehension, ConversionFlag, ExceptHandler, Expr, ExprBinOp, ExprCall,
    ExprContext, InterpolatedStringElement, Mod, Number, Operator, Pattern, PythonVersion, Stmt,
    StmtClassDef, StmtFunctionDef, StmtIf, StmtImportFrom, StmtTry, TypeParam, UnaryOp,
};
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};
use ruff_text_size::{Ranged, TextRange};
use serde::Serialize;

use super::advice;
use super::classes::{self, Bases, Classes};
use super::conditions::{self, Condition};
use super::evidence::{self, Met, Site};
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

/// A difference that the source neither proves nor rules out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// Few programs meet it, so the report counts it.
    Rare,
    /// An ordinary program can meet it, so the report asks about it.
    Common,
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
    /// Set while the source does not show whether that happens.
    pub doubt: Option<Doubt>,
    /// The case or cause behind a difference with a condition.
    pub key: Option<String>,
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
                doubt: None,
                key: None,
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
        attempts: 0,
        unsupported_async: 0,
        body: Body::Module,
        keeps_annotations: keeps_annotations(&module.body),
        uses: BTreeMap::new(),
        settled: HashSet::new(),
        open: BTreeSet::new(),
        doubtful: BTreeSet::new(),
        imported: HashSet::new(),
        importing: false,
        annotations: 0,
        loops: 0,
        shows_toml_errors: false,
    };
    checker.shows_toml_errors = checker.shows_toml_errors(&module.body);
    checker.visit_body(&module.body);
    let mut result = checker.settle();
    result
        .findings
        .sort_by_key(|finding| (finding.range.start(), finding.verdict, finding.name.clone()));
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Module,
    Function,
    Class,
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
    /// How many of them are `try` statements.
    attempts: usize,
    /// How many surrounding functions are already reported as `async def`.
    unsupported_async: usize,
    /// What the current statements belong to.
    body: Body,
    /// Whether annotations stay text because of `from __future__ import annotations`.
    keeps_annotations: bool,
    /// How often the file uses a name that has differences with a condition.
    uses: BTreeMap<String, usize>,
    /// Uses for which the source answers the question of the condition, as the
    /// name, the key of the difference and the place.
    settled: HashSet<(String, String, TextRange)>,
    /// Names and keys with a call that leaves the question open.
    open: BTreeSet<(String, String)>,
    /// The ones among them that an ordinary program can meet.
    doubtful: BTreeSet<(String, String)>,
    /// Where names were imported. Their uses are elsewhere in the file.
    imported: HashSet<TextRange>,
    importing: bool,
    /// How many annotations surround the current expression.
    annotations: usize,
    /// How many loops surround it in its function.
    loops: usize,
    /// Whether the file shows the text of an error of `tomllib`.
    shows_toml_errors: bool,
}

/// Whether the code reads `.name` or `.value` of an object with this name.
struct NamedReads<'n>(&'n str, bool);

impl<'a> Visitor<'a> for NamedReads<'_> {
    fn visit_expr(&mut self, expression: &'a Expr) {
        self.1 |= matches!(expression, Expr::Attribute(attribute)
            if matches!(attribute.attr.as_str(), "name" | "value")
                && matches!(&*attribute.value, Expr::Name(name) if name.id == self.0));
        visitor::walk_expr(self, expression);
    }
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
            doubt: None,
            key: None,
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
        if self.importing {
            self.imported.insert(range);
        }
        for difference in differences {
            self.difference(range, kind, name, what, difference);
        }
    }

    fn difference(
        &mut self,
        range: TextRange,
        kind: Kind,
        name: &str,
        what: &str,
        difference: &Difference,
    ) {
        self.result.findings.push(Finding {
            range,
            verdict: Verdict::Different,
            kind,
            name: name.to_owned(),
            reason: format!("{what} differs from Python: {}.", difference.about),
            suggestion: None,
            condition: difference.when.clone(),
            doubt: difference.when.as_ref().map(|_| {
                if difference.is_common {
                    Doubt::Common
                } else {
                    Doubt::Rare
                }
            }),
            key: difference.when.as_ref().map(|_| difference.key.clone()),
            about: Some(difference.about.clone()),
            // No error leads to the handler, or not the one that CPython has.
            guarded: self.guards > self.attempts,
            from_example: false,
        });
    }

    /// Report a difference that the source proves.
    fn proven(&mut self, range: TextRange, name: &str, difference: &Difference, is_sure: bool) {
        let what = self
            .support
            .get(name)
            .map_or_else(|| name.to_owned(), |entry| describe(name, &entry.kind));
        self.difference(range, Kind::Name, name, &what, difference);
        let Some(finding) = self.result.findings.last_mut() else {
            return;
        };
        finding.doubt = None;
        finding.key = None;
        if is_sure && difference.fails {
            finding.verdict = Verdict::Unsupported;
            finding.kind = Kind::Argument;
            finding.reason = format!(
                "Kipferl does not support this use of {what} yet: {}.",
                difference.about
            );
            finding.condition = None;
            finding.about = None;
            finding.guarded = self.guards > 0;
        }
    }

    /// Remember that the source answers the question for one use of a name.
    fn settled(&mut self, name: &str, key: &str, range: TextRange) {
        self.settled
            .insert((name.to_owned(), key.to_owned(), range));
    }

    /// Differences of a name that depend on something else.
    fn depending(&self, name: &str) -> impl Iterator<Item = &'a Difference> + use<'a> {
        let entry = self.support.get(name);
        entry
            .into_iter()
            .flat_map(|entry| &entry.reasons)
            .filter(|difference| difference.when.is_some())
    }

    /// Count a use of a name, wherever it was imported.
    fn count(&mut self, expression: &'a Expr) {
        let Value::Named(name) = self.names.resolve(expression, self.scope) else {
            return;
        };
        if self.depending(&name).next().is_none() {
            return;
        }
        if self.annotations > 0 {
            for difference in self.depending(&name) {
                self.settled(&name, &difference.key, place(expression));
            }
        }
        let count = self.uses.entry(name).or_default();
        *count = count.saturating_add(1);
    }

    /// Ask each difference with a condition whether this call meets it.
    fn evidence(&mut self, call: &'a ExprCall, name: &str) {
        let is_library = |module: &str| {
            self.support.is(module, "module")
                && !matches!((self.origin)(module), Origin::Local | Origin::Unpacked)
        };
        let is_unbound = self.is_unbound(call, name);
        let answers: Vec<_> = self
            .depending(name)
            .map(|difference| {
                let site = Site {
                    call,
                    names: &self.names,
                    scope: self.scope,
                    is_unbound,
                    in_class_body: self.body == Body::Class,
                    shows_toml_errors: self.shows_toml_errors,
                    is_library: &is_library,
                };
                let met = evidence::of_call(&difference.key, name, &difference.words, site);
                (difference, met)
            })
            .collect();
        for (difference, met) in answers {
            match met {
                Met::Open | Met::Doubtful => {
                    if met == Met::Doubtful {
                        self.ask(name, &difference.key);
                    } else {
                        self.open.insert((name.to_owned(), difference.key.clone()));
                    }
                    continue;
                }
                Met::No => {}
                Met::Yes if difference.key == evidence::WHOLE_NUMBERS => {
                    self.large_number(call, name);
                }
                Met::Yes => self.proven(call.range(), name, difference, true),
            }
            self.settled(name, &difference.key, place(&call.func));
        }
        self.shown(call, name);
        if name == "builtins.type" {
            self.type_of_view(call);
        }
    }

    /// Whether a method gets its object as the first argument, or may do so.
    fn is_unbound(&self, call: &ExprCall, name: &str) -> bool {
        let is_method = name.rsplit_once('.').is_some_and(|(owner, _)| {
            self.support.is(owner, "class") && !self.support.is(name, "class-method")
        });
        let is_bound = matches!(&*call.func, Expr::Attribute(method)
        if match self.names.resolve(&method.value, self.scope) {
            Value::Instance(_) => true,
            Value::Named(object) => self.names.object(&object).is_some(),
            Value::Unknown => false,
        });
        is_method && !is_bound
    }

    /// Ask about `type(vars(object))`, which is not `dict`.
    fn type_of_view(&mut self, call: &'a ExprCall) {
        let Some(Expr::Call(inner)) = call.arguments.args.first() else {
            return;
        };
        let Value::Named(name) = self.names.resolve(&inner.func, self.scope) else {
            return;
        };
        for difference in self.depending(&name) {
            if evidence::DICTIONARY_VIEWS.contains(&difference.key.as_str()) {
                self.ask(&name, &difference.key);
            }
        }
    }

    /// Name the question about a difference in the short report.
    fn ask(&mut self, name: &str, key: &str) {
        let question = (name.to_owned(), key.to_owned());
        self.open.insert(question.clone());
        self.doubtful.insert(question);
    }

    /// Look at the compression of an archive, whose modules Kipferl may lack.
    fn compressed(&mut self, call: &'a ExprCall) {
        let missing = |module: &str| {
            self.support
                .get(module)
                .is_some_and(|entry| entry.status == Status::Missing)
        };
        let is_open = call.arguments.args.iter().any(Expr::is_starred_expr)
            || call.arguments.keywords.iter().any(|one| one.arg.is_none());
        let mode = call.arguments.find_argument_value("mode", 1);
        let mode = match mode.map(|mode| evidence::constant(mode, &self.names, self.scope)) {
            _ if is_open => None,
            None => Some("r".to_owned()),
            Some(Some(evidence::Constant::Text(mode))) => Some(mode),
            Some(_) => None,
        };
        let compression = mode
            .as_deref()
            .and_then(|mode| mode.split_once([':', '|']))
            .map(|(_, compression)| compression);
        let module = match compression {
            Some("bz2") => "bz2",
            Some("xz") => "lzma",
            _ => {
                // Only the archive says how it is compressed, not its name.
                let reads_any = mode
                    .as_deref()
                    .is_none_or(|mode| matches!(mode, "r" | "r:*" | "r|*"));
                if reads_any && (missing("bz2") || missing("lzma")) {
                    let difference = Difference {
                        about: "Kipferl has no module for bzip2 and xz".to_owned(),
                        when: Some("the archive is compressed with bzip2 or xz".to_owned()),
                        words: Vec::new(),
                        key: String::new(),
                        is_common: true,
                        fails: true,
                    };
                    let name = "tarfile.open";
                    self.difference(call.range(), Kind::Name, name, name, &difference);
                    if let Some(finding) = self.result.findings.last_mut() {
                        finding.key = None;
                    }
                }
                return;
            }
        };
        if missing(module) {
            self.known(module, Kind::Module, call.range());
        }
    }

    /// Report a call whose result is a number beyond 64 bits.
    fn large_number(&mut self, call: &'a ExprCall, name: &str) {
        let is_digest = matches!(call.arguments.args.first(), Some(argument)
            if matches!(name, "builtins.int" | "builtins.int.from_bytes")
                && evidence::constant(argument, &self.names, self.scope).is_none());
        if is_digest {
            self.long_digest(call.range());
        } else {
            self.behaviour(BIG_INTEGERS, "whole numbers over 64 bits", call.range());
        }
    }

    /// Look at values whose text the program shows, as in `print(re.I)`. Other
    /// functions of the same module only pass a flag on.
    fn shown(&mut self, call: &'a ExprCall, name: &str) {
        let is_shown = matches!(
            name,
            "builtins.print" | "builtins.repr" | "builtins.str" | "builtins.ascii"
        );
        let takes_flags = ["re.", "signal.", "os.kill", "subprocess.Popen."]
            .iter()
            .any(|start| name.starts_with(start));
        if !is_shown && !takes_flags {
            return;
        }
        let keywords = call.arguments.keywords.iter().map(|keyword| &keyword.value);
        for value in call.arguments.args.iter().chain(keywords) {
            // `str()` of a signal is its number in `CPython` too.
            let shows_signals = matches!(name, "builtins.repr" | "builtins.ascii");
            self.value(value, &|constant| {
                is_shown && (shows_signals || !constant.starts_with("signal."))
            });
        }
    }

    /// Settle the flags and types in a value. `is_shown` says whether their text
    /// matters here.
    fn value(&mut self, value: &'a Expr, is_shown: &dyn Fn(&str) -> bool) {
        match value {
            Expr::BinOp(either) if either.op == Operator::BitOr => {
                self.value(&either.left, is_shown);
                self.value(&either.right, is_shown);
                return;
            }
            Expr::Subscript(alias) => {
                self.value(&alias.value, is_shown);
                return;
            }
            // A list shows its elements as `repr()` does.
            Expr::List(list) => {
                for element in &list.elts {
                    self.value(element, &|_| is_shown("re."));
                }
                return;
            }
            Expr::Tuple(tuple) => {
                for element in &tuple.elts {
                    self.value(element, &|_| is_shown("re."));
                }
                return;
            }
            Expr::Name(_) | Expr::Attribute(_) => {}
            _ => return,
        }
        let Value::Named(name) = self.names.resolve(value, self.scope) else {
            return;
        };
        let differences: Vec<_> = self
            .depending(&name)
            .filter(|difference| evidence::shows_in_text(&difference.key))
            .collect();
        if is_shown(&name)
            && let Some(difference) = differences.first()
        {
            self.proven(value.range(), &name, difference, true);
        } else if differences
            .iter()
            .any(|difference| !evidence::is_flag(&difference.key))
        {
            return;
        }
        for difference in differences {
            self.settled(&name, &difference.key, place(value));
        }
    }

    /// Report `re.I.name`, which fails because `re.I` is a plain number.
    fn enum_member(&mut self, constant: &str, attribute: &'a ruff_python_ast::ExprAttribute) {
        let member = attribute.attr.as_str();
        let flags: Vec<_> = self
            .depending(constant)
            .filter(|difference| evidence::is_flag(&difference.key))
            .collect();
        // Everything else may be an attribute of the number as well.
        if flags.is_empty() || !matches!(member, "name" | "value") {
            return;
        }
        self.report(
            attribute.attr.range,
            Verdict::Unsupported,
            Kind::Name,
            &format!("{constant}.{member}"),
            format!("{constant} is a plain number in Kipferl, so it has no attribute {member}."),
        );
        for difference in flags {
            self.settled(constant, &difference.key, place(&attribute.value));
        }
    }

    /// Ask about `for number in (signal.SIGINT, signal.SIGTERM): print(number.name)`.
    fn flags_in_turn(&mut self, statement: &'a Stmt) {
        let Stmt::For(each) = statement else {
            return;
        };
        let (Expr::Name(target), Expr::Tuple(_) | Expr::List(_)) = (&*each.target, &*each.iter)
        else {
            return;
        };
        let mut reads = NamedReads(target.id.as_str(), false);
        reads.visit_body(&each.body);
        if !reads.1 {
            return;
        }
        let elements = match &*each.iter {
            Expr::Tuple(tuple) => tuple.elts.as_slice(),
            Expr::List(list) => list.elts.as_slice(),
            _ => &[],
        };
        for element in elements {
            let Value::Named(name) = self.names.resolve(element, self.scope) else {
                continue;
            };
            for difference in self.depending(&name) {
                if evidence::is_flag(&difference.key) {
                    self.ask(&name, &difference.key);
                }
            }
        }
    }

    /// Classes in `isinstance`, in comparisons and in annotations are not called.
    fn only_named(&mut self, expression: &'a Expr) {
        if let Expr::Tuple(classes) = expression {
            for class in &classes.elts {
                self.only_named(class);
            }
        } else if let Value::Named(name) = self.names.resolve(expression, self.scope) {
            let keys = self
                .depending(&name)
                .filter(|difference| evidence::needs_a_call(&difference.key));
            for difference in keys {
                self.settled(&name, &difference.key, place(expression));
            }
        }
    }

    /// Report what a statement does to `sys.modules` or to a built-in class.
    fn replaced(&mut self, target: &'a Expr, is_removed: bool) {
        match target {
            Expr::Subscript(entry) => self.replaced_module(&entry.value, target, is_removed),
            Expr::Attribute(attribute) => {
                let Value::Named(class) = self.names.resolve(&attribute.value, self.scope) else {
                    return;
                };
                let is_builtin = class.starts_with("builtins.") && self.support.is(&class, "class");
                let difference = self
                    .support
                    .get("builtins.int")
                    .into_iter()
                    .flat_map(|entry| &entry.reasons)
                    .find(|known| known.key == evidence::BUILTIN_ATTRIBUTES);
                if is_builtin && let Some(difference) = difference {
                    self.proven(target.range(), &class, difference, true);
                }
            }
            _ => {}
        }
    }

    fn replaced_module(&mut self, modules: &'a Expr, whole: &'a Expr, is_removed: bool) {
        let name = "sys.modules";
        if self.names.resolve(modules, self.scope) != Value::Named(name.to_owned()) {
            return;
        }
        let differences: Vec<_> = self
            .depending(name)
            .filter(|difference| {
                if is_removed {
                    evidence::is_removed_module(&difference.key)
                } else {
                    evidence::is_replaced_module(&difference.key)
                }
            })
            .collect();
        for difference in differences {
            if is_removed {
                // It may be a module of the program.
                self.difference(whole.range(), Kind::Name, name, name, difference);
                if let Some(finding) = self.result.findings.last_mut() {
                    finding.key = None;
                }
            } else {
                self.proven(whole.range(), name, difference, false);
            }
        }
    }

    /// `sys.modules.setdefault(name, fake)` and `patch.dict(sys.modules, fakes)`.
    fn changes_modules(&mut self, call: &'a ExprCall) {
        let Expr::Attribute(method) = &*call.func else {
            return;
        };
        let range = &*call.func;
        match method.attr.as_str() {
            "setdefault" | "update" => self.replaced_module(&method.value, range, false),
            "pop" | "clear" => self.replaced_module(&method.value, range, true),
            _ => {}
        }
        if method.attr.as_str() == "dict"
            && let Some(first) = call.arguments.args.first()
        {
            self.replaced_module(first, first, false);
        }
    }

    /// Whether a handler of this file uses the text of an error of `tomllib`.
    fn shows_toml_errors(&self, body: &'a [Stmt]) -> bool {
        struct Handlers<'a>(Vec<&'a StmtTry>);
        impl<'a> Visitor<'a> for Handlers<'a> {
            fn visit_stmt(&mut self, statement: &'a Stmt) {
                if let Stmt::Try(attempt) = statement {
                    self.0.push(attempt);
                }
                visitor::walk_stmt(self, statement);
            }
        }
        let mut found = Handlers(Vec::new());
        found.visit_body(body);
        let is_toml = |class: &Expr| {
            self.names.resolve(class, 0) == Value::Named("tomllib.TOMLDecodeError".to_owned())
        };
        found
            .0
            .iter()
            .flat_map(|attempt| {
                let loads = self.loads_toml(&attempt.body);
                attempt.handlers.iter().map(move |handler| (loads, handler))
            })
            .any(|(attempt_loads_toml, ExceptHandler::ExceptHandler(handler))| {
                let catches = match handler.type_.as_deref() {
                    Some(Expr::Tuple(classes)) => classes.elts.iter().any(is_toml),
                    Some(class) => is_toml(class),
                    None => false,
                };
                let is_shown = catches || attempt_loads_toml && matches!(
                    handler.type_.as_deref().map(|class| self.names.resolve(class, 0)),
                    Some(Value::Named(class))
                        if matches!(class.as_str(), "builtins.ValueError" | "builtins.Exception")
                );
                is_shown
                    && handler.name.as_ref().is_some_and(|name| {
                        handler.body.iter().any(|statement| mentions(statement, name.as_str()))
                    })
            })
    }

    fn loads_toml(&self, body: &[Stmt]) -> bool {
        struct Loads<'n, 'a>(&'n Names<'a>, bool);
        impl<'e> Visitor<'e> for Loads<'_, '_> {
            fn visit_expr(&mut self, expression: &'e Expr) {
                self.1 |= matches!(self.0.resolve(expression, 0), Value::Named(name)
                    if matches!(name.as_str(), "tomllib.load" | "tomllib.loads"));
                visitor::walk_expr(self, expression);
            }
        }
        let mut found = Loads(&self.names, false);
        found.visit_body(body);
        found.1
    }

    /// Ask about whole numbers that grow in a loop, as in `hash = hash * 31 + 7`.
    fn growing(&mut self, statement: &'a Stmt) {
        if self.loops == 0 {
            return;
        }
        let grows =
            |operator| matches!(operator, Operator::Mult | Operator::Pow | Operator::LShift);
        let is_whole = |name: &str| self.names.holds_whole_number(name, self.scope);
        let is_growing = match statement {
            Stmt::AugAssign(change) => {
                grows(change.op)
                    && matches!(&*change.target, Expr::Name(name) if is_whole(&name.id))
            }
            Stmt::Assign(assignment) => match assignment.targets.as_slice() {
                [Expr::Name(target)] => {
                    is_whole(&target.id)
                        && has_operation(&assignment.value, &|operation| {
                            grows(operation.op)
                                && [&operation.left, &operation.right]
                                    .iter()
                                    .any(|side| has_name(side, &[&target.id]))
                        })
                }
                // `a, b = b, a + b`
                [Expr::Tuple(targets)] => {
                    let names: Vec<_> = targets
                        .elts
                        .iter()
                        .filter_map(|target| Some(target.as_name_expr()?.id.as_str()))
                        .collect();
                    has_operation(&assignment.value, &|operation| {
                        operation.op == Operator::Add
                            && [&operation.left, &operation.right]
                                .iter()
                                .all(|side| side.is_name_expr() && has_name(side, &names))
                    })
                }
                _ => false,
            },
            _ => false,
        };
        let name = "builtins.int";
        let difference = self
            .depending(name)
            .find(|difference| difference.key == evidence::WHOLE_NUMBERS);
        if is_growing && let Some(difference) = difference {
            self.difference(statement.range(), Kind::Name, name, "int", difference);
        }
    }

    /// Drop each difference that no use in the file can meet, and mark the ones
    /// that a word in the file hints at.
    fn settle(self) -> Analysis {
        let Self {
            mut result,
            words,
            uses,
            settled,
            open,
            doubtful,
            imported,
            members,
            ..
        } = self;
        // Another file of the program may have what this one lacks.
        let is_alone = !result
            .imports
            .iter()
            .any(|module| module.starts_with('.') || (self.origin)(module) != Origin::Elsewhere);
        let mut counts = BTreeMap::new();
        for (name, key, _) in &settled {
            let count: &mut usize = counts.entry((name, key)).or_default();
            *count = count.saturating_add(1);
        }
        result.findings.retain_mut(|finding| {
            let Some(key) = finding.key.clone() else {
                return true;
            };
            let name = finding.name.clone();
            let is_settled = if imported.contains(&finding.range) {
                let all = uses.get(&name).copied().unwrap_or(0);
                // An imported name without a use may serve another file.
                all > 0 && counts.get(&(&name, &key)).copied().unwrap_or(0) >= all
            } else {
                settled.contains(&(name.clone(), key.clone(), finding.range))
            };
            if evidence::is_reported_elsewhere(&key) || is_settled {
                return false;
            }
            let hints = self
                .support
                .get(&name)
                .into_iter()
                .flat_map(|entry| entry.reasons.iter().chain(&entry.identity))
                .find(|known| known.key == key)
                .map_or(&[][..], |known| known.words.as_slice());
            let is_hinted = hints.iter().any(|word| words.contains(word.as_str()));
            let methods = evidence::needed_methods(&key);
            if is_alone && !methods.is_empty() && !methods.iter().any(|m| members.contains(*m)) {
                return false;
            }
            let question = (name, key.clone());
            // Only a program that reads these attributes meets it.
            if key == evidence::DATABASE_ERRORS && !is_hinted && !open.contains(&question) {
                return false;
            }
            if evidence::is_always_met(&key) || is_hinted && key == evidence::DATABASE_ERRORS {
                finding.doubt = None;
            } else if is_hinted || doubtful.contains(&question) {
                finding.doubt = Some(Doubt::Common);
            }
            true
        });
        result
    }

    /// Look at an import statement. Its place alone decides whether the program
    /// handles a missing module, because no `try` around a function helps.
    fn import(&mut self, statement: &Stmt, walk: impl FnOnce(&mut Self)) {
        let need = self.needs.get(&statement.start().to_usize());
        let is_optional = need.is_some_and(|need| need.is_optional());
        let outer = std::mem::replace(&mut self.guards, usize::from(is_optional));
        let attempts = std::mem::take(&mut self.attempts);
        self.importing = true;
        walk(self);
        self.importing = false;
        self.attempts = attempts;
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
            self.not_expected();
        }
    }

    /// No program expects this gap, so a `try` around it handles another error.
    fn not_expected(&mut self) {
        if let Some(finding) = self.result.findings.last_mut() {
            finding.guarded = self.guards > self.attempts;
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
        self.not_expected();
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
        self.evidence(call, &name);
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
            // The suite tries only one value of an option.
            let is_decided = self
                .depending(&name)
                .any(|known| known.words.iter().any(|word| word == argument.as_str()));
            if (rejected || unlisted) && !is_decided {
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
            || self.depending(name).any(|known| {
                known
                    .words
                    .iter()
                    .any(|word| evidence::position_of(name, word) == arguments.len().checked_sub(1))
            })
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
                    self.only_named(classes);
                }
            }
            "tarfile.open" | "tarfile.TarFile.open" => self.compressed(call),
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
            Value::Named(object) => {
                let Some(class) = self.names.object(&object) else {
                    self.enum_member(&object, attribute);
                    return;
                };
                class.to_owned()
            }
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
                let whole = |side: &Expr| evidence::whole(side, &self.names, self.scope);
                match (whole(&operation.left), whole(&operation.right)) {
                    (Some(left), Some(right)) => {
                        evidence::calculated(left, operation.op, right) == Some(None)
                    }
                    _ => false,
                }
            }
            Expr::Call(call) => self.is_too_large(call),
            Expr::UnaryOp(minus) if minus.op == UnaryOp::USub => {
                evidence::whole(&minus.operand, &self.names, self.scope) == Some(i64::MIN)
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

    /// Whether `pow(2, 64)`, `round(1e30)` or `math.floor(1e30)` gives a number
    /// beyond 64 bits.
    fn is_too_large(&self, call: &'a ExprCall) -> bool {
        let Value::Named(name) = self.names.resolve(&call.func, self.scope) else {
            return false;
        };
        if !call.arguments.keywords.is_empty() {
            return false;
        }
        let whole = |value: &Expr| evidence::whole(value, &self.names, self.scope);
        match (name.as_str(), &*call.arguments.args) {
            ("builtins.pow", [base, exponent]) => match (whole(base), whole(exponent)) {
                (Some(base), Some(exponent)) => {
                    evidence::calculated(base, Operator::Pow, exponent) == Some(None)
                }
                _ => false,
            },
            ("builtins.abs", [value]) => whole(value) == Some(i64::MIN),
            ("builtins.round" | "math.floor" | "math.ceil" | "math.trunc", [value]) => {
                evidence::constant(value, &self.names, self.scope)
                    .is_some_and(|value| value.is_beyond_64_bits())
            }
            _ => false,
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

    fn function(&mut self, function: &'a StmtFunctionDef, is_supported: bool) {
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
        let around = std::mem::replace(&mut self.body, Body::Function);
        let loops = std::mem::take(&mut self.loops);
        let outer = std::mem::replace(&mut self.scope, self.names.scope_of(function.range));
        let nested = usize::from(function.is_async && !is_supported);
        self.unsupported_async = self.unsupported_async.saturating_add(nested);
        self.visit_body(&function.body);
        self.unsupported_async = self.unsupported_async.saturating_sub(nested);
        self.scope = outer;
        self.body = around;
        self.loops = loops;
    }

    fn class(&mut self, class: &'a StmtClassDef) {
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
        let around = std::mem::replace(&mut self.body, Body::Class);
        let outer = std::mem::replace(&mut self.scope, self.names.scope_of(class.range));
        self.visit_body(&class.body);
        self.scope = outer;
        self.body = around;
    }
}

impl<'a> Visitor<'a> for Checker<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        let supported = self.statement_header(statement);
        self.growing(statement);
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
            Stmt::Assign(assignment) => {
                for target in &assignment.targets {
                    self.replaced(target, false);
                }
                visitor::walk_stmt(self, statement);
            }
            Stmt::For(_) | Stmt::While(_) => {
                self.flags_in_turn(statement);
                self.loops = self.loops.saturating_add(1);
                visitor::walk_stmt(self, statement);
                self.loops = self.loops.saturating_sub(1);
            }
            Stmt::Delete(deleted) => {
                for target in &deleted.targets {
                    self.replaced(target, true);
                }
                visitor::walk_stmt(self, statement);
            }
            Stmt::FunctionDef(function) => self.function(function, supported),
            Stmt::ClassDef(class) => self.class(class),
            Stmt::AnnAssign(assignment) => {
                if let Some(value) = &assignment.value {
                    self.visit_expr(value);
                }
                // Python never looks at the annotation of a local variable.
                if self.body != Body::Function {
                    self.visit_annotation(&assignment.annotation);
                }
                self.visit_expr(&assignment.target);
            }
            Stmt::If(branch) => self.branches(branch),
            Stmt::Try(attempt) => {
                if needs::handles_absence(&attempt.handlers, &self.names, self.scope, true) {
                    self.attempts = self.attempts.saturating_add(1);
                    self.guarded(|checker| checker.visit_body(&attempt.body));
                    self.attempts = self.attempts.saturating_sub(1);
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
            self.annotations = self.annotations.saturating_add(1);
            self.visit_expr(annotation);
            self.annotations = self.annotations.saturating_sub(1);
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
        if matches!(expression, Expr::Name(name) if matches!(name.ctx, ExprContext::Load))
            || matches!(expression, Expr::Attribute(attribute)
                if matches!(attribute.ctx, ExprContext::Load))
        {
            self.count(expression);
        }
        match expression {
            Expr::Compare(comparison) => {
                for side in &comparison.operands {
                    self.only_named(side);
                }
                visitor::walk_expr(self, expression);
            }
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
                // `int.from_bytes` does not call `int`.
                self.only_named(&attribute.value);
                self.visit_expr(&attribute.value);
            }
            Expr::Call(call) => {
                self.call(call);
                self.changes_modules(call);
                visitor::walk_expr(self, expression);
            }
            // The smallest number has no positive counterpart.
            Expr::UnaryOp(minus)
                if minus.op == UnaryOp::USub && evidence::is_two_to_63(&minus.operand) => {}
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
            let shows_signals =
                field.debug_text.is_some() || field.conversion == ConversionFlag::Repr;
            self.value(&field.expression, &|constant| {
                shows_signals || !constant.starts_with("signal.")
            });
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

/// Whether an expression has an operation of this kind inside.
fn has_operation(expression: &Expr, is_met: &dyn Fn(&ExprBinOp) -> bool) -> bool {
    struct Operations<'m>(&'m dyn Fn(&ExprBinOp) -> bool, bool);
    impl<'e> Visitor<'e> for Operations<'_> {
        fn visit_expr(&mut self, expression: &'e Expr) {
            self.1 |= matches!(expression, Expr::BinOp(operation) if (self.0)(operation));
            visitor::walk_expr(self, expression);
        }
    }
    let mut found = Operations(is_met, false);
    found.visit_expr(expression);
    found.1
}

/// Whether a statement uses a name.
fn mentions(statement: &Stmt, name: &str) -> bool {
    struct Uses<'n>(&'n str, bool);
    impl<'e> Visitor<'e> for Uses<'_> {
        fn visit_expr(&mut self, expression: &'e Expr) {
            self.1 |= has_name(expression, &[self.0]);
        }
    }
    let mut found = Uses(name, false);
    found.visit_stmt(statement);
    found.1
}

/// Whether an expression uses one of these names.
fn has_name(expression: &Expr, names: &[&str]) -> bool {
    struct Uses<'n>(&'n [&'n str], bool);
    impl<'e> Visitor<'e> for Uses<'_> {
        fn visit_expr(&mut self, expression: &'e Expr) {
            self.1 |= matches!(expression, Expr::Name(name) if self.0.contains(&name.id.as_str()));
            visitor::walk_expr(self, expression);
        }
    }
    let mut found = Uses(names, false);
    found.visit_expr(expression);
    found.1
}

/// Where a finding about a name points.
fn place(expression: &Expr) -> TextRange {
    match expression {
        Expr::Attribute(attribute) => attribute.attr.range,
        other => other.range(),
    }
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
