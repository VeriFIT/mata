/** @file
 * @brief The depth-2 relation (state, symbol, StateSet) shipped with the library, and automata built on it.
 */

#ifndef MATA_RELATION_HH
#define MATA_RELATION_HH

#include <algorithm>
#include <compare>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <format>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <ostream>
#include <ranges>
#include <set>
#include <span>
#include <string>
#include <tuple>
#include <type_traits>
#include <utility>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/core/automaton.hh"
#include "mata/core/delta.hh"
#include "mata/types.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/compiler.hh"
#include "mata/utils/detail/owned.hh"
#include "mata/utils/ord-vector.hh"

namespace mata {

/// @name Concrete types of the depth-2 relation
/// @note Classes rather than aliases of the generic templates, so that diagnostics and IDEs name them as written here.
///@{
/**
 * @brief A transition (source, symbol, target).
 *
 * Built from all three fields or none, so that a forgotten target does not become state 0.
 */
struct Transition {
	State source{}; ///< Source state.
	Symbol symbol{}; ///< Transition symbol.
	State target{}; ///< Target state.

	Transition() = default;
	Transition(const State source, const Symbol symbol, const State target)
		: source{source},
		  symbol{symbol},
		  target{target} {}

	auto operator<=>(const Transition&) const = default;

	/**
	 * @brief Get the parts of @p t as a tuple.
	 *
	 * @param t Transition to get the parts of.
	 * @return A tuple (source, symbol, target) of @p t.
	 */
	static std::tuple<State, Symbol, State> parts(const Transition& t) noexcept {
		return {t.source, t.symbol, t.target};
	}

	std::string to_string() const;
};

/// Defines how @c Delta builds its transitions.
struct TransitionTraits {
	using Type = Transition;
	static Transition make(const State source, const Symbol symbol, const State target) {
		return Transition{source, symbol, target};
	}
};

/// A move out of the depth-2 relation: a symbol and one target state.
struct Move {
	Symbol symbol; ///< Symbol of the move.
	State target; ///< Target state of the move.

	bool operator==(const Move&) const = default;
};

/**
 * @brief Target states keyed by symbols.
 *
 * An entry in a relation is read-only. @see StatePost and Delta for the members that change one.
 */
class SymbolPost {
  public:
	/// @name Post protocol
	/// @see mata::posts::PostEntryLike.
	///@{
	using Key = Symbol; ///< What this entry is keyed by.
	using Nested = SmallStateSet; ///< The targets under this key.
	using Target = State; ///< The target type.
	using MoveType = Move; ///< What iterating the moves of a post of these entries yields.

	const Symbol& key() const { return symbol; }
	const SmallStateSet& nested() const { return targets; }
	SmallStateSet& nested() { return targets; }
	///@}

	/// The targets have room for the symbol, so that an entry takes 16 bytes. The struct starts with the same members
	///  as the targets and names the symbol among them.
	MATA_EXTENSION union {
		SmallStateSet targets; ///< Targets of the post.
		struct {
			std::uint8_t unused_0_;
			std::uint8_t unused_1_;
			Symbol symbol; ///< Symbol of the post.
		};
	};

	SymbolPost() : targets{} {}
	explicit SymbolPost(const Symbol symbol) : targets{} { this->targets.symbol_ = symbol; }

	/**
	 * @brief Create a post with a single target.
	 *
	 * @param symbol Symbol of the post.
	 * @param target Target of the post.
	 */
	SymbolPost(const Symbol symbol, const State target) : targets(target) { this->targets.symbol_ = symbol; }

	/**
	 * @brief Create a post with multiple targets.
	 *
	 * @param symbol Symbol of the post.
	 * @param targets Targets of the post, sorted and free of duplicates.
	 */
	SymbolPost(const Symbol symbol, const std::span<const State> targets) : targets(targets) {
		this->targets.symbol_ = symbol;
	}

	/// @copydoc SymbolPost(Symbol, std::span<const State>)
	SymbolPost(const Symbol symbol, SmallStateSet targets) : targets{std::move(targets)} {
		this->targets.symbol_ = symbol;
	}

	SymbolPost(const SymbolPost& other) : SymbolPost{other.symbol, other.targets} {}
	/// Leaves @p other without targets.
	SymbolPost(SymbolPost&& other) noexcept : targets{std::move(other.targets)} { targets.symbol_ = other.symbol; }
	SymbolPost& operator=(const SymbolPost& other) {
		targets = other.targets;
		targets.symbol_ = other.symbol;
		return *this;
	}
	/// Leaves @p other without targets.
	SymbolPost& operator=(SymbolPost&& other) noexcept {
		targets = std::move(other.targets);
		targets.symbol_ = other.symbol;
		return *this;
	}
	~SymbolPost() { targets.~SmallStateSet(); }

	/// Compares the symbols only.
	std::weak_ordering operator<=>(const SymbolPost& other) const { return symbol <=> other.symbol; }
	bool operator==(const SymbolPost& other) const { return symbol == other.symbol; }

	SmallStateSet::const_iterator begin() const { return targets.begin(); }
	SmallStateSet::const_iterator end() const { return targets.end(); }
	SmallStateSet::const_iterator cbegin() const { return targets.begin(); }
	SmallStateSet::const_iterator cend() const { return targets.end(); }
	bool empty() const { return targets.empty(); }

	/// @name Target set
	///@{
	size_t count(const State state) const { return targets.count(state); }
	size_t num_of_targets() const { return targets.size(); }
	SmallStateSet::const_iterator find(const State state) const { return targets.find(state); }
	/// Is @p target among the targets of this entry?
	bool has_target(const State target) const { return targets.contains(target); }
	std::span<const State> target_span() const { return targets.span(); }

	/// Apply @p fn to every target of this entry.
	template <typename Fn> void for_each_target(Fn&& fn) const {
		for (const State target : targets) { fn(target); }
	}

	/// @return Whether @p state was inserted.
	bool insert(const State state) { return targets.insert(state).second; }
	void insert(const SmallStateSet& states) { targets.insert(states.span()); }
	/// Insert the sorted, duplicate-free @p states, such as a @c StateSet or another entry's targets.
	/// @return Number of states inserted.
	size_t insert(std::span<const State> states);
	/// Append @p state, which has to be larger than all targets.
	void push_back(const State state) { targets.push_back(state); }
	/// @copydoc push_back()
	const State& emplace_back(const State state) { return targets.emplace_back(state); }
	/// @return Whether @p state was erased.
	bool erase(const State state) { return targets.erase(state) != 0; }
	///@}

	/// @name Structured bindings
	/// `auto& [symbol, targets] = entry`.
	///@{
// Sphinx cannot parse an explicit object parameter, so Doxygen sees the call-site form.
#ifdef BUILDING_DOX
	template <std::size_t I> const auto& get() const;
#else
	template <std::size_t I, typename Self> auto&& get(this Self&& self) {
		static_assert(I < 2);
		if constexpr (I == 0) {
			return std::forward_like<Self>(self.symbol);
		} else {
			return std::forward_like<Self>(self.targets);
		}
	}
#endif
	///@}
};

/**
 * @brief Symbol posts keyed by states: the transitions from one state, sorted by their symbol.
 *
 * The symbol posts are read in place, and they change only through the members of this class. Any of these invalidates
 *  the iterators.
 */
class StatePost : utils::detail::Owned<StatePost, utils::detail::List<SymbolPost>>,
				  public posts::PostReads<StatePost, SymbolPost, ReservedKeys<Symbol>> {
	friend Owned;

  public:
	using value_type = SymbolPost;
	using size_type = size_t;
	using difference_type = std::ptrdiff_t;
	using reference = const SymbolPost&;
	using const_reference = const SymbolPost&;
	using const_iterator = const SymbolPost*;
	using iterator = const_iterator;
	using VectorType = std::vector<SymbolPost>; ///< What @c to_vector() returns.

	StatePost() = default;
	explicit StatePost(const SymbolPost& symbol_post) { push_back(symbol_post); }
	/// Of the symbol posts with the same symbol, one is kept.
	StatePost(const std::initializer_list<SymbolPost> symbol_posts)
		: StatePost{std::vector<SymbolPost>{symbol_posts}} {}
	/// @copydoc StatePost(std::initializer_list<SymbolPost>)
	explicit StatePost(std::vector<SymbolPost> symbol_posts);
	/// Adopt @p symbol_posts as they are; they have to be sorted and free of duplicates already.
	StatePost(utils::sorted_unique_t /*tag*/, std::vector<SymbolPost>&& symbol_posts) { append_(symbol_posts); }
	/// @copydoc StatePost(std::initializer_list<SymbolPost>)
	template <std::input_iterator Iterator>
	explicit StatePost(const Iterator first, const Iterator last) : StatePost{std::vector<SymbolPost>(first, last)} {}
	/// @copydoc StatePost(std::initializer_list<SymbolPost>)
	template <std::ranges::input_range Range>
		requires std::convertible_to<std::ranges::range_reference_t<Range>, SymbolPost> &&
				 (!std::same_as<std::remove_cvref_t<Range>, StatePost>) &&
				 (!std::same_as<std::remove_cvref_t<Range>, std::vector<SymbolPost>>)
	explicit StatePost(Range&& symbol_posts) {
		for (auto&& symbol_post : symbol_posts) { insert(std::forward<decltype(symbol_post)>(symbol_post)); }
	}

	const_iterator begin() const { return owned_.begin(); }
	const_iterator end() const { return owned_.end(); }
	const_iterator cbegin() const { return begin(); }
	const_iterator cend() const { return end(); }
	size_t size() const { return owned_.size(); }
	bool empty() const { return size() == 0; }
	const SymbolPost& front() const { return *begin(); }
	const SymbolPost& back() const { return *std::prev(end()); }
	/// A copy of the symbol posts.
	std::vector<SymbolPost> to_vector() const { return {begin(), end()}; }

	using PostReads::find;
	/// The symbol post with the symbol of @p symbol_post, or end() if there is none.
	const_iterator find(const SymbolPost& symbol_post) const { return find(symbol_post.symbol); }

	using PostReads::get_successors; ///< The keyed one, which returns the targets under a symbol without a copy.
	/**
	 * @brief Get the successors over every symbol.
	 *
	 * A @c StateSet, the set the automata work with, rather than the generic post's @c SmallStateSet, which does not
	 *  convert to one implicitly.
	 * @return The successors over every symbol.
	 */
	StateSet get_successors() const {
		std::vector<State> successors{};
		utils::unite_sorted(*this, successors, &SymbolPost::targets);
		return StateSet{std::move(successors)};
	}

	/// Insert @p symbol_post unless there is one with its symbol.
	/// @return The symbol post with this symbol and whether it was inserted.
	std::pair<iterator, bool> insert(const SymbolPost& symbol_post) { return insert(SymbolPost{symbol_post}); }
	/// @copydoc insert(const SymbolPost&)
	std::pair<iterator, bool> insert(SymbolPost&& symbol_post);
	/// The same as @c insert(const SymbolPost&), faster if the place of @p symbol_post is just before @p position.
	std::pair<iterator, bool> insert(iterator position, const SymbolPost& symbol_post);
	/// Insert those of the sorted, duplicate-free @p symbol_posts whose symbols are not there.
	/// @return True iff there was such a symbol post.
	bool insert(std::span<const SymbolPost> symbol_posts);
	/// Construct a symbol post from @p args and insert it. @see insert().
	template <typename... Args> std::pair<iterator, bool> emplace(Args&&... args) {
		return insert(construct_(std::forward<Args>(args)...));
	}

	/// Append @p symbol_post without restoring the order. Its symbol has to be larger than all others before anything
	///  is looked up.
	const SymbolPost& push_back(const SymbolPost& symbol_post) { return push_back(SymbolPost{symbol_post}); }
	/// @copydoc push_back(const SymbolPost&)
	const SymbolPost& push_back(SymbolPost&& symbol_post) {
		insert_(size(), symbol_post);
		return back();
	}
	/// Append a symbol post constructed from @p args. @see push_back().
	template <typename... Args> const SymbolPost& emplace_back(Args&&... args) {
		return push_back(construct_(std::forward<Args>(args)...));
	}

	iterator erase(const const_iterator position) { return erase(position, position + 1); }
	iterator erase(const const_iterator first, const const_iterator last) {
		return erase_(static_cast<size_t>(first - begin()), static_cast<size_t>(last - begin()));
	}
	/// Erase the symbol post with the symbol of @p symbol_post.
	/// @return The number of erased symbol posts.
	size_t erase(const SymbolPost& symbol_post);
	/// Erase the symbol posts for which @p should_erase holds.
	/// @return The number of erased symbol posts.
	template <typename Predicate> size_t erase_if(Predicate&& should_erase) {
		const size_t old_size{size()};
		for (size_t index{old_size}; index > 0; --index) {
			if (should_erase(begin()[index - 1])) { erase(begin() + index - 1); }
		}
		return old_size - size();
	}
	/// Erase the symbol posts for which @p is_staying does not hold.
	template <typename Predicate> void filter(Predicate&& is_staying) {
		erase_if([&](const SymbolPost& symbol_post) { return !is_staying(symbol_post); });
	}
	void pop_back() { erase_(size() - 1, size()); }
	void clear() { erase_(0, size()); }
	void reserve(size_t capacity);

  private:
	/// Construct a symbol post in a system header, so that a character is a symbol without a warning about its sign.
	template <typename... Args> static SymbolPost construct_(Args&&... args) {
		return std::make_from_tuple<SymbolPost>(std::forward_as_tuple(std::forward<Args>(args)...));
	}

	/// Move @p symbol_post to the index @p index.
	iterator insert_(size_t index, SymbolPost& symbol_post);
	/// Move @p symbol_posts, which are sorted and larger than all others, to the end.
	void append_(std::span<SymbolPost> symbol_posts);
	/// Erase the symbol posts with the indices from @p first to before @p last.
	/// @return An iterator to the one after them.
	iterator erase_(size_t first, size_t last);
};
///@}

} // namespace mata.

/// @name Hashing, formatting and structured bindings of the concrete types
///@{
template <> struct std::hash<mata::Transition> {
	size_t operator()(const mata::Transition& t) const noexcept { return mata::posts::hash_of(t); }
};
template <> struct std::formatter<mata::Transition> {
	constexpr auto parse(std::format_parse_context& ctx) {
		auto it = ctx.begin();
		if (it != ctx.end() && *it != '}') { throw std::format_error("a transition takes no format spec"); }
		return it;
	}
	template <typename Ctx> auto format(const mata::Transition& t, Ctx& ctx) const {
		return mata::posts::format_parts(ctx.out(), t);
	}
};
template <> struct std::tuple_size<mata::SymbolPost> : std::integral_constant<std::size_t, 2> {};
template <> struct std::tuple_element<0, mata::SymbolPost> {
	using type = mata::Symbol;
};
template <> struct std::tuple_element<1, mata::SymbolPost> {
	using type = mata::SmallStateSet;
};
///@}

namespace mata {

inline std::string Transition::to_string() const { return std::format("{}", *this); }

/// Prints @p transition as `(source, symbol, target)`.
inline std::ostream& operator<<(std::ostream& os, const Transition& transition) {
	return os << std::format("{}", transition);
}

/// @name Layout checks
///@{
static_assert(std::is_nothrow_move_constructible_v<SymbolPost> && std::is_nothrow_move_assignable_v<SymbolPost>);
static_assert(std::is_nothrow_move_constructible_v<StatePost> && std::is_nothrow_move_assignable_v<StatePost>);
static_assert(std::is_trivially_copyable_v<Transition> && sizeof(Transition) == 3 * sizeof(State));
static_assert(std::is_trivially_copyable_v<Move> && sizeof(Move) == sizeof(posts::Move<Symbol, State>));
///@}

/**
 * @brief The depth-2 relation: (state, symbol, StateSet).
 *
 * The state posts are read in place. They change only through the members of this class and of @c StatePost, and any of
 *  these invalidates the iterators and references into the relation.
 */
class Delta : utils::detail::Owned<Delta, utils::detail::RelationMembers<StatePost>>,
			  public posts::DeltaReads<Delta, StatePost, TransitionTraits> {
	friend Owned;

  public:
	Delta() = default;
	/// A relation with the states below @p num_of_states and no transitions.
	explicit Delta(const size_t num_of_states) { allocate(num_of_states); }

	/// A constant returned when a state post is requested for a source that has no allocated post.
	inline static const StatePost empty_state_post{};

	/**
	 * @brief Get constant reference to the state post of @p source.
	 *
	 * If we try to access a state post of a @p source which is present in the automaton as an initial/final state,
	 *  yet does not have allocated space in the relation, an @c empty_post is returned. Hence, the function has no side
	 *  effects (no allocation is performed and iterators remain valid).
	 *
	 * @param source Source state of a state post to access.
	 * @return State post of @p source.
	 */
	const StatePost& state_post(const mata::State source) const {
		return source < num_of_states() ? begin()[source] : empty_state_post;
	}

	/**
	 * @brief Get a reference to the state post of @p source for edits.
	 *
	 * BEWARE, IT HAS A SIDE EFFECT.
	 * If we try to access a state post of a @p source which is present in the automaton as an initial/final state,
	 *  yet does not have allocated space in the relation, a new state post for @p source will be allocated along with
	 *  all state posts for all previous states. This in turn may cause that the entire post data structure is
	 *  re-allocated. Iterators into the relation will get invalidated.
	 * The relation cannot see edits made through the reference, so the next query of the transition count recounts.
	 *  The reference may be used for edits only until that query: @c num_of_transitions(), @c empty(), or any
	 *  operation that may call them. Obtain the reference again after such a query.
	 * @param source Source state of a state post to access.
	 * @return State post of @p source.
	 */
	StatePost& mutable_state_post(mata::State source);

	using const_iterator = const StatePost*;
	const_iterator begin() const { return owned_.state_posts.begin(); }
	const_iterator end() const { return owned_.state_posts.end(); }
	const_iterator cbegin() const { return begin(); }
	const_iterator cend() const { return end(); }

	/// Number of states in the whole relation, including both source and target states.
	size_t num_of_states() const { return owned_.state_posts.size(); }

	/**
	 * @return Number of transitions in the relation.
	 *
	 * Constant time, except the first call after an edit the relation cannot see (see @c mutable_state_post()),
	 *  which recounts once. Like every const query, it may run concurrently with other const queries.
	 */
	size_t num_of_transitions() const;

	/**
	 * @brief Check whether automaton contains no transitions.
	 *
	 * @return True if there are no transitions in the automaton, false otherwise.
	 * @note @c num_of_transitions() == 0, so as cheap as the count and never in disagreement with it.
	 */
	bool empty() const { return num_of_transitions() == 0; }

	/// @brief Whether every symbol post has exactly one target: the delta-level part of determinism. @c mata::Nfa and
	///  @c mata::Nft add their initial-state checks on top.
	bool has_unique_targets() const;

	/// Reserve space for @p num_of_states states in the relation.
	void reserve(size_t num_of_states);

	/**
	 * @brief Allocate state posts up to @p num_of_states states, creating empty posts for yet unallocated ones.
	 *
	 * @param[in] num_of_states Number of states in the relation to allocate state posts for, at least @c
	 * num_of_states().
	 */
	void allocate(size_t num_of_states);

	/// Remove all states and transitions.
	void clear();

	/// Append a state post built from @p args. The returned reference may be used for edits under the same rule as
	///  @c mutable_state_post().
	template <typename... Args> StatePost& emplace_back(Args&&... args) {
		StatePost state_post(std::forward<Args>(args)...);
		return mutable_state_post(to_state(num_of_states())) = std::move(state_post);
	}

	/**
	 * @brief Append post vector to the delta.
	 *
	 * @param post_vector Vector of posts to be appended.
	 */
	void append(const std::vector<StatePost>& post_vector) {
		for (const StatePost& state_post : post_vector) { emplace_back(state_post); }
	}

	/**
	 * @brief Defragment the delta.
	 *
	 * This function removes all state posts which are not in @p is_staying and
	 *  renames the remaining state posts according to @p renaming.
	 *
	 * @param[in] is_staying Boolean vector indicating which states are staying in the relation.
	 * @param[in] renaming Vector of states to rename the remaining state posts to.
	 * @return Self with defragmented delta.
	 */
	Delta& defragment(const BoolVector& is_staying, const std::vector<mata::State>& renaming);

	/**
	 * @brief Resize the delta to fit the given @p states.
	 *
	 * @tparam States A variadic parameter pack of states to resize the delta for.
	 * @param states States to resize the delta for.
	 */
	template <typename... States>
		requires utils::AllOfType<mata::State, States...>
	Delta& resize_for_states(States... states) {
		if constexpr (sizeof...(states) > 0) {
			if (const mata::State max_state{std::max({static_cast<mata::State>(states)...})};
				max_state >= num_of_states()) {
				allocate(num_of_states_for(max_state));
			}
		}
		return *this;
	}

	/**
	 * @brief Compare @c this with @p other for equality.
	 *
	 * @note Trailing states without transitions do not matter.
	 * @param other The relation to compare with.
	 * @return True if both relations have the same transitions, false otherwise.
	 */
	bool operator==(const Delta& other) const;

	/// @name Transitions
	///@{
	/**
	 * @brief Add a transition from @p source over @p symbol to @p target.
	 *
	 * @param source Source state of the transition.
	 * @param symbol Symbol of the transition.
	 * @param target Target of the transition.
	 */
	void add(mata::State source, mata::Symbol symbol, mata::State target);

	/**
	 * @brief Add a transition from @p source over @p symbol to every one of @p targets.
	 *
	 * @param source Source state of the transition.
	 * @param symbol Symbol of the transition.
	 * @param targets Set of targets of the transition.
	 */
	void add(const mata::State source, const mata::Symbol symbol, const mata::StateSet& targets) {
		add(source, symbol, std::span<const mata::State>{targets.begin(), targets.end()});
	}

	/**
	 * @brief Add a transition from @p source over @p symbol to every one of the sorted, duplicate-free @p targets.
	 *
	 * One sorted merge into the targets of @p symbol, instead of a search and a shift per target.
	 */
	void add(mata::State source, mata::Symbol symbol, std::span<const mata::State> targets);

	/// Add every transition of @p symbol_post from @p source, merging it into an existing post of its symbol.
	void add(mata::State source, SymbolPost&& symbol_post);

	/**
	 * @brief Add all @p transitions at once.
	 *
	 * A relation without transitions is built anew in linear time (bucketed by source); otherwise the transitions are
	 *  sorted and added one (source, symbol) run at a time.
	 */
	void add(std::vector<Transition>&& transitions);

	/**
	 * @brief Add the transition @p transition.
	 *
	 * @param transition Transition to add.
	 */
	void add(const Transition& transition) { add(transition.source, transition.symbol, transition.target); }

	/**
	 * @brief Remove the transition from @p source over @p symbol to @p target.
	 *
	 * @param source Source state of the transition.
	 * @param symbol Symbol of the transition.
	 * @param target Target of the transition.
	 * @return Whether the transition was in the relation. Unlike the generic relation's @c remove(), a missing
	 *  transition does not throw.
	 */
	bool remove(mata::State source, mata::Symbol symbol, mata::State target);

	/**
	 * @brief Remove the transition @p transition.
	 *
	 * @param transition Transition to remove.
	 * @return Whether the transition was in the relation; a missing transition does not throw.
	 */
	bool remove(const Transition& transition) {
		return remove(transition.source, transition.symbol, transition.target);
	}

	/**
	 * @brief Check whether the relation contains the transition from @p source over @p symbol to @p target.
	 *
	 * @param source Source state of the transition.
	 * @param symbol Symbol of the transition.
	 * @param target Target of the transition.
	 * @return True if the relation contains the transition, false otherwise.
	 */
	bool contains(const mata::State source, const mata::Symbol symbol, const mata::State target) const {
		return state_post(source).get_successors(symbol).contains(target);
	}

	/**
	 * @brief Check whether the relation contains the transition @p transition.
	 *
	 * @param transition Transition to look for.
	 * @return True if the relation contains the transition, false otherwise.
	 */
	bool contains(const Transition& transition) const {
		return contains(transition.source, transition.symbol, transition.target);
	}
	///@}

	/// @name Key members as symbols
	/// For this relation a key is a symbol, so the protected key members are exported under the symbol names.
	///@{
	/**
	 * @brief Expand @p target_alphabet by the symbols used on the transitions.
	 *
	 * The already existing symbols of @p target_alphabet are not overwritten.
	 *
	 * @param target_alphabet Alphabet to expand.
	 */
	template <ExtensibleAlphabet A>
		requires std::same_as<typename A::Symbol, mata::Symbol>
	void add_symbols_to(A& target_alphabet) const {
		add_keys_to(target_alphabet, get_used_symbols());
	}

	/**
	 * @brief Append the state posts of @p other with every state shifted by @p offset.
	 *
	 * The states of @c this below @p offset are kept (and added as empty when missing); @p other's state @c q becomes
	 *  @c q + @p offset. Throws @c std::overflow_error when the shifted states do not fit in @c State.
	 * @pre @p offset is at least @c num_of_states(). A smaller one would put @p other's posts at
	 *  @c num_of_states() + @c q, but shift their targets by only @p offset.
	 */
	Delta& append_shifted(const Delta& other, mata::State offset);
	/// @copydoc append_shifted(const Delta&, mata::State)
	Delta& append_shifted(Delta&& other, mata::State offset);

	/**
	 * @brief The reverted relation over (at least) @p num_of_states states.
	 *
	 * A counting sort over the predecessor lists: linear in the transitions, plus sorting each state's incoming
	 *  (symbol, source) pairs.
	 */
	[[nodiscard]] Delta reverted(size_t num_of_states) const;

	/// The epsilon closure of @p states over @p epsilons, using the buffers of @p workspace.
	StateSet epsilon_closure(
		const StateSet& states, const std::vector<mata::Symbol>& epsilons, PostWorkspace& workspace
	) const;

	/**
	 * @brief The successors of @p states over @p symbol, with the epsilon closures of @p epsilon_closure_opt over
	 *  @p epsilons, using the buffers of @p workspace.
	 */
	StateSet post(
		const StateSet& states,
		mata::Symbol symbol,
		EpsilonClosureOpt epsilon_closure_opt,
		const std::vector<mata::Symbol>& epsilons,
		PostWorkspace& workspace
	) const;

	/// The same as @c post().
	StateSet post_adopt_buffer(
		const StateSet& states,
		const mata::Symbol symbol,
		const EpsilonClosureOpt epsilon_closure_opt,
		const std::vector<mata::Symbol>& epsilons,
		PostWorkspace& workspace
	) const {
		return post(states, symbol, epsilon_closure_opt, epsilons, workspace);
	}

	/**
	 * @brief Get the successors of @p state over every symbol.
	 *
	 * @param state State whose successors to get.
	 * @return The successors of @p state over every symbol.
	 */
	StateSet get_successors(const mata::State state) const { return state_post(state).get_successors(); }

	/**
	 * @brief Get the successors of @p state over @p symbol.
	 *
	 * @param state State whose successors to get.
	 * @param symbol Symbol over which to get the successors.
	 * @return The successors.
	 */
	const SmallStateSet& get_successors(const mata::State state, const mata::Symbol symbol) const {
		return DeltaReads::get_successors(state, symbol);
	}

	/**
	 * @brief Get the successors of @p state over @p symbol, with the epsilon closures of @p epsilon_closure_opt.
	 *
	 * @param state State whose successors to get.
	 * @param symbol Symbol over which to get the successors.
	 * @param epsilon_closure_opt Epsilon closure option. Perform epsilon closure before and/or after the post
	 * operation.
	 * @return The successors.
	 */
	StateSet get_successors(mata::State state, mata::Symbol symbol, EpsilonClosureOpt epsilon_closure_opt) const;

	/**
	 * @brief Get the symbols used on the transitions.
	 *
	 * They do not have to equal the symbols of the alphabet used by the automaton.
	 *
	 * @return The used symbols, ordered.
	 */
	utils::OrdVector<mata::Symbol> get_used_symbols() const;

	/**
	 * @brief Get the symbols used on the transitions.
	 *
	 * @return The used symbols, ordered.
	 */
	utils::OrdVector<mata::Symbol> get_used_symbols_vec() const { return DeltaReads::get_used_keys_vec(); }

	/**
	 * @brief Get the symbols used on the transitions.
	 *
	 * @return The used symbols, as a @c std::set.
	 */
	std::set<mata::Symbol> get_used_symbols_set() const { return DeltaReads::get_used_keys_set(); }

	/**
	 * @brief Get the symbols used on the transitions.
	 *
	 * @return The used symbols, as a sparse set.
	 */
	utils::SparseSet<mata::Symbol> get_used_symbols_sps() const { return DeltaReads::get_used_keys_sps(); }

	/**
	 * @brief Get the symbols used on the transitions.
	 *
	 * @note Indexed by symbol, so it allocates up to the greatest symbol used, epsilons included.
	 *
	 * @return A bit vector, true at every used symbol.
	 */
	std::vector<bool> get_used_symbols_bv() const { return DeltaReads::get_used_keys_bv(); }

	/**
	 * @brief Get the symbols used on the transitions.
	 *
	 * @note Indexed by symbol, so it allocates up to the greatest symbol used, epsilons included.
	 *
	 * @return A @c BoolVector, true at every used symbol.
	 */
	BoolVector get_used_symbols_chv() const { return DeltaReads::get_used_keys_chv(); }

	/**
	 * @brief Get the greatest symbol used on the transitions, epsilons included.
	 *
	 * @return The greatest symbol used, or zero when there are no transitions.
	 */
	mata::Symbol get_max_symbol() const { return DeltaReads::get_max_key().value_or(0); }
	///@}
};

/**
 * @brief Builds a @c Delta in its final form from transitions given in order: sources, then symbols of a source, then
 *  targets of a symbol, each strictly increasing.
 *
 * Every symbol post is created once with exact capacity, instead of being grown target by target.
 *
 * The builder is the generic @c posts::DeltaBuilder over this relation; @see @c mata::posts::DeltaBuilder.
 */
using DeltaBuilder = posts::DeltaBuilder<mata::Delta>;

/**
 * @brief Defragment @p delta, keeping its concrete type. @see mata::posts::defragment.
 *
 * @param[in] delta Relation to defragment.
 * @param[in] is_staying Boolean vector indicating which states are staying in the relation.
 * @param[in] renaming Vector of states to rename the remaining state posts to.
 * @return The defragmented relation.
 */
inline Delta defragment(const Delta& delta, const BoolVector& is_staying, const std::vector<State>& renaming) {
	Delta defragmented{delta};
	defragmented.defragment(is_staying, renaming);
	return defragmented;
}

using SuccessorCursor = posts::SuccessorCursor<StatePost>; ///< The successor cursor of @c Delta.

/// The automaton every NFA and NFT derives from: @c mata::AutomatonBase over @c Delta.
///  A plain alias, so @c Nfa and @c Nft derive from a name and stay non-template classes.
using Automaton = AutomatonBase<Delta>;
/// A vector of automata moves them when it grows, and copies them instead if moving may throw.
static_assert(std::is_nothrow_move_constructible_v<Automaton> && std::is_nothrow_move_assignable_v<Automaton>);

/// @name Contract checks
/// @c Delta must satisfy the contract the generic algorithms are written against.
///@{
static_assert(posts::relation_contract_holds<Delta>());
static_assert(
	std::integral<Delta::Key<0>>,
	"the depth-2 relation is keyed by symbols, so the symbol forwarders and the indexed key members must exist."
);
/// @c mata::EPSILON, written at call sites, and the epsilon the relation's members default to must be one value.
static_assert(
	Delta::Reserved<0>::min_epsilon == EPSILON, "mata::EPSILON and the relation's own epsilon must be the same value."
);
/// @c Nfa and @c Nft hold an @c Alphabet beside the relation: its symbols are the relation's keys.
static_assert(
	std::same_as<Delta::Key<0>, Alphabet::Symbol>, "the relation's keys and mata::Alphabet's symbols must be one type."
);
/// @c Nfa and @c Nft name the automaton's types themselves. They must be the ones the automaton uses.
static_assert(std::same_as<Automaton::State, State> && std::same_as<Automaton::StateSet, StateSet>);
/// The keyed members take a target state by value.
static_assert(
	std::is_same_v<Delta::TargetArg, const State>,
	"the shipped relation must take its targets by value; see mata::utils::ArgOf."
);
///@}

} // namespace mata.

/// @name Members of the shipped automaton that are written in Rust, instead of the generic ones.
///@{
template <>
mata::BoolVector mata::AutomatonBase<mata::Delta>::reachable_states_(
	const mata::utils::SparseSet<mata::State>& initial_states
) const;
template <> mata::StateSet mata::AutomatonBase<mata::Delta>::get_terminating_states() const;
template <>
mata::BoolVector mata::AutomatonBase<mata::Delta>::get_useful_states(
	std::optional<std::reference_wrapper<const mata::utils::SparseSet<mata::State>>> initial_states,
	std::optional<std::reference_wrapper<const mata::utils::SparseSet<mata::State>>> final_states
) const;
template <> std::vector<mata::State> mata::AutomatonBase<mata::Delta>::distances_from_initial() const;
template <> std::vector<mata::State> mata::AutomatonBase<mata::Delta>::distances_to_final() const;
template <> bool mata::AutomatonBase<mata::Delta>::find_accepting_path_(std::vector<mata::State>& path) const;
template <> bool mata::AutomatonBase<mata::Delta>::has_no_accepting_path() const;
template <> bool mata::AutomatonBase<mata::Delta>::is_acyclic() const;
///@}

namespace mata {
/// Instantiated once, in `src/relation.cc`, instead of in every translation unit including this header.
extern template class posts::PostReads<StatePost, SymbolPost, ReservedKeys<Symbol>>;
extern template class posts::PostMoves<StatePost>;
extern template class posts::DeltaReads<Delta, StatePost, TransitionTraits>;
extern template class posts::DeltaTransitions<Delta>;
extern template class AutomatonBase<Delta>;
} // namespace mata.

#endif // MATA_RELATION_HH
