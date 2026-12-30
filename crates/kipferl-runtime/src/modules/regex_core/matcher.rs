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
/// Rounds that consume nothing stop here, at about one gigabyte of frames.
const MAX_FRAMES: usize = 1 << 25;
/// With more required rounds left than this, their exact number is forgotten.
const MANY_ROUNDS: usize = 1_000_000;
const UNSET: usize = usize::MAX;
/// Marks a round that cannot be skipped, because it already ended once.
const NO_VISIT: u64 = u64::MAX;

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

/// Text as code points, which can include lone surrogates.
impl Text for [u32] {
    fn length(&self) -> usize {
        self.len()
    }

    #[inline]
    fn at(&self, index: usize) -> Option<u32> {
        self.get(index).copied()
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
    /// Where the current round started, unless it is the last required one.
    last: usize,
    /// `Machine::visits` when the current round started.
    visits: u64,
}

impl Loop {
    const IDLE: Self = Self {
        count: 0,
        last: UNSET,
        visits: NO_VISIT,
    };

    const fn same(&self, other: &Self) -> bool {
        self.count == other.count && self.last == other.last
    }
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
        register: u32,
        value: Loop,
    },
    /// Rounds that `skip_empty_rounds` left out, up to round `round`. Each has
    /// the same choices as the round in the `length` frames below.
    Skipped {
        register: u32,
        length: u32,
        round: usize,
        /// `Machine::visits` before the choices of the round above were tried.
        visits: u64,
    },
}

// A long text can need several frames for each character.
const _: () = assert!(size_of::<Frame>() <= 32, "a frame takes four words");

/// Loop registers in frames are short. A pattern cannot have 2**32 loops.
fn short(register: usize) -> u32 {
    u32::try_from(register).unwrap_or(u32::MAX)
}

fn long(register: u32) -> usize {
    usize::try_from(register).unwrap_or(UNSET)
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
    /// How often each loop ended a round, or `seen` cut off a path that may
    /// have ended one.
    visits: Vec<u64>,
    stack: Vec<Frame>,
    steps: u32,
    remembered: Option<Remembered>,
    must_consume: bool,
    /// An empty match here is refused.
    refused: usize,
    exhausted: bool,
}

/// The matcher would need too much memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exhausted;

/// Find a match between `start` and `end`, which are character positions.
pub fn find<T: Text + ?Sized>(
    program: &Program,
    text: &T,
    start: usize,
    end: usize,
    mode: Mode,
) -> Result<Option<Found>, Exhausted> {
    let end = end.min(text.length());
    // The last position with enough characters for a match.
    let Some(last) = end
        .checked_sub(program.minimum_width)
        .filter(|&last| start <= last)
    else {
        return Ok(None);
    };
    let mut machine = Machine {
        text,
        end,
        program,
        slots: vec![UNSET; (program.group_count + 1).saturating_mul(2)],
        last_index: 0,
        loops: vec![Loop::IDLE; program.loops.len()],
        visits: vec![0; program.loops.len()],
        stack: Vec::new(),
        steps: 0,
        remembered: None,
        must_consume: mode == Mode::Full,
        refused: if mode == Mode::SearchAdvancing {
            start
        } else {
            UNSET
        },
        exhausted: false,
    };
    let found = if matches!(mode, Mode::Match | Mode::Full) {
        machine.attempt(start)
    } else {
        machine.search(start, last)
    };
    if machine.exhausted {
        return Err(Exhausted);
    }
    Ok(found)
}

impl<T: Text + ?Sized> Machine<'_, T> {
    fn search(&mut self, start: usize, last: usize) -> Option<Found> {
        let mut position = start;
        while position <= last && !self.exhausted {
            if self.program.anchored && position > 0 {
                return None;
            }
            if let Some(first) = &self.program.first {
                let allowed = |code| first.allows(code);
                while position <= last && !self.text.at(position).is_some_and(allowed) {
                    position += 1;
                }
                if position > last {
                    return None;
                }
            }
            if let Some(found) = self.attempt(position) {
                return Some(found);
            }
            position += 1;
        }
        None
    }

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
                register: short(register),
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
            // With more rounds left than characters, one round is empty. One
            // more or less of those makes no difference to success.
            let left = shape.minimum.saturating_sub(value.count);
            let count = if left > MANY_ROUNDS && left > self.end - position + 1 {
                0
            } else {
                u64::try_from(value.count.min(shape.limit)).unwrap_or(u64::MAX)
            };
            let stalled = u64::from(value.last == position);
            loops = loops.checked_shl(shape.bits).unwrap_or(0) | (count << 1) | stalled;
        }
        let state = (counter, position, loops);
        let known = if remembered.len() >= MAX_REMEMBERED {
            remembered.contains(&state)
        } else {
            !remembered.insert(state)
        };
        if known {
            for visits in &mut self.visits {
                *visits += 1;
            }
        }
        known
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
                Frame::Skipped {
                    register,
                    length,
                    round,
                    visits,
                } => self.retry_skipped(register, length, round, visits),
                undo => self.undo(undo),
            }
        }
        None
    }

    /// Complete the required rounds of a loop at once after a round that
    /// consumed nothing and changed nothing: the others would repeat it. The
    /// caller made sure that no other choice of the round led to its end,
    /// because the next round would try that choice first.
    fn skip_empty_rounds(&mut self, register: usize, minimum: usize) -> bool {
        let short_register = short(register);
        let started = |frame: &Frame| matches!(frame, Frame::Loop { register, .. } if *register == short_register);
        let Some(start) = self.stack.iter().rposition(started) else {
            return false;
        };
        let choices = self.stack.get(start + 1..).unwrap_or_default();
        let mut slots = self.slots.clone();
        let mut loops = self.loops.clone();
        let mut last_index = self.last_index;
        let mut has_choice = false;
        for frame in choices.iter().rev() {
            match *frame {
                Frame::Slot { slot, value } => {
                    if let Some(slot) = slots.get_mut(slot) {
                        *slot = value;
                    }
                }
                Frame::Loop { register, value } => {
                    if let Some(slot) = loops.get_mut(long(register)) {
                        *slot = value;
                    }
                }
                Frame::LastIndex(value) => last_index = value,
                _ => has_choice = true,
            }
        }
        let mut pairs = loops.iter().zip(&self.loops);
        if slots != self.slots
            || last_index != self.last_index
            || !pairs.all(|(before, after)| before.same(after))
        {
            return false;
        }
        if has_choice {
            let Ok(length) = u32::try_from(choices.len()) else {
                return false;
            };
            self.stack.push(Frame::Skipped {
                register: short_register,
                length,
                round: minimum,
                visits: 0,
            });
        }
        self.set_loop(
            register,
            Loop {
                count: minimum,
                last: UNSET,
                visits: NO_VISIT,
            },
        );
        true
    }

    /// Offer the choices of one skipped round, the last one first.
    fn retry_skipped(&mut self, short_register: u32, length: u32, round: usize, visits: u64) {
        let register = long(short_register);
        let (Some(&current), Some(shape), Some(&visited)) = (
            self.loops.get(register),
            self.program.loops.get(register),
            self.visits.get(register),
        ) else {
            return;
        };
        // Choices that failed before the end of their round fail in every one.
        if round <= current.count || (round < shape.minimum && visits == visited) {
            return;
        }
        let end = self.stack.len();
        let start = end - usize::try_from(length).unwrap_or(end).min(end);
        self.stack.push(Frame::Skipped {
            register: short_register,
            length,
            round: round - 1,
            visits: visited,
        });
        self.set_loop(
            register,
            Loop {
                count: round,
                last: if round < shape.minimum {
                    current.last
                } else {
                    UNSET
                },
                visits: NO_VISIT,
            },
        );
        self.stack.extend_from_within(start..end);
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
                if let Some(slot) = self.loops.get_mut(long(register)) {
                    *slot = value;
                }
            }
            Frame::Resume { .. }
            | Frame::Greedy { .. }
            | Frame::Lazy { .. }
            | Frame::Enter { .. }
            | Frame::Skipped { .. } => {}
        }
    }

    fn next_iteration(&mut self, register: usize, position: usize) {
        if let Some(current) = self.loops.get(register).copied() {
            self.set_loop(
                register,
                Loop {
                    count: current.count + 1,
                    last: position,
                    visits: NO_VISIT,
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
                    self.set_loop(*register, Loop::IDLE);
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
                    let visits = self.visits.get_mut(*register)?;
                    *visits += 1;
                    let visits = *visits;
                    if self.seen(counter, position) {
                        false
                    } else if current.last == position && self.stack.len() > MAX_FRAMES {
                        self.exhausted = true;
                        return None;
                    } else if current.count < *minimum {
                        // After skipping, this instruction runs once more.
                        if current.last != position
                            || current.visits.wrapping_add(1) != visits
                            || !self.skip_empty_rounds(*register, *minimum)
                        {
                            let count = current.count + 1;
                            let last = if count < *minimum { position } else { UNSET };
                            self.set_loop(
                                *register,
                                Loop {
                                    count,
                                    last,
                                    visits,
                                },
                            );
                            counter = *body;
                        }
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
                    if self.exhausted {
                        return None;
                    }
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
            if self.exhausted {
                return None;
            }
            if !advanced {
                (counter, position) = self.backtrack(base)?;
            }
        }
    }
}
