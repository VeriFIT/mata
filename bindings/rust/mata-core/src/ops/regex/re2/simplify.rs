//! RE2's simplification (`re2/simplify.cc`): coalescing runs of repetitions of one character, then rewriting
//! counted repetitions and trivial classes into the operators the compiler handles.

use super::regexp::flags::{FOLD_CASE, NO_PARSE_FLAGS, NON_GREEDY};
use super::regexp::{Arena, Id, Node, Op, Walker, walk};

const NONE: Id = Id::MAX;
const MAX_VISITS: i64 = 1_000_000;

/// Whether a child differs from the subexpression it replaces.
fn children_changed(arena: &Arena, re: Id, children: &[Id]) -> bool {
	arena[re].subs != children
}

fn rebuilt(arena: &mut Arena, re: Id, children: Vec<Id>) -> Id {
	let node = &arena[re];
	let mut copy = Node::new(node.op, node.flags);
	copy.subs = children;
	copy.min = node.min;
	copy.max = node.max;
	copy.cap = node.cap;
	arena.push(copy)
}

/// RE2's `CoalesceWalker`.
struct Coalesce<'a> {
	arena: &'a mut Arena,
}

impl Coalesce<'_> {
	fn is_repetition(op: Op) -> bool {
		matches!(op, Op::Star | Op::Plus | Op::Quest | Op::Repeat)
	}

	fn is_char(op: Op) -> bool {
		matches!(op, Op::Literal | Op::CharClass | Op::AnyChar | Op::AnyByte)
	}

	fn can_coalesce(&self, r1: Id, r2: Id) -> bool {
		let arena = &*self.arena;
		if !Self::is_repetition(arena.op(r1)) || !Self::is_char(arena.op(arena.sub(r1, 0))) {
			return false;
		}
		let r1_sub = arena.sub(r1, 0);
		if Self::is_repetition(arena.op(r2))
			&& arena.equal(r1_sub, arena.sub(r2, 0))
			&& (arena[r1].flags & NON_GREEDY) == (arena[r2].flags & NON_GREEDY)
		{
			return true;
		}
		if arena.equal(r1_sub, r2) {
			return true;
		}
		arena.op(r1_sub) == Op::Literal
			&& arena.op(r2) == Op::LiteralString
			&& arena[r2].runes[0] == arena[r1_sub].rune
			&& (arena[r1_sub].flags & FOLD_CASE) == (arena[r2].flags & FOLD_CASE)
	}

	fn do_coalesce(&mut self, r1: &mut Id, r2: &mut Id) {
		let arena = &mut *self.arena;
		let r1_sub = arena.sub(*r1, 0);
		let (mut min, mut max) = match arena.op(*r1) {
			Op::Star => (0, -1),
			Op::Plus => (1, -1),
			Op::Quest => (0, 1),
			_ => (arena[*r1].min, arena[*r1].max),
		};
		let r1_flags = arena[*r1].flags;
		match arena.op(*r2) {
			Op::Star => max = -1,
			Op::Plus => {
				min += 1;
				max = -1;
			}
			Op::Quest => {
				if max != -1 {
					max += 1;
				}
			}
			Op::Repeat => {
				min += arena[*r2].min;
				if arena[*r2].max == -1 {
					max = -1;
				} else if max != -1 {
					max += arena[*r2].max;
				}
			}
			Op::LiteralString => {
				let rune = arena[r1_sub].rune;
				let runes = &arena[*r2].runes;
				let n = 1 + runes[1..].iter().take_while(|&&r| r == rune).count();
				let repetitions = i32::try_from(n).expect("a repetition count fits in RE2");
				min += repetitions;
				if max != -1 {
					max += repetitions;
				}
				if n < runes.len() {
					let rest = runes[n..].to_vec();
					let flags = arena[*r2].flags;
					*r1 = arena.repeat(r1_sub, r1_flags, min, max);
					*r2 = arena.literal_string(&rest, flags);
					return;
				}
			}
			_ => {
				min += 1;
				if max != -1 {
					max += 1;
				}
			}
		}
		*r1 = arena.new_node(Op::EmptyMatch, NO_PARSE_FLAGS);
		*r2 = arena.repeat(r1_sub, r1_flags, min, max);
	}
}

impl Walker for Coalesce<'_> {
	type Arg = Id;

	fn arena(&self) -> &Arena {
		self.arena
	}

	fn post_visit(&mut self, re: Id, _parent: &Id, _pre: Id, mut children: Vec<Id>) -> Id {
		if children.is_empty() {
			return re;
		}
		if self.arena.op(re) != Op::Concat
			|| !children
				.windows(2)
				.any(|pair| self.can_coalesce(pair[0], pair[1]))
		{
			if !children_changed(self.arena, re, &children) {
				return re;
			}
			return rebuilt(self.arena, re, children);
		}
		for i in 0..children.len() - 1 {
			if self.can_coalesce(children[i], children[i + 1]) {
				let (left, right) = children.split_at_mut(i + 1);
				self.do_coalesce(&mut left[i], &mut right[0]);
			}
		}
		children.retain(|&child| self.arena.op(child) != Op::EmptyMatch);
		rebuilt(self.arena, re, children)
	}

	fn short_visit(&mut self, re: Id, _parent: &Id) -> Id {
		re
	}
}

/// RE2's `SimplifyWalker`.
struct Simplify<'a> {
	arena: &'a mut Arena,
}

impl Simplify<'_> {
	fn mark_simple(&mut self, re: Id) -> Id {
		self.arena[re].simple = true;
		re
	}

	/// `SimplifyRepeat`: `re{min,max}` in terms of concatenation, `*`, `+` and `?`.
	fn simplify_repeat(&mut self, re: Id, min: i32, max: i32, flags: u16) -> Id {
		let arena = &mut *self.arena;
		if max == -1 {
			if min == 0 {
				return arena.star_plus_or_quest(Op::Star, re, flags);
			}
			if min == 1 {
				return arena.star_plus_or_quest(Op::Plus, re, flags);
			}
			let min = usize::try_from(min).expect("a nonnegative repetition minimum");
			let mut subs = vec![re; min - 1];
			subs.push(arena.star_plus_or_quest(Op::Plus, re, flags));
			return arena.concat(subs, flags);
		}
		if min == 0 && max == 0 {
			return arena.new_node(Op::EmptyMatch, flags);
		}
		if min == 1 && max == 1 {
			return re;
		}
		let mut nre = (min > 0).then(|| {
			arena.concat(
				vec![re; usize::try_from(min).expect("a nonnegative repetition minimum")],
				flags,
			)
		});
		if max > min {
			let mut suffix = arena.star_plus_or_quest(Op::Quest, re, flags);
			for _ in min + 1..max {
				let mut pair = Node::new(Op::Concat, flags);
				pair.subs = vec![re, suffix];
				let pair = arena.push(pair);
				suffix = arena.star_plus_or_quest(Op::Quest, pair, flags);
			}
			nre = Some(match nre {
				None => suffix,
				Some(prefix) => {
					let mut pair = Node::new(Op::Concat, flags);
					pair.subs = vec![prefix, suffix];
					arena.push(pair)
				}
			});
		}
		nre.unwrap_or_else(|| arena.new_node(Op::NoMatch, flags))
	}
}

impl Walker for Simplify<'_> {
	type Arg = Id;

	fn arena(&self) -> &Arena {
		self.arena
	}

	fn pre_visit(&mut self, re: Id, _parent: &Id) -> (Id, bool) {
		if self.arena[re].simple {
			(re, true)
		} else {
			(NONE, false)
		}
	}

	fn post_visit(&mut self, re: Id, _parent: &Id, _pre: Id, children: Vec<Id>) -> Id {
		let op = self.arena.op(re);
		match op {
			Op::Concat | Op::Alternate => {
				if !children_changed(self.arena, re, &children) {
					return self.mark_simple(re);
				}
				let nre = rebuilt(self.arena, re, children);
				self.mark_simple(nre)
			}
			Op::Capture => {
				if children[0] == self.arena.sub(re, 0) {
					return self.mark_simple(re);
				}
				let nre = rebuilt(self.arena, re, children);
				self.mark_simple(nre)
			}
			Op::Star | Op::Plus | Op::Quest => {
				let newsub = children[0];
				if self.arena.op(newsub) == Op::EmptyMatch {
					return newsub;
				}
				if newsub == self.arena.sub(re, 0) {
					return self.mark_simple(re);
				}
				if op == self.arena.op(newsub) && self.arena[re].flags == self.arena[newsub].flags {
					return newsub;
				}
				let nre = rebuilt(self.arena, re, children);
				self.mark_simple(nre)
			}
			Op::Repeat => {
				let newsub = children[0];
				if self.arena.op(newsub) == Op::EmptyMatch {
					return newsub;
				}
				let (min, max, flags) =
					(self.arena[re].min, self.arena[re].max, self.arena[re].flags);
				let nre = self.simplify_repeat(newsub, min, max, flags);
				self.mark_simple(nre)
			}
			Op::CharClass => {
				let cc = self.arena[re].cc();
				let flags = self.arena[re].flags;
				let nre = if cc.is_empty() {
					self.arena.new_node(Op::NoMatch, flags)
				} else if cc.is_full() {
					self.arena.new_node(Op::AnyChar, flags)
				} else {
					re
				};
				self.mark_simple(nre)
			}
			Op::LeftParen | Op::VerticalBar => re,
			_ => self.mark_simple(re),
		}
	}

	fn short_visit(&mut self, re: Id, _parent: &Id) -> Id {
		re
	}
}

/// `Regexp::Simplify`; `None` when a walk ran out of visits.
pub(super) fn simplify(arena: &mut Arena, re: Id) -> Option<Id> {
	let (coalesced, stopped) = walk(&mut Coalesce { arena }, re, NONE, MAX_VISITS, true);
	if stopped {
		return None;
	}
	let (simplified, stopped) = walk(&mut Simplify { arena }, coalesced, NONE, MAX_VISITS, true);
	(!stopped).then_some(simplified)
}
