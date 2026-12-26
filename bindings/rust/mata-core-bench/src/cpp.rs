//! The libmata side: automata owned through the C interface of `cpp/glue.cc`.

use std::ffi::{CString, c_char};
use std::path::Path;
use std::ptr::NonNull;

/// libmata's `Nfa`, opaque.
#[repr(C)]
pub(crate) struct RawNfa {
	_private: [u8; 0],
}

/// libmata's `nft::Nft`, opaque.
#[repr(C)]
pub(crate) struct RawNft {
	_private: [u8; 0],
}

unsafe extern "C" {
	fn mcb_nfa_from_flat(words: *const u32, len: usize) -> *mut RawNfa;
	fn mcb_nfa_clone(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_nfa_free(aut: *mut RawNfa);
	fn mcb_nfa_to_flat(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_words_free(words: *mut u32);
	fn mcb_prepare(aut: *mut RawNfa, step: *const c_char) -> i32;
	fn mcb_load_group(paths: *const *const c_char, num_paths: usize, len: *mut usize) -> *mut u32;
	fn mcb_nft_from_flat(words: *const u32, len: usize) -> *mut RawNft;
	fn mcb_nft_clone(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_free(aut: *mut RawNft);
	fn mcb_nft_to_flat(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_prepare(aut: *mut RawNft, step: *const c_char) -> i32;
	fn mcb_load_nft_group(path: *const c_char, len: *mut usize) -> *mut u32;
	fn mcb_text_data(text: *const RawText) -> *const u8;
	fn mcb_text_size(text: *const RawText) -> usize;
	fn mcb_text_free(text: *mut RawText);
}

/// libmata's `std::string`, opaque.
#[repr(C)]
pub(crate) struct RawText {
	_private: [u8; 0],
}

/// A string libmata printed, owned without copying it.
#[derive(Debug)]
pub(crate) struct CppText(NonNull<RawText>);

impl CppText {
	/// Takes ownership of a string the glue returned; `None` if it returned null.
	#[must_use]
	pub(crate) fn from_raw(raw: *mut RawText) -> Option<Self> {
		NonNull::new(raw).map(Self)
	}

	/// The bytes of the string.
	#[must_use]
	pub(crate) fn bytes(&self) -> &[u8] {
		// SAFETY: the string is alive and unchanged while borrowed.
		unsafe {
			std::slice::from_raw_parts(
				mcb_text_data(self.0.as_ptr()),
				mcb_text_size(self.0.as_ptr()),
			)
		}
	}
}

impl Drop for CppText {
	fn drop(&mut self) {
		// SAFETY: owned and not used after this.
		unsafe { mcb_text_free(self.0.as_ptr()) }
	}
}

/// Takes ownership of a C++ array of words.
pub(crate) fn take_words(words: *mut u32, len: usize) -> Vec<u32> {
	assert!(
		words.is_null() == (len == usize::MAX),
		"libmata flat export failed"
	);
	if !words.is_null() {
		// SAFETY: the glue returned an array of `len` words, freed here once copied.
		unsafe {
			let copy = std::slice::from_raw_parts(words, len).to_vec();
			mcb_words_free(words);
			return copy;
		}
	}
	// The glue reports an inapplicable input by this sentinel; the runner catches it.
	panic!("SKIPPED_INPUT");
}

/// A libmata automaton.
#[derive(Debug)]
pub(crate) struct CppNfa(NonNull<RawNfa>);

/// What a preparation step decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prepared {
	/// The input is ready for the next step.
	Ready,
	/// The operation does not apply to the input.
	Skip,
}

impl CppNfa {
	/// Takes ownership of an automaton the glue returned.
	///
	/// # Panics
	///
	/// When the glue returned null: libmata threw.
	#[must_use]
	pub(crate) fn from_raw(raw: *mut RawNfa) -> Self {
		CppNfa(NonNull::new(raw).expect("libmata threw"))
	}

	/// The automaton of the flat encoding `words`.
	#[must_use]
	pub(crate) fn from_flat(words: &[u32]) -> Option<Self> {
		// SAFETY: the glue only reads within the slice and returns an owned NFA or null.
		NonNull::new(unsafe { mcb_nfa_from_flat(words.as_ptr(), words.len()) }).map(Self)
	}

	/// The automaton for the glue.
	#[must_use]
	pub(crate) fn as_ptr(&self) -> *const RawNfa {
		self.0.as_ptr()
	}

	/// The automaton for the glue, to modify.
	#[must_use]
	pub(crate) fn as_mut_ptr(&mut self) -> *mut RawNfa {
		self.0.as_ptr()
	}

	/// The flat encoding.
	#[must_use]
	pub(crate) fn to_flat(&self) -> Vec<u32> {
		let mut len = 0;
		// SAFETY: the automaton is alive; the glue sets `len`.
		let words = unsafe { mcb_nfa_to_flat(self.as_ptr(), &raw mut len) };
		take_words(words, len)
	}

	/// Runs the preparation step `step` of `cpp/glue.cc`.
	///
	/// # Panics
	///
	/// When the step is unknown or libmata threw.
	pub(crate) fn prepare(&mut self, step: &str) -> Prepared {
		let step = CString::new(step).expect("no NUL in step names");
		// SAFETY: the automaton is alive and the name a C string.
		match unsafe { mcb_prepare(self.as_mut_ptr(), step.as_ptr()) } {
			0 => Prepared::Ready,
			1 => Prepared::Skip,
			_ => panic!("preparation step {step:?} failed"),
		}
	}
}

impl Clone for CppNfa {
	fn clone(&self) -> Self {
		// SAFETY: the automaton is alive.
		CppNfa::from_raw(unsafe { mcb_nfa_clone(self.as_ptr()) })
	}
}

impl Drop for CppNfa {
	fn drop(&mut self) {
		// SAFETY: owned since `from_raw`, freed once.
		unsafe { mcb_nfa_free(self.as_mut_ptr()) }
	}
}

// Calls of glue operations by their C signature. Each takes live automata, which `CppNfa` guarantees; a
// glue operation that returns a decision returns 0 or 1, or -1 when libmata threw.

/// A glue operation from one automaton to an automaton.
pub(crate) type Nfa1 = unsafe extern "C" fn(*const RawNfa) -> *mut RawNfa;
/// A glue operation from two automata to an automaton.
pub(crate) type Nfa2 = unsafe extern "C" fn(*const RawNfa, *const RawNfa) -> *mut RawNfa;
/// A glue decision on one automaton.
pub(crate) type Bool1 = unsafe extern "C" fn(*const RawNfa) -> i32;
/// A glue decision on two automata.
pub(crate) type Bool2 = unsafe extern "C" fn(*const RawNfa, *const RawNfa) -> i32;
/// A glue operation that changes its automaton in place; returns 0, or -1 when libmata threw.
pub(crate) type InPlace1 = unsafe extern "C" fn(*mut RawNfa) -> i32;

/// Calls `op` on `aut`.
pub(crate) fn nfa1(op: Nfa1, aut: &CppNfa) -> CppNfa {
	// SAFETY: `aut` is alive.
	CppNfa::from_raw(unsafe { op(aut.as_ptr()) })
}

/// Calls `op` on `lhs` and `rhs`.
pub(crate) fn nfa2(op: Nfa2, lhs: &CppNfa, rhs: &CppNfa) -> CppNfa {
	// SAFETY: both are alive.
	CppNfa::from_raw(unsafe { op(lhs.as_ptr(), rhs.as_ptr()) })
}

fn decision(value: i32) -> bool {
	assert!(value >= 0, "libmata threw");
	value != 0
}

/// Calls `op` on `aut`.
pub(crate) fn bool1(op: Bool1, aut: &CppNfa) -> bool {
	// SAFETY: `aut` is alive.
	decision(unsafe { op(aut.as_ptr()) })
}

/// A glue operation from one automaton to words, setting their number.
pub(crate) type Words1 = unsafe extern "C" fn(*const RawNfa, *mut usize) -> *mut u32;

/// Calls `op` on `aut`.
///
/// # Panics
///
/// When libmata threw.
pub(crate) fn words1(op: Words1, aut: &CppNfa) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: `aut` is alive; the glue sets `len`.
	let words = unsafe { op(aut.as_ptr(), &raw mut len) };
	take_words(words, len)
}

/// Calls `op` on `lhs` and `rhs`.
pub(crate) fn bool2(op: Bool2, lhs: &CppNfa, rhs: &CppNfa) -> bool {
	// SAFETY: both are alive.
	decision(unsafe { op(lhs.as_ptr(), rhs.as_ptr()) })
}

/// Calls `op` on `aut`, which it changes.
pub(crate) fn in_place1(op: InPlace1, aut: &mut CppNfa) {
	// SAFETY: `aut` is alive and borrowed mutably.
	assert!(unsafe { op(aut.as_mut_ptr()) } == 0, "libmata threw");
}

/// Loads the .mata files `paths` over one alphabet, mintermized together, as automata-lib-bench does, into
/// a flat group; `None` if libmata failed.
#[must_use]
pub(crate) fn load_group(paths: &[&Path]) -> Option<Vec<u32>> {
	let names: Vec<CString> = paths
		.iter()
		.map(|path| CString::new(path.as_os_str().as_encoded_bytes()).expect("no NUL in paths"))
		.collect();
	let pointers: Vec<*const c_char> = names.iter().map(|name| name.as_ptr()).collect();
	let mut len = 0;
	// SAFETY: `pointers` holds `names.len()` C strings alive for the call.
	let words = unsafe { mcb_load_group(pointers.as_ptr(), pointers.len(), &raw mut len) };
	(!words.is_null()).then(|| take_words(words, len))
}

/// A libmata transducer.
#[derive(Debug)]
pub(crate) struct CppNft(NonNull<RawNft>);

impl CppNft {
	/// Takes ownership of a transducer the glue returned.
	///
	/// # Panics
	///
	/// When the glue returned null: libmata threw.
	#[must_use]
	pub(crate) fn from_raw(raw: *mut RawNft) -> Self {
		CppNft(NonNull::new(raw).expect("libmata threw"))
	}

	/// The transducer of the flat encoding `words`.
	#[must_use]
	pub(crate) fn from_flat(words: &[u32]) -> Option<Self> {
		// SAFETY: the glue only reads within the slice and returns an owned NFT or null.
		NonNull::new(unsafe { mcb_nft_from_flat(words.as_ptr(), words.len()) }).map(Self)
	}

	/// The transducer for the glue.
	#[must_use]
	pub(crate) fn as_ptr(&self) -> *const RawNft {
		self.0.as_ptr()
	}

	/// The transducer for the glue, to modify.
	#[must_use]
	pub(crate) fn as_mut_ptr(&mut self) -> *mut RawNft {
		self.0.as_ptr()
	}

	/// The flat encoding.
	#[must_use]
	pub(crate) fn to_flat(&self) -> Vec<u32> {
		let mut len = 0;
		// SAFETY: the transducer is alive; the glue sets `len`.
		let words = unsafe { mcb_nft_to_flat(self.as_ptr(), &raw mut len) };
		take_words(words, len)
	}

	/// Runs the preparation step `step` of `cpp/nft-glue.cc`.
	///
	/// # Panics
	///
	/// When the step is unknown or libmata threw.
	pub(crate) fn prepare(&mut self, step: &str) -> Prepared {
		let step = CString::new(step).expect("no NUL in step names");
		// SAFETY: the transducer is alive and the name a C string.
		match unsafe { mcb_nft_prepare(self.as_mut_ptr(), step.as_ptr()) } {
			0 => Prepared::Ready,
			1 => Prepared::Skip,
			_ => panic!("preparation step {step:?} failed"),
		}
	}
}

impl Clone for CppNft {
	fn clone(&self) -> Self {
		// SAFETY: the transducer is alive.
		CppNft::from_raw(unsafe { mcb_nft_clone(self.as_ptr()) })
	}
}

impl Drop for CppNft {
	fn drop(&mut self) {
		// SAFETY: owned since `from_raw`, freed once.
		unsafe { mcb_nft_free(self.as_mut_ptr()) }
	}
}

/// A glue operation from one transducer to a transducer.
pub(crate) type Nft1 = unsafe extern "C" fn(*const RawNft) -> *mut RawNft;
/// A glue decision on one transducer.
pub(crate) type NftBool1 = unsafe extern "C" fn(*const RawNft) -> i32;
/// A glue operation that changes its transducer in place; returns 0, or -1 when libmata threw.
pub(crate) type NftInPlace1 = unsafe extern "C" fn(*mut RawNft) -> i32;
/// A glue operation from two transducers to a transducer.
pub(crate) type Nft2 = unsafe extern "C" fn(*const RawNft, *const RawNft) -> *mut RawNft;
/// A glue decision on two transducers.
pub(crate) type NftBool2 = unsafe extern "C" fn(*const RawNft, *const RawNft) -> i32;

/// Calls `op` on `aut`.
pub(crate) fn nft1(op: Nft1, aut: &CppNft) -> CppNft {
	// SAFETY: `aut` is alive.
	CppNft::from_raw(unsafe { op(aut.as_ptr()) })
}

/// Calls `op` on `aut`.
pub(crate) fn nft_bool1(op: NftBool1, aut: &CppNft) -> bool {
	// SAFETY: `aut` is alive.
	decision(unsafe { op(aut.as_ptr()) })
}

/// Calls `op` on `aut`, which it changes.
pub(crate) fn nft_in_place1(op: NftInPlace1, aut: &mut CppNft) {
	// SAFETY: `aut` is alive and borrowed mutably.
	assert!(unsafe { op(aut.as_mut_ptr()) } == 0, "libmata threw");
}

/// Calls `op` on `lhs` and `rhs`.
pub(crate) fn nft2(op: Nft2, lhs: &CppNft, rhs: &CppNft) -> CppNft {
	// SAFETY: both are alive.
	CppNft::from_raw(unsafe { op(lhs.as_ptr(), rhs.as_ptr()) })
}

/// Calls `op` on `lhs` and `rhs`.
pub(crate) fn nft_bool2(op: NftBool2, lhs: &CppNft, rhs: &CppNft) -> bool {
	// SAFETY: both are alive.
	decision(unsafe { op(lhs.as_ptr(), rhs.as_ptr()) })
}

/// Loads every section of the NFT file `path` over one numeric alphabet, as automata-lib-bench's NFT programs
/// do, into a flat group; `None` if libmata failed.
#[must_use]
pub(crate) fn load_nft_group(path: &Path) -> Option<Vec<u32>> {
	let name = CString::new(path.as_os_str().as_encoded_bytes()).expect("no NUL in paths");
	let mut len = 0;
	// SAFETY: `name` is a C string alive for the call.
	let words = unsafe { mcb_load_nft_group(name.as_ptr(), &raw mut len) };
	(!words.is_null()).then(|| take_words(words, len))
}
