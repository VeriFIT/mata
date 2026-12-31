/** @file
 * @brief Left and right quotients of an NFA language by another NFA language.
 */

#include <utility>

#include "../ffi/bridge/ops.hh"
#include "../ffi/check.hh"
#include "mata/nfa/nfa.hh"

namespace mata::nfa {

Nfa left_quotient(const Nfa& nfa, const Nfa& prefixes, const Symbol first_epsilon) {
	return left_quotient(Nfa{nfa}, prefixes, first_epsilon);
}

Nfa left_quotient(Nfa&& nfa, const Nfa& prefixes, const Symbol first_epsilon) {
	// `prefixes` may be `nfa`, which is moved from below.
	if (&nfa == &prefixes) { return left_quotient(std::move(nfa), Nfa{prefixes}, first_epsilon); }
	Nfa result{std::move(nfa)};
	ffi::check(ffi::left_quotient(result, prefixes, first_epsilon));
	return result;
}

Nfa right_quotient(const Nfa& nfa, const Nfa& suffixes, const Symbol first_epsilon) {
	return right_quotient(Nfa{nfa}, suffixes, first_epsilon);
}

Nfa right_quotient(Nfa&& nfa, const Nfa& suffixes, const Symbol first_epsilon) {
	// `suffixes` may be `nfa`, which is moved from below.
	if (&nfa == &suffixes) { return right_quotient(std::move(nfa), Nfa{suffixes}, first_epsilon); }
	Nfa result{std::move(nfa)};
	ffi::check(ffi::right_quotient(result, suffixes, first_epsilon));
	return result;
}

} // namespace mata::nfa.
