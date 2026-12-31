/** @file
 * @brief Interval NFAs: the member operations of @c mata::nfa::Nfa.
 */

#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/assert.hh"

#include "../combine.hh"
#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/intervals.hh"
#include "../ffi/bridge/printing.hh"
#include "../ffi/bridge/regex.hh"
#include "../ffi/bridge/run.hh"
#include "../ffi/bridge/words.hh"
#include "../ffi/check.hh"
#include "../ffi/text.hh"

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

using namespace mata::nfaintv;
using mata::nfa::Nfa;
using mata::utils::sorted_unique;

namespace {

std::vector<Interval> to_intervals(const AlphabetPartition& partition, const Word& word) {
	std::vector<Interval> result;
	result.reserve(word.size());
	for (const Symbol number : word) { result.push_back(partition.interval(number)); }
	return result;
}

} // namespace

State NfaIntv::insert_word(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());

	num_of_states_for(std::max(source, target));
	ffi::check(ffi::insert_word(*this, source, word, target));
	return target;
}

State NfaIntv::insert_word(const State source, const Word& word) { return insert_word(source, word, add_state()); }

NfaIntv& NfaIntv::unify_initial(const bool force_new_state) & {
	if (force_new_state || initial.size() > 1) { ffi::check(ffi::add_unified_initial(*this)); }
	return *this;
}

NfaIntv& NfaIntv::unify_final(const bool force_new_state) & {
	if (force_new_state || final.size() > 1) { ffi::check(ffi::add_unified_final(*this)); }
	return *this;
}

NfaIntv NfaIntv::decode_utf8() const {
	NfaIntv decoded{};
	ffi::check(ffi::decode_utf8(*this, decoded));
	return decoded;
}

StateSet NfaIntv::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	std::vector<State> closure{};
	ffi::check(ffi::epsilon_closure(*this, source_states, epsilons, closure));
	return StateSet{sorted_unique, std::move(closure)};
}

StateSet NfaIntv::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, [[maybe_unused]] PostWorkspace& workspace
) const {
	return mk_epsilon_closure(source_states, epsilons);
}

Run NfaIntv::get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const {
	Run run{};
	ffi::check(ffi::shortest_accepting_run(*this, state, distances_to_final, run.word, run.path));
	return run;
}

NfaIntv& NfaIntv::remove_epsilon(const Symbol epsilon) & {
	ffi::check(ffi::remove_epsilon(*this, epsilon));
	return *this;
}

NfaIntv& NfaIntv::unite_nondet_with(const NfaIntv& nfa) & {
	if (this == &nfa) { return *this; }
	return unite_nondet_with(NfaIntv{nfa});
}

NfaIntv& NfaIntv::unite_nondet_with(NfaIntv&& nfa) & {
	if (this != &nfa) { mata::internal::unite_nondet(*this, nfa); }
	return *this;
}

NfaIntv NfaIntv::get_one_letter_aut(const Symbol abstract_symbol) const {
	return get_one_letter_aut(Interval{abstract_symbol});
}

NfaIntv NfaIntv::get_one_letter_aut(const Interval abstract_interval) const {
	NfaIntv digraph{};
	ffi::check(ffi::one_letter_automaton(*this, abstract_interval, digraph));
	return digraph;
}

void NfaIntv::get_one_letter_aut(NfaIntv& result) const { result = get_one_letter_aut(); }

std::string
	NfaIntv::print_to_dot(const bool decode_ascii_chars, const bool use_intervals, const int max_label_length) const {
	std::ostringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
	return std::move(output).str();
}

void NfaIntv::print_to_dot(
	std::ostream& output, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	const ffi::DotOptions options{
		.decodes_ascii = decode_ascii_chars, .uses_intervals = use_intervals, .max_label_len = max_label_length
	};
	ffi::Output target{output};
	target.finish(ffi::write_dot(*this, options, target));
}

void NfaIntv::print_to_dot(
	const std::string& filename, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
}

std::string NfaIntv::print_to_regex(const nfa::RegexPrintMode mode) const {
	std::ostringstream output;
	print_to_regex(output, mode);
	return std::move(output).str();
}

void NfaIntv::print_to_regex(std::ostream& output, const nfa::RegexPrintMode mode) const {
	ffi::Output target{output};
	target.finish(ffi::write_regex(*this, mode != nfa::RegexPrintMode::Fast, target));
}

void NfaIntv::print_to_regex(const std::string& filename, const nfa::RegexPrintMode mode) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	output.exceptions(std::ios::failbit | std::ios::badbit);
	print_to_regex(output, mode);
	output.close();
}

StateSet NfaIntv::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	if (states.size() == 1 && epsilon_closure_opt == EpsilonClosureOpt::None) {
		const Targets& targets{post(states.front(), symbol)};
		return StateSet{sorted_unique, std::vector<State>{targets.begin(), targets.end()}};
	}

	std::vector<State> targets{};
	ffi::check(
		ffi::post(*this, states, symbol, closes_before(epsilon_closure_opt), closes_after(epsilon_closure_opt), targets)
	);
	return StateSet{sorted_unique, std::move(targets)};
}

StateSet NfaIntv::post(
	const StateSet& states,
	const Symbol symbol,
	const EpsilonClosureOpt epsilon_closure_opt,
	[[maybe_unused]] PostWorkspace& workspace
) const {
	return post(states, symbol, epsilon_closure_opt);
}

const Targets& NfaIntv::post(const State state, const Symbol symbol) const {
	static const Targets no_targets{};
	const Targets* const targets{delta[state].find(symbol)};
	return targets != nullptr ? *targets : no_targets;
}

bool NfaIntv::is_deterministic() const { return ffi::is_deterministic(*this); }

bool NfaIntv::is_complete(const std::span<const Interval> alphabet) const {
	bool is_complete{false};
	ffi::check(ffi::is_complete(*this, alphabet, is_complete));
	return is_complete;
}

bool NfaIntv::is_flat() const {
	bool is_flat{false};
	ffi::check(ffi::is_flat(*this, is_flat));
	return is_flat;
}

std::vector<Interval> NfaIntv::get_used_intervals() const {
	std::vector<Interval> intervals{};
	ffi::check(ffi::used_symbols(*this, intervals));
	return intervals;
}

StateSet NfaIntv::read_word(const Run& run, const bool use_epsilon) const {
	std::vector<State> states{};
	ffi::check(ffi::read_word(*this, run.word, use_epsilon, states));
	return StateSet{sorted_unique, std::move(states)};
}

std::optional<State> NfaIntv::read_word_det(const Run& run) const {
	State state{};
	bool is_found{false};
	ffi::check(ffi::read_word_deterministic(*this, run.word, state, is_found));
	return is_found ? std::optional{state} : std::nullopt;
}

bool NfaIntv::is_in_lang(const Run& run, const bool use_epsilon, const bool match_prefix) const {
	bool is_accepted{false};
	ffi::check(ffi::accepts(*this, run.word, use_epsilon, match_prefix, is_accepted));
	return is_accepted;
}

std::pair<Run, bool> NfaIntv::get_word_for_path(const Run& run) const {
	std::optional<Word> word{};
	ffi::check(ffi::word_for_path(*this, run.path, word));
	const bool is_found{word.has_value()};
	return {{.word = std::move(word).value_or(Word{}), .path = {}}, is_found};
}

std::set<std::vector<Interval>> NfaIntv::get_words(const size_t max_length) const {
	const AlphabetPartition partition{{*this}};
	std::set<std::vector<Interval>> result;
	for (const Word& word : partition.to_nfa(*this).get_words(max_length)) {
		result.insert(to_intervals(partition, word));
	}
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
namespace {
/// Owns what it walks over, as the generator can outlive the automaton.
std::generator<std::vector<Interval>>
	generate_words(const AlphabetPartition partition, Nfa numbered, const std::optional<size_t> max_length) {
	for (const Word& word : std::move(numbered).get_words_lazy(max_length)) { co_yield to_intervals(partition, word); }
}
} // namespace

std::generator<std::vector<Interval>> NfaIntv::get_words_lazy(const std::optional<size_t> max_length) const {
	const AlphabetPartition partition{{*this}};
	return generate_words(partition, partition.to_nfa(*this), max_length);
}
MATA_GENERATOR_COROUTINE_END
#endif // MATA_HAS_GENERATOR_SUPPORT

std::optional<Word> NfaIntv::get_word(const std::optional<Symbol> first_epsilon) const {
	std::optional<Word> word{};
	ffi::check(ffi::find_word(*this, first_epsilon, word));
	return word;
}

std::optional<Word> NfaIntv::get_shortest_word(const std::optional<Symbol> first_epsilon) const {
	std::optional<Word> word{};
	ffi::check(ffi::find_shortest_word(*this, first_epsilon, word));
	return word;
}

bool NfaIntv::make_complete(const std::span<const Interval> alphabet, const std::optional<State> sink_state) {
	if (sink_state) { num_of_states_for(*sink_state); }

	bool is_changed{false};
	ffi::check(ffi::make_complete(*this, alphabet, sink_state, is_changed));
	return is_changed;
}

NfaIntv& NfaIntv::complement_deterministic(
	const std::span<const Interval> alphabet, const std::optional<State> sink_state
) & {
	if (sink_state) { num_of_states_for(*sink_state); }

	ffi::check(ffi::complement_deterministic(*this, alphabet, sink_state));
	return *this;
}
