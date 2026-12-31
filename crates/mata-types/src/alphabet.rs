//! Alphabets, the sets of symbols with their names.
//!
//! An [`Alphabet`] is a plain value that automata do not keep. Code that only needs names takes one of the two
//! object-safe traits instead. A reader translates names through [`NameToSymbol`] and a printer through
//! [`SymbolToName`]. Besides alphabets, they also cover [`Numbers`] and types of other crates. The levels of a
//! transducer can have different alphabets, so its names go through [`LevelNameToSymbol`] and [`LevelSymbolToName`].
//!
//! The symbols of a word can be code points or bytes. [`encode_utf8`] and [`decode_utf8`] lead from one to the other.

use std::borrow::Cow;
use std::collections::{BTreeMap, btree_map};
use std::fmt;
use std::iter::Map;

use rustc_hash::FxHashMap;

pub use crate::ids::{DONT_CARE_NAME, EPSILON_NAME};
use crate::{Level, Symbol, Word};

/// Error from adding a symbol or name to an [`Alphabet`], or from translating one.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AlphabetError {
    /// [`EPSILON`](Symbol::EPSILON), which is never a member.
    #[error("epsilon is not a member of any alphabet")]
    Epsilon,
    /// The name `<dntcr>`, which stands for [`DONT_CARE`](Symbol::DONT_CARE) only.
    #[error("the name <dntcr> is reserved")]
    ReservedName,
    /// A name that consists only of decimal digits, which can be taken for the number of a symbol. The docs of
    /// [`Alphabet`] say where it is allowed.
    #[error("the name {name} is only digits")]
    NumericName {
        /// The rejected name.
        name: String,
    },
    /// No symbol below [`DONT_CARE`](Symbol::DONT_CARE) is left for a new name.
    #[error("the alphabet has no symbol left")]
    Full,
    /// A name that is not a symbol number, where [`Numbers`] are read.
    #[error("Cannot translate string '{name}' to symbol.")]
    NotANumber {
        /// The rejected name.
        name: String,
    },
    /// A level of a transducer without an alphabet, where each level has its own.
    #[error("there is no alphabet for level {level}")]
    MissingLevel {
        /// The level.
        level: Level,
    },
    /// A name that is neither a printable ASCII character nor a number in angle brackets, where the names of [`Ascii`]
    /// are read.
    #[error("the name {name} is no printable ASCII character and no number in angle brackets")]
    NotAscii {
        /// The rejected name.
        name: String,
    },
    /// An error of an implementation of [`NameToSymbol`] or [`SymbolToName`] in another crate.
    #[error("{message}")]
    Other {
        /// What failed.
        message: String,
    },
}

/// Gives the symbols that the names in a text stand for.
///
/// The names `<eps>` and `<dntcr>` stand for [`EPSILON`](Symbol::EPSILON) and [`DONT_CARE`](Symbol::DONT_CARE) in the
/// `.mata` format. `read_symbol` of `mata-syntax` translates them itself.
pub trait NameToSymbol {
    /// The symbol that `name` stands for. The same name gets the same symbol in every call.
    ///
    /// # Errors
    ///
    /// An [`AlphabetError`] if there is no such symbol.
    fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError>;
}

/// Gives the names under which symbols are printed.
///
/// `symbol_text` of `mata-syntax` names [`EPSILON`](Symbol::EPSILON) and [`DONT_CARE`](Symbol::DONT_CARE) itself.
pub trait SymbolToName {
    /// The name of `symbol`.
    ///
    /// # Errors
    ///
    /// An [`AlphabetError`] if `symbol` cannot be printed.
    fn name_of(&self, symbol: Symbol) -> Result<Cow<'_, str>, AlphabetError>;
}

/// Gives the symbols that names stand for on the levels of a transducer.
///
/// Every [`NameToSymbol`] is one alphabet for all levels. A slice of them has an alphabet for each level.
///
/// ```
/// use mata_types::alphabet::LevelNameToSymbol;
/// use mata_types::{Alphabet, AlphabetError, Level, Symbol};
///
/// let mut alphabets = [Alphabet::from_names(["a", "b"])?, Alphabet::from_names(["b"])?];
/// let [zero, one, two] = [0, 1, 2].map(Level::new);
/// assert_eq!(alphabets[..].symbol_on_level("b", zero)?, Symbol::new(1));
/// assert_eq!(alphabets[..].symbol_on_level("b", one)?, Symbol::new(0));
/// assert_eq!(alphabets[0].symbol_on_level("b", two)?, Symbol::new(1));
///
/// let error = alphabets[..].symbol_on_level("b", two).unwrap_err();
/// assert_eq!(error, AlphabetError::MissingLevel { level: two });
/// # Ok::<(), AlphabetError>(())
/// ```
pub trait LevelNameToSymbol {
    /// The symbol that `name` stands for on `level`. The same name gets the same symbol in every call with this level.
    ///
    /// # Errors
    ///
    /// An [`AlphabetError`] if there is no such symbol.
    fn symbol_on_level(&mut self, name: &str, level: Level) -> Result<Symbol, AlphabetError>;

    /// Whether every name stands for the same symbol on all levels, so that it is enough to ask for one of them.
    fn is_same_on_levels(&self) -> bool {
        false
    }
}

/// The same alphabet for all levels.
impl<A: NameToSymbol + ?Sized> LevelNameToSymbol for A {
    #[inline]
    fn symbol_on_level(&mut self, name: &str, _level: Level) -> Result<Symbol, AlphabetError> {
        self.symbol_of(name)
    }

    fn is_same_on_levels(&self) -> bool {
        true
    }
}

/// The alphabets of the levels 0, 1, 2 and so on.
impl<A: NameToSymbol> LevelNameToSymbol for [A] {
    /// Fails with [`MissingLevel`](AlphabetError::MissingLevel) if there is no alphabet for `level`.
    fn symbol_on_level(&mut self, name: &str, level: Level) -> Result<Symbol, AlphabetError> {
        self.get_mut(level.index())
            .ok_or(AlphabetError::MissingLevel { level })?
            .symbol_of(name)
    }
}

/// Gives the names under which the symbols on the levels of a transducer are printed.
///
/// Every [`SymbolToName`] is one alphabet for all levels. A slice of them has an alphabet for each level.
pub trait LevelSymbolToName {
    /// The name of `symbol` on `level`.
    ///
    /// # Errors
    ///
    /// An [`AlphabetError`] if `symbol` cannot be printed.
    fn name_on_level(&self, symbol: Symbol, level: Level) -> Result<Cow<'_, str>, AlphabetError>;
}

/// The same alphabet for all levels.
impl<A: SymbolToName + ?Sized> LevelSymbolToName for A {
    #[inline]
    fn name_on_level(&self, symbol: Symbol, _level: Level) -> Result<Cow<'_, str>, AlphabetError> {
        self.name_of(symbol)
    }
}

/// The alphabets of the levels 0, 1, 2 and so on.
impl<A: SymbolToName> LevelSymbolToName for [A] {
    /// Fails with [`MissingLevel`](AlphabetError::MissingLevel) if there is no alphabet for `level`.
    fn name_on_level(&self, symbol: Symbol, level: Level) -> Result<Cow<'_, str>, AlphabetError> {
        self.get(level.index())
            .ok_or(AlphabetError::MissingLevel { level })?
            .name_of(symbol)
    }
}

/// The names of symbols where every symbol is named by its number.
///
/// ```
/// use mata_types::Symbol;
/// use mata_types::alphabet::{NameToSymbol, Numbers};
///
/// assert_eq!(Numbers.symbol_of("42"), Ok(Symbol::new(42)));
/// assert!(Numbers.symbol_of("a").is_err());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Numbers;

impl NameToSymbol for Numbers {
    /// Fails with [`NotANumber`](AlphabetError::NotANumber) unless `name` is a decimal number that fits a symbol.
    fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
        parse_digits(name)
            .map(Symbol::new)
            .ok_or_else(|| AlphabetError::NotANumber {
                name: name.to_owned(),
            })
    }
}

impl SymbolToName for Numbers {
    /// Never fails.
    fn name_of(&self, symbol: Symbol) -> Result<Cow<'_, str>, AlphabetError> {
        Ok(symbol.value().to_string().into())
    }
}

/// The names of symbols that are codes of characters. A printable ASCII character other than the space names its
/// symbol, and `<10>` is the name of the symbol 10.
///
/// A letter in a text that is read with these names is the same symbol as in a regular expression.
///
/// ```
/// use mata_types::Symbol;
/// use mata_types::alphabet::{Ascii, NameToSymbol, SymbolToName};
///
/// for (letter, name) in [(b'a', "a"), (b' ', "<32>")] {
///     let symbol = Symbol::from(letter);
///     assert_eq!(Ascii.name_of(symbol)?, name);
///     assert_eq!(Ascii.symbol_of(name)?, symbol);
/// }
///
/// assert_eq!(Ascii.name_of(Symbol::DONT_CARE)?, "<4294967294>");
/// # Ok::<(), mata_types::AlphabetError>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ascii;

impl NameToSymbol for Ascii {
    /// Fails with [`NotAscii`](AlphabetError::NotAscii) for all other names.
    fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
        if let &[byte] = name.as_bytes()
            && byte.is_ascii_graphic()
        {
            return Ok(byte.into());
        }

        name.strip_prefix('<')
            .and_then(|name| name.strip_suffix('>'))
            .and_then(unnamed_symbol)
            .ok_or_else(|| AlphabetError::NotAscii {
                name: name.to_owned(),
            })
    }
}

impl SymbolToName for Ascii {
    /// Never fails.
    fn name_of(&self, symbol: Symbol) -> Result<Cow<'_, str>, AlphabetError> {
        let name = u8::try_from(symbol)
            .ok()
            .filter(u8::is_ascii_graphic)
            .map_or_else(
                || format!("<{}>", symbol.value()),
                |byte| char::from(byte).to_string(),
            );

        Ok(name.into())
    }
}

/// A finite set of symbols, each with an optional name.
///
/// [`EPSILON`](Symbol::EPSILON) is never a member. The name `<eps>` stands for it, and `<dntcr>` is reserved.
/// [`insert_name`](Alphabet::insert_name) rejects names that consist only of decimal digits. Printing would write such
/// a name as the number of a symbol, so a round trip through the `.mata` format would resolve it to that symbol.
/// [`insert_named`](Alphabet::insert_named) binds them.
///
/// ```
/// use mata_types::{Alphabet, AlphabetError, Symbol};
///
/// let mut sigma = Alphabet::from_names(["a", "b"])?;
/// assert_eq!(sigma.symbol("b"), Some(Symbol::new(1)));
/// let c = sigma.insert_name("c")?;
/// assert_eq!(sigma.name(c), Some("c"));
/// assert_eq!(sigma.len(), 3);
/// # Ok::<(), AlphabetError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alphabet {
    /// Every symbol, with its name if it has one.
    symbols: BTreeMap<Symbol, Option<String>>,
    /// The symbol of every name.
    by_name: FxHashMap<String, Symbol>,
}

impl Alphabet {
    /// An empty alphabet.
    #[must_use]
    pub fn new() -> Alphabet {
        Alphabet::default()
    }

    /// An alphabet of unnamed symbols.
    ///
    /// # Errors
    ///
    /// [`Epsilon`](AlphabetError::Epsilon) if a symbol is [`EPSILON`](Symbol::EPSILON).
    pub fn from_symbols(
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<Alphabet, AlphabetError> {
        let mut alphabet = Alphabet::new();
        for symbol in symbols {
            alphabet.insert(symbol)?;
        }

        Ok(alphabet)
    }

    /// An alphabet where the `i`-th distinct name gets symbol `i`. `<eps>` stands for [`EPSILON`](Symbol::EPSILON) and
    /// is skipped, so it takes no number.
    ///
    /// # Errors
    ///
    /// [`ReservedName`](AlphabetError::ReservedName) if a name is `<dntcr>`, and
    /// [`NumericName`](AlphabetError::NumericName) if a name consists only of decimal digits.
    pub fn from_names<I>(names: I) -> Result<Alphabet, AlphabetError>
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let mut alphabet = Alphabet::new();
        for name in names {
            alphabet.insert_name(name)?;
        }

        Ok(alphabet)
    }

    /// The number of symbols.
    #[must_use]
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// Whether there are no symbols.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// Whether `symbol` is in the alphabet.
    #[must_use]
    pub fn contains(&self, symbol: impl Into<Symbol>) -> bool {
        self.symbols.contains_key(&symbol.into())
    }

    /// Adds an unnamed symbol. Returns `false` if it was already present. [`DONT_CARE`](Symbol::DONT_CARE) is an
    /// ordinary symbol in an NFA but any symbol in a transducer.
    ///
    /// # Errors
    ///
    /// [`Epsilon`](AlphabetError::Epsilon) if `symbol` is [`EPSILON`](Symbol::EPSILON), and
    /// [`NumericName`](AlphabetError::NumericName) if `symbol` is new and its number is the name of another symbol.
    pub fn insert(&mut self, symbol: impl Into<Symbol>) -> Result<bool, AlphabetError> {
        self.insert_symbol(symbol.into())
    }

    fn insert_symbol(&mut self, symbol: Symbol) -> Result<bool, AlphabetError> {
        if symbol.is_epsilon() {
            return Err(AlphabetError::Epsilon);
        }

        if self.contains(symbol) {
            return Ok(false);
        }

        let number = symbol.value().to_string();
        if self.by_name.contains_key(&number) {
            return Err(AlphabetError::NumericName { name: number });
        }

        self.symbols.insert(symbol, None);

        Ok(true)
    }

    /// The symbol named `name`, adding a new symbol (one above the largest) if the name is new. `<eps>` gives
    /// [`EPSILON`](Symbol::EPSILON) and adds nothing.
    ///
    /// # Errors
    ///
    /// [`ReservedName`](AlphabetError::ReservedName) if `name` is `<dntcr>`,
    /// [`NumericName`](AlphabetError::NumericName) if `name` is new and consists only of decimal digits, and
    /// [`Full`](AlphabetError::Full) if the name is new and no symbol below [`DONT_CARE`](Symbol::DONT_CARE) is left.
    pub fn insert_name(&mut self, name: impl AsRef<str>) -> Result<Symbol, AlphabetError> {
        self.find_or_add(name.as_ref())
    }

    fn find_or_add(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
        if name == DONT_CARE_NAME {
            return Err(AlphabetError::ReservedName);
        }

        if let Some(symbol) = self.symbol(name) {
            return Ok(symbol);
        }

        if is_numeric(name) {
            return Err(AlphabetError::NumericName {
                name: name.to_owned(),
            });
        }

        self.add_name(name)
    }

    /// Binds `name` to exactly `symbol`. Nothing changes if the name or the symbol is already in the alphabet.
    ///
    /// Unlike [`insert_name`](Alphabet::insert_name), the symbol is given instead of the next free one, and a
    /// name that consists only of decimal digits is accepted. An alphabet of bytes can so name the byte symbols
    /// of the digits `"0"` to `"9"`. Such a name is safe, because a reader resolves a token to a name before it
    /// reads it as a number, as long as no unnamed symbol has that number.
    ///
    /// # Errors
    ///
    /// [`Epsilon`](AlphabetError::Epsilon) if `symbol` is [`EPSILON`](Symbol::EPSILON) or `name` is `<eps>`,
    /// [`ReservedName`](AlphabetError::ReservedName) if `name` is `<dntcr>`,
    /// [`NumericName`](AlphabetError::NumericName) if `name` is the number of an unnamed symbol other than `symbol`,
    /// and [`Full`](AlphabetError::Full) if `symbol` is [`DONT_CARE`](Symbol::DONT_CARE).
    pub fn insert_named(
        &mut self,
        name: impl AsRef<str>,
        symbol: impl Into<Symbol>,
    ) -> Result<(), AlphabetError> {
        self.name_symbol(name.as_ref(), symbol.into())
    }

    fn name_symbol(&mut self, name: &str, symbol: Symbol) -> Result<(), AlphabetError> {
        if symbol.is_epsilon() || name == EPSILON_NAME {
            return Err(AlphabetError::Epsilon);
        }

        if name == DONT_CARE_NAME {
            return Err(AlphabetError::ReservedName);
        }

        if symbol == Symbol::DONT_CARE {
            return Err(AlphabetError::Full);
        }

        if self.by_name.contains_key(name) || self.contains(symbol) {
            return Ok(());
        }

        if self.is_name_of_unnamed(name) {
            return Err(AlphabetError::NumericName {
                name: name.to_owned(),
            });
        }

        self.bind(name.to_owned(), symbol);

        Ok(())
    }

    /// The symbol named `name`, or `None` if the alphabet does not have the name. `<eps>` gives
    /// [`EPSILON`](Symbol::EPSILON).
    #[must_use]
    pub fn symbol(&self, name: impl AsRef<str>) -> Option<Symbol> {
        match name.as_ref() {
            EPSILON_NAME => Some(Symbol::EPSILON),
            name => self.by_name.get(name).copied(),
        }
    }

    /// The name of `symbol`, if it has one.
    #[must_use]
    pub fn name(&self, symbol: impl Into<Symbol>) -> Option<&str> {
        self.symbols.get(&symbol.into())?.as_deref()
    }

    /// The symbols in ascending order.
    pub fn symbols(&self) -> impl DoubleEndedIterator<Item = Symbol> + ExactSizeIterator + Clone {
        self.symbols.keys().copied()
    }

    /// `(symbol, name)` pairs in ascending order of symbols.
    pub fn iter(&self) -> <&Alphabet as IntoIterator>::IntoIter {
        self.into_iter()
    }

    /// Translates names into a word. `None` if a name is not in the alphabet.
    ///
    /// ```
    /// use mata_types::{Alphabet, AlphabetError};
    ///
    /// let sigma = Alphabet::from_names(["a", "b"])?;
    /// let word = sigma.encode(["b", "a", "b"]).unwrap();
    /// assert_eq!(sigma.display_word(&word).to_string(), "b a b");
    /// assert_eq!(sigma.encode(["c"]), None);
    /// # Ok::<(), AlphabetError>(())
    /// ```
    #[must_use]
    pub fn encode(&self, names: impl IntoIterator<Item: AsRef<str>>) -> Option<Word> {
        names.into_iter().map(|name| self.symbol(name)).collect()
    }

    /// Displays `word` with names where the alphabet has them and numbers otherwise, separated by spaces.
    /// The empty word displays as the Greek letter epsilon, U+03B5.
    pub fn display_word<'a>(&'a self, word: &'a [Symbol]) -> DisplayWord<'a> {
        DisplayWord {
            alphabet: self,
            word,
        }
    }

    /// Whether `name` is how printing writes an unnamed symbol of the alphabet.
    fn is_name_of_unnamed(&self, name: &str) -> bool {
        unnamed_symbol(name).is_some_and(|symbol| self.symbols.get(&symbol) == Some(&None))
    }

    /// Gives `name`, which is new, the symbol after the largest one.
    fn add_name(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
        let next = self
            .symbols
            .last_key_value()
            .map_or(0, |(last, _)| last.value().saturating_add(1));

        let symbol = Symbol::new(next);
        if symbol >= Symbol::DONT_CARE {
            return Err(AlphabetError::Full);
        }

        self.bind(name.to_owned(), symbol);

        Ok(symbol)
    }

    fn bind(&mut self, name: String, symbol: Symbol) {
        self.by_name.insert(name.clone(), symbol);
        self.symbols.insert(symbol, Some(name));
    }
}

/// Adds the names that the alphabet does not have yet.
///
/// A new name that is the number of a symbol without a name stands for that symbol, since printing writes unnamed
/// symbols as their numbers. Any other new name gets a new symbol, one above the largest.
///
/// ```
/// use mata_types::alphabet::NameToSymbol;
/// use mata_types::{Alphabet, AlphabetError, Symbol};
///
/// let mut sigma = Alphabet::from_names(["a"])?;
/// assert_eq!(sigma.symbol_of("a")?, Symbol::new(0));
/// assert_eq!(sigma.symbol_of("7")?, Symbol::new(7));
/// assert_eq!(sigma.symbol_of("b")?, Symbol::new(8));
/// assert_eq!(sigma.name(7_u32), None);
/// # Ok::<(), AlphabetError>(())
/// ```
impl NameToSymbol for Alphabet {
    /// Fails with [`Full`](AlphabetError::Full) if no symbol is left for a new name.
    fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
        if name == DONT_CARE_NAME {
            return Ok(Symbol::DONT_CARE);
        }

        if let Some(symbol) = self.symbol(name) {
            return Ok(symbol);
        }

        if let Some(symbol) = unnamed_symbol(name) {
            match self.symbols.get(&symbol) {
                Some(None) => return Ok(symbol),
                None if symbol < Symbol::DONT_CARE => {
                    self.symbols.insert(symbol, None);
                    return Ok(symbol);
                }
                _ => {}
            }
        }

        self.add_name(name)
    }
}

/// Names the symbols without a name by their numbers.
impl SymbolToName for Alphabet {
    /// Never fails.
    fn name_of(&self, symbol: Symbol) -> Result<Cow<'_, str>, AlphabetError> {
        self.name(symbol)
            .map_or_else(|| Numbers.name_of(symbol), |name| Ok(name.into()))
    }
}

impl<'a> IntoIterator for &'a Alphabet {
    type Item = (Symbol, Option<&'a str>);
    type IntoIter = Map<
        btree_map::Iter<'a, Symbol, Option<String>>,
        fn((&'a Symbol, &'a Option<String>)) -> (Symbol, Option<&'a str>),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.symbols
            .iter()
            .map(|(&symbol, name)| (symbol, name.as_deref()))
    }
}

/// Prints a word with the names of its symbols, see [`display_word`](Alphabet::display_word).
#[derive(Clone, Copy, Debug)]
#[must_use = "an adapter does nothing until it is formatted"]
pub struct DisplayWord<'a> {
    alphabet: &'a Alphabet,
    word: &'a [Symbol],
}

impl fmt::Display for DisplayWord<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.word.is_empty() {
            return f.write_str("ε");
        }

        for (i, &symbol) in self.word.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }

            match self.alphabet.name(symbol) {
                Some(name) => f.write_str(name)?,
                None => write!(f, "{symbol}")?,
            }
        }

        Ok(())
    }
}

/// The number that prints as `text`, which has no leading zeros.
#[doc(hidden)]
#[must_use]
pub fn parse_plain_number(text: &str) -> Option<u32> {
    let has_leading_zero = text.len() > 1 && text.starts_with('0');
    parse_digits(text).filter(|_| !has_leading_zero)
}

/// Whether `name` consists only of decimal digits.
fn is_numeric(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit())
}

/// The number that `text` is, written in digits only.
fn parse_digits(text: &str) -> Option<u32> {
    // The parser of the standard library would also take a leading `+`.
    text.starts_with(|first: char| first.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

/// The symbol that prints as `name` when it has no name of its own.
fn unnamed_symbol(name: &str) -> Option<Symbol> {
    parse_plain_number(name).map(Symbol::new)
}

#[cfg(feature = "serde")]
mod serde_impl {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{Alphabet, AlphabetError, DONT_CARE_NAME, EPSILON_NAME};
    use crate::Symbol;

    /// An alphabet serializes as a list of `(symbol, name)` pairs in ascending order of symbols.
    impl Serialize for Alphabet {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_seq(self)
        }
    }

    impl<'de> Deserialize<'de> for Alphabet {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Alphabet, D::Error> {
            let pairs = Vec::<(Symbol, Option<String>)>::deserialize(deserializer)?;
            let mut alphabet = Alphabet::new();

            for (symbol, name) in pairs {
                if symbol.is_epsilon() {
                    return Err(Error::custom(AlphabetError::Epsilon));
                }

                if alphabet.contains(symbol) {
                    return Err(Error::custom(format!("symbol {symbol} appears twice")));
                }

                match name {
                    Some(name) if name == EPSILON_NAME || name == DONT_CARE_NAME => {
                        return Err(Error::custom(format!("the name {name} is reserved")));
                    }
                    Some(name) if alphabet.by_name.contains_key(&name) => {
                        return Err(Error::custom(format!("name {name:?} appears twice")));
                    }
                    // Numeric names are accepted, as `insert_named` binds them.
                    Some(name) => alphabet.bind(name, symbol),
                    None => {
                        alphabet.symbols.insert(symbol, None);
                    }
                }
            }

            // Pairs come in any order, so the collision is checked once all are in.
            if let Some(name) = alphabet
                .by_name
                .keys()
                .find(|name| alphabet.is_name_of_unnamed(name))
            {
                return Err(Error::custom(format!(
                    "the name {name:?} is the number of an unnamed symbol"
                )));
            }

            Ok(alphabet)
        }
    }
}

/// Error from converting a word to or from UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Utf8Error {
    /// A symbol above the largest code point, U+10FFFF.
    #[error("Symbol {symbol} is out of range for UTF-8 encoding.")]
    OutOfRange {
        /// The symbol.
        symbol: Symbol,
    },
    /// Symbols that are not the bytes of encoded code points.
    #[error("Invalid UTF-8 encoding.")]
    Invalid,
}

/// Replaces every symbol of `word`, a code point, with the bytes of its UTF-8 encoding.
///
/// Surrogates are encoded like the other code points of three bytes.
///
/// # Errors
///
/// [`OutOfRange`](Utf8Error::OutOfRange) if a symbol is not a code point.
///
/// ```
/// use mata_types::Symbol;
/// use mata_types::alphabet::{decode_utf8, encode_utf8};
///
/// let bytes = encode_utf8("a\u{20AC}".chars())?;
/// assert_eq!(bytes, [0x61, 0xE2, 0x82, 0xAC].map(Symbol::new));
/// assert_eq!(decode_utf8(&bytes)?, ['a', '\u{20AC}'].map(Symbol::from));
/// # Ok::<(), mata_types::alphabet::Utf8Error>(())
/// ```
pub fn encode_utf8(word: impl IntoIterator<Item: Into<Symbol>>) -> Result<Word, Utf8Error> {
    let word = word.into_iter();
    let mut encoded = Word::with_capacity(word.size_hint().0);

    for symbol in word.map(Into::into) {
        let code_point = symbol.value();

        let (lead, num_continuations) = match code_point {
            0..0x80 => (code_point, 0),
            0x80..0x800 => (0xC0 | code_point >> 6, 1),
            0x800..0x1_0000 => (0xE0 | code_point >> 12, 2),
            0x1_0000..0x11_0000 => (0xF0 | code_point >> 18, 3),
            _ => return Err(Utf8Error::OutOfRange { symbol }),
        };

        let continuations = (0..num_continuations)
            .rev()
            .map(|index| 0x80 | (code_point >> (6 * index) & 0x3F));

        encoded.push(Symbol::new(lead));
        encoded.extend(continuations.map(Symbol::new));
    }

    Ok(encoded)
}

/// Replaces the UTF-8 encodings in `word`, whose symbols are bytes, with the code points.
///
/// Surrogates are decoded like the other code points of three bytes.
///
/// # Errors
///
/// [`Invalid`](Utf8Error::Invalid) if `word` is not a sequence of encoded code points. An encoding is not longer than
/// its code point needs.
pub fn decode_utf8(word: impl IntoIterator<Item: Into<Symbol>>) -> Result<Word, Utf8Error> {
    let mut bytes = word.into_iter().map(|symbol| symbol.into().value());
    let mut decoded = Word::with_capacity(bytes.size_hint().0);

    while let Some(lead) = bytes.next() {
        // The bits of the first byte, the number of the other ones, and the least code point that takes so many.
        let (first_bits, num_continuations, least) = match lead {
            0..0x80 => (lead, 0, 0),
            0xC0..0xE0 => (lead & 0x1F, 1, 0x80),
            0xE0..0xF0 => (lead & 0x0F, 2, 0x800),
            0xF0..0xF5 => (lead & 0x07, 3, 0x1_0000),
            _ => return Err(Utf8Error::Invalid),
        };

        let mut code_point = first_bits;

        for _ in 0..num_continuations {
            let byte = bytes.next().ok_or(Utf8Error::Invalid)?;
            if byte & !0x3F != 0x80 {
                return Err(Utf8Error::Invalid);
            }

            code_point = code_point << 6 | byte & 0x3F;
        }

        if !(least..=0x10_FFFF).contains(&code_point) {
            return Err(Utf8Error::Invalid);
        }

        decoded.push(Symbol::new(code_point));
    }

    Ok(decoded)
}
