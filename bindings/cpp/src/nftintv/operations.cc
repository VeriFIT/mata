/** @file
 * @brief Operations on interval NFTs.
 */

#include "mata/nftintv/operations.hh"
#include "../combine.hh"
#include "../ffi/bridge/intervals.hh"
#include "../ffi/bridge/nft.hh"
#include "../ffi/check.hh"
#include "../parameter.hh"
#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/partition.hh"

#include <algorithm>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace mata::nftintv {

// Defined with the interval NFT reader and writer.
void print_to_mata(const NftIntv& aut, std::ostream& output);

namespace {

/// The alphabet of @c complement(): @p alphabet, or the ordinary intervals @p aut uses.
std::vector<Interval> complement_alphabet(const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return {alphabet.begin(), alphabet.end()}; }
	std::vector<Interval> ordinary{};
	for (const Interval interval : get_used_intervals(aut)) {
		if (interval.lo < DONT_CARE) {
			ordinary.push_back({interval.lo, std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1))});
		}
	}
	return ordinary;
}

} // namespace

NftIntv union_nondet(const NftIntv& lhs, const NftIntv& rhs) { return mata::internal::union_nondet(lhs, rhs); }

NftIntv union_nondet(NftIntv&& lhs, const NftIntv& rhs) { return mata::internal::union_nondet(std::move(lhs), rhs); }

NftIntv union_nondet(NftIntv&& lhs, NftIntv&& rhs) {
	return mata::internal::union_nondet(std::move(lhs), std::move(rhs));
}

NftIntv complement(const NftIntv& aut, const std::span<const Interval> alphabet, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}, alphabet};
	return partition.from_nft(
		nft::complement(partition.to_nft(aut), partition.to_numbers(complement_alphabet(aut, alphabet)), params)
	);
}

NftIntv determinize(const NftIntv& aut, SubsetMap* const subset_map) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nft(nft::determinize(partition.to_nft(aut), subset_map));
}

// Simulation and its quotient read numbers as opaque labels and keep every jump whole, so jump labels need no
//  singleton classes: a numbered jump keeps standing for the union of the jumps of the symbols of its class.
NftIntv reduce(const NftIntv& aut, StateRenaming* const state_renaming, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}, {}, JumpClasses::Labels};
	return partition.from_nft(nft::reduce(partition.to_nft(aut), state_renaming, params));
}

bool is_included(
	const NftIntv& smaller,
	const NftIntv& bigger,
	Run* const cex,
	const std::span<const Interval> alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const auto algorithm{parameter::choose<decltype(&algorithms::is_included_naive)>(
		params, "algorithm", __func__,
		{{"naive", algorithms::is_included_naive}, {"antichains", algorithms::is_included_antichains}}
	)};
	return algorithm(smaller, bigger, alphabet, cex, jump_mode);
}

bool are_equivalent(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::span<const Interval> alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const AlphabetPartition partition{{lhs, rhs}, alphabet};
	std::optional<EnumAlphabet> letters{};
	if (!alphabet.empty()) { letters.emplace(partition.to_numbers(alphabet)); }
	return nft::are_equivalent(
		partition.to_nft(lhs), partition.to_nft(rhs), letters.has_value() ? &*letters : nullptr, jump_mode, params
	);
}

bool are_equivalent(const NftIntv& lhs, const NftIntv& rhs, const JumpMode jump_mode, const ParameterMap& params) {
	return are_equivalent(lhs, rhs, std::span<const Interval>{}, jump_mode, params);
}

NftIntv revert(const NftIntv& aut) {
	NftIntv result{};
	ffi::check(ffi::nft_revert(aut, result));
	return result;
}

NftIntv invert_levels(const NftIntv& aut, const JumpMode jump_mode) {
	NftIntv result{};
	ffi::check(ffi::nft_invert_levels(aut, jump_mode, result));
	return result;
}

NftIntv remove_epsilon(const NftIntv& aut, const Symbol epsilon) { return NftIntv{aut}.remove_epsilon(epsilon); }

NftIntv project_out(const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	NftIntv result{};
	ffi::check(ffi::nft_project_out(aut, levels_to_project, jump_mode, result));
	return result;
}

NftIntv project_out(const NftIntv& aut, const Level level_to_project, const JumpMode jump_mode) {
	return project_out(aut, utils::OrdVector<Level>{level_to_project}, jump_mode);
}

NftIntv project_to(const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	NftIntv result{};
	ffi::check(ffi::nft_project_to(aut, levels_to_project, jump_mode, result));
	return result;
}

NftIntv project_to(const NftIntv& aut, const Level level_to_project, const JumpMode jump_mode) {
	return project_to(aut, utils::OrdVector<Level>{level_to_project}, jump_mode);
}

NftIntv insert_levels(
	const NftIntv& aut,
	const BoolVector& new_levels_mask,
	const std::span<const std::vector<Interval>> new_level_alphabets,
	const JumpMode jump_mode
) {
	if (const size_t num_of_new_levels{static_cast<size_t>(std::ranges::count(new_levels_mask, true))};
		!new_level_alphabets.empty() && new_level_alphabets.size() != num_of_new_levels) {
		throw std::invalid_argument(
			"insert_levels(): new_level_alphabets must either be empty or have exactly one alphabet per "
			"newly-inserted level (expected " +
			std::to_string(num_of_new_levels) + ", got " + std::to_string(new_level_alphabets.size()) + ")"
		);
	}

	NftIntv result{};
	ffi::check(ffi::nft_insert_levels(aut, new_levels_mask, jump_mode, result));
	return result;
}

NftIntv insert_level(
	const NftIntv& aut,
	const Level new_level,
	const std::span<const Interval> /*new_level_alphabet*/,
	const JumpMode jump_mode
) {
	NftIntv result{};
	ffi::check(ffi::nft_insert_level(aut, new_level, jump_mode, result));
	return result;
}

std::vector<Interval> get_used_intervals(const NftIntv& aut, const std::optional<Level> level) {
	std::vector<Interval> intervals{};
	ffi::check(ffi::nft_used_symbols(aut, level, intervals));
	return intervals;
}

bool has_epsilon_cycle(const NftIntv& aut) {
	bool has_cycle{false};
	ffi::check(ffi::nft_has_epsilon_cycle(aut, has_cycle));
	return has_cycle;
}

std::ostream& operator<<(std::ostream& os, const NftIntv& aut) {
	print_to_mata(aut, os);
	return os;
}

NftIntv concatenate(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(lhs, rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

NftIntv concatenate(
	NftIntv&& lhs,
	const NftIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

NftIntv concatenate(
	NftIntv&& lhs,
	NftIntv&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), std::move(rhs), EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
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
	return mata::internal::concatenate_eps(
		lhs, rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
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
	return mata::internal::concatenate_eps(
		std::move(lhs), rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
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
	return mata::internal::concatenate_eps(
		std::move(lhs), std::move(rhs), epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

NftIntv& NftIntv::concatenate(const NftIntv& aut) & {
	check_num_of_states(num_of_states() + aut.num_of_states());
	return concatenate(mata::internal::parts_of(aut));
}

NftIntv& NftIntv::concatenate(NftIntv&& aut) & {
	// Self-concatenation: one controlled snapshot of the operand; `this` keeps its own content.
	if (this == &aut) { return concatenate(mata::internal::parts_of(aut)); }
	mata::internal::concatenate(*this, aut);
	return *this;
}

NftIntv concatenate_nth_power(NftIntv nft_to_concatenate, const unsigned power) {
	return mata::internal::concatenate_nth_power(nft_to_concatenate, power);
}

} // namespace mata::nftintv
