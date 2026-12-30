//! The backtracking matcher.
#![expect(
    clippy::arithmetic_side_effects,
    reason = "Positions never exceed the text length, a slice length of at most isize::MAX; they are decremented only after a comparison with a lower bound, and counters advance at most once per consumed character or instruction"
)]

use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};

use super::program::{Instruction, Position, Program, Test};
use super::unicode::{fold, is_word};

/// Backtracking steps before failed states are remembered.
const REMEMBER_AFTER: u32 = 20_000;
/// Remembered states are bounded so that memory use stays below about 70 MB.
const MAX_REMEMBERED: usize = 2_000_000;
const UNSET: usize = usize::MAX;

/// Random access to the characters of the searched text.
pub trait Text {
    fn length(&self) -> usize;
    fn at(&self, index: usize) -> Option<u32>;
}

/// Bytes, or text that contains only ASCII.
impl Text for [u8] {
    fn length(&self) -> usize {
        self.len()
    }

    #[inline]
    fn at(&self, index: usize) -> Option<u32> {
        self.get(index).copied().map(u32::from)
    }
}

impl Text for [char] {
    fn length(&self) -> usize {
        self.len()
    }

    #[inline]
    fn at(&self, index: usize) -> Option<u32> {
        self.get(index).copied().map(u32::from)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Match at the starting position only.
    Match,
    /// Match at the starting position and consume everything.
    Full,
    Search,
    /// Search, but refuse an empty match at the starting position.
    SearchAdvancing,
}

/// Spans of the whole match and its groups, in characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub spans: Vec<Option<(usize, usize)>>,
    pub last_index: Option<usize>,
}

impl Found {
    pub fn whole(&self) -> (usize, usize) {
        self.spans.first().copied().flatten().unwrap_or((0, 0))
    }
}

#[derive(Debug, Clone, Copy)]
struct Loop {
    count: usize,
    last: usize,
}

#[derive(Debug, Clone, Copy)]
enum Frame {
    Resume {
        counter: usize,
        position: usize,
    },
    Greedy {
        counter: usize,
        low: usize,
        high: usize,
    },
    Lazy {
        counter: usize,
        position: usize,
        count: usize,
    },
    /// Start another iteration of a lazy loop after its exit failed.
    Enter {
        register: usize,
        body: usize,
        position: usize,
    },
    Slot {
        slot: usize,
        value: usize,
    },
    LastIndex(usize),
    Loop {
        register: usize,
        value: Loop,
    },
}

/// Multiplicative hashing: the keys are small integers, not attacker-chosen
/// strings, and the table size is bounded.
#[derive(Default)]
struct StateHasher(u64);

impl Hasher for StateHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        let mixed = (self.0 ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 29);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(u64::try_from(value).unwrap_or(u64::MAX));
    }
}

type Remembered = HashSet<(usize, usize, u64), BuildHasherDefault<StateHasher>>;

struct Machine<'a, T: Text + ?Sized> {
    text: &'a T,
    end: usize,
    program: &'a Program,
    slots: Vec<usize>,
    last_index: usize,
    loops: Vec<Loop>,
    stack: Vec<Frame>,
    steps: u32,
    remembered: Option<Remembered>,
    must_consume: bool,
    /// An empty match here is refused.
    refused: usize,
}

/// Find a match between `start` and `end`, which are character positions.
pub fn find<T: Text + ?Sized>(
    program: &Program,
    text: &T,
    start: usize,
    end: usize,
    mode: Mode,
) -> Option<Found> {
    let end = end.min(text.length());
    if start > end {
        return None;
    }
    let mut machine = Machine {
        text,
        end,
        program,
        slots: vec![UNSET; (program.group_count + 1).saturating_mul(2)],
        last_index: 0,
        loops: vec![
            Loop {
                count: 0,
                last: UNSET
            };
            program.loops.len()
        ],
        stack: Vec::new(),
        steps: 0,
        remembered: None,
        must_consume: mode == Mode::Full,
        refused: if mode == Mode::SearchAdvancing {
            start
        } else {
            UNSET
        },
    };
    if matches!(mode, Mode::Match | Mode::Full) {
        return machine.attempt(start);
    }
    let mut position = start;
    loop {
        if program.anchored && position > 0 {
            return None;
        }
        if let Some(first) = &program.first {
            while position < end && !text.at(position).is_some_and(|code| first.allows(code)) {
                position += 1;
            }
            if position == end {
                return None;
            }
        }
        if let Some(found) = machine.attempt(position) {
            return Some(found);
        }
        if position == end {
            return None;
        }
        position += 1;
    }
}

impl<T: Text + ?Sized> Machine<'_, T> {
    fn attempt(&mut self, start: usize) -> Option<Found> {
        self.slots.fill(UNSET);
        self.last_index = 0;
        let end = self.run(0, start)?;
        self.stack.clear();
        if let Some([first, second]) = self.slots.first_chunk_mut::<2>() {
            *first = start;
            *second = end;
        }
        Some(Found {
            spans: self
                .slots
                .chunks_exact(2)
                .map(|pair| match pair {
                    [start, end] if *start != UNSET && *end != UNSET => Some((*start, *end)),
                    _ => None,
                })
                .collect(),
            last_index: (self.last_index != 0).then_some(self.last_index),
        })
    }

    fn slot(&self, index: usize) -> usize {
        self.slots.get(index).copied().unwrap_or(UNSET)
    }

    fn set_slot(&mut self, index: usize, position: usize) {
        if let Some(slot) = self.slots.get_mut(index) {
            self.stack.push(Frame::Slot {
                slot: index,
                value: *slot,
            });
            *slot = position;
        }
    }

    fn set_loop(&mut self, register: usize, value: Loop) {
        if let Some(slot) = self.loops.get_mut(register) {
            self.stack.push(Frame::Loop {
                register,
                value: *slot,
            });
            *slot = value;
        }
    }

    fn group(&self, group: usize) -> Option<(usize, usize)> {
        let start = self.slot(group.saturating_mul(2));
        let end = self.slot(group.saturating_mul(2).saturating_add(1));
        (start != UNSET && end != UNSET && start <= end).then_some((start, end))
    }

    /// Count consecutive matches of one test, up to `maximum`.
    fn count_run(&self, test: &Test, position: usize, maximum: usize) -> usize {
        let limit = (self.end - position).min(maximum);
        if matches!(test, Test::Always) {
            return limit;
        }
        let fold_unicode = self.program.fold_unicode;
        let mut count = 0;
        while count < limit
            && self
                .text
                .at(position + count)
                .is_some_and(|code| test.matches(code, fold_unicode))
        {
            count += 1;
        }
        count
    }

    fn character(&self, position: usize) -> Option<u32> {
        if position < self.end {
            self.text.at(position)
        } else {
            None
        }
    }

    fn is_word_at(&self, position: usize, unicode: bool) -> bool {
        self.character(position)
            .is_some_and(|code| is_word(code, unicode))
    }

    fn is_boundary(&self, position: usize, unicode: bool) -> bool {
        let before = position > 0 && self.is_word_at(position - 1, unicode);
        before != self.is_word_at(position, unicode)
    }

    fn holds(&self, condition: Position, position: usize) -> bool {
        match condition {
            Position::Start => position == 0,
            Position::LineStart => position == 0 || self.text.at(position - 1) == Some(10),
            Position::End => {
                position == self.end
                    || (position + 1 == self.end && self.text.at(position) == Some(10))
            }
            Position::LineEnd => position == self.end || self.text.at(position) == Some(10),
            Position::EndString => position == self.end,
            Position::Boundary { unicode } => self.end > 0 && self.is_boundary(position, unicode),
            Position::NonBoundary { unicode } => {
                self.end > 0 && !self.is_boundary(position, unicode)
            }
        }
    }

    /// Whether this state already failed. A state seen before cannot succeed:
    /// the first visit explored it completely before backtracking past it.
    fn seen(&mut self, counter: usize, position: usize) -> bool {
        let Some(remembered) = &mut self.remembered else {
            return false;
        };
        let mut loops: u64 = 0;
        for (value, shape) in self.loops.iter().zip(&self.program.loops) {
            let count = u64::try_from(value.count.min(shape.limit)).unwrap_or(u64::MAX);
            let stalled = u64::from(value.last == position);
            loops = loops.checked_shl(shape.bits).unwrap_or(0) | (count << 1) | stalled;
        }
        let state = (counter, position, loops);
        if remembered.len() >= MAX_REMEMBERED {
            return remembered.contains(&state);
        }
        !remembered.insert(state)
    }

    /// Undo everything down to `base` until a choice can be retried.
    fn backtrack(&mut self, base: usize) -> Option<(usize, usize)> {
        self.steps = self.steps.saturating_add(1);
        if self.steps == REMEMBER_AFTER && self.program.can_remember {
            self.remembered = Some(Remembered::default());
        }
        while self.stack.len() > base {
            match self.stack.pop()? {
                Frame::Resume { counter, position } => return Some((counter, position)),
                Frame::Greedy { counter, low, high } => {
                    let high = high - 1;
                    if high > low {
                        self.stack.push(Frame::Greedy { counter, low, high });
                    }
                    return Some((counter, high));
                }
                Frame::Lazy {
                    counter,
                    position,
                    count,
                } => {
                    let Some(Instruction::RepeatOne { test, maximum, .. }) =
                        self.program.instructions.get(counter)
                    else {
                        continue;
                    };
                    if count < *maximum
                        && self
                            .character(position)
                            .is_some_and(|code| test.matches(code, self.program.fold_unicode))
                    {
                        self.stack.push(Frame::Lazy {
                            counter,
                            position: position + 1,
                            count: count + 1,
                        });
                        return Some((counter + 1, position + 1));
                    }
                }
                Frame::Enter {
                    register,
                    body,
                    position,
                } => {
                    self.next_iteration(register, position);
                    return Some((body, position));
                }
                undo => self.undo(undo),
            }
        }
        None
    }

    fn undo(&mut self, frame: Frame) {
        match frame {
            Frame::Slot { slot, value } => {
                if let Some(slot) = self.slots.get_mut(slot) {
                    *slot = value;
                }
            }
            Frame::LastIndex(value) => self.last_index = value,
            Frame::Loop { register, value } => {
                if let Some(slot) = self.loops.get_mut(register) {
                    *slot = value;
                }
            }
            Frame::Resume { .. }
            | Frame::Greedy { .. }
            | Frame::Lazy { .. }
            | Frame::Enter { .. } => {}
        }
    }

    fn next_iteration(&mut self, register: usize, position: usize) {
        if let Some(current) = self.loops.get(register).copied() {
            self.set_loop(
                register,
                Loop {
                    count: current.count + 1,
                    last: position,
                },
            );
        }
    }

    /// Run a lookaround or atomic body. On success its choices are discarded,
    /// but its captures stay undoable for the surrounding match.
    fn run_nested(&mut self, counter: usize, position: usize) -> Option<usize> {
        let base = self.stack.len();
        // A nested success may be followed by an outer failure, so states of
        // the body must not be remembered beyond this run.
        let outer = self
            .remembered
            .is_some()
            .then(|| self.remembered.replace(Remembered::default()));
        let result = self.run(counter, position);
        if let Some(outer) = outer {
            self.remembered = outer;
        } else {
            self.remembered = None;
            if self.steps >= REMEMBER_AFTER && self.program.can_remember {
                self.remembered = Some(Remembered::default());
            }
        }
        if result.is_some() {
            let mut kept = base;
            for index in base..self.stack.len() {
                let Some(&frame) = self.stack.get(index) else {
                    break;
                };
                if matches!(
                    frame,
                    Frame::Slot { .. } | Frame::LastIndex(_) | Frame::Loop { .. }
                ) {
                    if let Some(slot) = self.stack.get_mut(kept) {
                        *slot = frame;
                    }
                    kept += 1;
                }
            }
            self.stack.truncate(kept);
        }
        result
    }

    fn unwind(&mut self, base: usize) {
        while self.stack.len() > base
            && let Some(frame) = self.stack.pop()
        {
            self.undo(frame);
        }
    }

    /// Execute instructions until `Match` or `SubEnd`, returning the position.
    #[expect(
        clippy::too_many_lines,
        reason = "One dispatch loop keeps every instruction's control flow in a single place"
    )]
    fn run(&mut self, mut counter: usize, mut position: usize) -> Option<usize> {
        let base = self.stack.len();
        let program = self.program;
        loop {
            let advanced = match program.instructions.get(counter)? {
                Instruction::One(test) => {
                    if self
                        .character(position)
                        .is_some_and(|code| test.matches(code, program.fold_unicode))
                    {
                        position += 1;
                        counter += 1;
                        true
                    } else {
                        false
                    }
                }
                Instruction::At(condition) => {
                    counter += 1;
                    self.holds(*condition, position)
                }
                Instruction::Save(slot) => {
                    self.set_slot(*slot, position);
                    if slot % 2 == 1 {
                        self.stack.push(Frame::LastIndex(self.last_index));
                        self.last_index = slot / 2;
                    }
                    counter += 1;
                    true
                }
                Instruction::Jump(target) => {
                    counter = *target;
                    true
                }
                Instruction::Split(first, second) => {
                    if self.seen(counter, position) {
                        false
                    } else {
                        self.stack.push(Frame::Resume {
                            counter: *second,
                            position,
                        });
                        counter = *first;
                        true
                    }
                }
                Instruction::RepeatOne {
                    test,
                    minimum,
                    maximum,
                    lazy,
                } => {
                    if self.seen(counter, position) {
                        false
                    } else {
                        let wanted = if *lazy { *minimum } else { *maximum };
                        let count = self.count_run(test, position, wanted);
                        if count < *minimum {
                            false
                        } else {
                            if *lazy {
                                self.stack.push(Frame::Lazy {
                                    counter,
                                    position: position + count,
                                    count,
                                });
                            } else if count > *minimum {
                                self.stack.push(Frame::Greedy {
                                    counter: counter + 1,
                                    low: position + minimum,
                                    high: position + count,
                                });
                            }
                            position += count;
                            counter += 1;
                            true
                        }
                    }
                }
                Instruction::LoopStart(register) => {
                    self.set_loop(
                        *register,
                        Loop {
                            count: 0,
                            last: UNSET,
                        },
                    );
                    counter += 1;
                    true
                }
                Instruction::LoopNext {
                    register,
                    minimum,
                    maximum,
                    lazy,
                    body,
                    exit,
                } => {
                    let current = self.loops.get(*register).copied()?;
                    if self.seen(counter, position) {
                        false
                    } else if current.count < *minimum {
                        self.set_loop(
                            *register,
                            Loop {
                                count: current.count + 1,
                                last: current.last,
                            },
                        );
                        counter = *body;
                        true
                    } else {
                        // An iteration that consumed nothing ends the loop.
                        let again = current.count < *maximum && position != current.last;
                        if !again {
                            counter = *exit;
                        } else if *lazy {
                            self.stack.push(Frame::Enter {
                                register: *register,
                                body: *body,
                                position,
                            });
                            counter = *exit;
                        } else {
                            self.stack.push(Frame::Resume {
                                counter: *exit,
                                position,
                            });
                            self.next_iteration(*register, position);
                            counter = *body;
                        }
                        true
                    }
                }
                Instruction::Reference {
                    group,
                    ignore_case,
                    fold_unicode,
                } => {
                    counter += 1;
                    if let Some((start, end)) = self.group(*group)
                        && end - start <= self.end - position
                        && (0..end - start).all(|offset| {
                            let left = self.text.at(start + offset);
                            let right = self.text.at(position + offset);
                            left == right
                                || (*ignore_case
                                    && left.map(|code| fold(code, *fold_unicode))
                                        == right.map(|code| fold(code, *fold_unicode)))
                        })
                    {
                        position += end - start;
                        true
                    } else {
                        false
                    }
                }
                Instruction::Conditional { group, otherwise } => {
                    counter = if self.group(*group).is_some() {
                        counter + 1
                    } else {
                        *otherwise
                    };
                    true
                }
                Instruction::Look {
                    behind,
                    negate,
                    next,
                } => {
                    let before = self.stack.len();
                    let found = position
                        .checked_sub(*behind)
                        .and_then(|start| self.run_nested(counter + 1, start))
                        .is_some();
                    if *negate && found {
                        self.unwind(before);
                    }
                    counter = *next;
                    found != *negate
                }
                Instruction::Atomic { next } => {
                    let next = *next;
                    let end = self.run_nested(counter + 1, position);
                    if let Some(end) = end {
                        position = end;
                        counter = next;
                    }
                    end.is_some()
                }
                Instruction::SubEnd => return Some(position),
                Instruction::Match => {
                    if (self.must_consume && position != self.end) || position == self.refused {
                        false
                    } else {
                        return Some(position);
                    }
                }
            };
            if !advanced {
                (counter, position) = self.backtrack(base)?;
            }
        }
    }
}
