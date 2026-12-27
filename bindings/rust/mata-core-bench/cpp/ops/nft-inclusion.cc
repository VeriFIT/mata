#include <algorithm>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

namespace {

mata::nft::JumpMode jump_mode(const unsigned char mode) {
	if (mode == 0) { return mata::nft::JumpMode::RepeatSymbol; }
	if (mode == 1) { return mata::nft::JumpMode::AppendDontCares; }
	return mata::nft::JumpMode::NoJump;
}

uint32_t* copy_word(const mata::Run& witness, size_t* len) {
	*len = witness.word.size();
	auto* words = new uint32_t[*len];
	std::ranges::copy(witness.word, words);
	return words;
}

} // namespace

extern "C" {

int mcb_nft_is_included_unwound(const Nft* lhs, const Nft* rhs, unsigned char mode) {
	return guarded(
		[&] {
			return mata::nft::algorithms::is_included_antichains_unwound(*lhs, *rhs, nullptr, nullptr, jump_mode(mode))
					   ? 1
					   : 0;
		},
		-1
	);
}

uint32_t* mcb_nft_is_included_unwound_witness(const Nft* lhs, const Nft* rhs, unsigned char mode, size_t* len) {
	return guarded(
		[&] {
			mata::Run witness;
			const bool included{
				mata::nft::algorithms::is_included_antichains_unwound(*lhs, *rhs, nullptr, &witness, jump_mode(mode))
			};
			std::vector<uint32_t> words{included};
			words.insert(words.end(), witness.word.begin(), witness.word.end());
			words.push_back(mata::nft::Limits::max_state);
			words.insert(words.end(), witness.path.begin(), witness.path.end());
			*len = words.size();
			auto* result = new uint32_t[*len];
			std::ranges::copy(words, result);
			return result;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_is_included_witness(const Nft* lhs, const Nft* rhs, unsigned char mode, bool* included, size_t* len) {
	return guarded(
		[&] {
			mata::Run witness;
			*included = mata::nft::is_included(*lhs, *rhs, &witness, nullptr, jump_mode(mode));
			return copy_word(witness, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_is_included_naive(const Nft* lhs, const Nft* rhs, bool adc, bool* included, size_t* len) {
	using mata::nft::JumpMode;
	return guarded(
		[&] {
			mata::Run witness;
			*included = mata::nft::algorithms::is_included_naive(
				*lhs, *rhs, nullptr, &witness, adc ? JumpMode::AppendDontCares : JumpMode::RepeatSymbol
			);
			return copy_word(witness, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

// The body of algorithms::is_universal_naive, which is not exported by libmata.
uint32_t* mcb_nft_is_universal_naive(const Nft* aut, bool* universal, size_t* len) {
	return guarded(
		[&] {
			const mata::EnumAlphabet alphabet{mata::utils::OrdVector<mata::Symbol>{aut->delta.get_used_symbols_vec()}};
			const Nft complement = mata::nft::complement(*aut, alphabet);
			mata::Run witness;
			*universal = complement.is_lang_empty(&witness);
			return copy_word(witness, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // extern "C"
