/** @file
 * @brief The targets that a quotient by a simulation keeps, shared by the NFA and NFT quotients.
 */

#ifndef MATA_SIMULATION_QUOTIENT_HH
#define MATA_SIMULATION_QUOTIENT_HH

#include <algorithm>
#include <cstdint>
#include <vector>

#include "mata/core/automaton.hh"
#include "mata/types.hh"
#include "mata/utils/assert.hh"
#include "simulation-class-rows.hh"
#include "simulation-pairs.hh"

namespace mata::simulation {

/// Drops the targets of a symbol post that another target from another class of the simulation simulates.
template <class Relation> class UnsimulatedTargets {
  public:
	/// @param[in] class_of The class of every state.
	/// @param[in] representative_of_class The representative of every class.
	UnsimulatedTargets(
		const Automaton& aut,
		const Relation& sim_relation,
		const std::vector<State>& class_of,
		const std::vector<State>& representative_of_class
	)
		: sim_relation_{sim_relation},
		  class_of_{class_of},
		  representative_of_class_{representative_of_class},
		  class_rows_{aut, sim_relation, representative_of_class, [&](const State s) { return class_of[s]; }},
		  class_mask_(class_rows_.num_of_words(), 0) {}

	/// The classes of @p targets that are left.
	SmallStateSet operator()(const SmallStateSet& targets) {
		SmallStateSet kept;
		if (class_rows_.applies_to(targets.size())) {
			class_rows_.keep_unsimulated(targets, class_of_, class_mask_, kept);
			return kept;
		}
		// Small sets, as the targets they come from: singletons stay inline and the result moves into the post.
		SmallStateSet representatives;
		for (const State s : targets) {
			MATA_ASSERT(class_of_[s] < representative_of_class_.size());
			representatives.insert(representative_of_class_[class_of_[s]]);
		}
		for (const State s : representatives) {
			if (std::ranges::none_of(representatives, [&](const State p) {
					return s != p && sim_relation_.get(s, p);
				})) {
				kept.insert(class_of_[s]);
			}
		}
		return kept;
	}

  private:
	const Relation& sim_relation_;
	const std::vector<State>& class_of_;
	const std::vector<State>& representative_of_class_;
	ClassSimulationRows class_rows_;
	std::vector<uint64_t> class_mask_;
};

template <> class UnsimulatedTargets<PairRelation> {
  public:
	UnsimulatedTargets(
		const Automaton& aut,
		const PairRelation& sim_relation,
		const std::vector<State>& class_of,
		const std::vector<State>& /*representative_of_class*/
	)
		: sim_relation_{sim_relation},
		  class_of_{class_of},
		  is_target_(aut.num_of_states(), 0) {}

	SmallStateSet operator()(const SmallStateSet& targets) {
		SmallStateSet kept;
		sim_relation_.keep_unsimulated(targets, class_of_, is_target_, kept);
		return kept;
	}

  private:
	const PairRelation& sim_relation_;
	const std::vector<State>& class_of_;
	std::vector<char> is_target_;
};

} // namespace mata::simulation

#endif // MATA_SIMULATION_QUOTIENT_HH
