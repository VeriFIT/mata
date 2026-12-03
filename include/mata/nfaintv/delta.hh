/** @file
 * @brief The transition relation of interval NFAs: per state, disjoint, sorted and maximal symbol intervals.
 */

#ifndef MATA_NFAINTV_DELTA_HH
#define MATA_NFAINTV_DELTA_HH

#include "mata/nfaintv/types.hh"
#include "mata/utils/utils.hh"

#include <cstddef>
#include <iterator>
#include <span>
#include <vector>

namespace mata::nfaintv {

namespace internal {
/// Can an entry ending at @p hi absorb one starting at @p lo? Only if they touch and @p lo is not an explicit
///  special label (@c EPSILON or @c DONT_CARE), which must not be swallowed by an ordinary neighbouring interval.
constexpr bool touches(const Symbol hi, const uint64_t lo) {
	return uint64_t{hi} + 1 == lo && lo != EPSILON && lo != DONT_CARE;
}
} // namespace internal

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
class IntervalPost {
  public:
	struct Entry {
		// As in mata::posts::PostEntryCore: the bounds fill the tail padding of the target set.
		[[no_unique_address]] Targets targets;
		Symbol lo{};
		Symbol hi{};

		Interval interval() const { return {lo, hi}; }
		bool operator==(const Entry&) const = default;
	};
	using const_iterator = std::vector<Entry>::const_iterator;

	IntervalPost() = default;

	std::span<const Entry> entries() const { return entries_; }
	const_iterator begin() const { return entries_.begin(); }
	const_iterator end() const { return entries_.end(); }
	size_t size() const { return entries_.size(); }
	bool empty() const { return entries_.empty(); }
	void reserve(const size_t n) { entries_.reserve(n); }
	void clear() { entries_.clear(); }

	/// The targets of @p symbol, or @c nullptr when it has none.
	const Targets* find(Symbol symbol) const;

	/// Adds the transitions `symbol -> target` for every symbol of @p interval, splitting and merging entries.
	void add(Interval interval, State target);
	/// Removes the transitions `symbol -> target` for every symbol of @p interval, splitting and merging entries.
	void remove(Interval interval, State target);

	/**
	 * @brief Appends @p interval -> @p targets above every entry of the post, merging it with a touching entry
	 *  with equal targets. Building a post by appending in order keeps it maximal.
	 * @pre @p interval lies above the last entry and @p targets is non-empty.
	 */
	void append(const Interval interval, Targets targets) {
		if (!entries_.empty() && internal::touches(entries_.back().hi, interval.lo) &&
			entries_.back().targets == targets) {
			entries_.back().hi = interval.hi;
		} else {
			entries_.push_back(Entry{std::move(targets), interval.lo, interval.hi});
		}
	}

	bool check_invariants() const;

	bool operator==(const IntervalPost&) const = default;

  private:
	std::vector<Entry> entries_{};
};

/// A transition `source -[lo, hi]-> target`.
struct IntervalTransition {
	State source;
	Interval interval;
	State target;
	bool operator==(const IntervalTransition&) const = default;
	auto operator<=>(const IntervalTransition&) const = default;
};

/**
 * @brief The transition relation of @c NfaIntv: an @c IntervalPost per state. Satisfies @c mata::DeltaLike.
 *
 * Reading a state without a post gives the empty post, so the relation can be smaller than the automaton.
 */
class Delta {
  public:
	using State = mata::State;
	using Target = mata::State;
	using Entry = IntervalPost::Entry;

	static State state_of(const Target target) { return target; }

	Delta() = default;
	explicit Delta(const size_t num_of_states) : posts_(num_of_states) {}

	size_t num_of_states() const { return posts_.size(); }
	/// Makes room for states up to @p num_of_states - 1; never shrinks.
	void allocate(const size_t num_of_states) {
		if (posts_.size() < num_of_states) { posts_.resize(num_of_states); }
	}
	void clear() { posts_.clear(); }

	const IntervalPost& operator[](State source) const;
	IntervalPost& mutable_post(const State source) {
		allocate(size_t{source} + 1);
		return posts_[source];
	}

	void add(const State source, const Interval interval, const State target) {
		allocate(size_t{std::max(source, target)} + 1);
		posts_[source].add(interval, target);
	}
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

	/// Keeps the staying states, renamed by the ascending @p renaming; transitions to leaving states are dropped.
	void defragment(const BoolVector& is_staying, const std::vector<State>& renaming);

	/// Equal iff every state maps every symbol to the same targets; trailing empty posts do not matter.
	bool operator==(const Delta& other) const;

  private:
	std::vector<IntervalPost> posts_{};
};

} // namespace mata::nfaintv

#endif // MATA_NFAINTV_DELTA_HH
