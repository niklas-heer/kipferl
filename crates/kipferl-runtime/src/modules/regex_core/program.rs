//! Compile a parsed pattern into instructions for the matcher.

use super::parser::{
    At, Category, Error, FLAG_DOTALL, FLAG_IGNORECASE, FLAG_MULTILINE, FLAG_UNICODE, MAX_REPEAT,
    Node, Parsed, RepeatKind, SetItem, TYPE_FLAGS, Warning, parse, width,
};
use super::unicode::{extra_cases, fold, in_category, lower, unicode_case, upper};

/// A test that consumes exactly one character.
#[derive(Debug, Clone)]
pub enum Test {
    Literal(u32),
    NotLiteral(u32),
    Folded(u32),
    NotFolded(u32),
    NotNewline,
    Always,
    Set(Box<CharacterSet>),
}

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent property of a pattern set."
)]
pub struct CharacterSet {
    /// Answers for the first 256 code points, with negation applied.
    low: [bool; 256],
    /// Every written character and range, sorted and merged.
    characters: Vec<(u32, u32)>,
    /// Only the ranges, sorted and merged.
    ranges: Vec<(u32, u32)>,
    categories: Vec<Category>,
    negate: bool,
    ignore_case: bool,
    unicode: bool,
    fold_unicode: bool,
}

/// Sort ranges and join those that touch, for a binary search.
fn merged(mut ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    ranges.sort_unstable();
    ranges.dedup_by(|next, kept| {
        let joins = next.0 <= kept.1.saturating_add(1);
        if joins {
            kept.1 = kept.1.max(next.1);
        }
        joins
    });
    ranges
}

fn contains(ranges: &[(u32, u32)], code: u32) -> bool {
    let index = ranges.partition_point(|range| range.1 < code);
    ranges.get(index).is_some_and(|range| range.0 <= code)
}

impl CharacterSet {
    fn new(items: &[SetItem], negate: bool, flags: u32) -> Self {
        let ignore_case = flags & FLAG_IGNORECASE != 0;
        let fold_unicode = unicode_case(flags);
        let mut characters = Vec::new();
        let mut ranges = Vec::new();
        let mut categories = Vec::new();
        for item in items {
            match *item {
                // Titlecase letters equal neither their lower nor upper form.
                SetItem::Literal(value) if ignore_case => {
                    let value = lower(value, fold_unicode);
                    characters.push((value, value));
                }
                SetItem::Literal(value) => characters.push((value, value)),
                SetItem::Range(low, high) => {
                    characters.push((low, high));
                    ranges.push((low, high));
                }
                SetItem::Category(category) if !categories.contains(&category) => {
                    categories.push(category);
                }
                SetItem::Category(_) => {}
            }
        }
        let mut set = Self {
            low: [false; 256],
            characters: merged(characters),
            ranges: merged(ranges),
            categories,
            negate,
            ignore_case,
            unicode: flags & FLAG_UNICODE != 0,
            fold_unicode,
        };
        let mut low = [false; 256];
        for (code, answer) in (0..).zip(low.iter_mut()) {
            *answer = set.compute(code);
        }
        set.low = low;
        set
    }

    fn has(&self, code: u32) -> bool {
        contains(&self.characters, code)
            || self
                .categories
                .iter()
                .any(|&category| in_category(category, code, self.unicode))
    }

    fn compute(&self, code: u32) -> bool {
        let found = if self.ignore_case {
            let lowered = lower(code, self.fold_unicode);
            self.has(lowered)
                || self.has_range(upper(code, self.fold_unicode))
                || extra_cases(lowered, self.fold_unicode)
                    .any(|other| self.has(other) || self.has_range(upper(other, self.fold_unicode)))
        } else {
            self.has(code)
        };
        found != self.negate
    }

    /// Ranges keep their written case, so the uppercase form is tried as well.
    fn has_range(&self, code: u32) -> bool {
        contains(&self.ranges, code)
    }

    fn matches(&self, code: u32) -> bool {
        usize::try_from(code)
            .ok()
            .and_then(|index| self.low.get(index).copied())
            .unwrap_or_else(|| self.compute(code))
    }
}

impl Test {
    pub fn matches(&self, code: u32, fold_unicode: bool) -> bool {
        match self {
            Self::Literal(value) => code == *value,
            Self::NotLiteral(value) => code != *value,
            Self::Folded(value) => fold(code, fold_unicode) == *value,
            Self::NotFolded(value) => fold(code, fold_unicode) != *value,
            Self::NotNewline => code != 10,
            Self::Always => true,
            Self::Set(set) => set.matches(code),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Start,
    LineStart,
    /// The end, or just before a final newline.
    End,
    LineEnd,
    EndString,
    Boundary {
        unicode: bool,
    },
    NonBoundary {
        unicode: bool,
    },
}

#[derive(Debug, Clone)]
pub enum Instruction {
    One(Test),
    At(Position),
    Save(usize),
    Jump(usize),
    /// Try the first target, then the second.
    Split(usize, usize),
    /// Repeat a single-character test without a loop register.
    RepeatOne {
        test: Test,
        minimum: usize,
        maximum: usize,
        lazy: bool,
    },
    LoopStart(usize),
    LoopNext {
        register: usize,
        minimum: usize,
        maximum: usize,
        lazy: bool,
        body: usize,
        exit: usize,
    },
    Reference {
        group: usize,
        ignore_case: bool,
        fold_unicode: bool,
    },
    Conditional {
        group: usize,
        otherwise: usize,
    },
    Look {
        behind: usize,
        negate: bool,
        next: usize,
    },
    Atomic {
        next: usize,
    },
    /// The end of a lookaround or atomic group.
    SubEnd,
    Match,
}

#[derive(Debug, Clone, Copy)]
pub struct LoopShape {
    pub minimum: usize,
    /// Later passes behave the same, so the matcher counts no further when it
    /// remembers failed states. The count then needs this many bits.
    pub limit: usize,
    pub bits: u32,
}

#[derive(Debug)]
pub struct Program {
    pub instructions: Vec<Instruction>,
    pub flags: u32,
    pub group_count: usize,
    pub names: Vec<(String, usize)>,
    pub loops: Vec<LoopShape>,
    /// Whether the outcome depends only on position and loop state.
    pub can_remember: bool,
    /// The characters a match can start with, unless it can be empty.
    pub first: Option<FirstCharacters>,
    /// No match is shorter than this.
    pub minimum_width: usize,
    /// The pattern can only match at the beginning of the text.
    pub anchored: bool,
    pub fold_unicode: bool,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone)]
pub struct FirstCharacters {
    low: [bool; 256],
    high: bool,
}

impl FirstCharacters {
    pub fn allows(&self, code: u32) -> bool {
        usize::try_from(code)
            .ok()
            .and_then(|index| self.low.get(index).copied())
            .unwrap_or(self.high)
    }

    fn add(&mut self, test: &Test, fold_unicode: bool) {
        for (code, allowed) in (0..).zip(self.low.iter_mut()) {
            *allowed = *allowed || test.matches(code, fold_unicode);
        }
        self.high = self.high
            || match test {
                Test::Literal(value) => *value > 0xff,
                _ => true,
            };
    }
}

struct Compiler<'a> {
    instructions: Vec<Instruction>,
    loops: Vec<LoopShape>,
    widths: &'a [Option<(u64, u64)>],
    can_remember: bool,
}

pub fn compile(characters: &[u32], is_text: bool, flags: u32) -> Result<Program, Error> {
    let parsed = parse(characters, is_text, flags)?;
    let mut compiler = Compiler {
        instructions: Vec::new(),
        loops: Vec::new(),
        widths: &parsed.widths,
        can_remember: true,
    };
    compiler.sequence(&parsed.nodes, parsed.flags)?;
    compiler.emit(Instruction::Match);
    let Compiler {
        instructions,
        loops,
        can_remember,
        ..
    } = compiler;
    let bits = loops
        .iter()
        .fold(0_u32, |total, shape| total.saturating_add(shape.bits));
    Ok(Program {
        first: first_characters(&parsed),
        minimum_width: usize::try_from(width(&parsed.nodes, &parsed.widths).0)
            .unwrap_or(usize::MAX),
        anchored: is_anchored(&parsed.nodes, parsed.flags),
        fold_unicode: unicode_case(parsed.flags),
        instructions,
        can_remember: can_remember && bits <= u64::BITS,
        loops,
        flags: parsed.flags,
        group_count: parsed.group_count,
        names: parsed.names,
        warnings: parsed.warnings,
    })
}

const fn combine_flags(flags: u32, add: u32, remove: u32) -> u32 {
    let base = if add & TYPE_FLAGS != 0 {
        flags & !TYPE_FLAGS
    } else {
        flags
    };
    (base | add) & !remove
}

/// The single-character test for a node, when it always consumes one.
fn single_test(node: &Node, flags: u32) -> Option<Test> {
    let ignore_case = flags & FLAG_IGNORECASE != 0;
    let fold_unicode = unicode_case(flags);
    let has_case = |value: u32| {
        ignore_case
            && (lower(value, fold_unicode) != upper(value, fold_unicode)
                || extra_cases(value, fold_unicode).next().is_some())
    };
    Some(match node {
        Node::Literal(value) if has_case(*value) => Test::Folded(fold(*value, fold_unicode)),
        Node::Literal(value) => Test::Literal(*value),
        Node::NotLiteral(value) if has_case(*value) => Test::NotFolded(fold(*value, fold_unicode)),
        Node::NotLiteral(value) => Test::NotLiteral(*value),
        Node::Any if flags & FLAG_DOTALL != 0 => Test::Always,
        Node::Any => Test::NotNewline,
        Node::In { negate, items } => Test::Set(Box::new(CharacterSet::new(items, *negate, flags))),
        Node::Group {
            capture: None,
            add_flags,
            remove_flags,
            body,
        } => match body.as_slice() {
            [single] => {
                return single_test(single, combine_flags(flags, *add_flags, *remove_flags));
            }
            _ => return None,
        },
        Node::Branch(branches) => {
            let mut combined = Vec::new();
            for branch in branches {
                match branch.as_slice() {
                    [Node::Literal(value)] => combined.push(SetItem::Literal(*value)),
                    [
                        Node::In {
                            negate: false,
                            items,
                        },
                    ] => combined.extend_from_slice(items),
                    _ => return None,
                }
            }
            Test::Set(Box::new(CharacterSet::new(&combined, false, flags)))
        }
        _ => return None,
    })
}

fn is_anchored(nodes: &[Node], flags: u32) -> bool {
    match nodes.first() {
        Some(Node::At(At::BeginningString)) => true,
        Some(Node::At(At::Beginning)) => flags & FLAG_MULTILINE == 0,
        Some(Node::Group {
            add_flags,
            remove_flags,
            body,
            ..
        }) => is_anchored(body, combine_flags(flags, *add_flags, *remove_flags)),
        _ => false,
    }
}

fn first_characters(parsed: &Parsed) -> Option<FirstCharacters> {
    let mut first = FirstCharacters {
        low: [false; 256],
        high: false,
    };
    collect_first(&parsed.nodes, parsed.flags, &mut first).then_some(first)
}

/// Add every possible first character. False means the sequence may be empty.
fn collect_first(nodes: &[Node], flags: u32, first: &mut FirstCharacters) -> bool {
    for node in nodes {
        if let Some(test) = single_test(node, flags) {
            first.add(&test, unicode_case(flags));
            return true;
        }
        let consumed = match node {
            Node::At(_) | Node::Look { .. } => continue,
            Node::Group {
                add_flags,
                remove_flags,
                body,
                ..
            } => {
                let flags = combine_flags(flags, *add_flags, *remove_flags);
                collect_first(body, flags, first)
            }
            Node::Atomic(body) => collect_first(body, flags, first),
            Node::Repeat { minimum, body, .. } => collect_first(body, flags, first) && *minimum > 0,
            Node::Branch(branches) => {
                // Every branch has to be visited, also after an empty one.
                let mut all = true;
                for branch in branches {
                    all &= collect_first(branch, flags, first);
                }
                all
            }
            _ => {
                // A reference or conditional can start with anything.
                first.low = [true; 256];
                first.high = true;
                return false;
            }
        };
        if consumed {
            return true;
        }
    }
    false
}

fn repeat_count(count: u32) -> usize {
    if count == MAX_REPEAT {
        usize::MAX
    } else {
        usize::try_from(count).unwrap_or(usize::MAX)
    }
}

impl Compiler<'_> {
    fn emit(&mut self, instruction: Instruction) -> usize {
        let index = self.instructions.len();
        self.instructions.push(instruction);
        index
    }

    const fn here(&self) -> usize {
        self.instructions.len()
    }

    fn replace(&mut self, index: usize, instruction: Instruction) {
        if let Some(slot) = self.instructions.get_mut(index) {
            *slot = instruction;
        }
    }

    fn sequence(&mut self, nodes: &[Node], flags: u32) -> Result<(), Error> {
        for node in nodes {
            self.node(node, flags)?;
        }
        Ok(())
    }

    fn node(&mut self, node: &Node, flags: u32) -> Result<(), Error> {
        if let Some(test) = single_test(node, flags) {
            self.emit(Instruction::One(test));
            return Ok(());
        }
        match node {
            Node::At(position) => self.position(*position, flags),
            Node::Branch(branches) => self.branch(branches, flags)?,
            Node::Group {
                capture,
                add_flags,
                remove_flags,
                body,
            } => {
                let flags = combine_flags(flags, *add_flags, *remove_flags);
                let slot = capture.map(|group| group.saturating_mul(2));
                if let Some(slot) = slot {
                    self.emit(Instruction::Save(slot));
                }
                self.sequence(body, flags)?;
                if let Some(slot) = slot {
                    self.emit(Instruction::Save(slot.saturating_add(1)));
                }
            }
            Node::Atomic(body) => {
                let start = self.emit(Instruction::SubEnd);
                self.sequence(body, flags)?;
                self.emit(Instruction::SubEnd);
                let next = self.here();
                self.replace(start, Instruction::Atomic { next });
            }
            Node::Repeat {
                kind: RepeatKind::Possessive,
                minimum,
                maximum,
                body,
            } => {
                self.possessive(*minimum, *maximum, body, flags)?;
            }
            Node::Repeat {
                kind,
                minimum,
                maximum,
                body,
            } => self.repeat(*kind == RepeatKind::Lazy, *minimum, *maximum, body, flags)?,
            Node::Reference(group) => {
                self.can_remember = false;
                self.emit(Instruction::Reference {
                    group: *group,
                    ignore_case: flags & FLAG_IGNORECASE != 0,
                    fold_unicode: unicode_case(flags),
                });
            }
            Node::Conditional { group, yes, no } => {
                self.can_remember = false;
                let start = self.emit(Instruction::SubEnd);
                self.sequence(yes, flags)?;
                let end_of_yes = self.emit(Instruction::SubEnd);
                let otherwise = self.here();
                self.replace(
                    start,
                    Instruction::Conditional {
                        group: *group,
                        otherwise,
                    },
                );
                self.sequence(no, flags)?;
                let next = self.here();
                self.replace(end_of_yes, Instruction::Jump(next));
            }
            Node::Look {
                behind,
                negate,
                body,
            } => {
                let behind = if *behind {
                    self.look_behind_width(body)?
                } else {
                    0
                };
                let start = self.emit(Instruction::SubEnd);
                self.sequence(body, flags)?;
                self.emit(Instruction::SubEnd);
                let next = self.here();
                self.replace(
                    start,
                    Instruction::Look {
                        behind,
                        negate: *negate,
                        next,
                    },
                );
            }
            Node::Literal(_) | Node::NotLiteral(_) | Node::Any | Node::In { .. } => {}
        }
        Ok(())
    }

    fn possessive(
        &mut self,
        minimum: u32,
        maximum: u32,
        body: &[Node],
        flags: u32,
    ) -> Result<(), Error> {
        let start = self.emit(Instruction::SubEnd);
        // Every round is final, not only the whole repeat.
        let simple = matches!(body, [node] if single_test(node, flags).is_some());
        if simple {
            self.repeat(false, minimum, maximum, body, flags)?;
        } else {
            let round = [Node::Atomic(body.to_vec())];
            self.repeat(false, minimum, maximum, &round, flags)?;
        }
        self.emit(Instruction::SubEnd);
        let next = self.here();
        self.replace(start, Instruction::Atomic { next });
        Ok(())
    }

    fn look_behind_width(&self, body: &[Node]) -> Result<usize, Error> {
        let (low, high) = width(body, self.widths);
        let message = if low != high {
            "look-behind requires fixed-width pattern"
        } else if low > u64::from(u32::MAX) {
            "looks too much behind"
        } else {
            return Ok(usize::try_from(low).unwrap_or(usize::MAX));
        };
        Err(Error::Pattern {
            message: message.to_owned(),
            position: None,
        })
    }

    fn position(&mut self, position: At, flags: u32) {
        let multiline = flags & FLAG_MULTILINE != 0;
        let unicode = flags & FLAG_UNICODE != 0;
        self.emit(Instruction::At(match position {
            At::Beginning if multiline => Position::LineStart,
            At::Beginning | At::BeginningString => Position::Start,
            At::End if multiline => Position::LineEnd,
            At::End => Position::End,
            At::EndString => Position::EndString,
            At::Boundary => Position::Boundary { unicode },
            At::NonBoundary => Position::NonBoundary { unicode },
        }));
    }

    fn branch(&mut self, branches: &[Vec<Node>], flags: u32) -> Result<(), Error> {
        let mut jumps = Vec::new();
        let last = branches.len().saturating_sub(1);
        for (index, branch) in branches.iter().enumerate() {
            if index == last {
                self.sequence(branch, flags)?;
                break;
            }
            let split = self.emit(Instruction::SubEnd);
            self.sequence(branch, flags)?;
            jumps.push(self.emit(Instruction::SubEnd));
            let next = self.here();
            self.replace(split, Instruction::Split(split.saturating_add(1), next));
        }
        let end = self.here();
        for jump in jumps {
            self.replace(jump, Instruction::Jump(end));
        }
        Ok(())
    }

    fn repeat(
        &mut self,
        lazy: bool,
        minimum: u32,
        maximum: u32,
        body: &[Node],
        flags: u32,
    ) -> Result<(), Error> {
        let minimum = repeat_count(minimum);
        let maximum = repeat_count(maximum);
        if let [single] = body
            && let Some(test) = single_test(single, flags)
        {
            self.emit(Instruction::RepeatOne {
                test,
                minimum,
                maximum,
                lazy,
            });
            return Ok(());
        }
        let register = self.loops.len();
        // Past the minimum, an unbounded loop behaves the same on every pass.
        let limit = if maximum == usize::MAX {
            minimum
        } else {
            maximum
        };
        self.loops.push(LoopShape {
            minimum,
            limit,
            bits: usize::BITS
                .saturating_sub(limit.leading_zeros())
                .saturating_add(1),
        });
        self.emit(Instruction::LoopStart(register));
        let next = self.emit(Instruction::SubEnd);
        self.sequence(body, flags)?;
        self.emit(Instruction::Jump(next));
        let exit = self.here();
        self.replace(
            next,
            Instruction::LoopNext {
                register,
                minimum,
                maximum,
                lazy,
                body: next.saturating_add(1),
                exit,
            },
        );
        Ok(())
    }
}
