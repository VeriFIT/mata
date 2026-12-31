//! The types that the bridges of `cxx` share.
//!
//! A bridge is a module with the signatures of its functions, from which `cxx` makes the declarations for both
//! languages. It trusts that a type has the same layout in both. Only this module says so, for the types that C++ code
//! finds under the same names in the headers of `bindings/cpp/src/ffi`.
//!
//! The bridges use no strings, lists or slices of `cxx`, since a program may link `libmata` together with another copy
//! of `cxx`, and these types need its functions.

use std::borrow::Cow;
use std::marker::PhantomData;
use std::mem::{self, MaybeUninit};
use std::ops::{Deref, DerefMut};
use std::pin::Pin;
use std::slice;
use std::str::Utf8Error;

use ascii::AsAsciiStr;
use cxx::kind::Trivial;
use cxx::{ExternType, type_id};
use mata_core::bdd::Bdd;
use mata_types::ids::Distance;
use mata_types::{Level, Levels, Renaming, Symbol};
use ref_cast::RefCast;

use crate::delta::LevelItems;
use crate::formulas::ffi::FormulaNode;
use crate::intervals::{
	Interval, IntervalDelta, IntervalMove, IntervalNfa, IntervalNft, IntervalPost,
};
use crate::parser::ffi::NamedTransition;
use crate::parser::ffi::{LineToken, SectionKey};
use crate::run::ffi::TapeWord;
use crate::trees::ffi::{TreeNode, TreeParts, TreeRule};
use crate::{Automaton, Delta, Nft, State, StatePost, States, SymbolPost, Targets, Transition};

/// What C++ code has in the place of no state, which is the largest number.
//
// SAFETY: a state has the layout of an integer, for which all bits are allowed.
pub(crate) const NO_STATE: State = unsafe { mem::transmute([u8::MAX; size_of::<State>()]) };

/// A type of another crate in a signature, since `cxx` asks for types of this one.
#[derive(Clone, Copy, Debug, RefCast)]
#[repr(transparent)]
pub struct Shared<T>(pub T);

impl<T> Deref for Shared<T> {
	type Target = T;

	fn deref(&self) -> &T {
		&self.0
	}
}

impl<T> DerefMut for Shared<T> {
	fn deref_mut(&mut self) -> &mut T {
		&mut self.0
	}
}

/// Items that belong to somebody else.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Items<'a, T> {
	start: *const T,
	len: usize,
	owner: PhantomData<&'a [T]>,
}

impl<'a, T> Items<'a, T> {
	/// The items for as long as their owner keeps them.
	pub(crate) fn items(&self) -> &'a [T] {
		if self.len == 0 {
			// A C++ container without items may have no address.
			&[]
		} else {
			// SAFETY: the fields come from a slice or from a C++ container that lives as long as the signature says.
			unsafe { slice::from_raw_parts(self.start, self.len) }
		}
	}
}

impl<'a, T> Items<'a, &'a Shared<T>> {
	/// The objects at the addresses of the list.
	pub(crate) fn objects(&self) -> impl Iterator<Item = &'a T> + use<'a, T> {
		self.items().iter().map(|&object| &**object)
	}
}

impl<T> Deref for Items<'_, T> {
	type Target = [T];

	fn deref(&self) -> &[T] {
		self.items()
	}
}

impl<'a, T> IntoIterator for &Items<'a, T> {
	type Item = &'a T;
	type IntoIter = slice::Iter<'a, T>;

	fn into_iter(self) -> slice::Iter<'a, T> {
		self.items().iter()
	}
}

impl<'a, T> From<&'a [T]> for Items<'a, T> {
	fn from(items: &'a [T]) -> Items<'a, T> {
		Items {
			start: items.as_ptr(),
			len: items.len(),
			owner: PhantomData,
		}
	}
}

impl<'a, T: Clone> From<Items<'a, T>> for Cow<'a, [T]> {
	fn from(items: Items<'a, T>) -> Cow<'a, [T]> {
		Cow::Borrowed(items.items())
	}
}

/// C++ code keeps distances in the same type as states.
impl<'a> From<&'a [Distance]> for Items<'a, State> {
	fn from(distances: &'a [Distance]) -> Items<'a, State> {
		Items {
			start: distances.as_ptr().cast(),
			len: distances.len(),
			owner: PhantomData,
		}
	}
}

impl<'a> Items<'a, State> {
	/// The distances that C++ code keeps in the type of states.
	pub(crate) fn distances(&self) -> &'a [Distance] {
		let states = self.items();

		// SAFETY: a distance has the layout of the same integer as a state, for which all bits are allowed.
		unsafe { slice::from_raw_parts(states.as_ptr().cast(), states.len()) }
	}
}

/// Text, whose bytes are characters in C++.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub struct Text<'a>(Items<'a, u8>);

impl Deref for Text<'_> {
	type Target = [u8];

	fn deref(&self) -> &[u8] {
		&self.0
	}
}

impl<'a> From<&'a [u8]> for Text<'a> {
	fn from(text: &'a [u8]) -> Text<'a> {
		Text(text.into())
	}
}

impl<'a> From<&'a str> for Text<'a> {
	fn from(text: &'a str) -> Text<'a> {
		text.as_bytes().into()
	}
}

impl<'a> Text<'a> {
	/// The text if it is in UTF-8.
	pub(crate) fn str(&self) -> Result<&'a str, Utf8Error> {
		let text = self.0.items();

		// Names are short and nearly always ASCII, for which this check is much faster than the other one.
		match text.as_ascii_str() {
			Ok(ascii) => Ok(ascii.as_str()),
			Err(_) => str::from_utf8(text),
		}
	}
}

impl<'a> Items<'a, Text<'a>> {
	/// The texts if they are all in UTF-8.
	pub(crate) fn strs(&self) -> Result<Vec<&'a str>, Utf8Error> {
		// Collecting results would not make room for all of them at once.
		let mut texts = Vec::with_capacity(self.len);

		for text in self.items() {
			texts.push(text.str()?);
		}

		Ok(texts)
	}
}

/// Says which C++ types have the same layout as types of this crate.
macro_rules! same_layout {
	($($type:ty => $name:tt),* $(,)?) => {$(
		// SAFETY: both languages compare the sizes, or both declare the same fields.
		unsafe impl ExternType for $type {
			type Id = type_id!($name);
			type Kind = Trivial;
		}
	)*};
}

same_layout! {
	Interval => "mata::ffi::Interval",
	Items<'_, &'_ Shared<Automaton>> => "mata::ffi::AutomatonList",
	Items<'_, &'_ Shared<IntervalNfa>> => "mata::ffi::IntervalNfaList",
	Items<'_, &'_ Shared<IntervalNft>> => "mata::ffi::IntervalNftList",
	Items<'_, &'_ Shared<Nft>> => "mata::ffi::NftList",
	Items<'_, Bdd> => "mata::ffi::BddList",
	Items<'_, FormulaNode<'_>> => "mata::ffi::FormulaNodeList",
	Items<'_, Interval> => "mata::ffi::IntervalList",
	Items<'_, IntervalMove> => "mata::ffi::IntervalMoveList",
	Items<'_, Items<'_, Symbol>> => "mata::ffi::WordList",
	Items<'_, Items<'_, u32>> => "mata::ffi::CountLists",
	Items<'_, Level> => "mata::ffi::LevelList",
	Items<'_, LineToken<'_>> => "mata::ffi::LineTokenList",
	Items<'_, NamedTransition<'_>> => "mata::ffi::NamedTransitionList",
	Items<'_, SectionKey<'_>> => "mata::ffi::SectionKeyList",
	Items<'_, State> => "mata::ffi::StateList",
	Items<'_, Symbol> => "mata::ffi::SymbolList",
	Items<'_, TapeWord<'_>> => "mata::ffi::TapeWordList",
	Items<'_, Text<'_>> => "mata::ffi::TextList",
	Items<'_, Transition> => "mata::ffi::TransitionList",
	Items<'_, TreeNode> => "mata::ffi::TreeNodeList",
	Items<'_, TreeParts<'_>> => "mata::ffi::TreePartsList",
	Items<'_, TreeRule<'_>> => "mata::ffi::TreeRuleList",
	Items<'_, bool> => "mata::ffi::BoolList",
	Items<'_, u32> => "mata::ffi::LengthList",
	Items<'_, u64> => "mata::ffi::BitList",
	Items<'_, u8> => "mata::ffi::ByteList",
	Items<'_, usize> => "mata::ffi::SizeList",
	Shared<Automaton> => "mata::ffi::Automaton",
	Shared<Bdd> => "mata::ffi::Bdd",
	Shared<Delta> => "mata::ffi::Delta",
	Shared<IntervalDelta> => "mata::ffi::IntervalDelta",
	Shared<IntervalNfa> => "mata::ffi::IntervalNfa",
	Shared<IntervalNft> => "mata::ffi::IntervalNft",
	Shared<IntervalPost> => "mata::ffi::IntervalPost",
	Shared<Level> => "mata::ffi::Level",
	Shared<LevelItems> => "mata::ffi::LevelItems",
	Shared<Levels> => "mata::ffi::Levels",
	Shared<Nft> => "mata::ffi::Nft",
	Shared<State> => "mata::ffi::State",
	Shared<StatePost> => "mata::ffi::StatePost",
	Shared<States> => "mata::ffi::States",
	Shared<SymbolPost> => "mata::ffi::SymbolPost",
	Shared<Targets> => "mata::ffi::Targets",
	Shared<Transition> => "mata::ffi::Transition",
	Shared<MaybeUninit<Delta>> => "mata::ffi::DeltaPlace",
	Shared<MaybeUninit<IntervalDelta>> => "mata::ffi::IntervalDeltaPlace",
	Shared<MaybeUninit<IntervalPost>> => "mata::ffi::IntervalPostPlace",
	Shared<MaybeUninit<LevelItems>> => "mata::ffi::LevelItemsPlace",
	Shared<MaybeUninit<StatePost>> => "mata::ffi::StatePostPlace",
	Shared<MaybeUninit<States>> => "mata::ffi::StatesPlace",
	Text<'_> => "mata::ffi::Text",
}

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	unsafe extern "C++" {
		include!("../bridge.hh");

		type BitList<'a> = crate::bridge::Items<'a, u64>;
		type BoolList<'a> = crate::bridge::Items<'a, bool>;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::Interval>;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type Text<'a> = crate::bridge::Text<'a>;

		/// The C++ class `std::string`.
		type TextBuffer;
		fn assign_text(buffer: Pin<&mut TextBuffer>, text: Text);

		/// The C++ class `std::vector<uint64_t>`.
		type BitBuffer;
		fn assign_bits(buffer: Pin<&mut BitBuffer>, words: BitList);

		/// The C++ class `std::vector<mata::nfaintv::Interval>`.
		type IntervalBuffer;
		fn assign_intervals(buffer: Pin<&mut IntervalBuffer>, intervals: IntervalList);

		/// The C++ class `std::vector<size_t>`.
		type SizeBuffer;
		fn assign_sizes(buffer: Pin<&mut SizeBuffer>, sizes: SizeList);

		/// The C++ class `mata::BoolVector`.
		type BoolVector;
		fn assign_marks(marks: Pin<&mut BoolVector>, items: BoolList);

		/// The C++ class `std::optional<mata::Word>`.
		type FoundWord;
		fn set_word(word: Pin<&mut FoundWord>, symbols: SymbolList);

		/// The C++ class `std::vector<mata::State>`.
		type StateBuffer;
		fn assign_states(buffer: Pin<&mut StateBuffer>, states: StateList);

		/// The C++ class `mata::Word`.
		type Word;
		fn assign_word(word: Pin<&mut Word>, symbols: SymbolList);
	}
}

pub use ffi::{
	BitBuffer, BoolVector, FoundWord, IntervalBuffer, SizeBuffer, StateBuffer, TextBuffer, Word,
	assign_bits, assign_marks, assign_sizes, assign_states, assign_text, assign_word,
};

/// Stores states in the order in which they come.
pub(crate) fn store_states(buffer: Pin<&mut StateBuffer>, states: impl IntoIterator<Item = State>) {
	let states = states.into_iter().collect::<Vec<_>>();
	assign_states(buffer, states.as_slice().into());
}

/// Stores intervals in the order in which they come.
pub(crate) fn store_intervals(
	buffer: Pin<&mut IntervalBuffer>,
	intervals: impl IntoIterator<Item = mata_types::Interval>,
) {
	let intervals = intervals
		.into_iter()
		.map(Interval::from)
		.collect::<Vec<_>>();

	ffi::assign_intervals(buffer, intervals.as_slice().into());
}

/// Stores the old number of every new state.
pub(crate) fn assign_old_states(old_states: Pin<&mut StateBuffer>, renaming: &Renaming) {
	store_states(old_states, renaming.representatives());
}

/// Stores the new number of every old state.
pub(crate) fn assign_new_states(new_states: Pin<&mut StateBuffer>, renaming: &Renaming) {
	let states = renaming.new_states();
	store_states(new_states, states.map(|state| state.unwrap_or(NO_STATE)));
}

/// Stores a result if there is one, and whether there is.
pub(crate) fn store_if_found<T>(found: Option<T>, result: &mut T, is_found: &mut bool) {
	*is_found = found.is_some();

	if let Some(found) = found {
		*result = found;
	}
}

/// Gives a word that was looked for to C++ code, whose place for it is empty.
pub(crate) fn store_found(word: Pin<&mut FoundWord>, found: Option<mata_types::Word>) {
	if let Some(found) = found {
		ffi::set_word(word, found.as_slice().into());
	}
}
