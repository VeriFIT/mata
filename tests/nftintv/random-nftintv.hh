/** @file
 * @brief Seeded random interval NFTs and checks for differential tests against the widened @c mata::nft::Nft.
 */

#ifndef MATA_TESTS_NFTINTV_RANDOM_NFTINTV_HH
#define MATA_TESTS_NFTINTV_RANDOM_NFTINTV_HH

#include "mata/nfa/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <exception>
#include <optional>
#include <random>
#include <source_location>

namespace mata::nftintv::test {

/// The largest ordinary symbol of the random labels, small enough for the widened reference.
inline constexpr Symbol MAX_RANDOM_SYMBOL{47};

/// Singletons, adjacent blocks, the whole range, arbitrary overlapping intervals and DONT_CARE.
inline Interval random_interval(std::mt19937& rng) {
	switch (rng() % 8) {
		case 0:
			return Interval{DONT_CARE};
		case 1:
			return Interval{static_cast<Symbol>(rng() % (MAX_RANDOM_SYMBOL + 1))};
		case 2:
			return {0, MAX_RANDOM_SYMBOL};
		case 3: {
			const auto lo{static_cast<Symbol>((rng() % 6) * 8)};
			return {lo, static_cast<Symbol>(lo + 7)};
		}
		default: {
			const auto lo{static_cast<Symbol>(rng() % (MAX_RANDOM_SYMBOL + 1))};
			return {lo, static_cast<Symbol>(lo + rng() % (MAX_RANDOM_SYMBOL + 1 - lo))};
		}
	}
}

/**
 * @brief An NFT with @p per_level states on each of @p num_of_levels levels, and edges to the next level.
 *
 * With @p jumps, some edges skip levels: to two levels ahead, or back to level 0 from below the last level. With
 * @p epsilons, some edges read EPSILON. State 0 is initial; level-0 states are final at random.
 */
inline NftIntv random_nftintv(
	std::mt19937& rng, const size_t num_of_levels, const size_t per_level, const bool jumps, const bool epsilons = true
) {
	NftIntv aut{NftIntv::with_levels(num_of_levels)};
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (size_t index{0}; index < per_level; ++index) { aut.add_state_with_level(static_cast<Level>(level)); }
	}
	const auto state_on = [&](const size_t level) { return static_cast<State>(level * per_level + rng() % per_level); };
	aut.initial.insert(0);
	aut.final.insert(state_on(0));
	if (rng() % 2 == 0) { aut.final.insert(state_on(0)); }
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (size_t index{0}; index < per_level; ++index) {
			const auto source{static_cast<State>(level * per_level + index)};
			for (size_t edge{0}, edges{1 + rng() % 3}; edge < edges; ++edge) {
				size_t target_level{(level + 1) % num_of_levels};
				if (jumps && rng() % 3 == 0) {
					if (level + 2 < num_of_levels && rng() % 2 == 0) {
						target_level = level + 2;
					} else if (level + 2 <= num_of_levels) {
						target_level = 0;
					}
				}
				const Interval label{epsilons && rng() % 8 == 0 ? Interval{EPSILON} : random_interval(rng)};
				aut.add_transition(source, label, state_on(target_level));
			}
		}
	}
	return aut;
}

/// Checks that @p actual() and @p expected(), which return interval NFTs, both throw, or are identical.
template <typename Actual, typename Expected>
void check_identical(
	Actual&& actual, Expected&& expected, const std::source_location location = std::source_location::current()
) {
	INFO("checked at line " << location.line());
	std::optional<NftIntv> expected_result{};
	try {
		expected_result.emplace(expected());
	} catch (const std::exception&) {
		CHECK_THROWS(actual());
		return;
	}
	CHECK(actual().is_identical(*expected_result));
}

/// Checks that @p actual() and @p expected(), which return interval NFTs, both throw, or are equivalent.
template <typename Actual, typename Expected>
void check_equivalent(
	Actual&& actual,
	Expected&& expected,
	const JumpMode mode = JumpMode::RepeatSymbol,
	const std::source_location location = std::source_location::current()
) {
	INFO("checked at line " << location.line());
	std::optional<NftIntv> expected_result{};
	try {
		expected_result.emplace(expected());
	} catch (const std::exception&) {
		CHECK_THROWS(actual());
		return;
	}
	CHECK(nft::are_equivalent(actual().to_nft(), expected_result->to_nft(), mode));
}

/// Compare product paths, including paths ending at an intentionally final inner state.
inline bool equivalent_products(
	nft::Nft actual, nft::Nft expected, const JumpMode mode, const Alphabet* const alphabet = nullptr
) {
	utils::OrdVector<Symbol> symbols{
		alphabet != nullptr
			? alphabet->get_alphabet_symbols()
			: utils::OrdVector<Symbol>::set_union(actual.delta.get_used_symbols(), expected.delta.get_used_symbols())
	};
	symbols.erase(EPSILON);
	if (symbols.size() > 1) { symbols.erase(DONT_CARE); }
	const auto flatten = [&](nft::Nft& aut) {
		// Unwinding requires whole-round final states. Reattach the original finals to the flat path language.
		auto final{std::move(aut.final)};
		aut.final.clear();
		aut.unwind_jumps_inplace(symbols, mode);
		auto result{aut.to_nfa_move()};
		result.final = std::move(final);
		return result;
	};
	return nfa::algorithms::are_equivalent_epsilon_as_symbol(flatten(actual), flatten(expected), alphabet);
}

} // namespace mata::nftintv::test

#endif // MATA_TESTS_NFTINTV_RANDOM_NFTINTV_HH
