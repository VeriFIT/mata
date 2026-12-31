/** @file
 * @brief Ranked bottom-up tree automaton implementation.
 */

#include "mata/ta/ta.hh"

#include "../ffi/bridge/trees.hh"
#include "../ffi/results.hh"
#include "trees.hh"

#include <algorithm>
#include <sstream>
#include <stdexcept>

using mata::ffi::check;
using mata::ffi::TreeSink;
using mata::ffi::TreeSource;

namespace mata::ta {

const std::string TYPE_TA{"TA-explicit"};

RankedAlphabet::RankedAlphabet(std::initializer_list<std::pair<const Symbol, size_t>> symbols) {
	for (const auto& [symbol, arity] : symbols) { add(symbol, arity); }
}

bool RankedAlphabet::add(const Symbol symbol, const size_t arity) {
	const auto [it, inserted]{arities_.try_emplace(symbol, arity)};
	if (!inserted && it->second != arity) {
		throw std::invalid_argument(
			"ranked alphabet: symbol " + std::to_string(symbol) + " has arity " + std::to_string(it->second) +
			", not " + std::to_string(arity)
		);
	}
	return inserted;
}

std::optional<size_t> RankedAlphabet::arity(const Symbol symbol) const {
	const auto it{arities_.find(symbol)};
	if (it == arities_.end()) { return std::nullopt; }
	return it->second;
}

bool RankedAlphabet::is_compatible(const Symbol symbol, const size_t arity) const {
	const auto it{arities_.find(symbol)};
	return it == arities_.end() || it->second == arity;
}

bool Delta::add(Transition transition) {
	nfa::num_of_states_for(transition.target);
	for (const State child : transition.children) { nfa::num_of_states_for(child); }
	alphabet_.add(transition.symbol, transition.children.size());
	TransitionList& transitions{transitions_[transition.target]};
	if (std::find(transitions.begin(), transitions.end(), transition) != transitions.end()) { return false; }
	transitions.push_back(std::move(transition));
	++size_;
	return true;
}

void Delta::add_new(Transition transition, const size_t num_with_target) {
	TransitionList& transitions{transitions_[transition.target]};
	if (transitions.empty()) { transitions.reserve(num_with_target); }
	transitions.push_back(std::move(transition));
	++size_;
}

bool Delta::contains(const Transition& transition) const {
	const auto target_it{transitions_.find(transition.target)};
	if (target_it == transitions_.end()) { return false; }
	return std::find(target_it->second.begin(), target_it->second.end(), transition) != target_it->second.end();
}

void Delta::clear() {
	alphabet_ = {};
	transitions_.clear();
	size_ = 0;
}

const Delta::TransitionList& Delta::operator[](const State target) const {
	static const TransitionList empty{};
	const auto it{transitions_.find(target)};
	return it == transitions_.end() ? empty : it->second;
}

Ta::Ta(const size_t num_of_states, RankedAlphabet alphabet) : delta{std::move(alphabet)} {
	nfa::check_num_of_states(num_of_states);
	num_of_states_ = num_of_states;
}

Ta::Ta(Delta delta, StateSet final, const size_t num_of_states)
	: final{std::move(final)},
	  delta{std::move(delta)},
	  num_of_states_{num_of_states} {
	for (const auto& [target, transitions] : this->delta) {
		num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(target));
		for (const Transition& transition : transitions) {
			for (const State child : transition.children) {
				num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(child));
			}
		}
	}
	for (const State state : this->final) { num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(state)); }
}

State Ta::add_state() {
	const State state{nfa::to_state(num_of_states_)};
	++num_of_states_;
	return state;
}

State Ta::add_state(const State state) {
	num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(state));
	return state;
}

bool Ta::add_transition(Transition transition) {
	add_state(transition.target);
	for (const State child : transition.children) { add_state(child); }
	return delta.add(std::move(transition));
}

void Ta::validate() const { check(ffi::ta_validate(TreeSource{*this})); }

StateSet Ta::evaluate(const Tree& tree) const {
	std::vector<State> states{};
	check(ffi::ta_evaluate(TreeSource{*this}, to_nodes(tree), states));
	return StateSet{utils::sorted_unique, std::move(states)};
}

bool Ta::accepts(const Tree& tree) const { return !evaluate(tree).is_intersection_empty_with(final); }

bool Ta::is_lang_empty(Tree* witness) const {
	bool is_empty{};
	ffi::FoundTree accepted{witness};
	check(ffi::ta_is_lang_empty(TreeSource{*this}, is_empty, accepted));
	return is_empty;
}

bool Ta::is_deterministic() const {
	bool result{};
	check(ffi::ta_is_deterministic(TreeSource{*this}, result));
	return result;
}

Ta Ta::determinize(SubsetMap* subset_map) const {
	TreeSink<Ta> dfa{delta.alphabet()};
	ffi::TreeSubsets subsets{subset_map};
	return dfa.take(ffi::ta_determinize(TreeSource{*this}, dfa, subsets));
}

Ta& Ta::trim(StateRenaming* state_renaming) & {
	TreeSink<Ta> trimmed{delta.alphabet()};
	std::vector<State> kept{};
	*this = trimmed.take(ffi::ta_trim(TreeSource{*this}, trimmed, kept));
	if (state_renaming != nullptr) { mata::internal::rename_from(kept, *state_renaming); }
	return *this;
}

std::string Ta::print_to_mata(const Alphabet* alphabet) const {
	std::ostringstream output{};
	print_to_mata(output, alphabet);
	return std::move(output).str();
}

void Ta::print_to_mata(std::ostream& output, const Alphabet* alphabet) const {
	print(*this, alphabet, output, ffi::ta_write_mata);
}

} // namespace mata::ta
