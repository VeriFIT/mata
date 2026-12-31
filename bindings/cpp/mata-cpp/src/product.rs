//! Products of two automata or transducers, and transducers applied to words.

use std::pin::Pin;

use ffi::{FoundWord, PairCondition, ProductOptions, ProductPairs, Status, SymbolList};
use mata_core::nfa::Epsilon;
use mata_core::nft::EpsilonPairing;
use mata_core::{Automaton, Key, Product, Transducer};
use mata_types::{LevelError, Symbol};

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	find_common_word as interval_find_common_word, intersection as interval_intersection,
	is_disjoint as interval_is_disjoint, product as interval_product,
};
use crate::bridge::{NO_STATE, Shared, store_found, store_if_found};
use crate::status::{Failure, report, try_report};
use crate::{IntervalNft, Nft, State};

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// What a product of two transducers pairs.
	#[derive(Clone, Copy, Debug)]
	struct ProductOptions {
		/// How jumps are read.
		mode: JumpMode,
		/// Whether `DONT_CARE` matches `EPSILON`. Otherwise, one transducer can also stay where it is while the other one
		/// takes a transition under `EPSILON`.
		dont_care_matches_epsilon: bool,
		/// The first state of the first transducer that is not paired with states of the second one from
		/// `second_auxiliary` on.
		first_auxiliary: State,
		/// The same for the second transducer.
		second_auxiliary: State,
	}

	extern "C++" {
		include!("../results.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type FoundWord = crate::bridge::FoundWord;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		#[namespace = "mata::nft"]
		type JumpMode = crate::nft::ffi::JumpMode;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type State = crate::bridge::Shared<crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
	}

	unsafe extern "C++" {
		/// The condition for a pair of states to be final.
		type PairCondition;
		fn call(self: &PairCondition, first: State, second: State) -> bool;

		/// The pairs that the states of a product stand for, if the caller wants to know them.
		type ProductPairs;
		fn push(self: Pin<&mut ProductPairs>, first: State, second: State);
	}

	// The second function of each pair does the same for automata over intervals. The symbols from `first_epsilon` on move
	// only one of the two automata.
	extern "Rust" {
		/// Stores a product, whose state is final if `is_final` holds for its pair of states.
		fn product(
			first: &Automaton,
			second: &Automaton,
			is_final: &PairCondition,
			first_epsilon: u32,
			result: &mut Automaton,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;
		#[cxx_name = "product"]
		fn interval_product(
			first: &IntervalNfa,
			second: &IntervalNfa,
			is_final: &PairCondition,
			first_epsilon: u32,
			result: &mut IntervalNfa,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;

		/// Stores a product whose final states are the pairs of final states, or an automaton without states if one of
		/// the two has no initial or no final state.
		fn intersection(
			first: &Automaton,
			second: &Automaton,
			first_epsilon: u32,
			result: &mut Automaton,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;
		#[cxx_name = "intersection"]
		fn interval_intersection(
			first: &IntervalNfa,
			second: &IntervalNfa,
			first_epsilon: u32,
			result: &mut IntervalNfa,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;

		/// Stores whether no word is accepted by both automata.
		fn is_disjoint(
			first: &Automaton,
			second: &Automaton,
			first_epsilon: u32,
			is_empty: &mut bool,
		) -> Status;
		#[cxx_name = "is_disjoint"]
		fn interval_is_disjoint(
			first: &IntervalNfa,
			second: &IntervalNfa,
			first_epsilon: u32,
			is_empty: &mut bool,
		) -> Status;

		/// Stores a word that both automata accept if there is any. It has the first symbol of the intervals, and none of
		/// those that move only one automaton.
		fn find_common_word(
			first: &Automaton,
			second: &Automaton,
			first_epsilon: u32,
			word: Pin<&mut FoundWord>,
		) -> Status;
		#[cxx_name = "find_common_word"]
		fn interval_find_common_word(
			first: &IntervalNfa,
			second: &IntervalNfa,
			first_epsilon: u32,
			word: Pin<&mut FoundWord>,
		) -> Status;
	}

	// The second function of each pair does the same for transducers over intervals. There, a final state that stands for
	// all pairs of final states inside of jumps has the largest number twice as its pair.
	extern "Rust" {
		/// Stores a product, whose state is final if `is_final` holds for its pair of states.
		///
		/// The call fails if the numbers of levels differ.
		fn nft_product(
			first: &Nft,
			second: &Nft,
			is_final: &PairCondition,
			options: ProductOptions,
			result: &mut Nft,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;
		#[cxx_name = "nft_product"]
		fn interval_nft_product(
			first: &IntervalNft,
			second: &IntervalNft,
			is_final: &PairCondition,
			options: ProductOptions,
			result: &mut IntervalNft,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;

		/// Stores a product whose final states are the pairs of final states, or a transducer without states if one of
		/// the two has no initial or no final state.
		///
		/// The call fails if the numbers of levels differ.
		fn nft_intersection(
			first: &Nft,
			second: &Nft,
			options: ProductOptions,
			result: &mut Nft,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;
		#[cxx_name = "nft_intersection"]
		fn interval_nft_intersection(
			first: &IntervalNft,
			second: &IntervalNft,
			options: ProductOptions,
			result: &mut IntervalNft,
			pairs: Pin<&mut ProductPairs>,
		) -> Status;

		/// Stores a transducer with one tape for the words that a transducer with two tapes relates to the word on the
		/// tape `level`, and whether it was made.
		///
		/// It is not made if a composition with an automaton for the word is the better way.
		fn nft_apply_long_word(
			nft: &Nft,
			word: SymbolList,
			level: u32,
			result: &mut Nft,
			is_made: &mut bool,
		) -> Status;
	}
}

impl PairCondition {
	/// The condition as a closure for `mata-core`.
	pub(crate) fn closure(&self) -> impl Fn(State, State) -> bool {
		|first, second| self.call(Shared(first), Shared(second))
	}
}

impl ProductPairs {
	/// Stores the pairs that the states stand for, in the order of the states.
	pub(crate) fn store(
		mut self: Pin<&mut ProductPairs>,
		pairs: impl IntoIterator<Item = (State, State)>,
	) {
		for (first, second) in pairs {
			self.as_mut().push(Shared(first), Shared(second));
		}
	}
}

/// The symbols from `first_epsilon` on stand for nothing.
pub(crate) const fn from_symbol(first_epsilon: u32) -> Epsilon {
	Epsilon::NothingFrom(Symbol::new(first_epsilon))
}

fn product<K: Key>(
	first: &Automaton<K>,
	second: &Automaton<K>,
	is_final: &PairCondition,
	first_epsilon: u32,
	result: &mut Automaton<K>,
	pairs: Pin<&mut ProductPairs>,
) -> Status {
	report(|| {
		let epsilon = from_symbol(first_epsilon);
		let product = first.product_with(second, epsilon, is_final.closure());
		pairs.store(product.pairs);
		*result = product.automaton;
	})
}

fn intersection<K: Key>(
	first: &Automaton<K>,
	second: &Automaton<K>,
	first_epsilon: u32,
	result: &mut Automaton<K>,
	pairs: Pin<&mut ProductPairs>,
) -> Status {
	report(|| {
		let product = first.intersection_with(second, from_symbol(first_epsilon));
		pairs.store(product.pairs);
		*result = product.automaton;
	})
}

fn is_disjoint<K: Key>(
	first: &Automaton<K>,
	second: &Automaton<K>,
	first_epsilon: u32,
	is_empty: &mut bool,
) -> Status {
	report(|| *is_empty = first.is_disjoint_from_with(second, from_symbol(first_epsilon)))
}

fn find_common_word<K: Key>(
	first: &Automaton<K>,
	second: &Automaton<K>,
	first_epsilon: u32,
	word: Pin<&mut FoundWord>,
) -> Status {
	report(|| {
		let common = first.find_common_word_with(second, from_symbol(first_epsilon));
		store_found(word, common);
	})
}

impl From<ProductOptions> for mata_core::nft::ProductOptions {
	fn from(options: ProductOptions) -> mata_core::nft::ProductOptions {
		let first_auxiliary = [*options.first_auxiliary, *options.second_auxiliary];

		mata_core::nft::ProductOptions {
			epsilon: if options.dont_care_matches_epsilon {
				EpsilonPairing::OwnOrDontCare
			} else {
				EpsilonPairing::OwnOrNone
			},
			first_auxiliary: (first_auxiliary != [NO_STATE; 2]).then_some(first_auxiliary),
		}
	}
}

/// Transducers with different numbers of levels have no product.
fn no_product(error: LevelError) -> Failure {
	let LevelError::Mismatch { left, right } = error else {
		return error.into();
	};

	Failure::invalid(format_args!(
		"Cannot intersect NFTs with different numbers of levels: {left} != {right}."
	))
}

fn nft_product(
	first: &Nft,
	second: &Nft,
	is_final: &PairCondition,
	options: ProductOptions,
	result: &mut Nft,
	pairs: Pin<&mut ProductPairs>,
) -> Status {
	try_report(|| {
		let first = first.read_as(options.mode.into());
		let product = first.product_with_inner_finals(second, options.into(), is_final.closure());

		store(product.map_err(no_product)?, &[], result, pairs);

		Ok(())
	})
}

fn interval_nft_product(
	first: &IntervalNft,
	second: &IntervalNft,
	is_final: &PairCondition,
	options: ProductOptions,
	result: &mut IntervalNft,
	pairs: Pin<&mut ProductPairs>,
) -> Status {
	try_report(|| {
		let first = first.read_as(options.mode.into());

		let (product, jump_ends) = first
			.product_with_inner_finals(second, options.into(), is_final.closure())
			.map_err(no_product)?;

		store(product, &jump_ends, result, pairs);

		Ok(())
	})
}

fn nft_intersection(
	first: &Nft,
	second: &Nft,
	options: ProductOptions,
	result: &mut Nft,
	pairs: Pin<&mut ProductPairs>,
) -> Status {
	try_report(|| {
		let first = first.read_as(options.mode.into());
		let product = first.intersection_with(second, options.into());
		store(product.map_err(no_product)?, &[], result, pairs);

		Ok(())
	})
}

fn interval_nft_intersection(
	first: &IntervalNft,
	second: &IntervalNft,
	options: ProductOptions,
	result: &mut IntervalNft,
	pairs: Pin<&mut ProductPairs>,
) -> Status {
	try_report(|| {
		let first = first.read_as(options.mode.into());

		let (product, jump_ends) = first
			.intersection_with_inner_finals(second, options.into())
			.map_err(no_product)?;

		store(product, &jump_ends, result, pairs);

		Ok(())
	})
}

/// Stores a product. The states in `jump_ends` stand for several pairs, so C++ gets none for them.
fn store<K: Key>(
	mut product: Product<Transducer<K>>,
	jump_ends: &[State],
	result: &mut Transducer<K>,
	pairs: Pin<&mut ProductPairs>,
) {
	for state in jump_ends {
		product.pairs[state.index()] = (NO_STATE, NO_STATE);
	}

	pairs.store(product.pairs);
	*result = product.automaton;
}

fn nft_apply_long_word(
	nft: &Nft,
	word: SymbolList,
	level: u32,
	result: &mut Nft,
	is_made: &mut bool,
) -> Status {
	report(|| {
		let applied = nft.apply_long_word(&word, level.into());
		store_if_found(applied, result, is_made);
	})
}
