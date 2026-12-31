//! Noodles, the segments of segment automata, and the segment automata of equations and of transducers.

use std::cell::RefCell;
use std::ops::Deref;
use std::pin::Pin;
use std::ptr;

use ffi::{
	Automaton, AutomatonList, AutomatonStore, CountLists, IntervalNfa, IntervalNfaList,
	IntervalNfaStore, IntervalNft, IntervalNftStore, Nft, NoodleOptions, NoodleOrderKind,
	NoodleStep, NoodleWalkOwner, ProductReduction, SegmentPartObserver, SegmentationOwner,
	SizeBuffer, SizeList, State, StateList, Status, StepBlock, SymbolList,
	TransducerProductOptions, TransitionBlock,
};
use mata_core::nfa::Direction;
use mata_strings::noodles::{
	self, DelimiterOrder, NoodleKey, NoodleOrder, NoodleSegment, Noodles, OwnedCountedSegment,
	ProjectionCache, SegmentAutomaton, SegmentStore, Segmentation as CoreSegmentation,
	TransducerProductError, TransducerSegment,
};
use mata_types::Symbol;

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	counted_noodles as interval_counted_noodles, counted_noodles as interval_nft_counted_noodles,
	equation_product as interval_equation_product, left_side_product as interval_left_side_product,
	merge_noodles as interval_merge_noodles, noodles as interval_noodles,
};
use crate::Transition;
use crate::bridge::{Items, NO_STATE, Shared, assign_sizes, store_if_found};
use crate::nft::failure;
use crate::status::{Failure, report, try_report};

/// Automata that C++ code can keep for the segments of noodles.
trait Storable: Clone + SegmentAutomaton + 'static {
	/// Where C++ code keeps them.
	type Place;

	/// Moves the automaton to where it stays, and stores its number.
	fn keep(
		place: Pin<&mut Self::Place>,
		automaton: &mut Shared<Self>,
		index: &mut usize,
	) -> &'static Shared<Self>;
}

impl Storable for crate::Automaton {
	type Place = AutomatonStore;

	fn keep(
		place: Pin<&mut AutomatonStore>,
		automaton: &mut Automaton,
		index: &mut usize,
	) -> &'static Automaton {
		place.keep(automaton, index)
	}
}

impl Storable for crate::IntervalNfa {
	type Place = IntervalNfaStore;

	fn keep(
		place: Pin<&mut IntervalNfaStore>,
		automaton: &mut IntervalNfa,
		index: &mut usize,
	) -> &'static IntervalNfa {
		place.keep(automaton, index)
	}
}

impl Storable for crate::IntervalNft {
	type Place = IntervalNftStore;

	fn keep(
		place: Pin<&mut IntervalNftStore>,
		nft: &mut IntervalNft,
		index: &mut usize,
	) -> &'static IntervalNft {
		place.keep(nft, index)
	}
}

/// Gives the automata of segments to C++ code.
struct Store<A: Storable>(Pin<&'static mut A::Place>);

/// An automaton that C++ code keeps.
#[derive(Clone, Copy, Debug)]
struct StoredAutomaton<A: 'static> {
	automaton: &'static Shared<A>,
	/// The number that C++ code has given to it.
	index: usize,
}

impl<A> Deref for StoredAutomaton<A> {
	type Target = A;

	fn deref(&self) -> &A {
		self.automaton
	}
}

impl<A: Storable> SegmentStore<A> for Store<A> {
	type Stored = StoredAutomaton<A>;

	fn store(&mut self, automaton: A) -> StoredAutomaton<A> {
		let mut index = 0;
		let automaton = A::keep(self.0.as_mut(), &mut Shared(automaton), &mut index);

		StoredAutomaton { automaton, index }
	}
}

type Advance = dyn FnMut(&mut Vec<NoodleStep>) -> bool;

struct NoodleWalk {
	/// Adds the segments of the next noodle to the steps and says whether there is any.
	advance: Box<Advance>,
	/// The last noodle.
	steps: Vec<NoodleStep>,
}

impl NoodleWalk {
	fn give<A: Storable>(
		mut noodles: Noodles<A, Store<A>>,
		has_counts: bool,
		owner: Pin<&mut NoodleWalkOwner>,
	) {
		let step = |segment: &NoodleSegment<StoredAutomaton<A>>, counts| NoodleStep {
			automaton: segment.automaton().index,
			initial: Shared(segment.initial()),
			counts,
		};

		let advance = move |steps: &mut Vec<NoodleStep>| {
			let Some(noodle) = noodles.next_noodle() else {
				return false;
			};

			if has_counts {
				let counted = noodle.counted();
				steps.extend(counted.map(|counted| step(counted.segment, counted.counts.as_ptr())));
			} else {
				let segments = noodle.segments().iter();
				steps.extend(segments.map(|segment| step(segment, ptr::null())));
			}

			true
		};

		let walk = NoodleWalk {
			advance: Box::new(advance),
			steps: Vec::new(),
		};

		ffi::give_noodles(owner, Box::new(walk));
	}

	fn next(&mut self, noodle: &mut StepBlock, is_found: &mut bool) -> Status {
		report(|| {
			self.steps.clear();
			*is_found = (self.advance)(&mut self.steps);

			*noodle = StepBlock {
				start: self.steps.as_ptr(),
				size: self.steps.len(),
			};
		})
	}
}

#[derive(Debug)]
struct Segmentation(CoreSegmentation);

impl Segmentation {
	fn num_segments(&self) -> usize {
		self.0.num_segments()
	}

	fn cut(&self, index: usize) -> TransitionBlock {
		self.0
			.cuts()
			.get(index)
			.map_or(&[][..], Vec::as_slice)
			.into()
	}

	fn cuts_from(&self, state: State) -> TransitionBlock {
		self.0.cuts_from(*state).into()
	}

	fn delimiter_counts(&self, state: State) -> *const u32 {
		self.0.counts(*state).map_or(ptr::null(), <[u32]>::as_ptr)
	}

	fn segment(&self, automaton: &Automaton, index: usize, segment: &mut Automaton) -> Status {
		try_report(|| {
			**segment = self.0.segment(automaton, index).ok_or_else(|| {
				Failure::invalid(format_args!("the automaton has no segment {index}"))
			})?;

			Ok(())
		})
	}
}

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	/// The orders of noodles.
	#[repr(u8)]
	#[derive(Debug)]
	enum NoodleOrderKind {
		/// The order in which the automaton has the states.
		Forward,
		/// The opposite one.
		Reverse,
		/// The segment with the fewest states comes first.
		SmallestFirst,
		/// The segment with the most states comes first.
		LargestFirst,
		/// The segments are shuffled.
		Random,
	}

	/// Which noodles there are and in which order they come.
	#[derive(Clone, Copy, Debug)]
	struct NoodleOptions {
		order: NoodleOrderKind,
		/// The start of the random numbers, which only the random order needs.
		seed: u64,
		/// Whether noodles may have segments that accept nothing.
		keeps_empty: bool,
	}

	/// A segment of a noodle.
	#[derive(Debug)]
	struct NoodleStep {
		/// The number of the automaton in the store.
		automaton: usize,
		/// The state of the automaton where the segment starts.
		initial: State,
		/// How often each of the sorted delimiters is read before the segment, or null if this is not counted.
		counts: *const u32,
	}

	/// Where the segments of a noodle are.
	struct StepBlock {
		start: *const NoodleStep,
		size: usize,
	}

	/// Where some transitions are.
	struct TransitionBlock {
		start: *const Transition,
		size: usize,
	}

	/// How the segment automaton of an equation is made smaller.
	#[derive(Debug)]
	enum ProductReduction {
		/// Not at all.
		None,
		/// By the forward simulation.
		Forward,
		/// By the backward simulation.
		Backward,
		/// By the forward simulation and then by the backward one.
		Both,
	}

	/// How a transducer is combined with the automata for its tapes.
	#[derive(Clone, Copy, Debug)]
	struct TransducerProductOptions {
		/// Whether the result is reduced by simulation.
		is_reduced: bool,
		/// Whether the transducer is composed with one input automaton after the other if this gives the same relation.
		splits_input: bool,
	}

	extern "C++" {
		include!("../noodles.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type AutomatonList<'a> =
			crate::bridge::Items<'a, &'a crate::bridge::Shared<crate::Automaton>>;
		type CountLists<'a> = crate::bridge::Items<'a, crate::bridge::Items<'a, u32>>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNfaList<'a> =
			crate::bridge::Items<'a, &'a crate::bridge::Shared<crate::IntervalNfa>>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type SizeBuffer = crate::bridge::SizeBuffer;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type State = crate::bridge::Shared<crate::State>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type Transition = crate::bridge::Shared<crate::Transition>;
	}

	unsafe extern "C++" {
		type NoodleOrderKind;

		/// Keeps the automata of segments. They stay as long as the store.
		type AutomatonStore;
		/// Moves an automaton to where it stays, and stores its number.
		fn keep(
			self: Pin<&mut AutomatonStore>,
			automaton: &mut Automaton,
			index: &mut usize,
		) -> &'static Automaton;
		/// Does the same for automata over intervals.
		type IntervalNfaStore;
		fn keep(
			self: Pin<&mut IntervalNfaStore>,
			automaton: &mut IntervalNfa,
			index: &mut usize,
		) -> &'static IntervalNfa;
		/// Does the same for transducers over intervals.
		type IntervalNftStore;
		fn keep(
			self: Pin<&mut IntervalNftStore>,
			nft: &mut IntervalNft,
			index: &mut usize,
		) -> &'static IntervalNft;

		/// The owner of a walk over noodles in C++ code.
		type NoodleWalkOwner;
		#[cxx_name = "give"]
		fn give_noodles(owner: Pin<&mut NoodleWalkOwner>, walk: Box<NoodleWalk>);

		/// Gets the segment between an initial and a final state. Their numbers are the largest number for the segment
		/// from all initial or to all final states. The segment starts in the state `initial` of the automaton
		/// with the number `automaton`. The result says whether to go on.
		type SegmentPartObserver;
		fn call(
			self: &SegmentPartObserver,
			start: State,
			end: State,
			automaton: usize,
			initial: State,
		) -> bool;

		/// The owner of a segmentation in C++ code.
		type SegmentationOwner;
		#[cxx_name = "give"]
		fn give_segmentation(owner: Pin<&mut SegmentationOwner>, segmentation: Box<Segmentation>);
	}

	// The other functions of a name do the same over intervals. A store lives as long as the walk that uses it.
	extern "Rust" {
		/// A walk over noodles.
		type NoodleWalk;

		/// Starts a walk over the noodles of a segment automaton with one delimiter, and stores its number of segments.
		fn noodles(
			automaton: &Automaton,
			delimiter: u32,
			options: NoodleOptions,
			store: Pin<&'static mut AutomatonStore>,
			owner: Pin<&mut NoodleWalkOwner>,
			num_segments: &mut usize,
		) -> Status;
		#[cxx_name = "noodles"]
		fn interval_noodles(
			automaton: &IntervalNfa,
			delimiter: u32,
			options: NoodleOptions,
			store: Pin<&'static mut IntervalNfaStore>,
			owner: Pin<&mut NoodleWalkOwner>,
			num_segments: &mut usize,
		) -> Status;

		/// Does the same for the sorted `delimiters`. Here, segments that accept only the empty word are left out, and the
		/// delimiters before the others are counted.
		fn counted_noodles(
			automaton: &Automaton,
			delimiters: SymbolList,
			options: NoodleOptions,
			store: Pin<&'static mut AutomatonStore>,
			owner: Pin<&mut NoodleWalkOwner>,
			num_segments: &mut usize,
		) -> Status;
		#[cxx_name = "counted_noodles"]
		fn interval_counted_noodles(
			automaton: &IntervalNfa,
			delimiters: SymbolList,
			options: NoodleOptions,
			store: Pin<&'static mut IntervalNfaStore>,
			owner: Pin<&mut NoodleWalkOwner>,
			num_segments: &mut usize,
		) -> Status;
		/// The states of a segment keep their levels.
		#[cxx_name = "counted_noodles"]
		fn interval_nft_counted_noodles(
			nft: &IntervalNft,
			delimiters: SymbolList,
			options: NoodleOptions,
			store: Pin<&'static mut IntervalNftStore>,
			owner: Pin<&mut NoodleWalkOwner>,
			num_segments: &mut usize,
		) -> Status;

		/// Stores where the segments of the next noodle are, and whether there is any. They stay valid until the walk goes
		/// on or ends.
		fn next(self: &mut NoodleWalk, noodle: &mut StepBlock, is_found: &mut bool) -> Status;

		/// Finds the parts of `segments` between all their ends, of which noodles consist. Those without a word are left
		/// out unless `keeps_empty` is set.
		fn segment_parts(
			segments: AutomatonList,
			keeps_empty: bool,
			store: Pin<&'static mut AutomatonStore>,
			observer: &SegmentPartObserver,
		) -> Status;

		/// Leaves out noodles of which another noodle accepts all words, and stores the numbers of the others.
		///
		/// The segments of all noodles follow each other, and each noodle has as many as `num_segments` says. A segment
		/// has an automaton, the state where it starts, and the numbers of the delimiters before it.
		fn merge_noodles(
			automata: AutomatonList,
			initials: StateList,
			counts: CountLists,
			num_segments: SizeList,
			kept: Pin<&mut SizeBuffer>,
		) -> Status;
		#[cxx_name = "merge_noodles"]
		fn interval_merge_noodles(
			automata: IntervalNfaList,
			initials: StateList,
			counts: CountLists,
			num_segments: SizeList,
			kept: Pin<&mut SizeBuffer>,
		) -> Status;
	}

	// What a function has found stays valid as long as the segmentation.
	extern "Rust" {
		/// Where a segment automaton is cut into segments.
		type Segmentation;

		/// Finds the segments of an automaton between transitions under the sorted `delimiters`.
		fn find_segments(
			automaton: &Automaton,
			delimiters: SymbolList,
			owner: Pin<&mut SegmentationOwner>,
		) -> Status;

		/// The number of segments, at least one.
		fn num_segments(self: &Segmentation) -> usize;

		/// The transitions from the segment number `index` to the next one, none if there is no next one.
		fn cut(self: &Segmentation, index: usize) -> TransitionBlock;

		/// The transitions from `state` to the next segment.
		fn cuts_from(self: &Segmentation, state: State) -> TransitionBlock;

		/// How often a run to `state` reads each of the sorted delimiters, or null if there is no run with a transition.
		fn delimiter_counts(self: &Segmentation, state: State) -> *const u32;

		/// Stores the segment number `index` of the automaton in which the segments were found. The states keep their
		/// numbers.
		fn segment(
			self: &Segmentation,
			automaton: &Automaton,
			index: usize,
			segment: &mut Automaton,
		) -> Status;
	}

	// The other functions of a name do the same over intervals. A product is stored if it accepts any word.
	extern "Rust" {
		/// Stores the segment automaton for the words that a concatenation of the `left` automata and the one on the
		/// `right` accept, and whether there are any. The delimiter is `EPSILON`.
		fn left_side_product(
			left: AutomatonList,
			right: &Automaton,
			reduction: ProductReduction,
			product: &mut Automaton,
			is_found: &mut bool,
		) -> Status;
		#[cxx_name = "left_side_product"]
		fn interval_left_side_product(
			left: IntervalNfaList,
			right: &IntervalNfa,
			reduction: ProductReduction,
			product: &mut IntervalNfa,
			is_found: &mut bool,
		) -> Status;

		/// Stores the segment automaton for the words that a concatenation of the `left` automata and one of the `right`
		/// automata accept, and whether there are any.
		///
		/// The delimiter of the left side is `EPSILON`, and the one of the right side is the symbol before it. If
		/// `orders_delimiters` is set, adjacent delimiters stay only in the order that leaves the fewest noodles.
		fn equation_product(
			left: AutomatonList,
			right: AutomatonList,
			orders_delimiters: bool,
			reduction: ProductReduction,
			product: &mut Automaton,
			is_found: &mut bool,
		) -> Status;
		#[cxx_name = "equation_product"]
		fn interval_equation_product(
			left: IntervalNfaList,
			right: IntervalNfaList,
			orders_delimiters: bool,
			reduction: ProductReduction,
			product: &mut IntervalNfa,
			is_found: &mut bool,
		) -> Status;

		/// Stores the segment automaton for `nft` between a concatenation of the `inputs` and one of the `outputs`, and
		/// whether it relates any words of them.
		///
		/// The call fails if the transducer does not have two levels or if it has jumps.
		fn transducer_product(
			nft: &Nft,
			inputs: AutomatonList,
			outputs: AutomatonList,
			options: TransducerProductOptions,
			product: &mut Automaton,
			is_found: &mut bool,
		) -> Status;
		/// Here, the states of the product have levels, and its delimiters are jumps.
		#[cxx_name = "transducer_product"]
		fn interval_transducer_product(
			nft: &IntervalNft,
			inputs: IntervalNfaList,
			outputs: IntervalNfaList,
			options: TransducerProductOptions,
			product: &mut IntervalNft,
			is_found: &mut bool,
		) -> Status;

		/// Stores the transducer that a segment of a noodle of `transducer_product` stands for, and the words on its two
		/// tapes. The segment starts in the state `initial` of `product`.
		fn transducer_segment(
			product: &Automaton,
			initial: State,
			transducer: &mut Nft,
			input: &mut Automaton,
			output: &mut Automaton,
		) -> Status;
		#[cxx_name = "transducer_segment"]
		fn interval_transducer_segment(
			product: &IntervalNft,
			initial: State,
			transducer: &mut IntervalNft,
			input: &mut IntervalNfa,
			output: &mut IntervalNfa,
		) -> Status;

		/// Stores a deterministic automaton for the same words if it is found soon and has fewer states, and whether it
		/// is.
		fn minimal_if_smaller(
			automaton: &IntervalNfa,
			minimal: &mut IntervalNfa,
			is_found: &mut bool,
		) -> Status;

		/// Stores whether the transducer has two levels and only one state, which is the initial and the final one, reads
		/// symbols from the input.
		fn reads_in_one_state(nft: &IntervalNft, reads_in_one_state: &mut bool) -> Status;
	}
}

impl NoodleOptions {
	fn to_core(self) -> Result<noodles::NoodleOptions, Failure> {
		let order = match self.order {
			NoodleOrderKind::Forward => NoodleOrder::Forward,
			NoodleOrderKind::Reverse => NoodleOrder::Reverse,
			NoodleOrderKind::SmallestFirst => NoodleOrder::SmallestFirst,
			NoodleOrderKind::LargestFirst => NoodleOrder::LargestFirst,
			NoodleOrderKind::Random => NoodleOrder::Random { seed: self.seed },
			_ => {
				return Err(Failure::invalid("unknown order of noodles"));
			}
		};

		Ok(noodles::NoodleOptions {
			order,
			keeps_empty: self.keeps_empty,
		})
	}
}

fn noodles<A: Storable>(
	automaton: &Shared<A>,
	delimiter: u32,
	options: NoodleOptions,
	store: Pin<&'static mut A::Place>,
	owner: Pin<&mut NoodleWalkOwner>,
	num_segments: &mut usize,
) -> Status {
	try_report(|| {
		let delimiter = Symbol::new(delimiter);
		let noodles =
			Noodles::with_store(&**automaton, delimiter, options.to_core()?, Store(store));
		*num_segments = noodles.num_segments();
		NoodleWalk::give(noodles, false, owner);

		Ok(())
	})
}

fn counted_noodles<A: Storable>(
	automaton: &Shared<A>,
	delimiters: SymbolList,
	options: NoodleOptions,
	store: Pin<&'static mut A::Place>,
	owner: Pin<&mut NoodleWalkOwner>,
	num_segments: &mut usize,
) -> Status {
	try_report(|| {
		let options = options.to_core()?;
		let noodles = Noodles::counted_with_store(&**automaton, &delimiters, options, Store(store));
		*num_segments = noodles.num_segments();
		NoodleWalk::give(noodles, true, owner);

		Ok(())
	})
}

fn segment_parts(
	segments: AutomatonList,
	keeps_empty: bool,
	store: Pin<&'static mut AutomatonStore>,
	observer: &SegmentPartObserver,
) -> Status {
	report(|| {
		let segments = segments.objects().collect::<Vec<_>>();

		for part in noodles::segment_parts(&segments, keeps_empty, &mut Store(store)) {
			let start = Shared(part.ends.initial.unwrap_or(NO_STATE));
			let end = Shared(part.ends.last.unwrap_or(NO_STATE));
			let number = part.segment.automaton().index;

			if !observer.call(start, end, number, Shared(part.segment.initial())) {
				break;
			}
		}
	})
}

/// The segment with the words that lead from `initial` to a final state.
fn segment_of<P: Deref<Target: SegmentAutomaton>>(
	automaton: P,
	initial: crate::State,
) -> Result<NoodleSegment<P>, Failure> {
	NoodleSegment::new(automaton, initial).ok_or_else(|| {
		Failure::invalid(format_args!(
			"a segment starts in the state {initial}, which its automaton does not have"
		))
	})
}

type Automata<'a, K> = Items<'a, &'a Shared<mata_core::Automaton<K>>>;

fn merge_noodles<K: NoodleKey>(
	automata: Automata<'_, K>,
	initials: StateList,
	counts: CountLists,
	num_segments: SizeList,
	kept: Pin<&mut SizeBuffer>,
) -> Status {
	try_report(|| {
		let mut segments = automata.objects().zip(&*initials).zip(&*counts).map(
			|((automaton, &initial), counts)| {
				Ok(OwnedCountedSegment {
					segment: segment_of(automaton, initial)?,
					counts: counts.to_vec(),
				})
			},
		);

		let noodles = num_segments
			.iter()
			.map(|&num_segments| segments.by_ref().take(num_segments).collect())
			.collect::<Result<Vec<Vec<_>>, Failure>>()?;

		assign_sizes(kept, noodles::merge_noodles(&noodles).as_slice().into());

		Ok(())
	})
}

impl From<&[Transition]> for TransitionBlock {
	fn from(transitions: &[Transition]) -> TransitionBlock {
		TransitionBlock {
			start: transitions.as_ptr().cast(),
			size: transitions.len(),
		}
	}
}

fn find_segments(
	automaton: &Automaton,
	delimiters: SymbolList,
	owner: Pin<&mut SegmentationOwner>,
) -> Status {
	report(|| {
		let segmentation = Segmentation(CoreSegmentation::new(automaton, &delimiters));
		ffi::give_segmentation(owner, Box::new(segmentation));
	})
}

impl ProductReduction {
	fn directions(self) -> Result<&'static [Direction], Failure> {
		match self {
			ProductReduction::None => Ok(&[]),
			ProductReduction::Forward => Ok(&[Direction::Forward]),
			ProductReduction::Backward => Ok(&[Direction::Backward]),
			ProductReduction::Both => Ok(&[Direction::Forward, Direction::Backward]),
			_ => Err(Failure::invalid("unknown reduction of a product")),
		}
	}
}

impl From<TransducerProductOptions> for noodles::TransducerProductOptions {
	fn from(options: TransducerProductOptions) -> noodles::TransducerProductOptions {
		noodles::TransducerProductOptions {
			reduces_segments: options.is_reduced,
			splits_input: options.splits_input,
		}
	}
}

impl From<TransducerProductError> for Failure {
	fn from(error: TransducerProductError) -> Failure {
		match error {
			TransducerProductError::Composition(error) => failure(b"compose", error),
			_ => Failure::invalid(error),
		}
	}
}

fn left_side_product<K: NoodleKey>(
	left: Automata<'_, K>,
	right: &Shared<mata_core::Automaton<K>>,
	reduction: ProductReduction,
	product: &mut Shared<mata_core::Automaton<K>>,
	is_found: &mut bool,
) -> Status {
	try_report(|| {
		let found = noodles::left_side_product(left.objects(), right, reduction.directions()?);
		store_if_found(found, product, is_found);

		Ok(())
	})
}

fn equation_product<K: NoodleKey>(
	left: Automata<'_, K>,
	right: Automata<'_, K>,
	orders_delimiters: bool,
	reduction: ProductReduction,
	product: &mut Shared<mata_core::Automaton<K>>,
	is_found: &mut bool,
) -> Status {
	try_report(|| {
		let order = if orders_delimiters {
			DelimiterOrder::FewestNoodles
		} else {
			DelimiterOrder::Any
		};

		let reductions = reduction.directions()?;
		let found = noodles::equation_product(left.objects(), right.objects(), order, reductions);
		store_if_found(found, product, is_found);

		Ok(())
	})
}

fn transducer_product(
	nft: &Nft,
	inputs: AutomatonList,
	outputs: AutomatonList,
	options: TransducerProductOptions,
	product: &mut Automaton,
	is_found: &mut bool,
) -> Status {
	try_report(|| {
		let found = find_transducer_product(nft, &inputs, &outputs, options)?;
		store_if_found(found.map(|nft| nft.into_parts().0), product, is_found);

		Ok(())
	})
}

fn interval_transducer_product(
	nft: &IntervalNft,
	inputs: IntervalNfaList,
	outputs: IntervalNfaList,
	options: TransducerProductOptions,
	product: &mut IntervalNft,
	is_found: &mut bool,
) -> Status {
	try_report(|| {
		let found = find_transducer_product(nft, &inputs, &outputs, options)?;
		store_if_found(found, product, is_found);

		Ok(())
	})
}

fn find_transducer_product<K: NoodleKey>(
	nft: &mata_core::Transducer<K>,
	inputs: &Automata<'_, K>,
	outputs: &Automata<'_, K>,
	options: TransducerProductOptions,
) -> Result<Option<mata_core::Transducer<K>>, Failure> {
	nft.levels().check_range()?;

	Ok(noodles::transducer_product(
		nft,
		inputs.objects(),
		outputs.objects(),
		options.into(),
	)?)
}

fn transducer_segment(
	product: &Automaton,
	initial: ffi::State,
	transducer: &mut Nft,
	input: &mut Automaton,
	output: &mut Automaton,
) -> Status {
	try_report(|| {
		let segment = segment_of(&**product, *initial)?;

		let part = crate::Nft::from_interleaved(segment.to_automaton(), 2)?;
		let segment = TransducerSegment::new(part)?;
		**transducer = segment.transducer;
		**input = segment.input;
		**output = segment.output;

		Ok(())
	})
}

thread_local! {
	/// The words on the tapes of the last segments. Similar products share many of them.
	static PROJECTIONS: RefCell<ProjectionCache> = RefCell::default();
}

fn interval_transducer_segment(
	product: &IntervalNft,
	initial: ffi::State,
	transducer: &mut IntervalNft,
	input: &mut IntervalNfa,
	output: &mut IntervalNfa,
) -> Status {
	try_report(|| {
		let segment = segment_of(&**product, *initial)?;

		let part = segment.to_automaton();
		let segment = PROJECTIONS.with_borrow_mut(|projections| projections.segment(part))?;
		**transducer = segment.transducer;
		**input = segment.input;
		**output = segment.output;

		Ok(())
	})
}

fn minimal_if_smaller(
	automaton: &IntervalNfa,
	minimal: &mut IntervalNfa,
	is_found: &mut bool,
) -> Status {
	report(|| store_if_found(noodles::minimal_if_smaller(automaton), minimal, is_found))
}

fn reads_in_one_state(nft: &IntervalNft, reads_in_one_state: &mut bool) -> Status {
	report(|| {
		*reads_in_one_state = nft.levels().num_levels() == 2 && noodles::reads_in_one_state(nft);
	})
}
