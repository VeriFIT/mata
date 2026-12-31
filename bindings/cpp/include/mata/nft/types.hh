/** @file
 * @brief Basic types used in the @c mata::nft module for NFTs.
 */

#ifndef MATA_NFT_TYPES_HH
#define MATA_NFT_TYPES_HH

#include <algorithm>
#include <compare>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <memory>
#include <optional>
#include <ranges>
#include <span>
#include <stdexcept>
#include <utility>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nfa/types.hh"
#include "mata/types.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/detail/owned.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::nft {

extern const std::string TYPE_NFT;

using Level = mata::Level;

// Types shared with the rest of Mata. Redefine any of these here to give NFTs their own.
using State = mata::State;
using StateSet = mata::StateSet;
using SmallStateSet = mata::SmallStateSet;
using Run = mata::Run;
using EpsilonClosureOpt = mata::EpsilonClosureOpt;
using StateRenaming = mata::StateRenaming;

/**
 * @brief Concept defining an iterable container of states.
 */
template <typename States>
concept StatesContainerIterable = requires(States states) {
	{ states.begin() } -> std::input_or_output_iterator;
	{ states.end() } -> std::sentinel_for<decltype(states.begin())>;
	requires std::convertible_to<typename States::value_type, State>;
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
using ParameterMap = mata::ParameterMap;

using Limits = mata::Limits;

class Nft; ///< A non-deterministic finite transducer.

enum class JumpMode : std::uint8_t {
	RepeatSymbol, ///< Repeat the symbol on the jump.
	AppendDontCares, ///< Append a sequence of DONT_CAREs to the symbol on the jump; EPSILON stays EPSILON everywhere.
	NoJump ///< No jumps are allowed.
};

enum class CompositionMode : std::uint8_t {
	General, ///< General composition mode for arbitrary number or synchronization levels and jump modes.
	FastNoJump, ///< Fast composition mode for a single synchronization level and no jumps.
	Auto ///< Automatically select the best composition mode based on the parameters.
};

/**
 * How @c compose() normalizes its result after the construction.
 *
 * Every mode keeps the relation and the level of every state; state numbering is not part of the contract, and
 *  neither is the placement of EPSILON, which @c are_equivalent() reads as a letter.
 */
enum class CompositionNormalization : std::uint8_t {
	None, ///< Return the result as constructed (trimmed when the synchronization levels are projected out).
	/// Merge or remove only the states that stand for no pair of states of the operands, where this is easy. The fast
	///  composition adds them for the levels that one operand reads under EPSILON while the other one waits. The
	///  general composition has no such states and is left as constructed.
	GeneratedOnly,
	/// Trim the composed result, then apply one backward and one forward bisimulation quotient, for callers who want a
	///  small result.
	Full,
	/// @c None: @c GeneratedOnly costs more in the composition than it saves in a following composition on the
	///  transducers of string constraints, whose results it shrinks by a few percent.
	Auto,
	/// @c None, then trimmed, also when the synchronization levels are kept. Without jump transitions, the fast
	///  composition then also tries to start from the final states, and keeps the direction that finishes first, as
	///  either direction can build many more states that the trim removes than the other. Under @c None and @c Auto it
	///  only goes forward, which is cheaper on most compositions.
	Trim
};

using ProductFinalStateCondition = mata::ProductFinalStateCondition;

/// An epsilon symbol which is now defined as the maximal value of data type used for symbols.
using mata::EPSILON;
constexpr Symbol DONT_CARE = EPSILON - 1;

constexpr Level DEFAULT_LEVEL{0};
constexpr Level DEFAULT_NUM_OF_LEVELS{2};

/// For transducers with more levels, @c MAX_SIZE_WITH_MANY_LEVELS limits the size of some results.
inline constexpr size_t MAX_FEW_LEVELS{1'024};

/**
 * @brief The most states, transitions, symbols or other items of a result that has some of them for each level of a
 *  transducer with more than @c MAX_FEW_LEVELS levels.
 *
 * Operations that would need more, as they replace jumps by paths or list something for each level, throw
 *  @c std::length_error before they take the memory. All other operations take time and memory only for the levels of
 *  the states and for those that they are given, whatever the number of levels is.
 */
inline constexpr size_t MAX_SIZE_WITH_MANY_LEVELS{size_t{1} << 24};

namespace internal {
/// @throws std::length_error if @p num_of_items are too many for a list with one item for each level.
inline void check_num_of_items(const size_t num_of_items) {
	if (num_of_items > MAX_SIZE_WITH_MANY_LEVELS) {
		throw std::length_error("a list with one item for each level would be too long");
	}
}

/// The levels of the states, one after another, in the memory of the Rust code. It has the members of @c std::vector
///  that @c Levels has.
class LevelItems : utils::detail::Owned<LevelItems, utils::detail::List<Level>> {
	friend Owned;

  public:
	using value_type = Level;
	using allocator_type = std::allocator<Level>;
	using size_type = std::size_t;
	using difference_type = std::ptrdiff_t;
	using reference = Level&;
	using const_reference = const Level&;
	using pointer = Level*;
	using const_pointer = const Level*;
	using iterator = Level*;
	using const_iterator = const Level*;
	using reverse_iterator = std::reverse_iterator<iterator>;
	using const_reverse_iterator = std::reverse_iterator<const_iterator>;

	LevelItems() = default;
	LevelItems(const size_type count, const Level level) { assign(count, level); }
	LevelItems(const std::initializer_list<Level> levels) { assign(levels); }
	template <std::input_iterator Iterator> LevelItems(const Iterator first, const Iterator last) {
		assign(first, last);
	}
	LevelItems& operator=(const std::initializer_list<Level> levels) {
		assign(levels);
		return *this;
	}

	void assign(const size_type count, const Level level) { assign_range(std::vector<Level>(count, level)); }
	void assign(const std::initializer_list<Level> levels) { assign_range(levels); }
	template <std::input_iterator Iterator> void assign(const Iterator first, const Iterator last) {
		assign_range(std::vector<Level>(first, last));
	}
	template <std::ranges::input_range Range> void assign_range(Range&& levels) {
		splice_(0, size(), std::forward<Range>(levels));
	}
	allocator_type get_allocator() const noexcept { return {}; }

	Level& operator[](const size_type index) { return begin()[index]; }
	const Level& operator[](const size_type index) const { return begin()[index]; }
	Level& at(const size_type index) {
		check_index_(index);
		return begin()[index];
	}
	const Level& at(const size_type index) const {
		check_index_(index);
		return begin()[index];
	}
	Level& front() { return *begin(); }
	const Level& front() const { return *begin(); }
	Level& back() { return *std::prev(end()); }
	const Level& back() const { return *std::prev(end()); }
	Level* data() noexcept { return owned_.data(); }
	const Level* data() const noexcept { return owned_.data(); }

	iterator begin() noexcept { return data(); }
	const_iterator begin() const noexcept { return data(); }
	const_iterator cbegin() const noexcept { return begin(); }
	iterator end() noexcept { return data() + size(); }
	const_iterator end() const noexcept { return data() + size(); }
	const_iterator cend() const noexcept { return end(); }
	reverse_iterator rbegin() noexcept { return reverse_iterator{end()}; }
	const_reverse_iterator rbegin() const noexcept { return const_reverse_iterator{end()}; }
	const_reverse_iterator crbegin() const noexcept { return rbegin(); }
	reverse_iterator rend() noexcept { return reverse_iterator{begin()}; }
	const_reverse_iterator rend() const noexcept { return const_reverse_iterator{begin()}; }
	const_reverse_iterator crend() const noexcept { return rend(); }

	bool empty() const noexcept { return size() == 0; }
	size_type size() const noexcept { return owned_.size(); }
	static constexpr size_type max_size() noexcept {
		return std::numeric_limits<difference_type>::max() / sizeof(Level);
	}
	void reserve(size_type capacity);
	size_type capacity() const noexcept { return owned_.capacity(); }
	void shrink_to_fit() noexcept;

	void clear() { erase(begin(), end()); }
	iterator insert(const const_iterator position, const Level level) { return insert(position, size_type{1}, level); }
	iterator insert(const const_iterator position, const size_type count, const Level level) {
		return insert_range(position, std::vector<Level>(count, level));
	}
	iterator insert(const const_iterator position, const std::initializer_list<Level> levels) {
		return insert_range(position, levels);
	}
	template <std::input_iterator Iterator>
	iterator insert(const const_iterator position, const Iterator first, const Iterator last) {
		return insert_range(position, std::vector<Level>(first, last));
	}
	template <std::ranges::input_range Range> iterator insert_range(const const_iterator position, Range&& levels) {
		const auto index{static_cast<size_type>(position - begin())};
		return splice_(index, index, std::forward<Range>(levels));
	}
	template <typename... Args> iterator emplace(const const_iterator position, Args&&... args) {
		return insert(position, Level(std::forward<Args>(args)...));
	}
	iterator erase(const const_iterator position) { return erase(position, position + 1); }
	iterator erase(const const_iterator first, const const_iterator last) {
		return splice_(
			static_cast<size_type>(first - begin()), static_cast<size_type>(last - begin()), std::span<const Level>{}
		);
	}
	void push_back(const Level level) { resize(size() + 1, level); }
	template <typename... Args> Level& emplace_back(Args&&... args) {
		push_back(Level(std::forward<Args>(args)...));
		return back();
	}
	template <std::ranges::input_range Range> void append_range(Range&& levels) {
		splice_(size(), size(), std::forward<Range>(levels));
	}
	void pop_back() { erase(std::prev(end())); }
	void resize(const size_type count) { resize(count, Level{}); }
	void resize(size_type count, Level level);

	std::weak_ordering operator<=>(const LevelItems& other) const {
		return std::lexicographical_compare_three_way(begin(), end(), other.begin(), other.end());
	}
	bool operator==(const LevelItems& other) const { return std::ranges::equal(*this, other); }

  private:
	void check_index_(const size_type index) const {
		if (index >= size()) { throw std::out_of_range{"mata::nft::Levels::at: there is no such state"}; }
	}
	/// Copies @p levels to the place of those with the indices from @p first to before @p last.
	/// @return An iterator to the first of them.
	iterator splice_(size_type first, size_type last, std::span<const Level> levels);
	/// The same with a range that has its levels elsewhere than in one array.
	template <std::ranges::input_range Range>
		requires(!std::convertible_to<Range, std::span<const Level>>)
	iterator splice_(const size_type first, const size_type last, Range&& levels) {
		std::vector<Level> copied{};
		for (auto&& level : levels) { copied.push_back(static_cast<Level>(level)); }
		return splice_(first, last, std::span<const Level>{copied});
	}
};
} // namespace internal

class Levels : internal::LevelItems {
	using super = internal::LevelItems;

  public:
	/// @brief Orderings of levels.
	class Ordering {
	  public:
		using Compare = std::function<bool(Level, Level)>;
		/**
		 * @brief Ordering for Levels in NFTs where lower levels precede higher levels.
		 *
		 * That is, levels are ordered as follows: 0 < 1 < 2 < ... < num_of_levels-1.
		 */
		static bool Minimal(const Level lhs, const Level rhs) { return std::less()(lhs, rhs); }
		/**
		 * @brief Ordering for levels in NFTs where lower levels precede higher levels, except for 0 which is the
		 * highest level.
		 *
		 * That is, levels are ordered as follows: 1 < 2 < ... < num_of_levels-1 < 0.
		 * This ordering is used when handling intermediate states (with non-zero levels) in NFTs for determining the
		 * next lowest level of the next state.
		 */
		static bool Next(const Level lhs, const Level rhs) {
			if (lhs == 0) { return false; }
			if (rhs == 0) { return true; }
			return lhs < rhs;
		}
	};

	/**
	 * @brief Number of levels (tracks) the transducer recognizes. Each transducer transition will comprise
	 *  @c num_of_levels of NFA transitions.
	 *
	 * @note The number of levels has to be at least 1 and less than 2^32. Operations that need the number throw
	 *  @c std::invalid_argument if it is larger.
	 */
	size_t num_of_levels{DEFAULT_NUM_OF_LEVELS};

	explicit Levels(const std::vector<Level>& levels)
		: super(levels.begin(), levels.end()),
		  num_of_levels{num_of_levels_of(levels).value_or(DEFAULT_NUM_OF_LEVELS)} {}
	explicit Levels(const size_t num_of_levels, const std::vector<Level>& levels = {})
		: super(levels.begin(), levels.end()),
		  num_of_levels{num_of_levels} {}
	Levels() = default;
	Levels(size_t num_of_levels, size_t count, Level value = DEFAULT_LEVEL);
	Levels(size_t num_of_levels, std::initializer_list<Level> levels);
	template <std::input_iterator Iterator>
	Levels(const size_t num_of_levels, const Iterator first, const Iterator last)
		: super(first, last),
		  num_of_levels{num_of_levels} {
		MATA_ASSERT(check_levels_in_range_(), "Levels::Levels: level is out of range of the set number of levels.");
	}

	Levels(const Levels& other) = default;
	Levels(Levels&& other) = default;
	Levels& operator=(const Levels& other) = default;
	Levels& operator=(Levels&& other) = default;
	~Levels() = default;
	/**
	 * @brief Assign levels from @p other to @c this.
	 *
	 * After assignment, @c num_of_levels is set to the minimal number of levels that can accommodate all levels in @p
	 * other.
	 *
	 * @param[in] other Levels to be assigned.
	 */
	Levels& operator=(std::initializer_list<value_type> other);
	/**
	 * @brief Assign levels from @p levels to @c this.
	 *
	 * After assignment, @c num_of_levels is set to the minimal number of levels that can accommodate all levels in @p
	 * levels.
	 *
	 * @param[in] levels Levels to be assigned.
	 */
	Levels& operator=(const std::vector<Level>& levels);

	using
		// Member types.
		super::value_type,
		super::allocator_type, super::size_type, super::difference_type, super::reference, super::const_reference,
		super::pointer, super::const_pointer, super::iterator, super::const_iterator, super::reverse_iterator,
		super::const_reverse_iterator,
		// Member functions.
		super::assign, super::assign_range, super::get_allocator,
		// - Element access.
		super::at, super::operator[], super::front, super::back, super::data, super::begin, super::cbegin, super::end,
		super::cend, super::rbegin, super::crbegin, super::rend, super::crend,
		// - Capacity.
		super::empty, super::size, super::max_size, super::reserve, super::capacity, super::shrink_to_fit,
		// - Modifiers.
		super::clear, super::insert, super::insert_range, super::emplace, super::erase, super::push_back,
		super::emplace_back, super::append_range, super::pop_back, super::resize;
	/// Exchange the levels of the states with @p levels, by copying both. @c num_of_levels stays.
	void swap(std::vector<Level>& levels);

	std::weak_ordering operator<=>(const Levels& other) const = default;
	bool operator==(const Levels& other) const = default;
	bool operator==(const std::vector<Level>& other) const { return std::ranges::equal(*this, other); }

	/**
	 * @brief Set level of @p state to @p level.
	 *
	 * If @p state is out of range, resize @c this to accommodate it.
	 *
	 * @c num_of_levels is not changed, in contrast to the behaviour of @c Levels::operator=.
	 *
	 * @param[in] state State whose level is to be set.
	 * @param[in] level Level to be set for @p state.
	 */
	Levels& set(State state, Level level = DEFAULT_LEVEL);
	/**
	 * @brief Set levels of @c this to @p levels.
	 *
	 * @c num_of_levels is not changed, in contrast to the behaviour of @c Levels::operator=.
	 *
	 * @param[in] levels Vector of levels to be set.
	 */
	Levels& set(const std::vector<Level>& levels);

	/**
	 * @brief Append @p levels_vector to the end of @c this.
	 *
	 * @param[in] levels_vector Vector of levels to be appended.
	 */
	void append(const Levels& levels_vector);

	/**
	 * @brief Count the number of occurrences of a level in @c this.
	 *
	 * @param[in] level Level to be counted.
	 */
	size_t count(const Level level) const { return static_cast<size_t>(std::count(begin(), end(), level)); }

	/**
	 * @brief Get levels of states in @p states.
	 */
	std::vector<Level> get_levels_of(const utils::SparseSet<State>& states) const;

	/**
	 * @brief Get levels of states in @p states.
	 */
	std::vector<Level> get_levels_of(const StateSet& states) const;

	/**
	 * @brief Get mapping of levels to sets of states from @p states.
	 *
	 * @throws std::length_error If there are more than @c MAX_SIZE_WITH_MANY_LEVELS levels.
	 */
	template <StatesContainerIterable States> std::vector<StateSet> map_levels_to(const States& states) const {
		internal::check_num_of_items(num_of_levels);
		std::vector<StateSet> result(num_of_levels);
		for (const State state : states) { result[(*this)[state]].insert(state); }
		return result;
	}

	/**
	 * @brief Get the next level that should follow after @p level.
	 * @param level The current level.
	 * @return The next level.
	 */
	Level next_level_after(const Level level) const { return (level + 1) % static_cast<Level>(num_of_levels); }

	/**
	 * @brief Get the minimal level for the states in @p states.
	 *
	 * "Minimal level" is defined as the level with the lowest numerical value, i.e., `0 < 1 < 2 < ... <
	 * num_of_levels-1`. "Minimal" often relates to the current states ("What is the current state with minimal level?")
	 */
	std::optional<Level>
		get_minimal_level_of(const StateSet& states, Ordering::Compare levels_ordering = Ordering::Minimal) const;

	/**
	 * @brief Get the minimal next level for the states in @p states.
	 *
	 * "Minimal next level" is defined as the minimal level in the next transition (that may follow another level),
	 *  i.e., `1 < 2 < ... < num_of_levels-1 < 0`.
	 * "Minimal next" relates to the next target states ("What is the next minimal level to target in a transition?").
	 */
	std::optional<Level> get_minimal_next_level_of(const StateSet& states) const;

	/**
	 * @brief Check whether a transition can be made from a state with level @p source_level to a state with level
	 *  @p target_level.
	 *
	 * A transition can be made if the target level is higher than the source level, or we can always jump to a state
	 *  with level 0.
	 *
	 * @param[in] source_level Level of the source state.
	 * @param[in] target_level Level of the target state.
	 * @return @c true if the transition can be made, @c false otherwise.
	 */
	static bool can_follow(Level source_level, Level target_level);

	/**
	 * @brief Check whether a transition can be made from @p source to @p target.
	 *
	 * A transition can be made if the level of @p target is higher than the level of @p source, or if the level of
	 *  @p target is 0.
	 *
	 * @param[in] source Source state.
	 * @param[in] target Target state.
	 * @return @c true if the transition can be made, @c false otherwise.
	 */
	bool can_follow_for_states(State source, State target) const;

	std::optional<size_t> num_of_levels_used() const { return num_of_levels_of(*this); }

	static std::optional<size_t> num_of_levels_of(const Levels& levels) {
		if (levels.empty()) { return std::nullopt; }
		return std::ranges::max(levels) + 1;
	}
	static std::optional<size_t> num_of_levels_of(const std::vector<Level>& levels) {
		if (levels.empty()) { return std::nullopt; }
		return std::ranges::max(levels) + 1;
	}
	static std::optional<size_t> num_of_levels_of(const std::initializer_list<Level> levels) {
		if (levels.size() == 0) { return std::nullopt; }
		return std::ranges::max(levels) + 1;
	}

  private:
	bool check_levels_in_range_() const {
		return std::ranges::all_of(*this, [&](const Level level) { return level < num_of_levels; });
	}
};

} // namespace mata::nft

#endif
