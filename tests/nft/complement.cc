// Tests for mata::nft::complement().

#include <algorithm>
#include <unordered_set>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/types.hh"

using namespace mata::nft;
using namespace mata::utils;
using namespace mata;

TEST_CASE("mata::nft::complement()") {
	auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b', 'c'});
	Nft nft{Nft::with_levels(3, 10)};
	Nft nft_complemented{Nft::with_levels(3)};

	const auto CHECK_SHARED = [&] {
		CHECK(intersection(nft, nft_complemented).is_lang_empty());

		std::unordered_set<Transition> visited{};
		std::vector<std::tuple<State, Word>> stack{};
		for (State init_state : nft.initial) { stack.push_back({init_state, {}}); }
		while (!stack.empty()) {
			const auto [source, word] = std::move(stack.back());
			stack.pop_back();
			for (const auto& [symbol, target] : nft.delta[source].moves()) {
				Transition transition{source, symbol, target};
				if (visited.contains(transition)) { continue; }
				visited.insert(transition);
				// A jump repeats its symbol on every level it spans.
				const Level source_level{nft.levels[source]};
				const Level target_level{nft.levels[target]};
				const size_t span{
					target_level == 0 ? nft.levels.num_of_levels - source_level : target_level - source_level
				};
				Word new_word{word};
				new_word.insert(new_word.end(), span, symbol);
				stack.emplace_back(target, new_word);

				if (nft.levels[target] == 0 && nft.final.contains(target)) {
					CHECK(nft.is_in_lang(new_word));
					CHECK(not nft_complemented.is_in_lang(new_word));
				}
			}
		}

		auto words_in_nft = nft.get_words(nft.levels.num_of_levels * 2);
		auto words_in_nft_complemented = nft_complemented.get_words(nft_complemented.levels.num_of_levels * 2);
		for (const auto& word : words_in_nft) { CHECK(not words_in_nft_complemented.contains(word)); }
		for (const auto& word : words_in_nft_complemented) { CHECK(not words_in_nft.contains(word)); }
	};

	SECTION("empty automaton, empty alphabet") {
		alphabet->clear();
		nft_complemented = complement(nft, *alphabet);
		CHECK_SHARED();
	}

	SECTION("make_complete with levels.num_of_levels == 1") {
		nft.levels.num_of_levels = 1;
		nft.initial = {0};
		nft.final = {2};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);

		nft_complemented = complement(nft, *alphabet);
		CHECK_SHARED();
	}

	SECTION("make_complete with levels.num_of_levels == 2") {
		nft.levels.num_of_levels = 2;
		nft.initial = {0};
		nft.final = {4};
		nft.levels.set({0, 1, 0, 1, 0});
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'a', 3);
		nft.delta.add(3, 'b', 4);

		nft_complemented = complement(nft, *alphabet);
		CHECK_SHARED();
	}

	SECTION("make_complete with levels.num_of_levels == 3") {
		nft.initial = {0};
		nft.final = {5};
		nft.levels.set({0, 1, 2, 0, 1, 0});
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'a', 3);
		nft.delta.add(3, 'b', 4);
		nft.delta.add(4, 'a', 5);

		nft_complemented = complement(nft, *alphabet);
		CHECK_SHARED();
	}

	SECTION("self loops and jumps") {
		nft.initial = {0};
		nft.final = {5};
		nft.levels.set({0, 1, 2, 0, 1, 0});
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'b', 0);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(0, 'b', 3);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'a', 3);
		nft.delta.add(3, 'b', 4);
		nft.delta.add(4, 'a', 5);

		nft_complemented = complement(nft, *alphabet);
		CHECK_SHARED();
	}

	SECTION("with sinks") {
		nft.initial = {0};
		nft.final = {5};
		nft.levels = {0, 1, 2, 0, 1, 0, 0, 1, 2};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'b', 0);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(0, 'b', 3);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(1, 'c', 8);
		nft.delta.add(2, 'a', 3);
		nft.delta.add(3, 'b', 4);
		nft.delta.add(4, 'a', 5);

		nft_complemented = complement(nft, *alphabet);
		CHECK_SHARED();
	}

	SECTION("word rejected only because of a pending jump inherited in determinize() - issue #736") {
		// Relation { (qa, qa), (qa, qc), (pb, pc) }: `2 -a-> 6` jumps over level 1, so the targets of `2 -a-> { 5, 6 }`
		// lie on two levels. The state built for { 5 } parks the jump; reusing it for `4 -b-> { 5 }` made the
		// determinized automaton accept (pb, pa), and the complement reject it.
		Nft relation{Nft::with_levels(Levels{2, {0, 1, 0, 1, 0, 1, 0, 0}}, 8, {0}, {6, 7})};
		relation.delta.add(0, 'q', 1);
		relation.delta.add(1, 'q', 2);
		relation.delta.add(0, 'p', 3);
		relation.delta.add(3, 'p', 4);
		relation.delta.add(2, 'a', 5);
		relation.delta.add(2, 'a', 6);
		relation.delta.add(4, 'b', 5);
		relation.delta.add(5, 'c', 7);

		const std::vector<Word> pb_pa{Word{'p', 'b'}, Word{'p', 'a'}};
		REQUIRE_FALSE(relation.is_in_lang_by_levels(pb_pa));
		const Nft complemented{complement(relation, EnumAlphabet{'a', 'b', 'c', 'p', 'q'})};
		CHECK(complemented.is_in_lang_by_levels(pb_pa));
		CHECK_FALSE(complemented.is_in_lang_by_levels({Word{'p', 'b'}, Word{'p', 'c'}}));
	}

	SECTION("two symbols with the same mixed target set in the complement - issue #736") {
		// `0 -a-> { 1, 2 }` and `0 -b-> { 1, 2 }` reach one mixed set: { 1 } is resolved now and the jump to 2 pending.
		//  Each pending jump must stay with its symbol; keying the mixed state by the set alone would keep one of them
		//  and the complement would accept (aa) or (bb) by mistake.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(0, 'b', 1);
		nft.delta.add(0, 'b', 2);
		const Nft complemented{complement(nft, EnumAlphabet{'a', 'b'})};
		CHECK_FALSE(complemented.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
		CHECK_FALSE(complemented.is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'b'}, Word{'a'}}));
	}

	SECTION("complement of a transducer with a self-loop jump - issue #736") {
		// The language of this automaton is { (w, w) | w in { 'a' }+ } (the level-0 self-loop reads one symbol
		//  per level). Pending-jump completions in the determinized automaton made the complement accept some
		//  equal-length tuples of that relation.
		Nft relation{Nft::with_levels(2, 1, {0}, {0})};
		relation.delta.add(0, 'a', 0);
		const Nft complemented{complement(relation, EnumAlphabet{'a', 'b'})};
		CHECK_FALSE(complemented.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
		CHECK_FALSE(complemented.is_in_lang_by_levels({Word{'a', 'a'}, Word{'a', 'a'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'a', 'b'}, Word{'a', 'a'}}));
	}

	SECTION("complement of a transducer with no initial states is the universal relation") {
		// An automaton with no initial states accepts the empty relation: its complement must accept EVERY
		//  tuple, including tuples of different lengths per level.
		Nft empty_relation{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {}, {2})};
		empty_relation.delta.add(0, 'a', 1);
		empty_relation.delta.add(1, 'a', 2);
		const Nft complemented{complement(empty_relation, EnumAlphabet{'a', 'b'})};
		CHECK(complemented.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'a', 'a'}, Word{'a', 'a'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'a', 'b'}, Word{'b', 'a'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{'a', 'a'}, Word{'b'}}));
		CHECK(complemented.is_in_lang_by_levels({Word{}, Word{'a'}}));
	}
}

TEST_CASE("mata::nft::complement() of long jumps") {
	constexpr size_t num_of_levels{256};
	// 0 -a-> 1 -a-> 2 with 2 final: two jumps of 128 levels each, accepting only the word a^256.
	Nft nft{Nft::with_levels(Levels{num_of_levels, {0, 128, 0}}, 3, {0}, {2})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'a', 2);
	const Word a_round(num_of_levels, 'a');
	Word two_rounds{a_round};
	two_rounds.insert(two_rounds.end(), a_round.begin(), a_round.end());

	SECTION("one symbol") {
		// No symbol leaves a jump, so the complement has no state per level the jumps cover.
		const Nft complemented{complement(nft, EnumAlphabet{'a'})};
		CHECK(complemented.num_of_states() < 16);
		CHECK(complemented.is_in_lang(Word{}));
		CHECK_FALSE(complemented.is_in_lang(a_round));
		CHECK(complemented.is_in_lang(two_rounds));
	}

	SECTION("two symbols") {
		const Nft complemented{complement(nft, EnumAlphabet{'a', 'b'})};
		CHECK(complemented.is_in_lang(Word{}));
		CHECK_FALSE(complemented.is_in_lang(a_round));
		CHECK(complemented.is_in_lang(two_rounds));
		Word leaving{a_round};
		leaving[200] = 'b';
		CHECK(complemented.is_in_lang(leaving));
		CHECK(complemented.is_in_lang(Word(num_of_levels, 'b')));
	}

	SECTION("a DONT_CARE jump") {
		// 0 -DONT_CARE-> 1 reads any symbol on each of the first 128 levels.
		Nft dont_care{Nft::with_levels(Levels{num_of_levels, {0, 128, 0}}, 3, {0}, {2})};
		dont_care.delta.add(0, DONT_CARE, 1);
		dont_care.delta.add(1, 'a', 2);
		const Nft complemented{complement(dont_care, EnumAlphabet{'a', 'b'})};
		Word mixed{};
		for (size_t level{0}; level < 128; ++level) { mixed.push_back(level % 2 == 0 ? 'a' : 'b'); }
		mixed.insert(mixed.end(), 128, 'a');
		CHECK_FALSE(complemented.is_in_lang(mixed));
		mixed.back() = 'b';
		CHECK(complemented.is_in_lang(mixed));
		CHECK_FALSE(complemented.is_in_lang(a_round));
		CHECK(complemented.is_in_lang(Word{}));
	}
}
