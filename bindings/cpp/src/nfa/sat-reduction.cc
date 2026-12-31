/** @file
 * @brief Reduction of NFAs to automata with the minimum number of states using external SAT and QBF solvers.
 *
 * The search for smaller automata is written in Rust.
 *
 * Based on the original implementation by Veronika Molnarova (https://github.com/VeriFIT/mata/pull/407).
 */

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"

#include "../ffi/bridge/reduce.hh"
#include "../ffi/check.hh"

#include <stdexcept>
#include <string>

using namespace mata::nfa;
using mata::ffi::ReductionGoal;

namespace {

Nfa reduce_exactly(const Nfa& nfa, const ReductionGoal goal, const std::string& solver, const std::string& epsilon) {
	if (epsilon != "letter" && epsilon != "empty") {
		throw std::runtime_error("the epsilon mode must be \"letter\" or \"empty\", received: " + epsilon);
	}
	Nfa result{};
	mata::ffi::check(mata::ffi::reduce_exactly(epsilon == "empty" ? remove_epsilon(nfa) : nfa, goal, solver, result));
	result.alphabet = nfa.alphabet;
	return result;
}

} // namespace

Nfa mata::nfa::algorithms::reduce_sat(
	const Nfa& nfa, const std::string& type, const std::string& solver, const std::string& epsilon
) {
	if (type != "nfa" && type != "dfa") {
		throw std::runtime_error(std::string{__func__} + " received an unknown type of automaton: " + type);
	}
	return reduce_exactly(nfa, type == "nfa" ? ReductionGoal::NfaBySat : ReductionGoal::DfaBySat, solver, epsilon);
}

Nfa mata::nfa::algorithms::reduce_qbf(const Nfa& nfa, const std::string& solver, const std::string& epsilon) {
	return reduce_exactly(nfa, ReductionGoal::NfaByQbf, solver, epsilon);
}
