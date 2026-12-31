/** @file
 * @brief Differential tests of interval NFT free operations against their widened ordinary-NFT counterparts.
 */

#include "mata/nftintv/operations.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/builder.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/builder.hh"
#include "random-intv.hh"

#include "random-nftintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <array>
#include <functional>
#include <optional>
#include <random>
#include <set>
#include <span>
#include <sstream>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using mata::EnumAlphabet;
using mata::nft::Nft;
using mata::utils::OrdVector;
namespace nft = mata::nft;

namespace {

using ProductMap = std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>;

OrdVector<Symbol> symbols_of(const std::span<const Interval> intervals) {
	OrdVector<Symbol> symbols{};
	for (const Interval interval : intervals) {
		for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			symbols.insert(static_cast<Symbol>(symbol));
		}
	}
	return symbols;
}

bool same_structure(const NftIntv& actual, const Nft& expected) { return actual.to_nft().is_identical(expected); }

/// A two-level chain with independent choices on its two tracks.
NftIntv pair_aut(
	const Symbol first_lo = 'a', const Symbol first_hi = 'c', const Symbol second_lo = 'x', const Symbol second_hi = 'z'
) {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3)};
	aut.initial.insert(0);
	aut.final.insert(2);
	aut.add_transition(0, {first_lo, first_hi}, 1);
	aut.add_transition(1, {second_lo, second_hi}, 2);
	return aut;
}

/// A jump from one level-zero state to another: one symbol is copied to every level.
NftIntv copy_aut(const Symbol lo = 'a', const Symbol hi = 'c') {
	NftIntv aut{NftIntv::with_levels(2, 2)};
	aut.initial.insert(0);
	aut.final.insert(1);
	aut.add_transition(0, {lo, hi}, 1);
	return aut;
}

NftIntv independent_pairs(const Symbol lo = 'a', const Symbol hi = 'c') { return pair_aut(lo, hi, lo, hi); }

/// Pairs (anything, b); DONT_CARE deliberately permits unequal levels.
NftIntv wildcard_aut() {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3)};
	aut.initial.insert(0);
	aut.final.insert(2);
	aut.add_transition(0, Interval{DONT_CARE}, 1);
	aut.add_transition(1, 'b', 2);
	return aut;
}

/// The pair (a, the empty word), with EPSILON padding the second track.
NftIntv epsilon_aut() {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3)};
	aut.initial.insert(0);
	aut.final.insert(2);
	aut.add_transition(0, 'a', 1);
	aut.add_transition(1, Interval{EPSILON}, 2);
	return aut;
}

NftIntv mapping_aut(const Symbol from = 'a', const Symbol to = 'b') { return pair_aut(from, from, to, to); }

OrdVector<Symbol> ordinary_used_symbols(const Nft& aut) {
	OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};
	symbols.erase(DONT_CARE);
	symbols.erase(EPSILON);
	return symbols;
}

const std::vector<Interval>& abc_xyz() {
	static const std::vector<Interval> alphabet{{'a', 'd'}, {'x', 'z'}};
	return alphabet;
}

/// The keys of @p map whose states share a level: in the NFT product, exactly the pairs that are not pending.
std::set<std::pair<State, State>> same_level_pairs(const ProductMap& map, const NftIntv& lhs, const NftIntv& rhs) {
	std::set<std::pair<State, State>> pairs{};
	for (const auto& [pair, state] : map) {
		if (lhs.levels[pair.first] == rhs.levels[pair.second]) { pairs.insert(pair); }
	}
	return pairs;
}

/// Checks the interval product @p actual against the NFT product @p expected of the widened operands: equal
///  languages under @p jump_mode, the same pairs that are not pending, and product states for the other mapped pairs
///  that the NFT product also has.
void check_product(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const NftIntv& actual,
	const ProductMap& actual_map,
	const Nft& expected,
	const ProductMap& expected_map,
	const JumpMode jump_mode,
	const std::function<bool(State, State)>& final_condition,
	const mata::Alphabet* const alphabet = nullptr
) {
	CHECK(test::equivalent_products(actual.to_nft(), expected, jump_mode, alphabet));
	CHECK(same_level_pairs(actual_map, lhs, rhs) == same_level_pairs(expected_map, lhs, rhs));
	for (const auto& [pair, state] : actual_map) {
		CHECK(expected_map.contains(pair));
		REQUIRE(state < actual.num_of_states());
		CHECK(actual.final.contains(state) == final_condition(pair.first, pair.second));
	}
}

constexpr Symbol RANDOM_SYMBOLS{10};

/**
 * @brief A random interval NFT over the symbols below @c RANDOM_SYMBOLS, with wide, adjacent and singleton intervals.
 * @param[in] jumps Whether transitions may skip levels; each such transition is a RepeatSymbol jump.
 * @param[in] specials Whether DONT_CARE and EPSILON label transitions too.
 * @param[in] inner_finals Whether states off level 0 may be final.
 */
NftIntv random_aut(
	std::mt19937& rng, const size_t num_of_levels, const bool jumps, const bool specials, const bool inner_finals
) {
	const size_t per_level{2 + rng() % 2};
	std::vector<Level> levels{};
	for (size_t level{0}; level < num_of_levels; ++level) {
		levels.insert(levels.end(), per_level, static_cast<Level>(level));
	}
	NftIntv aut{NftIntv::with_levels(Levels{num_of_levels, levels}, levels.size())};
	const auto state_on{[&](const size_t level) { return static_cast<State>(level * per_level + rng() % per_level); }};
	aut.initial.insert(0);
	if (rng() % 3 == 0) { aut.initial.insert(1); }
	for (State state{0}; state < levels.size(); ++state) {
		if ((levels[state] == 0 || inner_finals) && rng() % 3 == 0) { aut.final.insert(state); }
	}
	if (aut.final.empty()) { aut.final.insert(state_on(0)); }
	for (State state{0}; state < levels.size(); ++state) {
		const size_t level{levels[state]};
		for (size_t n{rng() % 4}; n > 0; --n) {
			size_t target_level{(level + 1) % num_of_levels};
			// The levels a jump can reach: above the next one, or level 0 after the last.
			const size_t num_of_jump_levels{num_of_levels - level - 1};
			if (jumps && num_of_jump_levels > 0 && rng() % 3 == 0) {
				const size_t pick{rng() % num_of_jump_levels};
				target_level = pick == 0 ? 0 : level + 1 + pick;
			}
			const Symbol lo{static_cast<Symbol>(rng() % RANDOM_SYMBOLS)};
			Interval label{};
			switch (rng() % (specials ? 7 : 5)) {
				case 0:
				case 1:
					label = {lo, static_cast<Symbol>(lo + rng() % (RANDOM_SYMBOLS - lo))};
					break;
				case 2:
					label = Interval{lo};
					break;
				case 3:
					label = {lo, std::min<Symbol>(lo + 1, RANDOM_SYMBOLS - 1)};
					break;
				case 4:
					label = {0, RANDOM_SYMBOLS - 1};
					break;
				case 5:
					label = Interval{DONT_CARE};
					break;
				default:
					label = Interval{EPSILON};
					break;
			}
			aut.add_transition(state, label, state_on(target_level));
		}
	}
	return aut;
}

} // namespace

TEST_CASE("mata::nftintv::union_nondet copying, consuming and aliased overloads") {
	const NftIntv lhs{copy_aut()};
	const NftIntv rhs{epsilon_aut()};
	const Nft expected{nft::union_nondet(lhs.to_nft(), rhs.to_nft())};
	CHECK(same_structure(union_nondet(lhs, rhs), expected));

	NftIntv moved_lhs{lhs};
	CHECK(same_structure(union_nondet(std::move(moved_lhs), rhs), expected));
	CHECK(moved_lhs.num_of_states() == 0);
	CHECK(moved_lhs.levels.num_of_levels == lhs.levels.num_of_levels);

	NftIntv both_lhs{lhs};
	NftIntv both_rhs{rhs};
	CHECK(same_structure(union_nondet(std::move(both_lhs), std::move(both_rhs)), expected));
	CHECK(both_lhs.num_of_states() == 0);
	CHECK(both_rhs.num_of_states() == 0);
	CHECK(both_rhs.delta.num_of_states() == 0);

	NftIntv alias{lhs};
	const Nft alias_expected{nft::union_nondet(lhs.to_nft(), lhs.to_nft())};
	CHECK(same_structure(union_nondet(std::move(alias), alias), alias_expected));
}

TEST_CASE("mata::nftintv::intersection preserves copies, wildcards and EPSILON") {
	const NftIntv copied{copy_aut('a', 'c')};
	const NftIntv pairs{independent_pairs('a', 'c')};
	const auto both_final{[&](const State l, const State r) {
		return copied.final.contains(l) && pairs.final.contains(r);
	}};
	ProductMap product{};
	ProductMap expected_product{};
	const Nft expected{nft::intersection(copied.to_nft(), pairs.to_nft(), &expected_product)};
	const NftIntv result{intersection(copied, pairs, &product)};
	check_product(copied, pairs, result, product, expected, expected_product, JumpMode::RepeatSymbol, both_final);
	// The copy region becomes one jump: no pending state is left in the product.
	CHECK(result.num_of_states() < expected.num_of_states());

	const Nft concrete{result.to_nft()};
	CHECK(concrete.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
	CHECK(concrete.is_in_lang_by_levels({Word{'c'}, Word{'c'}}));
	CHECK_FALSE(concrete.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK_FALSE(copied.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK(pairs.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	const NftIntv wildcard{wildcard_aut()};
	CHECK(wildcard.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK(wildcard.to_nft().is_in_lang_by_levels({Word{'z'}, Word{'b'}}));
	const NftIntv wildcard_result{intersection(wildcard, pairs)};
	CHECK(same_structure(wildcard_result, nft::intersection(wildcard.to_nft(), pairs.to_nft())));
	// (anything, b) ∩ ([a-c], [a-c]): the wildcard admits every first-track symbol of the other operand.
	CHECK(wildcard_result.to_nft().is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
	CHECK(wildcard_result.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK_FALSE(wildcard_result.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
	CHECK_FALSE(wildcard_result.to_nft().is_in_lang_by_levels({Word{'z'}, Word{'b'}}));

	const NftIntv padded{epsilon_aut()};
	CHECK(padded.to_nft().is_in_lang_by_levels({Word{'a'}, Word{}}));
	CHECK(same_structure(intersection(padded, padded), nft::intersection(padded.to_nft(), padded.to_nft())));
}

TEST_CASE("mata::nftintv::intersection of overlapping jump regions") {
	// Three levels. lhs: a jump over [a, f] from level 0, or [b, h] then a jump over [c, k] from level 1.
	NftIntv lhs{NftIntv::with_levels(Levels{3, {0, 1, 0}}, 3, {0}, {2})};
	lhs.add_transition(0, {'a', 'f'}, 2);
	lhs.add_transition(0, {'b', 'h'}, 1);
	lhs.add_transition(1, {'c', 'k'}, 2);
	// rhs: [d, z] then a jump over [a, e] from level 1; or a jump over [e, g] from level 0 to level 2, then DONT_CARE.
	NftIntv rhs{NftIntv::with_levels(Levels{3, {0, 1, 0, 2}}, 4, {0}, {2})};
	rhs.add_transition(0, {'d', 'z'}, 1);
	rhs.add_transition(1, {'a', 'e'}, 2);
	rhs.add_transition(0, {'e', 'g'}, 3);
	rhs.add_transition(3, DONT_CARE, 2);
	const auto both_final{[&](const State l, const State r) { return lhs.final.contains(l) && rhs.final.contains(r); }};
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		ProductMap actual_map{};
		ProductMap expected_map{};
		const NftIntv actual{intersection(lhs, rhs, &actual_map, jump_mode)};
		const Nft expected{nft::intersection(lhs.to_nft(), rhs.to_nft(), &expected_map, jump_mode)};
		check_product(lhs, rhs, actual, actual_map, expected, expected_map, jump_mode, both_final);
	}
	const Nft repeated{intersection(lhs, rhs).to_nft()};
	// Both jumps from level 0: one symbol of [e, f] on all levels.
	CHECK(repeated.is_in_lang_by_levels({Word{'e'}, Word{'e'}, Word{'e'}}));
	CHECK_FALSE(repeated.is_in_lang_by_levels({Word{'e'}, Word{'f'}, Word{'f'}}));
	// [d, z] then the rhs jump over [a, e], against the lhs jump or [b, h] then the lhs jump over [c, k].
	CHECK(repeated.is_in_lang_by_levels({Word{'d'}, Word{'d'}, Word{'d'}}));
	CHECK(repeated.is_in_lang_by_levels({Word{'d'}, Word{'e'}, Word{'e'}}));
	CHECK_FALSE(repeated.is_in_lang_by_levels({Word{'d'}, Word{'d'}, Word{'e'}}));
	// [b, h] and the lhs jump from level 1 against the rhs jump to level 2 and DONT_CARE: one symbol of [e, g].
	CHECK(repeated.is_in_lang_by_levels({Word{'g'}, Word{'g'}, Word{'g'}}));
	CHECK_FALSE(repeated.is_in_lang_by_levels({Word{'g'}, Word{'f'}, Word{'f'}}));
}

TEST_CASE("mata::nftintv::intersection resumes a pending EPSILON jump") {
	// lhs: the whole-round jumps (EPSILON, EPSILON) and [a, c] copied. rhs: EPSILON, then a or EPSILON.
	NftIntv lhs{NftIntv::with_levels(Levels{2, {0, 0}}, 2, {0}, {1})};
	lhs.add_transition(0, Interval{EPSILON}, 1);
	lhs.add_transition(0, {'a', 'c'}, 1);
	NftIntv rhs{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
	rhs.add_transition(0, Interval{EPSILON}, 1);
	rhs.add_transition(1, 'a', 2);
	rhs.add_transition(1, Interval{EPSILON}, 2);
	const auto both_final{[&](const State l, const State r) { return lhs.final.contains(l) && rhs.final.contains(r); }};
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		ProductMap actual_map{};
		ProductMap expected_map{};
		const NftIntv actual{intersection(lhs, rhs, &actual_map, jump_mode)};
		const Nft expected{nft::intersection(lhs.to_nft(), rhs.to_nft(), &expected_map, jump_mode)};
		check_product(lhs, rhs, actual, actual_map, expected, expected_map, jump_mode, both_final);
	}
	// No jump mode can match the EPSILON padding against a letter on level 1.
	for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		CAPTURE(mode);
		const NftIntv result{intersection(lhs, rhs, nullptr, mode)};
		CHECK_FALSE(result.is_in_lang_by_levels({Word{}, Word{'a'}}, false, mode));
		CHECK(result.is_in_lang_by_levels({Word{}, Word{}}, false, mode));
	}
}

TEST_CASE("mata::nftintv::intersection and algorithms::product agree with the NFT product on random operands") {
	std::mt19937 rng{20'261'203};
	OrdVector<Symbol> symbols{};
	for (Symbol symbol{0}; symbol < RANDOM_SYMBOLS; ++symbol) { symbols.insert(symbol); }
	const EnumAlphabet alphabet{symbols};
	for (size_t iteration{0}; iteration < 600; ++iteration) {
		const size_t num_of_levels{2 + iteration % 2};
		const bool jumps{iteration % 5 != 0};
		const bool specials{iteration % 3 != 0};
		const bool inner_finals{iteration % 4 == 1};
		const NftIntv lhs{random_aut(rng, num_of_levels, jumps, specials, inner_finals)};
		const NftIntv rhs{random_aut(rng, num_of_levels, jumps, specials, inner_finals)};
		const auto both_final{[&](const State l, const State r) {
			return lhs.final.contains(l) && rhs.final.contains(r);
		}};
		const auto either_final{[&](const State l, const State r) {
			return lhs.final.contains(l) || rhs.final.contains(r);
		}};
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
			CAPTURE(iteration, static_cast<int>(jump_mode));
			ProductMap actual_map{};
			ProductMap expected_map{};
			const NftIntv actual{intersection(lhs, rhs, &actual_map, jump_mode)};
			const Nft expected{nft::intersection(lhs.to_nft(), rhs.to_nft(), &expected_map, jump_mode)};
			check_product(lhs, rhs, actual, actual_map, expected, expected_map, jump_mode, both_final, &alphabet);
			// Without jumps nothing is pending, and the product is the NFT one, state numbers included.
			if (!jumps) { CHECK(same_structure(actual, expected)); }

			// An either-final condition makes pending pairs inside regions final in the NFT product.
			ProductMap actual_either_map{};
			ProductMap expected_either_map{};
			const NftIntv actual_either{algorithms::product(lhs, rhs, either_final, &actual_either_map, jump_mode)};
			const Nft expected_either{
				nft::algorithms::product(lhs.to_nft(), rhs.to_nft(), either_final, &expected_either_map, jump_mode)
			};
			check_product(
				lhs, rhs, actual_either, actual_either_map, expected_either, expected_either_map, jump_mode,
				either_final, &alphabet
			);
		}
	}
}

TEST_CASE("mata::nftintv::intersection and algorithms::product of empty operands") {
	std::mt19937 rng{20'261'204};
	const NftIntv aut{random_aut(rng, 3, true, true, false)};
	NftIntv no_final{aut};
	no_final.final.clear();
	const NftIntv no_states{NftIntv::with_levels(3)};
	for (const NftIntv* const empty : std::vector<const NftIntv*>{&no_final, &no_states}) {
		ProductMap map{};
		const NftIntv lhs_empty{intersection(*empty, aut, &map)};
		CHECK(lhs_empty.num_of_states() == 0);
		CHECK(lhs_empty.levels.num_of_levels == 3);
		CHECK(map.empty());
		CHECK(intersection(aut, *empty).num_of_states() == 0);
		const auto both_final{[&](const State l, const State r) {
			return empty->final.contains(l) && aut.final.contains(r);
		}};
		const NftIntv product{algorithms::product(*empty, aut, both_final)};
		CHECK(product.to_nft().is_lang_empty());
		if (empty == &no_states) { CHECK(product.num_of_states() == 0); }
	}
	CHECK_THROWS_AS(intersection(aut, NftIntv::with_levels(2)), std::invalid_argument);
}

TEST_CASE("mata::nftintv::compose vector and single-level overloads") {
	const NftIntv lhs{mapping_aut('a', 'b')};
	const NftIntv rhs{mapping_aut('b', 'c')};
	const OrdVector<Level> lhs_sync{1};
	const OrdVector<Level> rhs_sync{0};
	const Nft expected{nft::compose(
		lhs.to_nft(), rhs.to_nft(), lhs_sync, rhs_sync, true, JumpMode::RepeatSymbol, CompositionMode::General,
		CompositionNormalization::None
	)};
	const NftIntv result{compose(
		lhs, rhs, lhs_sync, rhs_sync, true, JumpMode::RepeatSymbol, CompositionMode::General,
		CompositionNormalization::None
	)};
	CHECK(same_structure(result, expected));
	CHECK(same_structure(
		compose(lhs, rhs, 1, 0, true, JumpMode::RepeatSymbol, CompositionMode::General, CompositionNormalization::None),
		expected
	));
	CHECK(result.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'c'}}));
	CHECK_FALSE(result.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	// A jump operand takes the identity-jump product, which builds other states than the widened composition.
	const NftIntv jump{copy_aut('b', 'b')};
	CHECK(
		nft::are_equivalent(
			compose(jump, rhs, lhs_sync, rhs_sync).to_nft(),
			nft::compose(jump.to_nft(), rhs.to_nft(), lhs_sync, rhs_sync), JumpMode::RepeatSymbol
		)
	);

	const NftIntv padded_lhs{epsilon_aut()};
	NftIntv padded_rhs{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3)};
	padded_rhs.initial.insert(0);
	padded_rhs.final.insert(2);
	padded_rhs.add_transition(0, Interval{EPSILON}, 1);
	padded_rhs.add_transition(1, 'c', 2);
	CHECK(same_structure(
		compose(padded_lhs, padded_rhs, lhs_sync, rhs_sync),
		nft::compose(padded_lhs.to_nft(), padded_rhs.to_nft(), lhs_sync, rhs_sync)
	));
}

TEST_CASE("mata::nftintv native fast composition matches widening on random no-jump operands") {
	using test::check_equivalent;
	const std::vector<CompositionNormalization> normalizations{
		CompositionNormalization::None, CompositionNormalization::GeneratedOnly, CompositionNormalization::Full,
		CompositionNormalization::Trim
	};
	for (uint32_t seed{0}; seed < 40; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed + 31'000};
		const size_t num_of_levels{1 + seed % 3};
		const NftIntv lhs{test::random_nftintv(rng, num_of_levels, 3, false)};
		const NftIntv rhs{test::random_nftintv(rng, num_of_levels, 3, false)};
		const Level lhs_sync{static_cast<Level>(seed % num_of_levels)};
		const Level rhs_sync{static_cast<Level>((seed / 3) % num_of_levels)};
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
			CAPTURE(jump_mode);
			for (const bool project_out : {false, true}) {
				if (project_out && lhs.levels.num_of_levels == 1 && rhs.levels.num_of_levels == 1) { continue; }
				for (const CompositionNormalization normalization : normalizations) {
					CAPTURE(project_out, normalization);
					check_equivalent(
						[&] {
							return algorithms::compose_fast(
								lhs, rhs, lhs_sync, rhs_sync, project_out, jump_mode, normalization
							);
						},
						[&] {
							return NftIntv::from_nft(
								nft::algorithms::compose_fast(
									lhs.to_nft(), rhs.to_nft(), lhs_sync, rhs_sync, project_out, jump_mode,
									normalization
								)
							);
						}
					);
				}
			}
		}
	}
}

TEST_CASE("mata::nftintv composition distinguishes fast and general DONT_CARE EPSILON matching") {
	using test::check_equivalent;
	NftIntv lhs{wildcard_aut()};
	NftIntv rhs{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
	rhs.add_transition(0, Interval{EPSILON}, 1);
	rhs.add_transition(1, 'c', 2);
	for (const bool project_out : {false, true}) {
		CAPTURE(project_out);
		check_equivalent(
			[&] { return algorithms::compose_fast(lhs, rhs, 0, 0, project_out, JumpMode::RepeatSymbol); },
			[&] {
				return NftIntv::from_nft(
					nft::algorithms::compose_fast(lhs.to_nft(), rhs.to_nft(), 0, 0, project_out, JumpMode::RepeatSymbol)
				);
			}
		);
		check_equivalent(
			[&] { return compose(lhs, rhs, 0, 0, project_out, JumpMode::RepeatSymbol, CompositionMode::General); },
			[&] {
				return NftIntv::from_nft(
					nft::compose(
						lhs.to_nft(), rhs.to_nft(), OrdVector<Level>{0}, OrdVector<Level>{0}, project_out,
						JumpMode::RepeatSymbol, CompositionMode::General
					)
				);
			}
		);
	}
}

TEST_CASE("mata::nftintv native fast composition of empty operands") {
	const NftIntv empty{NftIntv::with_levels(3)};
	NftIntv no_final{pair_aut()};
	no_final.final.clear();
	for (const NftIntv* const aut : std::vector<const NftIntv*>{&empty, &no_final}) {
		const NftIntv result{algorithms::compose_fast_no_jump(*aut, pair_aut(), 1, 0, true)};
		CHECK(result.to_nft().is_lang_empty());
		CHECK(
			nft::are_equivalent(
				result.to_nft(), nft::algorithms::compose_fast_no_jump(aut->to_nft(), pair_aut().to_nft(), 1, 0, true)
			)
		);
	}
}

TEST_CASE("mata::nftintv native fast composition matches widening without jumps") {
	std::mt19937 rng{0xf0'41};
	for (size_t trial{0}; trial < 500; ++trial) {
		const size_t num_of_levels{1 + rng() % 3};
		const Level lhs_sync{static_cast<Level>(rng() % num_of_levels)};
		const Level rhs_sync{static_cast<Level>(rng() % num_of_levels)};
		const bool project_out_sync_levels{rng() % 2 == 0};
		for (size_t operands{0}; operands < 2; ++operands) {
			NftIntv aut{NftIntv::with_levels(num_of_levels)};
			if (rng() % 2 == 0) {
				const State source{aut.add_state_with_level(0)};
				aut.initial.insert(source);
				if (rng() % 2 == 0) { aut.final.insert(source); }
				for (size_t transition{0}; transition < 3; ++transition) {
					State target{aut.add_state_with_level(0)};
					if (rng() % 2 == 0) { target = source; }
					State inner{target};
					for (Level level{0}; level < num_of_levels; ++level) {
						const Symbol lo{static_cast<Symbol>(rng() % 6)};
						const Symbol symbol{
							rng() % 5 == 0	 ? DONT_CARE
							: rng() % 5 == 0 ? EPSILON
											 : static_cast<Symbol>(lo + rng() % 4)
						};
						State next{level + 1 == num_of_levels ? target : aut.add_state_with_level(level + 1)};
						aut.add_transition(inner, Interval{symbol}, next);
						if (rng() % 2 == 0) {
							const Level alternative_level{
								next == target	? Level{0}
								: next == inner ? Level{0}
												: static_cast<Level>(num_of_levels - 1)
							};
							State alternative{rng() % 2 == 0 ? next : aut.add_state_with_level(alternative_level)};
							aut.delta.add(inner, Interval{symbol}, alternative);
						}
						inner = next;
					}
				}
			}
			NftIntv other{aut};
			for (const bool project_out : {project_out_sync_levels, !project_out_sync_levels}) {
				if (num_of_levels < 2 && project_out) { continue; }
				const auto run = [&](JumpMode jump_mode, CompositionNormalization normalization) {
					return algorithms::compose_fast(
						aut, other, lhs_sync, rhs_sync, project_out, jump_mode, normalization
					);
				};
				const auto reference = [&](JumpMode jump_mode, CompositionNormalization normalization) {
					return NftIntv::from_nft(
						nft::algorithms::compose_fast(
							aut.to_nft(), other.to_nft(), lhs_sync, rhs_sync, project_out, jump_mode, normalization
						)
					);
				};
				for (const auto normalization :
					 {CompositionNormalization::None, CompositionNormalization::Auto,
					  CompositionNormalization::GeneratedOnly, CompositionNormalization::Full,
					  CompositionNormalization::Trim}) {
					for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
						CHECK(
							nft::are_equivalent(
								run(jump_mode, normalization).to_nft(), reference(jump_mode, normalization).to_nft()
							)
						);
					}
				}
			}
		}
	}
}

TEST_CASE("mata::nftintv::concatenate overloads and nth power") {
	const NftIntv lhs{pair_aut()};
	const NftIntv rhs{epsilon_aut()};
	for (const bool use_epsilon : {false, true}) {
		StateRenaming lhs_map{};
		StateRenaming rhs_map{};
		StateRenaming expected_lhs_map{};
		StateRenaming expected_rhs_map{};
		const Nft expected{
			nft::concatenate(lhs.to_nft(), rhs.to_nft(), use_epsilon, &expected_lhs_map, &expected_rhs_map)
		};
		CHECK(same_structure(concatenate(lhs, rhs, use_epsilon, &lhs_map, &rhs_map), expected));
		CHECK(lhs_map == expected_lhs_map);
		CHECK(rhs_map == expected_rhs_map);

		NftIntv moved_lhs{lhs};
		StateRenaming moved_lhs_map{};
		StateRenaming moved_rhs_map{};
		CHECK(same_structure(
			concatenate(std::move(moved_lhs), rhs, use_epsilon, &moved_lhs_map, &moved_rhs_map), expected
		));
		CHECK(moved_lhs.num_of_states() == 0);
		CHECK(moved_lhs_map == expected_lhs_map);
		CHECK(moved_rhs_map == expected_rhs_map);

		NftIntv both_lhs{lhs};
		NftIntv both_rhs{rhs};
		CHECK(same_structure(concatenate(std::move(both_lhs), std::move(both_rhs), use_epsilon), expected));
		CHECK(both_lhs.num_of_states() == 0);
		CHECK(both_rhs.num_of_states() == 0);
	}

	const NftIntv jumped{copy_aut('b', 'b')};
	NftIntv alias{jumped};
	CHECK(same_structure(
		concatenate(std::move(alias), alias, true), nft::concatenate(jumped.to_nft(), jumped.to_nft(), true)
	));

	for (const unsigned power : {0U, 1U, 2U, 3U}) {
		CHECK(same_structure(concatenate_nth_power(lhs, power), nft::concatenate_nth_power(lhs.to_nft(), power)));
	}
	NftIntv consumed{lhs};
	const NftIntv powered{concatenate_nth_power(std::move(consumed), 2)};
	CHECK(same_structure(powered, nft::concatenate_nth_power(lhs.to_nft(), 2)));
	CHECK(consumed.num_of_states() == 0);
}

TEST_CASE("mata::nftintv::complement explicit and used alphabets") {
	const NftIntv pairs{pair_aut()};
	const std::vector<Interval> alphabet{abc_xyz()};
	CHECK(same_structure(complement(pairs, alphabet), nft::complement(pairs.to_nft(), symbols_of(alphabet))));
	CHECK(same_structure(complement(pairs), nft::complement(pairs.to_nft(), ordinary_used_symbols(pairs.to_nft()))));

	const NftIntv copied{copy_aut()};
	CHECK(same_structure(complement(copied, alphabet), nft::complement(copied.to_nft(), symbols_of(alphabet))));
	const NftIntv wildcard{wildcard_aut()};
	const std::vector<Interval> wildcard_alphabet{{'a', 'c'}};
	CHECK(same_structure(
		complement(wildcard, wildcard_alphabet), nft::complement(wildcard.to_nft(), symbols_of(wildcard_alphabet))
	));
}

TEST_CASE("mata::nftintv::determinize and reduce pass through state maps") {
	NftIntv nondet{pair_aut()};
	const State branch{nondet.add_state_with_level(1)};
	nondet.add_transition(0, {'a', 'b'}, branch);
	nondet.add_transition(branch, 'x', 2);

	mata::SubsetMap subsets{};
	mata::SubsetMap expected_subsets{};
	const Nft expected{nft::determinize(nondet.to_nft(), &expected_subsets)};
	CHECK(same_structure(determinize(nondet, &subsets), expected));
	CHECK(subsets == expected_subsets);
	CHECK(same_structure(determinize(nondet), expected));

	const NftIntv copied{copy_aut()};
	CHECK(same_structure(determinize(copied), nft::determinize(copied.to_nft())));

	StateRenaming renaming{};
	StateRenaming expected_renaming{};
	const Nft reduced{nft::reduce(nondet.to_nft(), &expected_renaming)};
	CHECK(same_structure(reduce(nondet, &renaming), reduced));
	CHECK(renaming == expected_renaming);
	CHECK(same_structure(reduce(nondet), nft::reduce(nondet.to_nft())));
}

TEST_CASE("mata::nftintv::determinize maps the only set of an NFT without transitions") {
	mata::SubsetMap subsets{};
	const NftIntv aut{NftIntv::with_levels(2, 2, {0, 1}, {1})};
	CHECK(determinize(aut, &subsets).num_of_states() == 1);
	CHECK(subsets == mata::SubsetMap{{{0, 1}, 0}});
}

TEST_CASE("mata::nftintv reduce keeps a jump and a step with identical continuation") {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0, 0, 1, 0, 1}}, 5, {0}, {3})};
	aut.add_transition(0, {'a', 'b'}, 1);
	aut.add_transition(0, {'a', 'b'}, 2);
	aut.add_transition(0, 'c', 4);
	for (const State source : std::array<State, 3>{1, 2, 4}) { aut.add_transition(source, EPSILON, 3); }

	StateRenaming renaming;
	const NftIntv reduced{reduce(aut, &renaming)};
	CHECK(renaming.at(2) == renaming.at(4));
	CHECK(renaming.at(1) != renaming.at(2));
	for (State q{0}; q < aut.num_of_states(); ++q) { CHECK(reduced.levels[renaming.at(q)] == aut.levels[q]); }
	CHECK(reduced.is_in_lang_by_levels({Word{'a'}, Word{}}));
	CHECK(reduced.is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
	CHECK_FALSE(reduced.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK(reduced.is_in_lang_by_levels({Word{'a'}, Word{'b'}}, false, JumpMode::AppendDontCares));
	CHECK_FALSE(reduced.is_in_lang_by_levels({Word{'c'}, Word{'c'}}));
}

TEST_CASE("mata::nftintv::inclusion and equivalence distinguish copies from pairs") {
	const NftIntv copied{copy_aut('a', 'c')};
	const NftIntv pairs{independent_pairs('a', 'c')};
	const std::vector<Interval> alphabet{{'a', 'd'}};
	const EnumAlphabet ordinary_alphabet{symbols_of(alphabet)};
	CHECK(is_included(copied, pairs, alphabet));
	CHECK(
		is_included(copied, pairs, alphabet) ==
		nft::is_included(copied.to_nft(), pairs.to_nft(), nullptr, &ordinary_alphabet)
	);
	CHECK(is_included(copied, pairs));
	CHECK_FALSE(is_included(pairs, copied));
	CHECK_FALSE(is_included(pairs, copied, alphabet));

	Run cex{};
	Run expected_cex{};
	const Nft widened_pairs{pairs.to_nft()};
	const Nft widened_copy{copied.to_nft()};
	const bool expected_included{nft::is_included(widened_pairs, widened_copy, &expected_cex)};
	const bool actual_included{is_included(pairs, copied, &cex)};
	CHECK(actual_included == expected_included);
	REQUIRE_FALSE(actual_included);
	CHECK(cex.word == expected_cex.word);
	CHECK(widened_pairs.is_in_lang(cex.word));
	CHECK_FALSE(widened_copy.is_in_lang(cex.word));

	const NftIntv ab_pairs{pair_aut('a', 'c', 'b', 'b')};
	const NftIntv wildcard{wildcard_aut()};
	CHECK(is_included(ab_pairs, wildcard, alphabet));
	CHECK_FALSE(is_included(wildcard, ab_pairs, alphabet));

	CHECK_FALSE(are_equivalent(copied, pairs, alphabet));
	CHECK_FALSE(are_equivalent(copied, pairs));
	CHECK(are_equivalent(copied, copied, alphabet));
	CHECK(are_equivalent(copied, copied));
	CHECK(
		are_equivalent(copied, pairs, alphabet) ==
		nft::are_equivalent(copied.to_nft(), pairs.to_nft(), &ordinary_alphabet)
	);
}

TEST_CASE("mata::nftintv::inclusion sees letters outside of the alphabet and gives a run of the smaller operand") {
	NftIntv jump{NftIntv::with_levels(2, 2, {0}, {1})};
	jump.add_transition(0, Interval{'a', 'b'}, 1);
	const NftIntv empty{NftIntv::with_levels(2, 1, {0}, {})};
	const std::vector<Interval> alphabet{Interval{'x', 'z'}};
	for (const char* const algorithm : {"naive", "antichains"}) {
		CAPTURE(algorithm);
		const mata::ParameterMap params{{"algorithm", algorithm}};
		Run cex{};
		CHECK_FALSE(is_included(jump, empty, &cex, alphabet, JumpMode::RepeatSymbol, params));
		CHECK(jump.is_in_lang(cex.word));
		CHECK(cex.path == std::vector<State>{0, mata::Limits::max_state, 1});
		CHECK_FALSE(are_equivalent(jump, empty, alphabet, JumpMode::RepeatSymbol, params));
	}
}

TEST_CASE("mata::nftintv::inclusion gives a word without DONT_CARE") {
	NftIntv any{NftIntv::with_levels(2, 2, {0}, {1})};
	any.add_transition(0, Interval{DONT_CARE}, 1);
	const NftIntv empty{NftIntv::with_levels(2, 1, {0}, {})};
	for (const char* const algorithm : {"naive", "antichains"}) {
		CAPTURE(algorithm);
		Run cex{};
		CHECK_FALSE(is_included(any, empty, &cex, {}, JumpMode::RepeatSymbol, {{"algorithm", algorithm}}));
		CHECK(cex.word.size() == 2);
		CHECK(std::ranges::all_of(cex.word, [](const Symbol symbol) { return symbol < DONT_CARE; }));
	}
}

TEST_CASE("mata::nftintv::revert and invert_levels") {
	const NftIntv pairs{pair_aut()};
	CHECK(same_structure(revert(pairs), nft::revert(pairs.to_nft())));
	const NftIntv copied{copy_aut()};
	CHECK(same_structure(revert(copied), nft::revert(copied.to_nft())));

	CHECK(same_structure(invert_levels(pairs), nft::invert_levels(pairs.to_nft())));
	const NftIntv wildcard{wildcard_aut()};
	CHECK(same_structure(
		invert_levels(wildcard, JumpMode::AppendDontCares),
		nft::invert_levels(wildcard.to_nft(), JumpMode::AppendDontCares)
	));
	const NftIntv padded{epsilon_aut()};
	CHECK(same_structure(invert_levels(padded), nft::invert_levels(padded.to_nft())));
}

TEST_CASE("mata::nftintv::remove_epsilon handles padding without jumps") {
	const NftIntv padded{epsilon_aut()};
	const Nft expected{nft::remove_epsilon(padded.to_nft())};
	CHECK(same_structure(remove_epsilon(padded), expected));
	CHECK(padded.to_nft().is_in_lang_by_levels({Word{'a'}, Word{}}));
}

TEST_CASE("mata::nftintv::project_out and project_to all overloads") {
	const NftIntv pairs{pair_aut()};
	CHECK(same_structure(project_out(pairs, Level{0}), nft::project_out(pairs.to_nft(), Level{0})));
	CHECK(
		same_structure(project_out(pairs, OrdVector<Level>{0}), nft::project_out(pairs.to_nft(), OrdVector<Level>{0}))
	);
	CHECK(same_structure(project_to(pairs, Level{1}), nft::project_to(pairs.to_nft(), Level{1})));
	CHECK(same_structure(project_to(pairs, OrdVector<Level>{1}), nft::project_to(pairs.to_nft(), OrdVector<Level>{1})));

	const NftIntv copied{copy_aut()};
	CHECK(same_structure(project_out(copied, Level{1}), nft::project_out(copied.to_nft(), Level{1})));
	const NftIntv wildcard{wildcard_aut()};
	CHECK(same_structure(project_to(wildcard, Level{0}), nft::project_to(wildcard.to_nft(), Level{0})));
	const NftIntv padded{epsilon_aut()};
	CHECK(same_structure(project_out(padded, Level{1}), nft::project_out(padded.to_nft(), Level{1})));
}

TEST_CASE("mata::nftintv::insert_level and insert_levels") {
	// mata adds one inner state per transition after the original level, so one per symbol when widened, and one per
	//  class of the alphabet partition here: the languages agree, the widened result only has more states.
	const auto same_language = [](const NftIntv& actual, const Nft& expected) {
		return nft::are_equivalent(actual.to_nft(), expected);
	};
	const NftIntv pairs{pair_aut()};
	const BoolVector mask{true, false, true, false};
	const std::vector<std::vector<Interval>> alphabets{{{'a', 'b'}}, {{'x', 'z'}}};
	CHECK(same_language(
		insert_levels(pairs, mask, alphabets), nft::insert_levels(pairs.to_nft(), mask, {}, JumpMode::RepeatSymbol)
	));
	CHECK(same_language(insert_levels(pairs, mask), nft::insert_levels(pairs.to_nft(), mask)));

	const std::vector<Interval> alphabet{{'a', 'c'}};
	CHECK(same_language(insert_level(pairs, 1, alphabet), nft::insert_level(pairs.to_nft(), 1, nullptr)));
	CHECK(same_structure(
		insert_level(pairs, 3, {}, JumpMode::AppendDontCares),
		nft::insert_level(pairs.to_nft(), 3, nullptr, JumpMode::AppendDontCares)
	));

	const NftIntv copied{copy_aut()};
	const NftIntv inserted_copy{insert_level(copied, 1)};
	const Nft widened_inserted_copy{nft::insert_level(copied.to_nft(), 1)};
	CHECK(same_structure(inserted_copy, widened_inserted_copy));
	CHECK(inserted_copy.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'z'}, Word{'a'}}));
	CHECK_FALSE(inserted_copy.to_nft().is_in_lang_by_levels({Word{'a'}, Word{'z'}, Word{'b'}}));
}

TEST_CASE("mata::nftintv native invert_levels matches widening on branching paths") {
	NftIntv aut{NftIntv::with_levels(Levels{3, {0, 1, 2, 1, 0}}, 5, {0}, {4})};
	aut.add_transition(0, {'a', 'd'}, 1);
	aut.add_transition(0, 'e', 3);
	aut.add_transition(0, {'a', 'd'}, 4); // A correlated three-level jump.
	aut.add_transition(1, {'b', 'c'}, 2);
	aut.add_transition(1, Interval{DONT_CARE}, 4);
	aut.add_transition(2, {'x', 'z'}, 4);
	aut.add_transition(3, Interval{EPSILON}, 4);
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		CAPTURE(jump_mode);
		CHECK(same_structure(invert_levels(aut, jump_mode), nft::invert_levels(aut.to_nft(), jump_mode)));
	}

	const NftIntv empty{NftIntv::with_levels(3)};
	CHECK(same_structure(invert_levels(empty), nft::invert_levels(empty.to_nft())));
	NftIntv one_level{NftIntv::with_levels(1, 1, {0}, {0})};
	one_level.add_transition(0, {'a', 'c'}, 0);
	one_level.add_transition(0, {'e', 'f'}, 0);
	one_level.add_transition(0, Interval{DONT_CARE}, 0);
	one_level.add_transition(0, Interval{EPSILON}, 0);
	CHECK(same_structure(invert_levels(one_level), nft::invert_levels(one_level.to_nft())));
}

TEST_CASE("mata::nftintv native projection matches widening for every proper level subset") {
	NftIntv aut{NftIntv::with_levels(Levels{3, {0, 1, 2, 1, 0}}, 5, {0}, {4})};
	aut.add_transition(0, {'a', 'd'}, 1);
	aut.add_transition(0, 'e', 3);
	aut.add_transition(0, {'a', 'd'}, 4);
	aut.add_transition(1, {'b', 'c'}, 2);
	aut.add_transition(1, Interval{DONT_CARE}, 4);
	aut.add_transition(2, {'x', 'z'}, 4);
	aut.add_transition(3, Interval{EPSILON}, 4);
	const Nft widened{aut.to_nft()};
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		CAPTURE(jump_mode);
		for (Level level{0}; level < 3; ++level) {
			CHECK(same_structure(project_out(aut, level, jump_mode), nft::project_out(widened, level, jump_mode)));
		}
		for (unsigned mask{1}; mask < 7; ++mask) {
			CAPTURE(mask);
			OrdVector<Level> projected{};
			OrdVector<Level> retained{};
			for (Level level{0}; level < 3; ++level) {
				((mask & (1U << level)) != 0 ? projected : retained).push_back(level);
			}
			CHECK(
				same_structure(project_out(aut, projected, jump_mode), nft::project_out(widened, projected, jump_mode))
			);
			CHECK(same_structure(project_to(aut, retained, jump_mode), nft::project_to(widened, retained, jump_mode)));
		}
	}
	CHECK_THROWS_AS(project_to(aut, OrdVector<Level>{}), std::invalid_argument);
	CHECK_THROWS_AS(nft::project_to(widened, OrdVector<Level>{}), std::invalid_argument);

	NftIntv copied{NftIntv::with_levels(3, 2, {0}, {1})};
	copied.add_transition(0, {'a', 'c'}, 1);
	const NftIntv projected_copy{project_out(copied, Level{1})};
	CHECK(same_structure(projected_copy, nft::project_out(copied.to_nft(), Level{1})));
	CHECK(projected_copy.to_nft().is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
	CHECK_FALSE(projected_copy.to_nft().is_in_lang_by_levels({Word{'b'}, Word{'c'}}));

	const NftIntv empty{NftIntv::with_levels(3)};
	CHECK(same_structure(project_out(empty, Level{2}), nft::project_out(empty.to_nft(), Level{2})));
	CHECK(same_structure(project_to(empty, Level{2}), nft::project_to(empty.to_nft(), Level{2})));
}

TEST_CASE("mata::nftintv::project_out() keeps the domain of a symbol-to-symbol map linear") {
	// 0 -s-> s -s-> 0 for every symbol s: each projected state leads back to the state it came from, whose moves it
	//  would otherwise copy, giving the domain n states of n moves each.
	constexpr State num_of_symbols{64};
	NftIntv input{NftIntv::with_levels(2, num_of_symbols + 1, {0}, {0})};
	input.levels[0] = 0;
	for (State symbol{1}; symbol <= num_of_symbols; ++symbol) {
		input.levels[symbol] = 1;
		input.add_transition(0, symbol, symbol);
		input.add_transition(symbol, symbol, 0);
	}
	const Nft widened{input.to_nft()};
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		CAPTURE(jump_mode);
		const NftIntv actual{project_to(input, 0, jump_mode)};
		CHECK(same_structure(actual, nft::project_to(widened, 0, jump_mode)));
		CHECK(actual.num_of_states() == 1);
		CHECK(actual.delta.num_of_transitions() == 1);
	}
}

TEST_CASE("mata::nftintv::project_out() merges, copies and keeps projected states as nft::project_out() does") {
	// 1, 2 and 7 lead back to 0, which the initial state reaches too: merged into 0. 3 is the only way to 4: kept as
	//  a copy of 4. 5 leads to the final 6, which has no moves: copied.
	NftIntv input{NftIntv::with_levels(Levels{2, {0, 1, 1, 1, 0, 1, 0, 1}}, 8, {0}, {0, 6})};
	input.add_transition(0, 'a', 1);
	input.add_transition(1, 'a', 0);
	input.add_transition(0, 'b', 2);
	input.add_transition(2, {'b', 'c'}, 0);
	input.add_transition(0, 'c', 3);
	input.add_transition(3, 'c', 4);
	input.add_transition(4, 'd', 5);
	input.add_transition(5, 'd', 6);
	input.add_transition(4, 'e', 7);
	input.add_transition(7, 'e', 0);
	const Nft widened{input.to_nft()};
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		CAPTURE(jump_mode);
		const NftIntv actual{project_out(input, Level{1}, jump_mode)};
		CHECK(same_structure(actual, nft::project_out(widened, Level{1}, jump_mode)));
		CHECK(nft::are_equivalent(actual.to_nft(), nft::project_out(widened, Level{1}, jump_mode), jump_mode));
	}
}

TEST_CASE("mata::nftintv native insertion matches widening and shares interval paths") {
	NftIntv aut{NftIntv::with_levels(Levels{3, {0, 1, 2, 1, 0}}, 5, {0}, {4})};
	aut.add_transition(0, {'a', 'd'}, 1);
	aut.add_transition(0, 'e', 3);
	aut.add_transition(0, {'a', 'd'}, 4);
	aut.add_transition(1, {'b', 'c'}, 2);
	aut.add_transition(1, Interval{DONT_CARE}, 4);
	aut.add_transition(2, {'x', 'z'}, 4);
	aut.add_transition(3, Interval{EPSILON}, 4);
	const Nft widened{aut.to_nft()};
	const auto same_language = [](const NftIntv& actual, const Nft& expected) {
		return nft::are_equivalent(actual.to_nft(), expected);
	};
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		CAPTURE(jump_mode);
		for (Level new_level{0}; new_level <= 5; ++new_level) {
			CAPTURE(new_level);
			CHECK(same_language(
				insert_level(aut, new_level, {}, jump_mode), nft::insert_level(widened, new_level, nullptr, jump_mode)
			));
		}
		const std::vector<BoolVector> masks{
			{true, false, true, false, true, false},
			{false, true, true, false, false},
			{true, true, false, false, false}
		};
		for (const BoolVector& mask : masks) {
			const size_t num_inserted{static_cast<size_t>(std::ranges::count(mask, true))};
			std::vector<std::vector<Interval>> alphabets(num_inserted, std::vector<Interval>{{'a', 'c'}, {'x', 'z'}});
			std::vector<std::shared_ptr<mata::Alphabet>> expanded{};
			expanded.reserve(num_inserted);
			for (const auto& alphabet : alphabets) {
				expanded.push_back(std::make_shared<EnumAlphabet>(symbols_of(alphabet)));
			}
			const NftIntv actual{insert_levels(aut, mask, alphabets, jump_mode)};
			const Nft expected{nft::insert_levels(widened, mask, expanded, jump_mode)};
			CHECK(same_language(actual, expected));
		}
	}

	const NftIntv pairs{pair_aut()};
	const NftIntv inserted{insert_level(pairs, 1)};
	CHECK(inserted.num_of_states() < nft::insert_level(pairs.to_nft(), 1).num_of_states());
	REQUIRE(inserted.num_of_states() == 4);
	CHECK(inserted.levels == std::vector<Level>{0, 2, 0, 1});
	REQUIRE(inserted.delta[0].size() == 1);
	CHECK(inserted.delta[0].entries().front().interval() == Interval{'a', 'c'});
	CHECK(inserted.delta[0].entries().front().targets == Targets{3});
	REQUIRE(inserted.delta[3].size() == 1);
	CHECK(inserted.delta[3].entries().front().interval() == Interval{DONT_CARE});
	CHECK(inserted.delta[3].entries().front().targets == Targets{1});

	// A repeated original label after an inserted state must keep concrete paths: interval-sharing would lose the copy.
	const NftIntv copied{copy_aut()};
	const NftIntv inserted_copy{insert_level(copied, 1)};
	CHECK(same_structure(inserted_copy, nft::insert_level(copied.to_nft(), 1)));
	CHECK(inserted_copy.to_nft().is_in_lang_by_levels({Word{'b'}, Word{'q'}, Word{'b'}}));
	CHECK_FALSE(inserted_copy.to_nft().is_in_lang_by_levels({Word{'b'}, Word{'q'}, Word{'c'}}));

	const NftIntv empty{NftIntv::with_levels(3)};
	const BoolVector empty_mask{true, false, true, false, false};
	CHECK(same_structure(insert_levels(empty, empty_mask), nft::insert_levels(empty.to_nft(), empty_mask, {})));
	NftIntv one_level{NftIntv::with_levels(1, 1, {0}, {0})};
	one_level.add_transition(0, {'a', 'c'}, 0);
	one_level.add_transition(0, {'e', 'f'}, 0);
	one_level.add_transition(0, Interval{DONT_CARE}, 0);
	one_level.add_transition(0, Interval{EPSILON}, 0);
	CHECK(same_language(insert_level(one_level, 1), nft::insert_level(one_level.to_nft(), 1)));
	CHECK_THROWS_AS(
		insert_levels(
			aut, BoolVector{true, false, false, false},
			std::vector<std::vector<Interval>>{{{Interval{'a'}}}, {{Interval{'b'}}}}
		),
		std::invalid_argument
	);
	CHECK(same_structure(
		insert_levels(aut, BoolVector{false, false, false}),
		nft::insert_levels(widened, BoolVector{false, false, false}, {})
	));
}

TEST_CASE("mata::nftintv::get_used_intervals filters levels and preserves special labels") {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3)};
	aut.add_transition(0, {'a', 'c'}, 1);
	aut.add_transition(0, {'d', 'f'}, 1);
	aut.add_transition(1, {'b', 'd'}, 2);
	aut.add_transition(1, Interval{DONT_CARE}, 2);
	aut.add_transition(2, Interval{EPSILON}, 0);

	CHECK(get_used_intervals(aut) == std::vector<Interval>{{'a', 'f'}, Interval{DONT_CARE}, Interval{EPSILON}});
	CHECK(get_used_intervals(aut, 0) == std::vector<Interval>{{'a', 'f'}, Interval{EPSILON}});
	CHECK(get_used_intervals(aut, 1) == std::vector<Interval>{{'b', 'd'}, Interval{DONT_CARE}});
}

TEST_CASE("mata::nftintv::has_epsilon_cycle reads only explicit EPSILON edges") {
	NftIntv acyclic{NftIntv::with_levels(2, 3)};
	acyclic.add_transition(0, Interval{EPSILON}, 1);
	acyclic.add_transition(1, Interval{EPSILON}, 2);
	acyclic.add_transition(0, Interval{DONT_CARE}, 0);
	CHECK_FALSE(has_epsilon_cycle(acyclic));
	CHECK_FALSE(has_epsilon_cycle(copy_aut()));

	NftIntv cyclic{acyclic};
	cyclic.add_transition(2, Interval{EPSILON}, 0);
	CHECK(has_epsilon_cycle(cyclic));
	NftIntv self_loop{NftIntv::with_levels(2, 1)};
	self_loop.add_transition(0, Interval{EPSILON}, 0);
	CHECK(has_epsilon_cycle(self_loop));
}

TEST_CASE("mata::nftintv::operator stream uses the interval Mata writer") {
	const NftIntv aut{pair_aut()};
	std::ostringstream streamed{};
	streamed << aut;
	std::ostringstream written{};
	print_to_mata(aut, written);
	CHECK(streamed.str() == written.str());
	CHECK_FALSE(streamed.str().empty());
}

TEST_CASE("mata::nftintv operations on the alphabet partition agree with widening on random NFTs") {
	using test::check_equivalent;
	using test::check_identical;
	const std::vector<Interval> alphabet{{0, 15}, {30, test::MAX_RANDOM_SYMBOL}};
	const std::vector<Interval> alphabet_with_dont_care{{5, 40}, Interval{DONT_CARE}};
	for (uint32_t seed{0}; seed < 120; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + seed % 3};
		const bool jumps{seed % 4 != 0};
		const NftIntv lhs{test::random_nftintv(rng, num_of_levels, 3, jumps)};
		const NftIntv rhs{test::random_nftintv(rng, num_of_levels, 3, jumps)};
		const Nft lhs_nft{lhs.to_nft()};
		const Nft rhs_nft{rhs.to_nft()};
		std::vector<JumpMode> jump_modes{JumpMode::RepeatSymbol, JumpMode::AppendDontCares};
		if (!jumps) { jump_modes.push_back(JumpMode::NoJump); }

		mata::SubsetMap actual_subsets{};
		mata::SubsetMap expected_subsets{};
		check_identical(
			[&] { return determinize(lhs, &actual_subsets); },
			[&] { return NftIntv::from_nft(nft::determinize(lhs_nft, &expected_subsets)); }
		);
		CHECK(actual_subsets == expected_subsets);

		StateRenaming actual_renaming{};
		StateRenaming expected_renaming{};
		check_identical(
			[&] { return reduce(lhs, &actual_renaming); },
			[&] { return NftIntv::from_nft(nft::reduce(lhs_nft, &expected_renaming)); }
		);
		CHECK(actual_renaming == expected_renaming);

		check_identical(
			[&] { return complement(lhs); },
			[&] { return NftIntv::from_nft(nft::complement(lhs_nft, ordinary_used_symbols(lhs_nft))); }
		);
		for (const std::vector<Interval>& symbols : {alphabet, alphabet_with_dont_care}) {
			check_identical(
				[&] { return complement(lhs, symbols); },
				[&] { return NftIntv::from_nft(nft::complement(lhs_nft, symbols_of(symbols))); }
			);
		}

		const auto lhs_sync{static_cast<Level>(seed % num_of_levels)};
		for (const JumpMode jump_mode : jump_modes) {
			CAPTURE(jump_mode);
			for (const bool project_out : {false, true}) {
				// The fast composer prunes by a hash of the symbols, which numbering changes: it keeps other dead
				//  waiting states than on the widened operands.
				check_equivalent(
					[&] { return compose(lhs, rhs, lhs_sync, 0, project_out, jump_mode); },
					[&] {
						return NftIntv::from_nft(
							nft::compose(
								lhs_nft, rhs_nft, OrdVector<Level>{lhs_sync}, OrdVector<Level>{0}, project_out,
								jump_mode
							)
						);
					}
				);
				if (num_of_levels == 3) {
					check_identical(
						[&] {
							return compose(
								lhs, rhs, {0, 2}, {0, 1}, project_out, jump_mode, CompositionMode::General,
								CompositionNormalization::Full
							);
						},
						[&] {
							return NftIntv::from_nft(
								nft::compose(
									lhs_nft, rhs_nft, {0, 2}, {0, 1}, project_out, jump_mode, CompositionMode::General,
									CompositionNormalization::Full
								)
							);
						}
					);
				}
			}

			const NftIntv united{union_nondet(lhs, rhs)};
			for (const NftIntv* const bigger : {&rhs, &united}) {
				const Nft bigger_nft{bigger->to_nft()};
				Run actual_cex{};
				Run expected_cex{};
				const bool included{is_included(lhs, *bigger, &actual_cex, {}, jump_mode)};
				CHECK(included == nft::is_included(lhs_nft, bigger_nft, &expected_cex, nullptr, jump_mode));
				if (!included) {
					CHECK(actual_cex.word == expected_cex.word);
					CHECK(actual_cex.path == expected_cex.path);
				}
				const EnumAlphabet expanded{symbols_of(alphabet)};
				CHECK(
					is_included(lhs, *bigger, alphabet, jump_mode) ==
					nft::is_included(lhs_nft, bigger_nft, nullptr, &expanded, jump_mode)
				);
				CHECK(are_equivalent(lhs, *bigger, jump_mode) == nft::are_equivalent(lhs_nft, bigger_nft, jump_mode));
				CHECK(
					are_equivalent(lhs, *bigger, alphabet, jump_mode) ==
					nft::are_equivalent(lhs_nft, bigger_nft, &expanded, jump_mode)
				);
			}

			check_equivalent(
				[&] { return invert_levels(lhs, jump_mode); },
				[&] { return NftIntv::from_nft(nft::invert_levels(lhs_nft, jump_mode)); }, jump_mode
			);

			if (num_of_levels > 1) {
				const auto level{static_cast<Level>((seed / 3) % num_of_levels)};
				const OrdVector<Level> levels{0, static_cast<Level>(num_of_levels - 1)};
				check_equivalent(
					[&] { return project_out(lhs, level, jump_mode); },
					[&] { return NftIntv::from_nft(nft::project_out(lhs_nft, level, jump_mode)); }, jump_mode
				);
				check_equivalent(
					[&] { return project_out(lhs, levels, jump_mode); },
					[&] { return NftIntv::from_nft(nft::project_out(lhs_nft, levels, jump_mode)); }, jump_mode
				);
				check_equivalent(
					[&] { return project_to(lhs, level, jump_mode); },
					[&] { return NftIntv::from_nft(nft::project_to(lhs_nft, level, jump_mode)); }, jump_mode
				);
				check_equivalent(
					[&] { return project_to(lhs, levels, jump_mode); },
					[&] { return NftIntv::from_nft(nft::project_to(lhs_nft, levels, jump_mode)); }, jump_mode
				);
			}

			// The inner states mata inserts after the original level are one per transition, and so one per symbol
			//  when widened: the numbered result has fewer of them, so only the languages agree.
			for (Level new_level{0}; new_level <= num_of_levels + 1; ++new_level) {
				check_equivalent(
					[&] { return insert_level(lhs, new_level, alphabet, jump_mode); },
					[&] {
						return NftIntv::from_nft(
							nft::insert_level(
								lhs_nft, new_level, std::make_shared<EnumAlphabet>(symbols_of(alphabet)), jump_mode
							)
						);
					}
				);
			}
			BoolVector mask(num_of_levels + 2, true);
			mask[1] = false;
			for (size_t index{3}; index < mask.size(); ++index) { mask[index] = false; }
			const std::vector<std::vector<Interval>> new_level_alphabets{alphabet, {{8, 23}}};
			check_equivalent(
				[&] { return insert_levels(lhs, mask, new_level_alphabets, jump_mode); },
				[&] {
					return NftIntv::from_nft(
						nft::insert_levels(
							lhs_nft, mask,
							{std::make_shared<EnumAlphabet>(symbols_of(alphabet)),
							 std::make_shared<EnumAlphabet>(symbols_of(new_level_alphabets[1]))},
							jump_mode
						)
					);
				}
			);
		}

		for (const Symbol epsilon : {EPSILON, DONT_CARE, Symbol{20}}) {
			check_identical(
				[&] { return remove_epsilon(lhs, epsilon); },
				[&] { return NftIntv::from_nft(nft::remove_epsilon(lhs_nft, epsilon)); }
			);
		}
	}
}

TEST_CASE("mata::nftintv::revert matches widening on random automata") {
	std::mt19937 rng{0xe7'5a'c0'81};
	for (size_t trial{0}; trial < 80; ++trial) {
		CAPTURE(trial);
		const NftIntv aut{testing::random_aut(rng)};
		const Nft expected{nft::revert(aut.to_nft())};
		CHECK(testing::same_structure(revert(aut), expected));
	}
}

TEST_CASE("mata::nftintv::native concatenation matches widening on random automata") {
	std::mt19937 rng{0xc0'ec'a7'1a};
	for (size_t trial{0}; trial < 30; ++trial) {
		CAPTURE(trial);
		const NftIntv lhs{testing::random_aut(rng)};
		const NftIntv rhs{testing::random_aut(rng)};
		if (lhs.levels.num_of_levels != rhs.levels.num_of_levels) { continue; }
		for (const Symbol epsilon : {EPSILON, Symbol{0}}) {
			for (const bool use_epsilon : {false, true}) {
				CAPTURE(epsilon, use_epsilon);
				StateRenaming expected_lhs_map{};
				StateRenaming expected_rhs_map{};
				const Nft expected_eps{nft::algorithms::concatenate_eps(
					lhs.to_nft(), rhs.to_nft(), epsilon, use_epsilon, &expected_lhs_map, &expected_rhs_map
				)};
				StateRenaming lhs_map{};
				StateRenaming rhs_map{};
				CHECK(
					testing::same_structure(
						algorithms::concatenate_eps(lhs, rhs, epsilon, use_epsilon, &lhs_map, &rhs_map), expected_eps
					)
				);
				CHECK(lhs_map == expected_lhs_map);
				CHECK(rhs_map == expected_rhs_map);

				NftIntv moved_lhs{lhs};
				Nft moved_expected{lhs.to_nft()};
				const Nft expected_moved{nft::concatenate(std::move(moved_expected), rhs.to_nft(), use_epsilon)};
				const NftIntv result{concatenate(std::move(moved_lhs), rhs, use_epsilon)};
				CHECK(moved_lhs.num_of_states() == 0);
				CHECK(testing::same_structure(result, expected_moved));

				NftIntv both_lhs{lhs};
				NftIntv both_rhs{rhs};
				const NftIntv both_result{concatenate(std::move(both_lhs), std::move(both_rhs), use_epsilon)};
				CHECK(both_lhs.num_of_states() == 0);
				CHECK(both_rhs.num_of_states() == 0);
				CHECK(testing::same_structure(both_result, expected_moved));
			}
		}
		NftIntv alias{lhs};
		const NftIntv alias_result{concatenate(std::move(alias), alias, true)};
		CHECK(testing::same_structure(alias_result, nft::concatenate(lhs.to_nft(), lhs.to_nft(), true)));
		for (const unsigned power : {0U, 1U, 2U, 3U}) {
			CAPTURE(power);
			CHECK(
				testing::same_structure(
					concatenate_nth_power(lhs, power), nft::concatenate_nth_power(lhs.to_nft(), power)
				)
			);
		}
	}
}

namespace {

/// A random two-level NFT whose jumps are identities from level 0 to level 0, with EPSILON, and with DONT_CARE when
///  @p dont_care is set.
NftIntv random_identity_jump_nft(std::mt19937& rng, const size_t per_level, const bool dont_care = false) {
	NftIntv aut{NftIntv::with_levels(2)};
	for (size_t index{0}; index < 2 * per_level; ++index) { aut.add_state_with_level(index < per_level ? 0 : 1); }
	const auto state_on = [&](const size_t level) { return static_cast<State>(level * per_level + rng() % per_level); };
	aut.initial.insert(0);
	aut.final.insert(state_on(0));
	if (rng() % 2 == 0) { aut.final.insert(state_on(0)); }
	const auto label = [&] {
		if (rng() % 6 == 0) { return Interval{EPSILON}; }
		Interval result{test::random_interval(rng)};
		while (!dont_care && result.lo == DONT_CARE) { result = test::random_interval(rng); }
		return result;
	};
	for (State source{0}; source < 2 * per_level; ++source) {
		for (size_t edge{0}, edges{1 + rng() % 3}; edge < edges; ++edge) {
			// A third of the level-0 transitions are jumps.
			const bool to_level_1{source < per_level && rng() % 3 != 0};
			aut.add_transition(source, label(), state_on(to_level_1 ? 1 : 0));
		}
	}
	return aut;
}

/// A random one-level NFT over the labels of @c random_identity_jump_nft() without DONT_CARE.
NftIntv random_one_level_nft(std::mt19937& rng, const size_t num_of_states) {
	NftIntv aut{NftIntv::with_levels(Levels{1, num_of_states, 0}, num_of_states, {0})};
	aut.final.insert(static_cast<State>(rng() % num_of_states));
	for (State source{0}; source < num_of_states; ++source) {
		for (size_t edge{0}, edges{rng() % 3}; edge < edges; ++edge) {
			Interval label{rng() % 6 == 0 ? Interval{EPSILON} : test::random_interval(rng)};
			while (label.lo == DONT_CARE) { label = test::random_interval(rng); }
			aut.add_transition(source, label, static_cast<State>(rng() % num_of_states));
		}
	}
	return aut;
}

bool has_symbol_jump(const NftIntv& aut) {
	if (aut.levels.num_of_levels != 2) { return false; }
	for (State source{0}; source < aut.num_of_states(); ++source) {
		if (aut.levels[source] != 0) { continue; }
		for (const auto& entry : aut.delta[source]) {
			for (const State target : entry.targets) {
				if (aut.levels[target] == 0 && !entry.interval().is_epsilon()) { return true; }
			}
		}
	}
	return false;
}

/// The identity over [0, @p max] as one jump.
NftIntv wide_identity(const Symbol max) {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0}}, 1, {0}, {0})};
	aut.add_transition(0, Interval{0, max}, 0);
	return aut;
}

/// Replaces every 'a' by "bc" and copies every other symbol of [0, @p max], as a string replace builds it.
NftIntv replace_a_by_bc(const Symbol max) {
	NftIntv aut{NftIntv::with_levels(Levels{2, {0, 1, 0, 1}}, 4, {0}, {0})};
	aut.add_transition(0, Interval{0, 'a' - 1}, 0);
	aut.add_transition(0, Interval{'a' + 1, max}, 0);
	aut.add_transition(0, 'a', 1);
	aut.add_transition(1, 'b', 2);
	aut.add_transition(2, EPSILON, 3);
	aut.add_transition(3, 'c', 0);
	return aut;
}

/// @c random_identity_jump_nft() with at least one jump over ordinary symbols.
NftIntv random_jumping_nft(std::mt19937& rng, const size_t per_level, const bool dont_care = false) {
	NftIntv aut{random_identity_jump_nft(rng, per_level, dont_care)};
	while (!has_symbol_jump(aut)) { aut = random_identity_jump_nft(rng, per_level, dont_care); }
	return aut;
}

} // namespace

// The references below compose the operands with their jumps unwound into chains repeating the symbol, which is what
//  RepeatSymbol means. The general composition of mata::nft on the jumped operands agrees for two-level operands,
//  whose jumps it spells out level by level, but not with a one-level operand, against which it keeps the jumps and
//  drops their pending symbol: compose_general(nfa, copy, {0}, {1}, false) of the NFA of the empty word and
//  `0 -[a]-> 1, 0 -[EPSILON]-> 0` (both jumps, 0 initial and final) accepts `(a, EPSILON)`, which no run of the
//  unwound copy reads.
TEST_CASE("mata::nftintv::compose keeps the copy of a jump against a one-level operand") {
	NftIntv identity{NftIntv::with_levels(Levels{2, {0}}, 1, {0}, {0})};
	identity.add_transition(0, 'a', 0);
	identity.add_transition(0, 'b', 0);
	NftIntv word{NftIntv::with_levels(Levels{1, {0, 0, 0}}, 3, {0}, {2})};
	word.add_transition(0, 'a', 1);
	word.add_transition(1, 'b', 2);
	const NftIntv kept{compose(word, identity, 0, 0, false, JumpMode::RepeatSymbol)};
	CHECK(kept.is_in_lang_by_levels({Word{'a', 'b'}, Word{'a', 'b'}}));
	CHECK_FALSE(kept.is_in_lang_by_levels({Word{'a', 'b'}, Word{'a', 'a'}}));
	const NftIntv image{compose(word, identity, 0, 0, true, JumpMode::RepeatSymbol)};
	CHECK(image.is_in_lang_by_levels({Word{'a', 'b'}}));
	for (const Word& other : {Word{'a', 'a'}, Word{'b', 'a'}, Word{'b', 'b'}}) {
		CHECK_FALSE(image.is_in_lang_by_levels({other}));
		CHECK_FALSE(identity.apply(Word{'a', 'b'}).is_in_lang_by_levels({other}));
	}
}

TEST_CASE("mata::nftintv::algorithms::compose_identity_jumps matches the composition of unwound operands") {
	size_t num_of_native{0};
	for (uint32_t seed{0}; seed < 200; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const size_t per_level{1 + seed % 4};
		NftIntv lhs{random_identity_jump_nft(rng, per_level)};
		NftIntv rhs{random_identity_jump_nft(rng, per_level)};
		if (seed % 5 == 0) { lhs = random_one_level_nft(rng, per_level + 1); }
		if (seed % 5 == 1) { rhs = random_one_level_nft(rng, per_level + 1); }
		const Nft lhs_nft{lhs.to_nft()};
		const Nft rhs_nft{rhs.to_nft()};
		const Nft lhs_unwound{lhs_nft.unwind_jumps()};
		const Nft rhs_unwound{rhs_nft.unwind_jumps()};
		const bool symbol_jump{has_symbol_jump(lhs) || has_symbol_jump(rhs)};
		const bool both_two_levels{lhs.levels.num_of_levels == 2 && rhs.levels.num_of_levels == 2};
		for (Level lhs_sync{0}; lhs_sync < lhs.levels.num_of_levels; ++lhs_sync) {
			for (Level rhs_sync{0}; rhs_sync < rhs.levels.num_of_levels; ++rhs_sync) {
				for (const bool project_out : {false, true}) {
					CAPTURE(lhs_sync, rhs_sync, project_out);
					const bool expect_native{
						symbol_jump && !(lhs_sync == 1 && rhs_sync == 1) &&
						!(lhs_sync == 0 && rhs_sync == 0 && !project_out && both_two_levels && has_symbol_jump(rhs))
					};
					const std::optional<NftIntv> actual{
						algorithms::compose_identity_jumps(lhs, rhs, lhs_sync, rhs_sync, project_out)
					};
					REQUIRE(actual.has_value() == expect_native);
					if (!actual) { continue; }
					++num_of_native;
					const Nft expected{nft::algorithms::compose_general(
						lhs_unwound, rhs_unwound, {lhs_sync}, {rhs_sync}, project_out, JumpMode::RepeatSymbol
					)};
					CHECK(nft::are_equivalent(actual->to_nft(), expected, JumpMode::RepeatSymbol));
					if (both_two_levels) {
						CHECK(
							nft::are_equivalent(
								actual->to_nft(),
								nft::algorithms::compose_general(
									lhs_nft, rhs_nft, {lhs_sync}, {rhs_sync}, project_out, JumpMode::RepeatSymbol
								),
								JumpMode::RepeatSymbol
							)
						);
					}
					const std::optional<NftIntv> full{algorithms::compose_identity_jumps(
						lhs, rhs, lhs_sync, rhs_sync, project_out, CompositionNormalization::Full
					)};
					REQUIRE(full.has_value());
					CHECK(nft::are_equivalent(full->to_nft(), expected, JumpMode::RepeatSymbol));
				}
			}
		}
	}
	CHECK(num_of_native > 400);
}

TEST_CASE("mata::nftintv::compose of identity jumps with full normalization has only useful states") {
	// State 0 reads all that state 1 reads.
	NftIntv lhs{NftIntv::with_levels(2, 2, {0}, {0, 1})};
	lhs.add_transition(0, Interval{'a', 'b'}, 0);
	lhs.add_transition(0, 'a', 1);
	lhs.add_transition(1, 'a', 1);
	NftIntv rhs{NftIntv::with_levels(2, 1, {0}, {0})};
	rhs.add_transition(0, Interval{'a', 'c'}, 0);
	const auto is_trimmed = [](const NftIntv& aut) {
		return NftIntv{aut}.trim().num_of_states() == aut.num_of_states();
	};

	const std::optional<NftIntv> full{
		algorithms::compose_identity_jumps(lhs, rhs, 1, 0, true, CompositionNormalization::Full)
	};
	REQUIRE(full.has_value());
	CHECK(is_trimmed(*full));
	CHECK(are_equivalent(*full, lhs));

	const NftIntv composed{
		compose(lhs, rhs, 1, 0, true, JumpMode::RepeatSymbol, CompositionMode::Auto, CompositionNormalization::Full)
	};
	CHECK(is_trimmed(composed));
	CHECK(are_equivalent(composed, lhs));
}

TEST_CASE("mata::nftintv::compose of identity jumps matches widening in every mode") {
	using test::check_equivalent;
	for (uint32_t seed{0}; seed < 120; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const bool dont_care{seed % 3 == 0};
		const NftIntv lhs{random_jumping_nft(rng, 1 + seed % 3, dont_care)};
		const NftIntv rhs{random_identity_jump_nft(rng, 1 + seed % 3, dont_care)};
		const Nft lhs_nft{lhs.to_nft()};
		const Nft rhs_nft{rhs.to_nft()};
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::NoJump}) {
			for (const auto& [lhs_sync, rhs_sync] : std::array<std::pair<Level, Level>, 3>{{{1, 0}, {0, 0}, {0, 1}}}) {
				for (const bool project_out : {false, true}) {
					CAPTURE(jump_mode, lhs_sync, rhs_sync, project_out);
					check_equivalent(
						[&] { return compose(lhs, rhs, lhs_sync, rhs_sync, project_out, jump_mode); },
						[&] {
							return NftIntv::from_nft(
								nft::compose(
									lhs_nft, rhs_nft, OrdVector<Level>{lhs_sync}, OrdVector<Level>{rhs_sync},
									project_out, jump_mode
								)
							);
						}
					);
				}
			}
		}
	}
}

TEST_CASE("mata::nftintv::compose of a wide identity jump does not enumerate it") {
	for (const bool identity_first : {true, false}) {
		for (const bool project_out : {false, true}) {
			CAPTURE(identity_first, project_out);
			const auto composed = [&](const Symbol max) {
				const NftIntv identity{wide_identity(max)};
				const NftIntv replace{replace_a_by_bc(max)};
				return identity_first ? compose(identity, replace, 1, 0, project_out, JumpMode::RepeatSymbol)
									  : compose(replace, identity, 1, 0, project_out, JumpMode::RepeatSymbol);
			};
			const NftIntv narrow{composed(0xFF)};
			const NftIntv wide{composed(0x2'FF'FF)};
			CHECK(wide.num_of_states() == narrow.num_of_states());
			CHECK(wide.delta.num_of_transitions() == narrow.delta.num_of_transitions());
			CHECK(wide.delta.num_of_transitions() < 20);
			const Nft expected{nft::compose(
				wide_identity(0xFF).to_nft(), replace_a_by_bc(0xFF).to_nft(), 1, 0, project_out, JumpMode::RepeatSymbol
			)};
			const Nft expected_reversed{nft::compose(
				replace_a_by_bc(0xFF).to_nft(), wide_identity(0xFF).to_nft(), 1, 0, project_out, JumpMode::RepeatSymbol
			)};
			CHECK(
				nft::are_equivalent(
					narrow.to_nft(), identity_first ? expected : expected_reversed, JumpMode::RepeatSymbol
				)
			);
			// Reduction and EPSILON removal keep the jumps whole too.
			const NftIntv reduced{reduce(wide)};
			CHECK(reduced.delta.num_of_transitions() <= wide.delta.num_of_transitions());
			CHECK(reduced.delta.num_of_transitions() == reduce(narrow).delta.num_of_transitions());
			const NftIntv without_epsilon{remove_epsilon(wide)};
			CHECK(without_epsilon.delta.num_of_transitions() == remove_epsilon(narrow).delta.num_of_transitions());
		}
	}
	CHECK(project_out(wide_identity(0x2'FF'FF), 1).delta.num_of_transitions() == 1);
	CHECK(project_to(wide_identity(0x2'FF'FF), 1).delta.num_of_transitions() == 1);
}

TEST_CASE("mata::nftintv reduce, remove_epsilon and projection of identity jumps match widening") {
	using test::check_equivalent;
	using test::check_identical;
	for (uint32_t seed{0}; seed < 150; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const NftIntv aut{random_identity_jump_nft(rng, 1 + seed % 5, seed % 4 == 0)};
		const Nft aut_nft{aut.to_nft()};
		StateRenaming actual_renaming{};
		StateRenaming expected_renaming{};
		check_identical(
			[&] { return reduce(aut, &actual_renaming); },
			[&] { return NftIntv::from_nft(nft::reduce(aut_nft, &expected_renaming)); }
		);
		CHECK(actual_renaming == expected_renaming);
		for (const Symbol epsilon : {EPSILON, Symbol{20}}) {
			check_identical(
				[&] { return remove_epsilon(aut, epsilon); },
				[&] { return NftIntv::from_nft(nft::remove_epsilon(aut_nft, epsilon)); }
			);
		}
		for (const Level level : {Level{0}, Level{1}}) {
			check_equivalent(
				[&] { return project_out(aut, level); },
				[&] { return NftIntv::from_nft(nft::project_out(aut_nft, level)); }
			);
			check_equivalent(
				[&] { return project_to(aut, level); },
				[&] { return NftIntv::from_nft(nft::project_to(aut_nft, level)); }
			);
		}
	}
}

// As in the composition test, the reference applies to the unwound NFT: nft::Nft::apply() composes generally.
TEST_CASE("mata::nftintv::NftIntv::apply on identity jumps matches application to the unwound NFT") {
	size_t num_of_checks{0};
	for (uint32_t seed{0}; seed < 150; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const NftIntv aut{random_jumping_nft(rng, 1 + seed % 4)};
		const Nft unwound{aut.to_nft().unwind_jumps()};
		const NftIntv input_nft{random_one_level_nft(rng, 1 + seed % 3)};
		mata::nfaintv::NfaIntv input{input_nft.num_of_states()};
		input.initial = input_nft.initial;
		input.final = input_nft.final;
		input.delta = input_nft.delta;
		Word word{};
		for (size_t index{0}, length{rng() % 4}; index < length; ++index) {
			word.push_back(rng() % 5 == 0 ? EPSILON : static_cast<Symbol>(rng() % (test::MAX_RANDOM_SYMBOL + 1)));
		}
		const Nft input_reference{input.to_nfa()};
		const Nft word_reference{mata::nfa::builder::create_single_word_nfa(word)};
		for (const Level level : {Level{0}, Level{1}}) {
			for (const bool project_out : {false, true}) {
				CAPTURE(level, project_out);
				CHECK(
					nft::are_equivalent(
						aut.apply(input, level, project_out).to_nft(),
						nft::algorithms::compose_general(input_reference, unwound, {0}, {level}, project_out),
						JumpMode::RepeatSymbol
					)
				);
				CHECK(
					nft::are_equivalent(
						aut.apply(word, level, project_out).to_nft(),
						nft::algorithms::compose_general(word_reference, unwound, {0}, {level}, project_out),
						JumpMode::RepeatSymbol
					)
				);
				num_of_checks += 2;
			}
		}
	}
	CHECK(num_of_checks == 1'200);
	const NftIntv image{wide_identity(0x2'FF'FF).apply(Word{'a', 0x2'00'00})};
	CHECK(image.is_in_lang_by_levels({Word{'a', 0x2'00'00}}));
	CHECK(image.delta.num_of_transitions() == 2);
}
