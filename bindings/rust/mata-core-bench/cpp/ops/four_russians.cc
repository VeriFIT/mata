#include "glue.hh"
#include "mata/nfa/algorithms.hh"

using mata::nfa::algorithms::DeterminizationReduction;

extern "C" {

Nfa* mcb_determinize(const Nfa* aut) {
	return boxed([&] { return mata::nfa::determinize(*aut); });
}

Nfa* mcb_determinize_callback(const Nfa* aut) {
	return boxed([&] {
		size_t discoveries = 0;
		return mata::nfa::algorithms::determinize_four_russians(
			*aut, {}, nullptr, [&](const Nfa&, mata::State, const mata::StateSet&) { return ++discoveries < 8; }
		);
	});
}

Nfa* mcb_determinize_block_size(const Nfa* aut, const unsigned block_size) {
	return boxed([&] { return mata::nfa::algorithms::determinize_four_russians(*aut, {.block_size = block_size}); });
}

/// The reduction with a fixed block size, which only determinize_four_russians() takes.
Nfa* mcb_determinize_adaptive_block_size(const Nfa* aut, const unsigned block_size) {
	return boxed([&] {
		return mata::nfa::algorithms::determinize_four_russians(
			*aut, {.block_size = block_size, .reduction = DeterminizationReduction::Adaptive}
		);
	});
}

} // extern "C"
