/** @file
 * @brief Differential tests of interval NFT algorithms against their exactly widened NFT counterparts.
 */

#include "mata/nftintv/algorithms.hh"

#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nftintv/operations.hh"

#include "random-nftintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <array>
#include <cstdint>
#include <optional>
#include <span>
#include <type_traits>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using mata::EnumAlphabet;
using mata::Limits;
using mata::ParameterMap;
using mata::StateRenaming;
using mata::nft::Nft;
using mata::utils::OrdVector;

namespace intv_alg = mata::nftintv::algorithms;
namespace nft_alg = mata::nft::algorithms;

namespace {

constexpr Symbol a{1};
constexpr Symbol b{2};
constexpr Symbol c{3};

/// A two-level chain accepting one pair whose components come independently from @p first and @p second.
NftIntv pair_chain(const Interval first, const Interval second) {
	NftIntv result{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
	result.add_transition(0, first, 1);
	result.add_transition(1, second, 2);
	return result;
}
NftIntv pair_chain(const Symbol first, const Interval second) { return pair_chain(Interval{first}, second); }
NftIntv pair_chain(const Interval first, const Symbol second) { return pair_chain(first, Interval{second}); }
NftIntv pair_chain(const Symbol first, const Symbol second) { return pair_chain(Interval{first}, Interval{second}); }

/// A two-level RepeatSymbol jump accepting (x, x) for every x in @p interval.
NftIntv copy_jump(const Interval interval) {
	NftIntv result{NftIntv::with_levels(Levels{2, {0, 0}}, 2, {0}, {1})};
	result.add_transition(0, interval, 1);
	return result;
}

/// Jumps, per-level edges, mixed-height targets, DONT_CARE and whole-round EPSILON in one small automaton.
NftIntv mixed_automaton() {
	NftIntv result{NftIntv::with_levels(Levels{3, {0, 2, 0, 1, 2, 0}}, 6, {0}, {2, 5})};
	result.add_transition(0, Interval{a, c}, 1);
	result.add_transition(1, DONT_CARE, 2);
	result.add_transition(0, b, 3);
	result.add_transition(3, Interval{a, b}, 4);
	result.add_transition(4, c, 5);
	result.add_transition(2, EPSILON, 0);
	result.add_transition(5, a, 0);
	return result;
}

NftIntv three_level_chain() {
	NftIntv result{NftIntv::with_levels(Levels{3, {0, 1, 2, 0}}, 4, {0}, {3})};
	result.add_transition(0, Interval{a, b}, 1);
	result.add_transition(1, Interval{b, c}, 2);
	result.add_transition(2, Interval{a, c}, 3);
	return result;
}

bool is_from(const NftIntv& actual, const Nft& expected) { return actual.is_identical(NftIntv::from_nft(expected)); }

OrdVector<Symbol> expand(const std::span<const Interval> intervals) {
	OrdVector<Symbol> result{};
	for (const Interval interval : intervals) {
		for (std::uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			result.insert(static_cast<Symbol>(symbol));
		}
	}
	return result;
}

OrdVector<Symbol> used_symbols(const NftIntv& aut) {
	OrdVector<Symbol> result{};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source].entries()) {
			for (std::uint64_t symbol{entry.lo}; symbol <= entry.hi; ++symbol) {
				result.insert(static_cast<Symbol>(symbol));
			}
		}
	}
	return result;
}

bool both_final(const NftIntv& lhs, const NftIntv& rhs, const State lhs_state, const State rhs_state) {
	return lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state);
}

bool either_final(const NftIntv& lhs, const NftIntv& rhs, const State lhs_state, const State rhs_state) {
	return lhs.final.contains(lhs_state) || rhs.final.contains(rhs_state);
}

bool same_relation(const Simlib::Util::BinaryRelation& lhs, const Simlib::Util::BinaryRelation& rhs) {
	if (lhs.size() != rhs.size()) { return false; }
	for (size_t row{0}; row < lhs.size(); ++row) {
		for (size_t column{0}; column < lhs.size(); ++column) {
			if (lhs.get(row, column) != rhs.get(row, column)) { return false; }
		}
	}
	return true;
}

using IntvInclusion = decltype(&intv_alg::is_included_naive);
using NftInclusion = decltype(&nft_alg::is_included_naive);

const std::array<std::pair<IntvInclusion, NftInclusion>, 3> inclusion_algorithms{{
	{intv_alg::is_included_naive, nft_alg::is_included_naive},
	{intv_alg::is_included_antichains, nft_alg::is_included_antichains},
	{intv_alg::is_included_antichains_unwound, nft_alg::is_included_antichains_unwound},
}};

using ProductMap = std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>;

/// Has @p actual the language of the NFT product @p expected, and does @p actual_map map the pairs that are not pending
///  (same-level pairs) in @p expected_map and only pairs mapped there?
bool is_product_of(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const NftIntv& actual,
	const ProductMap& actual_map,
	const Nft& expected,
	const ProductMap& expected_map,
	const JumpMode jump_mode
) {
	if (!test::equivalent_products(actual.to_nft(), expected, jump_mode)) { return false; }
	for (const auto& [pair, state] : actual_map) {
		if (!expected_map.contains(pair)) { return false; }
	}
	for (const auto& [pair, state] : expected_map) {
		if (lhs.levels[pair.first] == rhs.levels[pair.second] && !actual_map.contains(pair)) { return false; }
	}
	return true;
}

} // namespace

TEST_CASE("mata::nftintv::algorithms::minimize_brzozowski()") {
	const std::vector<NftIntv> automata{
		pair_chain(Interval{a, c}, Interval{a, c}),
		copy_jump(Interval{a, c}),
		mixed_automaton(),
	};
	for (const NftIntv& aut : automata) {
		const Nft expected{nft_alg::minimize_brzozowski(aut.to_nft())};
		CHECK(is_from(intv_alg::minimize_brzozowski(aut), expected));
	}
}

TEST_CASE("mata::nftintv::algorithms::complement_classical()") {
	const std::vector<NftIntv> automata{
		pair_chain(Interval{a, c}, Interval{a, c}),
		copy_jump(Interval{a, c}),
		pair_chain(DONT_CARE, b),
		mixed_automaton(),
	};
	const std::vector<Interval> alphabet{{a, c}};
	for (const NftIntv& aut : automata) {
		for (const std::span<const Interval> symbols :
			 {std::span<const Interval>{}, std::span<const Interval>{alphabet}}) {
			const OrdVector<Symbol> expected_symbols{symbols.empty() ? used_symbols(aut) : expand(symbols)};
			const Nft expected{nft_alg::complement_classical(aut.to_nft(), expected_symbols)};
			CHECK(is_from(intv_alg::complement_classical(aut, symbols), expected));
		}
	}
	CHECK_THROWS_AS(intv_alg::complement_classical(automata.front(), alphabet, true), std::runtime_error);
}

TEST_CASE("mata::nftintv::algorithms inclusion wrappers") {
	const std::vector<std::pair<NftIntv, NftIntv>> operands{
		{copy_jump(Interval{a, c}), pair_chain(Interval{a, c}, Interval{a, c})},
		{pair_chain(a, b), pair_chain(DONT_CARE, b)},
		{pair_chain(DONT_CARE, b), pair_chain(a, b)},
		{mixed_automaton(), mixed_automaton()},
	};
	const std::vector<Interval> alphabet{{a, c}};
	const EnumAlphabet ordinary_alphabet{expand(alphabet)};
	for (const auto& [smaller, bigger] : operands) {
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
			for (const auto& [intv_algorithm, nft_algorithm] : inclusion_algorithms) {
				for (const bool explicit_alphabet : {false, true}) {
					Run actual_cex{};
					Run expected_cex{};
					const std::span<const Interval> intv_alphabet{
						explicit_alphabet ? std::span<const Interval>{alphabet} : std::span<const Interval>{}
					};
					const bool actual{intv_algorithm(smaller, bigger, intv_alphabet, &actual_cex, jump_mode)};
					const bool expected{nft_algorithm(
						smaller.to_nft(), bigger.to_nft(), explicit_alphabet ? &ordinary_alphabet : nullptr,
						&expected_cex, jump_mode
					)};
					CHECK(actual == expected);
					if (!expected) { CHECK(actual_cex.word == expected_cex.word); }
				}
			}
		}
	}
}

TEST_CASE("mata::nftintv::algorithms universality wrappers") {
	const std::vector<NftIntv> automata{
		pair_chain(Interval{a, c}, Interval{a, c}),
		copy_jump(Interval{a, c}),
		pair_chain(DONT_CARE, b),
	};
	const std::vector<Interval> alphabet{{a, c}};
	for (const NftIntv& aut : automata) {
		for (const std::span<const Interval> symbols :
			 {std::span<const Interval>{}, std::span<const Interval>{alphabet}}) {
			const EnumAlphabet ordinary_alphabet{symbols.empty() ? used_symbols(aut) : expand(symbols)};
			Run antichains_cex{};
			Run expected_antichains_cex{};
			const bool antichains{intv_alg::is_universal_antichains(aut, symbols, &antichains_cex)};
			const bool expected_antichains{
				nft_alg::is_universal_antichains(aut.to_nft(), ordinary_alphabet, &expected_antichains_cex)
			};
			CHECK(antichains == expected_antichains);
			if (!expected_antichains) { CHECK(antichains_cex.word == expected_antichains_cex.word); }

			Run naive_cex{};
			Run expected_naive_cex{};
			const bool naive{intv_alg::is_universal_naive(aut, symbols, &naive_cex)};
			Nft complement{nft_alg::complement_classical(aut.to_nft(), ordinary_alphabet.get_alphabet_symbols())};
			const bool expected_naive{complement.is_lang_empty(&expected_naive_cex)};
			CHECK(naive == expected_naive);
			if (!expected_naive) { CHECK(naive_cex.word == expected_naive_cex.word); }
		}
	}
	// Every word of pairs over [a, c]: one state at level 0, initial and final, with a two-level loop.
	NftIntv universal{NftIntv::with_levels(Levels{2, {0, 1}}, 2, {0}, {0})};
	universal.add_transition(0, Interval{a, c}, 1);
	universal.add_transition(1, Interval{a, c}, 0);
	CHECK(nft_alg::is_universal_antichains(universal.to_nft(), EnumAlphabet{expand(alphabet)}, nullptr));
	CHECK(intv_alg::is_universal_naive(universal, alphabet, nullptr));
	CHECK(intv_alg::is_universal_antichains(universal, alphabet, nullptr));
}

TEST_CASE("mata::nftintv::algorithms::compute_relation()") {
	for (const NftIntv& aut : {copy_jump(Interval{a, c}), pair_chain(a, b), mixed_automaton()}) {
		const Simlib::Util::BinaryRelation actual{intv_alg::compute_relation(aut)};
		const Simlib::Util::BinaryRelation expected{nft_alg::compute_relation(aut.to_nft())};
		CHECK(same_relation(actual, expected));
	}
	const ParameterMap backward{{"relation", "simulation"}, {"direction", "backward"}};
	CHECK_THROWS_AS(intv_alg::compute_relation(pair_chain(a, b), backward), std::runtime_error);
}

TEST_CASE("mata::nftintv::algorithms::product() preserves copies and pending jumps") {
	const NftIntv copy{copy_jump(Interval{a, c})};
	const NftIntv independent{pair_chain(Interval{a, c}, Interval{a, c})};
	const auto final_condition{[&](const State lhs, const State rhs) {
		return both_final(copy, independent, lhs, rhs);
	}};
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> actual_map{};
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> expected_map{};
	const NftIntv actual{intv_alg::product(copy, independent, final_condition, &actual_map)};
	const Nft expected{nft_alg::product(copy.to_nft(), independent.to_nft(), final_condition, &expected_map)};
	CHECK(is_product_of(copy, independent, actual, actual_map, expected, expected_map, JumpMode::RepeatSymbol));
	const Nft flattened{actual.to_nft()};
	for (const Symbol symbol : {a, b, c}) { CHECK(flattened.is_in_lang_by_levels({Word{symbol}, Word{symbol}})); }
	CHECK(!flattened.is_in_lang_by_levels({Word{a}, Word{b}}));

	const NftIntv unequal{intv_alg::product(copy, pair_chain(a, b), final_condition, nullptr, JumpMode::RepeatSymbol)};
	CHECK(unequal.to_nft().is_lang_empty());
}

TEST_CASE("mata::nftintv::algorithms product and composition_product()") {
	const NftIntv wildcard{pair_chain(DONT_CARE, Interval{a, c})};
	const NftIntv concrete{pair_chain(Interval{a, c}, b)};
	const NftIntv epsilon_rhs{pair_chain(EPSILON, b)};
	const NftIntv wildcard_epsilon{pair_chain(DONT_CARE, b)};
	const NftIntv copy{copy_jump(Interval{a, c})};
	const std::vector<std::pair<const NftIntv*, const NftIntv*>> operands{
		{&wildcard, &concrete},
		{&copy, &concrete},
		{&wildcard_epsilon, &epsilon_rhs},
	};
	for (const auto& [lhs, rhs] : operands) {
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
			for (const bool either : {false, true}) {
				const auto final_condition{[&](const State l, const State r) {
					return either ? either_final(*lhs, *rhs, l, r) : both_final(*lhs, *rhs, l, r);
				}};
				std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> actual_map{};
				std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> expected_map{};
				const NftIntv actual{intv_alg::product(*lhs, *rhs, final_condition, &actual_map, jump_mode)};
				const Nft expected{
					nft_alg::product(lhs->to_nft(), rhs->to_nft(), final_condition, &expected_map, jump_mode)
				};
				CHECK(is_product_of(*lhs, *rhs, actual, actual_map, expected, expected_map, jump_mode));

				const NftIntv composition{intv_alg::composition_product(
					*lhs, *rhs, final_condition, jump_mode, Limits::max_state, Limits::max_state
				)};
				const Nft expected_composition{nft_alg::composition_product(
					lhs->to_nft(), rhs->to_nft(), final_condition, jump_mode, Limits::max_state, Limits::max_state
				)};
				CHECK(is_from(composition, expected_composition));
			}
		}
	}

	// Ordinary product forbids DONT_CARE/EPSILON matching; the composition product explicitly permits it.
	const auto final_condition{[&](const State l, const State r) {
		return both_final(wildcard_epsilon, epsilon_rhs, l, r);
	}};
	CHECK(intv_alg::product(wildcard_epsilon, epsilon_rhs, final_condition).to_nft().is_lang_empty());
	CHECK(!intv_alg::composition_product(
			   wildcard_epsilon, epsilon_rhs, final_condition, JumpMode::RepeatSymbol, Limits::max_state,
			   Limits::max_state
	)
			   .to_nft()
			   .is_lang_empty());

	const auto wildcard_final{[&](const State l, const State r) { return both_final(wildcard, concrete, l, r); }};
	const Nft unequal_levels{intv_alg::product(wildcard, concrete, wildcard_final).to_nft()};
	CHECK(unequal_levels.is_in_lang_by_levels({Word{a}, Word{b}}));
}

TEST_CASE("mata::nftintv::algorithms::concatenate_eps()") {
	const NftIntv lhs{pair_chain(Interval{a, b}, c)};
	const NftIntv rhs{pair_chain(b, Interval{a, c})};
	for (const Symbol epsilon : {EPSILON, Symbol{9}}) {
		for (const bool use_epsilon : {false, true}) {
			StateRenaming lhs_renaming{};
			StateRenaming rhs_renaming{};
			StateRenaming expected_lhs_renaming{};
			StateRenaming expected_rhs_renaming{};
			const NftIntv expected{NftIntv::from_nft(
				nft_alg::concatenate_eps(
					lhs.to_nft(), rhs.to_nft(), epsilon, use_epsilon, &expected_lhs_renaming, &expected_rhs_renaming
				)
			)};
			const NftIntv actual{
				intv_alg::concatenate_eps(lhs, rhs, epsilon, use_epsilon, &lhs_renaming, &rhs_renaming)
			};
			CHECK(actual.is_identical(expected));
			CHECK(lhs_renaming == expected_lhs_renaming);
			CHECK(rhs_renaming == expected_rhs_renaming);

			NftIntv consumed_lhs{lhs};
			CHECK(intv_alg::concatenate_eps(std::move(consumed_lhs), rhs, epsilon, use_epsilon).is_identical(expected));
			CHECK(consumed_lhs.num_of_states() == 0);
			CHECK(consumed_lhs.levels.num_of_levels == lhs.levels.num_of_levels);

			NftIntv consumed_both_lhs{lhs};
			NftIntv consumed_rhs{rhs};
			CHECK(
				intv_alg::concatenate_eps(std::move(consumed_both_lhs), std::move(consumed_rhs), epsilon, use_epsilon)
					.is_identical(expected)
			);
			CHECK(consumed_both_lhs.num_of_states() == 0);
			CHECK(consumed_rhs.num_of_states() == 0);

			NftIntv aliased{lhs};
			CHECK(
				intv_alg::concatenate_eps(std::move(aliased), aliased, epsilon, use_epsilon)
					.is_identical(intv_alg::concatenate_eps(lhs, lhs, epsilon, use_epsilon))
			);
		}
	}

	const NftIntv jump{copy_jump(Interval{a, c})};
	CHECK(is_from(
		intv_alg::concatenate_eps(jump, pair_chain(a, b), EPSILON, true),
		nft_alg::concatenate_eps(jump.to_nft(), pair_chain(a, b).to_nft(), EPSILON, true)
	));
}

TEST_CASE("mata::nftintv::algorithms::CompositionSchedule is the NFT schedule") {
	static_assert(std::same_as<intv_alg::CompositionSchedule, nft_alg::CompositionSchedule>);
	using Schedule = intv_alg::CompositionSchedule;
	const Schedule actual{5, 4, {2, 4}, {1, 2}};
	const nft_alg::CompositionSchedule expected{5, 4, {2, 4}, {1, 2}};
	CHECK(actual.positions == expected.positions);
	CHECK(actual.lhs_new_levels_mask() == expected.lhs_new_levels_mask());
	CHECK(actual.rhs_new_levels_mask() == expected.rhs_new_levels_mask());
	CHECK(actual.sync_positions() == expected.sync_positions());
	CHECK(actual.sync_positions() == OrdVector<Level>{3, 5});
}

TEST_CASE("mata::nftintv::algorithms general composition wrappers") {
	const std::vector<std::pair<NftIntv, NftIntv>> operands{
		{pair_chain(Interval{a, c}, b), pair_chain(b, Interval{a, c})},
		{copy_jump(Interval{a, c}), pair_chain(b, Interval{a, c})},
		{pair_chain(DONT_CARE, b), pair_chain(b, c)},
	};
	for (const auto& [lhs, rhs] : operands) {
		for (const bool project_out : {false, true}) {
			for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
				const NftIntv general{intv_alg::compose_general(lhs, rhs, {1}, {0}, project_out, jump_mode)};
				CHECK(is_from(
					general, nft_alg::compose_general(lhs.to_nft(), rhs.to_nft(), {1}, {0}, project_out, jump_mode)
				));
				const NftIntv reference{
					intv_alg::compose_general_reference(lhs, rhs, {1}, {0}, project_out, jump_mode)
				};
				CHECK(is_from(
					reference,
					nft_alg::compose_general_reference(lhs.to_nft(), rhs.to_nft(), {1}, {0}, project_out, jump_mode)
				));
				const std::optional<NftIntv> direct{
					intv_alg::compose_general_direct(lhs, rhs, {1}, {0}, project_out, jump_mode)
				};
				const std::optional<Nft> expected_direct{
					nft_alg::compose_general_direct(lhs.to_nft(), rhs.to_nft(), {1}, {0}, project_out, jump_mode)
				};
				REQUIRE(direct.has_value() == expected_direct.has_value());
				if (expected_direct.has_value()) { CHECK(is_from(*direct, *expected_direct)); }
			}
		}
	}

	const NftIntv chain{three_level_chain()};
	const NftIntv direct_result{intv_alg::compose_general(
		chain, chain, {0, 2}, {0, 2}, false, JumpMode::RepeatSymbol, intv_alg::CompositionNormalization::Trim
	)};
	CHECK(is_from(
		direct_result, nft_alg::compose_general(
						   chain.to_nft(), chain.to_nft(), {0, 2}, {0, 2}, false, JumpMode::RepeatSymbol,
						   mata::nft::CompositionNormalization::Trim
					   )
	));
}

TEST_CASE("mata::nftintv::algorithms fast composition wrappers") {
	const std::vector<std::pair<NftIntv, NftIntv>> operands{
		{pair_chain(Interval{a, c}, b), pair_chain(b, Interval{a, c})},
		{copy_jump(Interval{a, c}), pair_chain(b, Interval{a, c})},
		{pair_chain(DONT_CARE, b), pair_chain(b, c)},
	};
	for (const auto& [lhs, rhs] : operands) {
		for (const bool project_out : {false, true}) {
			for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
				const NftIntv actual{intv_alg::compose_fast(lhs, rhs, 1, 0, project_out, jump_mode)};
				const Nft expected{nft_alg::compose_fast(lhs.to_nft(), rhs.to_nft(), 1, 0, project_out, jump_mode)};
				CHECK(is_from(actual, expected));
			}
		}
	}

	const NftIntv lhs{pair_chain(Interval{a, c}, b)};
	const NftIntv rhs{pair_chain(b, Interval{a, c})};
	for (const bool project_out : {false, true}) {
		const NftIntv actual{
			intv_alg::compose_fast_no_jump(lhs, rhs, 1, 0, project_out, intv_alg::CompositionNormalization::None)
		};
		const Nft expected{nft_alg::compose_fast_no_jump(
			lhs.to_nft(), rhs.to_nft(), 1, 0, project_out, mata::nft::CompositionNormalization::None
		)};
		CHECK(is_from(actual, expected));
	}
}

TEST_CASE("mata::nftintv::algorithms on the alphabet partition agree with widening on random NFTs") {
	using mata::nftintv::test::check_equivalent;
	using mata::nftintv::test::check_identical;
	using Normalization = mata::nft::CompositionNormalization;
	const std::vector<Interval> alphabet{{0, 15}, {30, mata::nftintv::test::MAX_RANDOM_SYMBOL}};
	for (uint32_t seed{0}; seed < 100; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed + 1'000};
		const size_t num_of_levels{1 + seed % 3};
		const bool jumps{seed % 4 != 0};
		const NftIntv lhs{mata::nftintv::test::random_nftintv(rng, num_of_levels, 3, jumps)};
		const NftIntv rhs{mata::nftintv::test::random_nftintv(rng, num_of_levels, 3, jumps)};
		const Nft lhs_nft{lhs.to_nft()};
		const Nft rhs_nft{rhs.to_nft()};
		std::vector<JumpMode> jump_modes{JumpMode::RepeatSymbol, JumpMode::AppendDontCares};
		if (!jumps) { jump_modes.push_back(JumpMode::NoJump); }

		check_identical(
			[&] { return intv_alg::minimize_brzozowski(lhs); },
			[&] { return NftIntv::from_nft(nft_alg::minimize_brzozowski(lhs_nft)); }
		);
		check_identical(
			[&] { return intv_alg::complement_classical(lhs, {}); },
			[&] { return NftIntv::from_nft(nft_alg::complement_classical(lhs_nft, used_symbols(lhs))); }
		);
		check_identical(
			[&] { return intv_alg::complement_classical(lhs, alphabet); },
			[&] { return NftIntv::from_nft(nft_alg::complement_classical(lhs_nft, expand(alphabet))); }
		);
		CHECK(same_relation(intv_alg::compute_relation(lhs), nft_alg::compute_relation(lhs_nft)));

		// A universal NFT too, so that both verdicts occur.
		const NftIntv complemented{intv_alg::complement_classical(lhs, {})};
		const NftIntv universal{mata::nftintv::union_nondet(lhs, complemented)};
		for (const NftIntv* const aut : {&lhs, &universal}) {
			const Nft aut_nft{aut->to_nft()};
			for (const std::span<const Interval> symbols : {std::span<const Interval>{}, std::span{alphabet}}) {
				const EnumAlphabet expanded{symbols.empty() ? used_symbols(*aut) : expand(symbols)};
				Run actual_cex{};
				Run expected_cex{};
				const bool naive{intv_alg::is_universal_naive(*aut, symbols, &actual_cex)};
				const Nft expected_complement{nft_alg::complement_classical(aut_nft, expanded.get_alphabet_symbols())};
				CHECK(naive == expected_complement.is_lang_empty(&expected_cex));
				if (!naive) { CHECK(actual_cex.word == expected_cex.word); }
				actual_cex = {};
				expected_cex = {};
				const bool antichains{intv_alg::is_universal_antichains(*aut, symbols, &actual_cex)};
				CHECK(antichains == nft_alg::is_universal_antichains(aut_nft, expanded, &expected_cex));
				if (!antichains) {
					const auto letters{expanded.get_alphabet_symbols()};
					CHECK(std::ranges::all_of(actual_cex.word, [&](const Symbol symbol) {
						return letters.contains(symbol);
					}));
					CHECK_FALSE(aut_nft.to_nfa_update_copy(letters).is_in_lang(actual_cex.word));
				}
			}
		}

		const auto lhs_sync{static_cast<Level>(seed % num_of_levels)};
		const auto final_condition{[&](const State l, const State r) { return both_final(lhs, rhs, l, r); }};
		const NftIntv united{mata::nftintv::union_nondet(lhs, rhs)};
		for (const JumpMode jump_mode : jump_modes) {
			CAPTURE(jump_mode);
			for (const auto& [intv_inclusion, nft_inclusion] : inclusion_algorithms) {
				for (const NftIntv* const bigger : {&rhs, &united}) {
					const Nft bigger_nft{bigger->to_nft()};
					Run actual_cex{};
					Run expected_cex{};
					const bool included{intv_inclusion(lhs, *bigger, {}, &actual_cex, jump_mode)};
					CHECK(included == nft_inclusion(lhs_nft, bigger_nft, nullptr, &expected_cex, jump_mode));
					if (!included) { CHECK(actual_cex.word == expected_cex.word); }
					const EnumAlphabet expanded{expand(alphabet)};
					CHECK(
						intv_inclusion(lhs, *bigger, alphabet, nullptr, jump_mode) ==
						nft_inclusion(lhs_nft, bigger_nft, &expanded, nullptr, jump_mode)
					);
				}
			}

			check_identical(
				[&] {
					return intv_alg::composition_product(
						lhs, rhs, final_condition, jump_mode, Limits::max_state, Limits::max_state
					);
				},
				[&] {
					return NftIntv::from_nft(
						nft_alg::composition_product(
							lhs_nft, rhs_nft, final_condition, jump_mode, Limits::max_state, Limits::max_state
						)
					);
				}
			);

			for (const bool project_out : {false, true}) {
				for (const Normalization normalization :
					 {Normalization::None, Normalization::GeneratedOnly, Normalization::Full, Normalization::Trim}) {
					CAPTURE(project_out, normalization);
					check_identical(
						[&] {
							return intv_alg::compose_general(
								lhs, rhs, {lhs_sync}, {0}, project_out, jump_mode, normalization
							);
						},
						[&] {
							return NftIntv::from_nft(
								nft_alg::compose_general(
									lhs_nft, rhs_nft, {lhs_sync}, {0}, project_out, jump_mode, normalization
								)
							);
						}
					);
					check_identical(
						[&] {
							return intv_alg::compose_general_reference(
								lhs, rhs, {lhs_sync}, {0}, project_out, jump_mode, normalization
							);
						},
						[&] {
							return NftIntv::from_nft(
								nft_alg::compose_general_reference(
									lhs_nft, rhs_nft, {lhs_sync}, {0}, project_out, jump_mode, normalization
								)
							);
						}
					);
					// Projecting the only level of single-level operands away leaves no levels: rejected.
					if (num_of_levels > 1 || !project_out) {
						const std::optional<NftIntv> direct{intv_alg::compose_general_direct(
							lhs, rhs, {lhs_sync}, {0}, project_out, jump_mode, normalization
						)};
						const std::optional<Nft> expected_direct{nft_alg::compose_general_direct(
							lhs_nft, rhs_nft, {lhs_sync}, {0}, project_out, jump_mode, normalization
						)};
						REQUIRE(direct.has_value() == expected_direct.has_value());
						if (direct.has_value()) { CHECK(is_from(*direct, *expected_direct)); }
					}
					// The fast composer filters synchronizations by a hash of the symbols, which numbering changes,
					//  so it can build other redundant states than on the widened operands.
					check_equivalent(
						[&] {
							return intv_alg::compose_fast(lhs, rhs, lhs_sync, 0, project_out, jump_mode, normalization);
						},
						[&] {
							return NftIntv::from_nft(
								nft_alg::compose_fast(
									lhs_nft, rhs_nft, lhs_sync, 0, project_out, jump_mode, normalization
								)
							);
						}
					);
					if (!jumps) {
						check_equivalent(
							[&] {
								return intv_alg::compose_fast_no_jump(
									lhs, rhs, lhs_sync, 0, project_out, normalization
								);
							},
							[&] {
								return NftIntv::from_nft(
									nft_alg::compose_fast_no_jump(
										lhs_nft, rhs_nft, lhs_sync, 0, project_out, normalization
									)
								);
							}
						);
					}
				}
			}
		}
	}
}
