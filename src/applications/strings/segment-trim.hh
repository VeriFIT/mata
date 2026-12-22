/** @file
 * @brief Trimming one segment of a noodlification to one final state at a time.
 */

#ifndef MATA_APPLICATIONS_STRINGS_SEGMENT_TRIM_HH_
#define MATA_APPLICATIONS_STRINGS_SEGMENT_TRIM_HH_

#include <algorithm>
#include <concepts>
#include <cstddef>
#include <ranges>
#include <type_traits>
#include <vector>

#include "mata/core/graph-index.hh"
#include "mata/core/visits.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/types.hh"
#include "mata/utils/utils.hh"

namespace mata::applications::strings::internal {

/**
 * @brief trim(segment, renaming, std::nullopt, {final}) for one final state at a time of the same segment.
 *
 * Noodlification trims a segment once per final state, and the segments keep the state numbering of the whole
 *  automaton, so trimming each time from scratch costs the whole automaton per final state. The forward reachability
 *  and the predecessor index do not depend on the final state and are computed once; each call then walks back only
 *  from its final state and builds the result from the states it reached, exactly as trim() builds it.
 */
template <class Automaton> class FinalTrimmer {
  public:
	explicit FinalTrimmer(const Automaton& segment)
		: segment_{segment},
		  reachable_(segment.num_of_states(), false),
		  useful_(segment.num_of_states(), false),
		  renaming_(segment.num_of_states()) {
		using Delta = std::remove_cvref_t<decltype(segment.delta)>;
		for (const State state : segment.initial) {
			if (!reachable_[state]) {
				reachable_[state] = true;
				worklist_.push_back(state);
			}
		}
		while (!worklist_.empty()) {
			const State state{worklist_.back()};
			worklist_.pop_back();
			segment.delta.for_each_successor(state, [this](const typename Delta::Target& target) {
				const auto successor{static_cast<State>(Delta::state_of(target))};
				if (!reachable_[successor]) {
					reachable_[successor] = true;
					worklist_.push_back(successor);
				}
			});
		}
		predecessors_ = mata::internal::build_predecessor_index(segment.delta, segment.num_of_states(), &reachable_);
	}

	Automaton trim(const State final_state, StateRenaming* const state_renaming) {
		states_.clear();
		const auto claim = [this](const State state) {
			if (useful_[state]) { return; }
			useful_[state] = true;
			states_.push_back(state);
			worklist_.push_back(state);
		};
		if (final_state < reachable_.size() && reachable_[final_state]) { claim(final_state); }
		while (!worklist_.empty()) {
			const State state{worklist_.back()};
			worklist_.pop_back();
			// The index holds the edges from reachable sources only.
			for (const State predecessor : predecessors_.predecessors(state)) { claim(predecessor); }
		}
		std::ranges::sort(states_);
		for (State new_state{0}; new_state < states_.size(); ++new_state) { renaming_[states_[new_state]] = new_state; }

		Automaton trimmed{};
		copy_posts(trimmed);
		// In the order trim() leaves them: SparseSet::filter() moves the last state into the place of an erased one.
		initial_.assign(segment_.initial.begin(), segment_.initial.end());
		for (size_t i{0}; i < initial_.size(); ++i) {
			while (i < initial_.size() && !(initial_[i] < useful_.size() && useful_[initial_[i]])) {
				initial_[i] = initial_.back();
				initial_.pop_back();
			}
		}
		for (const State state : initial_) { trimmed.initial.insert(renaming_[state]); }
		if (!states_.empty()) { trimmed.final.insert(renaming_[final_state]); }
		if (state_renaming != nullptr) {
			state_renaming->clear();
			state_renaming->reserve(states_.size());
			for (const State state : states_) { (*state_renaming)[state] = renaming_[state]; }
		}
		for (const State state : states_) { useful_[state] = false; }
		return trimmed;
	}

  private:
	const Automaton& segment_;
	BoolVector reachable_;
	mata::internal::PredecessorIndex<State> predecessors_{};
	/// All false between calls.
	BoolVector useful_;
	std::vector<State> renaming_;
	std::vector<State> states_{};
	std::vector<State> worklist_{};
	std::vector<State> initial_{};

	/// The posts of the useful states, filtered and renamed, as the defragmentation of trim() builds them.
	void copy_posts(Automaton& trimmed) const {
		const size_t num_of_sources{segment_.delta.num_of_states()};
		const auto sources{states_ | std::views::take_while([&](const State s) { return s < num_of_sources; })};
		if constexpr (std::same_as<Automaton, nfa::Nfa>) {
			trimmed.alphabet = segment_.alphabet;
			trimmed.attributes = segment_.attributes;
			trimmed.delta.reserve(static_cast<size_t>(std::ranges::distance(sources)));
			for (const State state : sources) {
				trimmed.delta.emplace_back(posts::defragmented(segment_.delta.state_post(state), useful_, renaming_));
			}
		} else {
			static_assert(std::same_as<Automaton, nfaintv::NfaIntv>);
			for (const State state : sources) {
				auto& post{trimmed.delta.mutable_post(renaming_[state])};
				for (const auto& entry : segment_.delta[state].entries()) {
					std::remove_cvref_t<decltype(entry.targets)> renamed{};
					for (const State target : entry.targets) {
						if (target < useful_.size() && useful_[target]) { renamed.push_back(renaming_[target]); }
					}
					// The renaming is ascending, so the renamed targets stay sorted.
					if (!renamed.empty()) { post.append(entry.interval(), std::move(renamed)); }
				}
			}
		}
	}
};

} // namespace mata::applications::strings::internal

#endif // MATA_APPLICATIONS_STRINGS_SEGMENT_TRIM_HH_
