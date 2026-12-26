//! [`SmallStateSet`]: libmata's `SmallOrdVector<State, 2>`, the target set of a [`SymbolPost`](crate::SymbolPost).

use std::alloc::{self, Layout};
use std::fmt;
use std::ops::Deref;
use std::ptr;

use crate::State;

/// How many states fit inline.
const INLINE: usize = 2;

#[derive(Clone, Copy)]
union Buffer {
	inline: [State; INLINE],
	heap: *mut State,
}

/// A sorted set of states without duplicates, 16 bytes, holding up to two states inline.
///
/// Like libmata's `SmallOrdVector`, it moves to the heap once it outgrows the inline buffer, keeps its heap
/// block when it shrinks, grows by doubling, and copies itself in its final form: inline when it fits,
/// otherwise with the exact capacity.
pub struct SmallStateSet {
	len: u32,
	/// The capacity of the heap block, or 0 for the inline buffer.
	cap: u32,
	buf: Buffer,
}

// SAFETY: the set owns its heap block exclusively, like a `Vec<State>`.
unsafe impl Send for SmallStateSet {}
// SAFETY: shared references only read the states.
unsafe impl Sync for SmallStateSet {}

impl SmallStateSet {
	/// The empty set.
	#[must_use]
	pub const fn new() -> Self {
		SmallStateSet {
			len: 0,
			cap: 0,
			buf: Buffer {
				inline: [0; INLINE],
			},
		}
	}

	/// The set of `state`.
	#[must_use]
	#[inline]
	pub const fn single(state: State) -> Self {
		SmallStateSet {
			len: 1,
			cap: 0,
			buf: Buffer { inline: [state, 0] },
		}
	}

	/// The set of `states`, which are sorted and unique.
	#[must_use]
	pub fn from_sorted(states: &[State]) -> Self {
		debug_assert!(states.is_sorted_by(|a, b| a < b));
		let mut set = SmallStateSet::new();
		set.extend_sorted(states);
		set
	}

	/// Copies the targets, adding a common offset without rewriting the copy.
	#[inline]
	pub(crate) fn shifted(&self, offset: State) -> Self {
		let targets = self.as_slice();
		let mut result = Self::new();
		if targets.len() <= INLINE {
			let mut inline = [0; INLINE];
			for (out, &target) in inline.iter_mut().zip(targets) {
				*out = target + offset;
			}
			result.buf.inline = inline;
		} else {
			result.reserve(targets.len());
			let out = result.as_mut_ptr();
			for (index, &target) in targets.iter().enumerate() {
				// SAFETY: the freshly allocated buffer has room for every target.
				unsafe { out.add(index).write(target + offset) };
			}
		}
		result.len = self.len;
		result
	}

	/// Shifts a moved target set without replacing its backing allocation.
	pub(crate) fn shift(&mut self, offset: State) {
		let len = self.len as usize;
		// SAFETY: the active buffer holds `len` initialized states, and `self` is exclusively borrowed.
		let targets = unsafe { std::slice::from_raw_parts_mut(self.as_mut_ptr(), len) };
		for target in targets {
			*target += offset;
		}
	}

	/// The states, ascending.
	#[must_use]
	#[inline]
	pub fn as_slice(&self) -> &[State] {
		// SAFETY: `cap == 0` selects the inline buffer, which holds `len <= INLINE` states; otherwise the
		// heap block holds `len <= cap` initialized states.
		unsafe {
			if self.cap == 0 {
				self.buf.inline.get_unchecked(..self.len as usize)
			} else {
				std::slice::from_raw_parts(self.buf.heap, self.len as usize)
			}
		}
	}

	#[inline]
	fn as_mut_ptr(&mut self) -> *mut State {
		if self.cap == 0 {
			// SAFETY: the inline variant is active.
			unsafe { self.buf.inline.as_mut_ptr() }
		} else {
			// SAFETY: the heap variant is active.
			unsafe { self.buf.heap }
		}
	}

	/// The states, to change in place; the caller keeps them sorted and unique.
	#[must_use]
	#[inline]
	pub fn as_mut_slice(&mut self) -> &mut [State] {
		let len = self.len as usize;
		// SAFETY: the active buffer holds `len` initialized states, borrowed mutably with the set.
		unsafe { std::slice::from_raw_parts_mut(self.as_mut_ptr(), len) }
	}

	/// Keeps the first `len` states, keeping the heap block.
	#[inline]
	pub fn truncate(&mut self, len: usize) {
		if len < self.len as usize {
			self.len = len as u32;
		}
	}

	/// Keeps the targets `staying` marks, renamed by the ascending `renaming`, in place.
	pub(crate) fn defragment(&mut self, staying: &[bool], renaming: &[State]) {
		let states = self.as_mut_slice();
		let mut kept = 0;
		for read in 0..states.len() {
			let state = states[read] as usize;
			if staying.get(state) == Some(&true) {
				states[kept] = renaming[state];
				kept += 1;
			}
		}
		self.truncate(kept);
	}

	/// The number of states.
	#[must_use]
	#[inline]
	pub fn len(&self) -> usize {
		self.len as usize
	}

	/// Whether the set is empty.
	#[must_use]
	#[inline]
	pub fn is_empty(&self) -> bool {
		self.len == 0
	}

	/// How many states fit without reallocating.
	#[must_use]
	#[inline]
	pub fn capacity(&self) -> usize {
		if self.cap == 0 {
			INLINE
		} else {
			self.cap as usize
		}
	}

	/// Makes room for `capacity` states in total.
	pub fn reserve(&mut self, capacity: usize) {
		if capacity > self.capacity() {
			self.reallocate(capacity);
		}
	}

	#[cold]
	fn reallocate(&mut self, capacity: usize) {
		let new_cap = u32::try_from(capacity).expect("capacity overflow");
		let layout = Layout::array::<State>(capacity).expect("capacity overflow");
		// SAFETY: the layout has a non-zero size, as `capacity > INLINE`.
		#[allow(clippy::cast_ptr_alignment, reason = "the layout is that of `State`s")]
		let block = unsafe { alloc::alloc(layout) }.cast::<State>();
		if block.is_null() {
			alloc::handle_alloc_error(layout);
		}
		// SAFETY: both point to at least `len` states and do not overlap.
		unsafe { ptr::copy_nonoverlapping(self.as_slice().as_ptr(), block, self.len as usize) };
		self.release();
		self.buf.heap = block;
		self.cap = new_cap;
	}

	fn release(&mut self) {
		if self.cap != 0 {
			let layout = Layout::array::<State>(self.cap as usize).expect("valid layout");
			// SAFETY: the block came from `alloc` with this layout.
			unsafe { alloc::dealloc(self.buf.heap.cast(), layout) };
			self.cap = 0;
		}
	}

	#[inline]
	fn grown_capacity(&self, needed: usize) -> usize {
		needed.max(2 * self.capacity())
	}

	/// Appends `state`, which is larger than every state of the set.
	#[inline]
	pub fn push_back(&mut self, state: State) {
		debug_assert!(self.last().is_none_or(|&last| last < state));
		self.push_unordered(state);
	}

	/// Appends `state` in any order; the caller calls [`Self::sort_and_dedup`] before the set is used.
	#[inline]
	pub(crate) fn push_unordered(&mut self, state: State) {
		let n = self.len as usize;
		if n == self.capacity() {
			self.reallocate(self.grown_capacity(n + 1));
		}
		// SAFETY: `n < capacity`.
		unsafe { *self.as_mut_ptr().add(n) = state };
		self.len += 1;
	}

	/// Appends `states`, sorted and unique, each larger than every state of the set.
	pub fn extend_sorted(&mut self, states: &[State]) {
		let n = self.len as usize;
		if n + states.len() > self.capacity() {
			self.reallocate(self.grown_capacity(n + states.len()));
		}
		// SAFETY: there is room for `states.len()` more states, and `states` cannot alias the set's storage
		// mutably borrowed here.
		unsafe {
			ptr::copy_nonoverlapping(states.as_ptr(), self.as_mut_ptr().add(n), states.len());
		}
		self.len += states.len() as u32;
	}

	/// Inserts `state`; returns whether it was not in the set yet.
	#[inline]
	pub fn insert(&mut self, state: State) -> bool {
		let n = self.len as usize;
		let index = match self.as_slice().last() {
			None => 0,
			Some(&last) if last < state => n,
			_ => match self.as_slice().binary_search(&state) {
				Ok(_) => return false,
				Err(index) => index,
			},
		};
		if n == self.capacity() {
			self.reallocate(self.grown_capacity(n + 1));
		}
		let keys = self.as_mut_ptr();
		// SAFETY: `index <= n < capacity`, so both ranges are in the block.
		unsafe {
			ptr::copy(keys.add(index), keys.add(index + 1), n - index);
			*keys.add(index) = state;
		}
		self.len += 1;
		true
	}

	/// Restores the order after [`Self::push_unordered`].
	pub(crate) fn sort_and_dedup(&mut self) {
		let states = self.as_mut_slice();
		states.sort_unstable();
		let mut len = states.len().min(1);
		for index in 1..states.len() {
			if states[index] != states[len - 1] {
				states[len] = states[index];
				len += 1;
			}
		}
		self.truncate(len);
	}

	/// Inserts `states`, sorted and unique, moving every larger state at most once.
	pub(crate) fn insert_sorted(&mut self, states: &[State]) {
		/// Up to this many states are inserted one by one, without an allocation.
		const MAX_SIZE_TO_INSERT_IN_PLACE: usize = 16;
		if states.len() <= MAX_SIZE_TO_INSERT_IN_PLACE {
			for &state in states {
				self.insert(state);
			}
			return;
		}
		if self.last().is_none_or(|&last| last < states[0]) {
			self.extend_sorted(states);
			return;
		}
		let missing: Vec<State> = states
			.iter()
			.copied()
			.filter(|&state| !self.contains(state))
			.collect();
		let mut end = self.len();
		self.extend_sorted(&missing);
		let merged = self.as_mut_slice();
		for (num_of_smaller, &state) in missing.iter().enumerate().rev() {
			let index = merged[..end].partition_point(|&other| other < state);
			merged.copy_within(index..end, index + num_of_smaller + 1);
			merged[index + num_of_smaller] = state;
			end = index;
		}
	}

	/// Removes `state`; returns whether it was in the set.
	pub fn remove(&mut self, state: State) -> bool {
		let Ok(index) = self.as_slice().binary_search(&state) else {
			return false;
		};
		let n = self.len as usize;
		let keys = self.as_mut_ptr();
		// SAFETY: `index < n`, so both ranges are in the block.
		unsafe { ptr::copy(keys.add(index + 1), keys.add(index), n - index - 1) };
		self.len -= 1;
		true
	}

	/// Whether `state` is in the set.
	#[must_use]
	#[inline]
	pub fn contains(&self, state: State) -> bool {
		self.as_slice().binary_search(&state).is_ok()
	}

	/// Removes every state, keeping the heap block.
	#[inline]
	pub fn clear(&mut self) {
		self.len = 0;
	}

	/// Replaces the states with `states`, sorted and unique.
	pub fn assign_sorted(&mut self, states: &[State]) {
		self.len = 0;
		self.extend_sorted(states);
	}
}

impl Default for SmallStateSet {
	fn default() -> Self {
		SmallStateSet::new()
	}
}

impl Drop for SmallStateSet {
	fn drop(&mut self) {
		self.release();
	}
}

impl Clone for SmallStateSet {
	#[inline]
	fn clone(&self) -> Self {
		if self.cap == 0 {
			return Self {
				len: self.len,
				cap: 0,
				buf: self.buf,
			};
		}
		Self::from_sorted(self.as_slice())
	}
}

impl Deref for SmallStateSet {
	type Target = [State];

	#[inline]
	fn deref(&self) -> &[State] {
		self.as_slice()
	}
}

impl PartialEq for SmallStateSet {
	#[inline]
	fn eq(&self, other: &Self) -> bool {
		// Most sets have one or two states, for which comparing slices calls `memcmp`.
		match (self.as_slice(), other.as_slice()) {
			([lhs], [rhs]) => lhs == rhs,
			([lhs_first, lhs_last], [rhs_first, rhs_last]) => {
				lhs_first == rhs_first && lhs_last == rhs_last
			}
			(lhs, rhs) => lhs == rhs,
		}
	}
}

impl Eq for SmallStateSet {}

impl fmt::Debug for SmallStateSet {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_set().entries(self.as_slice()).finish()
	}
}

impl<'a> IntoIterator for &'a SmallStateSet {
	type Item = &'a State;
	type IntoIter = std::slice::Iter<'a, State>;

	fn into_iter(self) -> Self::IntoIter {
		self.as_slice().iter()
	}
}

#[cfg(test)]
mod tests {
	use super::SmallStateSet;

	#[test]
	fn inserts_sorted_states_as_a_union() {
		let evens: Vec<u32> = (0..40).map(|i| 2 * i).collect();
		for states in [
			vec![],
			vec![3, 4],
			(0..20).map(|i| 5 * i).collect(),
			(10..50).collect(),
			(100..140).collect(),
		] {
			for before in [&[][..], &evens] {
				let mut set = SmallStateSet::from_sorted(before);
				set.insert_sorted(&states);
				let mut expected = [before, &states].concat();
				expected.sort_unstable();
				expected.dedup();
				assert_eq!(set.as_slice(), expected);
			}
		}
	}

	#[test]
	fn stays_sorted_through_inline_and_heap() {
		let mut set = SmallStateSet::new();
		for state in [5, 1, 9, 1, 3, 7, 0] {
			set.insert(state);
		}
		assert_eq!(set.as_slice(), &[0, 1, 3, 5, 7, 9]);
		assert!(set.remove(5));
		assert!(!set.remove(5));
		assert_eq!(set.as_slice(), &[0, 1, 3, 7, 9]);
		assert_eq!(set.clone().capacity(), 5);
		let small = SmallStateSet::from_sorted(&[2, 4]);
		assert_eq!(small.capacity(), 2);
		assert_eq!(small.clone(), small);
	}
}
