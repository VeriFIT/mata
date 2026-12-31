/** @file
 * @brief The transition relation of interval NFAs: per state, disjoint, sorted and maximal symbol intervals.
 */

#ifndef MATA_NFAINTV_DELTA_HH
#define MATA_NFAINTV_DELTA_HH

#include "mata/core/automaton.hh"
#include "mata/nfaintv/types.hh"
#include "mata/utils/compiler.hh"
#include "mata/utils/detail/owned.hh"
#include "mata/utils/sparse-set.hh"
#include "mata/utils/utils.hh"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <iterator>
#include <optional>
#include <span>
#include <utility>
#include <vector>

namespace mata::nfaintv {

namespace internal {
/// Can an entry ending at @p hi absorb one starting at @p lo? Only if they touch and @p lo is not an explicit
///  special label (@c EPSILON or @c DONT_CARE), which must not be swallowed by an ordinary neighbouring interval.
constexpr bool touches(const Symbol hi, const uint64_t lo) {
	return uint64_t{hi} + 1 == lo && lo != EPSILON && lo != DONT_CARE;
}
} // namespace internal

/// An interval of symbols with its targets.
struct IntervalPostEntry {
	/// As in @c SymbolPost, the targets have room for the first symbol.
	MATA_EXTENSION union {
		Targets targets;
		struct {
			std::uint8_t unused_0_;
			std::uint8_t unused_1_;
			Symbol lo; ///< The first symbol.
		};
	};
	Symbol hi{}; ///< The last symbol.

	IntervalPostEntry() : targets{} {}
	IntervalPostEntry(const Interval interval, Targets targets) : targets{std::move(targets)}, hi{interval.hi} {
		this->targets.symbol_ = interval.lo;
	}
	IntervalPostEntry(const IntervalPostEntry& other) : IntervalPostEntry{other.interval(), other.targets} {}
	/// Leaves @p other without targets.
	IntervalPostEntry(IntervalPostEntry&& other) noexcept
		: IntervalPostEntry{other.interval(), std::move(other.targets)} {}
	IntervalPostEntry& operator=(const IntervalPostEntry& other) {
		if (this != &other) { *this = IntervalPostEntry{other}; }
		return *this;
	}
	/// Leaves @p other without targets.
	IntervalPostEntry& operator=(IntervalPostEntry&& other) noexcept {
		targets = std::move(other.targets);
		targets.symbol_ = other.lo;
		hi = other.hi;
		return *this;
	}
	~IntervalPostEntry() { targets.~Targets(); }

	Interval interval() const { return {lo, hi}; }
	bool operator==(const IntervalPostEntry& other) const {
		return lo == other.lo && hi == other.hi && targets == other.targets;
	}
};

/**
 * @brief The transitions leaving one state: intervals of symbols, each with its non-empty set of targets.
 *
 * Invariants, checked by @c check_invariants():
 * - every entry has targets and @c lo <= @c hi;
 * - entries are sorted and disjoint: the @c hi of an entry is below the @c lo of the next one;
 * - entries are maximal: two touching entries (@c hi + 1 == @c lo) have different targets.
 *
 * So a post has exactly one representation per transition function, and two posts are equal iff they map every
 *  symbol to the same targets.
 */
class IntervalPost : utils::detail::Owned<IntervalPost, utils::detail::List<IntervalPostEntry>> {
	friend Owned;

  public:
	using Entry = IntervalPostEntry;
	using const_iterator = const Entry*;

	IntervalPost() = default;

	std::span<const Entry> entries() const noexcept { return owned_; }
	const_iterator begin() const { return owned_.begin(); }
	const_iterator end() const { return owned_.end(); }
	size_t size() const { return owned_.size(); }
	bool empty() const { return size() == 0; }
	void reserve(size_t n);
	void clear();

	/// The targets of @p symbol, or @c nullptr when it has none.
	const Targets* find(Symbol symbol) const;

	/// Adds the transitions `symbol -> target` for every symbol of @p interval, splitting and merging entries.
	void add(Interval interval, State target);
	/// Removes the transitions `symbol -> target` for every symbol of @p interval, splitting and merging entries.
	void remove(Interval interval, State target);

	/**
	 * @brief Appends @p interval -> @p targets above every entry of the post, merging it with a touching entry
	 *  with equal targets. Building a post by appending in order keeps it maximal. Nothing changes without targets.
	 * @pre @p interval lies above the last entry.
	 * @throws std::invalid_argument For an interval with @c lo > @c hi or one joining ordinary symbols and @c EPSILON.
	 */
	void append(Interval interval, const Targets& targets);

	/// Adds @p offset to every target.
	void shift(State offset);

	bool check_invariants() const;

	bool operator==(const IntervalPost& other) const { return std::ranges::equal(entries(), other.entries()); }
};

/**
 * @brief Builds the canonical post of (interval, target) pairs added in any order, so it also unites posts.
 *
 * The pairs may overlap and repeat: n pairs cost O(n log n) plus the size of the result. One builder reuses its buffer
 *  across posts.
 */
class IntervalPostBuilder {
  public:
	void add(const Interval interval, const State target) {
		moves_.push_back({.interval = interval, .target = target});
	}
	void add(Interval interval, const Targets& targets);
	void add(const IntervalPost& post);
	bool empty() const { return moves_.empty(); }

	/**
	 * @brief The post mapping each symbol to the targets added for it. Leaves the builder empty.
	 * @throws std::invalid_argument For an interval with @c lo > @c hi or one joining ordinary symbols and @c EPSILON.
	 */
	IntervalPost build();

  private:
	std::vector<IntervalMove> moves_{};
};

/// A transition `source -[lo, hi]-> target`.
struct IntervalTransition {
	State source;
	Interval interval;
	State target;
	bool operator==(const IntervalTransition&) const = default;
	auto operator<=>(const IntervalTransition&) const = default;
};

/// The empty post returned for states beyond the allocated range; namespace-scope so there is no per-call guard.
inline const IntervalPost empty_post{};

/**
 * @brief The transition relation of @c NfaIntv: an @c IntervalPost per state. Satisfies @c mata::DeltaLike.
 *
 * Reading a state without a post gives the empty post, so the relation can be smaller than the automaton.
 */
class Delta : utils::detail::Owned<Delta, utils::detail::RelationMembers<IntervalPost>> {
	friend Owned;

  public:
	using State = mata::State;
	using Target = mata::State;
	using Entry = IntervalPost::Entry;

	static State state_of(const Target target) { return target; }

	Delta() = default;
	explicit Delta(const size_t num_of_states) { allocate(num_of_states); }

	size_t num_of_states() const { return owned_.state_posts.size(); }
	/// Makes room for states up to @p num_of_states - 1; never shrinks.
	void allocate(const size_t num_of_states) {
		if (num_of_states > this->num_of_states()) { grow_(num_of_states); }
	}
	void clear();

	const IntervalPost& operator[](const State source) const {
		return source < num_of_states() ? owned_.state_posts.begin()[source] : empty_post;
	}
	/// The post of @p source, which may be edited through the reference only until the next query of the relation: it
	///  cannot see these edits, so it forgets now what it remembers of its transitions.
	IntervalPost& mutable_post(State source);

	void add(State source, Interval interval, State target);
	void add(const IntervalTransition& transition) { add(transition.source, transition.interval, transition.target); }
	void remove(State source, Interval interval, State target);
	/// Is there the transition `source -symbol-> target`?
	bool contains(State source, Symbol symbol, State target) const;

	/// The number of (state, interval, target) triples.
	size_t num_of_transitions() const;
	/// The transitions, ordered by source, interval and target.
	std::vector<IntervalTransition> transitions() const;

	template <typename F> void for_each_successor(const State source, F&& f) const {
		for (const Entry& entry : (*this)[source].entries()) {
			for (const State target : entry.targets) { f(target); }
		}
	}

	/// Sweeps the targets of every entry of one post, by pointer into the relation.
	class Cursor {
	  public:
		class Iterator {
		  public:
			Iterator() = default;
			Iterator(const Entry* entry, const Entry* entry_end) : entry_{entry}, entry_end_{entry_end} { settle(); }
			const State& operator*() const { return *target_; }
			Iterator& operator++() {
				++target_;
				if (target_ == target_end_) {
					++entry_;
					settle();
				}
				return *this;
			}
			bool operator!=(std::default_sentinel_t) const { return entry_ != entry_end_; }
			bool operator==(std::default_sentinel_t) const { return entry_ == entry_end_; }
			bool operator==(const Iterator&) const = default;

		  private:
			void settle() {
				for (; entry_ != entry_end_; ++entry_) {
					if (!entry_->targets.empty()) {
						target_ = entry_->targets.begin();
						target_end_ = entry_->targets.end();
						return;
					}
				}
			}
			const Entry* entry_{nullptr};
			const Entry* entry_end_{nullptr};
			const State* target_{nullptr};
			const State* target_end_{nullptr};
		};

		explicit Cursor(const std::span<const Entry> entries) : entries_{entries} {}
		Iterator begin() const { return Iterator{entries_.data(), entries_.data() + entries_.size()}; }
		std::default_sentinel_t end() const { return {}; }

	  private:
		std::span<const Entry> entries_;
	};

	Cursor successor_cursor(const State source) const { return Cursor{(*this)[source].entries()}; }
	bool has_self_loop(State source) const;

	/// The transitions of @p other, with every state shifted by @p offset, as the posts of the states from @p offset.
	/// @pre The posts up to @p offset are empty or below it: @c num_of_states() <= @p offset.
	void append_shifted(const Delta& other, State offset);
	/// @copydoc append_shifted(const Delta&, State)
	void append_shifted(Delta&& other, State offset);

	/// The relation with every transition reversed, over at least @p num_of_states states.
	Delta reverted(size_t num_of_states) const;

	/// Keeps the staying states, renamed by the ascending @p renaming; transitions to leaving states are dropped.
	void defragment(const BoolVector& is_staying, const std::vector<State>& renaming);
	/// @copydoc defragment()
	Delta defragmented(const BoolVector& is_staying, const std::vector<State>& renaming) const;

	/// Drops the trailing posts after the last state with a transition or an incoming one, as
	///  @c mata::nfa::Nfa::remove_epsilon() does.
	void shrink_to_used();

	/// Equal iff every state maps every symbol to the same targets; trailing empty posts do not matter.
	bool operator==(const Delta& other) const;

  private:
	void grow_(size_t num_of_states);
};

} // namespace mata::nfaintv

/// @name Members of the automata over intervals that are written in Rust, instead of the generic ones.
///@{
template <>
mata::BoolVector mata::AutomatonBase<mata::nfaintv::Delta>::reachable_states_(
	const mata::utils::SparseSet<mata::State>& initial_states
) const;
template <> mata::StateSet mata::AutomatonBase<mata::nfaintv::Delta>::get_terminating_states() const;
template <>
mata::BoolVector mata::AutomatonBase<mata::nfaintv::Delta>::get_useful_states(
	std::optional<std::reference_wrapper<const mata::utils::SparseSet<mata::State>>> initial_states,
	std::optional<std::reference_wrapper<const mata::utils::SparseSet<mata::State>>> final_states
) const;
template <> std::vector<mata::State> mata::AutomatonBase<mata::nfaintv::Delta>::distances_from_initial() const;
template <> std::vector<mata::State> mata::AutomatonBase<mata::nfaintv::Delta>::distances_to_final() const;
template <> bool mata::AutomatonBase<mata::nfaintv::Delta>::find_accepting_path_(std::vector<mata::State>& path) const;
template <> bool mata::AutomatonBase<mata::nfaintv::Delta>::has_no_accepting_path() const;
template <> bool mata::AutomatonBase<mata::nfaintv::Delta>::is_acyclic() const;
///@}

namespace mata {
/// Instantiated once, in `src/nfaintv/nfaintv.cc`, instead of in every translation unit including this header.
extern template class AutomatonBase<nfaintv::Delta>;
} // namespace mata

#endif // MATA_NFAINTV_DELTA_HH
