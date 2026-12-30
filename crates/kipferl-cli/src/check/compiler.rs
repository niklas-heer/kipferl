//! Asks Kipferl's own compiler which statements of a file it rejects.
//!
//! The compiler stops at its first error. To list all of them, every rejected
//! statement is replaced by one that compiles and the file is compiled again.
//! A replacement keeps the number of lines, so positions stay right.
use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Comprehension, Expr, Mod, PythonVersion, Stmt};
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::syntax_check;

/// Each error costs one run of the compiler.
const MAX_ERRORS: usize = 50;

/// The line and the message of an error.
pub type CompileError = (usize, String);

#[derive(Debug, PartialEq, Eq)]
pub struct Rejected {
    /// The first line of the statement.
    pub line: usize,
    /// The lines that belong to it and to no statement inside it.
    pub lines: BTreeSet<usize>,
    pub reason: String,
    /// Python refuses the statement as well.
    pub is_invalid: bool,
    /// The statement needs `async def` around it.
    pub is_async: bool,
}

/// Compile many files. Returns the rejected statements of each file by index.
pub fn check(sources: &[&str]) -> io::Result<Vec<(usize, Vec<Rejected>)>> {
    // One process compiles many files, so split a group only when it fails.
    let mut results = Vec::new();
    let indexes: Vec<usize> = (0..sources.len()).collect();
    let mut groups = vec![indexes.as_slice()];
    while let Some(group) = groups.pop() {
        let texts = group
            .iter()
            .filter_map(|index| sources.get(*index).copied());
        if compile(texts)?.is_none() {
            continue;
        }
        if let [index] = group {
            if let Some(source) = sources.get(*index) {
                results.push((*index, rejected(source, &|text| compile([text]))?));
            }
        } else {
            let (left, right) = group.split_at(group.len() / 2);
            groups.extend([right, left]);
        }
    }
    Ok(results)
}

/// The first error in these files.
fn compile<'a>(sources: impl IntoIterator<Item = &'a str>) -> io::Result<Option<CompileError>> {
    let sources = sources
        .into_iter()
        .map(|source| (Path::new("source.py"), source));
    // Python gives the same warnings, so they are no gap of Kipferl.
    let Err(error) = syntax_check::check_sources(sources) else {
        return Ok(None);
    };
    parse_error(&error.to_string()).map_or(Err(error), |found| Ok(Some(found)))
}

/// The line and the message of `SyntaxError: message` after `line 4`.
pub fn parse_error(output: &str) -> Option<CompileError> {
    let line = output
        .lines()
        .filter_map(|text| text.trim().strip_prefix("File ")?.rsplit_once(", line "))
        .find_map(|(_, number)| number.parse().ok())?;
    let reason = output
        .lines()
        .find_map(|text| text.strip_prefix("SyntaxError: "))?;
    Some((line, reason.to_owned()))
}

/// The start of a message and a text that follows it.
///
/// These are rules of Python that the parser of `check` does not know, because
/// they concern more than one statement or a name. Kipferl's compiler reports
/// them in the words of `CPython`.
const RULES: [(&str, &str); 27] = [
    ("'return' outside function", ""),
    ("'yield' outside function", ""),
    ("'yield' inside ", ""),
    ("'break' outside loop", ""),
    ("'continue' not properly in loop", ""),
    ("import * only allowed at module level", ""),
    ("nonlocal declaration not allowed at module level", ""),
    ("duplicate argument '", "' in function definition"),
    ("name '", "' is parameter and "),
    ("name '", "' is nonlocal and global"),
    ("name '", " declaration"),
    ("annotated name '", "' can't be "),
    (
        "assignment expression cannot rebind comprehension iteration variable '",
        "",
    ),
    (
        "assignment expression within a comprehension cannot be used in a class body",
        "",
    ),
    ("alternative patterns bind different names", ""),
    ("multiple assignments to name '", "' in pattern"),
    ("name capture '", "' makes remaining patterns unreachable"),
    ("wildcard makes remaining patterns unreachable", ""),
    ("multiple starred names in sequence pattern", ""),
    ("attribute name repeated in class pattern: ", ""),
    ("multiple starred expressions in assignment", ""),
    ("can't use starred expression here", ""),
    ("cannot assign to __debug__", ""),
    (
        "from __future__ imports must occur at the beginning of the file",
        "",
    ),
    ("future feature ", " is not defined"),
    ("keyword argument repeated: ", ""),
    ("default 'except:' must be last", ""),
];

/// Whether Python refuses the statement as well. Other messages leave that
/// open, for example a plain "invalid syntax".
fn is_invalid(reason: &str, is_first: bool) -> bool {
    RULES
        .iter()
        .any(|(start, rest)| reason.strip_prefix(start).is_some_and(|tail| tail.contains(rest)))
        // An earlier replacement may have removed the name.
        || is_first && reason.starts_with("no binding for nonlocal '")
}

pub fn rejected(
    source: &str,
    compile: &dyn Fn(&str) -> io::Result<Option<CompileError>>,
) -> io::Result<Vec<Rejected>> {
    let options = ParseOptions::from(Mode::Module).with_target_version(PythonVersion::PY312);
    let parsed = parse_unchecked(source, options);
    let Mod::Module(module) = parsed.syntax() else {
        return Ok(Vec::new());
    };
    let lines = LineStarts::new(source);
    let mut found = Vec::new();
    let mut edits = Edits::default();
    let mut done = BTreeSet::new();
    while found.len() < MAX_ERRORS {
        let Some((line, reason)) = compile(&edits.apply(source))? else {
            break;
        };
        let statement = innermost(&module.body, line, &lines)
            .filter(|statement| done.insert(statement.start()));
        let Some(statement) = statement else {
            // The error cannot be tied to a statement, or did not go away.
            found.push(Rejected {
                line,
                lines: BTreeSet::from([line]),
                is_invalid: is_invalid(&reason, found.is_empty()),
                reason,
                is_async: false,
            });
            break;
        };
        found.push(Rejected {
            line: lines.line(statement.start()),
            lines: own_lines(statement, &lines),
            is_invalid: is_invalid(&reason, found.is_empty()),
            reason,
            is_async: needs_async(statement),
        });
        edits.replace(statement, source, &lines);
    }
    Ok(found)
}

/// The deepest statement on a line that is not part of a deeper one.
fn innermost<'a>(body: &'a [Stmt], line: usize, lines: &LineStarts) -> Option<&'a Stmt> {
    let statement = body.iter().find(|statement| {
        lines.line(statement.start()) <= line && line <= lines.line(statement.end())
    })?;
    bodies(statement, lines)
        .into_iter()
        .find_map(|body| innermost(body, line, lines))
        .or(Some(statement))
}

fn own_lines(statement: &Stmt, lines: &LineStarts) -> BTreeSet<usize> {
    let mut own: BTreeSet<_> =
        (lines.line(statement.start())..=lines.line(statement.end())).collect();
    for inner in bodies(statement, lines).into_iter().flatten() {
        let inside = lines.line(inner.start())..=lines.line(inner.end());
        own.retain(|line| !inside.contains(line));
    }
    own
}

/// The blocks inside a statement. `if ready: start()` counts as one piece,
/// because its header has no line of its own.
fn bodies<'a>(statement: &'a Stmt, lines: &LineStarts) -> Vec<&'a [Stmt]> {
    let mut found: Vec<&'a [Stmt]> = match statement {
        Stmt::FunctionDef(function) => vec![&function.body],
        Stmt::ClassDef(class) => vec![&class.body],
        Stmt::With(with) => vec![&with.body],
        Stmt::For(repeat) => vec![&repeat.body, &repeat.orelse],
        Stmt::While(repeat) => vec![&repeat.body, &repeat.orelse],
        Stmt::If(branch) => {
            let rest = branch.elif_else_clauses.iter();
            std::iter::once(&*branch.body)
                .chain(rest.map(|clause| &*clause.body))
                .collect()
        }
        Stmt::Try(attempt) => {
            let handlers = attempt.handlers.iter().map(|handler| {
                let ruff_python_ast::ExceptHandler::ExceptHandler(handler) = handler;
                &*handler.body
            });
            std::iter::once(&*attempt.body)
                .chain(handlers)
                .chain([&*attempt.orelse, &*attempt.finalbody])
                .collect()
        }
        Stmt::Match(choice) => choice.cases.iter().map(|case| &*case.body).collect(),
        _ => Vec::new(),
    };
    found.retain(|body| !body.is_empty());
    let mut header = statement.start();
    for body in &found {
        if let (Some(first), Some(last)) = (body.first(), body.last()) {
            if lines.line(first.start()) == lines.line(header) {
                return Vec::new();
            }
            header = last.end();
        }
    }
    found
}

/// Whether a statement itself, not one inside it, uses `await` and the like.
fn needs_async(statement: &Stmt) -> bool {
    struct Search(bool);
    impl<'a> Visitor<'a> for Search {
        fn visit_body(&mut self, _body: &'a [Stmt]) {}
        fn visit_expr(&mut self, expression: &'a Expr) {
            self.0 |= expression.is_await_expr();
            visitor::walk_expr(self, expression);
        }
        fn visit_comprehension(&mut self, comprehension: &'a Comprehension) {
            self.0 |= comprehension.is_async;
            visitor::walk_comprehension(self, comprehension);
        }
    }
    let mut search = Search(match statement {
        Stmt::For(repeat) => repeat.is_async,
        Stmt::With(with) => with.is_async,
        _ => false,
    });
    visitor::walk_stmt(&mut search, statement);
    search.0
}

/// Replacements that keep every newline.
#[derive(Default)]
struct Edits(Vec<(TextRange, String)>);

impl Edits {
    fn replace(&mut self, statement: &Stmt, source: &str, lines: &LineStarts) {
        let bodies = bodies(statement, lines);
        let newlines = |range: TextRange| {
            source
                .get(range.to_std_range())
                .unwrap_or("")
                .matches('\n')
                .count()
        };
        if bodies.is_empty() {
            let range = statement.range();
            self.0.retain(|(edit, _)| !range.contains_range(*edit));
            self.0
                .push((range, format!("pass{}", "\n".repeat(newlines(range)))));
            return;
        }
        // Keep what is inside, under a header that always compiles.
        let header = match statement {
            Stmt::FunctionDef(_) => "def replaced():",
            Stmt::ClassDef(_) => "class Replaced:",
            Stmt::For(_) | Stmt::While(_) => "while 1:",
            _ => "if 1:",
        };
        let indent = source
            .get(lines.start_of(statement.start()).to_usize()..statement.start().to_usize())
            .unwrap_or("");
        let mut start = statement.start();
        for body in bodies {
            let (Some(first), Some(last)) = (body.first(), body.last()) else {
                continue;
            };
            let range = TextRange::new(start, lines.start_of(first.start()).max(start));
            let blank = newlines(range).saturating_sub(1);
            let indent = if blank == 0 { "" } else { indent };
            self.0
                .push((range, format!("{}{indent}{header}\n", "\n".repeat(blank))));
            start = last.end();
        }
    }

    fn apply(&mut self, source: &str) -> String {
        self.0.sort_by_key(|(range, _)| range.start());
        let mut text = String::new();
        let mut done = TextSize::new(0);
        for (range, replacement) in &self.0 {
            text.push_str(
                source
                    .get(done.to_usize()..range.start().to_usize())
                    .unwrap_or(""),
            );
            text.push_str(replacement);
            done = range.end();
        }
        text.push_str(source.get(done.to_usize()..).unwrap_or(""));
        text
    }
}

struct LineStarts(Vec<TextSize>);

impl LineStarts {
    fn new(source: &str) -> Self {
        let after = source
            .match_indices('\n')
            .filter_map(|(index, _)| TextSize::try_from(index.saturating_add(1)).ok());
        Self(std::iter::once(TextSize::new(0)).chain(after).collect())
    }

    /// Counts from one.
    fn line(&self, offset: TextSize) -> usize {
        self.0.partition_point(|start| *start <= offset)
    }

    fn start_of(&self, offset: TextSize) -> TextSize {
        self.0
            .get(self.line(offset).saturating_sub(1))
            .copied()
            .unwrap_or_default()
    }
}
