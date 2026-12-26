#include <algorithm>

#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using Simlib::Util::BinaryRelation;

extern "C" {

BinaryRelation* mcb_nft_compute_relation(const Nft* aut) {
	return guarded(
		[&] { return new BinaryRelation(mata::nft::algorithms::compute_relation(*aut)); },
		static_cast<BinaryRelation*>(nullptr)
	);
}

Nft* mcb_nft_reduce_with_renaming(const Nft* aut, uint32_t** words, size_t* len) {
	return boxed_nft([&] {
		mata::StateRenaming renaming;
		Nft result{mata::nft::reduce(*aut, &renaming)};
		*len = aut->num_of_states();
		*words = new uint32_t[*len];
		std::fill_n(*words, *len, mata::nft::Limits::max_state);
		for (const auto& [state, reduced] : renaming) { (*words)[state] = reduced; }
		return result;
	});
}

Nft* mcb_nft_reduce_bisimulation(const Nft* aut, const bool once, uint32_t** words, size_t* len) {
	return boxed_nft([&] {
		mata::StateRenaming renaming;
		Nft result{mata::nft::reduce(*aut, &renaming, {{"algorithm", once ? "bisimulation-once" : "bisimulation"}})};
		*len = aut->num_of_states();
		*words = new uint32_t[*len];
		std::fill_n(*words, *len, mata::nft::Limits::max_state);
		for (const auto& [state, reduced] : renaming) { (*words)[state] = reduced; }
		return result;
	});
}

void mcb_nft_simulation_free(BinaryRelation* relation) { delete relation; }

/// Canonical packing for exact comparison, outside the timed region.
uint32_t* mcb_nft_simulation_to_words(const BinaryRelation* relation, size_t* len) {
	return guarded(
		[&] {
			const size_t size{relation->size()};
			const size_t words_per_row{(size + 31) / 32};
			*len = 1 + size * words_per_row;
			auto* words = new uint32_t[*len];
			words[0] = static_cast<uint32_t>(size);
			uint32_t* out = words + 1;
			for (size_t r{0}; r < size; ++r) {
				for (size_t start{0}; start < size; start += 32) {
					uint32_t word{0};
					for (size_t c{start}; c < std::min(start + 32, size); ++c) {
						word |= static_cast<uint32_t>(relation->get(r, c)) << (c - start);
					}
					*out++ = word;
				}
			}
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // extern "C"
