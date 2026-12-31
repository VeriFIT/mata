/** @file
 * @brief Ranked tree simulation computation and simulation-based reduction.
 */

#include "mata/ta/simulation.hh"

#include "../ffi/check.hh"
#include "trees.hh"

#include <stdexcept>

using mata::ffi::TreeSink;
using mata::ffi::TreeSource;

namespace mata::ta {

Simlib::Util::BinaryRelation compute_simulation(const Ta& aut, const SimulationDirection direction) {
	Simlib::Util::BinaryRelation relation{aut.num_of_states(), false};
	ffi::check(ffi::ta_simulation(TreeSource{aut}, direction, relation));
	return relation;
}

Ta reduce_by_simulation(const Ta& aut, const SimulationDirection direction) {
	if (direction == SimulationDirection::Upward) {
		throw std::invalid_argument("upward simulation alone is not a sound tree automaton reduction");
	}
	if (direction != SimulationDirection::Downward) {
		throw std::invalid_argument("unknown tree simulation direction");
	}
	TreeSink<Ta> reduced{aut.delta.alphabet()};
	return reduced.take(ffi::ta_reduce_downward(TreeSource{aut}, reduced));
}

Ta reduce_by_composed_simulation(const Ta& aut) {
	TreeSink<Ta> reduced{aut.delta.alphabet()};
	return reduced.take(ffi::ta_reduce_composed(TreeSource{aut}, reduced));
}

} // namespace mata::ta
