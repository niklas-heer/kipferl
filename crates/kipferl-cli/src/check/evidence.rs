//! What the source says about the condition of a known difference.
//!
//! `int(text, 16)` fails for a number over 64 bits. The source shows that for
//! `int("f" * 16, 16)`, rules it out for `int("ff", 16)`, and says nothing about
//! `int(input(), 16)`. Only the last answer leaves the reader with a question.
use ruff_python_ast::comparable::ComparableExpr;
use ruff_python_ast::{Expr, ExprCall, ExprSlice, Number, Operator, UnaryOp};

use super::names::{Names, Value};

/// Causes in `conformance/differences.toml` and cases in `conformance/cases`
/// that the source can prove or rule out.
pub const WHOLE_NUMBERS: &str = "long-int-text";
pub const NUMBERS_IN_JSON: &str = "json/numbers_over_64_bits";
pub const UNSIGNED: &str = "struct/unsigned_beyond_64_bits";
pub const ARCHIVES: &str = "shutil/archive_formats";
pub const ALIASES: &str = "pickle/generic_aliases";
pub const DICTIONARY_VIEWS: &[&str] = &[
    "builtins/globals_is_a_dict",
    "builtins/instance_dict_methods",
    "builtins/vars_is_globals",
    "builtins/vars_of_objects",
    "language/instance_dict",
];
pub const TOML_ERRORS: &str = "tomllib/decode_error_text";
pub const DATABASE_ERRORS: &str = "sqlite3/error_codes";
pub const BUILTIN_ATTRIBUTES: &str = "builtins/attribute_of_a_builtin_class";
/// The suite says this as a refused option, but only one of its values is.
pub const OLD_SEEDS: &str = "old-random-seeds";
const RELOADED: &str = "importlib/reload_library_module";
const SHUFFLED: &str = "shuffle-only-lists";
const COMBINING_SIGNS: &str = "builtins/str_combining_signs";
const CHINESE_NUMERALS: &str = "builtins/str_chinese_numerals";
const NESTED_JSON: &str = "json/indent_recursion";
const GROUP_CONDITIONS: &str = "re/condition_inside_its_group";
pub const CLASS_BODIES: &str = "logging/class_body";
const MODULE_TEXTS: &str = "types/module_type_text";
/// Another check reports a class with two bases.
const MIXED_ENUMS: &str = "enum/mixed_in_types";

/// Numbers that are members of an enum in `CPython`.
const FLAGS: &[&str] = &[
    "plain-regex-flags",
    "plain-signal-numbers",
    "re/syntax",
    "pickle/flags_and_signals",
];
/// Changes of `sys.modules`.
const REPLACED_MODULES: &[&str] = &[
    "language/import_asks_sys_modules",
    "language/import_fake_inside_the_library",
    "language/import_of_none_in_sys_modules",
    "language/import_star_from_an_object",
];
const REMOVED_MODULES: &str = "language/import_removed_library_module";

/// Every key that has a rule here, except for the JSON case, which the cause
/// about whole numbers replaces.
#[cfg(test)]
pub fn keys() -> Vec<&'static str> {
    let single = [
        WHOLE_NUMBERS,
        UNSIGNED,
        ARCHIVES,
        ALIASES,
        TOML_ERRORS,
        DATABASE_ERRORS,
        BUILTIN_ATTRIBUTES,
        OLD_SEEDS,
        RELOADED,
        SHUFFLED,
        COMBINING_SIGNS,
        CHINESE_NUMERALS,
        NESTED_JSON,
        GROUP_CONDITIONS,
        CLASS_BODIES,
        MODULE_TEXTS,
        MIXED_ENUMS,
        REMOVED_MODULES,
    ];
    [&single, DICTIONARY_VIEWS, FLAGS, REPLACED_MODULES].concat()
}

/// Whether a use of a name meets the condition of a difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Met {
    Yes,
    /// Only a value that the source does not show can save it.
    Likely,
    No,
    /// It depends on something that only a run shows.
    Open,
    /// So does this, and an ordinary program can meet it.
    Doubtful,
}

impl Met {
    const fn when(met: bool) -> Self {
        if met { Self::Yes } else { Self::No }
    }
}

/// One call and what surrounds it.
#[derive(Clone, Copy)]
pub struct Site<'s, 'a> {
    pub call: &'a ExprCall,
    pub names: &'s Names<'a>,
    pub scope: usize,
    /// The call stands directly in the body of a class.
    pub in_class_body: bool,
    /// The file shows the text of an error of `tomllib`.
    pub shows_toml_errors: bool,
    /// Whether a module belongs to Kipferl and not to the program.
    pub is_library: &'s dyn Fn(&str) -> bool,
}

/// Decide about one call. `words` are the hints of the difference.
pub fn of_call(key: &str, name: &str, words: &[String], site: Site<'_, '_>) -> Met {
    match key {
        WHOLE_NUMBERS => site.whole_number(name),
        UNSIGNED => site.unsigned(name),
        ARCHIVES => site.archive(name, words),
        ALIASES if name.starts_with("typing.get_") => match site.argument(0) {
            // `get_args(Optional[int])` and `get_args(int | None)` work.
            Some(Expr::Subscript(alias)) => Met::when(!matches!(
                site.resolve(&alias.value),
                Value::Named(name) if matches!(name.as_str(), "typing.Optional" | "typing.Union")
            )),
            _ => Met::Open,
        },
        TOML_ERRORS if site.shows_toml_errors => Met::Yes,
        RELOADED => site.reload(),
        SHUFFLED => match site.argument(0).map(|value| site.resolve(value)) {
            Some(Value::Instance(class)) => Met::when(!matches!(
                class.as_str(),
                "builtins.list" | "builtins.str" | "builtins.tuple"
            )),
            _ => Met::Open,
        },
        COMBINING_SIGNS => site.text_has(is_combining_letter),
        CHINESE_NUMERALS => site.text_has(|character| matches!(character, '\u{4e00}'..='\u{9fff}')),
        NESTED_JSON if !site.has_option("indent") => Met::No,
        GROUP_CONDITIONS => match site.argument(0).and_then(|pattern| site.constant(pattern)) {
            Some(Constant::Text(pattern)) if !pattern.contains("(?(") => Met::No,
            _ => Met::Open,
        },
        CLASS_BODIES if site.in_class_body => Met::Likely,
        CLASS_BODIES => Met::No,
        DATABASE_ERRORS => Met::Open,
        _ if !words.is_empty() => site.options(name, words),
        _ => Met::Open,
    }
}

/// Methods without which a program cannot meet the difference.
pub fn needed_methods(key: &str) -> &'static [&'static str] {
    match key {
        "builtins/reversed_length_hint" => &["__len__", "__length_hint__"],
        "builtins/hash_of_minus_one" => &["__hash__"],
        "datetime/subclasses" => &["utcoffset"],
        _ => &[],
    }
}

/// Whether the difference shows as soon as a program uses the name at all.
pub fn is_always_met(key: &str) -> bool {
    key == MODULE_TEXTS
}

/// Whether another finding says it where it happens.
pub fn is_reported_elsewhere(key: &str) -> bool {
    matches!(key, MIXED_ENUMS | BUILTIN_ATTRIBUTES)
        || key == REMOVED_MODULES
        || REPLACED_MODULES.contains(&key)
}

pub fn is_replaced_module(key: &str) -> bool {
    REPLACED_MODULES.contains(&key)
}

pub fn is_removed_module(key: &str) -> bool {
    key == REMOVED_MODULES
}

pub fn is_flag(key: &str) -> bool {
    FLAGS.contains(&key)
}

/// Whether the text of the value shows the difference.
pub fn shows_in_text(key: &str) -> bool {
    is_flag(key) || key == ALIASES
}

/// A class in an annotation, in `isinstance` or in a comparison does nothing.
pub fn needs_a_call(key: &str) -> bool {
    key == WHOLE_NUMBERS
}

/// A value that the source spells out.
#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Whole(i64),
    Real(f64),
    Text(String),
    Bytes(Vec<u8>),
}

impl Constant {
    /// Whether a whole number for this value needs more than 64 bits.
    pub fn is_beyond_64_bits(&self) -> bool {
        matches!(self, Self::Real(value) if *value >= TWO_TO_63 || *value < -TWO_TO_63)
    }
}

/// How far to follow names, and how long a repeated text may become.
const DEPTH: usize = 8;
const LENGTH: usize = 4096;
const TWO_TO_63: f64 = 9_223_372_036_854_775_808.0;

/// The value of an expression, if only constants make it up.
pub fn constant(expression: &Expr, names: &Names<'_>, scope: usize) -> Option<Constant> {
    evaluate(expression, names, scope, DEPTH)
}

/// The value of a whole number that the source spells out.
pub fn whole(expression: &Expr, names: &Names<'_>, scope: usize) -> Option<i64> {
    match constant(expression, names, scope)? {
        Constant::Whole(value) => Some(value),
        _ => None,
    }
}

fn evaluate(expression: &Expr, names: &Names<'_>, scope: usize, depth: usize) -> Option<Constant> {
    let depth = depth.checked_sub(1)?;
    let next = |expression: &Expr| evaluate(expression, names, scope, depth);
    Some(match expression {
        Expr::NumberLiteral(literal) => match &literal.value {
            Number::Int(value) => Constant::Whole(value.as_i64()?),
            Number::Float(value) => Constant::Real(*value),
            Number::Complex { .. } => return None,
        },
        Expr::StringLiteral(text) => Constant::Text(text.value.to_str().to_owned()),
        Expr::BytesLiteral(bytes) => Constant::Bytes(bytes.value.bytes().collect()),
        Expr::Name(_) => {
            let (value, scope) = names.definition(expression, scope)?;
            return evaluate(value, names, scope, depth);
        }
        Expr::UnaryOp(operation) => match (operation.op, &*operation.operand) {
            (UnaryOp::USub, operand) if is_two_to_63(operand) => Constant::Whole(i64::MIN),
            (UnaryOp::USub, operand) => match next(operand)? {
                Constant::Whole(value) => Constant::Whole(value.checked_neg()?),
                Constant::Real(value) => Constant::Real(-value),
                _ => return None,
            },
            (UnaryOp::UAdd, operand) => next(operand)?,
            (UnaryOp::Invert, operand) => match next(operand)? {
                Constant::Whole(value) => Constant::Whole(!value),
                _ => return None,
            },
            (UnaryOp::Not, _) => return None,
        },
        Expr::BinOp(operation) => {
            match (
                next(&operation.left)?,
                operation.op,
                next(&operation.right)?,
            ) {
                (Constant::Whole(left), operator, Constant::Whole(right)) => {
                    Constant::Whole(calculated(left, operator, right)??)
                }
                (Constant::Text(left), Operator::Add, Constant::Text(right)) => {
                    Constant::Text(left + &right)
                }
                (Constant::Bytes(left), Operator::Add, Constant::Bytes(right)) => {
                    Constant::Bytes([left, right].concat())
                }
                (Constant::Text(text), Operator::Mult, Constant::Whole(count))
                | (Constant::Whole(count), Operator::Mult, Constant::Text(text)) => {
                    Constant::Text(text.repeat(repeats(text.len(), count)?))
                }
                (Constant::Bytes(bytes), Operator::Mult, Constant::Whole(count))
                | (Constant::Whole(count), Operator::Mult, Constant::Bytes(bytes)) => {
                    Constant::Bytes(bytes.repeat(repeats(bytes.len(), count)?))
                }
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn repeats(length: usize, count: i64) -> Option<usize> {
    let count = usize::try_from(count.max(0)).ok()?;
    (length.checked_mul(count)? <= LENGTH).then_some(count)
}

pub fn is_two_to_63(expression: &Expr) -> bool {
    matches!(expression, Expr::NumberLiteral(literal)
        if matches!(&literal.value, Number::Int(value) if value.as_u64() == Some(1 << 63)))
}

/// The result of an operation, `Some(None)` when it needs more than 64 bits.
#[expect(
    clippy::option_option,
    reason = "An operation without a whole result and one that is too large mean different things"
)]
pub fn calculated(left: i64, operator: Operator, right: i64) -> Option<Option<i64>> {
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

impl<'a> Site<'_, 'a> {
    fn argument(&self, index: usize) -> Option<&'a Expr> {
        let arguments = &self.call.arguments.args;
        let starred = arguments.iter().take(index.saturating_add(1));
        if starred.into_iter().any(Expr::is_starred_expr) {
            return None;
        }
        arguments.get(index)
    }

    fn keyword(&self, name: &str) -> Option<&'a Expr> {
        let keyword = self.call.arguments.find_keyword(name)?;
        Some(&keyword.value)
    }

    /// Whether the call takes options from a dictionary.
    fn has_open_options(&self) -> bool {
        self.call
            .arguments
            .keywords
            .iter()
            .any(|keyword| keyword.arg.is_none())
    }

    fn has_option(&self, name: &str) -> bool {
        self.keyword(name).is_some() || self.has_open_options()
    }

    fn resolve(&self, expression: &Expr) -> Value {
        self.names.resolve(expression, self.scope)
    }

    fn constant(&self, expression: &Expr) -> Option<Constant> {
        constant(expression, self.names, self.scope)
    }

    fn whole(&self, expression: &Expr) -> Option<i64> {
        whole(expression, self.names, self.scope)
    }

    fn whole_number(&self, name: &str) -> Met {
        let numbers = || {
            let arguments = self.call.arguments.args.iter();
            arguments
                .map(|value| self.whole(value))
                .collect::<Option<Vec<_>>>()
        };
        match name {
            "builtins.int" => self.int(),
            "builtins.int.from_bytes" => self.bytes_as_number(),
            "json.loads"
            | "json.load"
            | "json.JSONDecoder.decode"
            | "tomllib.loads"
            | "tomllib.load" => {
                // `parse_int=float` gives another kind of number.
                if self.keyword("parse_int").is_some() {
                    return Met::No;
                }
                match self.argument(0).and_then(|text| self.constant(text)) {
                    Some(Constant::Text(text)) if !matches!(name, "json.load" | "tomllib.load") => {
                        Met::when(has_large_number(&text))
                    }
                    _ => Met::Open,
                }
            }
            "random.getrandbits" | "random.Random.getrandbits" => match numbers().as_deref() {
                Some([bits]) => Met::when(*bits > 63),
                _ => Met::Open,
            },
            "math.factorial" => match numbers().as_deref() {
                Some([number]) => Met::when(*number > 20),
                _ => Met::Open,
            },
            "math.comb" | "math.perm" => match numbers().as_deref() {
                Some([all, some]) => Met::when(choices(*all, *some, name == "math.comb")),
                _ => Met::Open,
            },
            _ => Met::Open,
        }
    }

    fn int(&self) -> Met {
        let Some(value) = self.argument(0) else {
            return Met::when(false);
        };
        if self.is_hash(value) {
            return Met::Yes;
        }
        let base = self.argument(1).or_else(|| self.keyword("base"));
        let base = match base.map(|base| self.whole(base)) {
            None => 10,
            Some(Some(base)) => base,
            Some(None) => return Met::Open,
        };
        match self.constant(value) {
            Some(Constant::Whole(_)) => Met::No,
            Some(value @ Constant::Real(_)) => Met::when(value.is_beyond_64_bits()),
            Some(Constant::Text(text)) => Met::when(is_large(&text, base)),
            Some(Constant::Bytes(bytes)) => {
                Met::when(is_large(&String::from_utf8_lossy(&bytes), base))
            }
            // `int(text[:15], 16)` has room for every digit.
            None if base == 16 && self.length(value).is_some_and(|length| length <= 15) => Met::No,
            None => Met::Open,
        }
    }

    fn bytes_as_number(&self) -> Met {
        let Some(value) = self.argument(0) else {
            return Met::Open;
        };
        if self.is_hash(value) {
            return Met::Yes;
        }
        let is_signed = match self.keyword("signed") {
            None => false,
            Some(Expr::BooleanLiteral(literal)) => literal.value,
            Some(_) => return Met::Open,
        };
        let Some(Constant::Bytes(mut bytes)) = self.constant(value) else {
            let room = if is_signed { 8 } else { 7 };
            return if self.length(value).is_some_and(|length| length <= room) {
                Met::No
            } else {
                Met::Open
            };
        };
        let order = self.argument(1).or_else(|| self.keyword("byteorder"));
        match order.map(|order| self.constant(order)) {
            None => {}
            Some(Some(Constant::Text(order))) if order == "big" => {}
            Some(Some(Constant::Text(order))) if order == "little" => bytes.reverse(),
            Some(_) => return Met::Open,
        }
        Met::when(is_wide(&bytes, is_signed))
    }

    fn unsigned(&self, name: &str) -> Met {
        let is_struct = name.starts_with("struct.Struct.");
        let (format, data) = if is_struct {
            (self.format_of_receiver(), self.argument(0))
        } else {
            (self.argument(0), self.argument(1))
        };
        let format = match format.and_then(|format| self.constant(format)) {
            Some(Constant::Text(format)) => format,
            Some(Constant::Bytes(format)) => String::from_utf8_lossy(&format).into_owned(),
            _ => return Met::Open,
        };
        let is_native = !format.starts_with(['<', '>', '=', '!']);
        let has_wide = format.contains(['Q', 'N', 'P']) || is_native && format.contains('L');
        if !has_wide {
            return Met::No;
        }
        match data.and_then(|data| self.constant(data)) {
            Some(Constant::Bytes(data)) if !is_native => {
                unpacked(&format, &data).map_or(Met::Open, Met::when)
            }
            // The only number is the whole data.
            Some(Constant::Bytes(data)) if matches!(format.as_str(), "Q" | "N" | "P" | "L") => {
                Met::when(data.last().is_some_and(|last| *last > 127))
            }
            _ => Met::Doubtful,
        }
    }

    /// The format in `struct.Struct(format).unpack(data)`.
    fn format_of_receiver(&self) -> Option<&'a Expr> {
        let Expr::Attribute(method) = &*self.call.func else {
            return None;
        };
        let made = match &*method.value {
            Expr::Name(_) => self.names.definition(&method.value, self.scope)?.0,
            other => other,
        };
        match made {
            Expr::Call(call) => call.arguments.args.first(),
            _ => None,
        }
    }

    fn archive(&self, name: &str, words: &[String]) -> Met {
        let text = |expression| match self.constant(expression) {
            Some(Constant::Text(text)) => Some(text),
            _ => None,
        };
        let by_format = |index| {
            let format = self.argument(index).or_else(|| self.keyword("format"))?;
            Some(text(format).map_or(Met::Open, |format| Met::when(words.contains(&format))))
        };
        match name {
            "shutil.make_archive" => by_format(1).unwrap_or(Met::Open),
            "shutil.unpack_archive" => by_format(2).unwrap_or_else(|| {
                let file = self.argument(0).and_then(text);
                file.map_or(Met::Open, |file| {
                    let endings = [".tar.bz2", ".tbz2", ".tar.xz", ".txz"];
                    Met::when(endings.iter().any(|ending| file.ends_with(ending)))
                })
            }),
            _ => Met::Open,
        }
    }

    fn reload(&self) -> Met {
        match self.argument(0).map(|module| self.resolve(module)) {
            Some(Value::Named(module)) => Met::when((self.is_library)(&module)),
            _ => Met::Open,
        }
    }

    /// Whether the text before `.isalpha()` has a character of this kind.
    fn text_has(&self, is_met: impl Fn(char) -> bool) -> Met {
        let Expr::Attribute(method) = &*self.call.func else {
            return Met::Open;
        };
        match self.constant(&method.value) {
            Some(Constant::Text(text)) => Met::when(text.chars().any(is_met)),
            _ => Met::Open,
        }
    }

    /// Whether the call passes one of these options.
    fn options(&self, name: &str, words: &[String]) -> Met {
        let mut met = if self.has_open_options() {
            Met::Open
        } else {
            Met::No
        };
        for word in words {
            let position = position_of(name, word);
            let has_star = self.call.arguments.args.iter().any(Expr::is_starred_expr);
            if position.is_some() && has_star {
                met = Met::Open;
            }
            let value = self.keyword(word).or_else(|| self.argument(position?));
            match value {
                None => {}
                Some(value) if is_default(word, value, self.whole(value)) => {}
                // A value from elsewhere may still be the default.
                Some(value)
                    if self.constant(value).is_none() && self.resolve(value) == Value::Unknown =>
                {
                    return Met::Likely;
                }
                Some(_) => return Met::Yes,
            }
        }
        met
    }

    /// Whether this is `digest()` or `hexdigest()` of a hash as a whole. The
    /// shortest one in `hashlib` has 128 bits.
    fn is_hash(&self, expression: &Expr) -> bool {
        let digest = match expression {
            Expr::Name(_) => self
                .names
                .definition(expression, self.scope)
                .map(|(value, _)| value),
            other => Some(other),
        };
        let Some(Expr::Call(call)) = digest else {
            return false;
        };
        call.arguments.is_empty()
            && matches!(self.resolve(&call.func), Value::Named(method)
            if matches!(
                method.as_str(),
                "hashlib.HASH.digest"
                    | "hashlib.HASH.hexdigest"
                    | "hmac.HMAC.digest"
                    | "hmac.HMAC.hexdigest"
            ))
    }

    /// The largest length that `file.read(4)`, `data[2:6]` or `data[i:i + 4]`
    /// can have.
    fn length(&self, expression: &Expr) -> Option<usize> {
        let length = match expression {
            Expr::Call(call) => {
                let is_read = matches!(&*call.func, Expr::Attribute(method)
                    if method.attr.as_str() == "read");
                self.whole(call.arguments.args.first().filter(|_| is_read)?)?
            }
            Expr::Subscript(part) => match &*part.slice {
                Expr::Slice(slice) => self.length_of_slice(slice)?,
                _ => return None,
            },
            _ => return None,
        };
        usize::try_from(length).ok()
    }

    fn length_of_slice(&self, slice: &ExprSlice) -> Option<i64> {
        if slice.step.is_some() {
            return None;
        }
        let Some(upper) = &slice.upper else {
            // `data[-4:]`
            let lower = self.whole(slice.lower.as_deref()?)?;
            return (lower < 0).then(|| lower.checked_neg()).flatten();
        };
        let Some(lower) = &slice.lower else {
            return self.whole(upper).filter(|upper| *upper >= 0);
        };
        if let (Some(lower), Some(upper)) = (self.whole(lower), self.whole(upper)) {
            return ((lower < 0) == (upper < 0)).then(|| upper.saturating_sub(lower).max(0));
        }
        match &**upper {
            Expr::BinOp(sum)
                if sum.op == Operator::Add
                    && ComparableExpr::from(&*sum.left) == ComparableExpr::from(&**lower) =>
            {
                self.whole(&sum.right)
            }
            _ => None,
        }
    }
}

/// Where an option stands without its name.
pub fn position_of(name: &str, option: &str) -> Option<usize> {
    match (name, option) {
        ("sqlite3.connect", "detect_types") => Some(2),
        ("http.client.HTTPConnection", "source_address") => Some(3),
        ("random.seed" | "random.Random.seed", "version") => Some(1),
        _ => None,
    }
}

/// Whether the value asks for what the function does anyway.
fn is_default(option: &str, value: &Expr, whole: Option<i64>) -> bool {
    match option {
        "detect_types" => whole == Some(0),
        "version" => whole == Some(2),
        "autocommit" => {
            whole == Some(-1)
                || matches!(value, Expr::Attribute(constant)
                    if constant.attr.as_str() == "LEGACY_TRANSACTION_CONTROL")
        }
        _ => value.is_none_literal_expr(),
    }
}

/// Whether Python reads this text as a number that needs more than 64 bits. A
/// text that is no number fails everywhere in the same way.
fn is_large(text: &str, base: i64) -> bool {
    let text = text.trim().to_ascii_lowercase();
    let (is_negative, digits) = text
        .strip_prefix(['+', '-'])
        .map_or((false, text.as_str()), |digits| {
            (text.starts_with('-'), digits)
        });
    let prefixes = [("0x", 16), ("0o", 8), ("0b", 2)];
    let marked = prefixes.iter().find_map(|(prefix, value)| {
        let digits = digits.strip_prefix(prefix)?;
        (base == 0 || base == *value).then_some((digits, *value))
    });
    let (digits, base) = marked.unwrap_or((digits, if base == 0 { 10 } else { base }));
    let limit = if is_negative { 1 << 63 } else { (1 << 63) - 1 };
    let mut value = 0_i128;
    let mut is_beyond = false;
    for digit in digits.chars().filter(|digit| *digit != '_') {
        let digit = digit.to_digit(36).map(i64::from);
        let Some(digit) = digit.filter(|digit| *digit < base) else {
            return false;
        };
        if !is_beyond {
            value = value
                .saturating_mul(i128::from(base))
                .saturating_add(i128::from(digit));
            is_beyond = value > limit;
        }
    }
    is_beyond
}

/// Whether bytes with the largest place first need more than 64 bits.
fn is_wide(bytes: &[u8], is_signed: bool) -> bool {
    let first = bytes.first().copied().unwrap_or(0);
    let is_negative = is_signed && first > 127;
    let filler = if is_negative { 255 } else { 0 };
    let start = bytes
        .iter()
        .position(|byte| *byte != filler)
        .unwrap_or(bytes.len());
    let rest = bytes.get(start..).unwrap_or_default();
    match rest.len() {
        0..8 => false,
        8 => rest
            .first()
            .is_some_and(|byte| (*byte > 127) != is_negative),
        _ => true,
    }
}

/// Whether JSON or TOML has a whole number beyond 64 bits outside its texts.
fn has_large_number(text: &str) -> bool {
    let mut characters = text.chars().peekable();
    let mut quote = None;
    while let Some(character) = characters.next() {
        match character {
            '\\' if quote.is_some() => {
                characters.next();
            }
            '"' | '\'' if quote.is_none() => quote = Some(character),
            _ if quote.is_some() => {
                if quote == Some(character) {
                    quote = None;
                }
            }
            '-' | '0'..='9' => {
                let mut number = String::from(character);
                while let Some(next) = characters
                    .next_if(|next| matches!(next, '0'..='9' | '.' | 'e' | 'E' | '+' | '-'))
                {
                    number.push(next);
                }
                if !number.contains(['.', 'e', 'E']) && is_large(&number, 10) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether the number of ways to choose needs more than 64 bits.
fn choices(all: i64, some: i64, is_unordered: bool) -> bool {
    if some < 0 || some > all {
        return false;
    }
    let some = if is_unordered {
        some.min(all.saturating_sub(some))
    } else {
        some
    };
    let mut ways = 1_i128;
    for step in 0..some {
        ways = ways.saturating_mul(i128::from(all.saturating_sub(step)));
        if is_unordered {
            ways = ways
                .checked_div(i128::from(step.saturating_add(1)))
                .unwrap_or(ways);
        }
        if ways > i128::from(i64::MAX) {
            return true;
        }
    }
    false
}

/// Whether one of the unsigned numbers in `data` is 2**63 or more. `None` means
/// that the format has a part this does not know.
fn unpacked(format: &str, data: &[u8]) -> Option<bool> {
    let is_little =
        format.starts_with('<') || format.starts_with('=') && cfg!(target_endian = "little");
    let mut place = 0_usize;
    let mut count = None::<usize>;
    for code in format.chars().skip(1).filter(|code| !code.is_whitespace()) {
        if let Some(digit) = code.to_digit(10) {
            let digit = usize::try_from(digit).ok()?;
            count = Some(count.unwrap_or(0).checked_mul(10)?.checked_add(digit)?);
            continue;
        }
        let size = match code {
            'x' | 'c' | 'b' | 'B' | '?' | 's' | 'p' => 1,
            'h' | 'H' | 'e' => 2,
            'i' | 'I' | 'l' | 'L' | 'f' => 4,
            'q' | 'Q' | 'd' => 8,
            _ => return None,
        };
        for _ in 0..count.take().unwrap_or(1) {
            let end = place.checked_add(size)?;
            let number = data.get(place..end)?;
            let highest = if is_little {
                number.last()
            } else {
                number.first()
            };
            if code == 'Q' && *highest? > 127 {
                return Some(true);
            }
            place = end;
        }
    }
    Some(false)
}

/// Kipferl counts these signs as letters, and Python does not. No word can
/// start with one of them, which tells them from real letters.
fn is_combining_letter(character: char) -> bool {
    !character.is_ascii()
        && character.is_alphabetic()
        && ruff_python_parser::parse_expression(character.encode_utf8(&mut [0; 4])).is_err()
}

#[cfg(test)]
mod tests {
    use super::{choices, has_large_number, is_combining_letter, is_large, is_wide, unpacked};

    #[test]
    fn a_text_is_large_only_as_a_number_beyond_64_bits() {
        for (text, base, large) in [
            ("9223372036854775807", 10, false),
            ("9223372036854775808", 10, true),
            ("-9223372036854775808", 10, false),
            ("-9223372036854775809", 10, true),
            (" 7fff_ffff_ffff_ffff ", 16, false),
            ("0xffffffffffffffff", 16, true),
            ("0xffffffffffffffff", 0, true),
            ("0b1010", 0, false),
            ("99999999999999999999 apples", 10, false),
            ("", 10, false),
        ] {
            assert_eq!(is_large(text, base), large, "{text}");
        }
    }

    #[test]
    fn leading_bytes_that_only_fill_do_not_count() {
        assert!(is_wide(&[255; 8], false));
        assert!(!is_wide(&[255; 9], true));
        assert!(is_wide(&[0, 128, 0, 0, 0, 0, 0, 0, 0], true));
        assert!(!is_wide(&[0; 20], false));
        assert!(!is_wide(&[127, 0, 0, 0, 0, 0, 0, 0], true));
        assert!(is_wide(&[128, 255, 0, 0, 0, 0, 0, 0, 0], true));
    }

    #[test]
    fn json_numbers_count_only_outside_of_texts_and_without_a_fraction() {
        assert!(has_large_number(r#"{"id": 12345678901234567890}"#));
        assert!(has_large_number("[-9223372036854775809]"));
        for text in [
            r#"{"12345678901234567890": "a \" 12345678901234567890"}"#,
            "[1e30, 12345678901234567890.5]",
            "[9223372036854775807]",
        ] {
            assert!(!has_large_number(text), "{text}");
        }
    }

    #[test]
    fn choices_and_formats_are_calculated() {
        assert!(choices(100, 50, true) && !choices(60, 30, true) && !choices(100, 99, true));
        assert!(choices(21, 21, false) && !choices(20, 20, false) && !choices(3, 5, false));
        let data = [0, 1, 255, 255, 255, 255, 255, 255, 255, 255];
        assert_eq!(unpacked(">HQ", &data), Some(true));
        assert_eq!(unpacked(">H8B", &data), Some(false));
        assert_eq!(unpacked(">2sq", &data), Some(false));
        assert_eq!(unpacked(">HQQ", &data), Some(true));
        assert_eq!(unpacked(">QQ", &data), None);
    }

    #[test]
    fn combining_signs_are_told_from_letters() {
        assert!(is_combining_letter('\u{93e}'));
        assert!(!"aäकก中".chars().any(is_combining_letter));
    }
}
