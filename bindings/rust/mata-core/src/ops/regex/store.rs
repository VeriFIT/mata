//! libmata's `Regexes`: a store of regexes, each kept only once, and their printing.

use hashbrown::HashTable;

use super::cxx_sort;
use super::text::{CharRange, append_class, append_smt_string, class_length, is_subset, normalize};
use super::{Output, RegexError, Stop};

/// A regex stored in [`Regexes`].
pub(super) type Regex = u32;
/// A number of repetitions.
pub(super) type Count = u32;

pub(super) const UNBOUNDED: Count = Count::MAX;
pub(super) const NO_REGEX: Regex = Regex::MAX;
/// RE2 rejects a repetition count above 1000, also as the product of the counts of nested repetitions.
const MAX_BRACED_COUNT: Count = 1_000;
/// The constructors that polish call each other at most this deep: beyond it they stop simplifying.
const MAX_DEPTH: u32 = 128;
/// The number of regexes `star_contains` looks at before it gives up.
const CONTAINMENT_BUDGET: u32 = 64;
/// The largest number of alternatives of a starred union that are tested against the star of the others.
const MAX_STAR_ALTERNATIVES: usize = 8;
/// Limit of retained child IDs when polishing; readable printing falls back to the fast regex above it.
const MAX_POLISHED_CHILDREN: usize = 2_000_000;
/// The number of regexes made and of edge pairs combined before construction gives up.
const WORK_LIMIT: usize = 2_000_000;

fn add_lengths(lhs: u64, rhs: u64) -> u64 {
	lhs.saturating_add(rhs)
}

fn multiply_length(length: u64, times: u64) -> u64 {
	length.saturating_mul(times)
}

/// The sum of two counts, unless it does not fit.
fn add_counts(lhs: Count, rhs: Count) -> Option<Count> {
	if lhs == UNBOUNDED || rhs == UNBOUNDED {
		return Some(UNBOUNDED);
	}
	if lhs >= UNBOUNDED - rhs {
		return None;
	}
	Some(lhs + rhs)
}

/// The product of two counts, unless it does not fit.
fn multiply_counts(lhs: Count, rhs: Count) -> Option<Count> {
	if lhs == 0 || rhs == 0 {
		return Some(0);
	}
	if lhs == UNBOUNDED || rhs == UNBOUNDED {
		return Some(UNBOUNDED);
	}
	if lhs >= UNBOUNDED / rhs {
		return None;
	}
	Some(lhs * rhs)
}

fn num_of_digits(count: Count) -> u64 {
	u64::from(count.checked_ilog10().unwrap_or(0) + 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
	/// The empty word.
	Epsilon,
	/// One character of a set.
	Chars,
	/// A concatenation of at least two regexes.
	Concat,
	/// A union of at least two regexes.
	Union,
	/// A regex repeated `min` to `max` times.
	Repeat,
}

#[derive(Clone, Copy, Debug)]
struct Node {
	kind: Kind,
	/// Whether the regex accepts the empty word.
	nullable: bool,
	hash: u32,
	/// The first range of `Chars`, the first child of `Concat` and `Union`, and the child of `Repeat`.
	begin: u32,
	/// The number of ranges of `Chars` and of children of `Concat` and `Union`.
	size: u32,
	min: Count,
	max: Count,
	/// The largest product of the counts written in braces of nested repetitions in the regex.
	copies: Count,
	/// The `Chars` of all characters of the regex; only kept when polishing.
	alphabet: Regex,
	/// The number of characters the regex is printed with; stays `MAX_LENGTH` once there.
	length: u64,
}

impl Node {
	const fn new(kind: Kind, begin: u32, size: u32, min: Count, max: Count) -> Self {
		Node {
			kind,
			nullable: true,
			hash: 0,
			begin,
			size,
			min,
			max,
			copies: 1,
			alphabet: NO_REGEX,
			length: 0,
		}
	}
}

/// How a repetition is printed: `plain` copies of the repeated regex followed by `suffixed` copies with
/// `suffix` each, 'aaa?a?' for 'a{2,4}', or a single copy with the counts in braces.
#[derive(Clone, Copy, Debug)]
struct RepeatForm {
	braces: bool,
	plain: Count,
	suffixed: Count,
	suffix: char,
	length: u64,
}

/// A repetition with its counts, and any other regex as the regex itself once.
#[derive(Clone, Copy, Debug)]
struct Counted {
	base: Regex,
	min: Count,
	max: Count,
}

type Made = Result<Regex, Stop>;

/// A store of regexes, each kept only once.
///
/// A regex is a node that refers to its subregexes, so the regexes share their common parts. Regexes are
/// made by [`chars`](Self::chars), [`concat`](Self::concat), [`alternate`](Self::alternate) and
/// [`repeat`](Self::repeat), which simplify what they make: with a few rules of constant cost, or, when
/// polishing, with all the rules below, which keep the regexes in a canonical form on top of that
/// (concatenations and unions are flat, unions are sorted and hold no `EPSILON`). Regexes are numbered in the
/// order libmata makes them, since unions order their alternatives by number.
#[derive(Debug)]
pub(super) struct Regexes {
	polish: bool,
	depth: u32,
	work: usize,
	nodes: Vec<Node>,
	children: Vec<Regex>,
	ranges: Vec<CharRange>,
	unique: HashTable<Regex>,
}

/// Spreads a stored 32-bit hash over the bits the hash table probes with.
fn table_hash(hash: u32) -> u64 {
	u64::from(hash).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn combine(hash: u64, value: u32) -> u64 {
	(hash.rotate_left(5) ^ u64::from(value)).wrapping_mul(0x517C_C1B7_2722_0A95)
}

impl Regexes {
	pub(super) const EPSILON: Regex = 0;

	pub(super) fn new(polish: bool) -> Self {
		let mut epsilon = Node::new(Kind::Epsilon, 0, 0, 1, 1);
		epsilon.length = 2;
		let mut unique = HashTable::new();
		unique.insert_unique(table_hash(0), Self::EPSILON, |_| table_hash(0));
		Regexes {
			polish,
			depth: 0,
			work: 0,
			nodes: vec![epsilon],
			children: Vec::new(),
			ranges: Vec::new(),
			unique,
		}
	}

	pub(super) fn length(&self, regex: Regex) -> u64 {
		self.nodes[regex as usize].length
	}

	pub(super) fn charge_work(&mut self) -> Result<(), Stop> {
		if self.work == WORK_LIMIT {
			return Err(RegexError::WorkBudget.into());
		}
		self.work += 1;
		Ok(())
	}

	fn node(&self, regex: Regex) -> &Node {
		&self.nodes[regex as usize]
	}

	fn ranges_of(&self, node: &Node) -> &[CharRange] {
		&self.ranges[node.begin as usize..(node.begin + node.size) as usize]
	}

	fn children_of(&self, node: &Node) -> &[Regex] {
		&self.children[node.begin as usize..(node.begin + node.size) as usize]
	}

	/// One character of the normalized, nonempty `ranges`.
	pub(super) fn chars(&mut self, ranges: &[CharRange]) -> Made {
		let begin = self.ranges.len();
		self.ranges.extend_from_slice(ranges);
		self.intern(Kind::Chars, begin, ranges.len(), 1, 1)
	}

	pub(super) fn concat(&mut self, lhs: Regex, rhs: Regex) -> Made {
		if lhs == Self::EPSILON {
			return Ok(rhs);
		}
		if rhs == Self::EPSILON {
			return Ok(lhs);
		}
		if self.polish {
			let mut factors = Vec::new();
			self.append_factors(&mut factors, lhs);
			self.append_factors(&mut factors, rhs);
			return self.make_concat(&mut factors);
		}
		// A regex next to its star, also as the nearest part of the other operand: 'aa*' and 'a(a*b)' have 'a+'.
		if self.is_star_of(rhs, lhs) {
			return self.repeat(lhs, 1, UNBOUNDED);
		}
		if self.is_star_of(lhs, rhs) {
			return self.repeat(rhs, 1, UNBOUNDED);
		}
		let rhs_node = *self.node(rhs);
		if rhs_node.kind == Kind::Concat {
			let first = self.children[rhs_node.begin as usize];
			let rest = self.children[rhs_node.begin as usize + 1];
			if self.is_star_of(first, lhs) {
				let plus = self.repeat(lhs, 1, UNBOUNDED)?;
				return self.concat(plus, rest);
			}
			if self.is_star_of(lhs, first) {
				let plus = self.repeat(first, 1, UNBOUNDED)?;
				return self.concat(plus, rest);
			}
		}
		let lhs_node = *self.node(lhs);
		if lhs_node.kind == Kind::Concat {
			let rest = self.children[lhs_node.begin as usize];
			let last = self.children[lhs_node.begin as usize + 1];
			if self.is_star_of(last, rhs) {
				let plus = self.repeat(rhs, 1, UNBOUNDED)?;
				return self.concat(rest, plus);
			}
			if self.is_star_of(rhs, last) {
				let plus = self.repeat(last, 1, UNBOUNDED)?;
				return self.concat(rest, plus);
			}
		}
		let begin = self.children.len();
		self.store_children(&[lhs, rhs])?;
		self.intern(Kind::Concat, begin, 2, 1, 1)
	}

	pub(super) fn alternate(&mut self, lhs: Regex, rhs: Regex) -> Made {
		if lhs == rhs {
			return Ok(lhs);
		}
		if self.polish {
			let mut alternatives = Vec::new();
			self.append_alternatives(&mut alternatives, lhs);
			self.append_alternatives(&mut alternatives, rhs);
			return self.make_union(&mut alternatives);
		}
		if lhs == Self::EPSILON {
			return self.repeat(rhs, 0, 1);
		}
		if rhs == Self::EPSILON {
			return self.repeat(lhs, 0, 1);
		}
		if self.node(lhs).kind == Kind::Chars && self.node(rhs).kind == Kind::Chars {
			let mut merged = Vec::new();
			self.append_ranges(&mut merged, lhs);
			self.append_ranges(&mut merged, rhs);
			normalize(&mut merged);
			return self.chars(&merged);
		}
		let begin = self.children.len();
		self.store_children(&[lhs.min(rhs), lhs.max(rhs)])?;
		self.intern(Kind::Union, begin, 2, 1, 1)
	}

	pub(super) fn repeat(&mut self, regex: Regex, mut min: Count, max: Count) -> Made {
		if regex == Self::EPSILON || max == 0 {
			return Ok(Self::EPSILON);
		}
		let node = *self.node(regex);
		if node.nullable {
			min = 0;
		}
		if max == 1 && (min == 1 || node.nullable) {
			return Ok(regex);
		}
		if node.kind == Kind::Repeat {
			// The numbers of copies of the inner regex are the whole range from the smallest to the largest one
			// when the inner repetition can be taken once or skipped, when it has no upper bound, or when both
			// counts are exact.
			let is_range = node.min <= 1
				|| (node.max == UNBOUNDED && min >= 1)
				|| (node.min == node.max && min == max);
			if is_range
				&& let (Some(joined_min), Some(joined_max)) = (
					multiply_counts(min, node.min),
					multiply_counts(max, node.max),
				) {
				return self.repeat(node.begin, joined_min, joined_max);
			}
		}
		if self.polish && max == UNBOUNDED && min <= 1 && self.depth < MAX_DEPTH {
			let mut alternatives = Vec::new();
			if self.star_alternatives(regex, &mut alternatives)? {
				let union = self.make_union(&mut alternatives)?;
				return self.repeat(union, min, max);
			}
		}
		self.intern(Kind::Repeat, regex as usize, 0, min, max)
	}

	/// Prints `root` in RE2 syntax.
	pub(super) fn print(&self, root: Regex, output: &mut Output) -> Result<(), RegexError> {
		#[derive(Clone, Copy)]
		enum Item {
			Regex(Regex),
			Literal(char),
			Braces(Regex),
		}
		let mut stack = vec![Item::Regex(root)];
		let push_operand = |stack: &mut Vec<Item>, operand: Regex, parentheses: bool| {
			if parentheses {
				stack.push(Item::Literal(')'));
			}
			stack.push(Item::Regex(operand));
			if parentheses {
				stack.push(Item::Literal('('));
			}
		};
		// Not recursive: a concatenation made by `concat` without polishing is as deep as it is long.
		while let Some(item) = stack.pop() {
			let regex = match item {
				Item::Literal(literal) => {
					output.text.push(literal);
					continue;
				}
				Item::Braces(regex) => {
					let node = self.node(regex);
					let text = &mut output.text;
					text.push('{');
					text.push_str(&node.min.to_string());
					if node.max != node.min {
						text.push(',');
						if node.max != UNBOUNDED {
							text.push_str(&node.max.to_string());
						}
					}
					text.push('}');
					continue;
				}
				Item::Regex(regex) => regex,
			};
			let node = self.node(regex);
			match node.kind {
				Kind::Epsilon => output.text.push_str("()"),
				Kind::Chars => append_class(&mut output.text, self.ranges_of(node)),
				Kind::Concat => {
					for &child in self.children_of(node).iter().rev() {
						push_operand(&mut stack, child, self.node(child).kind == Kind::Union);
					}
				}
				Kind::Union => {
					for (i, &child) in self.children_of(node).iter().rev().enumerate() {
						if i != 0 {
							stack.push(Item::Literal('|'));
						}
						stack.push(Item::Regex(child));
					}
				}
				Kind::Repeat => {
					let form = self.repeat_form(node.begin, node.min, node.max);
					let child_kind = self.node(node.begin).kind;
					for _ in 0..form.suffixed {
						stack.push(if form.braces {
							Item::Braces(regex)
						} else {
							Item::Literal(form.suffix)
						});
						push_operand(&mut stack, node.begin, child_kind != Kind::Chars);
					}
					for _ in 0..form.plain {
						push_operand(&mut stack, node.begin, child_kind == Kind::Union);
					}
				}
			}
			output.flush_block()?;
		}
		Ok(())
	}

	/// Prints `root` as an SMT-LIB term.
	pub(super) fn print_smtlib(&self, root: Regex, output: &mut Output) -> Result<(), RegexError> {
		#[derive(Clone, Copy)]
		enum Item {
			Regex(Regex),
			Literal(&'static str),
		}
		let mut stack = vec![Item::Regex(root)];
		while let Some(item) = stack.pop() {
			let regex = match item {
				Item::Literal(literal) => {
					output.text.push_str(literal);
					output.flush_block()?;
					continue;
				}
				Item::Regex(regex) => regex,
			};
			let node = self.node(regex);
			match node.kind {
				Kind::Epsilon => output.text.push_str("(str.to_re \"\")"),
				Kind::Chars => {
					let chars = self.ranges_of(node);
					if chars.len() > 1 {
						output.text.push_str("(re.union ");
					}
					for (i, range) in chars.iter().enumerate() {
						let text = &mut output.text;
						if i != 0 {
							text.push(' ');
						}
						text.push_str(if range.low == range.high {
							"(str.to_re "
						} else {
							"(re.range "
						});
						append_smt_string(text, range.low);
						if range.low != range.high {
							text.push(' ');
							append_smt_string(text, range.high);
						}
						text.push(')');
						output.flush_block()?;
					}
					if chars.len() > 1 {
						output.text.push(')');
					}
				}
				Kind::Concat | Kind::Union => {
					output.text.push_str(if node.kind == Kind::Concat {
						"(re.++ "
					} else {
						"(re.union "
					});
					stack.push(Item::Literal(")"));
					for (i, &child) in self.children_of(node).iter().rev().enumerate() {
						if i != 0 {
							stack.push(Item::Literal(" "));
						}
						stack.push(Item::Regex(child));
					}
				}
				Kind::Repeat => {
					let text = &mut output.text;
					if node.max == UNBOUNDED && node.min > 1 {
						text.push_str("(re.++ ((_ re.^ ");
						text.push_str(&node.min.to_string());
						text.push_str(") ");
						stack.push(Item::Literal("))"));
						stack.push(Item::Regex(node.begin));
						stack.push(Item::Literal(") (re.* "));
						stack.push(Item::Regex(node.begin));
					} else {
						if node.max == UNBOUNDED {
							text.push_str(if node.min == 0 { "(re.* " } else { "(re.+ " });
						} else if node.min == 0 && node.max == 1 {
							text.push_str("(re.opt ");
						} else if node.min == node.max {
							text.push_str("((_ re.^ ");
							text.push_str(&node.min.to_string());
							text.push_str(") ");
						} else {
							text.push_str("((_ re.loop ");
							text.push_str(&node.min.to_string());
							text.push(' ');
							text.push_str(&node.max.to_string());
							text.push_str(") ");
						}
						stack.push(Item::Literal(")"));
						stack.push(Item::Regex(node.begin));
					}
				}
			}
			output.flush_block()?;
		}
		Ok(())
	}

	fn is_star(&self, regex: Regex) -> bool {
		let node = self.node(regex);
		node.kind == Kind::Repeat && node.min == 0 && node.max == UNBOUNDED
	}

	fn is_star_of(&self, star: Regex, regex: Regex) -> bool {
		self.is_star(star) && self.node(star).begin == regex
	}

	fn counted(&self, regex: Regex) -> Counted {
		let node = self.node(regex);
		if node.kind == Kind::Repeat {
			Counted {
				base: node.begin,
				min: node.min,
				max: node.max,
			}
		} else {
			Counted {
				base: regex,
				min: 1,
				max: 1,
			}
		}
	}

	fn append_ranges(&self, ranges: &mut Vec<CharRange>, chars: Regex) {
		ranges.extend_from_slice(self.ranges_of(self.node(chars)));
	}

	fn append_factors(&self, factors: &mut Vec<Regex>, regex: Regex) {
		if regex == Self::EPSILON {
			return;
		}
		let node = self.node(regex);
		if node.kind == Kind::Concat {
			factors.extend_from_slice(self.children_of(node));
		} else {
			factors.push(regex);
		}
	}

	fn append_alternatives(&self, alternatives: &mut Vec<Regex>, regex: Regex) {
		let node = self.node(regex);
		if node.kind == Kind::Union {
			alternatives.extend_from_slice(self.children_of(node));
		} else {
			alternatives.push(regex);
		}
	}

	fn concat_operand_length(&self, operand: Regex) -> u64 {
		let node = self.node(operand);
		add_lengths(node.length, if node.kind == Kind::Union { 2 } else { 0 })
	}

	fn repeat_operand_length(&self, operand: Regex) -> u64 {
		let node = self.node(operand);
		add_lengths(node.length, if node.kind == Kind::Chars { 0 } else { 2 })
	}

	/// How `child` repeated `min` to `max` times is printed: in the shortest way RE2 accepts.
	fn repeat_form(&self, child: Regex, min: Count, max: Count) -> RepeatForm {
		let mut form = RepeatForm {
			braces: false,
			plain: 0,
			suffixed: 1,
			suffix: '*',
			length: 0,
		};
		if max == UNBOUNDED {
			form.plain = min.saturating_sub(1);
			form.suffix = if min == 0 { '*' } else { '+' };
		} else {
			form.plain = min;
			form.suffixed = max - min;
			form.suffix = '?';
		}
		let operand_length = self.repeat_operand_length(child);
		form.length = add_lengths(
			multiply_length(self.concat_operand_length(child), u64::from(form.plain)),
			multiply_length(add_lengths(operand_length, 1), u64::from(form.suffixed)),
		);
		let count = if max == UNBOUNDED { min } else { max };
		let single = if max == UNBOUNDED { min <= 1 } else { max == 1 };
		if single || count > MAX_BRACED_COUNT / self.node(child).copies {
			return form;
		}
		// libmata adds these lengths without saturation.
		let mut braces_length = operand_length
			.wrapping_add(2)
			.wrapping_add(num_of_digits(min));
		if max != min {
			braces_length = braces_length.wrapping_add(
				1 + if max == UNBOUNDED {
					0
				} else {
					num_of_digits(max)
				},
			);
		}
		if braces_length <= form.length {
			form = RepeatForm {
				braces: true,
				plain: 0,
				suffixed: 1,
				suffix: '*',
				length: braces_length,
			};
		}
		form
	}

	/// The regex of `kind` made of the ranges or children from `begin`, or of the child `begin` for a
	/// repetition: the regex stored already when there is one, a new one otherwise.
	fn intern(&mut self, kind: Kind, begin: usize, size: usize, min: Count, max: Count) -> Made {
		const LIMIT: usize = u32::MAX as usize;
		if self.nodes.len() >= LIMIT || self.children.len() > LIMIT || self.ranges.len() > LIMIT {
			return Err(RegexError::TooLarge.into());
		}
		self.charge_work()?;
		let mut node = Node::new(kind, begin as u32, size as u32, min, max);
		let mut hash = combine(combine(kind as u64, min), max);
		match kind {
			Kind::Epsilon => {}
			Kind::Chars => {
				for range in self.ranges_of(&node) {
					hash = combine(combine(hash, range.low), range.high);
				}
			}
			Kind::Concat | Kind::Union => {
				for &child in self.children_of(&node) {
					hash = combine(hash, child);
				}
			}
			Kind::Repeat => hash = combine(hash, node.begin),
		}
		node.hash = (hash ^ (hash >> 32)) as u32;

		let regex = self.nodes.len() as Regex;
		self.nodes.push(node);
		let Self {
			nodes,
			children,
			ranges,
			unique,
			..
		} = self;
		let entry = unique.entry(
			table_hash(node.hash),
			|&stored| nodes_equal(nodes, children, ranges, stored, regex),
			|&stored| table_hash(nodes[stored as usize].hash),
		);
		match entry {
			hashbrown::hash_table::Entry::Occupied(stored) => {
				let stored = *stored.get();
				self.nodes.pop();
				match kind {
					Kind::Chars => self.ranges.truncate(begin),
					Kind::Repeat => {}
					_ => self.children.truncate(begin),
				}
				Ok(stored)
			}
			hashbrown::hash_table::Entry::Vacant(vacant) => {
				vacant.insert(regex);
				self.describe(regex)?;
				Ok(regex)
			}
		}
	}

	/// Fills in what is derived from the parts of the new `regex`.
	fn describe(&mut self, regex: Regex) -> Result<(), Stop> {
		let mut node = *self.node(regex);
		match node.kind {
			Kind::Epsilon => {}
			Kind::Chars => {
				node.nullable = false;
				node.length = class_length(self.ranges_of(&node));
				node.alphabet = regex;
			}
			Kind::Concat => {
				for &child in self.children_of(&node) {
					let child_node = self.node(child);
					node.nullable = node.nullable && child_node.nullable;
					node.length = add_lengths(node.length, self.concat_operand_length(child));
					node.copies = node.copies.max(child_node.copies);
				}
			}
			Kind::Union => {
				node.nullable = false;
				node.length = u64::from(node.size) - 1;
				for &child in self.children_of(&node) {
					let child_node = self.node(child);
					node.nullable = node.nullable || child_node.nullable;
					node.length = add_lengths(node.length, child_node.length);
					node.copies = node.copies.max(child_node.copies);
				}
			}
			Kind::Repeat => {
				let form = self.repeat_form(node.begin, node.min, node.max);
				let child = *self.node(node.begin);
				node.nullable = node.min == 0 || child.nullable;
				node.length = form.length;
				node.copies = child.copies;
				if form.braces {
					node.copies *= if node.max == UNBOUNDED {
						node.min
					} else {
						node.max
					};
				}
				node.alphabet = child.alphabet;
			}
		}
		if self.polish && matches!(node.kind, Kind::Concat | Kind::Union) {
			// Mostly, the children are over the same characters.
			let parts = self.children_of(&node);
			node.alphabet = self.node(parts[0]).alphabet;
			if parts
				.iter()
				.any(|&part| self.node(part).alphabet != node.alphabet)
			{
				let mut merged = Vec::new();
				for &part in parts {
					self.append_ranges(&mut merged, self.node(part).alphabet);
				}
				normalize(&mut merged);
				node.alphabet = self.chars(&merged)?;
			}
		}
		self.nodes[regex as usize] = node;
		Ok(())
	}

	/// The concatenation of `factors`, none of which is `EPSILON` or a concatenation.
	fn make_concat(&mut self, factors: &mut Vec<Regex>) -> Made {
		self.depth += 1;
		if self.depth < MAX_DEPTH {
			while self.simplify_factors(factors)? {}
			self.join_runs(factors)?;
		}
		self.depth -= 1;
		match factors.len() {
			0 => Ok(Self::EPSILON),
			1 => Ok(factors[0]),
			len => {
				let begin = self.children.len();
				self.store_children(factors)?;
				self.intern(Kind::Concat, begin, len, 1, 1)
			}
		}
	}

	/// Replaces `count` factors from `position` by the factors of `replacement`.
	fn replace_factors(
		&self,
		factors: &mut Vec<Regex>,
		position: usize,
		count: usize,
		replacement: Regex,
	) {
		let mut replaced = Vec::new();
		self.append_factors(&mut replaced, replacement);
		factors.splice(position..position + count, replaced);
	}

	/// Applies one rule to neighbouring `factors`; returns whether any applied.
	fn simplify_factors(&mut self, factors: &mut Vec<Regex>) -> Result<bool, Stop> {
		for i in 0..factors.len() {
			let factor = factors[i];
			let factor_node = *self.node(factor);
			if factor_node.kind == Kind::Repeat && self.node(factor_node.begin).kind == Kind::Concat
			{
				// A repeated concatenation next to its copy: 'ab(ab)*' is '(ab)+'.
				let repeated = factor_node.begin;
				let copy = self.children_of(self.node(repeated)).to_vec();
				let n = copy.len();
				if let (Some(min), Some(max)) = (
					add_counts(factor_node.min, 1),
					add_counts(factor_node.max, 1),
				) {
					if i >= n && factors[i - n..i] == copy[..] {
						let joined = self.repeat(repeated, min, max)?;
						self.replace_factors(factors, i - n, n + 1, joined);
						return Ok(true);
					}
					if factors.len() - i > n && factors[i + 1..=i + n] == copy[..] {
						let joined = self.repeat(repeated, min, max)?;
						self.replace_factors(factors, i, n + 1, joined);
						return Ok(true);
					}
				}
			}
			if i + 1 == factors.len() {
				break;
			}
			let next = factors[i + 1];
			let lhs = self.counted(factor);
			let rhs = self.counted(next);
			if lhs.base == rhs.base && (lhs.base != factor || rhs.base != next) {
				// Repetitions of the same regex: 'aa*' is 'a+', 'a?a*' is 'a*'.
				if let (Some(min), Some(max)) =
					(add_counts(lhs.min, rhs.min), add_counts(lhs.max, rhs.max))
				{
					let joined = self.repeat(lhs.base, min, max)?;
					self.replace_factors(factors, i, 2, joined);
					return Ok(true);
				}
			}
			// A star next to what it contains: '[ab]*a?' is '[ab]*'.
			if self.is_star(factor)
				&& self.node(next).nullable
				&& self.star_contains(self.node(factor).begin, next)
			{
				factors.remove(i + 1);
				return Ok(true);
			}
			if self.is_star(next)
				&& self.node(factor).nullable
				&& self.star_contains(self.node(next).begin, factor)
			{
				factors.remove(i);
				return Ok(true);
			}
			if self.is_star(factor) && self.is_star(next) {
				// Nested stars: 'a*(ba*)*' and '(a*b)*a*' are '(a|b)*'.
				let inner = self.node(factor).begin;
				let next_inner = self.node(next).begin;
				let inner_node = self.node(inner);
				let next_inner_node = self.node(next_inner);
				let mut rest = Vec::new();
				let mut starred = NO_REGEX;
				if next_inner_node.kind == Kind::Concat
					&& self.children_of(next_inner_node).last() == Some(&factor)
				{
					let parts = self.children_of(next_inner_node);
					rest.extend_from_slice(&parts[..parts.len() - 1]);
					starred = inner;
				} else if inner_node.kind == Kind::Concat && self.children_of(inner_node)[0] == next
				{
					rest.extend_from_slice(&self.children_of(inner_node)[1..]);
					starred = next_inner;
				}
				if starred != NO_REGEX {
					let mut alternatives = vec![self.make_concat(&mut rest)?];
					self.append_alternatives(&mut alternatives, starred);
					let union = self.make_union(&mut alternatives)?;
					let star = self.repeat(union, 0, UNBOUNDED)?;
					self.replace_factors(factors, i, 2, star);
					return Ok(true);
				}
			}
		}
		Ok(false)
	}

	/// Replaces the runs of the same factor in `factors` by a repetition when that is printed shorter.
	fn join_runs(&mut self, factors: &mut Vec<Regex>) -> Result<(), Stop> {
		let mut first = 0;
		while first < factors.len() {
			let mut end = first + 1;
			while end < factors.len() && factors[end] == factors[first] {
				end += 1;
			}
			let run = end - first;
			if run == 1
				|| run >= UNBOUNDED as usize
				|| self.node(factors[first]).kind == Kind::Repeat
			{
				first += 1;
				continue;
			}
			let count = run as Count;
			if !self.repeat_form(factors[first], count, count).braces {
				first = end;
				continue;
			}
			let repeated = self.repeat(factors[first], count, count)?;
			factors.drain(first + 1..end);
			factors[first] = repeated;
			first += 1;
		}
		Ok(())
	}

	/// The union of `alternatives`, which may include `EPSILON`.
	fn make_union(&mut self, alternatives: &mut Vec<Regex>) -> Made {
		// The empty word and the optional alternatives make the whole union optional: 'a?|b' is '(a|b)?'.
		let mut optional = false;
		let mut merged = Vec::new();
		let mut num_of_chars = 0;
		let mut i = 0;
		while i < alternatives.len() {
			let node = *self.node(alternatives[i]);
			if node.kind == Kind::Epsilon
				|| (node.kind == Kind::Repeat && node.min == 0 && node.max == 1)
			{
				optional = true;
				alternatives.remove(i);
				if node.kind != Kind::Epsilon {
					self.append_alternatives(alternatives, node.begin);
				}
			} else if node.kind == Kind::Chars {
				// Single characters make one character class: 'a|b' is '[ab]'.
				self.append_ranges(&mut merged, alternatives[i]);
				num_of_chars += 1;
				if num_of_chars == 1 {
					i += 1;
				} else {
					alternatives.remove(i);
				}
			} else {
				i += 1;
			}
		}
		if num_of_chars > 1 {
			normalize(&mut merged);
			let joined = self.chars(&merged)?;
			let position = alternatives
				.iter()
				.position(|&alternative| self.node(alternative).kind == Kind::Chars)
				.expect("a character class is left");
			alternatives[position] = joined;
		}
		sort_unique(alternatives);

		self.depth += 1;
		if self.depth < MAX_DEPTH {
			self.join_repetitions(alternatives)?;
			self.drop_contained(alternatives);
			if self.factor_out(alternatives, true)? || self.factor_out(alternatives, false)? {
				if optional {
					alternatives.push(Self::EPSILON);
				}
				let factored = self.make_union(alternatives)?;
				self.depth -= 1;
				return Ok(factored);
			}
		}
		self.depth -= 1;

		let result = match alternatives.len() {
			0 => Self::EPSILON,
			1 => alternatives[0],
			len => {
				let begin = self.children.len();
				self.store_children(alternatives)?;
				self.intern(Kind::Union, begin, len, 1, 1)?
			}
		};
		if optional {
			self.repeat(result, 0, 1)
		} else {
			Ok(result)
		}
	}

	/// Joins the repetitions of the same regex in `alternatives` whose counts overlap or follow each other:
	/// 'a|a+' is 'a+', 'a|a{2,3}' is 'a{1,3}'.
	fn join_repetitions(&mut self, alternatives: &mut Vec<Regex>) -> Result<(), Stop> {
		let mut repetitions: Vec<Counted> = alternatives
			.iter()
			.map(|&alternative| self.counted(alternative))
			.collect();
		// The joined counts do not depend on the order of the ties.
		repetitions.sort_by_key(|repetition| (repetition.base, repetition.min));
		let mut joined = false;
		let mut last = 0;
		for i in 1..repetitions.len() {
			let current = repetitions[i];
			let previous = &mut repetitions[last];
			if current.base == previous.base
				&& (previous.max == UNBOUNDED || current.min <= previous.max + 1)
			{
				previous.max = previous.max.max(current.max);
				joined = true;
			} else {
				last += 1;
				repetitions[last] = current;
			}
		}
		if !joined {
			return Ok(());
		}
		repetitions.truncate(last + 1);
		alternatives.clear();
		for repetition in repetitions {
			alternatives.push(self.repeat(repetition.base, repetition.min, repetition.max)?);
		}
		sort_unique(alternatives);
		Ok(())
	}

	/// Removes the `alternatives` contained in another one that is a star or a plus: 'ab|[ab]*' is '[ab]*'.
	fn drop_contained(&self, alternatives: &mut Vec<Regex>) {
		for alternative in alternatives.clone() {
			let node = self.node(alternative);
			if node.kind != Kind::Repeat || node.max != UNBOUNDED || node.min > 1 {
				continue;
			}
			// Two alternatives may contain each other; one of them has to stay.
			if alternatives.binary_search(&alternative).is_err() {
				continue;
			}
			alternatives.retain(|&other| {
				!(other != alternative
					&& (node.min == 0 || !self.node(other).nullable)
					&& self.star_contains(node.begin, other))
			});
		}
	}

	/// Moves what the alternatives start with (`prefix`) or end with out of the union: 'ab|ac' is 'a[bc]'.
	/// Returns whether `alternatives` changed.
	fn factor_out(&mut self, alternatives: &mut Vec<Regex>, prefix: bool) -> Result<bool, Stop> {
		if alternatives.len() < 2 {
			return Ok(false);
		}
		let all: Vec<Vec<Regex>> = alternatives
			.iter()
			.map(|&alternative| {
				let mut factors = Vec::new();
				self.append_factors(&mut factors, alternative);
				// The common end is the common start of the reversed factors.
				if !prefix {
					factors.reverse();
				}
				factors
			})
			.collect();
		// libmata's sort leaves the alternatives of the same first factor in an order of its own.
		let mut order: Vec<(Regex, u32)> = all
			.iter()
			.zip(0..)
			.map(|(factors, index)| (factors[0], index))
			.collect();
		cxx_sort::sort(&mut order, |lhs, rhs| lhs.0 < rhs.0);

		let mut changed = false;
		let mut result = Vec::new();
		let mut first = 0;
		while first < order.len() {
			let mut end = first + 1;
			while end < order.len() && order[end].0 == order[first].0 {
				end += 1;
			}
			if end - first == 1 {
				result.push(alternatives[order[first].1 as usize]);
				first = end;
				continue;
			}
			changed = true;
			let pattern = &all[order[first].1 as usize];
			let mut common = pattern.len();
			for &(_, index) in &order[first + 1..end] {
				let factors = &all[index as usize];
				let differing = factors
					.iter()
					.zip(pattern)
					.take_while(|(lhs, rhs)| lhs == rhs)
					.count();
				common = common.min(differing);
			}
			let mut rests = Vec::with_capacity(end - first);
			for &(_, index) in &order[first..end] {
				let mut rest = all[index as usize][common..].to_vec();
				if !prefix {
					rest.reverse();
				}
				rests.push(self.make_concat(&mut rest)?);
			}
			let mut factored = pattern[..common].to_vec();
			if !prefix {
				factored.reverse();
			}
			let mut rest_factors = Vec::new();
			let union = self.make_union(&mut rests)?;
			self.append_factors(&mut rest_factors, union);
			if prefix {
				factored.extend_from_slice(&rest_factors);
			} else {
				factored.splice(0..0, rest_factors);
			}
			result.push(self.make_concat(&mut factored)?);
			first = end;
		}
		if changed {
			*alternatives = result;
		}
		Ok(changed)
	}

	/// Is every word of `regex` in the star of `starred`? May answer no when it is.
	fn star_contains(&self, starred: Regex, regex: Regex) -> bool {
		let mut budget = CONTAINMENT_BUDGET;
		self.star_contains_within(starred, regex, &mut budget)
	}

	fn star_contains_within(&self, starred: Regex, regex: Regex, budget: &mut u32) -> bool {
		if regex == Self::EPSILON || regex == starred {
			return true;
		}
		if *budget == 0 {
			return false;
		}
		*budget -= 1;
		let star_node = self.node(starred);
		let node = self.node(regex);
		let alternatives: &[Regex] = if star_node.kind == Kind::Union {
			self.children_of(star_node)
		} else {
			&[]
		};
		if alternatives.binary_search(&regex).is_ok() {
			return true;
		}
		// A word over the characters that are words of the starred regex by themselves.
		let mut single_chars = if star_node.kind == Kind::Chars {
			starred
		} else {
			NO_REGEX
		};
		for &alternative in alternatives {
			if self.node(alternative).kind == Kind::Chars {
				single_chars = alternative;
			}
		}
		if single_chars != NO_REGEX
			&& node.alphabet != NO_REGEX
			&& is_subset(
				self.ranges_of(self.node(node.alphabet)),
				self.ranges_of(self.node(single_chars)),
			) {
			return true;
		}
		match node.kind {
			Kind::Repeat => self.star_contains_within(starred, node.begin, budget),
			Kind::Concat | Kind::Union => self
				.children_of(node)
				.iter()
				.all(|&child| self.star_contains_within(starred, child, budget)),
			_ => false,
		}
	}

	/// Collects in `alternatives` what the starred `body` can be replaced with: in a star, 'a*', 'a+' and 'a?'
	/// are 'a', a concatenation of regexes that accept the empty word is their union, and an alternative
	/// contained in the star of the others is not needed. Returns whether that differs from `body`.
	fn star_alternatives(
		&mut self,
		body: Regex,
		alternatives: &mut Vec<Regex>,
	) -> Result<bool, Stop> {
		let mut changed = false;
		let mut pending = vec![body];
		while let Some(regex) = pending.pop() {
			let node = self.node(regex);
			if node.kind == Kind::Union || (node.kind == Kind::Concat && node.nullable) {
				pending.extend_from_slice(self.children_of(node));
				changed = changed || node.kind == Kind::Concat;
			} else if node.kind == Kind::Repeat && node.min <= 1 {
				pending.push(node.begin);
				changed = true;
			} else {
				alternatives.push(regex);
			}
		}
		sort_unique(alternatives);
		if alternatives.len() > MAX_STAR_ALTERNATIVES {
			return Ok(changed);
		}
		self.depth += 1;
		let mut i = 0;
		while alternatives.len() > 1 && i < alternatives.len() {
			let candidate = alternatives[i];
			let contained = self.node(candidate).kind != Kind::Chars && {
				let mut others = alternatives.clone();
				others.remove(i);
				let union = self.make_union(&mut others)?;
				self.star_contains(union, candidate)
			};
			if contained {
				alternatives.remove(i);
				changed = true;
			} else {
				i += 1;
			}
		}
		self.depth -= 1;
		Ok(changed)
	}

	fn store_children(&mut self, added: &[Regex]) -> Result<(), Stop> {
		if self.polish
			&& (self.children.len() > MAX_POLISHED_CHILDREN
				|| added.len() > MAX_POLISHED_CHILDREN - self.children.len())
		{
			return Err(Stop::Storage);
		}
		self.children.extend_from_slice(added);
		Ok(())
	}
}

fn nodes_equal(
	nodes: &[Node],
	children: &[Regex],
	ranges: &[CharRange],
	lhs: Regex,
	rhs: Regex,
) -> bool {
	let left = &nodes[lhs as usize];
	let right = &nodes[rhs as usize];
	if left.kind != right.kind
		|| left.size != right.size
		|| left.min != right.min
		|| left.max != right.max
	{
		return false;
	}
	let span = |node: &Node| node.begin as usize..(node.begin + node.size) as usize;
	match left.kind {
		Kind::Epsilon => true,
		Kind::Chars => ranges[span(left)] == ranges[span(right)],
		Kind::Concat | Kind::Union => children[span(left)] == children[span(right)],
		Kind::Repeat => left.begin == right.begin,
	}
}

fn sort_unique(regexes: &mut Vec<Regex>) {
	regexes.sort_unstable();
	regexes.dedup();
}
