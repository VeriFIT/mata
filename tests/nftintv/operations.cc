/** @file
 * @brief Differential tests of interval NFT free operations against their widened ordinary-NFT counterparts.
 */

#include "mata/nftintv/operations.hh"
#include "mata/alphabet.hh"
#include "mata/nftintv/builder.hh"

#include <catch2/catch_test_macros.hpp>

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
	ProductMap product{};
	ProductMap expected_product{};
	const Nft expected{nft::intersection(copied.to_nft(), pairs.to_nft(), &expected_product)};
	const NftIntv result{intersection(copied, pairs, &product)};
	CHECK(same_structure(result, expected));
	CHECK(product == expected_product);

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

	const NftIntv jump{copy_aut('b', 'b')};
	CHECK(same_structure(
		compose(jump, rhs, lhs_sync, rhs_sync), nft::compose(jump.to_nft(), rhs.to_nft(), lhs_sync, rhs_sync)
	));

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

	std::unordered_map<StateSet, State> subsets{};
	std::unordered_map<StateSet, State> expected_subsets{};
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
	const NftIntv pairs{pair_aut()};
	const BoolVector mask{true, false, true, false};
	const std::vector<std::vector<Interval>> alphabets{{{'a', 'b'}}, {{'x', 'z'}}};
	CHECK(same_structure(
		insert_levels(pairs, mask, alphabets), nft::insert_levels(pairs.to_nft(), mask, {}, JumpMode::RepeatSymbol)
	));
	CHECK(same_structure(insert_levels(pairs, mask), nft::insert_levels(pairs.to_nft(), mask)));

	const std::vector<Interval> alphabet{{'a', 'c'}};
	CHECK(same_structure(insert_level(pairs, 1, alphabet), nft::insert_level(pairs.to_nft(), 1, nullptr)));
	CHECK(same_structure(
		insert_level(pairs, 3, {}, JumpMode::AppendDontCares),
		nft::insert_level(pairs.to_nft(), 3, nullptr, JumpMode::AppendDontCares)
	));

	const NftIntv copied{copy_aut()};
	CHECK(same_structure(insert_level(copied, 1), nft::insert_level(copied.to_nft(), 1)));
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
