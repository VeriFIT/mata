//! The containers that C++ code holds by value, which are relations, posts, targets, sets of states and levels.
//!
//! C++ code may move them by copying their bytes, and it reads their lists in place. An object that ends gives way to
//! an empty one. That one owns nothing, so nobody has to drop it.

use std::cell::RefCell;
use std::mem::{self, MaybeUninit};
use std::pin::Pin;
use std::ptr;

use ffi::{
	ByteList, Interval, IntervalMoveList, LevelList, Sizes, State, StateBlock, StateList, Status,
	TransitionList, Word,
};
use mata_core::Key;
use mata_core::delta::{Entry, IntervalPostBuilder, Post};
use mata_types::{Level, Levels, Symbol};

// The bridge needs a name of its own for each type that a function works on.
use self::{
	copy as copy_delta, copy as copy_interval_delta, copy as copy_interval_post,
	copy as copy_levels, copy as copy_post, copy as copy_states, create as create_delta,
	create as create_interval_delta, create as create_interval_post, create as create_levels,
	create as create_post, create as create_states, delta_allocate as interval_delta_allocate,
	delta_append_shifted as interval_delta_append_shifted, delta_clear as interval_delta_clear,
	delta_defragment as interval_delta_defragment,
	delta_num_transitions as interval_delta_num_transitions, delta_post as interval_delta_post,
	delta_revert as interval_delta_revert, destroy as destroy_delta,
	destroy as destroy_interval_delta, destroy as destroy_interval_post, destroy as destroy_levels,
	destroy as destroy_post, destroy as destroy_states, destroy as destroy_targets,
	post_reserve as interval_post_reserve,
};
use crate::bridge::{Shared, assign_word};
use crate::status::{report, try_report};
use crate::{
	Automaton, Delta, IntervalDelta, IntervalEntry, IntervalMove, IntervalPost, Nft, StatePost,
	States, SymbolPost, Targets,
};

/// The levels of the states of a transducer.
pub(crate) type LevelItems = Vec<Level>;

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	/// The sizes of objects in words of the machine. The assertions for both languages compare with them.
	#[repr(u8)]
	enum Sizes {
		/// A relation.
		Delta = 9,
		/// A list of entries or levels.
		List = 3,
	}

	/// Where the sorted states of a set are. They stay there until the set changes.
	struct StateBlock {
		start: *const State,
		size: usize,
	}

	extern "C++" {
		include!("../bridge.hh");

		type ByteList<'a> = crate::bridge::Items<'a, u8>;
		type Delta = crate::bridge::Shared<crate::Delta>;
		type DeltaPlace = crate::bridge::Shared<std::mem::MaybeUninit<crate::Delta>>;
		type Interval = crate::Interval;
		type IntervalDelta = crate::bridge::Shared<crate::IntervalDelta>;
		type IntervalDeltaPlace =
			crate::bridge::Shared<std::mem::MaybeUninit<crate::IntervalDelta>>;
		type IntervalMoveList<'a> = crate::bridge::Items<'a, crate::IntervalMove>;
		type IntervalPost = crate::bridge::Shared<crate::IntervalPost>;
		type IntervalPostPlace = crate::bridge::Shared<std::mem::MaybeUninit<crate::IntervalPost>>;
		type LevelItems = crate::bridge::Shared<crate::delta::LevelItems>;
		type LevelItemsPlace =
			crate::bridge::Shared<std::mem::MaybeUninit<crate::delta::LevelItems>>;
		type LevelList<'a> = crate::bridge::Items<'a, mata_types::Level>;
		type State = crate::bridge::Shared<crate::State>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type StatePost = crate::bridge::Shared<crate::StatePost>;
		type StatePostPlace = crate::bridge::Shared<std::mem::MaybeUninit<crate::StatePost>>;
		type States = crate::bridge::Shared<crate::States>;
		type StatesPlace = crate::bridge::Shared<std::mem::MaybeUninit<crate::States>>;
		type Status = crate::Status;
		type SymbolPost = crate::bridge::Shared<crate::SymbolPost>;
		type Targets = crate::bridge::Shared<crate::Targets>;
		type TransitionList<'a> = crate::bridge::Items<'a, crate::Transition>;
		type Word = crate::bridge::Word;
	}

	// The functions `create` start an empty object, `copy` start a copy of an object, and `destroy` end one.
	extern "Rust" {
		fn create_delta(place: &mut DeltaPlace);
		fn copy_delta(object: &Delta, place: &mut DeltaPlace);
		fn destroy_delta(object: &mut Delta);

		fn create_interval_delta(place: &mut IntervalDeltaPlace);
		fn copy_interval_delta(object: &IntervalDelta, place: &mut IntervalDeltaPlace);
		fn destroy_interval_delta(object: &mut IntervalDelta);

		fn create_post(place: &mut StatePostPlace);
		fn copy_post(object: &StatePost, place: &mut StatePostPlace);
		fn destroy_post(object: &mut StatePost);

		fn create_interval_post(place: &mut IntervalPostPlace);
		fn copy_interval_post(object: &IntervalPost, place: &mut IntervalPostPlace);
		fn destroy_interval_post(object: &mut IntervalPost);

		fn create_states(place: &mut StatesPlace);
		fn copy_states(object: &States, place: &mut StatesPlace);
		fn destroy_states(object: &mut States);

		fn create_levels(place: &mut LevelItemsPlace);
		fn copy_levels(object: &LevelItems, place: &mut LevelItemsPlace);
		fn destroy_levels(object: &mut LevelItems);

		fn destroy_targets(object: &mut Targets);
	}

	// The second function of each pair does the same for a relation over intervals.
	extern "Rust" {
		/// The post of `source`, which stays there until states are added. A state without a post gets one.
		fn delta_post(delta: &mut Delta, source: State) -> *mut StatePost;
		#[cxx_name = "delta_post"]
		fn interval_delta_post(delta: &mut IntervalDelta, source: State) -> *mut IntervalPost;

		/// Stores the sorted symbols of all transitions.
		fn delta_used_symbols(delta: &Delta, symbols: Pin<&mut Word>);

		/// The number of transitions.
		fn delta_num_transitions(delta: &Delta) -> usize;
		#[cxx_name = "delta_num_transitions"]
		fn interval_delta_num_transitions(delta: &IntervalDelta) -> usize;

		/// Whether every entry has exactly one target.
		fn delta_has_unique_targets(delta: &Delta) -> bool;

		/// Makes sure that the states below `num_states` have a post.
		fn delta_allocate(delta: &mut Delta, num_states: usize) -> Status;
		#[cxx_name = "delta_allocate"]
		fn interval_delta_allocate(delta: &mut IntervalDelta, num_states: usize) -> Status;

		/// Makes room for the posts of `num_states` states in total.
		fn delta_reserve(delta: &mut Delta, num_states: usize) -> Status;

		/// Removes all states and transitions.
		fn delta_clear(delta: &mut Delta);
		#[cxx_name = "delta_clear"]
		fn interval_delta_clear(delta: &mut IntervalDelta);

		/// Adds a transition between states of the relation.
		fn delta_insert(delta: &mut Delta, source: State, symbol: u32, target: State);

		/// Adds the transitions of an entry, which loses its targets, to those from `source`.
		fn delta_add_entry(delta: &mut Delta, source: State, entry: &mut SymbolPost) -> Status;

		/// Adds transitions in any order.
		fn delta_add_transitions(delta: &mut Delta, transitions: TransitionList) -> Status;

		/// Removes a transition and returns whether it was there.
		fn delta_remove(delta: &mut Delta, source: State, symbol: u32, target: State) -> bool;

		/// Moves the states of `other` behind those of `delta`, where the state `q` becomes `offset + q`.
		fn delta_append_shifted(delta: &mut Delta, other: &mut Delta, offset: State) -> Status;
		#[cxx_name = "delta_append_shifted"]
		fn interval_delta_append_shifted(
			delta: &mut IntervalDelta,
			other: &mut IntervalDelta,
			offset: State,
		) -> Status;

		/// Removes the states whose item in `is_staying` is 0, with their transitions, and renames the others.
		///
		/// The names in `renaming` are 0, 1, 2 and so on for the states that stay, and anything for the others. States
		/// without an item in both lists are removed.
		fn delta_defragment(delta: &mut Delta, is_staying: ByteList, renaming: StateList)
		-> Status;
		#[cxx_name = "delta_defragment"]
		fn interval_delta_defragment(
			delta: &mut IntervalDelta,
			is_staying: ByteList,
			renaming: StateList,
		) -> Status;

		/// Stores the relation with every transition turned around, on at least `num_states` states.
		fn delta_revert(delta: &Delta, num_states: usize, reverted: &mut Delta) -> Status;
		#[cxx_name = "delta_revert"]
		fn interval_delta_revert(
			delta: &IntervalDelta,
			num_states: usize,
			reverted: &mut IntervalDelta,
		) -> Status;
	}

	extern "Rust" {
		/// Adds the transitions from `source` to `target` under the symbols of `interval`.
		#[cxx_name = "delta_insert"]
		fn interval_delta_insert(
			delta: &mut IntervalDelta,
			source: State,
			interval: Interval,
			target: State,
		) -> Status;

		/// Removes the transitions from `source` to `target` under the symbols of `interval`.
		#[cxx_name = "delta_remove"]
		fn interval_delta_remove(
			delta: &mut IntervalDelta,
			source: State,
			interval: Interval,
			target: State,
		) -> Status;

		/// Removes the states after the last one that a transition leaves or enters.
		#[cxx_name = "delta_drop_unused_states"]
		fn interval_delta_drop_unused_states(delta: &mut IntervalDelta) -> Status;

		/// Removes the entries from the index `first` to before the index `last`.
		fn post_erase(post: &mut StatePost, first: usize, last: usize) -> Status;

		/// Moves an entry, which loses its targets, to the index `index`.
		fn post_insert(post: &mut StatePost, index: usize, entry: &mut SymbolPost) -> Status;

		/// Makes room for `num_entries` entries in total.
		fn post_reserve(post: &mut StatePost, num_entries: usize) -> Status;
		#[cxx_name = "post_reserve"]
		fn interval_post_reserve(post: &mut IntervalPost, num_entries: usize) -> Status;

		/// Adds the transitions to `target` under the symbols of `interval`.
		#[cxx_name = "post_insert"]
		fn interval_post_insert(
			post: &mut IntervalPost,
			interval: Interval,
			target: State,
		) -> Status;

		/// Adds the transitions under the symbols of `interval` to each of the sorted `targets`.
		#[cxx_name = "post_insert_all"]
		fn interval_post_insert_all(
			post: &mut IntervalPost,
			interval: Interval,
			targets: StateList,
		) -> Status;

		/// Removes the transitions to `target` under the symbols of `interval`.
		#[cxx_name = "post_remove"]
		fn interval_post_remove(
			post: &mut IntervalPost,
			interval: Interval,
			target: State,
		) -> Status;

		/// Removes all transitions, but keeps the memory.
		#[cxx_name = "post_clear"]
		fn interval_post_clear(post: &mut IntervalPost);

		/// Stores the post with the given moves, which can come in any order and overlap.
		#[cxx_name = "post_from_moves"]
		fn interval_post_from_moves(moves: IntervalMoveList, post: &mut IntervalPost) -> Status;

		/// The place of the states.
		fn targets_block(targets: &Targets) -> StateBlock;

		/// The number of states for which there is room.
		fn targets_capacity(targets: &Targets) -> usize;

		/// Makes room for `num_states` states in total.
		fn targets_reserve(targets: &mut Targets, num_states: usize) -> Status;

		/// Adds a state and returns its address, which stays valid until the targets change. Stores whether the state is
		/// new.
		fn targets_insert(targets: &mut Targets, state: State, is_new: &mut bool) -> *const State;

		/// Copies `states` to the place of the states from the index `first` to before the index `last`.
		///
		/// The new states must not belong to `targets`.
		fn targets_splice(
			targets: &mut Targets,
			first: usize,
			last: usize,
			states: StateList,
		) -> Status;

		/// Adds a state, which extends the domain if it has to.
		fn states_insert(states: &mut States, state: State) -> Status;

		/// Removes a state if it is there. The last member takes its place in the order.
		fn states_remove(states: &mut States, state: State);

		/// Removes all members and keeps the domain.
		fn states_clear(states: &mut States);

		/// Makes the domain cover at least `size` states.
		fn states_extend_domain(states: &mut States, size: usize) -> Status;

		/// Shrinks the domain to the largest member.
		fn states_shrink_domain(states: &mut States);

		/// Makes room for `num_levels` levels in total.
		fn levels_reserve(levels: &mut LevelItems, num_levels: usize) -> Status;

		/// Removes the last levels or adds more of `level`, so that there are `num_levels` in total.
		fn levels_resize(levels: &mut LevelItems, num_levels: usize, level: u32) -> Status;

		/// Gives back the memory that the levels do not need.
		fn levels_shrink_to_fit(levels: &mut LevelItems);

		/// Copies `new_levels` to the place of the levels from the index `first` to before the index `last`.
		///
		/// The new levels must not belong to `levels`.
		fn levels_splice(
			levels: &mut LevelItems,
			first: usize,
			last: usize,
			new_levels: LevelList,
		) -> Status;
	}
}

const _: () = {
	const WORD: usize = size_of::<usize>();
	const DELTA: usize = Sizes::Delta.repr as usize;
	const LIST: usize = Sizes::List.repr as usize;

	check_list::<StatePost>();
	check_list::<SymbolPost>();
	check_list::<IntervalPost>();
	check_list::<IntervalEntry>();
	check_list::<crate::State>();
	check_list::<Level>();

	assert!(size_of::<Delta>() == DELTA * WORD);
	assert!(size_of::<IntervalDelta>() == DELTA * WORD);
	assert!(size_of::<StatePost>() == LIST * WORD);
	assert!(size_of::<IntervalPost>() == LIST * WORD);
	assert!(size_of::<LevelItems>() == LIST * WORD);
	assert!(size_of::<States>() == 2 * LIST * WORD);
	assert!(size_of::<Automaton>() == size_of::<Delta>() + 2 * size_of::<States>());
	assert!(size_of::<Levels>() == size_of::<LevelItems>() + WORD);
	assert!(size_of::<Nft>() == size_of::<Automaton>() + size_of::<Levels>());
	assert!(size_of::<Targets>() == 8 + WORD);
	assert!(align_of::<Targets>() == align_of::<usize>());
	assert!(align_of::<Delta>() == align_of::<usize>());
};

/// Stops the build unless a list is its capacity, its address and its length, in this order. C++ code relies on it.
const fn check_list<T>() {
	assert!(size_of::<Vec<T>>() == 3 * size_of::<usize>());
	// The alignment is a power of two, so no two of the numbers are equal.
	// SAFETY: the list only tells its numbers, which are fine wherever they are, and nobody drops it.
	let list: Vec<T> = unsafe { mem::transmute([5, align_of::<T>(), 3]) };
	assert!(list.capacity() == 5 && list.len() == 3);
	mem::forget(list);
}

fn create<T: Default>(place: &mut Shared<MaybeUninit<T>>) {
	place.write(T::default());
}

fn copy<T: Clone>(object: &Shared<T>, place: &mut Shared<MaybeUninit<T>>) {
	place.write(T::clone(object));
}

fn destroy<T: Default>(object: &mut Shared<T>) {
	**object = T::default();
}

fn delta_post<K: Key>(delta: &mut mata_core::Delta<K>, source: State) -> *mut Shared<Post<K>> {
	ptr::from_mut(delta.post_mut(*source)).cast()
}

fn delta_used_symbols(delta: &Delta, symbols: Pin<&mut Word>) {
	assign_word(symbols, delta.used_keys().into());
}

fn delta_num_transitions<K: Key>(delta: &mata_core::Delta<K>) -> usize {
	delta.num_transitions()
}

fn delta_has_unique_targets(delta: &Delta) -> bool {
	delta.has_unique_targets()
}

fn delta_allocate<K: Key>(delta: &mut mata_core::Delta<K>, num_states: usize) -> Status {
	report(|| delta.allocate(num_states))
}

fn delta_reserve(delta: &mut Delta, num_states: usize) -> Status {
	report(|| {
		let num_added = num_states.saturating_sub(delta.num_states());
		delta.reserve(num_added);
	})
}

fn delta_clear<K: Key>(delta: &mut mata_core::Delta<K>) {
	delta.clear();
}

fn delta_insert(delta: &mut Delta, source: State, symbol: u32, target: State) {
	delta.insert(*source, Symbol::new(symbol), *target);
}

fn delta_add_entry(delta: &mut Delta, source: State, entry: &mut SymbolPost) -> Status {
	report(|| delta.insert_entry(*source, take(entry)))
}

fn delta_add_transitions(delta: &mut Delta, transitions: TransitionList) -> Status {
	report(|| delta.extend(transitions.iter().copied()))
}

fn delta_remove(delta: &mut Delta, source: State, symbol: u32, target: State) -> bool {
	delta.remove(*source, Symbol::new(symbol), *target)
}

fn delta_append_shifted<K: Key>(
	delta: &mut mata_core::Delta<K>,
	other: &mut mata_core::Delta<K>,
	offset: State,
) -> Status {
	report(|| delta.append_shifted(mem::take(other), offset.index()))
}

fn delta_defragment<K: Key>(
	delta: &mut mata_core::Delta<K>,
	is_staying: ByteList,
	renaming: StateList,
) -> Status {
	report(|| {
		delta.rename(|state| {
			let index = state.index();

			match (is_staying.get(index), renaming.get(index)) {
				(Some(1..), Some(&name)) => Some(name),
				_ => None,
			}
		});
	})
}

fn delta_revert<K: Key>(
	delta: &mata_core::Delta<K>,
	num_states: usize,
	reverted: &mut mata_core::Delta<K>,
) -> Status {
	report(|| *reverted = delta.reverted(num_states))
}

fn interval_delta_insert(
	delta: &mut IntervalDelta,
	source: State,
	interval: Interval,
	target: State,
) -> Status {
	try_report(|| {
		delta.insert(*source, mata_core::Interval::try_from(interval)?, *target);
		Ok(())
	})
}

fn interval_delta_remove(
	delta: &mut IntervalDelta,
	source: State,
	interval: Interval,
	target: State,
) -> Status {
	try_report(|| {
		delta.remove(*source, mata_core::Interval::try_from(interval)?, *target);
		Ok(())
	})
}

fn interval_delta_drop_unused_states(delta: &mut IntervalDelta) -> Status {
	report(|| delta.drop_unused_states())
}

thread_local! {
	/// It keeps its memory for the next call.
	static BUILDER: RefCell<IntervalPostBuilder> = RefCell::default();
}

fn post_erase(post: &mut StatePost, first: usize, last: usize) -> Status {
	report(|| post.remove_range(first..last))
}

fn post_insert(post: &mut StatePost, index: usize, entry: &mut SymbolPost) -> Status {
	report(|| post.insert_at(index, take(entry)))
}

fn post_reserve<K: Key>(post: &mut Post<K>, num_entries: usize) -> Status {
	report(|| {
		let num_added = num_entries.saturating_sub(post.len());
		post.reserve_exact(num_added);
	})
}

fn interval_post_insert(post: &mut IntervalPost, interval: Interval, target: State) -> Status {
	try_report(|| {
		post.insert(mata_core::Interval::try_from(interval)?, *target);
		Ok(())
	})
}

fn interval_post_insert_all(
	post: &mut IntervalPost,
	interval: Interval,
	targets: StateList,
) -> Status {
	try_report(|| {
		post.insert_all(interval.try_into()?, &targets);
		Ok(())
	})
}

fn interval_post_remove(post: &mut IntervalPost, interval: Interval, target: State) -> Status {
	try_report(|| {
		post.remove(mata_core::Interval::try_from(interval)?, *target);
		Ok(())
	})
}

fn interval_post_clear(post: &mut IntervalPost) {
	post.clear();
}

fn interval_post_from_moves(moves: IntervalMoveList, post: &mut IntervalPost) -> Status {
	try_report(|| {
		BUILDER.with_borrow_mut(|builder| {
			let result = moves
				.iter()
				.try_for_each(|&IntervalMove { interval, target }| {
					builder.insert(mata_core::Interval::try_from(interval)?, target);
					Ok(())
				});

			// This also empties the builder.
			*post = builder.build();

			result
		})
	})
}

/// The entry, which keeps its symbol but no targets.
fn take(entry: &mut SymbolPost) -> SymbolPost {
	let empty = Entry::new(entry.key());
	mem::replace(entry, empty)
}

fn targets_block(targets: &Targets) -> StateBlock {
	StateBlock {
		start: targets.as_ptr().cast(),
		size: targets.len(),
	}
}

fn targets_capacity(targets: &Targets) -> usize {
	targets.capacity()
}

fn targets_reserve(targets: &mut Targets, num_states: usize) -> Status {
	report(|| {
		let num_added = num_states.saturating_sub(targets.len());
		targets.reserve(num_added);
	})
}

fn targets_insert(targets: &mut Targets, state: State, is_new: &mut bool) -> *const State {
	let (index, is_inserted) = targets.insert_full(*state);
	*is_new = is_inserted;

	targets[index..].as_ptr().cast()
}

fn targets_splice(targets: &mut Targets, first: usize, last: usize, states: StateList) -> Status {
	report(|| targets.splice(first..last, &states))
}

fn states_insert(states: &mut States, state: State) -> Status {
	report(|| {
		states.insert(*state);
	})
}

fn states_remove(states: &mut States, state: State) {
	states.remove(*state);
}

fn states_clear(states: &mut States) {
	states.clear();
}

fn states_extend_domain(states: &mut States, size: usize) -> Status {
	report(|| states.extend_domain(size))
}

fn states_shrink_domain(states: &mut States) {
	states.shrink_domain();
}

fn levels_reserve(levels: &mut LevelItems, num_levels: usize) -> Status {
	report(|| {
		let num_added = num_levels.saturating_sub(levels.len());
		levels.reserve_exact(num_added);
	})
}

fn levels_resize(levels: &mut LevelItems, num_levels: usize, level: u32) -> Status {
	report(|| levels.resize(num_levels, Level::new(level)))
}

fn levels_shrink_to_fit(levels: &mut LevelItems) {
	levels.shrink_to_fit();
}

fn levels_splice(
	levels: &mut LevelItems,
	first: usize,
	last: usize,
	new_levels: LevelList,
) -> Status {
	report(|| {
		levels.splice(first..last, new_levels.iter().copied());
	})
}
