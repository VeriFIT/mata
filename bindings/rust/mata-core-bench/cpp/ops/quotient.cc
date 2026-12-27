#include "glue.hh"

extern "C" {

Nfa* mcb_left_quotient(const Nfa* nfa, const Nfa* prefixes) {
	return boxed([&] { return mata::nfa::left_quotient(*nfa, *prefixes); });
}

Nfa* mcb_right_quotient(const Nfa* nfa, const Nfa* suffixes) {
	return boxed([&] { return mata::nfa::right_quotient(*nfa, *suffixes); });
}

} // extern "C"
