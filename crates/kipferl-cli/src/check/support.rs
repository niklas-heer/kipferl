//! What Kipferl supports, as measured by the conformance suite.
//!
//! The facts come from `conformance/status.json`, which the suite generates.
//! `build.rs` embeds it together with the kind of each name, which the suite
//! keeps in its description of `CPython`. Kipferl's own modules, such as `tui`,
//! have no counterpart in `CPython`; their names come from the editor stubs.
//!
//! Which modules exist is not taken from the measurement, which may be older than
//! this program. It comes from the list that `kipferl build` uses.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ruff_python_ast::{Expr, Parameters, Stmt};
use serde::Deserialize;

use super::analysis::is_located;
use crate::builtin_modules;

include!(concat!(env!("OUT_DIR"), "/cpython_modules.rs"));

/// The version of `status.json` this program understands.
const SCHEMA: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Present and exercised by passing cases.
    Verified,
    /// Present, with no case yet.
    Untested,
    /// Present, and known to behave differently.
    Different,
    /// Not there.
    Missing,
    /// The suite could not decide.
    Unknown,
    /// Part of Kipferl itself, so `CPython` has nothing to compare it with.
    #[serde(skip)]
    Native,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub kind: String,
    pub status: Status,
    /// Differences that any use of the name can meet.
    pub reasons: Vec<String>,
    /// Differences in what the object is, not in what it does.
    pub identity: Vec<String>,
    /// Keywords that `CPython` accepts and Kipferl rejects.
    pub missing_keywords: Vec<String>,
    /// Numbers of positional arguments that `CPython` accepts and Kipferl rejects.
    pub missing_counts: Vec<usize>,
    /// Every accepted keyword. Known only for Kipferl's own functions.
    pub keywords: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct Document {
    schema: u64,
    python: String,
    symbols: BTreeMap<String, Symbol>,
    #[serde(default)]
    behaviours: BTreeMap<String, Behaviour>,
    #[serde(default)]
    cases: BTreeMap<String, Case>,
}

#[derive(Debug, Deserialize)]
struct Symbol {
    /// Added by `build.rs`. A status file read with `--status` may lack it.
    kind: Option<String>,
    status: Status,
    #[serde(default)]
    reasons: Vec<String>,
    /// Names of behaviours that a case proves to be different.
    #[serde(default)]
    failing: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Behaviour {
    case: String,
}

#[derive(Debug, Deserialize)]
struct Case {
    #[serde(default)]
    behaviours: Vec<String>,
    #[serde(default)]
    known_failures: BTreeMap<String, KnownFailure>,
}

#[derive(Debug, Deserialize)]
struct KnownFailure {
    reason: String,
    /// The names that the reason is about. Without them, it can be about any
    /// name that the case uses.
    about: Option<Vec<String>>,
}

#[derive(Debug, Default)]
pub struct Support {
    symbols: BTreeMap<String, Entry>,
    /// The `CPython` version behind the data. `None` when this build has no data.
    pub cpython: Option<String>,
    /// Members that are missing wherever they occur: `rglob` to its full names.
    missing_members: BTreeMap<String, Vec<String>>,
    /// Behaviours that a case proves to be different, with the reason.
    failing: BTreeMap<String, String>,
}

impl Support {
    /// Read `status.json`. Empty input means that this build carries no data.
    ///
    /// `kinds` fills in what a status file does not say about its names.
    pub fn parse(json: &[u8], kinds: Option<&Self>) -> io::Result<Self> {
        let mut support = Self::default();
        if !json.is_empty() {
            let document: Document = serde_json::from_slice(json).map_err(invalid)?;
            if document.schema != SCHEMA {
                return Err(invalid(format!(
                    "conformance status has schema {}, but this version reads schema {SCHEMA}",
                    document.schema
                )));
            }
            support.symbols = document
                .symbols
                .iter()
                .map(|(name, symbol)| {
                    let kind = symbol
                        .kind
                        .clone()
                        .or_else(|| Some(kinds?.get(name)?.kind.clone()))
                        .unwrap_or_else(|| "name".to_owned());
                    (name.clone(), document.entry(name, symbol, kind))
                })
                .collect();
            for (name, behaviour) in &document.behaviours {
                let case = document.cases.get(&behaviour.case);
                let failure = case.and_then(|case| case.known_failures.values().next());
                if let Some(failure) = failure {
                    support.failing.insert(name.clone(), failure.reason.clone());
                }
            }
            support.cpython = Some(document.python);
            support.match_modules();
            support.index_members();
        }
        for (file, source) in crate::project::STUBS {
            let module = file.trim_end_matches(".pyi");
            if is_own_module(module) {
                support.add_stub(module, source)?;
            }
        }
        Ok(support)
    }

    /// Make the measurement agree with the modules that this program has.
    fn match_modules(&mut self) {
        let is_absent =
            |name: &str, entry: &Entry| entry.kind == "module" && !builtin_modules::contains(name);
        let mut added = Vec::new();
        for (name, _) in builtin_modules::MODULES {
            match self.symbols.get(*name) {
                Some(entry) if entry.status == Status::Missing => added.push(*name),
                Some(_) => {}
                None if CPYTHON_MODULES.contains(name) => {}
                None => self.add_native((*name).to_owned(), "module", None),
            }
        }
        for (name, entry) in &mut self.symbols {
            if is_absent(name, entry) {
                entry.status = Status::Missing;
            } else if entry.status == Status::Missing
                && added.iter().any(|module| {
                    name.strip_prefix(module)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
                })
            {
                // Measured before the module existed, so nothing is known yet.
                entry.status = Status::Untested;
            }
        }
    }

    #[cfg(test)]
    pub fn modules(&self) -> impl Iterator<Item = &str> {
        self.symbols
            .iter()
            .filter(|(_, entry)| entry.kind == "module")
            .map(|(name, _)| name.as_str())
    }

    /// Whether the data lists what is inside a module.
    pub fn describes(&self, module: &str) -> bool {
        let prefix = format!("{module}.");
        self.symbols
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(name, _)| name.starts_with(&prefix))
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.symbols.get(name)
    }

    /// Why a behaviour differs from `CPython`.
    pub fn failing(&self, behaviour: &str) -> Option<&str> {
        self.failing.get(behaviour).map(String::as_str)
    }

    pub fn is(&self, name: &str, kind: &str) -> bool {
        self.get(name).is_some_and(|entry| entry.kind == kind)
    }

    /// The outermost missing parent: `asyncio` for `asyncio.run`.
    pub fn missing_parent(&self, name: &str) -> Option<&str> {
        name.match_indices('.').find_map(|(end, _)| {
            let (parent, entry) = self.symbols.get_key_value(name.get(..end)?)?;
            (entry.status == Status::Missing).then_some(parent.as_str())
        })
    }

    /// The full names behind a member that no supported class has.
    pub fn missing_members(&self, member: &str) -> &[String] {
        self.missing_members.get(member).map_or(&[], Vec::as_slice)
    }

    fn index_members(&mut self) {
        let mut present = BTreeSet::new();
        for (name, entry) in &self.symbols {
            let Some((owner, member)) = name.rsplit_once('.') else {
                continue;
            };
            if member.starts_with('_') || self.is(owner, "module") || owner == "syntax" {
                continue;
            }
            if entry.status == Status::Missing {
                // The measurement looks at classes, so it misses attributes
                // that only their objects have. Names such as `path` also
                // belong to many other classes. Methods are a better sign.
                let is_method = matches!(entry.kind.as_str(), "method" | "class-method");
                let is_reported = self
                    .get(owner)
                    .is_none_or(|owner| owner.status == Status::Missing);
                if !is_method || is_reported {
                    continue;
                }
                self.missing_members
                    .entry(member.to_owned())
                    .or_default()
                    .push(name.clone());
            } else {
                present.insert(member.to_owned());
            }
        }
        self.missing_members
            .retain(|member, _| !present.contains(member));
    }

    fn add_stub(&mut self, module: &str, source: &str) -> io::Result<()> {
        self.add_native(module.to_owned(), "module", None);
        let parsed = ruff_python_parser::parse_module(source)
            .map_err(|error| invalid(format!("{module}.pyi: {error}")))?;
        self.add_stub_body(module, &parsed.syntax().body);
        Ok(())
    }

    fn add_stub_body(&mut self, owner: &str, body: &[Stmt]) {
        for statement in body {
            match statement {
                Stmt::FunctionDef(function) => self.add_native(
                    format!("{owner}.{}", function.name),
                    "function",
                    keywords(&function.parameters),
                ),
                Stmt::ClassDef(class) => {
                    let name = format!("{owner}.{}", class.name);
                    let constructor = class.body.iter().find_map(|member| match member {
                        Stmt::FunctionDef(function) if function.name.as_str() == "__init__" => {
                            keywords(&function.parameters)
                        }
                        _ => None,
                    });
                    self.add_native(name.clone(), "class", constructor);
                    self.add_stub_body(&name, &class.body);
                }
                Stmt::AnnAssign(assignment) => {
                    if let Expr::Name(target) = &*assignment.target {
                        self.add_native(format!("{owner}.{}", target.id), "constant", None);
                    }
                }
                _ => {}
            }
        }
    }

    fn add_native(&mut self, name: String, kind: &str, keywords: Option<Vec<String>>) {
        self.symbols.insert(
            name,
            Entry {
                kind: kind.to_owned(),
                status: Status::Native,
                reasons: Vec::new(),
                identity: Vec::new(),
                missing_keywords: Vec::new(),
                missing_counts: Vec::new(),
                keywords,
            },
        );
    }
}

impl Document {
    fn entry(&self, name: &str, symbol: &Symbol, kind: String) -> Entry {
        let mut entry = Entry {
            kind,
            status: symbol.status,
            reasons: Vec::new(),
            identity: Vec::new(),
            missing_keywords: Vec::new(),
            missing_counts: Vec::new(),
            keywords: None,
        };
        // The suite explains a difference in words. The two kinds that matter
        // only to some calls have a fixed form.
        for reason in &symbol.reasons {
            if let Some(list) = reason.strip_prefix("rejects the keywords ") {
                entry
                    .missing_keywords
                    .extend(list.split(", ").map(str::to_owned));
            } else if let Some(counts) = counts(reason) {
                entry.missing_counts.extend(counts);
            } else if is_identity(reason) {
                entry.identity.push(reason.clone());
            } else if !accepts_more(reason) {
                entry.reasons.push(reason.clone());
            }
        }
        for behaviour in symbol.failing.iter().filter(|name| !is_located(name)) {
            let Some(case) = self
                .behaviours
                .get(behaviour)
                .and_then(|behaviour| self.cases.get(&behaviour.case))
            else {
                continue;
            };
            // A case stops at its first error, which may not concern the other
            // names it was written for.
            let is_about = |failure: &&KnownFailure| {
                failure.about.as_ref().map_or_else(
                    || case.behaviours.len() < 2,
                    |names| names.iter().any(|about| about == name),
                )
            };
            for failure in case.known_failures.values().filter(is_about) {
                if !entry.reasons.contains(&failure.reason) {
                    entry.reasons.push(failure.reason.clone());
                }
            }
        }
        entry
    }
}

/// Read "rejects calls with 1 or 2 arguments".
fn counts(reason: &str) -> Option<Vec<usize>> {
    let list = reason.strip_prefix("rejects calls with ")?;
    let list = list
        .strip_suffix(" arguments")
        .or_else(|| list.strip_suffix(" argument"))?;
    list.split(" or ").map(|count| count.parse().ok()).collect()
}

/// `map` may be a function, and an exception another name for its base class.
fn is_identity(reason: &str) -> bool {
    [
        "is a ",
        "is an alias of ",
        "does not derive from ",
        "has type ",
    ]
    .iter()
    .any(|start| reason.starts_with(start))
}

/// A program written for `CPython` cannot notice that Kipferl accepts more.
fn accepts_more(reason: &str) -> bool {
    reason.starts_with("also accepts calls with ") || reason == "accepts keywords that do not exist"
}

/// Modules that only Kipferl has. The other stubs describe standard modules.
fn is_own_module(name: &str) -> bool {
    builtin_modules::contains(name) && !CPYTHON_MODULES.contains(&name)
}

fn keywords(parameters: &Parameters) -> Option<Vec<String>> {
    parameters.kwarg.is_none().then(|| {
        parameters
            .args
            .iter()
            .chain(&parameters.kwonlyargs)
            .map(|parameter| parameter.parameter.name.to_string())
            .collect()
    })
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
