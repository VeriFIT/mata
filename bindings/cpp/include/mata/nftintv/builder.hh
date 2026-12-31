/** @file
 * @brief Builders of interval NFTs, and the reader and writer of their `@NFT-intervals` sections of the `.mata`
 *  format.
 *
 * A section has `%Initial`, `%Final` and `%Levels` lists, an optional `%LevelsNum` number, and transition lines
 * `source label target`, where the label may also be a disjunction `label | label | ...` of labels. `%Levels` entries
 * have the form `state:level`; states not listed there have level zero. A state on two levels or on a level that is not
 * below the number of levels is an error. The label grammar is the character-class grammar of
 * @c mata::nfaintv::builder, with the additional NFT label `<dntcr>` for @c DONT_CARE. `<eps>` denotes @c EPSILON.
 * Other keys, such as `%Alphabet-utf` and `%States-auto`, are ignored, as they are by the interval NFA reader.
 *
 * Whether an edge advances one level or is a @c JumpMode::RepeatSymbol jump follows solely from the levels of its
 * endpoints. Consequently an identity jump over an interval needs no special marker: `q0 [a-c] q1`, with both states
 * at level zero, repeats one symbol from `[a,c]` on every level. Distinct per-level tuples use explicit intermediate
 * states instead.
 */

#ifndef MATA_NFTINTV_BUILDER_HH
#define MATA_NFTINTV_BUILDER_HH

#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"

#include <filesystem>
#include <istream>
#include <optional>
#include <ostream>
#include <span>
#include <string>
#include <string_view>

namespace mata::nftintv {

/**
 * @brief Writes @p aut to @p output as an `@NFT-intervals` section, including `%Levels` and `%LevelsNum`.
 *
 * State @c n is named `qn`. Ordinary and special labels use the grammar documented above. In particular, an identity
 * jump is printed as its ordinary interval label between level-zero states, and @c DONT_CARE is printed `<dntcr>`.
 */
void print_to_mata(const NftIntv& aut, std::ostream& output);
/// @p aut as an `@NFT-intervals` section, see @c print_to_mata(const NftIntv&, std::ostream&).
std::string print_to_mata(const NftIntv& aut);

} // namespace mata::nftintv

/** Namespace providing options to build interval NFTs. */
namespace mata::nftintv::builder {

/// Finds a @c std::string_view name without copying it.
using NameStateMap = utils::StringMap<State>;

/// The section type of interval NFTs in the `.mata` format.
inline constexpr std::string_view TYPE_NFT_INTERVALS{"NFT-intervals"};

/// Creates a transducer accepting only @p word, as @c nft::builder::create_single_word_nft() does.
NftIntv create_single_word_nft(const Word& word);

/// Creates a transducer accepting only the empty tuple over @p num_of_levels levels.
NftIntv create_empty_string_nft(size_t num_of_levels = nft::DEFAULT_NUM_OF_LEVELS);

/// Creates the sigma-star transducer whose level-zero @c DONT_CARE jump accepts arbitrary, possibly unequal levels.
NftIntv create_sigma_star_nft(size_t num_of_levels = nft::DEFAULT_NUM_OF_LEVELS);

/**
 * @brief Creates sigma star of identities over @p alphabet.
 *
 * There is one state, initial and final at level zero. Every interval is one direct jump from that state to itself,
 * hence every accepted tuple repeats one selected symbol on all levels. An empty alphabet accepts only the empty
 * tuple. The overload has no default alphabet, so a call without arguments remains unambiguous with the
 * @c DONT_CARE overload above.
 * @throws std::invalid_argument If an interval contains @c DONT_CARE or @c EPSILON, whose wildcard and padding
 *  meanings are not identities. This matches ordinary alphabets, which cannot contain either reserved symbol.
 */
NftIntv create_sigma_star_nft(std::span<const Interval> alphabet, size_t num_of_levels = nft::DEFAULT_NUM_OF_LEVELS);

/**
 * @brief Loads a verbatim parsed `@NFT-intervals` section.
 *
 * State names are arbitrary strings. A name already in @p state_map keeps its state; every other name gets the lowest
 * unused state, as in @c nft::builder::construct().
 * @throws std::runtime_error A section of another type, wrong levels, or a malformed transition or label.
 */
NftIntv construct(const parser::ParsedSection& parsec, NameStateMap* state_map = nullptr);

/**
 * @brief Loads an intermediate `@NFT-intervals` automaton whose transitions carry one label each.
 *
 * @throws std::runtime_error An intermediate automaton that is not an NFT over intervals, a transition of another form,
 *  wrong levels, or a malformed label.
 */
NftIntv construct(const IntermediateAut& inter_aut, NameStateMap* state_map = nullptr);
/// @c construct() of an @c IntermediateAut into @p result; version for bindings.
void construct(NftIntv* result, const IntermediateAut& inter_aut, NameStateMap* state_map = nullptr);

/// Parses one `@NFT-intervals` section from @p nft_in_mata.
/// @throws std::runtime_error Parsing fails.
NftIntv parse_from_mata(const std::string& nft_in_mata, NameStateMap* state_map = nullptr, bool keep_quotes = false);
/// Parses one `@NFT-intervals` section from the whole @p nft_stream.
/// @throws std::runtime_error Parsing fails.
NftIntv parse_from_mata(std::istream& nft_stream, NameStateMap* state_map = nullptr, bool keep_quotes = false);
/// Parses one `@NFT-intervals` section from @p nft_file.
/// @throws std::runtime_error @p nft_file cannot be opened, or parsing fails.
NftIntv
	parse_from_mata(const std::filesystem::path& nft_file, NameStateMap* state_map = nullptr, bool keep_quotes = false);

/// @c nft::builder::from_nfa_with_levels_zero() followed by exact interval conversion. Throws the same.
NftIntv from_nfa_with_levels_zero(
	const nfa::Nfa& nfa,
	size_t num_of_levels = nft::DEFAULT_NUM_OF_LEVELS,
	bool explicit_transitions = true,
	std::optional<Symbol> next_levels_symbol = {}
);
/// Interval-NFA overload of @c from_nfa_with_levels_zero(); its intervals are widened for the ordinary NFT builder.
NftIntv from_nfa_with_levels_zero(
	const nfaintv::NfaIntv& nfa,
	size_t num_of_levels = nft::DEFAULT_NUM_OF_LEVELS,
	bool explicit_transitions = true,
	std::optional<Symbol> next_levels_symbol = {}
);

/// @c nft::builder::from_nfa_with_levels_advancing() with interval labels. Throws the same.
NftIntv from_nfa_with_levels_advancing(nfa::Nfa nfa, size_t num_of_levels);
/// Interval-NFA overload of @c from_nfa_with_levels_advancing().
NftIntv from_nfa_with_levels_advancing(nfaintv::NfaIntv nfa, size_t num_of_levels);

} // namespace mata::nftintv::builder

#endif // MATA_NFTINTV_BUILDER_HH
