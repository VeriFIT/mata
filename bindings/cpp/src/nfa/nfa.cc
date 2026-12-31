/** @file
 * @brief Operations for NFA.
 */

#include <algorithm>
#include <fstream>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/sparse-set.hh"
#include <mata/utils/assert.hh>

#include "../combine.hh"
#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/printing.hh"
#include "../ffi/bridge/run.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../ffi/text.hh"

using namespace mata::utils;
using namespace mata::nfa;
using mata::Symbol;
using mata::Word;

const std::string mata::nfa::TYPE_NFA = "NFA";

void mata::throw_state_overflow() {
	throw std::overflow_error(
		"mata: state numbers have to stay below Limits::max_state (" + std::to_string(Limits::max_state) +
		"); rebuild Mata with MATA_STATE_BITS=64 for more states"
	);
}

Run Nfa::get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const {
	Run run{};
	ffi::check(ffi::shortest_accepting_run(*this, state, distances_to_final, run.word, run.path));
	return run;
}

Nfa mata::nfa::trim(
	const Nfa& nfa,
	StateRenaming* state_renaming,
	std::optional<std::reference_wrapper<const SparseSet<State>>> initial_states,
	std::optional<std::reference_wrapper<const SparseSet<State>>> final_states
) {
	Nfa nfa_trimmed{};
	nfa_trimmed.alphabet = nfa.alphabet;
	nfa_trimmed.attributes = nfa.attributes;
	std::vector<State> old_states{};
	ffi::check(
		ffi::trimmed(
			nfa, initial_states.value_or(nfa.initial), final_states.value_or(nfa.final), nfa_trimmed, old_states
		)
	);
	if (state_renaming != nullptr) { mata::internal::rename_from(old_states, *state_renaming); }
	return nfa_trimmed;
}

bool Nfa::is_flat() const {
	bool is_flat{false};
	ffi::check(ffi::is_flat(*this, is_flat));
	return is_flat;
}

std::string Nfa::print_to_dot(
	const bool decode_ascii_chars, const bool use_intervals, const int max_label_length, const Alphabet* alphabet
) const {
	std::ostringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
	return std::move(output).str();
}

void Nfa::print_to_dot(
	std::ostream& output,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	const ffi::DotOptions options{
		.decodes_ascii = decode_ascii_chars, .uses_intervals = use_intervals, .max_label_len = max_label_length
	};
	ffi::SymbolNamer names{alphabet != nullptr ? alphabet : this->alphabet.get()};
	ffi::Output target{output};
	const ffi::Status status{ffi::write_dot(*this, names, options, target)};
	names.check();
	target.finish(status);
}

void Nfa::print_to_dot(
	const std::string& filename,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
}

std::string Nfa::print_to_mata(const Alphabet* alphabet) const {
	std::ostringstream output;
	print_to_mata(output, alphabet);
	return std::move(output).str();
}

void Nfa::print_to_mata(std::ostream& output, const Alphabet* alphabet) const {
	ffi::SymbolNamer names{alphabet != nullptr ? alphabet : this->alphabet.get()};
	ffi::Output target{output};
	const ffi::Status status{ffi::write_mata(*this, names, target)};
	names.check();
	target.finish(status);
}

void Nfa::print_to_mata(const std::string& filename, const Alphabet* alphabet) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_mata(output, alphabet);
}

Nfa Nfa::get_one_letter_aut(const Symbol abstract_symbol) const {
	Nfa digraph{};
	ffi::check(ffi::one_letter_automaton(*this, abstract_symbol, digraph));
	return digraph;
}

void Nfa::get_one_letter_aut(Nfa& result) const { result = get_one_letter_aut(); }

StateSet Nfa::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	if (states.size() == 1 && epsilon_closure_opt == EpsilonClosureOpt::None) {
		const SmallStateSet& targets{post(states.front(), symbol)};
		return StateSet{sorted_unique, std::vector<State>{targets.begin(), targets.end()}};
	}

	std::vector<State> targets{};
	ffi::check(
		ffi::post(*this, states, symbol, closes_before(epsilon_closure_opt), closes_after(epsilon_closure_opt), targets)
	);
	return StateSet{sorted_unique, std::move(targets)};
}

StateSet Nfa::post(
	const StateSet& states,
	const Symbol symbol,
	const EpsilonClosureOpt epsilon_closure_opt,
	[[maybe_unused]] PostWorkspace& workspace
) const {
	return post(states, symbol, epsilon_closure_opt);
}

Nfa& Nfa::unify_initial(const bool force_new_state) & {
	if (force_new_state || initial.size() > 1) { ffi::check(ffi::add_unified_initial(*this)); }
	return *this;
}

Nfa& Nfa::unify_final(const bool force_new_state) & {
	if (force_new_state || final.size() > 1) { ffi::check(ffi::add_unified_final(*this)); }
	return *this;
}

Nfa& Nfa::operator=(Nfa&& other) noexcept {
	if (this != &other) {
		Automaton::operator=(std::move(other));
		// Only the 'Automaton' base of 'other' has been moved from; its own members are intact.
		// NOLINTNEXTLINE(bugprone-use-after-move)
		alphabet = std::move(other.alphabet);
		attributes = std::move(other.attributes);
	}
	return *this;
}

void Nfa::add_transition(
	const State source, const std::string& symbol_name, const State target, Alphabet* const alphabet
) {
	Alphabet* const resolved_alphabet{alphabet != nullptr ? alphabet : this->alphabet.get()};
	if (resolved_alphabet == nullptr) {
		throw std::runtime_error(
			"Nfa::add_transition(): no alphabet available to translate symbol '" + symbol_name + "'"
		);
	}
	delta.add(source, resolved_alphabet->translate_symb(symbol_name), target);
}

State Nfa::insert_word(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());

	num_of_states_for(std::max(source, target));
	ffi::check(ffi::insert_word(*this, source, word, target));
	return target;
}

State Nfa::insert_word(const State source, const Word& word) { return insert_word(source, word, add_state()); }

Nfa& Nfa::complement_deterministic(const OrdVector<Symbol>& symbols, const std::optional<State> sink_state) & {
	if (sink_state) { num_of_states_for(*sink_state); }

	ffi::check(ffi::complement_deterministic(*this, symbols, sink_state));
	return *this;
}

Nfa& Nfa::unite_nondet_with(const mata::nfa::Nfa& nfa) & {
	if (this == &nfa) { return *this; }
	return unite_nondet_with(Nfa{nfa});
}

Nfa& Nfa::unite_nondet_with(Nfa&& nfa) & {
	// Self-union: one controlled snapshot of the operand; `this` keeps its own content.
	if (this == &nfa) { return unite_nondet_with(Nfa{nfa}); }
	mata::internal::unite_nondet(*this, nfa);
	return *this;
}

Nfa Nfa::decode_utf8() const {
	Nfa decoded{};
	ffi::check(ffi::decode_utf8(*this, decoded));
	return decoded;
}

StateSet Nfa::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	std::vector<State> closure{};
	ffi::check(ffi::epsilon_closure(*this, source_states, epsilons, closure));
	return StateSet{sorted_unique, std::move(closure)};
}

StateSet Nfa::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, [[maybe_unused]] PostWorkspace& workspace
) const {
	return mk_epsilon_closure(source_states, epsilons);
}
