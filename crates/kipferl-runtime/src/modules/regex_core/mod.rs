//! A backtracking regular expression engine with `CPython`'s semantics.
//!
//! Kipferl's `re` module needs lookaround, backreferences, conditionals, and
//! atomic groups, along with `CPython`'s exact error messages. The parser and
//! matcher here follow `Lib/re/_parser.py` and `Modules/_sre/sre_lib.h`.
//!
//! Unlike `CPython`, the matcher remembers failed states once a search becomes
//! expensive, so ordinary patterns cannot take exponential time. Patterns with
//! backreferences or conditionals keep `CPython`'s worst case.

mod matcher;
mod parser;
mod program;
mod tables;
mod unicode;

#[cfg(test)]
mod tests;

pub use matcher::{Exhausted, Found, Mode, find};
pub use parser::{Error, FLAG_IGNORECASE, TemplateError, TemplatePart, parse_template};
pub use program::{Program, compile};
pub use unicode::{decode, digit_value, encoded_length, python_repr};
