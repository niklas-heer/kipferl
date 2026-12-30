//! What Kipferl supports, as measured by the conformance suite.
//!
//! The facts come from `conformance/status.json`, which the suite generates and
//! `build.rs` embeds. Kipferl's own modules, such as `tui`, have no counterpart
//! in `CPython`; their names come from the editor stubs.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ruff_python_ast::{Expr, Parameters, Stmt};
use serde::Deserialize;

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

#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    pub kind: String,
    pub status: Status,
    #[serde(default)]
    pub reasons: Vec<String>,
    /// Keywords that `CPython` accepts and Kipferl rejects.
    #[serde(default)]
    pub missing_keywords: Vec<String>,
    /// Every accepted keyword. Known only for Kipferl's own functions.
    #[serde(skip)]
    pub keywords: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct Document {
    schema: u64,
    cpython: String,
    symbols: BTreeMap<String, Entry>,
}

#[derive(Debug, Default)]
pub struct Support {
    symbols: BTreeMap<String, Entry>,
    /// The `CPython` version behind the data. `None` when this build has no data.
    pub cpython: Option<String>,
    /// Members that are missing wherever they occur: `rglob` to its full name.
    missing_members: BTreeMap<String, String>,
}

impl Support {
    /// Read `status.json`. Empty input means that this build carries no data.
    pub fn parse(json: &[u8]) -> io::Result<Self> {
        let mut support = Self::default();
        if !json.is_empty() {
            let document: Document = serde_json::from_slice(json).map_err(invalid)?;
            if document.schema != SCHEMA {
                return Err(invalid(format!(
                    "conformance status has schema {}, but this version reads schema {SCHEMA}",
                    document.schema
                )));
            }
            support.cpython = Some(document.cpython);
            support.symbols = document.symbols;
            support.index_members();
        }
        for (file, source) in crate::project::STUBS {
            let module = file.trim_end_matches(".pyi");
            if support.symbols.contains_key(module) || !is_own_module(module) {
                continue;
            }
            support.add_stub(module, source)?;
        }
        Ok(support)
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.symbols.get(name)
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

    /// The full name behind a member that no supported class has.
    pub fn missing_member(&self, member: &str) -> Option<&str> {
        self.missing_members.get(member).map(String::as_str)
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
                self.missing_members
                    .entry(member.to_owned())
                    .or_insert_with(|| name.clone());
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
                missing_keywords: Vec::new(),
                keywords,
            },
        );
    }
}

/// Modules that only Kipferl has. The other stubs describe standard modules.
fn is_own_module(name: &str) -> bool {
    matches!(
        name,
        "ansi" | "args" | "input" | "kdl" | "term" | "toml" | "tui" | "yaml"
    )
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
