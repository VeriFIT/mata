/** @file
 * @brief Builders of interval NFAs, and the reader and writer of their `@NFA-intervals` sections of the `.mata`
 *  format.
 *
 * An `@NFA-intervals` section has a `%Initial` line listing state names, a `%Final` line with a list or a disjunction
 *  of state names, a conjunction of negated ones such as `!q1 & !q2`, `\true`, or `\false`, and transition lines
 *  `source label target`, where the label may also be a disjunction `label | label | ...` of labels. The other keys,
 *  such as `%Alphabet-utf` or `%States-auto`, are ignored: states and labels are told apart by their positions. A label
 *  is one of
 * - `<eps>`, the epsilon transition;
 * - a character class `[items]`, the union of its items, or `[^items]`, every symbol from `\min` to `\max` but its
 *  items; an item is a letter `a` or a range `a-z` of letters, both inclusive;
 * - a single letter.
 *
 * A letter is one symbol, written as
 * - `\u{hex}`, the symbol with the hexadecimal number @c hex, at most @c 0xfffffffe;
 * - `\min` or `\max`, the symbols @c 0 and @c 0xfffffffe (@c EPSILON - 1, the last one of the alphabet);
 * - `\c` for a character @c c, the code point of @c c, which escapes `-`, `]`, `^`, `[`, and `\`;
 * - a character, its code point, read from UTF-8.
 *
 * Inside a class, an unescaped `]` ends the class, an unescaped `-` has to stand between two letters, and `^` is
 *  special only right after `[`. The character `"` is never a letter of a label: it is written `\u{22}`. An unquoted
 *  label holds none of the characters the tokenizer of the format splits at (white space, `#`, `&`, `|`, `!`, `(`,
 *  `)`) or rejects (`"`, `@`, `%`); a label with them is quoted, as `"[ #]"`, or writes them as `\u{...}`.
 */

#ifndef MATA_NFAINTV_BUILDER_HH
#define MATA_NFAINTV_BUILDER_HH

#include "mata/nfaintv/nfaintv.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"
#include "mata/parser/re2parser.hh"
#include "mata/utils/utils.hh"

#include <filesystem>
#include <istream>
#include <optional>
#include <ostream>
#include <span>
#include <string>
#include <string_view>

namespace mata::nfaintv {

/**
 * @brief Writes @p aut to @p output as an `@NFA-intervals` section, which @c builder::parse_from_mata() reads back.
 *
 * State @c n is named `qn`; every transition `source -[lo, hi]-> target` is a line `qsource [lo-hi] qtarget` (or
 *  `qsource [lo] qtarget` for a single symbol, `qsource <eps> qtarget` for epsilon), where the letters are digits and
 *  ASCII letters as they are and `\u{hex}` otherwise.
 */
void print_to_mata(const NfaIntv& aut, std::ostream& output);
/// @p aut as an `@NFA-intervals` section, see @c print_to_mata(const NfaIntv&, std::ostream&).
std::string print_to_mata(const NfaIntv& aut);

} // namespace mata::nfaintv

/**
 * Namespace providing options to build interval NFAs.
 */
namespace mata::nfaintv::builder {

/// Finds a @c std::string_view name without copying it.
using NameStateMap = utils::StringMap<State>;

/// The section type of interval NFAs in the `.mata` format.
inline constexpr std::string_view TYPE_NFA_INTERVALS{"NFA-intervals"};

/// Creates an automaton accepting only the single @p word.
NfaIntv create_single_word_nfa(const Word& word);

/// Creates an automaton accepting only the empty word.
NfaIntv create_empty_string_nfa();

/**
 * @brief Creates an automaton accepting every word over @p alphabet: a single initial and final state with a self-loop
 *  over each interval of @p alphabet.
 *
 * With an empty @p alphabet, the automaton accepts only the empty word, as @c nfa::builder::create_sigma_star_nfa()
 *  over an empty alphabet does.
 */
NfaIntv create_sigma_star_nfa(std::span<const Interval> alphabet = {});

/**
 * @brief Creates a Tabakov-Vardi random NFA over the symbols @c 0 to @p alphabet_size - 1, the one
 *  @c nfa::builder::create_random_nfa_tabakov_vardi() creates from the same arguments.
 */
NfaIntv create_random_nfa_tabakov_vardi(
	size_t num_of_states,
	size_t alphabet_size,
	double states_transitions_ratio_per_symbol,
	double final_state_density,
	const std::optional<unsigned int>& seed = std::nullopt
);

/**
 * @brief Loads an automaton from a parsed `@NFA-intervals` section, see the file documentation for the labels.
 *
 * `%Initial` and `%Final` are plain lists of state names, and a body line is `source label target` or
 *  `source label | label | ... target`. State names are arbitrary strings, as in @c nfa::builder::construct() of a
 *  @c parser::ParsedSection, and get their states as there; @p state_map is read and filled as there.
 * @throws std::runtime_error A section of another type, a malformed transition, or a malformed label.
 */
NfaIntv construct(const parser::ParsedSection& parsec, NameStateMap* state_map = nullptr);

/**
 * @brief Loads an automaton from an intermediate automaton of an `@NFA-intervals` section, whose transitions carry
 *  one label each; see @c nfa::builder::construct() of an @c IntermediateAut for the states and @p state_map.
 * @throws std::runtime_error An intermediate automaton that is not an NFA over intervals, or a malformed label.
 */
NfaIntv construct(const IntermediateAut& inter_aut, NameStateMap* state_map = nullptr);
/// @c construct() of an @c IntermediateAut into @p result; version for the Python binding.
void construct(NfaIntv* result, const IntermediateAut& inter_aut, NameStateMap* state_map = nullptr);

/**
 * @brief Parses an interval NFA from a single `@NFA-intervals` section in @p nfa_in_mata.
 *
 * @param state_map If not @c nullptr, receives the map from state names to states, see @c construct().
 * @param keep_quotes Whether quoted state names keep their quotes, see @c mata::parser::parse_mf(); quoted labels
 *  read the same either way.
 * @throws std::runtime_error Parsing fails, also for any other formula of the final states than those above.
 */
NfaIntv parse_from_mata(const std::string& nfa_in_mata, NameStateMap* state_map = nullptr, bool keep_quotes = false);

/// @c parse_from_mata() of the whole @p nfa_stream.
/// @throws std::runtime_error Parsing fails.
NfaIntv parse_from_mata(std::istream& nfa_stream, NameStateMap* state_map = nullptr, bool keep_quotes = false);

/**
 * @brief @c parse_from_mata() of the file @p nfa_file.
 * @throws std::runtime_error @p nfa_file cannot be opened, or parsing fails.
 */
NfaIntv
	parse_from_mata(const std::filesystem::path& nfa_file, NameStateMap* state_map = nullptr, bool keep_quotes = false);

/**
 * @brief Creates an interval NFA from @p regex: the NFA of @c nfa::builder::create_from_regex() with the transitions
 *  over consecutive symbols with equal targets merged into intervals.
 * @throws std::invalid_argument Under the same conditions.
 */
NfaIntv create_from_regex(const std::string& regex, bool reduce = true);

/**
 * @brief Creates an interval NFA from @p regex with the conversion and post-processing steps chosen by @p options, as
 *  @c nfa::builder::create_from_regex() does.
 *
 * With @c Re2Options::keep_epsilon, the epsilon transitions are over @c EPSILON, the only epsilon of interval NFAs,
 *  whatever @c Re2Options::epsilon says.
 * @throws std::invalid_argument Under the conditions of the overload above.
 */
NfaIntv create_from_regex(const std::string& regex, const parser::Re2Options& options);

} // namespace mata::nfaintv::builder

#endif // MATA_NFAINTV_BUILDER_HH
