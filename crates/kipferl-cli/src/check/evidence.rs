//! What the source says about the condition of a known difference.
//!
//! `int(text, 16)` fails for a number over 64 bits. The source shows that for
//! `int("f" * 16, 16)`, rules it out for `int("ff", 16)`, and says nothing about
//! `int(input(), 16)`. Only the last answer leaves the reader with a question.
//!
//! A proof has to read everything that decides the result: the whole call with
//! all its arguments, and constants for what matters. Whatever this file does not
//! read, such as `*values`, leaves the question open.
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
/// Names of archives that Kipferl cannot unpack.
const ENDINGS: &[&str] = &[".tar.bz2", ".tbz2", ".tar.xz", ".txz"];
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

    /// `None` stands for a value that the source does not decide.
    fn known(met: Option<bool>) -> Self {
        met.map_or(Self::Open, Self::when)
    }
}

/// One call and what surrounds it.
#[derive(Clone, Copy)]
pub struct Site<'s, 'a> {
    pub call: &'a ExprCall,
    pub names: &'s Names<'a>,
    pub scope: usize,
    /// `random.Random.seed(generator, 2)`, where the object is an argument.
    pub is_unbound: bool,
    /// The call stands directly in the body of a class.
    pub in_class_body: bool,
    /// The file shows the text of an error of `tomllib`.
    pub shows_toml_errors: bool,
    /// Whether a module belongs to Kipferl and not to the program.
    pub is_library: &'s dyn Fn(&str) -> bool,
}

/// Decide about one call. `words` are the hints of the difference.
pub fn of_call(key: &str, name: &str, words: &[String], site: Site<'_, '_>) -> Met {
    if site.is_unbound {
        return Met::Open;
    }
    match key {
        WHOLE_NUMBERS => site.whole_number(name),
        UNSIGNED => site.unsigned(name),
        ARCHIVES => site.archive(name, words),
        ALIASES if name.starts_with("typing.get_") => site.parts_of_alias(),
        TOML_ERRORS if site.shows_toml_errors => Met::Yes,
        RELOADED => site.reload(),
        SHUFFLED => site.shuffle(),
        COMBINING_SIGNS => site.letters(),
        CHINESE_NUMERALS => match site.text() {
            // The first numerals that only Python knows are U+3405 and U+3483.
            Some(text) if text.chars().all(|sign| sign < '\u{3400}') => Met::No,
            _ => Met::Open,
        },
        NESTED_JSON if !site.has_option("indent") => Met::No,
        GROUP_CONDITIONS => match site.argument(0).and_then(|pattern| site.constant(pattern)) {
            Some(Constant::Text(pattern)) if !pattern.contains("(?(") => Met::No,
            _ => Met::Open,
        },
        CLASS_BODIES if site.in_class_body => Met::Doubtful,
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
        matches!(self, Self::Real(value)
            if value.is_finite() && (*value >= TWO_TO_63 || *value < -TWO_TO_63))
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
        // Only the smallest number divided by -1 leaves the range.
        Operator::FloorDiv if right == -1 => left.checked_neg(),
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

    /// All arguments of the call in the order of these parameters, of which only
    /// the first ones may stand without a name. `None` means that the call has
    /// something else, or hides what it passes behind `*` or `**`.
    fn arguments<const COUNT: usize>(
        &self,
        positional: usize,
        parameters: [&str; COUNT],
    ) -> Option<[Option<&'a Expr>; COUNT]> {
        let arguments = &self.call.arguments;
        if arguments.args.len() > positional || arguments.args.iter().any(Expr::is_starred_expr) {
            return None;
        }
        let mut found = [None; COUNT];
        for (place, argument) in found.iter_mut().zip(&arguments.args) {
            *place = Some(argument);
        }
        for keyword in &arguments.keywords {
            let name = keyword.arg.as_ref()?.as_str();
            let index = parameters.iter().position(|known| *known == name)?;
            let place = found.get_mut(index)?;
            if place.replace(&keyword.value).is_some() {
                return None;
            }
        }
        Some(found)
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
            "json.loads" | "json.load" => self.json(name == "json.loads"),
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

    fn json(&self, is_text: bool) -> Met {
        let Some([Some(text), number]) = self.arguments(1, ["", "parse_int"]) else {
            return Met::Open;
        };
        match number {
            None | Some(Expr::NoneLiteral(_)) => {}
            // The function gets the text of the number.
            Some(function)
                if matches!(self.resolve(function), Value::Named(name)
                    if matches!(name.as_str(), "builtins.float" | "builtins.str" | "decimal.Decimal")) =>
            {
                return Met::No;
            }
            Some(_) => return Met::Open,
        }
        match self.constant(text) {
            Some(Constant::Text(text)) if is_text => Met::known(has_large_number(&text)),
            _ => Met::Open,
        }
    }

    fn int(&self) -> Met {
        let Some([value, base]) = self.arguments(2, ["", "base"]) else {
            return Met::Open;
        };
        let Some(value) = value else {
            return Met::when(false);
        };
        let whole = match base.map(|base| self.whole(base)) {
            None => 10,
            Some(Some(base)) => base,
            Some(None) => return Met::Open,
        };
        if whole == 16 && self.is_hash(value, "hexdigest") {
            return Met::Yes;
        }
        match self.constant(value) {
            Some(Constant::Whole(_)) if base.is_none() => Met::No,
            Some(number @ Constant::Real(_)) if base.is_none() => {
                Met::when(number.is_beyond_64_bits())
            }
            Some(Constant::Text(text)) => Met::known(is_large(&text, whole)),
            // `int(digest[:15], 16)` has room for every digit.
            None if whole == 16 && self.length(value).is_some_and(|length| length <= 15) => Met::No,
            _ => Met::Open,
        }
    }

    fn bytes_as_number(&self) -> Met {
        let Some([Some(value), order, signed]) =
            self.arguments(2, ["bytes", "byteorder", "signed"])
        else {
            return Met::Open;
        };
        let is_signed = match signed {
            None => false,
            Some(Expr::BooleanLiteral(literal)) => literal.value,
            Some(_) => return Met::Open,
        };
        let is_little = match order.map(|order| self.constant(order)) {
            None => false,
            Some(Some(Constant::Text(order))) if order == "big" => false,
            Some(Some(Constant::Text(order))) if order == "little" => true,
            Some(_) => return Met::Open,
        };
        if self.is_hash(value, "digest") {
            return Met::Yes;
        }
        if let Some(Constant::Bytes(mut bytes)) = self.constant(value) {
            if is_little {
                bytes.reverse();
            }
            return Met::when(is_wide(&bytes, is_signed));
        }
        let room = if is_signed { 8 } else { 7 };
        if self.length(value).is_some_and(|length| length <= room) {
            Met::No
        } else {
            Met::Open
        }
    }

    fn unsigned(&self, name: &str) -> Met {
        let format = if name.starts_with("struct.Struct.") {
            self.format_of_receiver()
        } else {
            self.argument(0)
        };
        let Some(Constant::Text(format)) = format.and_then(|format| self.constant(format)) else {
            return Met::Open;
        };
        let is_native = !format.starts_with(['<', '>', '=', '!']);
        let is_wide = format.contains(['Q', 'N', 'P']) || is_native && format.contains('L');
        if !is_wide {
            return Met::No;
        }
        // The other functions read a part of the data, or read it later.
        let data = match name {
            "struct.unpack" => self.arguments(2, ["", ""]).and_then(|[_, data]| data),
            "struct.Struct.unpack" => self.arguments(1, [""]).and_then(|[data]| data),
            _ => None,
        };
        match data.and_then(|data| self.constant(data)) {
            Some(Constant::Bytes(data)) if !is_native => {
                unpacked(&format, &data).map_or(Met::Doubtful, Met::when)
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
            Expr::Call(call) if call.arguments.keywords.is_empty() => {
                match (self.resolve(&call.func), &*call.arguments.args) {
                    (Value::Named(name), [format]) if name == "struct.Struct" => Some(format),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn archive(&self, name: &str, words: &[String]) -> Met {
        let text = |expression| match self.constant(expression) {
            Some(Constant::Text(text)) => Some(text),
            _ => None,
        };
        match name {
            "shutil.make_archive" => {
                match self.arguments(4, ["base_name", "format", "root_dir", "base_dir"]) {
                    Some([_, Some(format), ..]) => {
                        Met::known(text(format).map(|format| words.contains(&format)))
                    }
                    _ => Met::Open,
                }
            }
            "shutil.unpack_archive" => {
                match self.arguments(3, ["filename", "extract_dir", "format"]) {
                    // Python looks into a .tar file, so its name says little.
                    Some([_, _, Some(format)]) => match text(format) {
                        Some(format) if words.contains(&format) => Met::Yes,
                        Some(format) if format == "zip" => Met::No,
                        _ => Met::Open,
                    },
                    Some([Some(file), _, None]) => match text(file) {
                        Some(file) if ENDINGS.iter().any(|ending| file.ends_with(ending)) => {
                            Met::Doubtful
                        }
                        _ => Met::Open,
                    },
                    _ => Met::Open,
                }
            }
            _ => Met::Open,
        }
    }

    fn reload(&self) -> Met {
        match self.arguments(1, ["module"]) {
            Some([Some(module)]) => match self.resolve(module) {
                Value::Named(module) if (self.is_library)(&module) => Met::Yes,
                _ => Met::Open,
            },
            _ => Met::Open,
        }
    }

    fn shuffle(&self) -> Met {
        match self.arguments(1, ["x"]) {
            Some([Some(values)]) => match self.resolve(values) {
                Value::Instance(class) if class == "builtins.list" => Met::No,
                Value::Instance(class)
                    if matches!(class.as_str(), "collections.deque" | "builtins.bytearray") =>
                {
                    Met::Yes
                }
                _ => Met::Open,
            },
            _ => Met::Open,
        }
    }

    /// `get_args(List[int])` gives nothing.
    fn parts_of_alias(&self) -> Met {
        let Some([Some(Expr::Subscript(alias))]) = self.arguments(1, ["tp"]) else {
            return Met::Open;
        };
        match self.resolve(&alias.value) {
            Value::Named(name)
                if matches!(
                    name.as_str(),
                    "typing.List" | "typing.Dict" | "builtins.list" | "builtins.dict"
                ) =>
            {
                Met::Yes
            }
            _ => Met::Open,
        }
    }

    /// The text before `.isalpha()`, if the source has it.
    fn text(&self) -> Option<String> {
        let Expr::Attribute(method) = &*self.call.func else {
            return None;
        };
        match self.constant(&method.value)? {
            Constant::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Whether `isalpha()` takes a combining sign for a letter. All other
    /// characters have to be letters, or the answer is no in both programs.
    fn letters(&self) -> Met {
        match self.text() {
            Some(text) if text.chars().all(|sign| sign < '\u{300}') => Met::No,
            Some(text)
                if text.chars().all(char::is_alphabetic)
                    && text.chars().any(is_combining_letter) =>
            {
                Met::Yes
            }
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
            match value.map(|value| self.is_default(word, value)) {
                None | Some(Some(true)) => {}
                Some(Some(false)) => return Met::Yes,
                // A value from elsewhere may still be the default.
                Some(None) => met = Met::Doubtful,
            }
        }
        met
    }

    /// Whether the value asks for what the function does anyway, or `None` if the
    /// source does not show that.
    fn is_default(&self, option: &str, value: &Expr) -> Option<bool> {
        let whole = match value {
            Expr::BooleanLiteral(literal) => Some(i64::from(literal.value)),
            _ => self.whole(value),
        };
        match option {
            "detect_types" => Some(whole? == 0),
            "version" => Some(whole? == 2),
            "autocommit" => Some(whole? == -1),
            _ if value.is_none_literal_expr() => Some(true),
            _ if value.is_tuple_expr() || whole.is_some() || self.constant(value).is_some() => {
                Some(false)
            }
            _ => None,
        }
    }

    /// The value of a name, or the expression itself.
    fn made(&self, expression: &'a Expr) -> Option<&'a Expr> {
        match expression {
            Expr::Name(_) => {
                let (value, _) = self.names.definition(expression, self.scope)?;
                Some(value)
            }
            other => Some(other),
        }
    }

    /// Whether this is `digest()` or `hexdigest()` as a whole, of a hash with a
    /// fixed length. The shortest one has 128 bits.
    fn is_hash(&self, expression: &'a Expr, digest: &str) -> bool {
        let Some(Expr::Call(call)) = self.made(expression) else {
            return false;
        };
        let Expr::Attribute(method) = &*call.func else {
            return false;
        };
        if method.attr.as_str() != digest || !call.arguments.is_empty() {
            return false;
        }
        let Some(Expr::Call(hash)) = self.made(&method.value) else {
            return false;
        };
        matches!(self.resolve(&hash.func), Value::Named(name) if matches!(
            name.as_str(),
            "hashlib.md5" | "hashlib.sha1" | "hashlib.sha224" | "hashlib.sha256"
                | "hashlib.sha384" | "hashlib.sha512"
        ))
    }

    /// The largest length that `text[2:6]` or `text[i:i + 4]` can have. Only the
    /// text or bytes of Python promise that, and not every object.
    fn length(&self, expression: &Expr) -> Option<usize> {
        let length = match expression {
            Expr::Subscript(part)
                if matches!(self.resolve(&part.value), Value::Instance(class)
                    if matches!(class.as_str(), "builtins.str" | "builtins.bytes")) =>
            {
                match &*part.slice {
                    Expr::Slice(slice) => self.length_of_slice(slice)?,
                    _ => return None,
                }
            }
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
                    && lower.is_name_expr()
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

/// Whether Python reads this text as a number that needs more than 64 bits. A
/// text that is no number fails everywhere in the same way. `None` stands for
/// rare spellings, such as digits of other scripts.
fn is_large(text: &str, base: i64) -> Option<bool> {
    let has_odd_zero = base == 0 && text.trim().trim_start_matches(['+', '-']).starts_with('0');
    if !text.is_ascii() || text.contains('_') || has_odd_zero || !matches!(base, 0 | 2..=36) {
        return None;
    }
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
    for digit in digits.chars() {
        let digit = digit.to_digit(36).map(i64::from);
        let Some(digit) = digit.filter(|digit| *digit < base) else {
            return Some(false);
        };
        if !is_beyond {
            value = value
                .saturating_mul(i128::from(base))
                .saturating_add(i128::from(digit));
            is_beyond = value > limit;
        }
    }
    Some(is_beyond)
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

/// Whether a JSON text has a whole number beyond 64 bits. `None` means that the
/// text is no JSON, so something else may fail first.
fn has_large_number(text: &str) -> Option<bool> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;
    // Every second part is a text of the document.
    let text = text.replace("\\\\", "").replace("\\\"", "");
    let numbers = text.split('"').step_by(2).flat_map(|part| {
        part.split(|sign: char| !matches!(sign, '0'..='9' | '.' | 'e' | 'E' | '+' | '-'))
    });
    let mut whole = numbers.filter(|number| !number.contains(['.', 'e', 'E']));
    Some(whole.any(|number| is_large(number, 10) == Some(true)))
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
    let mut is_beyond = false;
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
            is_beyond |= code == 'Q' && *highest? > 127;
            place = end;
        }
    }
    // Data that is left over is an error of its own.
    (place == data.len() && count.is_none()).then_some(is_beyond)
}

/// Kipferl counts these signs as letters, and Python does not. No word can
/// start with one of them, which tells them from real letters.
fn is_combining_letter(character: char) -> bool {
    !character.is_ascii()
        && character.is_alphabetic()
        // These are letters that cannot start a name.
        && !matches!(character, '\u{37a}' | '\u{e33}' | '\u{eb3}' | '\u{2e2f}' | '\u{fb50}'..='\u{ffff}')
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
            (" 7fffffffffffffff ", 16, false),
            ("0xffffffffffffffff", 16, true),
            ("99999999999999999999 apples", 10, false),
            ("", 10, false),
            ("9".repeat(400).as_str(), 10, true),
        ] {
            assert_eq!(is_large(text, base), Some(large), "{text}");
        }
        for (text, base) in [
            ("1__999999999999999999999", 10),
            ("0999", 0),
            ("\u{ff19}", 10),
            ("9", 1),
        ] {
            assert_eq!(is_large(text, base), None, "{text}");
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
        assert_eq!(
            has_large_number(r#"{"id": 12345678901234567890}"#),
            Some(true)
        );
        assert_eq!(has_large_number("[-9223372036854775809]"), Some(true));
        assert_eq!(has_large_number("[12345678901234567890"), None);
        for text in [
            r#"{"12345678901234567890": "a \" 12345678901234567890"}"#,
            r#"{"a\\": 1, "b": "\\\" 12345678901234567890"}"#,
            "[1e30, 12345678901234567890.5]",
            "[9223372036854775807]",
        ] {
            assert_eq!(has_large_number(text), Some(false), "{text}");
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
        assert_eq!(unpacked(">HQQ", &data), None);
        assert_eq!(unpacked(">QQ", &data), None);
    }

    #[test]
    fn combining_signs_are_told_from_letters() {
        assert!(is_combining_letter('\u{93e}'));
        assert!(!"aäकก中".chars().any(is_combining_letter));
    }
}
