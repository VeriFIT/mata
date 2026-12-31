/** @file
 * @brief Functions to build predefined types of NFAs, to create them from regular expressions, and to load them from
 * files.
 */

#include "mata/nfa/builder.hh"
#include "mata/parser/re2parser.hh"
#include "mata/utils/assert.hh"

#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/parser.hh"
#include "../ffi/parser.hh"
#include "../ffi/text.hh"

#include <cmath>
#include <fstream>
#include <numeric>
#include <random>
#include <utility>

using namespace mata::nfa;
using mata::Symbol;
using mata::ffi::StateNames;
using mata::ffi::SymbolReader;
using mata::nfa::Nfa;

namespace {
/// The automaton in @p source, a section or an intermediate automaton, whose symbols @p alphabet names.
template <typename Source>
Nfa build(const Source& source, mata::Alphabet* const alphabet, builder::NameStateMap* const state_map) {
	Nfa nfa;
	SymbolReader symbols{alphabet};
	mata::ffi::build_from(source, symbols, state_map, [&](const auto& parts, auto& transitions, auto& names) {
		return mata::ffi::build_from_parts(parts, transitions, names, symbols, nfa);
	});
	return nfa;
}
} // namespace

struct builder::BitvectorNfaReader::Impl {
	rust::Box<ffi::BitvectorReader> reader{ffi::new_bitvector_reader()};
	/// The map of each automaton the reader has.
	std::vector<NameStateMap*> state_maps{};
};

builder::BitvectorNfaReader::BitvectorNfaReader() : impl_{std::make_unique<Impl>()} {}
builder::BitvectorNfaReader::BitvectorNfaReader(BitvectorNfaReader&&) noexcept = default;
builder::BitvectorNfaReader& builder::BitvectorNfaReader::operator=(BitvectorNfaReader&&) noexcept = default;
builder::BitvectorNfaReader::~BitvectorNfaReader() = default;

builder::BitvectorNfaReader::Read builder::BitvectorNfaReader::add(
	const std::string_view nfa_in_mata, const bool keep_quotes, NameStateMap* state_map
) {
	ffi::BitvectorRoute route{};
	ffi::check(impl_->reader->add(nfa_in_mata, keep_quotes, route));
	if (route == ffi::BitvectorRoute::Rejected) { return Read::Rejected; }
	impl_->state_maps.push_back(state_map);
	return route == ffi::BitvectorRoute::Fast ? Read::Directly : Read::ByGeneralReader;
}

std::vector<Nfa> builder::BitvectorNfaReader::build(Alphabet* alphabet) {
	const std::vector<NameStateMap*> state_maps{std::exchange(impl_->state_maps, {})};
	ffi::check(impl_->reader->finish());

	SymbolReader symbols{alphabet};
	std::vector<Nfa> result(state_maps.size());
	for (size_t i{0}; i < state_maps.size(); ++i) {
		StateNames names{state_maps[i]};
		symbols.check(impl_->reader->next(names, symbols, result[i]));
	}
	return result;
}

Nfa builder::construct(const parser::ParsedSection& parsec, Alphabet* alphabet, NameStateMap* state_map) {
	MATA_ASSERT(nullptr != alphabet);

	if (parsec.type != TYPE_NFA) {
		throw std::runtime_error(std::string(__FUNCTION__) + ": expecting type \"" + TYPE_NFA + "\"");
	}

	return build(parsec, alphabet, state_map);
}

Nfa builder::construct(const IntermediateAut& inter_aut, Alphabet* alphabet, NameStateMap* state_map) {
	if (nullptr == alphabet) { throw std::runtime_error("construct(): alphabet must not be null"); }

	// The label `[a-c]` of an automaton over intervals would be read as the name of one symbol.
	if (!inter_aut.is_nfa() || inter_aut.alphabet_type == IntermediateAut::AlphabetType::Intervals) {
		throw std::runtime_error(std::string(__FUNCTION__) + ": expecting type \"" + TYPE_NFA + "\"");
	}

	return build(inter_aut, alphabet, state_map);
}

void builder::construct(Nfa* result, const IntermediateAut& inter_aut, Alphabet* alphabet, NameStateMap* state_map) {
	*result = construct(inter_aut, alphabet, state_map);
}

Nfa builder::create_single_word_nfa(const std::vector<Symbol>& word) {
	check_num_of_states(word.size() + 1);
	Nfa nfa;
	ffi::check(ffi::nfa_from_word(word, nfa));
	return nfa;
}

Nfa builder::create_single_word_nfa(const std::vector<std::string>& word, std::shared_ptr<Alphabet> alphabet) {
	if (!alphabet) { alphabet = std::make_shared<OnTheFlyAlphabet>(word); }
	std::vector<Symbol> symbols{};
	symbols.reserve(word.size());
	for (const std::string& name : word) { symbols.push_back(alphabet->translate_symb(name)); }
	Nfa nfa{create_single_word_nfa(symbols)};
	nfa.alphabet = std::move(alphabet);
	return nfa;
}

Nfa builder::create_empty_string_nfa() { return create_single_word_nfa(std::vector<Symbol>{}); }

Nfa builder::create_sigma_star_nfa(const std::shared_ptr<Alphabet>& alphabet) {
	Nfa nfa;
	// A null alphabet means no symbols, like an empty one.
	const std::vector<Symbol> symbols{
		alphabet == nullptr ? std::vector<Symbol>{} : alphabet->get_alphabet_symbols().to_vector()
	};
	ffi::check(ffi::nfa_from_symbols(symbols, nfa));
	nfa.alphabet = alphabet;
	return nfa;
}

Nfa builder::create_random_nfa_tabakov_vardi(
	const size_t num_of_states,
	const size_t alphabet_size,
	const double states_transitions_ratio_per_symbol,
	const double final_state_density,
	const std::optional<unsigned int>& seed
) {
	// Attach an alphabet holding exactly the symbols this generator uses. An empty alphabet would hide them from
	//  `get_symbols_to_work_with()`, which prefers the attached alphabet over the symbols actually used, and would
	//  thus break printing, completeness checks and completion.
	std::vector<Symbol> alphabet_symbols(alphabet_size);
	// 'std::ranges::iota' would read better, but it is unavailable in older libc++ releases, while CMake still
	// supports Clang 18.
	// NOLINTNEXTLINE(modernize-use-ranges)
	std::iota(alphabet_symbols.begin(), alphabet_symbols.end(), 0);
	auto alphabet{std::make_shared<EnumAlphabet>(alphabet_symbols.begin(), alphabet_symbols.end())};

	if (num_of_states == 0) { return Nfa{0, {}, {}, alphabet}; }
	if (states_transitions_ratio_per_symbol < 0 ||
		static_cast<size_t>(states_transitions_ratio_per_symbol) > num_of_states) {
		// Maximum of num_of_states^2 unique transitions for one symbol can be created.
		throw std::runtime_error("Transition density must be in range [0, num_of_states]");
	}
	if (final_state_density < 0 || final_state_density > 1) {
		// Maximum of num_of_states final states can be created.
		throw std::runtime_error("Final state density must be in range (0, 1]");
	}

	const auto rounded{[](const double number) { return static_cast<size_t>(std::round(number)); }};
	const auto num_of_states_real{static_cast<double>(num_of_states)};
	Nfa nfa;
	ffi::check(
		ffi::random_nfa(
			num_of_states, alphabet_size, rounded(num_of_states_real * states_transitions_ratio_per_symbol),
			rounded(num_of_states_real * final_state_density), seed.value_or(std::random_device{}()), nfa
		)
	);
	nfa.alphabet = std::move(alphabet);
	return nfa;
}

std::optional<Nfa> builder::parse_explicit_from_mata(
	const std::string_view nfa_in_mata, Alphabet* alphabet, NameStateMap* state_map, const bool keep_quotes
) {
	Nfa nfa;
	SymbolReader symbols{alphabet};
	StateNames names{state_map};
	bool is_read{false};
	symbols.check(ffi::read_explicit_mata(nfa_in_mata, keep_quotes, names, symbols, nfa, is_read));
	return is_read ? std::optional{std::move(nfa)} : std::nullopt;
}

Nfa builder::parse_from_mata(
	const std::string& nfa_in_mata, Alphabet* alphabet, NameStateMap* state_map, const bool keep_quotes
) {
	Nfa nfa;
	SymbolReader symbols{alphabet};
	StateNames names{state_map};
	symbols.check(ffi::read_mata(nfa_in_mata, keep_quotes, names, symbols, nfa));
	return nfa;
}

Nfa builder::parse_from_mata(
	std::istream& nfa_stream, Alphabet* alphabet, NameStateMap* state_map, const bool keep_quotes
) {
	return parse_from_mata(parser::read_whole_stream(nfa_stream), alphabet, state_map, keep_quotes);
}

Nfa builder::parse_from_mata(
	const std::filesystem::path& nfa_file, Alphabet* alphabet, NameStateMap* state_map, const bool keep_quotes
) {
	std::ifstream file_stream{nfa_file};
	if (!file_stream) { throw std::runtime_error("Could not open file \'" + nfa_file.string() + "'\n"); }
	return parse_from_mata(file_stream, alphabet, state_map, keep_quotes);
}

Nfa builder::create_from_regex(const std::string& regex, const bool reduce) {
	return parser::create_nfa(regex, false, EPSILON, reduce);
}

Nfa builder::create_from_regex(const std::string& regex, const parser::Re2Options& options) {
	return parser::create_nfa(regex, options);
}
