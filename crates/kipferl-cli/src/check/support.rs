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
use serde::de::IgnoredAny;

use super::analysis::is_located;
use super::evidence;
use crate::builtin_modules;

include!(concat!(env!("OUT_DIR"), "/cpython_modules.rs"));

/// The version of `status.json` this program understands.
const SCHEMA: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Present and exercised by passing cases.
    Verified,
    /// Present, with no case yet. See `Entry::compared`.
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

/// Something that a name does in another way than in `CPython`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// A sentence for people, without the full stop.
    pub about: String,
    /// What has to happen before a program meets it. `None` means that any use
    /// of the name can.
    pub when: Option<String>,
    /// Keywords and attributes that hint at it.
    pub words: Vec<String>,
    /// The case or the cause that says so. `evidence` looks for some of them.
    pub key: String,
    /// An ordinary program can meet it.
    pub is_common: bool,
    /// It raises an error where `CPython` gives a result.
    pub fails: bool,
}

/// Differences that other names have as well. The suite counts a name as the
/// same when it agrees for ordinary values, and lists the limit only once.
const SHARED: &[(&str, &[&str])] = &[
    (
        evidence::WHOLE_NUMBERS,
        &[
            "builtins.int.from_bytes",
            "json.load",
            "json.loads",
            "json.JSONDecoder.decode",
            "math.comb",
            "math.factorial",
            "math.perm",
            "random.getrandbits",
            "random.Random.getrandbits",
            "tomllib.load",
            "tomllib.loads",
        ],
    ),
    (
        evidence::UNSIGNED,
        &[
            "struct.unpack_from",
            "struct.iter_unpack",
            "struct.Struct.unpack",
            "struct.Struct.unpack_from",
            "struct.Struct.iter_unpack",
        ],
    ),
    (
        evidence::ARCHIVES,
        &["shutil.make_archive", "shutil.unpack_archive"],
    ),
    (evidence::ALIASES, &["typing.get_args", "typing.get_origin"]),
    (evidence::TOML_ERRORS, &["tomllib.load"]),
    (
        evidence::CLASS_BODIES,
        &[
            "logging.debug",
            "logging.warning",
            "logging.error",
            "logging.critical",
        ],
    ),
    (
        evidence::DATABASE_ERRORS,
        &[
            "sqlite3.DatabaseError",
            "sqlite3.IntegrityError",
            "sqlite3.OperationalError",
            "sqlite3.ProgrammingError",
        ],
    ),
];

#[derive(Debug, Clone)]
pub struct Entry {
    pub kind: String,
    pub status: Status,
    /// Whether the suite compared results of a name that is not `Verified`: with
    /// a case, or without one by combining it with many values.
    pub compared: bool,
    /// Differences in what the name does.
    pub reasons: Vec<Difference>,
    /// Differences in what the object is.
    pub identity: Vec<Difference>,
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
    #[serde(default)]
    causes: BTreeMap<String, Cause>,
}

/// Why several names differ, in the words of a person. The `reasons` of a name
/// are the words of the suite.
#[derive(Debug, Deserialize)]
struct Cause {
    about: String,
    when: Option<String>,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    common: bool,
    #[serde(default)]
    effect: String,
    /// The reasons that this cause explains, for each name.
    names: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct Symbol {
    /// Added by `build.rs`. A status file read with `--status` may lack it.
    kind: Option<String>,
    status: Status,
    #[serde(default)]
    reasons: Vec<String>,
    compared: Option<IgnoredAny>,
    /// Behaviours that a case proves to be the same.
    #[serde(default)]
    passing: Vec<IgnoredAny>,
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
    when: Option<String>,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    effect: String,
}

impl KnownFailure {
    fn difference(&self, case: &str) -> Difference {
        Difference {
            about: self.reason.clone(),
            when: self.when.clone(),
            words: self.words.clone(),
            key: case.to_owned(),
            is_common: false,
            fails: self.effect == FAILS,
        }
    }
}

impl Cause {
    fn difference(&self, key: &str) -> Difference {
        Difference {
            about: self.about.clone(),
            when: self.when.clone(),
            words: self.words.clone(),
            key: key.to_owned(),
            is_common: self.common,
            fails: self.effect == FAILS,
        }
    }
}

/// The effect of a difference that raises an error.
const FAILS: &str = "error";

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
            for (key, names) in SHARED {
                let Some(difference) = document.difference(key) else {
                    continue;
                };
                for name in *names {
                    if let Some(entry) = support.symbols.get_mut(*name)
                        && entry.status != Status::Missing
                    {
                        add(&mut entry.reasons, difference.clone());
                    }
                }
            }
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

    /// Every text about a difference that the check can show.
    #[cfg(test)]
    pub fn differences(&self) -> impl Iterator<Item = (&str, &Difference)> {
        self.symbols.iter().flat_map(|(name, entry)| {
            let all = entry.reasons.iter().chain(&entry.identity);
            all.map(|difference| (name.as_str(), difference))
        })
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
                compared: false,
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
    /// What a cause or a case says about every name it concerns.
    fn difference(&self, key: &str) -> Option<Difference> {
        self.causes.get(key).map_or_else(
            || {
                let failures = &self.cases.get(key)?.known_failures;
                Some(failures.values().next()?.difference(key))
            },
            |cause| Some(cause.difference(key)),
        )
    }

    fn entry(&self, name: &str, symbol: &Symbol, kind: String) -> Entry {
        // The type of a constant shows in everything that a program does with it.
        let is_constant = kind == "constant";
        let mut entry = Entry {
            kind,
            status: symbol.status,
            compared: symbol.compared.is_some()
                || matches!(symbol.status, Status::Unknown | Status::Missing)
                    && !symbol.passing.is_empty(),
            reasons: Vec::new(),
            identity: Vec::new(),
            missing_keywords: Vec::new(),
            missing_counts: Vec::new(),
            keywords: None,
        };
        // A person explained most differences of the suite. The two kinds that
        // matter only to some calls have a fixed form and need no words.
        let mut explained = BTreeSet::new();
        for (key, cause, reasons) in self
            .causes
            .iter()
            .filter_map(|(key, cause)| Some((key, cause, cause.names.get(name)?)))
        {
            explained.extend(reasons.iter().map(String::as_str));
            if !is_constant && reasons.iter().any(|reason| is_identity(reason)) {
                entry.identity.push(cause.difference(key));
            // An option may still have a value that Kipferl accepts.
            } else if !cause.words.is_empty()
                || !reasons.iter().all(|reason| is_about_calls(reason))
            {
                entry.reasons.push(cause.difference(key));
            }
        }
        // For other states, the reasons say what the suite could not find out.
        let reasons = match symbol.status {
            Status::Different => symbol.reasons.as_slice(),
            _ => &[],
        };
        for reason in reasons {
            if let Some(list) = reason.strip_prefix("rejects the keywords ") {
                entry
                    .missing_keywords
                    .extend(list.split(", ").map(str::to_owned));
            } else if let Some(counts) = counts(reason) {
                entry.missing_counts.extend(counts);
            } else if !explained.contains(reason.as_str())
                && !accepts_more(reason)
                && reason != NO_REASON
            {
                let known = self.known(name, reason);
                if is_identity(reason) && !is_constant {
                    entry.identity.push(known);
                } else {
                    entry.reasons.push(known);
                }
            }
        }
        for behaviour in symbol.failing.iter().filter(|name| !is_located(name)) {
            let Some((key, case)) = self
                .behaviours
                .get(behaviour)
                .and_then(|behaviour| self.cases.get_key_value(&behaviour.case))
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
                add(&mut entry.reasons, failure.difference(key));
            }
        }
        // The cause says the same about every number, not only those in JSON.
        let has_cause = |known: &Difference| known.key == evidence::WHOLE_NUMBERS;
        if entry.reasons.iter().any(has_cause) {
            entry
                .reasons
                .retain(|known| known.key != evidence::NUMBERS_IN_JSON);
        }
        entry
    }

    /// A reason of the suite, with the condition from the case it comes from.
    fn known(&self, name: &str, reason: &str) -> Difference {
        self.cases
            .iter()
            .flat_map(|(key, case)| case.known_failures.values().map(move |known| (key, known)))
            .find(|(_, failure)| {
                failure.reason == reason
                    && failure
                        .about
                        .as_ref()
                        .is_none_or(|names| names.iter().any(|about| about == name))
            })
            .map_or_else(
                || Difference {
                    about: reason.to_owned(),
                    when: None,
                    words: Vec::new(),
                    key: String::new(),
                    is_common: false,
                    fails: false,
                },
                |(key, failure)| failure.difference(key),
            )
    }
}

/// Several cases can show one difference. It is as likely as the likeliest.
fn add(differences: &mut Vec<Difference>, new: Difference) {
    match differences
        .iter_mut()
        .find(|known| known.about == new.about)
    {
        Some(known) if new.when.is_none() => *known = new,
        Some(_) => {}
        None => differences.push(new),
    }
}

/// These say which calls differ, and `call` compares them with the program.
fn is_about_calls(reason: &str) -> bool {
    reason.starts_with("rejects the keywords ") || counts(reason).is_some() || accepts_more(reason)
}

/// Says that the list of `CPython`'s names lacks this one, not what differs.
const NO_REASON: &str = "no inventory entry; the behaviours are the only evidence";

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
