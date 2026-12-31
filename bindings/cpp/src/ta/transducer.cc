/** @file
 * @brief Structure-preserving ranked bottom-up tree transducer implementation.
 */

#include "mata/ta/transducer.hh"

#include "../ffi/bridge/trees.hh"
#include "trees.hh"

#include <algorithm>
#include <sstream>
#include <stdexcept>

using mata::ffi::check;
using mata::ffi::TreeSink;
using mata::ffi::TreeSource;

namespace mata::ta {

const std::string TYPE_TT{"TT-explicit"};

bool TransducerDelta::add(TransducerTransition transition) {
	nfa::num_of_states_for(transition.target);
	for (const State child : transition.children) { nfa::num_of_states_for(child); }
	const size_t arity{transition.children.size()};
	if (!input_alphabet_.is_compatible(transition.input_symbol, arity) ||
		!output_alphabet_.is_compatible(transition.output_symbol, arity)) {
		throw std::invalid_argument("tree transducer rule rank disagrees with its ranked alphabet");
	}
	input_alphabet_.add(transition.input_symbol, arity);
	output_alphabet_.add(transition.output_symbol, arity);
	TransitionList& transitions{transitions_[transition.target]};
	if (std::find(transitions.begin(), transitions.end(), transition) != transitions.end()) { return false; }
	transitions.push_back(std::move(transition));
	++size_;
	return true;
}

void TransducerDelta::add_new(TransducerTransition transition, const size_t num_with_target) {
	TransitionList& transitions{transitions_[transition.target]};
	if (transitions.empty()) { transitions.reserve(num_with_target); }
	transitions.push_back(std::move(transition));
	++size_;
}

bool TransducerDelta::contains(const TransducerTransition& transition) const {
	const auto target_it{transitions_.find(transition.target)};
	if (target_it == transitions_.end()) { return false; }
	return std::find(target_it->second.begin(), target_it->second.end(), transition) != target_it->second.end();
}

void TransducerDelta::clear() {
	input_alphabet_ = {};
	output_alphabet_ = {};
	transitions_.clear();
	size_ = 0;
}

const TransducerDelta::TransitionList& TransducerDelta::operator[](const State target) const {
	static const TransitionList empty{};
	const auto it{transitions_.find(target)};
	return it == transitions_.end() ? empty : it->second;
}

TreeTransducer::TreeTransducer(
	const size_t num_of_states, RankedAlphabet input_alphabet, RankedAlphabet output_alphabet
)
	: delta{std::move(input_alphabet), std::move(output_alphabet)} {
	nfa::check_num_of_states(num_of_states);
	num_of_states_ = num_of_states;
}

TreeTransducer::TreeTransducer(TransducerDelta delta, StateSet final, const size_t num_of_states)
	: final{std::move(final)},
	  delta{std::move(delta)},
	  num_of_states_{num_of_states} {
	for (const auto& [target, transitions] : this->delta) {
		num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(target));
		for (const TransducerTransition& transition : transitions) {
			for (const State child : transition.children) {
				num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(child));
			}
		}
	}
	for (const State state : this->final) { num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(state)); }
}

State TreeTransducer::add_state() {
	const State state{nfa::to_state(num_of_states_)};
	++num_of_states_;
	return state;
}

State TreeTransducer::add_state(const State state) {
	num_of_states_ = std::max(num_of_states_, nfa::num_of_states_for(state));
	return state;
}

bool TreeTransducer::add_transition(TransducerTransition transition) {
	add_state(transition.target);
	for (const State child : transition.children) { add_state(child); }
	return delta.add(std::move(transition));
}

void TreeTransducer::validate() const { check(ffi::tt_validate(TreeSource{*this})); }

TreeTransducer TreeTransducer::invert() const {
	TreeSink<TreeTransducer> inverted{delta.output_alphabet(), delta.input_alphabet()};
	return inverted.take(ffi::tt_invert(TreeSource{*this}, inverted));
}

Ta TreeTransducer::apply(const Ta& input) const {
	TreeSink<Ta> output{delta.output_alphabet()};
	return output.take(ffi::tt_apply(TreeSource{*this}, TreeSource{input}, output));
}

std::string TreeTransducer::print_to_mata(const Alphabet* alphabet) const {
	std::ostringstream output{};
	print_to_mata(output, alphabet);
	return std::move(output).str();
}

void TreeTransducer::print_to_mata(std::ostream& output, const Alphabet* alphabet) const {
	print(*this, alphabet, output, ffi::tt_write_mata);
}

} // namespace mata::ta
