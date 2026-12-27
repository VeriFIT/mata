#include "glue.hh"
#include "mata/nfa/algorithms.hh"

extern "C" {

Nfa* mcb_minimize_hopcroft(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::minimize_hopcroft(*aut); });
}

} // extern "C"
