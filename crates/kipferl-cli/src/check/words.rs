//! The words that hint at a rare difference: attributes and keyword arguments.
//!
//! `sqlite3.connect` behaves in its own way only with `autocommit=`, for
//! example. A file without that word cannot meet the difference.
use std::collections::BTreeSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Keyword, Stmt};

pub fn collect(body: &[Stmt]) -> BTreeSet<&str> {
    let mut words = Words::default();
    words.visit_body(body);
    words.found
}

#[derive(Default)]
struct Words<'a> {
    found: BTreeSet<&'a str>,
}

impl<'a> Visitor<'a> for Words<'a> {
    fn visit_expr(&mut self, expression: &'a Expr) {
        match expression {
            Expr::Attribute(attribute) => {
                self.found.insert(attribute.attr.as_str());
            }
            // `connect(**{"autocommit": True})` and `getattr(error, "name")`.
            Expr::StringLiteral(text) => {
                self.found.insert(text.value.to_str());
            }
            _ => {}
        }
        visitor::walk_expr(self, expression);
    }

    fn visit_keyword(&mut self, keyword: &'a Keyword) {
        if let Some(name) = &keyword.arg {
            self.found.insert(name.as_str());
        }
        visitor::walk_keyword(self, keyword);
    }
}

#[cfg(test)]
mod tests {
    use super::collect;

    #[test]
    fn attributes_keywords_and_texts_count_and_other_names_do_not() {
        let source = "import a\nx = a.b(c=1)\ny = getattr(a, 'd')\n";
        let parsed = ruff_python_parser::parse_module(source).expect("valid source");
        let found = collect(&parsed.syntax().body);
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["b", "c", "d"]);
    }
}
