/** @file
 * @brief Parser of regular expressions in the syntax of RE2, which it turns into automata.
 */

#ifndef MATA_RE2_PARSER_HH
#define MATA_RE2_PARSER_HH

#include <cstdint>
#include <string>

#include "mata/nfa/nfa.hh"

/// The encoding of a regular expression and of the words of its automaton.
enum class Encoding : std::uint8_t { Utf8 = 0, Latin1 = 1 << 5 };

namespace mata::parser {
/**
 * @brief Options of the conversion of a regex to an NFA and of the post-processing of the result.
 *
 * The defaults reproduce the behaviour of the overloads taking the individual parameters: epsilon transitions removed,
 *  the result trimmed and reduced by simulation reduction.
 */
struct Re2Options {
	/// Translate every instruction of the regex program to a state, with an @c epsilon transition for each step that
	///  consumes no symbol. Otherwise, the regex is converted directly to an NFA without epsilon transitions.
	bool keep_epsilon{false};
	Symbol epsilon{306}; ///< Symbol representing epsilon transitions.
	Encoding encoding{Encoding::Latin1}; ///< Encoding of the regex.
	/// Trim the created NFA. Without epsilon transitions, the conversion only creates states reachable from the initial
	///  state, and only a branch that can never match, such as '[^\x00-\xff]' in Latin1, leaves useless states behind.
	bool trim{true};
	/// Reduce the created NFA by simulation reduction. The reduction costs seconds on regexes with a few thousand
	///  states, where the conversion itself takes milliseconds; turn it off for large regexes and when the result is
	///  determinized anyway.
	bool reduce{true};
	/// Approximate memory budget in bytes of the program that a regex is compiled to. A non-positive value stands for
	///  the default of 8 MiB. The budget does not cover trimming and reduction.
	std::int64_t max_mem{0};
};

/**
 * @brief Creates NFA from a regular expression in the syntax of RE2
 *
 * At https://github.com/google/re2/wiki/Syntax, you can find the syntax
 * of regular expressions with following futher limitations:
 *  1) If you use UTF8 encoding, the created NFA will have the values of
 *     bytes instead of full symbols. For example, the character Ā whose
 *     Unicode code point is U+0100 and is represented in UTF8 as two
 *     bytes c4 80 will have two transitions, one with c4 followed with
 *     by 80, to encode it.
 *  2) The created automaton represents the language of the regex and
 *     is not expected to be used in regex matching. Therefore, stuff
 *     like ^, $, \b, etc. are ignored in the regex.
 *  3) Only the post-processing steps requested by @p options are run on the created automaton.
 *
 * @sa mata::nfa::builder::create_from_regex()
 *
 * @param pattern regex as a string
 * @param options conversion and post-processing options
 * @return Nfa corresponding to pattern
 * @throw std::invalid_argument on a regex that breaks the syntax, needs more memory than its budget, or gives an NFA
 * with more than 10 million transitions.
 */
nfa::Nfa create_nfa(const std::string& pattern, const Re2Options& options);

// version for python binding
void create_nfa(nfa::Nfa* nfa, const std::string& pattern, const Re2Options& options);

/**
 * @brief Creates NFA from a regular expression in the syntax of RE2
 *
 * Forwards to create_nfa(const std::string&, const Re2Options&) with a trimmed result.
 *
 * @param pattern regex as a string
 * @param use_epsilon whether to keep epsilon transitions in created NFA
 * @param epsilon_value symbol representing epsilon
 * @param use_reduce whether to reduce the result using simulation reduction
 * @param encoding encoding of the regex, default is Latin1
 * @return Nfa corresponding to pattern
 * @throw std::invalid_argument on a regex that breaks the syntax, needs more memory than its budget, or gives an NFA
 * with more than 10 million transitions.
 */
nfa::Nfa create_nfa(
	const std::string& pattern,
	bool use_epsilon = false,
	Symbol epsilon_value = 306,
	bool use_reduce = true,
	Encoding encoding = Encoding::Latin1
);

// version for python binding
void create_nfa(
	nfa::Nfa* nfa,
	const std::string& pattern,
	bool use_epsilon = false,
	Symbol epsilon_value = 306,
	bool use_reduce = true,
	Encoding encoding = Encoding::Latin1
);
} // namespace mata::parser

#endif // MATA_RE2PARSER_HH
