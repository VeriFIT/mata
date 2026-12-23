/** @file
 * @brief The subset construction on interval NFAs: the post of a macrostate read as pieces of constant targets.
 *
 * Shared by the determinization, the complement, the minimization and the universality checks.
 */

#ifndef MATA_NFAINTV_SUBSET_CONSTRUCTION_HH
#define MATA_NFAINTV_SUBSET_CONSTRUCTION_HH

#include "mata/nfaintv/nfaintv.hh"

#include <algorithm>
#include <bit>
#include <cstdint>
#include <iterator>
#include <span>
#include <utility>
#include <vector>

namespace mata::nfaintv::internal {

/**
 * @brief @p intervals sorted, with overlapping and touching ones joined; @c [EPSILON, EPSILON] is never joined.
 * @throws std::invalid_argument For an interval with @c lo > @c hi or one joining ordinary symbols and @c EPSILON.
 */
std::vector<Interval> normalized(std::vector<Interval> intervals);

/// Does @p aut have a transition?
bool has_transitions(const NfaIntv& aut);

/// Drops the transitions of @p aut outside of @p alphabet, a @c normalized() one.
void restrict_to(NfaIntv& aut, std::span<const Interval> alphabet);

/**
 * @brief The classical subset construction over the symbols of @p restrict_to_symbols, all of them if @c nullptr.
 *
 * Gives @c mata::nfa::algorithms::determinize_classical() on the expanded automaton: the same states, numbering,
 *  subset map and calls of @p macrostate_discover, with touching transitions to the same state merged.
 */
NfaIntv determinize(
	const NfaIntv& aut,
	SubsetMap* subset_map,
	const std::optional<std::function<bool(const NfaIntv&, State, const StateSet&)>>& macrostate_discover,
	const std::vector<Interval>* restrict_to_symbols
);

/// The classical complement over @p alphabet, a @c normalized() one; empty means no symbols.
NfaIntv complement_classical(const NfaIntv& aut, std::span<const Interval> alphabet);
/// @copydoc complement_classical(const NfaIntv&, std::span<const Interval>)
NfaIntv complement_classical(NfaIntv&& aut, std::span<const Interval> alphabet);
/// The complement by Brzozowski minimization over @p alphabet, a @c normalized() one; empty means no symbols.
NfaIntv complement_brzozowski(const NfaIntv& aut, std::span<const Interval> alphabet);

/**
 * @brief The post of a macrostate as mata's @c SynchronizedExistentialSymbolPostIterator reads it on the expanded
 *  automaton: the entries of the posts of its states cut into pieces on which the union of their targets does not
 *  change. Touching pieces with equal unions are one piece, and symbols without transitions belong to no piece.
 */
class MacrostatePost {
  public:
	/// @p compute_hash: also hash the united targets for insert_with_hash(); off for callers that only read them.
	explicit MacrostatePost(const bool compute_hash = false) : compute_hash_{compute_hash} {}

	/**
	 * @brief Calls @p f(piece, targets) for the pieces of @p macrostate in increasing order until it returns false.
	 *
	 * @p f may move from @p targets. @p macrostate is read before the first call only, so @p f may change or
	 *  destroy it.
	 * @return Whether every piece was passed.
	 */
	template <typename F> bool for_each_piece(const Delta& delta, const StateSet& macrostate, F&& f) {
		entries_.clear();
		size_t num_of_posts{0};
		for (const State state : macrostate) {
			const std::span<const Entry> entries{delta[state].entries()};
			if (entries.empty()) { continue; }
			++num_of_posts;
			for (const Entry& entry : entries) { entries_.push_back(&entry); }
		}
		if (num_of_posts == 1) {
			// The entries of one post are already maximal pieces.
			for (const Entry* const entry : entries_) {
				StateSet targets{StateSet::with_reserved(entry->targets.size())};
				std::ranges::copy(entry->targets, std::back_inserter(targets));
				if (compute_hash_) { emitted_targets_hash_ = mata::utils::hash_range(targets.begin(), targets.end()); }
				if (!f(entry->interval(), targets)) { return false; }
			}
			return true;
		}

		std::ranges::sort(entries_, {}, [](const Entry* const entry) { return entry->lo; });
		active_.clear();
		std::optional<Interval> pending{};
		StateSet pending_targets{};
		size_t next{0};
		uint64_t lo{0};
		while (next < entries_.size() || !active_.empty()) {
			if (active_.empty()) { lo = entries_[next]->lo; }
			for (; next < entries_.size() && entries_[next]->lo <= lo; ++next) { active_.push_back(entries_[next]); }
			uint64_t hi{std::ranges::min(active_, {}, &Entry::hi)->hi};
			if (next < entries_.size()) { hi = std::min<uint64_t>(hi, uint64_t{entries_[next]->lo} - 1); }
			StateSet targets{united_targets()};
			if (pending.has_value() && internal::touches(pending->hi, lo) && pending_targets == targets) {
				pending->hi = static_cast<Symbol>(hi);
			} else {
				if (pending.has_value()) {
					emitted_targets_hash_ = pending_targets_hash_;
					if (!f(*pending, pending_targets)) { return false; }
				}
				pending = Interval{static_cast<Symbol>(lo), static_cast<Symbol>(hi)};
				pending_targets = std::move(targets);
				pending_targets_hash_ = targets_hash_;
			}
			lo = hi + 1;
			std::erase_if(active_, [lo](const Entry* const entry) { return entry->hi < lo; });
		}
		if (!pending.has_value()) { return true; }
		emitted_targets_hash_ = pending_targets_hash_;
		return f(*pending, pending_targets);
	}

	/// The hash of the targets of the last emitted piece, computed while they were united.
	uint32_t targets_hash() const { return static_cast<uint32_t>(emitted_targets_hash_); }

  private:
	using Entry = IntervalPost::Entry;

	/// The union of the targets of @c active_, computed as by mata's @c unify_targets(): one set is copied, two are
	///  merged, more are gathered in a bitset if dense and sorted otherwise.
	StateSet united_targets() {
		if (active_.size() == 1) {
			StateSet united{StateSet::with_reserved(active_[0]->targets.size())};
			std::ranges::copy(active_[0]->targets, std::back_inserter(united));
			if (compute_hash_) { targets_hash_ = mata::utils::hash_range(united.begin(), united.end()); }
			return united;
		}
		if (active_.size() == 2) {
			StateSet united{StateSet::with_reserved(active_[0]->targets.size() + active_[1]->targets.size())};
			std::ranges::set_union(active_[0]->targets, active_[1]->targets, std::back_inserter(united));
			if (compute_hash_) { targets_hash_ = mata::utils::hash_range(united.begin(), united.end()); }
			return united;
		}
		size_t num_of_targets{0};
		State min_target{active_[0]->targets.front()};
		State max_target{0};
		for (const Entry* const entry : active_) {
			num_of_targets += entry->targets.size();
			min_target = std::min(min_target, entry->targets.front());
			max_target = std::max(max_target, entry->targets.back());
		}
		const size_t first_word{min_target / 64};
		const size_t num_of_words{(max_target / 64) - first_word + 1};
		std::vector<State> united{};
		united.reserve(num_of_targets);
		if (num_of_words <= num_of_targets) {
			targets_hash_ = compute_hash_ ? mata::utils::HASH_SEED : 0;
			words_.assign(num_of_words, 0);
			for (const Entry* const entry : active_) {
				for (const State target : entry->targets) {
					words_[(target / 64) - first_word] |= uint64_t{1} << (target % 64);
				}
			}
			if (compute_hash_) {
				for (size_t word_idx{0}; word_idx < num_of_words; ++word_idx) {
					const auto word_base{static_cast<State>((first_word + word_idx) * 64)};
					for (uint64_t word{words_[word_idx]}; word != 0; word &= word - 1) {
						const State target{word_base + static_cast<State>(std::countr_zero(word))};
						united.push_back(target);
						targets_hash_ = mata::utils::hash_combine(targets_hash_, target);
					}
				}
			} else {
				for (size_t word_idx{0}; word_idx < num_of_words; ++word_idx) {
					const auto word_base{static_cast<State>((first_word + word_idx) * 64)};
					for (uint64_t word{words_[word_idx]}; word != 0; word &= word - 1) {
						united.push_back(word_base + static_cast<State>(std::countr_zero(word)));
					}
				}
			}
		} else {
			for (const Entry* const entry : active_) {
				united.insert(united.end(), entry->targets.begin(), entry->targets.end());
			}
			std::ranges::sort(united);
			united.erase(std::ranges::unique(united).begin(), united.end());
			if (compute_hash_) { targets_hash_ = mata::utils::hash_range(united.begin(), united.end()); }
		}
		return StateSet{utils::sorted_unique, std::move(united)};
	}

	std::vector<const Entry*> entries_{}; ///< The entries of the posts of the macrostate.
	std::vector<const Entry*> active_{}; ///< The entries containing the current piece.
	std::vector<uint64_t> words_{};
	const bool compute_hash_;
	size_t targets_hash_{0}; ///< Hash of the targets just united.
	size_t pending_targets_hash_{0}; ///< Hash of pending_targets.
	size_t emitted_targets_hash_{0}; ///< Hash of the targets of the last emitted piece.
};

} // namespace mata::nfaintv::internal

#endif // MATA_NFAINTV_SUBSET_CONSTRUCTION_HH
