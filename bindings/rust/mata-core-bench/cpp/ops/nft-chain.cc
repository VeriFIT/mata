#include <utility>
#include <vector>

#include "mata/nft/chain.hh"
#include "nft-glue.hh"

using mata::nft::ChainMinimization;
using mata::nft::State;

namespace {

/// The chain of the @p num_auts transducers @p auts, moved into the contiguous storage libmata's API takes. The
///  inputs are fresh copies of each run, so moving them costs a few pointer swaps instead of a deep copy.
std::vector<Nft> chain_of(Nft* const* auts, const size_t num_auts) {
	std::vector<Nft> chain{};
	chain.reserve(num_auts);
	for (size_t index{0}; index < num_auts; ++index) { chain.push_back(std::move(*auts[index])); }
	return chain;
}

} // namespace

extern "C" {

Nft* mcb_nft_compose_chain(Nft* const* auts, size_t num_auts) {
	return boxed_nft([&] { return mata::nft::compose_chain(chain_of(auts, num_auts)); });
}

Nft* mcb_nft_compose_chain_auto(Nft* const* auts, size_t num_auts) {
	return boxed_nft([&] { return mata::nft::compose_chain(chain_of(auts, num_auts), ChainMinimization::Auto); });
}

Nft* mcb_nft_compose_chain_always(Nft* const* auts, size_t num_auts) {
	return boxed_nft([&] { return mata::nft::compose_chain(chain_of(auts, num_auts), ChainMinimization::Always); });
}

int mcb_nft_is_compose_chain_lang_empty(Nft* const* auts, size_t num_auts) {
	return guarded([&] { return mata::nft::is_compose_chain_lang_empty(chain_of(auts, num_auts)) ? 1 : 0; }, -1);
}

/// @c apply_chain of the chain after the first transducer to the word that the first, a literal identity as in
///  automata-lib-bench's `apply_literal`, reads: the first transition of each state from an initial one to a final
///  one, at most one round per state.
Nft* mcb_nft_apply_chain_literal(Nft* const* auts, size_t num_auts) {
	return boxed_nft([&] {
		const Nft& literal{*auts[0]};
		mata::Word word{};
		if (!literal.initial.empty()) {
			State state{*literal.initial.begin()};
			for (size_t round{0}; round < literal.num_of_states() && !literal.final.contains(state); ++round) {
				const mata::nft::StatePost& post{literal.delta[state]};
				if (post.empty()) { break; }
				word.push_back(post.begin()->symbol);
				const mata::nft::StatePost& mid_post{literal.delta[*post.begin()->targets.begin()]};
				if (mid_post.empty()) { break; }
				state = *mid_post.begin()->targets.begin();
			}
		}
		return mata::nft::apply_chain(chain_of(auts + 1, num_auts - 1), word);
	});
}

} // extern "C"
