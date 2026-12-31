/** @file
 * @brief Builders of interval NFAs, and the reader and writer of their `@NFA-intervals` sections.
 */

#include "mata/nfaintv/builder.hh"
#include "mata/nfa/builder.hh"

#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/parser.hh"
#include "../ffi/bridge/printing.hh"
#include "../ffi/parser.hh"
#include "../ffi/text.hh"

#include <fstream>
#include <sstream>
#include <stdexcept>

namespace mata::nfaintv {

void print_to_mata(const NfaIntv& aut, std::ostream& output) {
	ffi::Output target{output};
	target.finish(ffi::write_mata(aut, target));
}

std::string print_to_mata(const NfaIntv& aut) {
	std::ostringstream output;
	print_to_mata(aut, output);
	return std::move(output).str();
}

} // namespace mata::nfaintv

namespace mata::nfaintv::builder {

namespace {
/// Builds an automaton from its parts, whose symbols are labels.
ffi::BuildFromParts build_to(NfaIntv& aut) {
	return [&aut](const auto& parts, auto& transitions, auto& names) {
		return ffi::build_from_parts(parts, transitions, names, aut);
	};
}
} // namespace

NfaIntv create_single_word_nfa(const Word& word) {
	check_num_of_states(word.size() + 1);
	NfaIntv aut{};
	ffi::check(ffi::nfa_from_word(word, aut));
	return aut;
}

NfaIntv create_empty_string_nfa() { return create_single_word_nfa({}); }

NfaIntv create_sigma_star_nfa(const std::span<const Interval> alphabet) {
	NfaIntv aut{};
	ffi::check(ffi::nfa_from_symbols(alphabet, aut));
	return aut;
}

NfaIntv create_random_nfa_tabakov_vardi(
	const size_t num_of_states,
	const size_t alphabet_size,
	const double states_transitions_ratio_per_symbol,
	const double final_state_density,
	const std::optional<unsigned int>& seed
) {
	return NfaIntv::from_nfa(
		nfa::builder::create_random_nfa_tabakov_vardi(
			num_of_states, alphabet_size, states_transitions_ratio_per_symbol, final_state_density, seed
		)
	);
}

NfaIntv construct(const parser::ParsedSection& parsec, NameStateMap* state_map) {
	if (parsec.type != TYPE_NFA_INTERVALS) {
		throw std::runtime_error(
			std::string{__func__} + ": expecting type \"" + std::string{TYPE_NFA_INTERVALS} + "\", got \"" +
			parsec.type + "\""
		);
	}
	NfaIntv aut{};
	ffi::build_from_labels(parsec, state_map, build_to(aut));
	return aut;
}

NfaIntv construct(const IntermediateAut& inter_aut, NameStateMap* state_map) {
	if (!inter_aut.is_nfa() || inter_aut.alphabet_type != IntermediateAut::AlphabetType::Intervals) {
		throw std::runtime_error(
			std::string{__func__} + ": expecting type \"" + std::string{TYPE_NFA_INTERVALS} + "\""
		);
	}
	for (const auto& [source, formula] : inter_aut.transitions) {
		const FormulaGraphChildren children{formula.children()};
		if (children.size() != 2 || !children[0].node().is_operand() || !children[1].node().is_operand()) {
			throw std::runtime_error("Invalid transition");
		}
	}

	NfaIntv aut{};
	ffi::SymbolReader symbols{nullptr};
	ffi::build_from(inter_aut, symbols, state_map, build_to(aut));
	return aut;
}

void construct(NfaIntv* result, const IntermediateAut& inter_aut, NameStateMap* state_map) {
	*result = construct(inter_aut, state_map);
}

NfaIntv parse_from_mata(const std::string& nfa_in_mata, NameStateMap* state_map, const bool keep_quotes) {
	NfaIntv aut{};
	ffi::StateNames names{state_map};
	ffi::check(ffi::read_mata(nfa_in_mata, keep_quotes, names, aut));
	return aut;
}

NfaIntv parse_from_mata(std::istream& nfa_stream, NameStateMap* state_map, const bool keep_quotes) {
	return parse_from_mata(parser::read_whole_stream(nfa_stream), state_map, keep_quotes);
}

NfaIntv parse_from_mata(const std::filesystem::path& nfa_file, NameStateMap* state_map, const bool keep_quotes) {
	std::ifstream file_stream{nfa_file};
	if (!file_stream) { throw std::runtime_error("Could not open file '" + nfa_file.string() + "'"); }
	return parse_from_mata(file_stream, state_map, keep_quotes);
}

NfaIntv create_from_regex(const std::string& regex, const bool reduce) {
	return NfaIntv::from_nfa(nfa::builder::create_from_regex(regex, reduce));
}

NfaIntv create_from_regex(const std::string& regex, const parser::Re2Options& options) {
	parser::Re2Options options_with_epsilon{options};
	options_with_epsilon.epsilon = EPSILON;
	return NfaIntv::from_nfa(nfa::builder::create_from_regex(regex, options_with_epsilon));
}

} // namespace mata::nfaintv::builder
