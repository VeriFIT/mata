/** @file
 * @brief Concrete algorithms on interval NFTs. Concatenation is native; other symbol-aware ones run @c mata::nft on
 *  the NFTs numbered by an @c AlphabetPartition or widen exactly where that is required.
 */

#include "mata/nftintv/algorithms.hh"

#include "../nft/nft-internal.hh"
#include "mata/alphabet.hh"
#include "mata/nftintv/partition.hh"
#include "mata/utils/assert.hh"
#include "nftintv-internal.hh"

#include <algorithm>
#include <cstdint>
#include <type_traits>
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
	std::vector<Interval> used{};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source].entries()) { used.push_back(entry.interval()); }
	}
	return partition.to_numbers(used);
}

/// Whether the concatenation of @p lhs and @p rhs has no state of either operand, i.e., is the empty transducer.
bool concatenation_is_empty(const NftIntv& lhs, const NftIntv& rhs) {
	return lhs.num_of_states() == 0 || rhs.num_of_states() == 0 || lhs.initial.empty() || lhs.final.empty() ||
		   rhs.initial.empty() || rhs.final.empty();
}

/// Shared body of every @c concatenate_eps() overload, as @c nft::algorithms::concatenate_eps() has it: consumes
///  @p lhs, and @p rhs only when it is passed as an rvalue. The operands must not be aliased.
template <typename RhsNft>
NftIntv concatenate_eps_consuming(
	NftIntv&& lhs,
	RhsNft&& rhs,
	// By value: `epsilon` may name an entry of a requested renaming map, which is cleared and refilled below.
	const Symbol epsilon,
	const bool use_epsilon,
	StateRenaming* lhs_state_renaming,
	StateRenaming* rhs_state_renaming
) {
	constexpr bool consume_rhs{!std::is_const_v<std::remove_reference_t<RhsNft>>};
	MATA_ASSERT(lhs.levels.num_of_levels == rhs.levels.num_of_levels);
	const size_t num_of_levels{lhs.levels.num_of_levels};
	const size_t rhs_num_of_levels{rhs.levels.num_of_levels};
	const size_t lhs_states_num{lhs.num_of_states()};
	const size_t rhs_states_num{rhs.num_of_states()};

	auto output_renamings = [&] {
		if (lhs_state_renaming != nullptr) {
			lhs_state_renaming->clear();
			lhs_state_renaming->reserve(lhs_states_num);
			for (State state{0}; state < lhs_states_num; ++state) { lhs_state_renaming->emplace(state, state); }
		}
		if (rhs_state_renaming != nullptr) {
			rhs_state_renaming->clear();
			rhs_state_renaming->reserve(rhs_states_num);
			for (State state{0}; state < rhs_states_num; ++state) {
				rhs_state_renaming->emplace(state, static_cast<State>(lhs_states_num) + state);
			}
		}
	};

	// The combined state count and rhs shift must be representable before construction, also on the empty return.
	if (nfa::Limits::max_num_of_states - lhs_states_num < rhs_states_num) { nfa::throw_state_overflow(); }
	if (concatenation_is_empty(lhs, rhs)) {
		output_renamings();
		lhs = NftIntv::with_levels(num_of_levels);
		if constexpr (consume_rhs) { rhs = NftIntv::with_levels(rhs_num_of_levels); }
		return NftIntv::with_levels(num_of_levels);
	}

	const size_t result_num_of_states{lhs_states_num + rhs_states_num};
	output_renamings();

	mata::utils::SparseSet<State> lhs_final_states{std::move(lhs.final)};
	NftIntv result{NftIntv::with_levels(num_of_levels)};
	result.delta = std::move(lhs.delta);
	result.initial = std::move(lhs.initial);
	result.levels = std::move(lhs.levels);
	lhs = NftIntv::with_levels(num_of_levels);

	const auto offset{static_cast<State>(lhs_states_num)};
	internal::append_shifted(result.delta, rhs.delta, offset);
	nft::internal::append_shifted_levels(result.levels, lhs_states_num, rhs.levels, rhs_states_num);
	result.add_state(static_cast<State>(result_num_of_states - 1));

	// Share one epsilon chain per lhs final state across all rhs initial states, the multi-target edge in one append
	//  so it need not sort the symbols per target.
	std::vector<State> shifted_rhs_initials{};
	shifted_rhs_initials.reserve(rhs.initial.size());
	for (const State rhs_initial_state : rhs.initial) { shifted_rhs_initials.push_back(offset + rhs_initial_state); }
	std::ranges::sort(shifted_rhs_initials);
	const Targets initial_targets{shifted_rhs_initials.begin(), shifted_rhs_initials.end()};
	const Interval epsilon_interval{epsilon};
	const auto add_initial_targets = [&](const State state) {
		IntervalPost& post{result.delta.mutable_post(state)};
		if (post.empty() || post.entries().back().hi < epsilon) {
			post.append(epsilon_interval, initial_targets);
			return;
		}
		for (const State target : initial_targets) { result.delta.add(state, epsilon_interval, target); }
	};
	for (const State lhs_final_state : lhs_final_states) {
		if (num_of_levels == 1) {
			add_initial_targets(lhs_final_state);
			continue;
		}
		State source{lhs_final_state};
		Level level{result.levels[source]};
		for (size_t level_index{1}; level_index < num_of_levels; ++level_index) {
			level = result.levels.next_level_after(level);
			const State inner_state{result.add_state_with_level(level)};
			result.delta.add(source, epsilon_interval, inner_state);
			source = inner_state;
		}
		add_initial_targets(source);
	}

	result.final = std::move(lhs_final_states);
	result.final.clear();
	for (const State rhs_final_state : rhs.final) { result.final.insert(offset + rhs_final_state); }
	if constexpr (consume_rhs) { rhs = NftIntv::with_levels(rhs_num_of_levels); }

	if (!use_epsilon) { result.remove_epsilon(epsilon); }
	return result;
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
	MATA_ASSERT(lhs.levels.num_of_levels == rhs.levels.num_of_levels);
	if (concatenation_is_empty(lhs, rhs)) {
		// Do not clone a possibly large lhs only to throw it away; the maps are filled also for the empty result.
		if (nfa::Limits::max_num_of_states - lhs.num_of_states() < rhs.num_of_states()) { nfa::throw_state_overflow(); }
		if (lhs_state_renaming != nullptr) {
			lhs_state_renaming->clear();
			lhs_state_renaming->reserve(lhs.num_of_states());
			for (State state{0}; state < lhs.num_of_states(); ++state) { lhs_state_renaming->emplace(state, state); }
		}
		if (rhs_state_renaming != nullptr) {
			rhs_state_renaming->clear();
			rhs_state_renaming->reserve(rhs.num_of_states());
			for (State state{0}; state < rhs.num_of_states(); ++state) {
				rhs_state_renaming->emplace(state, static_cast<State>(lhs.num_of_states()) + state);
			}
		}
		return NftIntv::with_levels(lhs.levels.num_of_levels);
	}
	// The one intentional copy: the parts of lhs that the result is built on. The copy cannot alias rhs.
	return concatenate_eps_consuming(
		NftIntv{lhs.delta, lhs.initial, lhs.final, lhs.levels}, rhs, epsilon, use_epsilon, lhs_state_renaming,
		rhs_state_renaming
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
	if (&lhs == &rhs) {
		// Self-concatenation: one controlled snapshot of the right operand, then the consuming path.
		const NftIntv rhs_snapshot{rhs};
		return concatenate_eps_consuming(
			std::move(lhs), rhs_snapshot, epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
		);
	}
	return concatenate_eps_consuming(std::move(lhs), rhs, epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

NftIntv algorithms::concatenate_eps(
	NftIntv&& lhs,
	NftIntv&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	if (&lhs == &rhs) {
		return concatenate_eps(
			std::move(lhs), std::as_const(rhs), epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
		);
	}
	return concatenate_eps_consuming(
		std::move(lhs), std::move(rhs), epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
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
