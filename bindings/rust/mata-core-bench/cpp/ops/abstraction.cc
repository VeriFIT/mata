#include "glue.hh"

namespace {
// The bad-language predicate from tests/nfa/nfa.cc: (a|b)*b(a|b), with corpus symbols 0 and 1.
Nfa penultimate_one() {
	Nfa predicate{3, {0}, {2}};
	for (const mata::Symbol symbol : {0, 1}) {
		predicate.delta.add(0, symbol, 0);
		predicate.delta.add(1, symbol, 2);
	}
	predicate.delta.add(0, 1, 1);
	return predicate;
}
} // namespace

extern "C" {

Nfa* mcb_collapse_by_length(const Nfa* aut) {
	return boxed([&] {
		return mata::nfa::collapse_by_length(*aut, 3, {{"languages", "words"}, {"direction", "forward"}});
	});
}

Nfa* mcb_collapse_by_length_traces_backward(const Nfa* aut) {
	return boxed([&] {
		return mata::nfa::collapse_by_length(*aut, 3, {{"languages", "traces"}, {"direction", "backward"}});
	});
}

Nfa* mcb_collapse_by_predicates(const Nfa* aut) {
	return boxed([&] {
		return mata::nfa::collapse_by_predicates(
			*aut, {penultimate_one()}, {{"granularity", "states"}, {"direction", "forward"}}
		);
	});
}

Nfa* mcb_collapse_by_predicates_languages_backward(const Nfa* aut) {
	return boxed([&] {
		return mata::nfa::collapse_by_predicates(
			*aut, {penultimate_one()}, {{"granularity", "languages"}, {"direction", "backward"}}
		);
	});
}

} // extern "C"
