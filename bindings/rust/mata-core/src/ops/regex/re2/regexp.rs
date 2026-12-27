//! RE2's `Regexp` (`re2/regexp.cc`): the parsed tree, its constructors, `Equal`, `ComputeSimple` and the
//! `Walker` (`re2/walker-inl.h`).
//!
//! Nodes live in an arena and refer to each other by index, so RE2's shared subtrees, such as the copies
//! `x{3}` simplifies into, are one index used several times. RE2 compares such pointers to skip work, which
//! changes the number of visits its walks count against their limits; comparing indices does the same.

use super::Rune;
use super::charclass::CharClass;

pub(super) type Id = u32;

/// RE2's `Regexp::ParseFlags`.
pub(super) mod flags {
	pub(in super::super) const NO_PARSE_FLAGS: u16 = 0;
	pub(in super::super) const FOLD_CASE: u16 = 1 << 0;
	pub(in super::super) const LITERAL: u16 = 1 << 1;
	pub(in super::super) const CLASS_NL: u16 = 1 << 2;
	pub(in super::super) const DOT_NL: u16 = 1 << 3;
	pub(in super::super) const ONE_LINE: u16 = 1 << 4;
	pub(in super::super) const LATIN1: u16 = 1 << 5;
	pub(in super::super) const NON_GREEDY: u16 = 1 << 6;
	pub(in super::super) const PERL_CLASSES: u16 = 1 << 7;
	pub(in super::super) const PERL_B: u16 = 1 << 8;
	pub(in super::super) const PERL_X: u16 = 1 << 9;
	pub(in super::super) const UNICODE_GROUPS: u16 = 1 << 10;
	pub(in super::super) const NEVER_NL: u16 = 1 << 11;
	pub(in super::super) const NEVER_CAPTURE: u16 = 1 << 12;
	pub(in super::super) const LIKE_PERL: u16 =
		CLASS_NL | ONE_LINE | PERL_CLASSES | PERL_B | PERL_X | UNICODE_GROUPS;
	pub(in super::super) const WAS_DOLLAR: u16 = 1 << 13;
}

/// RE2's `RegexpOp`, with the parser's two stack markers after the real operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Op {
	NoMatch,
	EmptyMatch,
	Literal,
	LiteralString,
	Concat,
	Alternate,
	Star,
	Plus,
	Quest,
	Repeat,
	Capture,
	AnyChar,
	AnyByte,
	BeginLine,
	EndLine,
	WordBoundary,
	NoWordBoundary,
	BeginText,
	EndText,
	CharClass,
	LeftParen,
	VerticalBar,
}

impl Op {
	pub(super) fn is_marker(self) -> bool {
		self >= Op::LeftParen
	}
}

/// One `Regexp`. Only the fields of its operator are meaningful.
#[derive(Clone, Debug)]
pub(super) struct Node {
	pub(super) op: Op,
	pub(super) flags: u16,
	pub(super) simple: bool,
	pub(super) subs: Vec<Id>,
	pub(super) rune: Rune,
	pub(super) runes: Vec<Rune>,
	pub(super) cc: Option<Box<CharClass>>,
	/// Whether `cc` is still RE2's `ccb_`, a builder the parser has not finished.
	pub(super) building: bool,
	pub(super) min: i32,
	pub(super) max: i32,
	pub(super) cap: i32,
	pub(super) name: Option<Vec<u8>>,
}

impl Node {
	pub(super) fn new(op: Op, flags: u16) -> Self {
		Node {
			op,
			flags,
			simple: false,
			subs: Vec::new(),
			rune: 0,
			runes: Vec::new(),
			cc: None,
			building: false,
			min: 0,
			max: 0,
			cap: 0,
			name: None,
		}
	}

	pub(super) fn cc(&self) -> &CharClass {
		self.cc.as_deref().expect("a character class")
	}
}

/// The most subexpressions one RE2 node holds.
const MAX_NSUB: usize = 0xffff;

#[derive(Clone, Debug, Default)]
pub(super) struct Arena {
	nodes: Vec<Node>,
}

impl std::ops::Index<Id> for Arena {
	type Output = Node;

	fn index(&self, id: Id) -> &Node {
		&self.nodes[id as usize]
	}
}

impl std::ops::IndexMut<Id> for Arena {
	fn index_mut(&mut self, id: Id) -> &mut Node {
		&mut self.nodes[id as usize]
	}
}

impl Arena {
	pub(super) fn push(&mut self, node: Node) -> Id {
		self.nodes.push(node);
		(self.nodes.len() - 1) as Id
	}

	pub(super) fn new_node(&mut self, op: Op, flags: u16) -> Id {
		self.push(Node::new(op, flags))
	}

	pub(super) fn op(&self, id: Id) -> Op {
		self[id].op
	}

	pub(super) fn sub(&self, id: Id, index: usize) -> Id {
		self[id].subs[index]
	}

	pub(super) fn nsub(&self, id: Id) -> usize {
		self[id].subs.len()
	}

	fn with_subs(&mut self, op: Op, flags: u16, subs: Vec<Id>) -> Id {
		let mut node = Node::new(op, flags);
		node.subs = subs;
		self.push(node)
	}

	/// `Regexp::StarPlusOrQuest`.
	pub(super) fn star_plus_or_quest(&mut self, op: Op, sub: Id, flags: u16) -> Id {
		let sub_op = self.op(sub);
		if op == sub_op && flags == self[sub].flags {
			return sub;
		}
		if matches!(sub_op, Op::Star | Op::Plus | Op::Quest) && flags == self[sub].flags {
			if sub_op == Op::Star {
				return sub;
			}
			let inner = self.sub(sub, 0);
			return self.with_subs(Op::Star, flags, vec![inner]);
		}
		self.with_subs(op, flags, vec![sub])
	}

	/// `Regexp::ConcatOrAlternate`; `factor` lets the parser factor an alternation.
	pub(super) fn concat_or_alternate(
		&mut self,
		op: Op,
		mut subs: Vec<Id>,
		flags: u16,
		factor: bool,
	) -> Id {
		if subs.len() == 1 {
			return subs[0];
		}
		if subs.is_empty() {
			let empty = if op == Op::Alternate {
				Op::NoMatch
			} else {
				Op::EmptyMatch
			};
			return self.new_node(empty, flags);
		}
		if op == Op::Alternate && factor {
			let nsub = super::parse::factor_alternation(self, &mut subs, flags);
			subs.truncate(nsub);
			if nsub == 1 {
				return subs[0];
			}
		}
		if subs.len() > MAX_NSUB {
			let nbigsub = subs.len().div_ceil(MAX_NSUB);
			let big = subs
				.chunks(MAX_NSUB)
				.map(|chunk| self.concat_or_alternate(op, chunk.to_vec(), flags, false))
				.collect::<Vec<_>>();
			debug_assert_eq!(big.len(), nbigsub);
			return self.with_subs(op, flags, big);
		}
		self.with_subs(op, flags, subs)
	}

	pub(super) fn concat(&mut self, subs: Vec<Id>, flags: u16) -> Id {
		self.concat_or_alternate(Op::Concat, subs, flags, false)
	}

	pub(super) fn alternate_no_factor(&mut self, subs: Vec<Id>, flags: u16) -> Id {
		self.concat_or_alternate(Op::Alternate, subs, flags, false)
	}

	pub(super) fn capture(&mut self, sub: Id, flags: u16, cap: i32) -> Id {
		let id = self.with_subs(Op::Capture, flags, vec![sub]);
		self[id].cap = cap;
		id
	}

	pub(super) fn repeat(&mut self, sub: Id, flags: u16, min: i32, max: i32) -> Id {
		let id = self.with_subs(Op::Repeat, flags, vec![sub]);
		self[id].min = min;
		self[id].max = max;
		id
	}

	pub(super) fn literal(&mut self, rune: Rune, flags: u16) -> Id {
		let id = self.new_node(Op::Literal, flags);
		self[id].rune = rune;
		id
	}

	/// `Regexp::LiteralString`.
	pub(super) fn literal_string(&mut self, runes: &[Rune], flags: u16) -> Id {
		match runes {
			[] => self.new_node(Op::EmptyMatch, flags),
			[rune] => self.literal(*rune, flags),
			_ => {
				let id = self.new_node(Op::LiteralString, flags);
				self[id].runes = runes.to_vec();
				id
			}
		}
	}

	pub(super) fn char_class(&mut self, cc: CharClass, flags: u16) -> Id {
		let id = self.new_node(Op::CharClass, flags);
		self[id].cc = Some(Box::new(cc));
		id
	}

	/// `Regexp::ComputeSimple`, from the `simple` flags of the subexpressions.
	pub(super) fn compute_simple(&self, id: Id) -> bool {
		let node = &self[id];
		match node.op {
			Op::NoMatch
			| Op::EmptyMatch
			| Op::Literal
			| Op::LiteralString
			| Op::BeginLine
			| Op::EndLine
			| Op::BeginText
			| Op::WordBoundary
			| Op::NoWordBoundary
			| Op::EndText
			| Op::AnyChar
			| Op::AnyByte => true,
			Op::Concat | Op::Alternate => node.subs.iter().all(|&sub| self[sub].simple),
			Op::CharClass => {
				let cc = node.cc();
				!cc.is_empty() && !cc.is_full()
			}
			Op::Capture => self[node.subs[0]].simple,
			Op::Star | Op::Plus | Op::Quest => {
				let sub = &self[node.subs[0]];
				sub.simple
					&& !matches!(
						sub.op,
						Op::Star | Op::Plus | Op::Quest | Op::EmptyMatch | Op::NoMatch
					)
			}
			Op::Repeat | Op::LeftParen | Op::VerticalBar => false,
		}
	}

	/// RE2's `TopEqual`.
	fn top_equal(&self, a: Id, b: Id) -> bool {
		use super::regexp::flags::{FOLD_CASE, NON_GREEDY, WAS_DOLLAR};
		let (a, b) = (&self[a], &self[b]);
		if a.op != b.op {
			return false;
		}
		let differ = |mask: u16| (a.flags ^ b.flags) & mask != 0;
		match a.op {
			Op::EndText => !differ(WAS_DOLLAR),
			Op::Literal => a.rune == b.rune && !differ(FOLD_CASE),
			Op::LiteralString => a.runes == b.runes && !differ(FOLD_CASE),
			Op::Alternate | Op::Concat => a.subs.len() == b.subs.len(),
			Op::Star | Op::Plus | Op::Quest => !differ(NON_GREEDY),
			Op::Repeat => !differ(NON_GREEDY) && a.min == b.min && a.max == b.max,
			Op::Capture => a.cap == b.cap && a.name == b.name,
			Op::CharClass => {
				let (acc, bcc) = (a.cc(), b.cc());
				acc.size() == bcc.size() && acc.ranges() == bcc.ranges()
			}
			_ => true,
		}
	}

	/// `Regexp::Equal`.
	pub(super) fn equal(&self, a: Id, b: Id) -> bool {
		if !self.top_equal(a, b) {
			return false;
		}
		let mut stack = vec![(a, b)];
		while let Some((a, b)) = stack.pop() {
			let (a_subs, b_subs) = (&self[a].subs, &self[b].subs);
			if matches!(
				self[a].op,
				Op::Alternate
					| Op::Concat
					| Op::Star
					| Op::Plus
					| Op::Quest
					| Op::Repeat
					| Op::Capture
			) {
				for (&a2, &b2) in a_subs.iter().zip(b_subs) {
					if !self.top_equal(a2, b2) {
						return false;
					}
					stack.push((a2, b2));
				}
			}
		}
		true
	}
}

/// A walk over a tree (`Regexp::Walker`): `pre_visit` before the children, `post_visit` after them.
pub(super) trait Walker {
	type Arg: Clone;

	fn arena(&self) -> &Arena;

	/// The argument for the children and `post_visit`, and whether to skip them, returning it instead.
	fn pre_visit(&mut self, _re: Id, parent: &Self::Arg) -> (Self::Arg, bool) {
		(parent.clone(), false)
	}

	fn post_visit(
		&mut self,
		re: Id,
		parent: &Self::Arg,
		pre: Self::Arg,
		children: Vec<Self::Arg>,
	) -> Self::Arg;

	/// The result for a node visited after the walk ran out of visits.
	fn short_visit(&mut self, re: Id, parent: &Self::Arg) -> Self::Arg;
}

struct WalkState<A> {
	re: Id,
	/// The next child to visit; `None` before `pre_visit`.
	n: Option<usize>,
	parent: A,
	pre: Option<A>,
	children: Vec<A>,
}

/// `Walker::WalkInternal`: visits at most `max_visits` nodes, the rest get `short_visit`; returns the result and
/// whether the walk stopped early. With `use_copy`, a child that is the same node as the previous one reuses
/// its result without a visit.
pub(super) fn walk<W: Walker>(
	walker: &mut W,
	root: Id,
	top: W::Arg,
	max_visits: i64,
	use_copy: bool,
) -> (W::Arg, bool) {
	let mut visits = max_visits;
	let mut stopped_early = false;
	let mut stack = vec![WalkState {
		re: root,
		n: None,
		parent: top,
		pre: None,
		children: Vec::new(),
	}];
	loop {
		let state = stack.last_mut().expect("a walk state");
		let re = state.re;
		let result = if let Some(n) = state.n {
			let nsub = walker.arena().nsub(re);
			if n < nsub {
				let sub = walker.arena().sub(re, n);
				if use_copy && n > 0 && walker.arena().sub(re, n - 1) == sub {
					let copy = state.children[n - 1].clone();
					state.children.push(copy);
					state.n = Some(n + 1);
				} else {
					let parent = state.pre.clone().expect("visited");
					stack.push(WalkState {
						re: sub,
						n: None,
						parent,
						pre: None,
						children: Vec::new(),
					});
				}
				continue;
			}
			let state = stack.pop().expect("a walk state");
			walker.post_visit(
				re,
				&state.parent,
				state.pre.expect("visited"),
				state.children,
			)
		} else {
			visits -= 1;
			if visits < 0 {
				stopped_early = true;
				let state = stack.pop().expect("a walk state");
				walker.short_visit(re, &state.parent)
			} else {
				let (pre, stop) = walker.pre_visit(re, &state.parent);
				if stop {
					stack.pop();
					pre
				} else {
					state.pre = Some(pre);
					state.n = Some(0);
					state.children = Vec::with_capacity(walker.arena().nsub(re));
					continue;
				}
			}
		};
		let Some(parent) = stack.last_mut() else {
			return (result, stopped_early);
		};
		parent.children.push(result);
		parent.n = parent.n.map(|n| n + 1);
	}
}
