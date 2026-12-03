/** @file
 * @brief Tests of @c mata::nftintv::NftIntv members against their concrete NFT semantics.
 */

#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/nftintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <set>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using mata::EnumAlphabet;
using mata::ParameterMap;
using mata::nft::Nft;
namespace nfaintv = mata::nfaintv;

namespace {

NftIntv interval_jump(const Interval label = {'a', 'c'}) {
	NftIntv aut{NftIntv::with_levels(2, 2)};
	aut.initial.insert(0);
	aut.final.insert(1);
	aut.add_transition(0, label, 1);
	return aut;
}

NftIntv
	interval_pair(const Interval first = {'a', 'c'}, const Interval second = {'x', 'z'}, const bool make_final = true) {
	NftIntv aut{NftIntv::with_levels(Levels{2, std::vector<Level>{0, 1, 0}}, 3)};
	aut.initial.insert(0);
	if (make_final) { aut.final.insert(2); }
	aut.add_transition(0, first, 1);
	aut.add_transition(1, second, 2);
	return aut;
}

NftIntv concrete_pair(const Symbol first = 'a', const Symbol second = 'b') {
	return interval_pair(Interval{first}, Interval{second});
}

} // namespace

TEST_CASE("mata::nftintv::NftIntv interval jumps keep copies correlated") {
	NftIntv aut{interval_jump()};
	for (Symbol symbol{'a'}; symbol <= 'c'; ++symbol) {
		CHECK(aut.is_in_lang_by_levels({Word{symbol}, Word{symbol}}));
		CHECK(aut.is_in_lang(Word{symbol, symbol}));
	}
	CHECK_FALSE(aut.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK_FALSE(aut.is_in_lang(Word{'a', 'b'}));
	CHECK(aut.read_word_by_levels({Word{'b'}, Word{'b'}}) == StateSet{1});
	CHECK(aut.read_word(Word{'b', 'b'}) == StateSet{1});
	CHECK(aut.is_in_lang_prefix_by_levels({Word{'b'}, Word{'b'}}));
	CHECK(aut.is_in_lang_prefix(Word{'b', 'b'}));

	NftIntv explicit_pairs{interval_pair(Interval{'a', 'c'}, Interval{'a', 'c'})};
	CHECK(explicit_pairs.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK(explicit_pairs.is_in_lang_by_levels({Word{'c'}, Word{'a'}}));
}

TEST_CASE("mata::nftintv::NftIntv DONT_CARE and EPSILON retain NFT meaning") {
	NftIntv wild{interval_jump(Interval{DONT_CARE})};
	CHECK(wild.is_in_lang_by_levels({Word{'a'}, Word{'z'}}));
	CHECK(wild.is_in_lang_by_levels({Word{'z'}, Word{'a'}}));
	CHECK_FALSE(wild.is_in_lang_by_levels({Word{'a'}, Word{}}));

	NftIntv padded{concrete_pair('a', EPSILON)};
	CHECK(padded.is_in_lang_by_levels({Word{'a'}, Word{}}));
	CHECK(padded.read_word_by_levels({Word{'a'}, Word{}}) == StateSet{2});

	NftIntv epsilon_jump{interval_jump(Interval{EPSILON})};
	CHECK(epsilon_jump.is_in_lang_by_levels({Word{}, Word{}}));
	CHECK(epsilon_jump.mk_epsilon_closure(StateSet{0}) == StateSet{0, 1});
	PostWorkspace workspace;
	CHECK(epsilon_jump.mk_epsilon_closure(StateSet{0}, {EPSILON}, workspace) == StateSet{0, 1});
	CHECK(epsilon_jump.mk_epsilon_closure(StateSet{0}, {}) == StateSet{0});
}

TEST_CASE("mata::nftintv::NftIntv word insertion and transition constructors") {
	NftIntv inserted{NftIntv::with_levels(2, 2)};
	inserted.initial.insert(0);
	inserted.final.insert(1);
	CHECK(inserted.add_transition_by_levels(0, std::vector<Symbol>{'a', 'b'}, 1) == 1);
	CHECK(inserted.delta.num_of_transitions() == 2);
	CHECK(inserted.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	NftIntv by_intervals{NftIntv::with_levels(2, 2)};
	by_intervals.initial.insert(0);
	by_intervals.final.insert(1);
	const std::vector<Interval> labels{{'a', 'c'}, {'x', 'z'}};
	by_intervals.add_transition(0, labels, 1);
	CHECK(by_intervals.is_in_lang_by_levels({Word{'a'}, Word{'z'}}));
	CHECK_FALSE(by_intervals.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));

	NftIntv inserted_target{NftIntv::with_levels(2, 1)};
	inserted_target.initial.insert(0);
	const State target{inserted_target.insert_word(0, Word{'a', 'b'})};
	inserted_target.final.insert(target);
	CHECK(inserted_target.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	NftIntv by_levels{NftIntv::with_levels(2, 2)};
	by_levels.initial.insert(0);
	by_levels.final.insert(1);
	by_levels.insert_word_by_levels(0, {Word{'a', 'b'}, Word{'x'}}, 1);
	CHECK(by_levels.is_in_lang_by_levels({Word{'a', 'b'}, Word{'x'}}));
}

TEST_CASE("mata::nftintv::NftIntv length and target constructors preserve jumps") {
	NftIntv repeated{NftIntv::with_levels(2, 1)};
	repeated.initial.insert(0);
	const State repeated_target{repeated.add_transition_with_length(0, Interval{'a', 'c'}, 2)};
	repeated.final.insert(repeated_target);
	CHECK(repeated.contains_jump_transitions());
	CHECK(repeated.is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
	CHECK_FALSE(repeated.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	NftIntv explicit_path{NftIntv::with_levels(2, 1)};
	explicit_path.initial.insert(0);
	const State explicit_target{explicit_path.add_transition_with_length(0, Interval{'a', 'c'}, 2, JumpMode::NoJump)};
	explicit_path.final.insert(explicit_target);
	CHECK_FALSE(explicit_path.contains_jump_transitions());
	CHECK(explicit_path.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	NftIntv targets{NftIntv::with_levels(2, 3)};
	targets.initial.insert(0);
	targets.final.insert(1);
	targets.final.insert(2);
	targets.add_transition_with_same_level_targets(0, Interval{'a', 'c'}, StateSet{1, 2});
	CHECK(targets.post(0, 'b') == Targets{1, 2});
	targets.add_transition_with_target(0, 'x', 1);
	CHECK(targets.is_in_lang_by_levels({Word{'x'}, Word{'x'}}));
}

TEST_CASE("mata::nftintv::NftIntv interval identity is not an independent product") {
	NftIntv identity{NftIntv::with_levels(3, 1)};
	identity.initial.insert(0);
	identity.final.insert(0);
	const std::vector<Interval> intervals{{'a', 'c'}};
	identity.insert_identity(0, intervals);
	CHECK(identity.is_in_lang_by_levels({Word{'b'}, Word{'b'}, Word{'b'}}));
	CHECK_FALSE(identity.is_in_lang_by_levels({Word{'a'}, Word{'b'}, Word{'c'}}));

	NftIntv explicit_identity{NftIntv::with_levels(2, 1)};
	explicit_identity.initial.insert(0);
	explicit_identity.final.insert(0);
	explicit_identity.insert_identity(0, Interval{'a', 'c'}, JumpMode::NoJump);
	CHECK(explicit_identity.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
}

TEST_CASE("mata::nftintv::NftIntv post variants pass state results through") {
	NftIntv aut{concrete_pair('a', 'b')};
	CHECK(aut.post(0, 'a') == Targets{1});
	CHECK(aut.post(StateSet{0}, 'a') == StateSet{1});
	PostWorkspace workspace;
	CHECK(aut.post(StateSet{0}, 'a', EpsilonClosureOpt::None, workspace) == StateSet{1});
	CHECK(aut.post(0, 'a', EpsilonClosureOpt::None) == StateSet{1});
	CHECK(aut.post(0, 'a', EpsilonClosureOpt::None, workspace) == StateSet{1});

	CHECK(aut.post(StateSet{0}, 'b', 1) == StateSet{2});
	CHECK(aut.post(0, 'b', 1) == StateSet{2});
	const std::vector<Word> words{Word{'a'}, Word{'b'}};
	StateSet visited;
	CHECK(aut.post(StateSet{0}, words, &visited) == StateSet{2});
	CHECK(visited.contains(0));
	CHECK(aut.post(0, words) == StateSet{2});
	CHECK(aut.post(StateSet{0}, words, BoolVector{true, true}) == StateSet{2});
	bool callback_called{false};
	CHECK(
		aut.post(
			StateSet{0}, words, BoolVector{true, true}, nullptr, true, JumpMode::RepeatSymbol,
			[&](State, const std::vector<size_t>&) {
				callback_called = true;
				return false;
			}
		) == StateSet{2}
	);
	CHECK(callback_called);
	const std::vector<Level> levels_used{0, 1};
	CHECK(aut.post(StateSet{0}, words, levels_used) == StateSet{2});
	CHECK(aut.post(0, words, levels_used) == StateSet{2});

	NftIntv jump{interval_jump()};
	CHECK(jump.post(StateSet{0}, 'b', 1) == StateSet{1});
	CHECK(jump.post(StateSet{0}, std::vector<Word>{Word{'b'}, Word{'b'}}) == StateSet{1});
}

TEST_CASE("mata::nftintv::NftIntv path witnesses choose interval representatives") {
	NftIntv aut{interval_jump(Interval{'b', 'd'})};
	Run witness;
	REQUIRE_FALSE(aut.is_lang_empty(&witness));
	CHECK(witness.path == std::vector<State>{0, 1});
	CHECK(witness.word == Word{'b', 'b'});
	auto [path_word, found]{aut.get_word_for_path(Run{.word = {}, .path = {0, 1}})};
	CHECK(found);
	CHECK(path_word.word == Word{'b', 'b'});

	NftIntv pair{interval_pair(Interval{'a', 'c'}, Interval{'x', 'z'})};
	auto [pair_word, pair_found]{pair.get_word_for_path(Run{.word = {}, .path = {0, 1, 2}})};
	CHECK(pair_found);
	// The lowest symbol of each interval, laid out exactly as Nft::get_word_for_path() lays out a concrete path.
	CHECK(
		pair_word.word ==
		concrete_pair('a', 'x').to_nft().get_word_for_path(Run{.word = {}, .path = {0, 1, 2}}).first.word
	);
	CHECK_FALSE(pair.get_word_for_path(Run{.word = {}, .path = {0, 2}}).second);

	CHECK(pair.mk_level_word_from_word(Word{'a', 'x', 'b', 'y'}) == std::vector<Word>{Word{'a', 'b'}, Word{'x', 'y'}});
	CHECK(pair.mk_word_from_level_word({Word{'a', 'b'}, Word{'x', 'y'}}) == Word{'a', 'b', 'x', 'y'});
}

TEST_CASE("mata::nftintv::NftIntv determinism and completeness use widened semantics") {
	NftIntv deterministic{NftIntv::with_levels(2, 1)};
	deterministic.initial.insert(0);
	deterministic.final.insert(0);
	deterministic.add_transition(0, Interval{'a', 'c'}, 0);
	CHECK(deterministic.is_deterministic());
	CHECK(deterministic.is_complete(std::vector<Interval>{{'a', 'c'}}));
	CHECK_FALSE(deterministic.is_complete(std::vector<Interval>{{'a', 'd'}}));

	NftIntv complete{deterministic};
	Nft expected_complete{deterministic.to_nft()};
	const mata::utils::OrdVector<Symbol> concrete_alphabet{'a', 'b', 'c', 'd'};
	CHECK(
		complete.make_complete(std::vector<Interval>{{'a', 'd'}}) == expected_complete.make_complete(concrete_alphabet)
	);
	CHECK(complete.is_complete(std::vector<Interval>{{'a', 'd'}}));
	// Like Nft, a call without explicit sinks adds a sink per level even when nothing is missing.
	CHECK(
		complete.make_complete(std::vector<Interval>{{'a', 'd'}}) == expected_complete.make_complete(concrete_alphabet)
	);
	CHECK(complete.to_nft().is_identical(expected_complete));

	NftIntv nondeterministic{NftIntv::with_levels(2, 3)};
	nondeterministic.initial.insert(0);
	nondeterministic.add_transition(0, Interval{'a', 'c'}, 1);
	nondeterministic.add_transition(0, Interval{'b', 'd'}, 2);
	CHECK_FALSE(nondeterministic.is_deterministic());

	const std::vector<std::vector<Interval>> used{complete.get_used_intervals()};
	REQUIRE(used.size() == 2);
	CHECK(used[0] == std::vector<Interval>{{'a', 'd'}});
	CHECK(complete.get_used_intervals(0) == used[0]);
	NftIntv pair{interval_pair(Interval{'a', 'c'}, Interval{'b', 'd'})};
	const auto pair_used{pair.get_used_intervals()};
	CHECK(pair_used[0] == std::vector<Interval>{{'a', 'c'}});
	CHECK(pair_used[1] == std::vector<Interval>{{'b', 'd'}});
}

TEST_CASE("mata::nftintv::NftIntv unification keeps levels and languages") {
	NftIntv aut{NftIntv::with_levels(2, 4)};
	aut.initial.insert(0);
	aut.initial.insert(1);
	aut.final.insert(2);
	aut.final.insert(3);
	aut.add_transition(0, Interval{'a', 'b'}, 2);
	aut.add_transition(1, Interval{'c', 'd'}, 3);
	aut.unify_initial();
	REQUIRE(aut.initial.size() == 1);
	CHECK(aut.levels[*aut.initial.begin()] == 0);
	CHECK(aut.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
	CHECK(aut.is_in_lang_by_levels({Word{'d'}, Word{'d'}}));
	aut.unify_final();
	REQUIRE(aut.final.size() == 1);
	CHECK(aut.levels[*aut.final.begin()] == 0);

	NftIntv rvalue{NftIntv::with_levels(2, 2)};
	rvalue.initial.insert(0);
	rvalue.initial.insert(1);
	rvalue = std::move(rvalue).unify_initial(true);
	REQUIRE(rvalue.initial.size() == 1);
	rvalue = std::move(rvalue).unify_final(true);
	REQUIRE(rvalue.final.size() == 1);
}

TEST_CASE("mata::nftintv::NftIntv epsilon removal concatenation and union mirror Nft") {
	NftIntv with_epsilon{interval_pair(Interval{EPSILON}, Interval{'a'})};
	Nft expected{with_epsilon.to_nft()};
	expected.remove_epsilon();
	with_epsilon.remove_epsilon();
	CHECK(with_epsilon.to_nft().is_identical(expected));

	NftIntv lhs{concrete_pair('a', 'b')};
	NftIntv rhs{concrete_pair('c', 'd')};
	Nft expanded_lhs{lhs.to_nft()};
	expanded_lhs.concatenate(rhs.to_nft());
	lhs.concatenate(rhs);
	CHECK(lhs.to_nft().is_identical(expanded_lhs));
	CHECK(lhs.is_in_lang_by_levels({Word{'a', 'c'}, Word{'b', 'd'}}));

	NftIntv consumed_lhs{concrete_pair('a', 'b')};
	NftIntv consumed_rhs{concrete_pair('c', 'd')};
	consumed_lhs = std::move(consumed_lhs).concatenate(std::move(consumed_rhs));
	CHECK(consumed_lhs.is_in_lang_by_levels({Word{'a', 'c'}, Word{'b', 'd'}}));
	CHECK(consumed_rhs.num_of_states() == 0);
	CHECK(consumed_rhs.levels.num_of_levels == 2);

	NftIntv united{concrete_pair('a', 'b')};
	NftIntv other{concrete_pair('c', 'd')};
	united.unite_nondet_with(other);
	CHECK(united.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	CHECK(united.is_in_lang_by_levels({Word{'c'}, Word{'d'}}));
	CHECK_FALSE(united.is_in_lang_by_levels({Word{'a'}, Word{'d'}}));
	NftIntv moved_other{concrete_pair('c', 'd')};
	NftIntv moved_union{concrete_pair('a', 'b')};
	moved_union = std::move(moved_union).unite_nondet_with(std::move(moved_other));
	CHECK(moved_union.is_in_lang_by_levels({Word{'c'}, Word{'d'}}));
	CHECK(moved_other.num_of_states() == 0);
}

TEST_CASE("mata::nftintv::NftIntv one-letter automaton keeps selected intervals and levels") {
	NftIntv aut{interval_pair(Interval{'a', 'c'}, Interval{'b', 'd'})};
	NftIntv abstract{aut.get_one_letter_aut({1}, Interval{'x', 'z'})};
	CHECK(abstract.levels == aut.levels);
	REQUIRE(abstract.delta[0].size() == 1);
	CHECK(abstract.delta[0].entries()[0].interval() == Interval{'x', 'z'});
	REQUIRE(abstract.delta[1].size() == 1);
	CHECK(abstract.delta[1].entries()[0].interval() == Interval{'b', 'd'});
	CHECK(abstract.is_in_lang_by_levels({Word{'y'}, Word{'c'}}));
	NftIntv output;
	aut.get_one_letter_aut(output);
	CHECK(output.delta[0].entries()[0].interval() == Interval{'x'});
	CHECK(output.delta[1].entries()[0].interval() == Interval{'x'});
}

TEST_CASE("mata::nftintv::NftIntv unwinding expands intervals without losing correlation") {
	NftIntv aut{interval_jump(Interval{'a', 'b'})};
	NftIntv unwound{aut.unwind_jumps()};
	CHECK_FALSE(unwound.contains_jump_transitions());
	CHECK(unwound.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
	CHECK(unwound.is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
	CHECK_FALSE(unwound.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
	NftIntv output;
	aut.unwind_jumps(output);
	CHECK(output.is_identical(unwound));
	aut.unwind_jumps_inplace();
	CHECK(aut.is_identical(unwound));
}

TEST_CASE("mata::nftintv::NftIntv native DOT prints intervals and levels") {
	NftIntv aut{interval_pair(Interval{'a', 'c'}, Interval{'b', 'd'})};
	const std::string dot{aut.print_to_dot(true)};
	CHECK(dot.find("[a-c]") != std::string::npos);
	CHECK(dot.find("[b-d]") != std::string::npos);
	CHECK(dot.find("0:0") != std::string::npos);
	CHECK(dot.find("1:1") != std::string::npos);
	CHECK(dot.find("2:0") != std::string::npos);
	CHECK(interval_jump(Interval{DONT_CARE}).print_to_dot().find("<dntcr>") != std::string::npos);
}

TEST_CASE("mata::nftintv::NftIntv universality matches its widened NFT") {
	NftIntv aut{NftIntv::with_levels(1, 1)};
	aut.initial.insert(0);
	aut.final.insert(0);
	aut.add_transition(0, Interval{'a', 'b'}, 0);
	const std::vector<Interval> alphabet{{'a', 'c'}};
	const EnumAlphabet concrete{EnumAlphabet{'a', 'b', 'c'}};
	Run expected_cex;
	const bool expected{aut.to_nft().is_universal(concrete, &expected_cex)};
	Run actual_cex;
	CHECK(aut.is_universal(alphabet, &actual_cex) == expected);
	CHECK(actual_cex.word == expected_cex.word);
	CHECK(aut.is_universal(alphabet, ParameterMap{{"algorithm", "antichains"}}) == expected);
}

TEST_CASE("mata::nftintv::NftIntv word enumeration returns elementary intervals") {
	NftIntv jump{interval_jump(Interval{'a', 'c'})};
	const std::set<std::vector<Interval>> expected{{std::vector<Interval>{{'a', 'c'}, {'a', 'c'}}}};
	CHECK(jump.get_words(1) == expected);
#if MATA_HAS_GENERATOR_SUPPORT
	std::set<std::vector<Interval>> lazy;
	for (const auto& word : jump.get_words_lazy(1)) { lazy.insert(word); }
	CHECK(lazy == expected);
#endif

	NftIntv pair{interval_pair(Interval{'a', 'c'}, Interval{'x', 'z'})};
	CHECK(pair.get_words(2) == std::set<std::vector<Interval>>{std::vector<Interval>{{'a', 'c'}, {'x', 'z'}}});
	CHECK(
		interval_jump(Interval{DONT_CARE}).get_words(1) ==
		std::set<std::vector<Interval>>{std::vector<Interval>{Interval{DONT_CARE}, Interval{DONT_CARE}}}
	);
	CHECK(
		interval_jump(Interval{EPSILON}).get_words(1) ==
		std::set<std::vector<Interval>>{std::vector<Interval>{Interval{EPSILON}, Interval{EPSILON}}}
	);
}

TEST_CASE("mata::nftintv::NftIntv apply and semantic NFA flattening") {
	NftIntv aut{interval_pair(Interval{'a', 'c'}, Interval{'x', 'z'})};
	nfaintv::NfaIntv input{1};
	input.initial.insert(0);
	input.final.insert(0);
	input.add_transition(0, Interval{'a', 'c'}, 0);
	NftIntv full_image{aut.apply(input, 0, false)};
	CHECK(full_image.is_in_lang_by_levels({Word{'b'}, Word{'y'}}));
	NftIntv image{aut.apply(input)};
	CHECK(image.levels.num_of_levels == 1);
	CHECK(image.is_in_lang_by_levels({Word{'y'}}));
	CHECK_FALSE(image.is_in_lang_by_levels({Word{'a'}}));
	NftIntv word_image{aut.apply(Word{'b'})};
	CHECK(word_image.is_in_lang_by_levels({Word{'y'}}));
	CHECK_FALSE(word_image.is_in_lang_by_levels({Word{'z', 'y'}}));

	NftIntv jump{interval_jump(Interval{'a', 'b'})};
	mata::nfa::Nfa flattened{jump.to_nfa_update_copy()};
	CHECK(flattened.is_in_lang(Word{'b', 'b'}));
	CHECK_FALSE(flattened.is_in_lang(Word{'a', 'b'}));
	mata::nfa::Nfa moved{jump.to_nfa_update_move()};
	CHECK(moved.is_in_lang(Word{'a', 'a'}));
	CHECK(jump.num_of_states() == 0);
	CHECK(jump.levels.num_of_levels == 2);
}
