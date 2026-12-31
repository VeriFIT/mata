/** @file
 * @brief The basic value types every automaton in Mata is built on.
 */

#ifndef MATA_TYPES_HH
#define MATA_TYPES_HH

#include <algorithm>
#include <array>
#include <compare>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <ostream>
#include <span>
#include <string>
#include <type_traits>
#include <unordered_map>
#include <utility>
#include <vector>

#include "mata/config.hh"
#include "mata/core/post-workspace.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/ord-vector.hh"

namespace mata {

/// @name Basic types used by the automata in Mata.
///@{
static_assert(MATA_STATE_BITS == 32 || MATA_STATE_BITS == 64, "MATA_STATE_BITS must be 32 or 64");
/// A state of an automaton. Its width is chosen when configuring Mata (CMake option @c MATA_STATE_BITS, 32 by default).
using State = std::conditional_t<MATA_STATE_BITS == 32, std::uint32_t, std::uint64_t>;
// State counts and indices into state-indexed vectors are `size_t`; they must hold every state.
static_assert(sizeof(State) <= sizeof(size_t), "MATA_STATE_BITS=64 needs a 64-bit target");
using StateSet = utils::OrdVector<State>; ///< A set of automaton states/targets.
using Level = unsigned; ///< A level of a state in an automaton with a level structure (e.g. NFA, NFT, BDD, etc.).
using Symbol = unsigned; ///< A symbol used by an automaton.
using Word = std::vector<Symbol>; ///< A finite-length word over Symbol.
using WordName = std::vector<std::string>; ///< A word, spelled with symbol *names*.

class SymbolPost;

namespace nfaintv {
struct IntervalPostEntry;
} // namespace nfaintv

/**
 * @brief Target states of a @c SymbolPost: an ordered set that stores small sets inline.
 *
 * It works like @c utils::SmallOrdVector, but its states change only through its members.
 *
 * The object belongs to the Rust code, which keeps a larger set in a block. C++ code reads the states that are inline,
 *  and it asks for the others.
 */
class SmallStateSet {
  public:
	using value_type = State;
	using size_type = std::size_t;
	using difference_type = std::ptrdiff_t;
	using reference = const State&;
	using const_reference = const State&;
	using pointer = const State*;
	using const_pointer = const State*;
	using iterator = const State*;
	using const_iterator = const State*;

	static constexpr size_type inline_capacity{std::max<size_type>(1, sizeof(std::uintptr_t) / sizeof(State))};
	static constexpr size_type max_size{(size_type{1} << 31) - 1};

	SmallStateSet() noexcept = default;
	explicit SmallStateSet(const State state) noexcept : inline_size_{1}, inline_states_{state} {}
	SmallStateSet(const std::initializer_list<State> states) : SmallStateSet(states.begin(), states.end()) {}
	/// Construct from an unordered range of states, which gets sorted and deduplicated.
	template <std::input_iterator Iterator>
	SmallStateSet(const Iterator first, const Iterator last)
		: SmallStateSet{StateSet{std::vector<State>(first, last)}.to_vector()} {}
	/// Copy sorted, duplicate-free states, such as a @c StateSet.
	explicit SmallStateSet(const std::span<const State> states) { assign_(states); }

	SmallStateSet(const SmallStateSet& other) : SmallStateSet{} { *this = other; }
	/// Leaves @p other empty.
	SmallStateSet(SmallStateSet&& other) noexcept : SmallStateSet{} { swap_(other); }
	SmallStateSet& operator=(const SmallStateSet& other) {
		if (this != &other) { assign_(other.span()); }
		return *this;
	}
	/// Leaves @p other empty.
	SmallStateSet& operator=(SmallStateSet&& other) noexcept {
		if (this != &other) {
			SmallStateSet moved{std::move(other)};
			swap_(moved);
		}
		return *this;
	}
	/// Copy sorted, duplicate-free states.
	SmallStateSet& operator=(const StateSet& states) {
		assign_(states);
		return *this;
	}
	~SmallStateSet() {
		if (has_block_ != 0) { destroy_(); }
	}

	std::span<const State> span() const noexcept {
		if (has_block_ == 0) [[likely]] { return std::span{inline_states_}.first(inline_size_); }
		return block_();
	}
	const State* data() const noexcept { return span().data(); }
	size_type size() const noexcept { return span().size(); }
	bool empty() const noexcept { return size() == 0; }
	size_type capacity() const noexcept;

	const_iterator begin() const noexcept { return data(); }
	const_iterator end() const noexcept {
		const std::span<const State> states{span()};
		return states.data() + states.size();
	}
	const_iterator cbegin() const noexcept { return begin(); }
	const_iterator cend() const noexcept { return end(); }

	const State& operator[](const size_type index) const {
		MATA_ASSERT(index < size());
		return span()[index];
	}
	const State& front() const { return span().front(); }
	const State& back() const { return span().back(); }
	const State& min() const { return front(); }
	const State& max() const { return back(); }

	const_iterator find(const State state) const {
		const std::span<const State> states{span()};
		MATA_EXPENSIVE_ASSERT(std::ranges::adjacent_find(states, std::ranges::greater_equal{}) == states.end());
		const State* const last{states.data() + states.size()};
		const State* const it{std::lower_bound(states.data(), last, state)};
		return it != last && *it == state ? it : last;
	}
	bool contains(const State state) const { return std::ranges::binary_search(span(), state); }
	size_type count(const State state) const { return contains(state) ? 1 : 0; }

	/// Ensure room for @p capacity states.
	void reserve(size_type capacity);
	void clear() { splice_(0, size(), {}); }

	/**
	 * @brief Insert @p state, keeping the set sorted.
	 * @return Iterator to @p state in the set and whether it was inserted.
	 */
	std::pair<iterator, bool> insert(State state);
	/**
	 * @brief Insert all of the sorted, duplicate-free @p states.
	 * @return True if any state was inserted.
	 */
	bool insert(std::span<const State> states);
	/// Append @p state without keeping the order; restore it with @c sort_and_rmdupl().
	void push_back(const State state) { splice_(size(), size(), {&state, 1}); }
	/// @copydoc push_back()
	const State& emplace_back(const State state) {
		push_back(state);
		return back();
	}
	/// Sort the states and drop duplicates, restoring the invariant after unordered @c push_back().
	void sort_and_rmdupl() { assign_(StateSet{std::vector<State>(begin(), end())}); }

	size_type erase(State state);
	/// A template so that a literal @c 0 selects @c erase(State) rather than converting to a null iterator.
	template <std::convertible_to<const_iterator> Iterator> iterator erase(const Iterator position) {
		return erase(position, position + 1);
	}
	iterator erase(const const_iterator first, const const_iterator last) {
		return splice_(static_cast<size_type>(first - begin()), static_cast<size_type>(last - begin()), {});
	}
	template <typename Predicate> size_type erase_if(Predicate&& should_erase) {
		std::vector<State> states(begin(), end());
		const size_type num_of_erased{std::erase_if(states, std::forward<Predicate>(should_erase))};
		if (num_of_erased != 0) { assign_(states); }
		return num_of_erased;
	}

	friend bool operator==(const SmallStateSet& lhs, const SmallStateSet& rhs) {
		return std::ranges::equal(lhs.span(), rhs.span());
	}
	friend bool operator==(const SmallStateSet& lhs, const StateSet& rhs) {
		return std::ranges::equal(lhs.span(), rhs);
	}
	friend auto operator<=>(const SmallStateSet& lhs, const SmallStateSet& rhs) {
		return std::lexicographical_compare_three_way(lhs.begin(), lhs.end(), rhs.begin(), rhs.end());
	}
	friend std::ostream& operator<<(std::ostream& os, const SmallStateSet& states) {
		return os << StateSet{std::vector<State>(states.begin(), states.end())};
	}

  private:
	// Both read and set the symbol.
	friend SymbolPost;
	friend nfaintv::IntervalPostEntry;

	/// The states of the block. The attribute lets the compiler merge calls between two changes.
	[[gnu::pure]] std::span<const State> block_() const noexcept;
	/// Gives the block back and leaves the object without states.
	void destroy_() noexcept;
	void assign_(const std::span<const State> states) {
		if (has_block_ != 0 || states.size() > inline_capacity) {
			splice_(0, size(), states);
		} else {
			std::ranges::copy(states, inline_states_.begin());
			inline_size_ = static_cast<std::uint8_t>(states.size());
		}
	}
	/// Copies @p states to the place of the states with the indices from @p first to before @p last.
	/// @return An iterator to the first of them.
	iterator splice_(size_type first, size_type last, std::span<const State> states);
	/// Exchanges everything but the symbols.
	void swap_(SmallStateSet& other) noexcept {
		std::swap(has_block_, other.has_block_);
		std::swap(inline_size_, other.inline_size_);
		std::swap(inline_states_, other.inline_states_);
	}

	// The Rust code has the same members at the same places.
	// SymbolPost and IntervalPostEntry have another name for the symbol, so the members before it are fixed there too.
	std::uint8_t has_block_{0}; ///< Whether the states lie in a block, whose address is in the place of the others.
	std::uint8_t inline_size_{0};
	Symbol symbol_{0}; ///< The symbol of the entry that has these targets, here since the bytes are free.
	alignas(std::uintptr_t) std::array<State, inline_capacity> inline_states_{};
};

/**
 * @brief A finite length run of an automaton, consisting of states and a word.
 */
struct Run {
	Word word{}; ///< A finite-length word constructed along the run.
	std::vector<State> path{}; ///< A finite-length path through automaton.
};
///@}

// Mapping of states to states, used for renaming states in an automaton.
using StateRenaming = std::unordered_map<State, State>;

// Minimum and maximum values of the data types used for states and symbols.
struct Limits {
	static constexpr State min_state = std::numeric_limits<State>::min();
	/// The "no state" sentinel; the largest usable state is @c max_state - 1.
	static constexpr State max_state = std::numeric_limits<State>::max();
	/// The largest number of states an automaton can have (states @c 0 to @c max_state - 1).
	static constexpr size_t max_num_of_states = max_state;
	static constexpr Symbol min_symbol = std::numeric_limits<Symbol>::min();
	static constexpr Symbol max_symbol = std::numeric_limits<Symbol>::max();
};

/// Throws @c std::overflow_error: a state number does not fit below @c Limits::max_state.
[[noreturn]] void throw_state_overflow();

/// Throws @c std::overflow_error unless @p num_of_states states can be numbered by @c State.
inline void check_num_of_states(const size_t num_of_states) {
	if (num_of_states > Limits::max_num_of_states) [[unlikely]] { throw_state_overflow(); }
}

/// Converts @p value to a usable @c State, throwing @c std::overflow_error if it is @c max_state or larger.
inline State to_state(const size_t value) {
	if (value >= Limits::max_num_of_states) [[unlikely]] { throw_state_overflow(); }
	return static_cast<State>(value);
}

/// The number of states needed to contain @p state, @p state + 1, computed without wrapping around.
/// Throws @c std::overflow_error if @p state is the @c Limits::max_state sentinel.
inline size_t num_of_states_for(const State state) {
	if (state == Limits::max_state) [[unlikely]] { throw_state_overflow(); }
	return static_cast<size_t>(state) + 1;
}

// An epsilon symbol which is now defined as the maximal value of data type used for symbols.
constexpr Symbol EPSILON{Limits::max_symbol};

enum class ProductFinalStateCondition : std::uint8_t {
	And, ///< Both original states have to be final.
	Or, ///< At least one of the original states has to be final.
};

/**
 * @brief Map of additional parameter name and value pairs.
 *
 * Used by certain functions for specifying some additional parameters in the following format:
 * ```cpp
 * ParameterMap {
 *     { "algorithm", "classical" },
 *     { "minimize", "true" }
 * }
 * ```
 */
using ParameterMap = std::unordered_map<std::string, std::string>;
///@}

} // namespace mata

#endif // MATA_TYPES_HH
