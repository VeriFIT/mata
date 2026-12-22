//! NFT alphabet metadata: libmata's `IntAlphabet`, `EnumAlphabet`, `OnTheFlyAlphabet` and `AlphabetLevels`,
//! and the NFT operations that resolve symbols through them (`Nft::resolve_alphabet`,
//! `get_symbols_to_work_with`, `fill_alphabet`, `create_alphabet`, `Nft::add_transition` by name,
//! `Nft::insert_identity` over an alphabet, `compose_alphabets`, and inclusion and equivalence with an alphabet).
//!
//! An [`Nft`] carries no alphabet: the per-level alphabets libmata keeps in `Nft::alphabets` are passed
//! alongside as an `Option<&AlphabetLevels>`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::nft_compose::validate_composition_request;
use super::nft_composition::InvalidComposition;
use super::nft_inclusion::{NftInclusionAlgorithm, are_equivalent_over, is_included_over};
use crate::nft::{DONT_CARE, InvalidLevels, JumpMode, Level};
use crate::{EPSILON, Nft, Run, State, Symbol, Word};

/// The name of [`EPSILON`] in every named alphabet (libmata's `EPSILON_NAME`).
pub const EPSILON_NAME: &str = "<eps>";
/// The name of [`DONT_CARE`] in every named alphabet (libmata's `DONT_CARE_NAME`).
pub const DONT_CARE_NAME: &str = "<dntcr>";

/// Whether `name` is reserved for a special symbol and cannot be registered as an ordinary name.
#[must_use]
pub fn is_reserved_symbol_name(name: &str) -> bool {
	name == EPSILON_NAME || name == DONT_CARE_NAME
}

/// Writes `name` as one `.mata` symbol token, quoting it exactly as libmata does.
#[must_use]
pub fn quote_symbol_name(name: &str) -> String {
	let needs_quotes = name.is_empty()
		|| name.ends_with('\\')
		|| name.bytes().any(|byte| {
			byte == 0x0b || byte.is_ascii_whitespace() || b"\"#()!&|\\@%".contains(&byte)
		});
	if !needs_quotes {
		return name.to_owned();
	}
	let mut output = String::with_capacity(name.len() + 2);
	output.push('"');
	for ch in name.chars() {
		if ch == '"' {
			output.push('\\');
		}
		output.push(ch);
	}
	output.push('"');
	output
}

/// A failed alphabet operation (libmata's `std::runtime_error` from an alphabet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlphabetError(pub String);

impl fmt::Display for AlphabetError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for AlphabetError {}

/// A failed NFT operation over alphabets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NftAlphabetError {
	/// The alphabet failed.
	Alphabet(AlphabetError),
	/// The levels of an operand are invalid.
	Levels(InvalidLevels),
	/// The composition request is invalid.
	Composition(InvalidComposition),
}

impl fmt::Display for NftAlphabetError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Alphabet(error) => error.fmt(formatter),
			Self::Levels(error) => error.fmt(formatter),
			Self::Composition(InvalidComposition(message)) => formatter.write_str(message),
		}
	}
}

impl std::error::Error for NftAlphabetError {}

impl From<AlphabetError> for NftAlphabetError {
	fn from(error: AlphabetError) -> Self {
		Self::Alphabet(error)
	}
}

impl From<InvalidLevels> for NftAlphabetError {
	fn from(error: InvalidLevels) -> Self {
		Self::Levels(error)
	}
}

impl From<InvalidComposition> for NftAlphabetError {
	fn from(error: InvalidComposition) -> Self {
		Self::Composition(error)
	}
}

/// The whole of `text` as a decimal symbol: no sign, white space or trailing characters (libmata's
/// `parse_symbol`).
fn parse_symbol(text: &str) -> Result<Symbol, AlphabetError> {
	text.bytes()
		.all(|byte| byte.is_ascii_digit())
		.then(|| text.parse().ok())
		.flatten()
		.ok_or_else(|| AlphabetError(format!("Cannot translate string '{text}' to symbol.")))
}

/// The enumerated symbols, named by their decimal numbers (libmata's `EnumAlphabet`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnumAlphabet {
	symbols: Vec<Symbol>,
	next: Symbol,
}

impl EnumAlphabet {
	/// The alphabet of `symbols`, with the insertion counter initially zero as in libmata's set constructor.
	#[must_use]
	pub fn new(symbols: impl IntoIterator<Item = Symbol>) -> Self {
		let mut symbols: Vec<Symbol> = symbols.into_iter().collect();
		symbols.sort_unstable();
		symbols.dedup();
		EnumAlphabet { symbols, next: 0 }
	}

	/// The sorted symbols.
	#[must_use]
	pub fn symbols(&self) -> &[Symbol] {
		&self.symbols
	}

	/// The next value handed out by an insertion counter.
	#[must_use]
	pub const fn next_value(&self) -> Symbol {
		self.next
	}

	/// The number of enumerated symbols.
	#[must_use]
	pub fn len(&self) -> usize {
		self.symbols.len()
	}

	/// Whether no symbol is enumerated.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.symbols.is_empty()
	}

	/// Adds `symbol`, advancing the insertion counter as libmata's `add_new_symbol` does.
	pub fn add_new_symbol(&mut self, symbol: Symbol) {
		self.add_symbols_from([symbol]);
		self.update_next_symbol_value(symbol);
	}

	/// Parses and adds the decimal symbol `name`.
	///
	/// # Errors
	///
	/// See [`Alphabet::Int`]'s numeric translation.
	pub fn add_new_symbol_named(&mut self, name: &str) -> Result<(), AlphabetError> {
		self.add_new_symbol(parse_symbol(name)?);
		Ok(())
	}

	/// Adds symbols without advancing the insertion counter, as libmata's `add_symbols_from` does.
	pub fn add_symbols_from(&mut self, symbols: impl IntoIterator<Item = Symbol>) {
		self.symbols.extend(symbols);
		self.symbols.sort_unstable();
		self.symbols.dedup();
	}

	/// Advances the insertion counter past `value` (with libmata's wrapping at `EPSILON`).
	pub fn update_next_symbol_value(&mut self, value: Symbol) {
		if self.next <= value {
			self.next = value.wrapping_add(1);
		}
	}

	/// Removes `symbol`, returning whether it was present.
	pub fn erase(&mut self, symbol: Symbol) -> bool {
		let present = self
			.symbols
			.binary_search(&symbol)
			.map(|index| {
				self.symbols.remove(index);
			})
			.is_ok();
		if symbol == self.next.wrapping_sub(1) {
			self.next = self.next.wrapping_sub(1);
		}
		present
	}

	/// Removes every symbol and resets the insertion counter.
	pub fn clear(&mut self) {
		self.symbols.clear();
		self.next = 0;
	}

	/// The enumerated symbols not in `symbols`, in any exclusion order.
	#[must_use]
	pub fn get_complement(&self, symbols: &[Symbol]) -> Vec<Symbol> {
		let ordered = symbols.is_sorted();
		self.symbols
			.iter()
			.filter(|symbol| {
				if ordered {
					symbols.binary_search(symbol).is_err()
				} else {
					!symbols.contains(symbol)
				}
			})
			.copied()
			.collect()
	}

	/// The decimal name of an enumerated symbol.
	///
	/// # Errors
	///
	/// When `symbol` is not enumerated.
	pub fn reverse_translate_symbol(&self, symbol: Symbol) -> Result<String, AlphabetError> {
		if self.symbols.binary_search(&symbol).is_err() {
			return Err(AlphabetError(format!(
				"Symbol '{symbol}' is out of range of enumeration."
			)));
		}
		Ok(symbol.to_string())
	}

	/// The enumerated symbol named `name`.
	///
	/// # Errors
	///
	/// When `name` is no decimal number or not enumerated.
	pub fn translate_symb(&self, name: &str) -> Result<Symbol, AlphabetError> {
		let symbol = parse_symbol(name)?;
		if self.symbols.binary_search(&symbol).is_err() {
			return Err(AlphabetError(format!(
				"Unknown symbol'{name}' to be translated to Symbol."
			)));
		}
		Ok(symbol)
	}
}

/// The names of an on-the-fly alphabet, with the cheap non-cryptographic hash used for parser-style names.
#[derive(Default)]
struct NameHasher(u64);

impl Hasher for NameHasher {
	fn write(&mut self, bytes: &[u8]) {
		let mut hash = if self.0 == 0 {
			0xcbf2_9ce4_8422_2325
		} else {
			self.0
		};
		for &byte in bytes {
			hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
		}
		self.0 = hash;
	}

	fn finish(&self) -> u64 {
		self.0
	}
}

type NameMap = HashMap<String, Symbol, BuildHasherDefault<NameHasher>>;

/// Names bound to symbols, a new name getting the next free number when it is first translated (libmata's
/// `OnTheFlyAlphabet`). [`EPSILON_NAME`] and [`DONT_CARE_NAME`] are reserved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnTheFlyAlphabet {
	names: NameMap,
	order: Vec<String>,
	first_names: HashMap<Symbol, String>,
	next: Symbol,
}

impl OnTheFlyAlphabet {
	/// The empty alphabet whose first new name gets `init_symbol`.
	#[must_use]
	pub fn new(init_symbol: Symbol) -> Self {
		OnTheFlyAlphabet {
			names: NameMap::default(),
			order: Vec::new(),
			first_names: HashMap::new(),
			next: init_symbol,
		}
	}

	/// The symbol bound to `name`, without the reserved names.
	#[must_use]
	pub fn symbol(&self, name: &str) -> Option<Symbol> {
		self.names.get(name).copied()
	}

	/// The bound names and their symbols, in no particular order.
	pub fn names(&self) -> impl Iterator<Item = (&str, Symbol)> {
		self.names
			.iter()
			.map(|(name, &symbol)| (name.as_str(), symbol))
	}

	/// The number the next new name gets.
	#[must_use]
	pub fn next_value(&self) -> Symbol {
		self.next
	}

	/// Whether no name is bound.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.names.is_empty()
	}

	/// The sorted, distinct symbols of the bound names.
	#[must_use]
	pub fn get_alphabet_symbols(&self) -> Vec<Symbol> {
		let mut symbols: Vec<Symbol> = self.names.values().copied().collect();
		symbols.sort_unstable();
		symbols.dedup();
		symbols
	}

	/// The symbol of `name`, binding it to the next free number if it is new.
	///
	/// # Errors
	///
	/// When a new name finds no number left below [`DONT_CARE`].
	pub fn translate_symb(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
		match name {
			EPSILON_NAME => return Ok(EPSILON),
			DONT_CARE_NAME => return Ok(DONT_CARE),
			_ => {}
		}
		if let Some(&symbol) = self.names.get(name) {
			return Ok(symbol);
		}
		if self.next >= DONT_CARE {
			return Err(AlphabetError(format!(
				"the alphabet has no symbol left for the name '{name}' (space exhausted below DONT_CARE)"
			)));
		}
		let symbol = self.next;
		self.try_add_new_symbol(name, symbol)?;
		self.next += 1;
		Ok(symbol)
	}

	/// Adds `name` with the next free value, rejecting duplicate names.
	///
	/// # Errors
	///
	/// When `name` is reserved, duplicate, or the ordinary symbol space is exhausted.
	pub fn add_new_symbol(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
		if self.next >= DONT_CARE {
			return Err(AlphabetError(format!(
				"the alphabet has no symbol left for the name '{name}' (space exhausted below DONT_CARE)"
			)));
		}
		let symbol = self.next;
		if !self.try_add_new_symbol(name, symbol)? {
			return Err(AlphabetError(
				"multiple occurrences of the same symbol".to_owned(),
			));
		}
		self.next += 1;
		Ok(symbol)
	}

	/// Adds `name` with an explicit `symbol`, advancing the next value.
	///
	/// # Errors
	///
	/// When `name` is reserved or duplicate.
	pub fn add_new_symbol_with_value(
		&mut self,
		name: &str,
		symbol: Symbol,
	) -> Result<(), AlphabetError> {
		if !self.try_add_new_symbol(name, symbol)? {
			return Err(AlphabetError(
				"multiple occurrences of the same symbol".to_owned(),
			));
		}
		self.update_next_symbol_value(symbol);
		Ok(())
	}

	/// Adds every name in order with consecutive values.
	///
	/// # Errors
	///
	/// See [`OnTheFlyAlphabet::add_new_symbol`].
	pub fn add_symbols_from(&mut self, names: &[impl AsRef<str>]) -> Result<(), AlphabetError> {
		for name in names {
			self.add_new_symbol(name.as_ref())?;
		}
		Ok(())
	}

	/// Adds explicit mappings; only accepted mappings advance the next value.
	///
	/// # Errors
	///
	/// When a name is reserved. Existing names are left unchanged.
	pub fn add_symbol_mappings(
		&mut self,
		mappings: impl IntoIterator<Item = (String, Symbol)>,
	) -> Result<(), AlphabetError> {
		for (name, symbol) in mappings {
			if self.try_add_new_symbol(&name, symbol)? {
				self.update_next_symbol_value(symbol);
			}
		}
		Ok(())
	}

	/// Binds `name` to `symbol` unless `name` is bound already; returns whether it was bound now. Does not
	/// advance the next value.
	///
	/// # Errors
	///
	/// When `name` is reserved.
	pub fn try_add_new_symbol(
		&mut self,
		name: &str,
		symbol: Symbol,
	) -> Result<bool, AlphabetError> {
		if is_reserved_symbol_name(name) {
			return Err(AlphabetError(format!(
				"Cannot register the reserved special-symbol name '{name}'."
			)));
		}
		if self.names.contains_key(name) {
			return Ok(false);
		}
		self.names.insert(name.to_owned(), symbol);
		self.order.push(name.to_owned());
		self.first_names
			.entry(symbol)
			.or_insert_with(|| name.to_owned());
		Ok(true)
	}

	/// The first-registered name of `symbol`.
	///
	/// # Errors
	///
	/// When no name maps to `symbol`.
	pub fn reverse_translate_symbol(&self, symbol: Symbol) -> Result<String, AlphabetError> {
		self.first_names.get(&symbol).cloned().ok_or_else(|| {
			AlphabetError(format!("symbol '{symbol}' is out of range of enumeration"))
		})
	}

	/// The registered symbols not in `symbols`, in any exclusion order.
	#[must_use]
	pub fn get_complement(&self, symbols: &[Symbol]) -> Vec<Symbol> {
		let ordered = symbols.is_sorted();
		self.get_alphabet_symbols()
			.into_iter()
			.filter(|symbol| {
				if ordered {
					symbols.binary_search(symbol).is_err()
				} else {
					!symbols.contains(symbol)
				}
			})
			.collect()
	}

	/// The number of registered names, including aliases.
	#[must_use]
	pub fn len(&self) -> usize {
		self.names.len()
	}

	/// Removes the first-registered name for `symbol`; other aliases remain.
	pub fn erase_symbol(&mut self, symbol: Symbol) -> bool {
		let Ok(name) = self.reverse_translate_symbol(symbol) else {
			return false;
		};
		self.erase(&name)
	}

	/// Removes `name`, returning whether it was registered.
	pub fn erase(&mut self, name: &str) -> bool {
		let Some(symbol) = self.names.remove(name) else {
			return false;
		};
		self.order.retain(|candidate| candidate != name);
		if self
			.first_names
			.get(&symbol)
			.is_some_and(|first| first == name)
		{
			if let Some(next) = self
				.order
				.iter()
				.find(|candidate| self.names[candidate.as_str()] == symbol)
			{
				self.first_names.insert(symbol, next.clone());
			} else {
				self.first_names.remove(&symbol);
			}
		}
		if !self.names.values().any(|&candidate| candidate == symbol)
			&& self.next != 0
			&& symbol == self.next - 1
		{
			self.next -= 1;
		}
		true
	}

	/// Removes every name and resets the next value.
	pub fn clear(&mut self) {
		self.names.clear();
		self.order.clear();
		self.first_names.clear();
		self.next = 0;
	}

	/// Makes the next value exceed `value`, unless `value` is [`EPSILON`].
	pub fn update_next_symbol_value(&mut self, value: Symbol) {
		if value < EPSILON && self.next <= value {
			self.next = value + 1;
		}
	}
}

/// Encodes a word of symbol names as a run without a state path (`nfa::encode_word` and `nft::encode_word`).
///
/// # Errors
///
/// See [`Alphabet::translate_word`].
pub fn encode_word(alphabet: &Alphabet, names: &[impl AsRef<str>]) -> Result<Run, AlphabetError> {
	Ok(Run {
		word: alphabet.translate_word(names)?,
		path: Vec::new(),
	})
}

/// An alphabet of one of libmata's kinds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alphabet {
	/// Every decimal number is a symbol; there is no symbol set (libmata's `IntAlphabet`).
	Int,
	/// See [`EnumAlphabet`].
	Enum(EnumAlphabet),
	/// See [`OnTheFlyAlphabet`].
	OnTheFly(OnTheFlyAlphabet),
}

impl Alphabet {
	/// The symbol of `name`; an [`Alphabet::OnTheFly`] binds a new name.
	///
	/// # Errors
	///
	/// As the alphabet's `translate_symb`.
	pub fn translate_symb(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
		match self {
			Alphabet::Int => parse_symbol(name),
			Alphabet::Enum(alphabet) => alphabet.translate_symb(name),
			Alphabet::OnTheFly(alphabet) => alphabet.translate_symb(name),
		}
	}

	/// Translates an entire word without adding new names.
	///
	/// # Errors
	///
	/// When a name is malformed for a numeric alphabet or is unknown in a finite alphabet.
	pub fn translate_word(&self, names: &[impl AsRef<str>]) -> Result<Word, AlphabetError> {
		fn unknown(name: &str) -> AlphabetError {
			AlphabetError(format!("Unknown symbol '{name}'"))
		}

		match self {
			Self::Int => names
				.iter()
				.map(|name| parse_symbol(name.as_ref()))
				.collect(),
			Self::Enum(alphabet) => names
				.iter()
				.map(|name| {
					let name = name.as_ref();
					let symbol = parse_symbol(name)?;
					if alphabet.symbols.binary_search(&symbol).is_err() {
						return Err(unknown(name));
					}
					Ok(symbol)
				})
				.collect(),
			Self::OnTheFly(alphabet) => names
				.iter()
				.map(|name| match name.as_ref() {
					EPSILON_NAME => Ok(EPSILON),
					DONT_CARE_NAME => Ok(DONT_CARE),
					name => alphabet.symbol(name).ok_or_else(|| unknown(name)),
				})
				.collect(),
		}
	}

	/// The sorted, distinct symbols.
	///
	/// # Errors
	///
	/// For [`Alphabet::Int`], which has no symbol set.
	pub fn get_alphabet_symbols(&self) -> Result<Cow<'_, [Symbol]>, AlphabetError> {
		match self {
			Alphabet::Int => Err(AlphabetError(
				"Nonsensical use of get_alphabet_symbols() on IntAlphabet.".to_owned(),
			)),
			Alphabet::Enum(alphabet) => Ok(Cow::Borrowed(alphabet.symbols())),
			Alphabet::OnTheFly(alphabet) => Ok(Cow::Owned(alphabet.get_alphabet_symbols())),
		}
	}

	/// The registered symbols not in `symbols`, in any exclusion order.
	///
	/// # Errors
	///
	/// For [`Alphabet::Int`], which has no symbol set.
	pub fn get_complement(&self, symbols: &[Symbol]) -> Result<Vec<Symbol>, AlphabetError> {
		match self {
			Self::Int => Err(AlphabetError(
				"Nonsensical use of get_complement() on IntAlphabet.".to_owned(),
			)),
			Self::Enum(alphabet) => Ok(alphabet.get_complement(symbols)),
			Self::OnTheFly(alphabet) => Ok(alphabet.get_complement(symbols)),
		}
	}

	/// The original name of `symbol`.
	///
	/// # Errors
	///
	/// When a finite alphabet does not contain `symbol`.
	pub fn reverse_translate_symbol(&self, symbol: Symbol) -> Result<String, AlphabetError> {
		match self {
			Self::Int => Ok(symbol.to_string()),
			Self::Enum(alphabet) => alphabet.reverse_translate_symbol(symbol),
			Self::OnTheFly(alphabet) => alphabet.reverse_translate_symbol(symbol),
		}
	}

	/// Clears a finite alphabet; the integer alphabet does not support clearing.
	///
	/// # Errors
	///
	/// Always for [`Alphabet::Int`].
	pub fn clear(&mut self) -> Result<(), AlphabetError> {
		match self {
			Self::Int => Err(AlphabetError("Unimplemented".to_owned())),
			Self::Enum(alphabet) => {
				alphabet.clear();
				Ok(())
			}
			Self::OnTheFly(alphabet) => {
				alphabet.clear();
				Ok(())
			}
		}
	}

	/// Whether there is no symbol; never for [`Alphabet::Int`].
	#[must_use]
	pub fn is_empty(&self) -> bool {
		match self {
			Alphabet::Int => false,
			Alphabet::Enum(alphabet) => alphabet.is_empty(),
			Alphabet::OnTheFly(alphabet) => alphabet.is_empty(),
		}
	}
}

impl fmt::Display for Alphabet {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Int => formatter.write_str("IntAlphabet"),
			Self::Enum(alphabet) => {
				formatter.write_str("{")?;
				for (index, symbol) in alphabet.symbols.iter().enumerate() {
					if index != 0 {
						formatter.write_str(", ")?;
					}
					write!(formatter, "{symbol}")?;
				}
				formatter.write_str("}")
			}
			Self::OnTheFly(alphabet) => {
				let mut mappings: Vec<_> = alphabet.names().collect();
				mappings.sort_unstable_by(
					|&(left_name, left_symbol), &(right_name, right_symbol)| {
						left_symbol
							.cmp(&right_symbol)
							.then_with(|| left_name.cmp(right_name))
					},
				);
				formatter.write_str("{")?;
				for (index, (name, symbol)) in mappings.into_iter().enumerate() {
					if index != 0 {
						formatter.write_str(", ")?;
					}
					write!(formatter, "{name}->{symbol}")?;
				}
				formatter.write_str("}")
			}
		}
	}
}

/// An alphabet shared by levels and transducers (libmata's `std::shared_ptr<Alphabet>`); its identity is
/// that of the allocation.
pub type SharedAlphabet = Arc<Mutex<Alphabet>>;

/// A new [`SharedAlphabet`].
#[must_use]
pub fn share(alphabet: Alphabet) -> SharedAlphabet {
	Arc::new(Mutex::new(alphabet))
}

fn lock(alphabet: &SharedAlphabet) -> MutexGuard<'_, Alphabet> {
	alphabet.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How [`AlphabetLevels`] assigns alphabets to levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlphabetMode {
	/// The single alphabet serves every level.
	Global,
	/// Each level has its own slot, indexed by level.
	MultiLevel,
}

/// The alphabets of the levels of a transducer (libmata's `AlphabetLevels`). Equal when the modes are and the
/// slots hold the same allocations.
#[derive(Clone, Debug)]
pub struct AlphabetLevels {
	slots: Vec<Option<SharedAlphabet>>,
	mode: AlphabetMode,
}

impl PartialEq for AlphabetLevels {
	fn eq(&self, other: &Self) -> bool {
		self.mode == other.mode
			&& self.slots.len() == other.slots.len()
			&& self.slots.iter().zip(&other.slots).all(|pair| match pair {
				(Some(lhs), Some(rhs)) => Arc::ptr_eq(lhs, rhs),
				(lhs, rhs) => lhs.is_none() && rhs.is_none(),
			})
	}
}

impl Eq for AlphabetLevels {}

impl AlphabetLevels {
	/// `alphabet` for every level.
	#[must_use]
	pub fn global(alphabet: SharedAlphabet) -> Self {
		AlphabetLevels {
			slots: vec![Some(alphabet)],
			mode: AlphabetMode::Global,
		}
	}

	/// The slots indexed by level; a slot may be empty, and slots may share an alphabet.
	#[must_use]
	pub fn multi_level(slots: Vec<Option<SharedAlphabet>>) -> Self {
		AlphabetLevels {
			slots,
			mode: AlphabetMode::MultiLevel,
		}
	}

	/// The mode.
	#[must_use]
	pub fn mode(&self) -> AlphabetMode {
		self.mode
	}

	/// The number of slots: 1 in [`AlphabetMode::Global`].
	#[must_use]
	pub fn num_slots(&self) -> usize {
		self.slots.len()
	}

	/// Switches to global mode, keeping only `level` when slots are present.
	///
	/// # Errors
	///
	/// When slots are present and `level` is out of range.
	pub fn set_global_mode(&mut self, level: Level) -> Result<(), AlphabetError> {
		if !self.slots.is_empty() {
			let kept = self
				.slots
				.get(level as usize)
				.ok_or_else(|| AlphabetError(format!("AlphabetLevels has no slot {level}.")))?
				.clone();
			self.slots = vec![kept];
		}
		self.mode = AlphabetMode::Global;
		Ok(())
	}

	/// Switches to global mode with `alphabet` for every level.
	pub fn set_global(&mut self, alphabet: SharedAlphabet) {
		self.slots = vec![Some(alphabet)];
		self.mode = AlphabetMode::Global;
	}

	/// Switches the existing slots to per-level interpretation.
	pub fn set_multi_level_mode(&mut self) {
		self.mode = AlphabetMode::MultiLevel;
	}

	/// Replaces the per-level slots.
	pub fn set_multi_level(&mut self, slots: Vec<Option<SharedAlphabet>>) {
		self.slots = slots;
		self.mode = AlphabetMode::MultiLevel;
	}

	/// The raw slots, ignoring the mode.
	#[must_use]
	pub fn slots(&self) -> &[Option<SharedAlphabet>] {
		&self.slots
	}

	/// The raw slot `index`, ignoring the mode (libmata's `AlphabetLevels::at`).
	///
	/// # Errors
	///
	/// When `index` is out of range.
	pub fn slot(&self, index: usize) -> Result<Option<&SharedAlphabet>, AlphabetError> {
		self.slots
			.get(index)
			.map(Option::as_ref)
			.ok_or_else(|| AlphabetError(format!("AlphabetLevels has no slot {index}.")))
	}

	/// The alphabet of `level` (libmata's `AlphabetLevels::for_level`): the single one in
	/// [`AlphabetMode::Global`], where `level` is ignored.
	///
	/// # Errors
	///
	/// When `level` is missing in [`AlphabetMode::MultiLevel`], out of range, or its slot is empty.
	pub fn for_level(&self, level: Option<Level>) -> Result<&SharedAlphabet, AlphabetError> {
		if self.mode == AlphabetMode::Global {
			return self.slots.first().and_then(Option::as_ref).ok_or_else(|| {
				AlphabetError("AlphabetLevels (Global) has no underlying alphabet.".to_owned())
			});
		}
		let Some(level) = level else {
			return Err(AlphabetError(
				"AlphabetLevels (MultiLevel) requires an explicit level.".to_owned(),
			));
		};
		match self.slots.get(level as usize) {
			None => Err(AlphabetError(format!(
				"AlphabetLevels has no alphabet for level {level} (out of range)."
			))),
			Some(None) => Err(AlphabetError(format!(
				"AlphabetLevels has no alphabet for level {level} (entry is null)."
			))),
			Some(Some(alphabet)) => Ok(alphabet),
		}
	}

	/// The symbol of `name` on `level`, binding a new name in an [`Alphabet::OnTheFly`].
	///
	/// # Errors
	///
	/// See [`AlphabetLevels::for_level`] and [`Alphabet::translate_symb`].
	pub fn translate_symb(
		&self,
		name: &str,
		level: Option<Level>,
	) -> Result<Symbol, AlphabetError> {
		lock(self.for_level(level)?).translate_symb(name)
	}

	/// The sorted, distinct symbols of the alphabet of `level`.
	///
	/// # Errors
	///
	/// See [`AlphabetLevels::for_level`] and [`Alphabet::get_alphabet_symbols`].
	pub fn get_alphabet_symbols(&self, level: Option<Level>) -> Result<Vec<Symbol>, AlphabetError> {
		Ok(lock(self.for_level(level)?)
			.get_alphabet_symbols()?
			.into_owned())
	}

	/// The original name of `symbol` on `level`.
	///
	/// # Errors
	///
	/// See [`AlphabetLevels::for_level`] and [`Alphabet::reverse_translate_symbol`].
	pub fn reverse_translate_symbol(
		&self,
		symbol: Symbol,
		level: Option<Level>,
	) -> Result<String, AlphabetError> {
		lock(self.for_level(level)?).reverse_translate_symbol(symbol)
	}

	/// The symbols of `level` not in `symbols`, in any exclusion order.
	///
	/// # Errors
	///
	/// See [`AlphabetLevels::for_level`] and [`Alphabet::get_complement`].
	pub fn get_complement(
		&self,
		symbols: &[Symbol],
		level: Option<Level>,
	) -> Result<Vec<Symbol>, AlphabetError> {
		lock(self.for_level(level)?).get_complement(symbols)
	}

	/// Whether the selected alphabet is empty. In multi-level mode, `None` checks every slot.
	///
	/// # Errors
	///
	/// See [`AlphabetLevels::for_level`].
	pub fn is_empty(&self, level: Option<Level>) -> Result<bool, AlphabetError> {
		if self.mode == AlphabetMode::MultiLevel && level.is_none() {
			return Ok(self.slots.iter().all(|slot| {
				slot.as_ref()
					.is_none_or(|alphabet| lock(alphabet).is_empty())
			}));
		}
		Ok(lock(self.for_level(level)?).is_empty())
	}

	/// Clears the selected alphabet. In multi-level mode, `None` clears every present slot.
	///
	/// # Errors
	///
	/// See [`AlphabetLevels::for_level`] and [`Alphabet::clear`].
	pub fn clear(&self, level: Option<Level>) -> Result<(), AlphabetError> {
		if self.mode == AlphabetMode::MultiLevel && level.is_none() {
			for alphabet in self.slots.iter().flatten() {
				lock(alphabet).clear()?;
			}
			return Ok(());
		}
		lock(self.for_level(level)?).clear()
	}
}

/// The alphabet [`resolve_alphabet`] chose.
#[derive(Debug)]
pub enum ResolvedAlphabet<'a> {
	/// The explicit alphabet.
	Explicit(&'a Alphabet),
	/// The alphabet of the level.
	Level(&'a SharedAlphabet),
	/// The symbols used on the transitions.
	Used(EnumAlphabet),
}

impl ResolvedAlphabet<'_> {
	/// The sorted, distinct symbols.
	///
	/// # Errors
	///
	/// For an [`Alphabet::Int`].
	pub fn get_alphabet_symbols(&self) -> Result<Vec<Symbol>, AlphabetError> {
		match self {
			ResolvedAlphabet::Explicit(alphabet) => {
				Ok(alphabet.get_alphabet_symbols()?.into_owned())
			}
			ResolvedAlphabet::Level(alphabet) => {
				Ok(lock(alphabet).get_alphabet_symbols()?.into_owned())
			}
			ResolvedAlphabet::Used(alphabet) => Ok(alphabet.symbols.clone()),
		}
	}
}

/// The alphabet to work with on `level` (libmata's `Nft::resolve_alphabet`): `alphabet` if given, else the one
/// `alphabets` (the transducer's own) assign to `level`, else the symbols used on the transitions of `nft`,
/// [`EPSILON`] and [`DONT_CARE`] included.
///
/// # Errors
///
/// When `alphabets` has no alphabet for `level` (see [`AlphabetLevels::for_level`]).
pub fn resolve_alphabet<'a>(
	nft: &Nft,
	alphabets: Option<&'a AlphabetLevels>,
	alphabet: Option<&'a Alphabet>,
	level: Option<Level>,
) -> Result<ResolvedAlphabet<'a>, AlphabetError> {
	if let Some(alphabet) = alphabet {
		return Ok(ResolvedAlphabet::Explicit(alphabet));
	}
	if let Some(alphabets) = alphabets {
		return Ok(ResolvedAlphabet::Level(alphabets.for_level(level)?));
	}
	Ok(ResolvedAlphabet::Used(EnumAlphabet {
		symbols: nft.get_symbols_to_work_with(),
		next: 0,
	}))
}

/// The symbols of the alphabet [`resolve_alphabet`] chooses (libmata's `get_symbols_to_work_with`).
///
/// # Errors
///
/// See [`resolve_alphabet`] and [`Alphabet::get_alphabet_symbols`].
pub fn get_symbols_to_work_with(
	nft: &Nft,
	alphabets: Option<&AlphabetLevels>,
	alphabet: Option<&Alphabet>,
	level: Option<Level>,
) -> Result<Vec<Symbol>, AlphabetError> {
	match resolve_alphabet(nft, alphabets, alphabet, level)? {
		ResolvedAlphabet::Used(alphabet) => Ok(alphabet.symbols),
		resolved => resolved.get_alphabet_symbols(),
	}
}

/// Binds the decimal name of every symbol used on the transitions of `nft` below [`DONT_CARE`] to that
/// symbol, keeping the names bound already, and moves the next value past it (libmata's
/// `Nft::fill_alphabet`).
///
/// # Panics
///
/// Never: decimal symbol names cannot be reserved names.
pub fn fill_alphabet(nft: &Nft, alphabet: &mut OnTheFlyAlphabet) {
	for symbol in nft.get_symbols_to_work_with() {
		if symbol >= DONT_CARE {
			break;
		}
		alphabet.update_next_symbol_value(symbol);
		// A decimal name is never reserved.
		alphabet
			.try_add_new_symbol(&symbol.to_string(), symbol)
			.expect("decimal names are not reserved");
	}
}

/// The alphabet filled from each of `nfts` in order (libmata's `create_alphabet`).
pub fn create_alphabet<'a>(nfts: impl IntoIterator<Item = &'a Nft>) -> OnTheFlyAlphabet {
	let mut alphabet = OnTheFlyAlphabet::default();
	for nft in nfts {
		fill_alphabet(nft, &mut alphabet);
	}
	alphabet
}

/// Adds the transition named `name` from `source` to `target` (libmata's `Nft::add_transition` with a symbol
/// name). `name` is translated on each level the transition spans by `alphabet` if given, else by the alphabet
/// `alphabets` (the transducer's own) assign to that level. When the levels agree, one transition spans them;
/// otherwise a path of fresh states reads each level's translation.
///
/// # Errors
///
/// When no alphabet translates `name` on some level. Alphabets translated on earlier levels keep the names
/// they bound; `nft` is unchanged.
///
/// # Panics
///
/// When `source` or `target` has no level, or `target` does not follow `source` in a round.
pub fn add_transition_named(
	nft: &mut Nft,
	alphabets: Option<&AlphabetLevels>,
	source: State,
	name: &str,
	target: State,
	mut alphabet: Option<&mut Alphabet>,
) -> Result<(), AlphabetError> {
	let source_level = nft.levels.get(source);
	let target_level = nft.levels.get(target);
	let end = if target_level == 0 {
		nft.levels.num_levels as Level
	} else {
		target_level
	};
	assert!(
		end > source_level,
		"add_transition_named: the target level does not follow the source level"
	);
	let length = (end - source_level) as usize;
	let mut translated = None::<Vec<Symbol>>;
	let mut first = None::<Symbol>;
	let mut level = source_level;
	for (seen, _) in (0..length).enumerate() {
		let symbol = if let Some(alphabet) = alphabet.as_deref_mut() {
			alphabet.translate_symb(name)?
		} else {
			let Some(alphabets) = alphabets else {
				return Err(AlphabetError(format!(
					"Nft::add_transition(): no alphabet available to translate symbol '{name}' for level {level}"
				)));
			};
			alphabets.translate_symb(name, Some(level))?
		};
		if let Some(symbols) = &mut translated {
			symbols.push(symbol);
		} else if let Some(first) = first {
			if first != symbol {
				let mut symbols = Vec::with_capacity(length);
				symbols.resize(seen, first);
				symbols.push(symbol);
				translated = Some(symbols);
			}
		} else {
			first = Some(symbol);
		}
		level = nft.levels.next_level_after(level);
	}
	let Some(level_symbols) = translated else {
		nft.aut
			.add_transition(source, first.expect("a transition spans a level"), target);
		return Ok(());
	};
	let (&last, inner) = level_symbols
		.split_last()
		.expect("a transition spans a level");
	let mut inner_source = source;
	let mut level = nft.levels.next_level_after(source_level);
	for &symbol in inner {
		let inner_target = nft.add_state_with_level(level);
		nft.aut.add_transition(inner_source, symbol, inner_target);
		inner_source = inner_target;
		level = nft.levels.next_level_after(level);
	}
	nft.aut.add_transition(inner_source, last, target);
	Ok(())
}

/// Adds the identity at `state` over each symbol [`get_symbols_to_work_with`] gives for the level of `state`
/// (libmata's `Nft::insert_identity` with an alphabet).
///
/// # Errors
///
/// See [`get_symbols_to_work_with`].
///
/// # Panics
///
/// When `state` has no level.
pub fn insert_identity_over(
	nft: &mut Nft,
	alphabets: Option<&AlphabetLevels>,
	state: State,
	alphabet: Option<&Alphabet>,
	jump_mode: JumpMode,
) -> Result<(), AlphabetError> {
	let level = nft.levels.get(state);
	let symbols = get_symbols_to_work_with(nft, alphabets, alphabet, Some(level))?;
	nft.insert_identity_symbols(state, &symbols, jump_mode);
	Ok(())
}

/// The alphabets of the composition of `lhs` and `rhs` (libmata's `compose_alphabets`), or `None` unless both
/// have alphabets: per level of the result, the slot of the operand level it comes from. A kept
/// synchronization level must have the same slot in both operands.
///
/// # Errors
///
/// When the request is invalid, an operand level has no slot, or kept synchronization slots differ.
pub fn compose_alphabets(
	(lhs, lhs_alphabets): (&Nft, Option<&AlphabetLevels>),
	(rhs, rhs_alphabets): (&Nft, Option<&AlphabetLevels>),
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
) -> Result<Option<AlphabetLevels>, NftAlphabetError> {
	validate_composition_request(
		"compose_alphabets",
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
	)?;
	let (Some(lhs_alphabets), Some(rhs_alphabets)) = (lhs_alphabets, rhs_alphabets) else {
		return Ok(None);
	};
	let slot = |alphabets: &AlphabetLevels, level: Level| {
		let index = match alphabets.mode {
			AlphabetMode::Global => 0,
			AlphabetMode::MultiLevel => level as usize,
		};
		alphabets.slot(index).map(Option::<&SharedAlphabet>::cloned)
	};
	let mut composed = Vec::with_capacity(lhs.levels.num_levels + rhs.levels.num_levels);
	let (mut lhs_level, mut rhs_level): (Level, Level) = (0, 0);
	for (&lhs_sync, &rhs_sync) in lhs_sync_levels.iter().zip(rhs_sync_levels) {
		for level in lhs_level..lhs_sync {
			composed.push(slot(lhs_alphabets, level)?);
		}
		for level in rhs_level..rhs_sync {
			composed.push(slot(rhs_alphabets, level)?);
		}
		if !project_out_sync_levels {
			let kept = slot(lhs_alphabets, lhs_sync)?;
			let same = match (&kept, slot(rhs_alphabets, rhs_sync)?) {
				(Some(lhs), Some(rhs)) => Arc::ptr_eq(lhs, &rhs),
				(lhs, rhs) => lhs.is_none() && rhs.is_none(),
			};
			if !same {
				return Err(InvalidComposition(format!(
					"compose_alphabets: lhs and rhs must share the same alphabet instance on their kept \
					 synchronization levels {lhs_sync} and {rhs_sync}."
				))
				.into());
			}
			composed.push(kept);
		}
		lhs_level = lhs_sync + 1;
		rhs_level = rhs_sync + 1;
	}
	for level in lhs_level..lhs.levels.num_levels as Level {
		composed.push(slot(lhs_alphabets, level)?);
	}
	for level in rhs_level..rhs.levels.num_levels as Level {
		composed.push(slot(rhs_alphabets, level)?);
	}
	Ok(Some(AlphabetLevels::multi_level(composed)))
}

/// libmata's `nft::is_included(smaller, bigger, nullptr, alphabet, jump_mode, {{"algorithm", ...}})`; see
/// [`is_included_over`].
///
/// # Errors
///
/// When the levels of an operand are invalid, or `alphabet` has no symbol set.
pub fn is_included_with_alphabet(
	smaller: &Nft,
	bigger: &Nft,
	alphabet: Option<&Alphabet>,
	algorithm: NftInclusionAlgorithm,
	jump_mode: JumpMode,
) -> Result<bool, NftAlphabetError> {
	let symbols = alphabet.map(Alphabet::get_alphabet_symbols).transpose()?;
	Ok(is_included_over(
		smaller,
		bigger,
		symbols.as_deref(),
		algorithm,
		jump_mode,
	)?)
}

/// libmata's `nft::are_equivalent(lhs, rhs, alphabet, jump_mode, {{"algorithm", ...}})`; see
/// [`are_equivalent_over`].
///
/// # Errors
///
/// When the levels of an operand are invalid, [`JumpMode::NoJump`] meets a jump to unwind, or `alphabet` has
/// no symbol set.
pub fn are_equivalent_with_alphabet(
	lhs: &Nft,
	rhs: &Nft,
	alphabet: Option<&Alphabet>,
	algorithm: NftInclusionAlgorithm,
	jump_mode: JumpMode,
) -> Result<bool, NftAlphabetError> {
	let symbols = alphabet.map(Alphabet::get_alphabet_symbols).transpose()?;
	Ok(are_equivalent_over(
		lhs,
		rhs,
		symbols.as_deref(),
		algorithm,
		jump_mode,
	)?)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// An NFT of `num_levels` levels from `(levels, initial, final, transitions)`.
	fn nft(
		num_levels: usize,
		levels: &[Level],
		initial: &[State],
		final_: &[State],
		transitions: &[(State, Symbol, State)],
	) -> Nft {
		let mut aut = Nft::with_states(levels.len(), num_levels);
		aut.levels.levels = levels.to_vec();
		for &state in initial {
			aut.aut.initial.insert(state);
		}
		for &state in final_ {
			aut.aut.final_.insert(state);
		}
		for &(source, symbol, target) in transitions {
			aut.aut.add_transition(source, symbol, target);
		}
		aut
	}

	fn transitions(nft: &Nft) -> Vec<(State, Symbol, State)> {
		nft.aut
			.delta
			.transitions()
			.map(|transition| (transition.source, transition.symbol, transition.target))
			.collect()
	}

	/// Levels 0 and 2 share an alphabet counting from 0, level 1 has its own counting from 5.
	fn three_levels() -> AlphabetLevels {
		let outer = share(Alphabet::OnTheFly(OnTheFlyAlphabet::new(0)));
		let middle = share(Alphabet::OnTheFly(OnTheFlyAlphabet::new(5)));
		AlphabetLevels::multi_level(vec![Some(outer.clone()), Some(middle), Some(outer)])
	}

	#[test]
	fn named_transition_unwinds_where_levels_disagree() {
		let alphabets = three_levels();
		let mut aut = nft(3, &[0, 1, 2], &[0], &[0], &[]);
		// a: 0 on levels 0 and 2, 5 on level 1, so a fresh path on levels 1 and 2.
		add_transition_named(&mut aut, Some(&alphabets), 0, "a", 0, None).unwrap();
		// From level 2, the transition spans level 2 only, which translates a as before.
		add_transition_named(&mut aut, Some(&alphabets), 2, "a", 0, None).unwrap();
		// EPSILON is reserved on every level, so the jump stays one transition.
		add_transition_named(&mut aut, Some(&alphabets), 0, EPSILON_NAME, 0, None).unwrap();
		add_transition_named(&mut aut, Some(&alphabets), 1, DONT_CARE_NAME, 0, None).unwrap();
		assert_eq!(aut.levels.levels, [0, 1, 2, 1, 2]);
		assert_eq!(
			transitions(&aut),
			[
				(0, 0, 3),
				(0, EPSILON, 0),
				(1, DONT_CARE, 0),
				(2, 0, 0),
				(3, 5, 4),
				(4, 0, 0)
			]
		);
		assert_eq!(alphabets.get_alphabet_symbols(Some(1)).unwrap(), [5]);
		assert_eq!(alphabets.get_alphabet_symbols(Some(2)).unwrap(), [0]);
	}

	#[test]
	fn words_use_existing_bindings_and_reserved_names_only() {
		let mut named = OnTheFlyAlphabet::new(4);
		assert_eq!(named.translate_symb("a").unwrap(), 4);
		let named = Alphabet::OnTheFly(named);
		let run = encode_word(&named, &["<eps>", "a", "<dntcr>", "a"]).unwrap();
		assert_eq!(run.word, [EPSILON, 4, DONT_CARE, 4]);
		assert_eq!(run.path, []);
		assert_eq!(
			named.translate_word(&["b"]).unwrap_err().0,
			"Unknown symbol 'b'"
		);
		assert_eq!(Alphabet::Int.translate_word(&["05", "0"]).unwrap(), [5, 0]);
		assert!(Alphabet::Int.translate_word(&["+5"]).is_err());
		let finite = Alphabet::Enum(EnumAlphabet::new([2]));
		assert_eq!(finite.translate_word(&["02"]).unwrap(), [2]);
		assert_eq!(
			finite.translate_word(&["3"]).unwrap_err().0,
			"Unknown symbol '3'"
		);
	}

	#[test]
	fn mutations_preserve_alias_order_counters_and_level_modes() {
		assert!(is_reserved_symbol_name(EPSILON_NAME));
		assert!(!is_reserved_symbol_name("a"));
		assert_eq!(quote_symbol_name(""), "\"\"");
		assert_eq!(quote_symbol_name("a b"), "\"a b\"");
		assert_eq!(quote_symbol_name("a\u{000b}b"), "\"a\u{000b}b\"");
		assert_eq!(quote_symbol_name("a\"b"), "\"a\\\"b\"");
		assert_eq!(quote_symbol_name("plain"), "plain");

		let mut finite = EnumAlphabet::new([4, 2, 4]);
		assert_eq!(finite.next_value(), 0);
		finite.add_new_symbol(7);
		assert_eq!(finite.next_value(), 8);
		assert_eq!(finite.get_complement(&[2, 7]), [4]);
		assert_eq!(EnumAlphabet::new([2]).get_complement(&[2, 0, 1]), []);
		assert_eq!(finite.reverse_translate_symbol(4).unwrap(), "4");
		assert!(finite.erase(7));
		assert_eq!(finite.next_value(), 7);
		finite.clear();
		assert!(finite.is_empty());
		assert_eq!(finite.next_value(), 0);
		finite.update_next_symbol_value(7);
		assert!(!finite.erase(7));
		assert_eq!(finite.next_value(), 7);

		let mut named = OnTheFlyAlphabet::new(3);
		named.add_new_symbol("first").unwrap();
		named.add_new_symbol_with_value("alias", 3).unwrap();
		named.add_new_symbol_with_value("last", 5).unwrap();
		assert_eq!(named.reverse_translate_symbol(3).unwrap(), "first");
		assert_eq!(named.get_complement(&[3]), [5]);
		assert!(named.erase_symbol(3));
		assert_eq!(named.reverse_translate_symbol(3).unwrap(), "alias");
		assert_eq!(named.next_value(), 6);
		assert!(named.erase_symbol(3));
		assert!(named.erase_symbol(5));
		assert_eq!(named.next_value(), 5);
		assert_eq!(Alphabet::OnTheFly(named.clone()).to_string(), "{}");
		named.clear();
		assert!(named.is_empty());

		let shared = share(Alphabet::OnTheFly(OnTheFlyAlphabet::new(0)));
		shared.lock().unwrap().translate_symb("zero").unwrap();
		let other = share(Alphabet::Enum(EnumAlphabet::new([2])));
		let mut levels = AlphabetLevels::multi_level(vec![Some(shared.clone()), None, Some(other)]);
		assert!(!levels.is_empty(None).unwrap());
		assert_eq!(levels.reverse_translate_symbol(0, Some(0)).unwrap(), "zero");
		assert_eq!(levels.get_complement(&[], Some(2)).unwrap(), [2]);
		levels.set_global_mode(2).unwrap();
		assert_eq!(levels.num_slots(), 1);
		levels.clear(None).unwrap();
		assert!(levels.is_empty(None).unwrap());
		levels.set_multi_level_mode();
		assert!(levels.for_level(Some(1)).is_err());
		let empty_global = AlphabetLevels::multi_level(Vec::new());
		let mut empty_global = empty_global;
		empty_global.set_global_mode(0).unwrap();
		assert!(empty_global.for_level(None).is_err());
	}

	#[test]
	fn fill_alphabet_indexes_reverse_names() {
		let mut source = Nft::with_states(2, 2);
		source.aut.add_transition(0, 7, 1);
		let mut alphabet = create_alphabet([&source]);
		assert_eq!(alphabet.reverse_translate_symbol(7).unwrap(), "7");
		assert!(alphabet.erase_symbol(7));
		assert!(alphabet.reverse_translate_symbol(7).is_err());
	}

	#[test]
	fn named_transition_over_an_explicit_alphabet_keeps_its_jump() {
		let alphabets = three_levels();
		let mut explicit = Alphabet::OnTheFly(OnTheFlyAlphabet::new(7));
		let mut aut = nft(3, &[0, 1, 2], &[0], &[0], &[]);
		add_transition_named(&mut aut, Some(&alphabets), 0, "b", 0, Some(&mut explicit)).unwrap();
		assert_eq!(transitions(&aut), [(0, 7, 0)]);
		// The level alphabets are not consulted.
		assert_eq!(alphabets.get_alphabet_symbols(Some(0)).unwrap(), []);

		let mut numbers = Alphabet::Enum(EnumAlphabet::new([3]));
		add_transition_named(&mut aut, None, 1, "3", 0, Some(&mut numbers)).unwrap();
		assert!(add_transition_named(&mut aut, None, 1, "4", 0, Some(&mut numbers)).is_err());
		assert!(
			add_transition_named(&mut aut, None, 1, "+3", 0, Some(&mut Alphabet::Int)).is_err()
		);
		assert_eq!(transitions(&aut), [(0, 7, 0), (1, 3, 0)]);
	}

	#[test]
	fn named_transition_without_alphabet_fails_unchanged() {
		let mut aut = nft(2, &[0, 1], &[0], &[1], &[]);
		let error = add_transition_named(&mut aut, None, 0, "a", 1, None).unwrap_err();
		assert_eq!(
			error.0,
			"Nft::add_transition(): no alphabet available to translate symbol 'a' for level 0"
		);
		// A missing level-1 slot fails after level 0 bound the name.
		let level0 = share(Alphabet::OnTheFly(OnTheFlyAlphabet::new(0)));
		let alphabets = AlphabetLevels::multi_level(vec![Some(level0), None]);
		assert!(add_transition_named(&mut aut, Some(&alphabets), 0, "a", 0, None).is_err());
		assert_eq!(alphabets.get_alphabet_symbols(Some(0)).unwrap(), [0]);
		assert_eq!(transitions(&aut), []);
		assert_eq!(aut.num_states(), 2);
	}

	#[test]
	fn symbols_to_work_with_resolve_per_level() {
		// Used symbols 2, DONT_CARE and EPSILON; the level alphabets also hold unused symbols.
		let aut = nft(
			2,
			&[0, 1],
			&[0],
			&[0],
			&[(0, 2, 1), (1, DONT_CARE, 0), (1, EPSILON, 0)],
		);
		assert_eq!(
			get_symbols_to_work_with(&aut, None, None, None).unwrap(),
			[2, DONT_CARE, EPSILON]
		);
		let alphabets = AlphabetLevels::multi_level(vec![
			Some(share(Alphabet::Enum(EnumAlphabet::new([9, 2, 4])))),
			Some(share(Alphabet::Enum(EnumAlphabet::new([1])))),
		]);
		assert_eq!(
			get_symbols_to_work_with(&aut, Some(&alphabets), None, Some(0)).unwrap(),
			[2, 4, 9]
		);
		assert_eq!(
			get_symbols_to_work_with(&aut, Some(&alphabets), None, Some(1)).unwrap(),
			[1]
		);
		assert!(get_symbols_to_work_with(&aut, Some(&alphabets), None, None).is_err());
		assert!(get_symbols_to_work_with(&aut, Some(&alphabets), None, Some(2)).is_err());
		let explicit = Alphabet::Enum(EnumAlphabet::new([6]));
		assert_eq!(
			get_symbols_to_work_with(&aut, Some(&alphabets), Some(&explicit), Some(1)).unwrap(),
			[6]
		);
		let global = AlphabetLevels::global(share(Alphabet::Enum(EnumAlphabet::new([3]))));
		assert_eq!(
			get_symbols_to_work_with(&aut, Some(&global), None, None).unwrap(),
			[3]
		);
		assert!(get_symbols_to_work_with(&aut, None, Some(&Alphabet::Int), None).is_err());

		let mut identity = nft(2, &[0, 1], &[], &[], &[]);
		insert_identity_over(
			&mut identity,
			Some(&alphabets),
			1,
			None,
			JumpMode::RepeatSymbol,
		)
		.unwrap();
		assert_eq!(transitions(&identity), [(1, 1, 2), (2, 1, 1)]);
	}

	#[test]
	fn create_alphabet_names_used_letters() {
		let lhs = nft(
			2,
			&[0, 1],
			&[0],
			&[0],
			&[(0, 3, 1), (1, 7, 0), (1, DONT_CARE, 0)],
		);
		let rhs = nft(2, &[0, 1], &[0], &[0], &[(0, 1, 1), (1, EPSILON, 0)]);
		let alphabet = create_alphabet([&lhs, &rhs]);
		assert_eq!(alphabet.get_alphabet_symbols(), [1, 3, 7]);
		assert_eq!(alphabet.next_value(), 8);
		assert_eq!(alphabet.symbol("7"), Some(7));

		let mut named = OnTheFlyAlphabet::new(0);
		named.translate_symb("3").unwrap();
		named.translate_symb("x").unwrap();
		fill_alphabet(&lhs, &mut named);
		// "3" keeps 0; 3 and 7 get their names; the next value passes 7.
		assert_eq!(named.symbol("3"), Some(0));
		assert_eq!(named.symbol("x"), Some(1));
		assert_eq!(named.symbol("7"), Some(7));
		assert_eq!(named.get_alphabet_symbols(), [0, 1, 7]);
		assert_eq!(named.translate_symb("y").unwrap(), 8);
		assert!(named.try_add_new_symbol(EPSILON_NAME, 4).is_err());
	}

	#[test]
	fn compose_alphabets_keeps_shared_sync_slots() {
		let aut = nft(2, &[0, 1], &[0], &[0], &[]);
		let (a, b, c) = (
			share(Alphabet::Int),
			share(Alphabet::Int),
			share(Alphabet::Int),
		);
		let lhs = AlphabetLevels::multi_level(vec![Some(a.clone()), Some(b.clone())]);
		let rhs = AlphabetLevels::multi_level(vec![Some(b.clone()), Some(c.clone())]);
		let kept = compose_alphabets((&aut, Some(&lhs)), (&aut, Some(&rhs)), &[1], &[0], false)
			.unwrap()
			.unwrap();
		assert_eq!(
			kept,
			AlphabetLevels::multi_level(vec![Some(a.clone()), Some(b), Some(c.clone())])
		);
		let projected = compose_alphabets((&aut, Some(&lhs)), (&aut, Some(&rhs)), &[1], &[0], true)
			.unwrap()
			.unwrap();
		assert_eq!(
			projected,
			AlphabetLevels::multi_level(vec![Some(a.clone()), Some(c)])
		);
		let global = AlphabetLevels::global(a.clone());
		assert!(matches!(
			compose_alphabets((&aut, Some(&lhs)), (&aut, Some(&global)), &[0], &[0], false),
			Ok(Some(_))
		));
		assert!(matches!(
			compose_alphabets((&aut, Some(&lhs)), (&aut, Some(&global)), &[1], &[0], false),
			Err(NftAlphabetError::Composition(_))
		));
		assert_eq!(
			compose_alphabets((&aut, None), (&aut, Some(&global)), &[1], &[0], false),
			Ok(None)
		);
		assert!(matches!(
			compose_alphabets((&aut, None), (&aut, None), &[2], &[0], false),
			Err(NftAlphabetError::Composition(_))
		));
	}

	#[test]
	fn unused_alphabet_symbols_widen_dont_care() {
		// (DONT_CARE, 0) against (0, 0): equal over the used letter, not over {0, 9}.
		let smaller = nft(2, &[0, 1], &[0], &[0], &[(0, DONT_CARE, 1), (1, 0, 0)]);
		let bigger = nft(2, &[0, 1], &[0], &[0], &[(0, 0, 1), (1, 0, 0)]);
		let wide = Alphabet::Enum(EnumAlphabet::new([0, 9]));
		for algorithm in [
			NftInclusionAlgorithm::Antichains,
			NftInclusionAlgorithm::Naive,
		] {
			let included = |alphabet| {
				is_included_with_alphabet(
					&smaller,
					&bigger,
					alphabet,
					algorithm,
					JumpMode::RepeatSymbol,
				)
				.unwrap()
			};
			assert!(included(None), "{algorithm:?}");
			assert!(!included(Some(&wide)), "{algorithm:?}");
			let equivalent = |alphabet| {
				are_equivalent_with_alphabet(
					&smaller,
					&bigger,
					alphabet,
					algorithm,
					JumpMode::RepeatSymbol,
				)
				.unwrap()
			};
			assert!(equivalent(None), "{algorithm:?}");
			assert!(!equivalent(Some(&wide)), "{algorithm:?}");
		}
		assert!(
			is_included_with_alphabet(
				&smaller,
				&bigger,
				Some(&Alphabet::Int),
				NftInclusionAlgorithm::Naive,
				JumpMode::RepeatSymbol
			)
			.is_err()
		);
	}

	#[test]
	fn naive_ignores_words_outside_the_alphabet() {
		// The smaller also reads (5, 0), outside the alphabet {0}.
		let smaller = nft(2, &[0, 1], &[0], &[0], &[(0, 0, 1), (0, 5, 1), (1, 0, 0)]);
		let bigger = nft(2, &[0, 1], &[0], &[0], &[(0, 0, 1), (1, 0, 0)]);
		let narrow = Alphabet::Enum(EnumAlphabet::new([0]));
		let mode = JumpMode::RepeatSymbol;
		assert!(
			is_included_with_alphabet(
				&smaller,
				&bigger,
				Some(&narrow),
				NftInclusionAlgorithm::Naive,
				mode
			)
			.unwrap()
		);
		assert!(
			!is_included_with_alphabet(
				&smaller,
				&bigger,
				Some(&narrow),
				NftInclusionAlgorithm::Antichains,
				mode
			)
			.unwrap()
		);
		assert!(
			are_equivalent_with_alphabet(
				&smaller,
				&bigger,
				Some(&narrow),
				NftInclusionAlgorithm::Naive,
				mode
			)
			.unwrap()
		);
		assert!(
			!are_equivalent_with_alphabet(
				&smaller,
				&bigger,
				Some(&narrow),
				NftInclusionAlgorithm::Antichains,
				mode
			)
			.unwrap()
		);
		assert!(
			!is_included_with_alphabet(&smaller, &bigger, None, NftInclusionAlgorithm::Naive, mode)
				.unwrap()
		);
	}
}
