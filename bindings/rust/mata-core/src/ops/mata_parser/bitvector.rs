use std::collections::HashMap;

use hashbrown::HashTable;

use super::{Namings, ParseError, Section, StateNames, Token, set_finals};
use crate::hash::hash_mix;
use crate::{Nfa, State, Symbol};

pub(super) struct StateSelection<'s> {
	pub(super) names: Vec<&'s str>,
	pub(super) complement: bool,
}

/// The state names mentioned by the formula, except that true and a right-associated conjunction
/// of negations select the complement for finals. Initial constants name states like other operands.
pub(super) fn state_selection<'s>(
	tokens: &'s [Token<'_>],
	final_: bool,
) -> Result<StateSelection<'s>, ParseError> {
	#[derive(Clone, Copy)]
	enum Shape {
		Other,
		Negation,
		ConjunctionOfNegations,
	}

	let mut formula = Formula::default();
	formula.parse(tokens, true, false)?;
	let postfix = &formula.postfix;
	if final_
		&& let [Part::Name(name, _)] = postfix.as_slice()
		&& let Some(value) = constant(name)
	{
		return Ok(StateSelection {
			names: Vec::new(),
			complement: value,
		});
	}

	let mut names = Vec::new();
	let mut shapes = Vec::new();
	let mut has_operator = false;
	for &part in postfix {
		match part {
			Part::Name(name, _) => {
				names.push(name);
				shapes.push(Shape::Other);
			}
			Part::Op(Op::Not) => {
				has_operator = true;
				*shapes.last_mut().ok_or_else(malformed_formula)? = Shape::Negation;
			}
			Part::Op(op @ (Op::And | Op::Or)) => {
				has_operator = true;
				let right = shapes.pop().ok_or_else(malformed_formula)?;
				let left = shapes.last_mut().ok_or_else(malformed_formula)?;
				*left = if op == Op::And
					&& matches!(left, Shape::Negation)
					&& matches!(right, Shape::Negation | Shape::ConjunctionOfNegations)
				{
					Shape::ConjunctionOfNegations
				} else {
					Shape::Other
				};
			}
			Part::Op(Op::Open) | Part::Close => unreachable!(),
		}
	}
	if has_operator && shapes.len() != 1 {
		return Err(malformed_formula());
	}
	Ok(StateSelection {
		names,
		complement: final_
			&& matches!(
				shapes.as_slice(),
				[Shape::Negation | Shape::ConjunctionOfNegations]
			),
	})
}

fn constant(name: &str) -> Option<bool> {
	match name {
		"\\true" => Some(true),
		"\\false" => Some(false),
		_ => None,
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
	Or,
	And,
	Not,
	Open,
}

impl Op {
	fn pops(self, stacked: Self) -> bool {
		// The general reader associates conjunctions to the right, but disjunctions to the left.
		stacked != Self::Open && (self == Self::Or || (self == Self::And && stacked == Self::Not))
	}
}

#[derive(Clone, Copy)]
enum Part<'s> {
	Name(&'s str, bool),
	Op(Op),
	Close,
}

impl<'s> Part<'s> {
	fn from_token(token: &'s Token<'_>, key: bool, state_position: bool) -> Self {
		if key {
			// Unlike the transition body, the general reader drops quotation before parsing key values.
			let text = token.text();
			return match text.as_bytes() {
				[b'!', ..] => Self::Op(Op::Not),
				[b'&', ..] => Self::Op(Op::And),
				[b'|', ..] => Self::Op(Op::Or),
				[b'('] => Self::Op(Op::Open),
				[b')'] => Self::Close,
				_ => Self::Name(text, true),
			};
		}
		match token {
			Token::Name(name, _) => Self::Name(name, state_position),
			Token::Not => Self::Op(Op::Not),
			Token::And => Self::Op(Op::And),
			Token::Or => Self::Op(Op::Or),
			Token::Open => Self::Op(Op::Open),
			Token::Close => Self::Close,
			Token::Predicate(_) => unreachable!("a raw predicate must be tokenized first"),
		}
	}
}

fn malformed_formula() -> ParseError {
	ParseError::new("malformed Boolean formula")
}

#[derive(Default)]
struct Formula<'s> {
	postfix: Vec<Part<'s>>,
	operators: Vec<Op>,
	operands: Vec<Bdd>,
}

impl<'s> Formula<'s> {
	fn parse(
		&mut self,
		tokens: &'s [Token<'_>],
		key: bool,
		last_is_state: bool,
	) -> Result<(), ParseError> {
		self.parse_parts(tokens.iter().enumerate().map(|(index, token)| {
			Part::from_token(token, key, last_is_state && index + 1 == tokens.len())
		}))
	}

	fn parse_raw(&mut self, text: &'s str, tokens: &mut Vec<Token<'s>>) -> Result<(), ParseError> {
		super::tokenize(text, tokens)?;
		self.parse_parts(tokens.drain(..).map(|token| match token {
			Token::Name(std::borrow::Cow::Borrowed(name), _) => Part::Name(name, false),
			Token::Not => Part::Op(Op::Not),
			Token::And => Part::Op(Op::And),
			Token::Or => Part::Op(Op::Or),
			Token::Open => Part::Op(Op::Open),
			Token::Close => Part::Close,
			_ => unreachable!("raw predicates lack quoted names and have been tokenized"),
		}))
	}

	fn parse_parts(&mut self, parts: impl Iterator<Item = Part<'s>>) -> Result<(), ParseError> {
		self.postfix.clear();
		self.operators.clear();
		for part in parts {
			match part {
				part @ Part::Name(..) => self.postfix.push(part),
				Part::Op(Op::Open) => self.operators.push(Op::Open),
				Part::Op(op) => {
					while self.operators.last().is_some_and(|&top| op.pops(top)) {
						self.postfix.push(Part::Op(self.operators.pop().unwrap()));
					}
					self.operators.push(op);
				}
				Part::Close => loop {
					match self.operators.pop() {
						Some(Op::Open) => break,
						Some(op) => self.postfix.push(Part::Op(op)),
						None => {
							return Err(ParseError::new("unbalanced Boolean formula parentheses"));
						}
					}
				},
			}
		}
		while let Some(op) = self.operators.pop() {
			if op == Op::Open {
				return Err(ParseError::new("unbalanced Boolean formula parentheses"));
			}
			self.postfix.push(Part::Op(op));
		}
		Ok(())
	}

	fn bdd(&mut self, namings: &Namings<'_>, bdds: &mut Bdds<'s>) -> Result<Bdd, ParseError> {
		self.operands.clear();
		for &part in &self.postfix {
			match part {
				Part::Name(text, state_position) => {
					let name = namings.operand_name(text, state_position)?;
					self.operands.push(bdds.atom(name, constant(text)));
				}
				Part::Op(Op::Not) => {
					*self.operands.last_mut().ok_or_else(malformed_formula)? ^= 1;
				}
				Part::Op(op @ (Op::And | Op::Or)) => {
					let rhs = self.operands.pop().ok_or_else(malformed_formula)?;
					let lhs = self.operands.last_mut().ok_or_else(malformed_formula)?;
					*lhs = if op == Op::And {
						bdds.and(*lhs, rhs)
					} else {
						bdds.and(*lhs ^ 1, rhs ^ 1) ^ 1
					};
				}
				Part::Op(Op::Open) | Part::Close => unreachable!(),
			}
		}
		match self.operands.as_slice() {
			&[predicate] => Ok(predicate),
			_ => Err(malformed_formula()),
		}
	}
}

// A reduced ordered BDD with complemented edges. Zero and one are false and true; the low bit
// negates an edge, and every stored node has an uncomplemented low child.
type Bdd = usize;
type Pair = (Bdd, Bdd);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Node {
	var: usize,
	low: Bdd,
	high: Bdd,
}

impl Node {
	fn hash(self) -> u64 {
		hash_mix(
			(self.low as u64).rotate_left(32)
				^ self.high as u64
				^ (self.var as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
		)
	}
}

fn product_hash((lhs, rhs): Pair) -> usize {
	let packed = (lhs as u64).rotate_left(32) ^ rhs as u64;
	let mixed = packed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
	(mixed ^ (mixed >> 32)) as usize
}

#[derive(Clone, Copy)]
struct CachedProduct {
	pair: Pair,
	result: Bdd,
}

impl CachedProduct {
	const EMPTY: Self = Self {
		pair: (0, 0),
		result: 0,
	};
}

struct Product {
	pair: Pair,
	var: usize,
	high: Pair,
	low: Option<Bdd>,
}

#[derive(Default)]
struct Bdds<'s> {
	variables: HashMap<&'s str, Bdd>,
	nodes: Vec<Node>,
	unique: HashTable<usize>,
	products: Vec<CachedProduct>,
	pending: Vec<Product>,
}

impl<'s> Bdds<'s> {
	fn atom(&mut self, name: &'s str, value: Option<bool>) -> Bdd {
		if let Some(value) = value {
			return usize::from(value);
		}
		if let Some(&known) = self.variables.get(name) {
			return known;
		}
		let var = self.variables.len();
		let edge = self.intern(var, 0, 1);
		self.variables.insert(name, edge);
		edge
	}

	fn intern(&mut self, var: usize, low: Bdd, high: Bdd) -> Bdd {
		if low == high {
			return low;
		}
		let negated = low & 1;
		let node = Node {
			var,
			low: low ^ negated,
			high: high ^ negated,
		};
		let hash = node.hash();
		if let Some(&known) = self.unique.find(hash, |&id| self.nodes[id] == node) {
			return ((known + 1) << 1) ^ negated;
		}
		let id = self.nodes.len();
		self.nodes.push(node);
		self.unique
			.insert_unique(hash, id, |&id| self.nodes[id].hash());
		((id + 1) << 1) ^ negated
	}

	fn cofactors(&self, edge: Bdd) -> Node {
		let mut node = self.nodes[(edge >> 1) - 1];
		node.low ^= edge & 1;
		node.high ^= edge & 1;
		node
	}

	fn known_product(&self, pair @ (lhs, rhs): Pair) -> Option<Bdd> {
		match lhs {
			0 => Some(0),
			1 => Some(rhs),
			_ if lhs == rhs => Some(lhs),
			_ if lhs ^ 1 == rhs => Some(0),
			_ if !self.products.is_empty() => {
				let entry = self.products[product_hash(pair) & (self.products.len() - 1)];
				(entry.pair == pair).then_some(entry.result)
			}
			_ => None,
		}
	}

	/// Collisions only discard memoized results; the unique table still proves node identity.
	fn cache_product(&mut self, pair: Pair, result: Bdd) {
		const MAX_SLOTS: usize = 1 << 18;
		if self.nodes.len() > self.products.len() && self.products.len() < MAX_SLOTS {
			let size = self.nodes.len().next_power_of_two().clamp(256, MAX_SLOTS);
			let mut larger = vec![CachedProduct::EMPTY; size];
			for &entry in &self.products {
				if entry.pair.0 != 0 {
					larger[product_hash(entry.pair) & (size - 1)] = entry;
				}
			}
			self.products = larger;
		}
		let index = product_hash(pair) & (self.products.len() - 1);
		self.products[index] = CachedProduct { pair, result };
	}

	fn and(&mut self, lhs: Bdd, rhs: Bdd) -> Bdd {
		fn ordered(lhs: Bdd, rhs: Bdd) -> Pair {
			if lhs < rhs { (lhs, rhs) } else { (rhs, lhs) }
		}

		let mut pair = ordered(lhs, rhs);
		loop {
			let Some(mut result) = self.known_product(pair) else {
				let lhs = self.cofactors(pair.0);
				let rhs = self.cofactors(pair.1);
				let var = lhs.var.min(rhs.var);
				let (left_low, left_high) = if lhs.var == var {
					(lhs.low, lhs.high)
				} else {
					(pair.0, pair.0)
				};
				let (right_low, right_high) = if rhs.var == var {
					(rhs.low, rhs.high)
				} else {
					(pair.1, pair.1)
				};
				self.pending.push(Product {
					pair,
					var,
					high: ordered(left_high, right_high),
					low: None,
				});
				pair = ordered(left_low, right_low);
				continue;
			};
			loop {
				let Some(parent) = self.pending.last_mut() else {
					return result;
				};
				if let Some(low) = parent.low {
					let var = parent.var;
					let parent_pair = parent.pair;
					self.pending.pop();
					result = self.intern(var, low, result);
					self.cache_product(parent_pair, result);
				} else {
					parent.low = Some(result);
					pair = parent.high;
					break;
				}
			}
		}
	}

	fn partition(&mut self, predicates: &[Bdd]) -> Result<Vec<Vec<Symbol>>, ParseError> {
		struct Region {
			bdd: Bdd,
			sources: Vec<usize>,
		}
		let mut current = vec![Region {
			bdd: 1,
			sources: Vec::new(),
		}];
		let mut next = Vec::new();
		for (index, &predicate) in predicates.iter().enumerate() {
			for mut region in current.drain(..) {
				let positive = self.and(region.bdd, predicate);
				if positive == region.bdd {
					region.sources.push(index);
				} else if positive != 0 {
					let mut sources = region.sources.clone();
					sources.push(index);
					next.push(Region {
						bdd: positive,
						sources,
					});
					region.bdd = self.and(region.bdd, predicate ^ 1);
				}
				// Number the nonempty intersection before the nonempty difference, as libmata does.
				next.push(region);
			}
			std::mem::swap(&mut current, &mut next);
		}
		if current.len() > Symbol::MAX as usize {
			return Err(ParseError::new("bitvector minterm space exhausted"));
		}
		let mut minterms = vec![Vec::new(); predicates.len()];
		for (symbol, region) in current.into_iter().enumerate() {
			for source in region.sources {
				minterms[source].push(symbol as Symbol);
			}
		}
		Ok(minterms)
	}
}

struct Transition {
	source: State,
	predicate: usize,
	target: State,
}

fn read_section<'s>(
	section: &'s Section<'_>,
	bdds: &mut Bdds<'s>,
	predicates: &mut Vec<Bdd>,
	predicate_index: &mut HashMap<Bdd, usize>,
) -> Result<(Nfa, StateNames<'s>, Vec<Transition>), ParseError> {
	let namings = Namings::from_section(section)?;
	let initial = state_selection(section.selection("Initial"), false)?;
	let final_ = state_selection(section.selection("Final"), true)?;
	let mut nfa = Nfa::new();
	let mut names = StateNames::new(section.body_ends.len());
	for name in initial.names {
		nfa.initial
			.insert(names.id(namings.operand_name(name, true)?));
	}
	let mut transitions = Vec::with_capacity(section.body_ends.len());
	let mut formula = Formula::default();
	let mut cached = HashMap::<&[Token<'_>], Bdd>::new();
	let mut raw_cache = HashMap::<&str, Bdd>::new();
	let mut raw_tokens = Vec::new();
	for line in section.transitions() {
		let [source, rest @ .., last] = line else {
			return Err(ParseError::new(
				"bitvector transition needs a source, formula, and target",
			));
		};
		let source = namings.operand_name(source.name()?, true)?;
		let (bdd, target) = if let [Token::Predicate(predicate)] = rest {
			let target = namings.operand_name(last.name()?, true)?;
			let bdd = if let Some(&known) = raw_cache.get(predicate) {
				known
			} else {
				formula.parse_raw(predicate, &mut raw_tokens)?;
				let bdd = formula.bdd(&namings, bdds)?;
				raw_cache.insert(predicate, bdd);
				bdd
			};
			(bdd, target)
		} else if matches!(rest.last(), Some(Token::And)) {
			// The written-out target belongs to the whole formula. It must be the RHS of its root,
			// so e.g. `(a & b) & q` works but `a & b & q` does not (right association).
			formula.parse(&line[1..], false, true)?;
			let [
				predicate @ ..,
				Part::Name(target, positional),
				Part::Op(Op::And | Op::Or),
			] = formula.postfix.as_slice()
			else {
				return Err(ParseError::new(
					"bitvector transition needs a formula and a target operand",
				));
			};
			let target = namings.operand_name(target, *positional)?;
			let predicate_len = predicate.len();
			formula.postfix.truncate(predicate_len);
			(formula.bdd(&namings, bdds)?, target)
		} else {
			let target = namings.operand_name(last.name()?, true)?;
			let bdd = if let Some(&found) = cached.get(rest) {
				found
			} else {
				formula.parse(rest, false, false)?;
				let bdd = formula.bdd(&namings, bdds)?;
				cached.insert(rest, bdd);
				bdd
			};
			(bdd, target)
		};
		if bdd == 0 {
			// False transitions allocate neither endpoint, even if the final formula excludes it.
			continue;
		}
		let predicate = *predicate_index.entry(bdd).or_insert_with(|| {
			predicates.push(bdd);
			predicates.len() - 1
		});
		let source = names.id(source);
		let target = names.id(target);
		transitions.push(Transition {
			source,
			predicate,
			target,
		});
	}
	set_finals(&mut nfa, &mut names, &namings, final_)?;
	Ok((nfa, names, transitions))
}

/// Read all bitvector sections over one predicate partition; the caller names the used raw minterms.
pub(super) fn build(sections: &[&Section<'_>]) -> Result<Vec<Nfa>, ParseError> {
	build_with_names(sections).map(|automata| automata.into_iter().map(|(aut, _)| aut).collect())
}

type NamedStates = Vec<(State, String)>;

/// As [`build`], also returning the local state names of each section for external renaming.
pub(super) fn build_with_names(
	sections: &[&Section<'_>],
) -> Result<Vec<(Nfa, NamedStates)>, ParseError> {
	let mut bdds = Bdds::default();
	let mut predicates = Vec::new();
	let mut predicate_index = HashMap::new();
	let parsed = sections
		.iter()
		.map(|&section| read_section(section, &mut bdds, &mut predicates, &mut predicate_index))
		.collect::<Result<Vec<_>, _>>()?;
	let minterms = bdds.partition(&predicates)?;
	drop(bdds);
	drop(predicate_index);
	Ok(parsed
		.into_iter()
		.map(|(mut nfa, names, transitions)| {
			for Transition {
				source,
				predicate,
				target,
			} in transitions
			{
				for &symbol in &minterms[predicate] {
					nfa.add_transition(source, symbol, target);
				}
			}
			(nfa, super::local_names(&names))
		})
		.collect())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn name(text: &str) -> Token<'_> {
		Token::Name(text.into(), false)
	}

	fn section<'s>(final_: Vec<Token<'s>>, transitions: Vec<Vec<Token<'s>>>) -> Section<'s> {
		let mut section = Section {
			kind: "NFA-bits",
			keys: HashMap::from([
				("Alphabet-auto", vec![]),
				("Initial", vec![name("q0")]),
				("Final", final_),
			]),
			..Section::default()
		};
		for line in transitions {
			section.body.extend(line);
			section.body_ends.push(section.body.len());
		}
		section
	}

	#[test]
	fn shared_minterms_follow_input_predicate_order() {
		let x = section(
			vec![name("q1")],
			vec![vec![name("q0"), name("x"), name("q1")]],
		);
		let y = section(
			vec![name("q1")],
			vec![vec![
				name("q0"),
				Token::Name("&".into(), true),
				Token::And,
				name("q1"),
			]],
		);
		let not_x = section(
			vec![name("q1")],
			vec![vec![name("q0"), Token::Not, name("x"), name("q1")]],
		);
		let nfas = build(&[&x, &y, &not_x]).unwrap();
		for (nfa, accepted) in nfas.iter().zip([[0, 1], [0, 2], [2, 3]]) {
			for symbol in 0..4 {
				assert_eq!(nfa.is_in_lang(&[symbol], false), accepted.contains(&symbol));
			}
		}
	}

	#[test]
	fn complement_finals_only_consider_existing_states() {
		let mut bits = section(
			vec![
				Token::Not,
				name("q2"),
				Token::And,
				Token::Not,
				name("qAbsent"),
			],
			vec![
				vec![name("qGhost"), name("\\false"), name("\\true")],
				vec![name("q0"), name("\\true"), name("q1")],
			],
		);
		bits.keys.insert("Initial", vec![name("q0"), name("q2")]);
		let nfas = build(&[&bits]).unwrap();
		assert_eq!(nfas[0].num_states(), 3);
		assert!(nfas[0].is_in_lang(&[], false));
		assert!(nfas[0].is_in_lang(&[0], false));
		assert!(!nfas[0].is_in_lang(&[0, 0], false));
	}

	#[test]
	fn joined_target_requires_parentheses_around_a_conjunction() {
		let mut bits = section(
			vec![name("q1")],
			vec![vec![
				name("q0"),
				name("x"),
				Token::And,
				name("y"),
				Token::And,
				name("q1"),
			]],
		);
		assert!(build(&[&bits]).is_err());
		bits.body.insert(1, Token::Open);
		bits.body.insert(5, Token::Close);
		bits.body_ends[0] += 2;
		assert!(build(&[&bits]).unwrap()[0].is_in_lang(&[0], false));
	}

	#[test]
	fn enumerated_names_take_precedence_over_markers() {
		let mut enumerated = section(
			vec![name("target state")],
			vec![vec![
				Token::Name("source state".into(), true),
				name("nletter"),
				Token::Name("target state".into(), true),
			]],
		);
		enumerated.keys.remove("Alphabet-auto");
		enumerated
			.keys
			.insert("Alphabet-enum", vec![name("nletter")]);
		enumerated
			.keys
			.insert("Initial", vec![name("source state")]);
		enumerated.keys.insert(
			"States-enum",
			vec![name("source state"), name("target state")],
		);
		let mut marked = section(
			vec![name("q1")],
			vec![vec![name("q0"), name("nletter"), name("q1")]],
		);
		marked.keys.remove("Alphabet-auto");
		let nfas = build(&[&enumerated, &marked]).unwrap();
		assert!(nfas[0].is_in_lang(&[1], false));
		assert!(!nfas[0].is_in_lang(&[2], false));
		assert!(nfas[1].is_in_lang(&[2], false));
		assert!(!nfas[1].is_in_lang(&[1], false));
	}

	#[test]
	fn general_final_formula_collects_names_if_not_a_right_spine_of_negations() {
		let bits = section(
			vec![
				Token::Open,
				Token::Not,
				name("q0"),
				Token::And,
				Token::Not,
				name("q1"),
				Token::Close,
				Token::And,
				Token::Not,
				name("q2"),
			],
			vec![],
		);
		let nfas = build(&[&bits]).unwrap();
		assert!(nfas[0].is_in_lang(&[], false));
		assert_eq!(nfas[0].num_states(), 3);
	}

	#[test]
	fn many_variables_do_not_require_their_truth_table() {
		let mut line = vec![name("q0")];
		for index in 0..80 {
			if index != 0 {
				line.push(Token::And);
			}
			line.push(Token::Name(format!("x{index}").into(), false));
		}
		line.push(name("q1"));
		let narrow = section(vec![name("q1")], vec![line]);
		let broad = section(
			vec![name("q1")],
			vec![vec![name("q0"), name("\\true"), name("q1")]],
		);
		let nfas = build(&[&narrow, &broad]).unwrap();
		assert!(nfas[0].is_in_lang(&[0], false));
		assert!(!nfas[0].is_in_lang(&[1], false));
		assert!(nfas[1].is_in_lang(&[0], false));
		assert!(nfas[1].is_in_lang(&[1], false));
		assert!(!nfas[1].is_in_lang(&[2], false));
	}
}
