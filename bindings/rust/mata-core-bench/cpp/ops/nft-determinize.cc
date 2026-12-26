#include <algorithm>
#include <stdexcept>
#include <string_view>

#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

namespace {

/// The symbols on the transitions of @p aut, as the Rust side computes them inside its timed region.
mata::utils::OrdVector<mata::Symbol> used_symbols(const Nft& aut) {
	return mata::utils::OrdVector<mata::Symbol>{aut.delta.get_used_symbols_vec()};
}

} // namespace

extern "C" {

Nft* mcb_nft_determinize(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::determinize(*aut); });
}

Nft* mcb_nft_determinize_with_subset_map(const Nft* aut, uint32_t** map, size_t* len) {
	return boxed_nft([&] {
		mata::SubsetMap subsets;
		Nft result = mata::nft::determinize(*aut, &subsets);
		std::vector<const mata::StateSet*> by_state(result.num_of_states());
		*len = by_state.size();
		for (const auto& [subset, state] : subsets) {
			by_state[state] = &subset;
			*len += subset.size();
		}
		auto* words = new uint32_t[*len];
		auto* next = words;
		for (const auto* subset : by_state) {
			*next++ = subset == nullptr ? 0U : static_cast<uint32_t>(subset->size());
			if (subset != nullptr) { next = std::ranges::copy(*subset, next).out; }
		}
		*map = words;
		return result;
	});
}

Nft* mcb_nft_minimize(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::minimize(*aut); });
}

Nft* mcb_nft_minimize_with(const Nft* aut, int algorithm, bool append_dont_cares, bool* nondeterministic) {
	using mata::nft::JumpMode;
	constexpr const char* names[]{"auto", "brzozowski", "hopcroft", "hopcroft_nondet"};
	return boxed_nft([&] {
		try {
			return mata::nft::minimize(
				*aut, append_dont_cares ? JumpMode::AppendDontCares : JumpMode::RepeatSymbol,
				{{"algorithm", names[algorithm]}}
			);
		} catch (const std::invalid_argument& ex) {
			if (!std::string_view{ex.what()}.starts_with("mata::nfa::algorithms::minimize_hopcroft() requires")) {
				throw;
			}
			*nondeterministic = true;
			return Nft{};
		}
	});
}

Nft* mcb_nft_minimize_brzozowski(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::algorithms::minimize_brzozowski(*aut); });
}

Nft* mcb_nft_reduce(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::reduce(*aut); });
}

Nft* mcb_nft_complement(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::complement(*aut, used_symbols(*aut)); });
}

int mcb_nft_is_universal(const Nft* aut) {
	return guarded([&] { return aut->is_universal(mata::EnumAlphabet{used_symbols(*aut)}) ? 1 : 0; }, -1);
}

uint32_t* mcb_nft_is_universal_witness(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			const mata::utils::OrdVector symbols{used_symbols(*aut)};
			mata::Run witness;
			const bool universal = aut->is_universal(mata::EnumAlphabet{symbols}, &witness);
			const bool rejected = !universal && !aut->is_in_lang(witness.word);
			// Any rejected word is a valid witness; antichain traversal order need not match.
			std::vector<uint32_t> out{static_cast<uint32_t>(universal), static_cast<uint32_t>(rejected)};
			out.insert(out.end(), witness.word.begin(), witness.word.end());
			*len = out.size();
			auto* result = new uint32_t[out.size()];
			std::ranges::copy(out, result);
			return result;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // extern "C"
