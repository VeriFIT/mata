#include <array>

#include "glue.hh"
#include "mata/nfa/algorithms.hh"

extern "C" {

Nfa* mcb_complement_classical(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::complement_classical(*aut, aut->delta.get_used_symbols_vec()); });
}

Nfa* mcb_minimize_auto(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::minimize_auto(*aut); });
}

Nfa* mcb_minimize_brzozowski(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::minimize_brzozowski(*aut); });
}

Nfa* mcb_complement_dispatch(const Nfa* aut, const int algorithm) {
	return boxed([&] {
		const char* const name{algorithm == 0 ? "classical" : "brzozowski"};
		return mata::nfa::complement(*aut, aut->delta.get_used_symbols_vec(), {{"algorithm", name}});
	});
}

Nfa* mcb_minimize_hopcroft_nondet(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::minimize_hopcroft_nondet(*aut); });
}

Nfa* mcb_minimize_dispatch(const Nfa* aut, const int algorithm) {
	return boxed([&] {
		const std::array names{"auto", "hopcroft_nondet", "hopcroft", "brzozowski"};
		return mata::nfa::minimize(*aut, {{"algorithm", names.at(algorithm)}});
	});
}

} // extern "C"
