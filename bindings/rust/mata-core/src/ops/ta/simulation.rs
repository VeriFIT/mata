use std::collections::VecDeque;

use crate::State;
use crate::ops::simulation::SimulationRelation;
use crate::ta::{Error, Ta, Transition, state_from_index};

use super::abstraction::quotient_by_blocks;

/// The direction of ranked tree simulation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SimulationDirection {
	/// Compare rules by their roots, requiring pairwise simulation of their ordered children.
	#[default]
	Downward,
	/// Compare accepting contexts, using downward simulation on siblings.
	Upward,
}

/// A packed simulation relation in which `get(q, r)` means `r` simulates `q`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
	size: usize,
	words: Vec<u64>,
}

impl Relation {
	fn new(size: usize, initial: bool) -> Self {
		Self {
			size,
			words: vec![if initial { u64::MAX } else { 0 }; (size * size).div_ceil(64)],
		}
	}

	/// The number of states in the relation's domain.
	#[must_use]
	pub const fn size(&self) -> usize {
		self.size
	}

	/// Whether `r` simulates `q`. Out-of-domain states are not related.
	#[must_use]
	pub fn get(&self, q: usize, r: usize) -> bool {
		if q >= self.size || r >= self.size {
			return false;
		}
		let bit = q * self.size + r;
		self.words[bit / 64] & (1 << (bit % 64)) != 0
	}

	fn set(&mut self, q: usize, r: usize, related: bool) {
		let bit = q * self.size + r;
		let mask = 1 << (bit % 64);
		if related {
			self.words[bit / 64] |= mask;
		} else {
			self.words[bit / 64] &= !mask;
		}
	}

	fn refine(&mut self, mut keeps: impl FnMut(&Self, State, State) -> bool) {
		loop {
			let mut changed = false;
			for q in 0..self.size {
				for r in 0..self.size {
					if self.get(q, r) && !keeps(self, q as State, r as State) {
						self.set(q, r, false);
						changed = true;
					}
				}
			}
			if !changed {
				break;
			}
		}
	}
}

impl SimulationRelation for Relation {
	fn get(&self, p: usize, q: usize) -> bool {
		self.get(p, q)
	}
}

/// Computes maximal downward or downward-parameterized upward simulation.
///
/// # Errors
///
/// If the automaton is invalid.
pub fn compute_simulation(aut: &Ta, direction: SimulationDirection) -> Result<Relation, Error> {
	aut.validate()?;
	let downward = downward(aut);
	Ok(match direction {
		SimulationDirection::Downward => downward,
		SimulationDirection::Upward => upward(aut, &downward),
	})
}

/// Quotients mutual downward simulation and trims the result.
///
/// # Errors
///
/// If the automaton is invalid, or the requested direction is upward. Upward simulation alone is
/// not sound for reduction; see [`reduce_by_composed_simulation`].
pub fn reduce_by_simulation(aut: &Ta, direction: SimulationDirection) -> Result<Ta, Error> {
	aut.validate()?;
	if direction == SimulationDirection::Upward {
		return Err(Error::Unsupported(
			"upward simulation alone is not a sound tree automaton reduction",
		));
	}
	quotient(aut, &downward(aut))
}

/// Quotients mutual downward-extensible composed simulation and trims the result.
///
/// # Errors
///
/// If the automaton is invalid.
pub fn reduce_by_composed_simulation(aut: &Ta) -> Result<Ta, Error> {
	aut.validate()?;
	let down = downward(aut);
	let up = upward(aut, &down);
	let n = aut.num_of_states();
	let mut composed = Relation::new(n, false);
	let mut missing = VecDeque::new();
	for q in 0..n {
		for r in 0..n {
			if (0..n).any(|s| down.get(q, s) && up.get(r, s)) {
				composed.set(q, r, true);
			} else {
				missing.push_back((q, r));
			}
		}
	}
	// Close each surviving row under downward simulation on its right endpoint.
	while let Some((q, s)) = missing.pop_front() {
		for r in 0..n {
			if down.get(r, s) && composed.get(q, r) {
				composed.set(q, r, false);
				missing.push_back((q, r));
			}
		}
	}
	quotient(aut, &composed)
}

fn downward(aut: &Ta) -> Relation {
	let mut relation = Relation::new(aut.num_of_states(), true);
	relation.refine(|relation, q, r| {
		aut.delta[q].iter().all(|source| {
			aut.delta[r].iter().any(|candidate| {
				source.symbol == candidate.symbol
					&& source
						.children
						.iter()
						.zip(&candidate.children)
						.all(|(&left, &right)| relation.get(left as usize, right as usize))
			})
		})
	});
	relation
}

pub(super) fn contexts(aut: &Ta) -> Vec<Vec<(&Transition, usize)>> {
	let mut result = vec![Vec::new(); aut.num_of_states()];
	for rule in aut.delta.iter() {
		for (hole, &child) in rule.children.iter().enumerate() {
			result[child as usize].push((rule, hole));
		}
	}
	result
}

fn upward(aut: &Ta, downward: &Relation) -> Relation {
	let n = aut.num_of_states();
	let mut relation = Relation::new(n, true);
	for &q in &aut.final_ {
		for r in 0..n {
			if !aut.final_.contains(r as State) {
				relation.set(q as usize, r, false);
			}
		}
	}
	let environments = contexts(aut);
	relation.refine(|upward, q, r| {
		environments[q as usize].iter().all(|&(source, hole)| {
			environments[r as usize].iter().any(|&(candidate, other)| {
				hole == other
					&& source.symbol == candidate.symbol
					&& upward.get(source.target as usize, candidate.target as usize)
					&& source
						.children
						.iter()
						.zip(&candidate.children)
						.enumerate()
						.all(|(position, (&left, &right))| {
							position == hole || downward.get(left as usize, right as usize)
						})
			})
		})
	});
	relation
}

fn quotient(aut: &Ta, relation: &Relation) -> Result<Ta, Error> {
	let mut block = vec![State::MAX; relation.size()];
	let mut count = 0;
	for q in 0..relation.size() {
		if block[q] != State::MAX {
			continue;
		}
		let id = state_from_index(count)?;
		count += 1;
		block[q] = id;
		for (r, target) in block.iter_mut().enumerate().skip(q + 1) {
			if relation.get(q, r) && relation.get(r, q) {
				*target = id;
			}
		}
	}
	quotient_by_blocks(aut, &block, count)
}
