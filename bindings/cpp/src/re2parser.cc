/* re2parser.cc -- parser transforming re2 regular expressions to our Nfa
 *
 * Copyright (c) 2022 Michal Horky
 */

#include <string>

#include "ffi/bridge/regex.hh"
#include "ffi/check.hh"

#include "mata/nfa/nfa.hh"
#include "mata/parser/re2parser.hh"

mata::nfa::Nfa mata::parser::create_nfa(const std::string& pattern, const Re2Options& options) {
	const ffi::RegexOptions regex_options{
		.is_utf8 = options.encoding == Encoding::Utf8,
		.keep_epsilon = options.keep_epsilon,
		.epsilon = options.epsilon,
		.max_mem = options.max_mem
	};
	nfa::Nfa result{};
	ffi::check(ffi::regex_to_nfa(pattern, regex_options, result));
	if (options.reduce) { result = nfa::reduce(result); }
	// Not before the reduction, which can remove all transitions to a state.
	if (options.trim) { result.trim(); }

	return result;
}

void mata::parser::create_nfa(nfa::Nfa* nfa, const std::string& pattern, const Re2Options& options) {
	*nfa = create_nfa(pattern, options);
}

mata::nfa::Nfa mata::parser::create_nfa(
	const std::string& pattern,
	const bool use_epsilon,
	const mata::Symbol epsilon_value,
	const bool use_reduce,
	const Encoding encoding
) {
	return create_nfa(
		pattern, {.keep_epsilon = use_epsilon,
				  .epsilon = epsilon_value,
				  .encoding = encoding,
				  .trim = true,
				  .reduce = use_reduce}
	);
}

void mata::parser::create_nfa(
	nfa::Nfa* nfa,
	const std::string& pattern,
	const bool use_epsilon,
	const mata::Symbol epsilon_value,
	const bool use_reduce,
	const Encoding encoding
) {
	*nfa = create_nfa(pattern, use_epsilon, epsilon_value, use_reduce, encoding);
}
