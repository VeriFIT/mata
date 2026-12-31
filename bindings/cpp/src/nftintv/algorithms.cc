/** @file
 * @brief Concrete algorithms on interval NFTs. Those that need the same symbols in all the transitions they compare run
 *  @c mata::nft on the NFTs numbered by an @c AlphabetPartition, or widen exactly where that is required.
 */

#include "mata/nftintv/algorithms.hh"

#include "mata/alphabet.hh"
#include "mata/nftintv/operations.hh"
#include "mata/nftintv/partition.hh"
#include "mata/utils/assert.hh"

#include <utility>

using namespace mata::nftintv;
using mata::EnumAlphabet;
using mata::nft::Nft;
using mata::utils::OrdVector;

namespace nft = mata::nft;
namespace nfa = mata::nfa;
namespace nft_algorithms = mata::nft::algorithms;

namespace {

/// The numbers of @p alphabet, or of every label of @p aut when @p alphabet is empty.
OrdVector<Symbol>
	numbers_or_used(const AlphabetPartition& partition, const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return partition.to_numbers(alphabet); }
	return partition.to_numbers(get_used_intervals(aut));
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
	std::optional<EnumAlphabet> letters{};
	if (!alphabet.empty()) { letters.emplace(partition.to_numbers(alphabet)); }
	const bool included{algorithm(
		partition.to_nft(smaller), partition.to_nft(bigger), letters.has_value() ? &*letters : nullptr, cex, jump_mode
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
