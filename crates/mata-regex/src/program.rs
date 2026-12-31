//! Patterns as states and edges, and how a syntax tree is compiled into them.
//!
//! The tree is compiled from its end to its start. An instruction reads one byte and goes on at another instruction, or
//! it goes on at two others without reading. The instructions that follow are there first, so equal instructions can be
//! stored once, and branches share their common ends.
//!
//! The states of the automaton are the start and every place that follows a byte. A state has the edges of all
//! instructions that are reached from it without reading. If the epsilon edges stay, every instruction is a state.

use std::mem;
use std::range::RangeInclusive;
use std::str::FromStr;

use indexmap::IndexSet;
use mata_core::delta::Post;
use mata_core::{Interval, IntervalNfa, Nfa, State, Symbol, Transition};
use mata_types::ids::OptionalState;
use regex_syntax::utf8::{Utf8Range, Utf8Sequence};
use rustc_hash::FxBuildHasher;
use thiserror::Error;

use crate::parser::{SyntaxError, parse};
use crate::tree::{Node, NodeId, Tree};

/// The part of the memory budget that one instruction uses up, as in RE2.
const BYTES_PER_INSTRUCTION: usize = 12;

/// The most instructions, whatever the budget is.
const MAX_INSTRUCTIONS: usize = 1 << 24;

/// An edge that reads one byte out of a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByteEdge {
    /// The state it leaves.
    pub source: State,
    /// The bytes it reads.
    pub bytes: RangeInclusive<u8>,
    /// The state it enters.
    pub target: State,
}

/// An edge that reads nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EpsilonEdge {
    /// The state it leaves.
    pub source: State,
    /// The state it enters.
    pub target: State,
}

/// How a pattern and the words it matches are encoded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// Every byte is one character, U+0000 to U+00FF. This is the default.
    #[default]
    Latin1,
    /// A character takes one to four bytes. This is the encoding of a `&str`, so patterns with letters outside of ASCII
    /// need it.
    Utf8,
}

/// How to turn a pattern into a [`RegexProgram`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegexOptions {
    /// The encoding of the pattern and of the words, [`Latin1`](Encoding::Latin1) by default.
    pub encoding: Encoding,
    /// Whether the epsilon edges of the construction stay instead of being removed. Off by default.
    pub keeps_epsilon: bool,
    /// The approximate number of bytes that the program may take before its epsilon edges are removed.
    pub max_mem: usize,
    /// The most transitions of the result, where an edge over a range of bytes counts once per byte.
    ///
    /// Without epsilon edges their number can grow with the square of the length of the pattern, as in `(?:.?){1000}`.
    pub max_transitions: usize,
}

impl RegexOptions {
    /// The default of [`max_mem`](RegexOptions::max_mem), 8 MiB.
    pub const DEFAULT_MAX_MEM: usize = 8 << 20;

    /// The default of [`max_transitions`](RegexOptions::max_transitions).
    pub const DEFAULT_MAX_TRANSITIONS: usize = 10_000_000;
}

impl Default for RegexOptions {
    fn default() -> RegexOptions {
        RegexOptions {
            encoding: Encoding::default(),
            keeps_epsilon: false,
            max_mem: RegexOptions::DEFAULT_MAX_MEM,
            max_transitions: RegexOptions::DEFAULT_MAX_TRANSITIONS,
        }
    }
}

/// Why a pattern has no [`RegexProgram`].
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RegexError {
    /// The pattern is not a regular expression.
    #[error("Error parsing '{pattern}': {error}")]
    Syntax {
        /// The whole pattern.
        pattern: String,
        /// What is wrong with it.
        #[source]
        error: SyntaxError,
    },
    /// The program would exceed [`max_mem`](RegexOptions::max_mem).
    #[error("Error compiling the regular expression: it exceeds the memory budget")]
    MemoryBudget,
    /// The result would exceed [`max_transitions`](RegexOptions::max_transitions).
    #[error("Error compiling the regular expression: it exceeds the limit on transitions")]
    TransitionLimit,
}

/// The states and edges of the automaton of a pattern.
///
/// Without epsilon edges, every state lies on a path from the initial to a final state. The only exception is the
/// initial state of a pattern that matches nothing. The edges are sorted by source, target and bytes, and the ranges
/// between the same two states neither overlap nor touch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexProgram {
    num_states: usize,
    initial: State,
    finals: Vec<State>,
    edges: Vec<ByteEdge>,
    epsilon_edges: Vec<EpsilonEdge>,
}

impl RegexProgram {
    /// The program of the words that `pattern` matches as a whole.
    ///
    /// # Errors
    ///
    /// [`Syntax`](RegexError::Syntax) if `pattern` is not a regular expression in the encoding of `options`, and
    /// [`MemoryBudget`](RegexError::MemoryBudget) or [`TransitionLimit`](RegexError::TransitionLimit) if its program
    /// gets larger than `options` allow.
    pub fn new(
        pattern: impl AsRef<[u8]>,
        options: RegexOptions,
    ) -> Result<RegexProgram, RegexError> {
        let (tree, root) = parse(pattern.as_ref(), options.encoding)?;
        let program = Compiler::new(&tree, options).compile(root)?;

        if options.keeps_epsilon {
            program.with_epsilon(options.max_transitions)
        } else {
            program.without_epsilon(options.max_transitions)
        }
    }

    /// The number of states, which are numbered from 0.
    #[must_use]
    pub const fn num_states(&self) -> usize {
        self.num_states
    }

    /// The only initial state.
    #[must_use]
    pub const fn initial(&self) -> State {
        self.initial
    }

    /// The final states in increasing order.
    #[must_use]
    pub fn finals(&self) -> &[State] {
        &self.finals
    }

    /// The edges over bytes.
    #[must_use]
    pub fn edges(&self) -> &[ByteEdge] {
        &self.edges
    }

    /// The epsilon edges, sorted by source. There are none unless [`keeps_epsilon`](RegexOptions::keeps_epsilon) is
    /// set.
    #[must_use]
    pub fn epsilon_edges(&self) -> &[EpsilonEdge] {
        &self.epsilon_edges
    }

    /// The automaton of the program, where the epsilon edges get the symbol `epsilon`.
    #[must_use]
    pub fn to_nfa(&self, epsilon: impl Into<Symbol>) -> Nfa {
        self.build_nfa(epsilon.into())
    }

    fn build_nfa(&self, epsilon: Symbol) -> Nfa {
        let mut nfa = Nfa::new();
        nfa.initial.insert(self.initial);
        nfa.finals.extend(self.finals.iter().copied());
        nfa.delta.reserve(self.num_states);

        let mut edges = self.edges.iter().peekable();
        let mut epsilon_edges = self.epsilon_edges.iter().peekable();
        let mut moves = Vec::new();

        for source in State::first(self.num_states) {
            while let Some(edge) = edges.next_if(|edge| edge.source == source) {
                let bytes = edge.bytes.into_iter().map(Symbol::from);
                moves.extend(bytes.map(|byte| (byte, edge.target)));
            }

            while let Some(edge) = epsilon_edges.next_if(|edge| edge.source == source) {
                moves.push((epsilon, edge.target));
            }

            moves.sort_unstable();
            nfa.delta.push(Post::from_sorted_moves(&moves));
            moves.clear();
        }

        nfa
    }
}

/// Reads a pattern with the default [`RegexOptions`]. The docs of [`parse`](crate::parse) show a pattern that needs
/// others.
impl FromStr for RegexProgram {
    type Err = RegexError;

    fn from_str(pattern: &str) -> Result<RegexProgram, RegexError> {
        RegexProgram::new(pattern, RegexOptions::default())
    }
}

/// The automaton of the program, with the same states. Its symbols are the bytes and, for the epsilon edges,
/// [`EPSILON`](Symbol::EPSILON).
///
/// ```
/// use mata_core::Nfa;
/// use mata_regex::{RegexError, RegexProgram};
///
/// let program = "[a-c]d".parse::<RegexProgram>()?;
/// let nfa = Nfa::from(&program);
/// assert_eq!(nfa.num_states(), 3);
/// assert_eq!(nfa.delta.num_transitions(), 4);
/// # Ok::<(), RegexError>(())
/// ```
impl From<&RegexProgram> for Nfa {
    fn from(program: &RegexProgram) -> Nfa {
        program.to_nfa(Symbol::EPSILON)
    }
}

/// The same automaton as for a reference to the program.
impl From<RegexProgram> for Nfa {
    fn from(program: RegexProgram) -> Nfa {
        Nfa::from(&program)
    }
}

/// The automaton of the program over intervals of bytes, with the same states. An epsilon edge reads
/// [`EPSILON`](Interval::EPSILON).
///
/// ```
/// use mata_core::IntervalNfa;
/// use mata_regex::{RegexError, RegexProgram};
///
/// let program = "[a-c]d".parse::<RegexProgram>()?;
/// let nfa = IntervalNfa::from(&program);
/// assert_eq!(nfa.delta.num_transitions(), 2);
/// assert!(nfa.accepts(b"bd"));
/// # Ok::<(), RegexError>(())
/// ```
impl From<&RegexProgram> for IntervalNfa {
    fn from(program: &RegexProgram) -> IntervalNfa {
        let edges = program.edges.iter().map(|edge| {
            let bytes = Interval::between(edge.bytes.start.into(), edge.bytes.last.into());
            Transition::new(edge.source, bytes, edge.target)
        });

        let epsilon_edges = program.epsilon_edges.iter();
        let epsilon_edges =
            epsilon_edges.map(|edge| Transition::new(edge.source, Interval::EPSILON, edge.target));

        let mut nfa = IntervalNfa::with_states(program.num_states);
        nfa.initial.insert(program.initial);
        nfa.finals.extend(program.finals.iter().copied());
        nfa.delta.extend(edges.chain(epsilon_edges));

        nfa
    }
}

/// The same automaton as for a reference to the program.
impl From<RegexProgram> for IntervalNfa {
    fn from(program: RegexProgram) -> IntervalNfa {
        IntervalNfa::from(&program)
    }
}

/// The index of an instruction in the program.
type Place = usize;

/// The place of the instruction that accepts nothing.
const FAIL: Place = 0;

/// The place of the instruction that accepts the empty word.
const MATCH: Place = 1;

/// The two places where the program goes on at a loop.
#[derive(Clone, Copy, Debug)]
struct Loop {
    /// Where the repeated part starts.
    body: Place,
    /// What follows after the loop.
    next: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Instruction {
    Fail,
    Match,
    /// Reads one of the bytes and goes on.
    Bytes(RangeInclusive<u8>, Place),
    /// Goes on at both places.
    Split(Place, Place),
    /// Goes on at both places that the table of loops has under this index.
    Loop(usize),
}

/// A step of the compilation. The steps pass places to each other on a stack.
#[derive(Clone, Copy, Debug)]
enum Task {
    /// Pushes a place.
    Push(Place),
    /// Replaces the place after a node by the place where the node starts.
    Compile(NodeId),
    /// Compiles a node this many times in a row.
    Copies(NodeId, u32),
    /// Compiles a node up to this many times in a row, where the program can also skip to the place before each copy.
    Optional(NodeId, u32, Place),
    /// Replaces the place on the stack by a choice between it and this place.
    Or(Place),
    /// Replaces the two places on the stack by a choice between them.
    Union,
    /// Makes the place where the body of a loop starts known to the loop. If the body can be left out, this place is
    /// replaced by the place of the loop.
    Close { index: usize, is_optional: bool },
}

/// Compiles a tree from its end to its start.
///
/// To compile a node is to replace the place where the program goes on after the node by the place where the node
/// starts. Equal instructions are stored once, and since an instruction stands for everything that is read from there
/// on, branches share their common suffixes this way.
///
/// An instruction that could only lead to [`FAIL`] is replaced by it, so a word can be completed to a match from every
/// other place.
#[derive(Debug)]
struct Compiler<'t> {
    tree: &'t Tree,
    encoding: Encoding,
    max_instructions: usize,
    instructions: IndexSet<Instruction, FxBuildHasher>,
    loops: Vec<Loop>,
    tasks: Vec<Task>,
    places: Vec<Place>,
}

impl<'t> Compiler<'t> {
    fn new(tree: &'t Tree, options: RegexOptions) -> Compiler<'t> {
        Compiler {
            tree,
            encoding: options.encoding,
            max_instructions: MAX_INSTRUCTIONS.min(options.max_mem / BYTES_PER_INSTRUCTION),
            instructions: IndexSet::from_iter([Instruction::Fail, Instruction::Match]),
            loops: Vec::new(),
            tasks: Vec::new(),
            places: Vec::new(),
        }
    }

    fn compile(mut self, root: NodeId) -> Result<CompiledTree, RegexError> {
        self.places.push(MATCH);
        self.tasks.push(Task::Compile(root));

        while let Some(task) = self.tasks.pop() {
            match task {
                Task::Push(place) => self.places.push(place),
                Task::Compile(node) => self.compile_node(node)?,
                Task::Copies(_, 0) | Task::Optional(_, 0, _) => {}
                Task::Copies(node, times) => self
                    .tasks
                    .extend([Task::Copies(node, times - 1), Task::Compile(node)]),
                Task::Optional(node, times, next) => self.tasks.extend([
                    Task::Optional(node, times - 1, next),
                    Task::Or(next),
                    Task::Compile(node),
                ]),
                Task::Or(other) => {
                    let place = self.pop();
                    let choice = self.split(place, other)?;
                    self.places.push(choice);
                }
                Task::Union => {
                    let branch = self.pop();
                    let others = self.pop();
                    let choice = self.split(branch, others)?;
                    self.places.push(choice);
                }
                Task::Close { index, is_optional } => {
                    let body = self.pop();
                    self.loops[index].body = body;

                    let place = if is_optional {
                        self.insert(Instruction::Loop(index))?
                    } else {
                        body
                    };

                    self.places.push(place);
                }
            }
        }

        Ok(CompiledTree {
            start: self.pop(),
            instructions: self.instructions,
            loops: self.loops,
        })
    }

    fn pop(&mut self) -> Place {
        self.places
            .pop()
            .expect("every step finds the places it takes")
    }

    /// Replaces the place after `node` by the place where it starts. The last tasks here are the first to run.
    fn compile_node(&mut self, node: NodeId) -> Result<(), RegexError> {
        let next = self.pop();
        if next == FAIL {
            self.places.push(FAIL);
            return Ok(());
        }

        match &self.tree[node] {
            Node::AnyByte => {
                let bytes = RangeInclusive::from(0..=u8::MAX);
                let place = self.insert(Instruction::Bytes(bytes, next))?;
                self.places.push(place);
            }
            Node::Class(class) => {
                let encodings = class.encodings(self.encoding);
                let encodings = encodings
                    .iter()
                    .map(Utf8Sequence::as_slice)
                    .collect::<Vec<_>>();

                let place = self.compile_encodings(&encodings, next)?;
                self.places.push(place);
            }
            Node::Concat(items) => {
                self.places.push(next);
                self.tasks.extend(items.iter().copied().map(Task::Compile));
            }
            Node::Alternation(branches) => {
                self.places.push(FAIL);
                for &branch in branches {
                    self.tasks
                        .extend([Task::Union, Task::Compile(branch), Task::Push(next)]);
                }
            }
            &Node::Repeat(node, count) => {
                if let Some(max) = count.max {
                    self.places.push(next);
                    self.tasks.extend([
                        Task::Copies(node, count.min),
                        Task::Optional(node, max - count.min, next),
                    ]);
                } else {
                    let index = self.loops.len();
                    self.loops.push(Loop { body: FAIL, next });
                    let place = self.insert(Instruction::Loop(index))?;
                    self.places.push(place);
                    let is_optional = count.min == 0;
                    self.tasks.extend([
                        Task::Copies(node, count.min.saturating_sub(1)),
                        Task::Close { index, is_optional },
                        Task::Compile(node),
                    ]);
                }
            }
        }

        Ok(())
    }

    /// The place that reads one of `encodings` and goes on at `next`.
    fn compile_encodings(
        &mut self,
        encodings: &[&[Utf8Range]],
        next: Place,
    ) -> Result<Place, RegexError> {
        let mut choices: Vec<(RangeInclusive<u8>, Place)> = Vec::new();

        for group in encodings.chunk_by(|lhs, rhs| lhs[0] == rhs[0]) {
            let first = group[0][0];
            let tails = group
                .iter()
                .map(|encoding| &encoding[1..])
                .filter(|tail| !tail.is_empty())
                .collect::<Vec<_>>();

            let place = if tails.is_empty() {
                next
            } else {
                self.compile_encodings(&tails, next)?
            };

            match choices.last_mut() {
                Some((bytes, last)) if *last == place && bytes.last + 1 == first.start => {
                    bytes.last = first.end;
                }
                _ => choices.push((RangeInclusive::from(first.start..=first.end), place)),
            }
        }

        choices
            .into_iter()
            .rev()
            .try_fold(FAIL, |others, (bytes, place)| {
                let choice = self.insert(Instruction::Bytes(bytes, place))?;
                self.split(choice, others)
            })
    }

    fn split(&mut self, lhs: Place, rhs: Place) -> Result<Place, RegexError> {
        if lhs == rhs || rhs == FAIL {
            return Ok(lhs);
        }

        if lhs == FAIL {
            return Ok(rhs);
        }

        self.insert(Instruction::Split(lhs, rhs))
    }

    fn insert(&mut self, instruction: Instruction) -> Result<Place, RegexError> {
        let (place, _) = self.instructions.insert_full(instruction);
        if self.instructions.len() > self.max_instructions {
            return Err(RegexError::MemoryBudget);
        }

        Ok(place)
    }
}

/// The instructions of a tree and the place where they start.
#[derive(Debug)]
struct CompiledTree {
    start: Place,
    instructions: IndexSet<Instruction, FxBuildHasher>,
    loops: Vec<Loop>,
}

impl CompiledTree {
    /// One state for every instruction, with an epsilon edge for every step that reads nothing.
    fn with_epsilon(&self, max_transitions: usize) -> Result<RegexProgram, RegexError> {
        let mut program = RegexProgram {
            num_states: self.instructions.len(),
            initial: State::from_index(self.start),
            finals: vec![State::from_index(MATCH)],
            edges: Vec::new(),
            epsilon_edges: Vec::new(),
        };

        for (place, &instruction) in self.instructions.iter().enumerate() {
            let source = State::from_index(place);

            let targets = match instruction {
                Instruction::Fail | Instruction::Match => continue,
                Instruction::Bytes(bytes, next) => {
                    program.edges.push(ByteEdge {
                        source,
                        bytes,
                        target: State::from_index(next),
                    });

                    continue;
                }
                Instruction::Split(lhs, rhs) => [lhs, rhs],
                Instruction::Loop(index) => [self.loops[index].body, self.loops[index].next],
            };

            program
                .epsilon_edges
                .extend(targets.map(|target| EpsilonEdge {
                    source,
                    target: State::from_index(target),
                }));
        }

        if num_transitions(&program.edges) + program.epsilon_edges.len() > max_transitions {
            return Err(RegexError::TransitionLimit);
        }

        Ok(program)
    }

    /// One state for the start and for every place that follows a byte. A state has the edges of all instructions that
    /// the program reaches from there without reading.
    fn without_epsilon(&self, max_transitions: usize) -> Result<RegexProgram, RegexError> {
        let mut starts: IndexSet<Place, FxBuildHasher> = IndexSet::from_iter([self.start]);
        let mut finals = Vec::new();
        let mut edges: Vec<ByteEdge> = Vec::new();
        // The state that last reached each instruction, as loops can lead back to it.
        let mut reached_by = vec![OptionalState::NONE; self.instructions.len()];
        let mut stack = Vec::new();
        let mut moves = Vec::new();
        let mut transitions = 0;
        let mut num_done = 0;

        while let Some(&start) = starts.get_index(num_done) {
            let source = State::from_index(num_done);
            stack.push(start);

            while let Some(place) = stack.pop() {
                if mem::replace(&mut reached_by[place], source.into()).get() == Some(source) {
                    continue;
                }

                match self.instructions[place] {
                    Instruction::Fail => {}
                    Instruction::Match => finals.push(source),
                    Instruction::Bytes(bytes, next) => {
                        let (target, _) = starts.insert_full(next);
                        moves.push((State::from_index(target), bytes));
                    }
                    Instruction::Split(lhs, rhs) => stack.extend([rhs, lhs]),
                    Instruction::Loop(index) => {
                        let Loop { body, next } = self.loops[index];
                        stack.extend([next, body]);
                    }
                }
            }

            let first_edge = edges.len();
            moves.sort_unstable_by_key(|&(target, bytes)| (target, bytes.start));

            for (target, bytes) in moves.drain(..) {
                match edges.last_mut() {
                    Some(edge)
                        if (edge.source, edge.target) == (source, target)
                            && bytes.start <= edge.bytes.last.saturating_add(1) =>
                    {
                        edge.bytes.last = edge.bytes.last.max(bytes.last);
                    }
                    _ => edges.push(ByteEdge {
                        source,
                        bytes,
                        target,
                    }),
                }
            }

            transitions += num_transitions(&edges[first_edge..]);
            if transitions > max_transitions {
                return Err(RegexError::TransitionLimit);
            }

            num_done += 1;
        }

        Ok(RegexProgram {
            num_states: starts.len(),
            initial: State::from(0),
            finals,
            edges,
            epsilon_edges: Vec::new(),
        })
    }
}

/// The number of transitions that `edges` stand for, one per byte of each range.
fn num_transitions(edges: &[ByteEdge]) -> usize {
    edges.iter().map(|edge| edge.bytes.iter().len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_transitions(pattern: &str, options: RegexOptions, epsilon: Symbol) {
        let program = RegexProgram::new(pattern, options).unwrap();
        let nfa = program.to_nfa(epsilon);

        let mut expected = program
            .edges
            .iter()
            .flat_map(|edge| edge.bytes.into_iter().map(move |byte| (edge, byte)))
            .map(|(edge, byte)| Transition::new(edge.source, byte.into(), edge.target))
            .chain(
                program
                    .epsilon_edges
                    .iter()
                    .map(|edge| Transition::new(edge.source, epsilon, edge.target)),
            )
            .collect::<Vec<_>>();

        expected.sort_unstable();
        expected.dedup();

        assert_eq!(nfa.delta.transitions().collect::<Vec<_>>(), expected);
        assert_eq!(nfa.delta.num_transitions(), expected.len());
        assert_eq!(nfa.num_states(), program.num_states);
        assert_eq!(nfa.initial[..], [program.initial]);
        assert_eq!(nfa.finals[..], program.finals);
    }

    #[test]
    fn transitions() {
        let with_epsilon = RegexOptions {
            keeps_epsilon: true,
            ..RegexOptions::default()
        };

        for pattern in [
            "",
            "a",
            "[a-c]|ad",
            "(a|ab)*c?",
            r"[^\x00-\xff]",
            "(a*b*)*[ab]",
        ] {
            // The epsilon symbol can also be a byte.
            for epsilon in [Symbol::EPSILON, Symbol::new(306), Symbol::from(b'a')] {
                for options in [RegexOptions::default(), with_epsilon] {
                    assert_transitions(pattern, options, epsilon);
                }
            }
        }
    }

    fn compiled(pattern: &str) -> CompiledTree {
        let options = RegexOptions::default();
        let (tree, root) = parse(pattern.as_bytes(), options.encoding).unwrap();

        Compiler::new(&tree, options).compile(root).unwrap()
    }

    #[test]
    fn shared_suffixes() {
        // One for the empty language, one for the end, three for the letters and one for the choice.
        assert_eq!(compiled("ax|bx").instructions.len(), 6);
    }

    #[test]
    fn numbers_of_states() {
        for (pattern, num_states) in [
            ("[abcd]*", 1),
            ("abcx|abdx|abex", 5),
            ("xabc|yabc", 5),
            ("a+", 2),
            ("(a+)+", 2),
        ] {
            let program = pattern.parse::<RegexProgram>().unwrap();
            assert_eq!(program.num_states(), num_states, "{pattern}");
        }
    }

    #[test]
    fn dropped_branches() {
        let program = compiled(r"a|[^\x00-\xff]b").without_epsilon(1);
        assert!(program.is_ok());
        assert_eq!(program, compiled("a").without_epsilon(1));
    }

    #[test]
    fn dead_ends() {
        let program = compiled(r"(a[^\x00-\xff]|b)*c[^\x00-\xff]?");

        for instruction in program.instructions.iter().skip(2) {
            let next = match *instruction {
                Instruction::Fail | Instruction::Match => [MATCH; 2],
                Instruction::Bytes(_, next) => [next; 2],
                Instruction::Split(lhs, rhs) => [lhs, rhs],
                Instruction::Loop(index) => [program.loops[index].body, program.loops[index].next],
            };

            assert!(!next.contains(&FAIL));
        }
    }

    #[test]
    fn exact_budget() {
        let (tree, root) = parse(b"abc", Encoding::Latin1).unwrap();
        let size = compiled("abc").instructions.len();

        for (instructions, is_enough) in [(size - 1, false), (size, true)] {
            let options = RegexOptions {
                max_mem: instructions * BYTES_PER_INSTRUCTION,
                ..RegexOptions::default()
            };

            let program = Compiler::new(&tree, options).compile(root);
            assert_eq!(program.is_ok(), is_enough);
        }
    }
}
