/** @file
 * @brief Native no-jump fast composition, with exact widening elsewhere.
 *
 * A narrowed RepeatSymbol interval pending in a jump belongs in the joint-configuration identity. The native engine
 * deliberately does not handle such pending intervals: every jumped operand, and all general composition entry
 * points, keep the widened construction until that identity is represented without per-symbol state duplication.
 */

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/two-dimensional-map.hh"

#include <algorithm>
#include <cstdint>
#include <deque>
#include <format>
#include <optional>
#include <queue>
#include <stdexcept>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mata::nftintv {
namespace {

using Entry = IntervalPost::Entry;
using mata::nfaintv::IntervalPostBuilder;
using mata::utils::OrdVector;
using mata::utils::SparseSet;
using mata::utils::TwoDimensionalMap;

size_t count_result_levels(
	const NftIntv& lhs, const NftIntv& rhs, const size_t num_of_sync_levels, const bool project_out_sync_levels
) {
	const size_t removed{num_of_sync_levels * (project_out_sync_levels ? 2 : 1)};
	const size_t kept{lhs.levels.num_of_levels + rhs.levels.num_of_levels};
	return kept > removed ? kept - removed : 0;
}

void check_sync_level_in_range(
	const std::string_view caller, const std::string_view side, const NftIntv& aut, const Level level
) {
	if (level >= aut.levels.num_of_levels) {
		throw std::invalid_argument(
			std::format(
				"{}: synchronization level {} is out of range for the {} NFT with {} levels.", caller, level, side,
				aut.levels.num_of_levels
			)
		);
	}
}

void check_result_num_of_levels(
	const std::string_view caller,
	const NftIntv& lhs,
	const NftIntv& rhs,
	const size_t num_of_sync_levels,
	const bool project_out_sync_levels
) {
	if (count_result_levels(lhs, rhs, num_of_sync_levels, project_out_sync_levels) == 0) {
		throw std::invalid_argument(
			std::format(
				"{}: composing {} and {} levels on {} synchronization level(s){} leaves no levels.", caller,
				lhs.levels.num_of_levels, rhs.levels.num_of_levels, num_of_sync_levels,
				project_out_sync_levels ? " projected out" : ""
			)
		);
	}
}

void check_sync_levels(
	const std::string_view caller, const std::string_view side, const NftIntv& aut, const OrdVector<Level>& levels
) {
	if (std::ranges::adjacent_find(levels, std::greater_equal{}) != levels.end()) {
		throw std::invalid_argument(
			std::format("{}: the {} synchronization levels must be strictly increasing.", caller, side)
		);
	}
	check_sync_level_in_range(caller, side, aut, levels.back());
}

void validate_composition_request(
	const std::string_view caller,
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels
) {
	if (lhs_sync_levels.size() != rhs_sync_levels.size() || lhs_sync_levels.empty()) {
		throw std::invalid_argument(
			std::format(
				"{}: requires a non-empty pair of synchronization level vectors of the same size: got sizes {} and {}.",
				caller, lhs_sync_levels.size(), rhs_sync_levels.size()
			)
		);
	}
	check_sync_levels(caller, "lhs", lhs, lhs_sync_levels);
	check_sync_levels(caller, "rhs", rhs, rhs_sync_levels);
	check_result_num_of_levels(caller, lhs, rhs, lhs_sync_levels.size(), project_out_sync_levels);
}

void normalize_fully(NftIntv& result, const JumpMode jump_mode) {
	if (jump_mode == JumpMode::NoJump) { result = remove_epsilon(result); }
	result.trim();
	result = reduce(result);
}

enum class SynchronizationType : uint8_t {
	Undefined = 0b0000'0000,
	OnlyOnSymbol = 0b0000'0001,
	OnlyOnEpsilon = 0b0000'0010,
	OnEpsilonAndSymbol = 0b0000'0011,
	UnderComputation = 0b0000'0100,
};
SynchronizationType operator|(const SynchronizationType lhs, const SynchronizationType rhs) {
	return static_cast<SynchronizationType>(static_cast<uint8_t>(lhs) | static_cast<uint8_t>(rhs));
}
SynchronizationType& operator|=(SynchronizationType& lhs, const SynchronizationType rhs) {
	lhs = lhs | rhs;
	return lhs;
}
bool exist_intersection(const SynchronizationType lhs, const SynchronizationType rhs) {
	return (static_cast<uint8_t>(lhs) & static_cast<uint8_t>(rhs)) != 0;
}
bool exist_synchronization(const SynchronizationType lhs, const SynchronizationType rhs) {
	return exist_intersection(lhs, SynchronizationType::OnlyOnSymbol) &&
		   exist_intersection(rhs, SynchronizationType::OnlyOnSymbol);
}

uint64_t synchronization_symbol_bit(const Symbol symbol) {
	if (symbol == DONT_CARE) { return ~uint64_t{0}; }
	return uint64_t{1} << ((static_cast<uint64_t>(symbol) * 0x9E'37'79'B9'7F'4A'7C'15ULL) >> 58);
}
uint64_t synchronization_symbols(const Interval interval) {
	if (interval.lo == DONT_CARE) { return ~uint64_t{0}; }
	if (interval.is_epsilon()) { return 0; }
	// A long interval conservatively claims every hash bucket; no symbol enumeration is needed.
	if (interval.size() > 64) { return ~uint64_t{0}; }
	uint64_t result{0};
	for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
		result |= synchronization_symbol_bit(static_cast<Symbol>(symbol));
	}
	return result;
}

enum class EpsilonFilterMode : uint8_t { LhsMayMoveAlone = 0, RhsMovedAlone = 1 };
constexpr size_t NUMBER_OF_EPSILON_FILTER_MODES = 2;
enum class EpsilonFilterAction : uint8_t {
	SilentLhsOnlyMove,
	NonSilentLhsOnlyMove,
	SilentRhsOnlyMove,
	NonSilentRhsOnlyMove,
};
std::optional<EpsilonFilterMode> epsilon_filter_step(
	const EpsilonFilterMode mode,
	const EpsilonFilterAction action,
	const bool lhs_has_a_silent_lhs_only_move,
	const bool lhs_gets_stuck_without_moving
) {
	if (action == EpsilonFilterAction::NonSilentLhsOnlyMove || action == EpsilonFilterAction::NonSilentRhsOnlyMove) {
		return EpsilonFilterMode::LhsMayMoveAlone;
	}
	if (action == EpsilonFilterAction::SilentLhsOnlyMove) {
		if (mode == EpsilonFilterMode::RhsMovedAlone) { return std::nullopt; }
		return EpsilonFilterMode::LhsMayMoveAlone;
	}
	if (mode == EpsilonFilterMode::RhsMovedAlone) { return EpsilonFilterMode::RhsMovedAlone; }
	if (lhs_gets_stuck_without_moving) { return std::nullopt; }
	return lhs_has_a_silent_lhs_only_move ? EpsilonFilterMode::RhsMovedAlone : EpsilonFilterMode::LhsMayMoveAlone;
}

template <typename OnViolation> bool has_no_jump_shape(const NftIntv& aut, OnViolation&& on_violation) {
	const size_t num_of_levels{aut.levels.num_of_levels};
	for (State source{0}; source < aut.num_of_states(); ++source) {
		const Level source_level{aut.levels[source]};
		const auto next_level{static_cast<Level>((source_level + 1) % num_of_levels)};
		for (const Entry& entry : aut.delta[source]) {
			for (const State target : entry.targets) {
				const Level target_level{aut.levels[target]};
				if (target_level != next_level &&
					!(entry.interval().is_epsilon() && source_level == 0 && target_level == 0)) {
					on_violation(source, entry.interval(), target);
					return false;
				}
			}
		}
	}
	return true;
}

bool reads_jump_mode_alike(const NftIntv& aut, const JumpMode jump_mode) {
	const bool allows_fast_epsilon{aut.levels.num_of_levels > 1 && jump_mode != JumpMode::AppendDontCares};
	for (State state{0}; state < aut.num_of_states(); ++state) {
		const IntervalPost& post{aut.delta[state]};
		for (auto it{post.end()}; it != post.begin() && std::prev(it)->lo >= DONT_CARE; --it) {
			if (std::prev(it)->lo == DONT_CARE || !allows_fast_epsilon) { return false; }
		}
	}
	return has_no_jump_shape(aut, [](State, Interval, State) {});
}

bool native_fast_worthwhile(const NftIntv& lhs, const NftIntv& rhs) {
	// Per-symbol posts make the interval engine's extra construction cost dominate. Use it when intervals at
	// least halve the number of stored (label, target) pairs; explicit compose_fast() remains available in either case.
	long double entries{0};
	long double widened{0};
	for (const NftIntv* const aut : {&lhs, &rhs}) {
		for (State source{0}; source < aut->num_of_states(); ++source) {
			for (const Entry& entry : aut->delta[source]) {
				entries += entry.targets.size();
				widened += static_cast<long double>(entry.interval().size()) * entry.targets.size();
			}
		}
	}
	return entries > 0 && widened >= 2 * entries;
}

#include "composition-fast.hh"

} // namespace

std::optional<NftIntv> algorithms::compose_general_direct(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	std::optional<mata::nft::Nft> result{nft::algorithms::compose_general_direct(
		lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	)};
	if (!result.has_value()) { return std::nullopt; }
	return NftIntv::from_nft(*result);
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
		nft::algorithms::compose_general(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode,
			normalization
		)
	);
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
	return compose_fast_checked(
		"compose_fast", lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, jump_mode, normalization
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
	return compose_fast_checked(
		"compose_fast_no_jump", lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, JumpMode::NoJump,
		normalization
	);
}

NftIntv compose(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionMode composition_mode,
	const CompositionNormalization normalization
) {
	validate_composition_request("compose", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels);
	switch (composition_mode) {
		case CompositionMode::FastNoJump:
			if (jump_mode != JumpMode::NoJump) {
				throw std::invalid_argument("FastNoJump composition mode only supports NoJump jump mode.");
			}
			if (lhs_sync_levels.size() != 1 || rhs_sync_levels.size() != 1) {
				throw std::invalid_argument(
					"FastNoJump composition mode only supports a single synchronization level per NFT."
				);
			}
			return algorithms::compose_fast_no_jump(
				lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels, normalization
			);
		case CompositionMode::Auto:
			if (lhs_sync_levels.size() == 1 &&
				(jump_mode == JumpMode::NoJump ||
				 (reads_jump_mode_alike(lhs, jump_mode) && reads_jump_mode_alike(rhs, jump_mode)))) {
				if (native_fast_worthwhile(lhs, rhs)) {
					return algorithms::compose_fast(
						lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels,
						JumpMode::NoJump, normalization
					);
				}
				return NftIntv::from_nft(
					nft::compose(
						lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels,
						jump_mode, composition_mode, normalization
					)
				);
			}
			[[fallthrough]];
		case CompositionMode::General:
			return algorithms::compose_general(
				lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
			);
		default:
			throw std::invalid_argument(
				"compose: unsupported composition mode " + std::to_string(static_cast<int>(composition_mode)) + "."
			);
	}
}

} // namespace mata::nftintv
