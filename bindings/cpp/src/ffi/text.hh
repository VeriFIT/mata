/** @file
 * @brief The names and the streams with which Rust code reads and prints automata.
 */

#ifndef MATA_FFI_TEXT_HH
#define MATA_FFI_TEXT_HH

#include "bridge.hh"
#include "check.hh"
#include "mata/alphabet.hh"
#include "mata/utils/utils.hh"

#include <ostream>
#include <string>
#include <string_view>
#include <typeinfo>
#include <vector>

namespace mata::ffi {

/// Whether @p alphabet names every symbol by its number. Without it, @p alphabets name the symbols unless they are
/// null.
inline bool has_only_numbers(const Alphabet* const alphabet, const AlphabetLevels* const alphabets) {
	return alphabet == nullptr ? alphabets == nullptr : typeid(*alphabet) == typeid(IntAlphabet);
}

/// The alphabets from which Rust code reads the symbols of names.
class SymbolReader {
  public:
	/// @param alphabet The alphabet of all levels, or null.
	/// @param alphabets The alphabets of the levels if there is no @p alphabet. Names are numbers if both are null.
	/// Both have to outlive this object.
	explicit SymbolReader(Alphabet* const alphabet, AlphabetLevels* const alphabets = nullptr)
		: alphabet_{alphabet},
		  alphabets_{alphabets} {}
	SymbolReader(const SymbolReader&) = delete;
	SymbolReader(SymbolReader&&) = delete;
	SymbolReader& operator=(const SymbolReader&) = delete;
	SymbolReader& operator=(SymbolReader&&) = delete;
	~SymbolReader() = default;

	/// Whether every symbol is named by its number, so that nobody has to look for symbols.
	bool has_only_numbers() const noexcept { return ffi::has_only_numbers(alphabet_, alphabets_); }

	/// Whether a name stands for the same symbol on all levels.
	bool is_same_on_levels() const noexcept {
		return alphabet_ != nullptr || alphabets_ == nullptr || alphabets_->mode() == AlphabetLevels::Mode::Global;
	}

	/// Looks for the symbol with @p name on @p level. Returns @c false if the alphabet threw.
	bool find_symbol(const Text name, const Level level, Symbol& symbol) noexcept {
		return guard_.try_run([&] {
			const std::string_view view{name.begin(), name.end()};
			symbol = alphabet_ != nullptr ? alphabet_->translate_symb(view) : alphabets_->translate_symb(view, level);
		});
	}

	/// Throws what the alphabet threw, or else the exception for a failed call.
	void check(const Status status = Status::Ok) const { guard_.check(status); }

  private:
	Alphabet* alphabet_;
	AlphabetLevels* alphabets_;
	Guard guard_{};
};

/// The names of states that a reader takes from the caller and gives back.
class StateNames {
  public:
	using Map = utils::StringMap<State>;

	/// @param map The names. It is null if the caller does not want them.
	explicit StateNames(Map* const map) : map_{map} {
		if (map == nullptr) { return; }
		given_names_.reserve(map->size());
		given_states_.reserve(map->size());
		for (const auto& [name, state] : *map) {
			given_names_.push_back(name);
			given_states_.push_back(state);
		}
	}
	StateNames(const StateNames&) = delete;
	StateNames(StateNames&&) = delete;
	StateNames& operator=(const StateNames&) = delete;
	StateNames& operator=(StateNames&&) = delete;
	~StateNames() = default;

	/// The names that the map had at the start.
	TextList given_names() const noexcept { return given_names_; }
	/// The states with these names.
	StateList given_states() const noexcept { return given_states_; }

	bool are_wanted() const noexcept { return map_ != nullptr; }

	/// Adds names to the map. They stand one after another in @p text up to their @p ends.
	void add(const Text text, const SizeList ends, const StateList states) {
		map_->reserve(ends.size());
		const std::string_view names{text.begin(), text.end()};
		size_t start{0};
		for (size_t i{0}; i < ends.size(); ++i) {
			map_->emplace(names.substr(start, ends[i] - start), states[i]);
			start = ends[i];
		}
	}

  private:
	Map* map_;
	std::vector<Text> given_names_{};
	std::vector<State> given_states_{};
};

/// The names of the symbols of an automaton.
class SymbolNamer {
  public:
	/// @param alphabet The alphabet of all levels, or null.
	/// @param alphabets The alphabets of the levels if there is no @p alphabet. Symbols are named by their numbers if
	///  both are null.
	/// Both have to outlive this object.
	explicit SymbolNamer(const Alphabet* const alphabet, const AlphabetLevels* const alphabets = nullptr)
		: alphabet_{alphabet},
		  alphabets_{alphabets} {}
	SymbolNamer(const SymbolNamer&) = delete;
	SymbolNamer(SymbolNamer&&) = delete;
	SymbolNamer& operator=(const SymbolNamer&) = delete;
	SymbolNamer& operator=(SymbolNamer&&) = delete;
	~SymbolNamer() = default;

	bool has_alphabet() const noexcept { return alphabet_ != nullptr || alphabets_ != nullptr; }

	/// Whether every symbol is named by its number, so that nobody has to look for names.
	bool has_only_numbers() const noexcept { return ffi::has_only_numbers(alphabet_, alphabets_); }

	/// Looks for the name of @p symbol on @p level. Returns @c false if the alphabet threw.
	bool find_name(const Symbol symbol, const Level level) noexcept {
		return guard_.try_run([&] {
			name_ = alphabet_ != nullptr ? alphabet_->reverse_translate_symbol(symbol)
										 : alphabets_->reverse_translate_symbol(symbol, level);
		});
	}

	/// The name that was found last.
	Text name() const noexcept { return name_; }

	/// Throws what the alphabet threw.
	void check() const { guard_.check(Status::Ok); }

  private:
	const Alphabet* alphabet_;
	const AlphabetLevels* alphabets_;
	std::string name_{};
	Guard guard_{};
};

/// A stream that Rust code writes to.
class Output {
  public:
	/// @param stream Has to outlive this object.
	explicit Output(std::ostream& stream) : stream_{stream} {}

	/// Writes @p text. Returns @c false if the stream threw.
	bool write(const Text text) noexcept {
		return guard_.try_run([&] { stream_.write(text.begin(), text.end() - text.begin()); });
	}

	/// Throws what the stream threw, or else the exception for a failed call. Flushes the stream after a successful
	/// one.
	void finish(const Status status) {
		guard_.check(status);
		stream_.flush();
	}

  private:
	std::ostream& stream_;
	Guard guard_{};
};

} // namespace mata::ffi

#endif // MATA_FFI_TEXT_HH
