/** @file
 * @brief Function to build predefined types of NFTs, to create them from regular expressions, and to load them from
 *  files.
 */

#ifndef LIBMATA_NFT_BUILDER_HH
#define LIBMATA_NFT_BUILDER_HH

#include "mata/nfa/builder.hh"
#include "nft.hh"

#include <filesystem>
#include <optional>

/**
 * Namespace providing options to build NFAs.
 */
namespace mata::nft::builder {

using namespace mata::nft;

/// Finds a @c std::string_view name without copying it.
using NameStateMap = utils::StringMap<State>;

/**
 * Create an automaton accepting only a single @p word.
 */
Nft create_single_word_nft(const Word& word);

/**
 * Create an automaton accepting only a single @p word.
 *
 * @param word Word to accept.
 * @param alphabet Alphabet to use in NFA for translating word into symbols. If specified, the alphabet has to contain
 *  translations for all the word symbols. If left empty, a new alphabet with only the symbols of the word will be
 *  created.
 */
Nft create_single_word_nft(const WordName& word, std::shared_ptr<Alphabet> alphabet = nullptr);

/**
 * Create automaton accepting only epsilon string.
 */
Nft create_empty_string_nft(size_t num_of_levels = DEFAULT_NUM_OF_LEVELS);

/**
 * Create automaton accepting sigma star over the passed alphabet using DONT_CARE symbol.
 *
 * @param[in] num_of_levels Number of levels in the created NFT.
 */
Nft create_sigma_star_nft(size_t num_of_levels = DEFAULT_NUM_OF_LEVELS);

/**
 * Create automaton accepting sigma star over the passed alphabet.
 *
 * @param[in] alphabet Alphabet to construct sigma star automaton with. A null alphabet means no symbols, creating an
 *  automaton accepting only the empty string. The parameter has no default: with one, a call without arguments is
 *  ambiguous with @c create_sigma_star_nft(size_t) and does not compile.
 * @param[in] num_of_levels Number of levels in the created NFT.
 * @throws std::length_error If the result would exceed @c MAX_SIZE_WITH_MANY_LEVELS.
 */
Nft create_sigma_star_nft(const std::shared_ptr<Alphabet>& alphabet, size_t num_of_levels = DEFAULT_NUM_OF_LEVELS);

/**
 * Loads an automaton from a single parsed section of the mata format.
 *
 * Unlike the @c IntermediateAut overload below, this one reads @p parsec verbatim: `%Initial` and `%Final` are taken
 *  as plain lists of state names and a body line is always a `source symbol target` triple. State names are therefore
 *  arbitrary strings, not subject to the naming markers that @c IntermediateAut parses; symbol names are still
 *  resolved through @p alphabet, which decides which of them are valid. The two overloads consequently accept different
 *  inputs and cannot be merged without changing observable behavior.
 *
 * `%Levels` assigns `state:level` pairs and `%LevelsNum` sets the number of levels, which is at least one. A state
 *  without a pair is on level 0, and one with two different levels is an error. A level may be too high for the number
 *  of levels, which the operations that read the levels report.
 *
 * @param state_map If not @c nullptr, the map from state names to states, which all overloads and readers fill in the
 *  same way. The names it maps beforehand keep their states, each allocated (with the default level) when the input
 *  uses its name; a final formula of an @c IntermediateAut that is true or negates states uses every name of the map
 *  it does not negate. Every other name gets the lowest state that the automaton does not have yet and that no name
 *  of the map had beforehand, so that it never shares the state of a mapped name, used later or not at all.
 * @throws std::runtime_error A section of another type, also `@NFT-intervals`, which @c nftintv::builder::construct()
 *  loads, malformed levels or a malformed transition.
 * @throws std::overflow_error If no number is left for a new state.
 */
Nft construct(const parser::ParsedSection& parsec, Alphabet* alphabet, NameStateMap* state_map = nullptr);

/** Loads an automaton from Parsed object; see the overload above for @p state_map and the exceptions. */
Nft construct(const IntermediateAut& inter_aut, Alphabet* alphabet, NameStateMap* state_map = nullptr);
/** Loads an automaton from Parsed object; version for python binding */
void construct(Nft* result, const IntermediateAut& inter_aut, Alphabet* alphabet, NameStateMap* state_map = nullptr);

/**
 * @brief Loads an automaton from an IntermediateAut using per-level alphabets.
 *
 * The constructed @c Nft has its @c alphabets member set to @p alphabets and its inherited @c alphabet member left as
 * @c nullptr. See the @c ParsedSection overload above for @p state_map.
 */
Nft construct(
	const IntermediateAut& inter_aut,
	const std::shared_ptr<AlphabetLevels>& alphabets,
	NameStateMap* state_map = nullptr
);
void construct(
	Nft* result,
	const IntermediateAut& inter_aut,
	const std::shared_ptr<AlphabetLevels>& alphabets,
	NameStateMap* state_map = nullptr
);

template <class ParsedObject>
Nft construct(const ParsedObject& parsed, Alphabet* alphabet = nullptr, NameStateMap* state_map = nullptr) {
	OnTheFlyAlphabet tmp_alphabet{};
	if (!alphabet) { alphabet = &tmp_alphabet; }
	return construct(parsed, alphabet, state_map);
} // construct().

/**
 * Reads an NFT from the `.mata` format in @p nft_in_mata with the fast reader of explicit alphabets.
 *
 * The reader skips @c mata::parser::parse_mf(), and reads only the inputs whose transitions are `source symbol target`
 *  triples, whose `%Initial` and `%Final` lines list states, and whose `%Levels` and `%LevelsNum` lines give each
 *  state at most one level as a decimal number without leading zeros that fits @c Level. For those, it returns the
 *  NFT @c construct() returns from @c parse_mf() of @p nft_in_mata, with the states numbered the same.
 *
 * @param nft_in_mata Input with a single `@NFT` or `@NFT-explicit` section.
 * @param alphabet Alphabet translating the symbol names; @c nullptr reads them as numbers (@c IntAlphabet).
 * @param state_map If not @c nullptr, receives the map from state names to states, see @c construct().
 * @return The NFT, or @c std::nullopt when @p nft_in_mata needs the general reader, as do malformed inputs.
 *  @p state_map is then left unchanged, while @p alphabet may have learned symbols of the lines read before.
 */
std::optional<Nft> parse_explicit_from_mata(
	std::string_view nft_in_mata, Alphabet* alphabet = nullptr, NameStateMap* state_map = nullptr
);

/**
 * Parse NFA from the mata format in an input stream.
 *
 * @param nft_stream Input stream containing NFA in mata format.
 * @throws std::runtime_error Parsing of NFA fails.
 */
Nft parse_from_mata(std::istream& nft_stream);

/**
 * Parse NFA from the mata format in a string.
 *
 * Inputs whose `%Initial`, `%Final`, `%Levels`, and `%LevelsNum` lines and transitions are plain lists of names are
 *  read directly, the others go through @c mata::parser::parse_mf() and @c construct(); both read the same NFT.
 *
 * @param nft_in_mata String containing NFA in mata format. A transducer over intervals (`@NFT-intervals`) is read by
 *  @c nftintv::builder::parse_from_mata().
 * @throws std::runtime_error Parsing of NFA fails, or @p nft_in_mata has a section of another type, also
 *  `@NFT-intervals`.
 */
Nft parse_from_mata(const std::string& nft_in_mata);

/**
 * Parse NFA from the mata format in a file.
 *
 * @param nft_file Path to the file containing NFA in mata format.
 * @throws std::runtime_error @p nft_file does not exist.
 * @throws std::runtime_error Parsing of NFA fails.
 */
Nft parse_from_mata(const std::filesystem::path& nft_file);

/**
 * Create Nft from @p nfa with specified @p num_of_levels.
 *
 * This function takes transition from @p nfa as transitions between zero level and the first level of NFT.
 * All transition between the remaining levels are created based on the function parameters: @p explicit_transitions
 * and @p next_levels_symbol.
 *
 * @param nfa NFA to create NFT from.
 * @param num_of_levels Number of levels of NFT.
 * @param explicit_transitions If true, the transitions between levels are explicit (i.e., no jump transitions,
 *                             except for the epsilon transitions over all levels).)
 * @param next_levels_symbol If specified, it is used as a symbol on transitions after the first level.
 *                           If not specified, the symbol of the transition is reused.
 * @return NFT representing @p nfa with @p num_of_levels number of levels.
 * @throws std::length_error If the result would exceed @c MAX_SIZE_WITH_MANY_LEVELS, whatever @p num_of_levels is.
 * @throws std::invalid_argument If @p num_of_levels is 0, or 2^32 or more.
 */
Nft from_nfa_with_levels_zero(
	const nfa::Nfa& nfa,
	size_t num_of_levels = DEFAULT_NUM_OF_LEVELS,
	bool explicit_transitions = true,
	std::optional<Symbol> next_levels_symbol = {}
);

/**
 * @brief Creates Nft from @p nfa with specified @p num_of_levels automatically.
 *
 * It assumes that @p nfa is a representation of an NFT without jump transitions.
 * It assigns to each state the level based on the distance from the initial state.
 * For example, if there are 2 levels, the initial states are level 0, the successor
 * states are level 1, the states after that level 0, etc.
 *
 * If you only have one level, then it is more efficient to call the constructor that
 * takes Nfa as input.
 *
 * States unreachable from the initial states get the default level 0: any level is vacuously correct for them.
 *
 * @throws std::runtime_error if some state should be assigned two different levels
 *                            or if the final state is not at level 0.
 * @throws std::invalid_argument If @p num_of_levels is 0, or 2^32 or more.
 */
Nft from_nfa_with_levels_advancing(nfa::Nfa nfa, size_t num_of_levels);

} // namespace mata::nft::builder.

#endif
