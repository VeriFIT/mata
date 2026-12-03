/** @file
 * @brief Concrete algorithms on interval NFTs. Symbol-aware ones run @c mata::nft on the NFTs numbered by an
 *  @c AlphabetPartition.
 */

#include "mata/nftintv/algorithms.hh"

#include "mata/alphabet.hh"
#include "mata/nftintv/partition.hh"

#include <cstdint>
#include <utility>

using namespace mata::nftintv;
using mata::EnumAlphabet;
using mata::nft::Nft;
using mata::utils::OrdVector;

namespace nft_algorithms = mata::nft::algorithms;

namespace {

/// The numbers of @p alphabet, or of every label of @p aut when @p alphabet is empty.
OrdVector<Symbol>
	numbers_or_used(const AlphabetPartition& partition, const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return partition.to_numbers(alphabet); }
	std::vector<Interval> used{};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source].entries()) { used.push_back(entry.interval()); }
	}
	return partition.to_numbers(used);
}

} // namespace

NftIntv algorithms::minimize_brzozowski(const NftIntv& aut) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nft(nft_algorithms::minimize_brzozowski(partition.to_nft(aut)));
}

NftIntv algorithms::complement_classical(
	const NftIntv& aut, const std::span<const Interval> symbols, const bool minimize_during_determinization
) {
	const AlphabetPartition partition{{aut}, symbols};
	return partition.from_nft(
		nft_algorithms::complement_classical(
			partition.to_nft(aut), numbers_or_used(partition, aut, symbols), minimize_during_determinization
		)
	);
}

namespace {

using InclusionAlgorithm = bool (*)(const Nft&, const Nft&, const mata::Alphabet*, Run*, JumpMode);

bool is_included_with(
	const InclusionAlgorithm algorithm,
	const NftIntv& smaller,
	const NftIntv& bigger,
	const std::span<const Interval> alphabet,
	Run* const cex,
	const JumpMode jump_mode
) {
	const AlphabetPartition partition{{smaller, bigger}, alphabet};
	std::optional<EnumAlphabet> numbered_alphabet{};
	if (!alphabet.empty()) { numbered_alphabet.emplace(partition.to_numbers(alphabet)); }
	const bool included{algorithm(
		partition.to_nft(smaller), partition.to_nft(bigger), numbered_alphabet ? &*numbered_alphabet : nullptr, cex,
		jump_mode
	)};
	if (!included && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return included;
}

} // namespace

bool algorithms::is_included_naive(
	const NftIntv& smaller,
	const NftIntv& bigger,
	const std::span<const Interval> alphabet,
	Run* const cex,
	const JumpMode jump_mode
) {
	return is_included_with(nft_algorithms::is_included_naive, smaller, bigger, alphabet, cex, jump_mode);
}

bool algorithms::is_included_antichains(
	const NftIntv& smaller,
	const NftIntv& bigger,
	const std::span<const Interval> alphabet,
	Run* const cex,
	const JumpMode jump_mode
) {
	return is_included_with(nft_algorithms::is_included_antichains, smaller, bigger, alphabet, cex, jump_mode);
}

bool algorithms::is_included_antichains_unwound(
	const NftIntv& smaller,
	const NftIntv& bigger,
	const std::span<const Interval> alphabet,
	Run* const cex,
	const JumpMode jump_mode
) {
	return is_included_with(nft_algorithms::is_included_antichains_unwound, smaller, bigger, alphabet, cex, jump_mode);
}

bool algorithms::is_universal_naive(const NftIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	const AlphabetPartition partition{{aut}, alphabet};
	const Nft complement{
		nft_algorithms::complement_classical(partition.to_nft(aut), numbers_or_used(partition, aut, alphabet))
	};
	const bool universal{complement.is_lang_empty(cex)};
	if (!universal && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return universal;
}

bool algorithms::is_universal_antichains(const NftIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	const AlphabetPartition partition{{aut}, alphabet};
	const EnumAlphabet numbered_alphabet{numbers_or_used(partition, aut, alphabet)};
	const bool universal{nft_algorithms::is_universal_antichains(partition.to_nft(aut), numbered_alphabet, cex)};
	if (!universal && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return universal;
}

Simlib::Util::BinaryRelation algorithms::compute_relation(const NftIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nft_algorithms::compute_relation(partition.to_nft(aut), params);
}

NftIntv algorithms::composition_product(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	return NftIntv::from_nft(
		nft_algorithms::composition_product(
			lhs.to_nft(), rhs.to_nft(), final_condition, jump_mode, lhs_first_aux_state, rhs_first_aux_state
		)
	);
}

NftIntv algorithms::concatenate_eps(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return NftIntv::from_nft(
		nft_algorithms::concatenate_eps(
			lhs.to_nft(), rhs.to_nft(), epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
		)
	);
}

NftIntv algorithms::concatenate_eps(
	NftIntv&& lhs,
	const NftIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	// Widen both before clearing lhs, so an aliased rhs keeps its own copy.
	Nft expanded_lhs{lhs.to_nft()};
	const Nft expanded_rhs{rhs.to_nft()};
	lhs.clear();
	return NftIntv::from_nft(
		nft_algorithms::concatenate_eps(
			std::move(expanded_lhs), expanded_rhs, epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
		)
	);
}

NftIntv algorithms::concatenate_eps(
	NftIntv&& lhs,
	NftIntv&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	Nft expanded_lhs{lhs.to_nft()};
	Nft expanded_rhs{rhs.to_nft()};
	lhs.clear();
	rhs.clear();
	return NftIntv::from_nft(
		nft_algorithms::concatenate_eps(
			std::move(expanded_lhs), std::move(expanded_rhs), epsilon, use_epsilon, lhs_state_renaming,
			rhs_state_renaming
		)
	);
}

NftIntv algorithms::compose_general(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return NftIntv::from_nft(
		nft_algorithms::compose_general(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode,
			normalization
		)
	);
}

NftIntv algorithms::compose_general_reference(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return NftIntv::from_nft(
		nft_algorithms::compose_general_reference(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode,
			normalization
		)
	);
}

std::optional<NftIntv> algorithms::compose_general_direct(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	std::optional<Nft> result{nft_algorithms::compose_general_direct(
		lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	)};
	if (!result.has_value()) { return std::nullopt; }
	return NftIntv::from_nft(*result);
}

NftIntv algorithms::compose_fast(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return NftIntv::from_nft(
		nft_algorithms::compose_fast(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_level, rhs_sync_level, project_out_sync_levels, jump_mode,
			normalization
		)
	);
}

NftIntv algorithms::compose_fast_no_jump(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	return NftIntv::from_nft(
		nft_algorithms::compose_fast_no_jump(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_level, rhs_sync_level, project_out_sync_levels, normalization
		)
	);
}
