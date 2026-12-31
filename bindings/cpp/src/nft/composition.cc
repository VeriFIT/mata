/** @file
 * @brief Composition of two NFTs.
 */

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"

#include "../ffi/bridge/compose.hh"
#include "../ffi/check.hh"
#include "nft-internal.hh"

#include <algorithm>
#include <format>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

using namespace mata::utils;

namespace mata::nft {

using mata::ffi::CompositionWay;

CompositionWay internal::way_of(
	const CompositionMode composition_mode, const JumpMode jump_mode, const size_t num_of_sync_levels
) {
	switch (composition_mode) {
		case CompositionMode::Auto:
			return CompositionWay::Auto;
		case CompositionMode::General:
			return CompositionWay::General;
		case CompositionMode::FastNoJump:
			if (jump_mode != JumpMode::NoJump) {
				throw std::invalid_argument("FastNoJump composition mode only supports NoJump jump mode.");
			}
			if (num_of_sync_levels != 1) {
				throw std::invalid_argument(
					"FastNoJump composition mode only supports a single synchronization level per NFT."
				);
			}
			return CompositionWay::OnLevel;
		default:
			throw std::invalid_argument(
				"compose: unsupported composition mode " + std::to_string(static_cast<int>(composition_mode)) + "."
			);
	}
}

std::shared_ptr<mata::AlphabetLevels> compose_alphabets(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels
) {
	ffi::check(
		ffi::nft_check_composition(
			lhs, rhs, {lhs_sync_levels, rhs_sync_levels, !project_out_sync_levels}, "compose_alphabets"
		)
	);

	if (lhs.alphabets == nullptr || rhs.alphabets == nullptr) { return nullptr; }

	const auto alphabet_of{[](const AlphabetLevels& alphabets, const Level level) -> std::shared_ptr<Alphabet> {
		return alphabets.at(alphabets.mode() == AlphabetLevels::Mode::Global ? 0 : level);
	}};

	using Owner = algorithms::CompositionSchedule::Owner;
	const algorithms::CompositionSchedule schedule{
		lhs.levels.num_of_levels, rhs.levels.num_of_levels, lhs_sync_levels, rhs_sync_levels
	};

	std::vector<std::shared_ptr<Alphabet>> composed{};
	composed.reserve(schedule.positions.size());
	for (const auto& [owner, lhs_level, rhs_level] : schedule.positions) {
		if (owner == Owner::Rhs) {
			composed.push_back(alphabet_of(*rhs.alphabets, rhs_level));
			continue;
		}

		if (owner == Owner::Sync) {
			if (project_out_sync_levels) { continue; }
			if (alphabet_of(*lhs.alphabets, lhs_level) != alphabet_of(*rhs.alphabets, rhs_level)) {
				throw std::invalid_argument(
					std::format(
						"compose_alphabets: lhs and rhs must share the same alphabet instance on their kept "
						"synchronization levels {} and {}.",
						lhs_level, rhs_level
					)
				);
			}
		}
		composed.push_back(alphabet_of(*lhs.alphabets, lhs_level));
	}

	return std::make_shared<AlphabetLevels>(std::move(composed));
}

namespace {
/// Composes two transducers and their alphabets in one way. Errors name @p caller.
/// @return Nothing if @p way does not cover the transducers, which can be only for @c CompositionWay::Direct.
std::optional<Nft> compose_in_way(
	const CompositionWay way,
	const std::string_view caller,
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	std::optional<Nft> composed{internal::compose_in_way(
		way, caller, lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	)};
	if (composed.has_value()) {
		composed->alphabets = compose_alphabets(lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels);
	}
	return composed;
}
} // namespace

Nft compose(
	const Nft& lhs,
	const Nft& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionMode composition_mode,
	const CompositionNormalization normalization
) {
	const std::string_view caller{"compose"};
	ffi::check(
		ffi::nft_check_composition(lhs, rhs, {lhs_sync_levels, rhs_sync_levels, !project_out_sync_levels}, caller)
	);
	return *compose_in_way(
		internal::way_of(composition_mode, jump_mode, lhs_sync_levels.size()), caller, lhs, rhs, lhs_sync_levels,
		rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	);
}

Nft algorithms::compose_fast(
	const Nft& lhs,
	const Nft& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::OnLevel, "compose_fast", lhs, rhs, {lhs_sync_level}, {rhs_sync_level}, project_out_sync_levels,
		jump_mode, normalization
	);
}

Nft algorithms::compose_fast_no_jump(
	const Nft& lhs,
	const Nft& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::OnLevel, "compose_fast_no_jump", lhs, rhs, {lhs_sync_level}, {rhs_sync_level},
		project_out_sync_levels, JumpMode::NoJump, normalization
	);
}

Nft algorithms::compose_general(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::General, "compose_general", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels,
		jump_mode, normalization
	);
}

std::optional<Nft> algorithms::compose_general_direct(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return compose_in_way(
		CompositionWay::Direct, "compose_general_direct", lhs, rhs, lhs_sync_levels, rhs_sync_levels,
		project_out_sync_levels, jump_mode, normalization
	);
}

Nft algorithms::compose_general_reference(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::Padded, "compose_general_reference", lhs, rhs, lhs_sync_levels, rhs_sync_levels,
		project_out_sync_levels, jump_mode, normalization
	);
}

algorithms::CompositionSchedule::CompositionSchedule(
	const size_t lhs_num_of_levels,
	const size_t rhs_num_of_levels,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels
) {
	internal::check_num_of_items(std::max(lhs_num_of_levels, rhs_num_of_levels));
	internal::check_num_of_items(lhs_num_of_levels + rhs_num_of_levels);
	ffi::check(ffi::nft_align_levels(lhs_num_of_levels, rhs_num_of_levels, lhs_sync_levels, rhs_sync_levels, *this));
}

namespace {
/// Which positions of @p schedule belong to @p owner.
BoolVector positions_of(const algorithms::CompositionSchedule& schedule, const ffi::LevelOwner owner) {
	BoolVector mask(schedule.positions.size(), false);
	for (size_t i{0}; i < mask.size(); ++i) { mask[i] = schedule.positions[i].owner == owner; }
	return mask;
}
} // namespace

BoolVector algorithms::CompositionSchedule::lhs_new_levels_mask() const { return positions_of(*this, Owner::Rhs); }

BoolVector algorithms::CompositionSchedule::rhs_new_levels_mask() const { return positions_of(*this, Owner::Lhs); }

OrdVector<Level> algorithms::CompositionSchedule::sync_positions() const {
	OrdVector<Level> sync_positions{};
	for (size_t i{0}; i < positions.size(); ++i) {
		if (positions[i].owner == Owner::Sync) { sync_positions.push_back(static_cast<Level>(i)); }
	}
	return sync_positions;
}

} // namespace mata::nft
