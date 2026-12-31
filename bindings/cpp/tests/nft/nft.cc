/** @file
 * @brief Tests for basic functionality of @c mata::nft::Nft.
 */

#include <algorithm>
#include <limits>
#include <optional>
#include <ranges>
#include <sstream>
#include <unordered_set>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "mata/alphabet.hh"
#include "mata/nft/types.hh"
#include "utils.hh"

#include "mata/nft/delta.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/sparse-set.hh"

#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/plumbing.hh"

using namespace mata;
using namespace mata::nft::algorithms;
using namespace mata::nft;
using namespace mata::applications::strings;
using namespace mata::nft::plumbing;
using namespace mata::utils;
using namespace mata::parser;
using IntAlphabet = mata::IntAlphabet;
using OnTheFlyAlphabet = mata::OnTheFlyAlphabet;

TEST_CASE("mata::nft::Nft()") {
	Nft nft{};
	nft.levels.resize(3);
	nft.levels.num_of_levels = 5;
	CHECK(nft.levels.num_of_levels == 5);
	CHECK(nft.levels.size() == 3);
	nft.levels[0] = 0;
	nft.levels[1] = 3;
	nft.levels[2] = 1;
	CHECK(nft.levels[2] == 1);
	CHECK(nft.levels == std::vector<Level>{0, 3, 1});
}

TEST_CASE("mata::nft::Nft() from a moved NFA keeps the state count of its own members") {
	const nfa::Nfa nfa{3, {0}, {2}};
	// Used to abort: the assertion read 'other.num_of_states()' after the members had been moved out of it.
	const Nft nft{nfa::Nfa{nfa}, Levels{2, {0, 1, 0}}};
	CHECK(nft.num_of_states() == 3);
	CHECK(nft.levels.num_of_levels == 2);
	CHECK(nft.levels == std::vector<Level>{0, 1, 0});
}

TEST_CASE("mata::nft::Nft per-level alphabets are initialized and updated correctly") {
	auto shared_alphabet = std::make_shared<IntAlphabet>();
	auto input_alphabet = std::make_shared<IntAlphabet>();
	auto output_alphabet = std::make_shared<IntAlphabet>();
	auto split_alphabets = std::make_shared<AlphabetLevels>(
		AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{input_alphabet, output_alphabet}}
	);

	SECTION("a shared alphabet is wrapped via AlphabetLevels(Alphabet*) by the caller") {
		auto shared_alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{shared_alphabet});
		Nft nft{3, {0}, {2}, Levels{2, {0, 1, 0}}, shared_alphabets};

		REQUIRE(nft.alphabets == shared_alphabets);
		CHECK(nft.alphabets->for_level(0) == shared_alphabet);
		CHECK(nft.alphabets->for_level(7) == shared_alphabet);
	}

	SECTION("per-level alphabets are stored in the alphabets member") {
		Nft nft{3, {0}, {2}, Levels{2, {0, 1, 0}}, split_alphabets};

		REQUIRE(nft.alphabets == split_alphabets);
		CHECK(nft.alphabets->for_level(0) == input_alphabet);
		CHECK(nft.alphabets->for_level(1) == output_alphabet);
	}

	SECTION("level-aware translation routes to the right underlying alphabet") {
		Nft nft{3, {0}, {2}, Levels{2, {0, 1, 0}}, split_alphabets};

		CHECK_NOTHROW(nft.alphabets->translate_symb("1", 0));
		CHECK_NOTHROW(nft.alphabets->translate_symb("1", 1));
		CHECK(nft.alphabets->reverse_translate_symbol(1, 0) == "1");
		CHECK(nft.alphabets->reverse_translate_symbol(1, 1) == "1");
	}

	SECTION("level-aware complement uses the selected level") {
		auto input_symbols = std::make_shared<EnumAlphabet>(EnumAlphabet{1, 2, 3});
		auto output_symbols = std::make_shared<EnumAlphabet>(EnumAlphabet{2, 4});
		AlphabetLevels complement_alphabets{std::vector<std::shared_ptr<Alphabet>>{input_symbols, output_symbols}};

		CHECK(complement_alphabets.get_alphabet_symbols(0) == OrdVector<Symbol>{1, 2, 3});
		CHECK(complement_alphabets.get_alphabet_symbols(1) == OrdVector<Symbol>{2, 4});
		CHECK(complement_alphabets.get_complement({2}, 0) == OrdVector<Symbol>{1, 3});
		CHECK(complement_alphabets.get_complement({2}, 1) == OrdVector<Symbol>{4});
	}

	SECTION("level-aware empty and clear use the selected level") {
		auto input_symbols = std::make_shared<OnTheFlyAlphabet>();
		auto output_symbols = std::make_shared<OnTheFlyAlphabet>();
		input_symbols->add_new_symbol("a");
		output_symbols->add_new_symbol("b");
		AlphabetLevels mutable_alphabets{std::vector<std::shared_ptr<Alphabet>>{input_symbols, output_symbols}};

		CHECK_FALSE(mutable_alphabets.empty(0));
		CHECK_FALSE(mutable_alphabets.empty(1));

		mutable_alphabets.clear(0);
		CHECK(input_symbols->empty());
		CHECK_FALSE(output_symbols->empty());
		CHECK(mutable_alphabets.empty(0));
		CHECK_FALSE(mutable_alphabets.empty(1));
	}
}

TEST_CASE("mata::AlphabetLevels single-element form treats every level uniformly") {
	auto base = std::make_shared<IntAlphabet>();
	AlphabetLevels uniform{base};

	CHECK(uniform.for_level(0) == base);
	CHECK(uniform.for_level(7) == base);
	CHECK(uniform.translate_symb("3", 0) == 3);
	CHECK(uniform.translate_symb("3", 5) == 3);
	CHECK(uniform.reverse_translate_symbol(3, 5) == "3");
}

TEST_CASE("mata::AlphabetLevels::erase()") {
	auto a0 = std::make_shared<IntAlphabet>();
	auto a1 = std::make_shared<IntAlphabet>();
	auto a2 = std::make_shared<IntAlphabet>();

	SECTION("erase a single position") {
		AlphabetLevels alphabets{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2}};
		alphabets.erase(alphabets.begin() + 1);
		REQUIRE(alphabets.size() == 2);
		CHECK(alphabets.for_level(0) == a0);
		CHECK(alphabets.for_level(1) == a2);
	}

	SECTION("erase a range") {
		AlphabetLevels alphabets{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2}};
		alphabets.erase(alphabets.begin(), alphabets.begin() + 2);
		REQUIRE(alphabets.size() == 1);
		CHECK(alphabets.for_level(0) == a2);
	}

	SECTION("erasing the only alphabet in Global mode empties it") {
		AlphabetLevels alphabets{a0};
		REQUIRE(alphabets.mode() == AlphabetLevels::Mode::Global);
		alphabets.erase(alphabets.begin());
		CHECK(alphabets.size() == 0);
	}
}

TEST_CASE("mata::nft::Nft copying/plumbing shares the AlphabetLevels container, not just its alphabets") {
	auto a0 = std::make_shared<IntAlphabet>();
	auto a1 = std::make_shared<IntAlphabet>();
	auto alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1}});
	Nft nft{2, {0}, {1}, Levels{2, {0, 1}}, alphabets};

	SECTION("copy construction shares the exact same AlphabetLevels instance") {
		Nft copy{nft};
		// Not just equivalent contents: the very same shared_ptr, since nothing about the level structure changed.
		CHECK(copy.alphabets == nft.alphabets);
		CHECK(alphabets.use_count() == 3); // local `alphabets` + nft.alphabets + copy.alphabets.
	}

	SECTION("copy assignment shares the exact same AlphabetLevels instance") {
		Nft copy;
		copy = nft;
		CHECK(copy.alphabets == nft.alphabets);
	}
}

TEST_CASE("mata::nft::determinize preserves the per-level alphabets pointer") {
	auto input_alphabet = std::make_shared<IntAlphabet>();
	auto output_alphabet = std::make_shared<IntAlphabet>();

	auto alphabets = std::make_shared<AlphabetLevels>(
		AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{input_alphabet, output_alphabet}}
	);

	Nft nft{3, {0}, {2}, Levels{2, {0, 1, 0}}, alphabets};
	nft.delta.add(0, 1, 1);
	nft.delta.add(1, 2, 2);

	Nft determinized = determinize(nft);

	REQUIRE(determinized.alphabets == alphabets);
	CHECK(determinized.alphabets->for_level(0) == input_alphabet);
	CHECK(determinized.alphabets->for_level(1) == output_alphabet);
}

TEST_CASE("mata::nft::size()") {
	Nft nft{};
	CHECK(nft.num_of_states() == 0);

	nft.add_state(3);
	CHECK(nft.num_of_states() == 4);

	nft.clear();
	nft.add_state();
	CHECK(nft.num_of_states() == 1);

	nft.clear();
	FILL_WITH_AUT_A(nft);
	CHECK(nft.num_of_states() == 11);

	nft.clear();
	FILL_WITH_AUT_B(nft);
	CHECK(nft.num_of_states() == 15);

	nft = Nft{0, {}, {}};
	CHECK(nft.num_of_states() == 0);
}

TEST_CASE("mata::nft::Nft::add_state() does not reset the level of an existing state - issue #763") {
	Nft nft = Nft::with_levels(3);
	nft.add_state_with_level(0);
	const State q1 = nft.add_state_with_level(1);
	const State q2 = nft.add_state_with_level(1);
	CHECK(nft.levels[q1] == 1);
	CHECK(nft.levels[q2] == 1);

	// insert_word() adds max(source, target) internally; that must not reset the level of an existing target, or the
	//  level comparison throws. The word has to span a whole level cycle to land on level 1 again.
	REQUIRE_NOTHROW(nft.insert_word(q1, Word{5, 6, 7}, q2));
	CHECK(nft.levels[q1] == 1);
	CHECK(nft.levels[q2] == 1);
	CHECK(nft.num_of_states() == 5);

	// Adding an existing state again is a no-op for its level.
	nft.add_state(q1);
	nft.add_state(q2);
	CHECK(nft.levels[q1] == 1);
	CHECK(nft.levels[q2] == 1);
	CHECK(nft.num_of_states() == 5);
}

TEST_CASE("mata::nft::Trans::operator<<") {
	Transition trans(1, 2, 3);
	REQUIRE(trans.to_string() == "(1, 2, 3)");
}

TEST_CASE("mata::nft::create_alphabet()") {
	Nft a{1};
	a.delta.add(0, 'a', 0);

	Nft b{1};
	b.delta.add(0, 'b', 0);
	b.delta.add(0, 'a', 0);
	Nft c{1};
	b.delta.add(0, 'c', 0);

	auto alphabet{create_alphabet(a, b, c)};

	auto symbols{alphabet.get_alphabet_symbols()};
	CHECK(symbols == mata::utils::OrdVector<Symbol>{'c', 'b', 'a'});

	// create_alphabet(1, 3, 4); // Will not compile: '1', '3', '4' are not of the required type.
	// create_alphabet(a, b, 4); // Will not compile: '4' is not of the required type.
}

TEST_CASE("mata::nft::create_alphabet() skips EPSILON and DONT_CARE over many posts") { // {{{
	Nft a{Nft::with_levels(2)};
	for (mata::nft::State s{0}; s < 8; ++s) { a.delta.add(s, 'x', s + 1); }
	a.delta.add(8, EPSILON, 9);
	a.delta.add(9, DONT_CARE, 10);
	const auto alphabet{create_alphabet(a)};
	CHECK(alphabet.get_alphabet_symbols() == mata::utils::OrdVector<Symbol>{'x'});
} // }}}

TEST_CASE("mata::nft::Nft::delta.add()/delta.contains()") { // {{{
	Nft a(3);

	SECTION("Empty automata have now transitions") { REQUIRE(!a.delta.contains(1, 'a', 1)); }

	SECTION("If I add a transition, it is in the automaton") {
		a.delta.add(1, 'a', 1);

		REQUIRE(a.delta.contains(1, 'a', 1));
	}

	SECTION("If I add a transition, only it is added") {
		a.delta.add(1, 'a', 1);

		REQUIRE(a.delta.contains(1, 'a', 1));
		REQUIRE(!a.delta.contains(1, 'a', 2));
		REQUIRE(!a.delta.contains(1, 'b', 2));
		REQUIRE(!a.delta.contains(2, 'a', 1));
	}

	SECTION("Adding multiple transitions") {
		a.delta.add(2, 'b', {2, 1, 0});
		REQUIRE(a.delta.contains(2, 'b', 0));
		REQUIRE(a.delta.contains(2, 'b', 1));
		REQUIRE(a.delta.contains(2, 'b', 2));
		REQUIRE(!a.delta.contains(0, 'b', 0));

		a.delta.add(0, 'b', StateSet({0}));
		REQUIRE(a.delta.contains(0, 'b', 0));
	}

	SECTION("Iterating over transitions") {
		Transition t1{0, 0, 0};
		Transition t2{0, 1, 0};
		Transition t3{1, 1, 1};
		Transition t4{2, 2, 2};
		a.delta.add(t1);
		a.delta.add(t2);
		a.delta.add(t3);
		a.delta.add(t4);
		a.delta.add(t3);
		size_t transitions_cnt{0};
		std::vector<Transition> expected_transitions{t1, t2, t3, t4};
		std::vector<Transition> iterated_transitions{};
		const Delta::Transitions transitions{a.delta.transitions()};
		const Delta::Transitions::const_iterator transitions_end{transitions.end()};
		for (Delta::Transitions::const_iterator trans_it{transitions.begin()}; trans_it != transitions_end;
			 ++trans_it) {
			iterated_transitions.push_back(*trans_it);
			++transitions_cnt;
		}
		CHECK(transitions_cnt == 4);
		CHECK(expected_transitions == iterated_transitions);

		transitions_cnt = 0;
		iterated_transitions.clear();
		for (const Transition& trans : a.delta.transitions()) {
			iterated_transitions.push_back(trans);
			++transitions_cnt;
		}
		CHECK(transitions_cnt == 4);
		CHECK(expected_transitions == iterated_transitions);
	}
} // }}}

TEST_CASE("mata::nft::Delta.transform/append") { // {{{
	Nft a(3);
	a.delta.add(1, 'a', 1);
	a.delta.add(2, 'b', {2, 1, 0});

	SECTION("transform") {
		auto upd_fnc = [&](State st) { return st + 5; };
		std::vector<StatePost> state_posts = a.delta.renumber_targets(upd_fnc);
		a.delta.append(state_posts);

		REQUIRE(a.delta.contains(4, 'a', 6));
		REQUIRE(a.delta.contains(5, 'b', 7));
		REQUIRE(a.delta.contains(5, 'b', 5));
		REQUIRE(a.delta.contains(5, 'b', 6));
	}
} // }}}

TEST_CASE("mata::nft::is_lang_empty()") { // {{{
	Nft aut(14);
	Run cex;

	SECTION("An empty automaton has an empty language") { REQUIRE(aut.is_lang_empty()); }

	SECTION("An automaton with a state that is both initial and final does not have an empty language") {
		aut.initial = {1, 2};
		aut.final = {2, 3};

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);
	}

	SECTION("More complicated automaton") {
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(7, 'a', 8);

		SECTION("with final states") {
			aut.final = {7};
			REQUIRE(!aut.is_lang_empty());
		}

		SECTION("without final states") { REQUIRE(aut.is_lang_empty()); }

		SECTION("another complicated automaton") {
			FILL_WITH_AUT_A(aut);

			REQUIRE(!aut.is_lang_empty());
		}

		SECTION("a complicated automaton with unreachable final states") {
			FILL_WITH_AUT_A(aut);
			aut.final = {13};

			REQUIRE(aut.is_lang_empty());
		}
	}

	SECTION("An automaton with a state that is both initial and final does not have an empty language") {
		aut.initial = {1, 2};
		aut.final = {2, 3};

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);

		// check the counterexample
		REQUIRE(cex.path.size() == 1);
		REQUIRE(cex.path[0] == 2);
	}

	SECTION("Counterexample of an automaton with non-empty language") {
		aut.initial = {1, 2};
		aut.final = {8, 9};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'e', 5);
		aut.delta.add(4, 'c', 8);

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);

		// check the counterexample
		REQUIRE(cex.path.size() == 3);
		REQUIRE(cex.path[0] == 2);
		REQUIRE(cex.path[1] == 4);
		REQUIRE(cex.path[2] == 8);
	}
} // }}}

TEST_CASE("mata::nft::is_acyclic") { // {{{
	Nft aut(14);

	SECTION("An empty automaton is acyclic") { REQUIRE(aut.is_acyclic()); }

	SECTION("An automaton with a state that is both initial and final is acyclic") {
		aut.initial = {1, 2};
		aut.final = {2, 3};
		REQUIRE(aut.is_acyclic());
	}

	SECTION("More complicated automaton") {
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(7, 'a', 8);

		SECTION("without final states") { REQUIRE(aut.is_lang_empty()); }
	}

	SECTION("Cyclic automaton") {
		aut.initial = {1, 2};
		aut.final = {8, 9};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'e', 5);
		aut.delta.add(4, 'c', 8);
		REQUIRE(!aut.is_acyclic());
	}

	SECTION("Automaton with self-loops") {
		aut = Nft{2};
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, 'c', 1);
		aut.delta.add(1, 'a', 1);
		REQUIRE(!aut.is_acyclic());
	}
} // }}}

TEST_CASE("mata::nft::get_word_for_path()") { // {{{
	Nft aut{5};
	Run path;
	Word word;

	SECTION("empty word") {
		path = {};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word.empty());
	}

	SECTION("empty word 2") {
		aut.initial = {1};
		path.path = {1};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word.empty());
	}

	SECTION("nonempty word") {
		aut.initial = {1};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'b', 3);

		path.path = {1, 2, 3};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word == Word({'c', 'c', 'b', 'b'}));
	}

	SECTION("longer word") {
		aut.initial = {1};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'b', 3);
		aut.delta.add(3, 'd', 2);

		path.path = {1, 2, 3, 2, 4};

		auto word_bool_pair = aut.get_word_for_path(path);
		std::set<Word> possible(
			{Word({'c', 'c', 'b', 'b', 'd', 'd', 'a', 'a'}), Word({'a', 'a', 'b', 'b', 'd', 'd', 'a', 'a'})}
		);
		REQUIRE(word_bool_pair.second);
		CHECK(haskey(possible, word_bool_pair.first.word));
	}

	SECTION("invalid path") {
		aut.initial = {1};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'b', 3);
		aut.delta.add(3, 'd', 2);

		path.path = {1, 2, 3, 1, 2};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(!word_bool_pair.second);
	}

	SECTION("the last level is not appended a second time") {
		Nft nft{Nft::with_levels({4, {0, 1, 2, 3}})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, 'a', 3);
		Run path{{EPSILON, EPSILON, 'a'}, {0, 1, 2, 3}};
		const auto [word, found]{nft.get_word_for_path(path)};
		REQUIRE(found);
		CHECK(word.word == Word{EPSILON, EPSILON, 'a'});
	}
}

TEST_CASE("mata::nft::is_lang_empty_cex()") {
	Nft aut(10);
	Run cex;

	SECTION("Counterexample of an automaton with non-empty language") {
		aut.initial = {1, 2};
		aut.final = {8, 9};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'e', 5);
		aut.delta.add(4, 'c', 8);

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);

		// check the counterexample
		REQUIRE(cex.word == Word{'a', 'a', 'c', 'c'});
		REQUIRE(aut.is_in_lang(cex.word));
	}
}

TEST_CASE("mata::nft::determinize()") {
	Nft nft{Nft::with_levels(3)};
	Nft result;
	SubsetMap subset_map;

	const auto CHECK_SHARED = [&] {
		CHECK(result.initial.size() <= 1);
		for (const auto& state_post : result.delta) {
			for (const auto& [symbol, targets] : state_post) { CHECK(targets.size() == 1); }
		}
		CHECK(result.levels.num_of_levels == 3);
		CHECK(are_equivalent(nft, result));
		CHECK(result.num_of_states() == result.get_reachable_states().size());
	};

	SECTION("empty automaton") {
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
	}

	SECTION("simple automaton 1") {
		nft.initial = {0};
		nft.final = {0};
		nft.levels.set(std::vector<Level>{0});
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
	}

	SECTION("simple automaton 2") {
		nft.initial = {0};
		nft.final = {1};
		nft.delta.add(0, 'a', 1);
		nft.levels.set({0, 0});
		subset_map = {{{0}, 90}, {{1}, 91}, {{9}, 99}};
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
		CHECK(subset_map == SubsetMap{{{0}, 0}, {{1}, 1}, {{9}, 99}});
	}

	SECTION("simple automaton with epsilons") {
		nft.initial = {0};
		nft.final = {3, 4, 6};
		nft.levels.set({0, 1, 2, 0, 0, 2, 0});
		nft.delta.reserve(7);
		nft.delta.add(0, EPSILON, 3);
		nft.delta.add(0, EPSILON, 5);
		nft.delta.add(5, EPSILON, 6);
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, EPSILON, 4);
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
	}

	SECTION("simple automaton with epsilons 2") {
		nft.initial = {0};
		nft.final = {3, 4, 6};
		nft.levels.set({0, 1, 2, 0, 0, 2, 0});
		nft.delta.reserve(7);
		nft.delta.add(0, 'a', 3);
		nft.delta.add(0, 'a', 5);
		nft.delta.add(5, 'a', 6);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 4);
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
	}

	SECTION("nft with loops") {
		nft.initial = {0};
		nft.final = {3, 4};
		nft.levels.set({0, 2, 1, 0, 0});
		nft.delta.add(0, 'a', 2);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 0);
		nft.delta.add(0, 'a', 4);
		nft.delta.add(1, 'a', 0);
		nft.delta.add(2, 'b', 3);
		nft.delta.add(3, 'c', 3);
		nft.delta.add(4, 'd', 4);
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
	}

	SECTION("simple automaton with symbols and epsilons") {
		nft.initial = {0};
		nft.final = {3, 4, 6, 9, 10};
		nft.levels.set({0, 1, 2, 0, 0, 2, 0, 1, 2, 0, 0, 1});
		nft.delta.add(0, EPSILON, 3);
		nft.delta.add(0, EPSILON, 5);
		nft.delta.add(5, 'a', 6);
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 4);
		nft.delta.add(0, EPSILON, 7);
		nft.delta.add(7, EPSILON, 8);
		nft.delta.add(8, 'a', 9);
		nft.delta.add(9, 'd', 10);
		nft.delta.add(0, 'e', 6);
		nft.delta.add(9, 'f', 9);
		nft.delta.add(9, 'g', 11);
		nft.delta.add(11, 'g', 9);
		result = determinize(nft, &subset_map);
		CHECK_SHARED();
	}

	SECTION("state with a pending jump is not reused by an unrelated macrostate - issue #736") {
		// Relation { (ua, ua), (ua, uc), (vb, vc) }, over states 0 I, 1 m, 2 A, 3 m', 4 B, 5 x, 6 y, 7 z.
		// `A -a-> y` jumps from level 0 over level 1, so the targets of `A -a-> { x, y }` lie on two levels: the
		// state built for { x } parks `a -> { y }` as a pending jump. `B -b-> { x }` must not reuse that state and
		// inherit the jump, which would accept (vb, va).
		const auto make = [](const Symbol u, const Symbol v) {
			Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 1, 0, 1, 0, 0}}, 8, {0}, {6, 7})};
			nft.delta.add(0, u, 1);
			nft.delta.add(1, u, 2);
			nft.delta.add(0, v, 3);
			nft.delta.add(3, v, 4);
			nft.delta.add(2, 'a', 5);
			nft.delta.add(2, 'a', 6);
			nft.delta.add(4, 'b', 5);
			nft.delta.add(5, 'c', 7);
			return nft;
		};
		// The worklist is a stack, so the symbol order decides whether { x } is first reached as a plain set.
		for (const auto& [u, v] : std::vector<std::pair<Symbol, Symbol>>{{'q', 'p'}, {'p', 'q'}}) {
			const Nft original{make(u, v)};
			const Nft determinized{determinize(original)};
			CHECK(are_equivalent(original, determinized));
			CHECK(original.is_in_lang_by_levels({Word{v, 'b'}, Word{v, 'c'}}));
			CHECK(determinized.is_in_lang_by_levels({Word{v, 'b'}, Word{v, 'c'}}));
			CHECK_FALSE(original.is_in_lang_by_levels({Word{v, 'b'}, Word{v, 'a'}}));
			CHECK_FALSE(determinized.is_in_lang_by_levels({Word{v, 'b'}, Word{v, 'a'}}));
			// Naive inclusion complements `original` through `determinize()`, so it answered `true` here.
			Nft single{Nft::with_levels(Levels{2, {0, 1, 0, 1, 0}}, 5, {0}, {4})}; // { (vb, va) }
			single.delta.add(0, v, 1);
			single.delta.add(1, v, 2);
			single.delta.add(2, 'b', 3);
			single.delta.add(3, 'a', 4);
			CHECK_FALSE(is_included(single, original, nullptr, JumpMode::RepeatSymbol, {{"algorithm", "naive"}}));
			CHECK_FALSE(is_included(single, original, nullptr, JumpMode::RepeatSymbol, {{"algorithm", "antichains"}}));
		}
	}

	SECTION("two symbols with the same mixed target set each inherit their own pending jump - issue #736") {
		// `A -a-> { x, y }` and `A -b-> { x, y }` resolve to the same set { x } on the nearest level, but they carry
		// different pending jumps (`a -> { y }` and `b -> { y }`). The state built for { x } therefore stands for the
		// pair (target set, symbol): sharing it between the two symbols would keep the jump of one of them only and
		// lose the word (bb, bb) from the language.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(0, 'b', 1);
		nft.delta.add(0, 'b', 2);
		const Nft determinized{determinize(nft)};
		CHECK(are_equivalent(nft, determinized));
		// The jump `0 -a-> 2` repeats its symbol on both levels, so only the words with one symbol on both levels
		//  are in the language. Each has to come out of `determinize()` with its own pending jump.
		CHECK(nft.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
		CHECK(determinized.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
		CHECK(nft.is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
		CHECK(determinized.is_in_lang_by_levels({Word{'b'}, Word{'b'}}));
		CHECK_FALSE(nft.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
		CHECK_FALSE(determinized.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
		CHECK_FALSE(nft.is_in_lang_by_levels({Word{'b'}, Word{'a'}}));
		CHECK_FALSE(determinized.is_in_lang_by_levels({Word{'b'}, Word{'a'}}));
	}

	SECTION("an overlapping DONT_CARE transition may keep its own target state") {
		// `s -a-> { x, y }` mixes two levels, `s -DONT_CARE-> x` resolves to { x } alone. The two states must not be
		//  merged: the mixed one carries a pending `a` jump that a DONT_CARE edge may, but need not, share with an
		//  unrelated macrostate (#736). Determinize keeps DONT_CARE as a literal symbol, so the result has one
		//  transition per target set and is_deterministic() reports the overlap; the language is preserved.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(0, DONT_CARE, 1);
		nft.delta.add(1, 'a', 2);
		const Nft determinized{determinize(nft)};
		CHECK(are_equivalent(nft, determinized));
		CHECK(determinized.num_of_states() == 4);
		CHECK_FALSE(determinized.is_deterministic());
	}

	// SECTION("This broke Delta when delta[q] could cause re-allocation of post")
	// {
	//     Nft x{};
	//     x.initial.insert(0);
	//     x.final.insert(4);
	//     x.delta.add(0, 1, 3);
	//     x.delta.add(3, 1, 3);
	//     x.delta.add(3, 2, 3);
	//     x.delta.add(3, 0, 1);
	//     x.delta.add(1, 1, 1);
	//     x.delta.add(1, 2, 1);
	//     x.delta.add(1, 0, 2);
	//     x.delta.add(2, 0, 2);
	//     x.delta.add(2, 1, 2);
	//     x.delta.add(2, 2, 2);
	//     x.delta.add(2, 0, 4);
	//     OnTheFlyAlphabet alphabet{};
	//     auto complement_result{determinize(x)};
	// }
} // }}}

TEST_CASE("mata::nft::determinize() maps the only set of an NFT without transitions") {
	SubsetMap subset_map{};
	const Nft nft{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0, 2}, {2})};
	const Nft result{determinize(nft, &subset_map)};
	CHECK(result.num_of_states() == 1);
	CHECK(result.final.contains(0));
	CHECK(subset_map == SubsetMap{{{0, 2}, 0}});

	// Without initial states, the result has no states.
	subset_map.clear();
	CHECK(determinize(Nft::with_levels(2, 1, {}, {0}), &subset_map).num_of_states() == 0);
	CHECK(subset_map.empty());
}

TEST_CASE("mata::nft::construct() correct calls") { // {{{
	Nft aut(10);
	mata::parser::ParsedSection parsec;
	OnTheFlyAlphabet alphabet;

	SECTION("construct an empty automaton") {
		parsec.type = nft::TYPE_NFT;

		aut = builder::construct(parsec);

		CHECK(aut.is_lang_empty());
	}

	SECTION("construct a simple non-empty automaton accepting the empty word") {
		parsec.type = nft::TYPE_NFT;
		parsec.dict.insert({"Initial", {"q1"}});
		parsec.dict.insert({"Final", {"q1"}});

		aut = builder::construct(parsec);

		CHECK(not aut.is_lang_empty());
	}

	SECTION("construct an automaton with more than one initial/final states") {
		parsec.type = nft::TYPE_NFT;
		parsec.dict.insert({"Initial", {"q1", "q2"}});
		parsec.dict.insert({"Final", {"q1", "q2", "q3"}});

		aut = builder::construct(parsec);

		CHECK(aut.initial.size() == 2);
		CHECK(aut.final.size() == 3);
	}

	SECTION("construct a simple non-empty automaton accepting only the word 'a'") {
		parsec.type = nft::TYPE_NFT;
		parsec.dict.insert({"Initial", {"q1"}});
		parsec.dict.insert({"Final", {"q2"}});
		parsec.body = {mata::parser::BodyLine{{"q1", "a", "q2"}}};

		aut = builder::construct(parsec, &alphabet);
		CHECK(aut.levels.num_of_levels == DEFAULT_NUM_OF_LEVELS);

		Run cex;
		CHECK(not aut.is_lang_empty(&cex));
		auto word_bool_pair = aut.get_word_for_path(cex);
		CHECK(word_bool_pair.second);
		CHECK(word_bool_pair.first.word == encode_word(&alphabet, {"a", "a"}).word);

		CHECK(aut.is_in_lang(encode_word(&alphabet, {"a", "a"})));
	}

	SECTION("construct a more complicated non-empty automaton") {
		parsec.type = nft::TYPE_NFT;
		parsec.dict.insert({"Initial", {"q1", "q3"}});
		parsec.dict.insert({"Final", {"q5"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q1", "a", "q3"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q1", "a", "q10"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q1", "b", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q3", "a", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q3", "b", "q9"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q9", "a", "q9"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "b", "q1"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "a", "q3"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "c", "q3"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q10", "a", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q10", "b", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q10", "c", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "a", "q5"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q5", "a", "q5"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q5", "c", "q9"}});

		aut = builder::construct(parsec, &alphabet);

		// some samples
		CHECK(aut.is_in_lang(encode_word(&alphabet, {"b", "b", "a", "a"})));
		CHECK(aut.is_in_lang(encode_word(&alphabet, {"a", "a", "c", "c", "a", "a", "a", "a"})));
		CHECK(aut.is_in_lang(encode_word(&alphabet, {"a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a",
													 "a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a"})));
		// some wrong samples
		CHECK(!aut.is_in_lang(encode_word(&alphabet, {"b", "b", "c", "c"})));
		CHECK(!aut.is_in_lang(encode_word(&alphabet, {"a", "a", "c", "c", "c", "c", "a", "a"})));
		CHECK(!aut.is_in_lang(encode_word(&alphabet, {"b", "b", "a", "a", "c", "c", "b", "b"})));
	}
} // }}}

TEST_CASE("mata::nft::construct() invalid calls") { // {{{
	Nft aut;
	mata::parser::ParsedSection parsec;

	SECTION("construct() call with invalid ParsedSection object") {
		parsec.type = "FA";

		CHECK_THROWS_WITH(builder::construct(parsec), Catch::Matchers::ContainsSubstring("expecting type"));
	}

	SECTION("construct() call with an epsilon transition") {
		parsec.type = nft::TYPE_NFT;
		parsec.body = {mata::parser::BodyLine{{"q1"}, {"q2"}}};

		CHECK_THROWS_WITH(builder::construct(parsec), Catch::Matchers::ContainsSubstring("Epsilon transition"));
	}

	SECTION("construct() call with a nonsense transition") {
		parsec.type = nft::TYPE_NFT;
		parsec.body = {mata::parser::BodyLine{{"q1", "a", "q2", "q3"}}};

		CHECK_THROWS_WITH(plumbing::construct(&aut, parsec), Catch::Matchers::ContainsSubstring("Invalid transition"));
	}
} // }}}

TEST_CASE("mata::nft::construct() from IntermediateAut correct calls") { // {{{
	Nft aut;
	mata::IntermediateAut inter_aut;
	OnTheFlyAlphabet alphabet;

	SECTION("construct an empty automaton") {
		inter_aut.automaton_type = mata::IntermediateAut::AutomatonType::Nft;
		REQUIRE(aut.is_lang_empty());
		aut = builder::construct(inter_aut);
		REQUIRE(aut.is_lang_empty());
	}

	SECTION("construct a simple non-empty automaton accepting the empty word from intermediate automaton") {
		std::string file = "@NFT-explicit\n"
						   "%States-enum p q r\n"
						   "%Alphabet-auto\n"
						   "%Initial p | q\n"
						   "%Final p | q\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		aut = builder::construct(inter_aut);

		REQUIRE(!aut.is_lang_empty());
	}

	SECTION("construct an automaton with more than one initial/final states from intermediate automaton") {
		std::string file = "@NFT-explicit\n"
						   "%States-enum p q 3\n"
						   "%Alphabet-auto\n"
						   "%Initial p | q\n"
						   "%Final p | q | r\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut);

		REQUIRE(aut.initial.size() == 2);
		REQUIRE(aut.final.size() == 3);
	}

	SECTION(
		"construct an automaton with implicit operator completion one initial/final states from intermediate automaton"
	) {
		std::string file = "@NFT-explicit\n"
						   "%States-enum p q r\n"
						   "%Alphabet-auto\n"
						   "%Initial p q\n"
						   "%Final p q r\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut);

		REQUIRE(aut.initial.size() == 2);
		REQUIRE(aut.final.size() == 3);
	}

	SECTION(
		"construct an automaton with implicit operator completion one initial/final states from intermediate automaton"
	) {
		std::string file = "@NFT-explicit\n"
						   "%States-enum p q r m n\n"
						   "%Alphabet-auto\n"
						   "%Initial p q r\n"
						   "%Final p q m n\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut);

		REQUIRE(aut.initial.size() == 3);
		REQUIRE(aut.final.size() == 4);
	}

	SECTION("construct a simple non-empty automaton accepting only the word 'a' from intermediate automaton") {
		std::string file = "@NFT-explicit\n"
						   "%States-enum p q 3\n"
						   "%Alphabet-auto\n"
						   "%Initial q1\n"
						   "%Final q2\n"
						   "q1 a q2\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];
		plumbing::construct(&aut, inter_aut, &alphabet);
		CHECK(aut.levels.num_of_levels == DEFAULT_NUM_OF_LEVELS);

		Run cex;
		REQUIRE(!aut.is_lang_empty(&cex));
		auto word_bool_pair = aut.get_word_for_path(cex);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word == encode_word(&alphabet, {"a", "a"}).word);

		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "a"})));
	}

	SECTION("construct a more complicated non-empty automaton from intermediate automaton") {
		std::string file = "@NFT-explicit\n"
						   "%States-enum p q 3\n"
						   "%Alphabet-auto\n"
						   "%Initial q1 | q3\n"
						   "%Final q5\n"
						   "q1 a q3\n"
						   "q1 a q10\n"
						   "q1 b q7\n"
						   "q3 a q7\n"
						   "q3 b q9\n"
						   "q9 a q9\n"
						   "q7 b q1\n"
						   "q7 a q3\n"
						   "q7 c q3\n"
						   "q10 a q7\n"
						   "q10 b q7\n"
						   "q10 c q7\n"
						   "q7 a q5\n"
						   "q5 c q9\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut, &alphabet);

		// some samples
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"b", "b", "a", "a"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "a", "c", "c", "a", "a", "a", "a"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a"})));
		// some wrong samples
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"b", "c"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"a", "c", "c", "a"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"b", "a", "c", "b"})));
	}

	SECTION("construct - final states from negation") {
		std::string file = "@NFT-bits\n"
						   "%Alphabet-auto\n"
						   "%Initial q0 q8\n"
						   "%Final !q0 & !q1 & !q4 & !q5 & !q6\n"
						   "q0 a1 q1\n"
						   "q1 a2 q2\n"
						   "q2 a3 q3\n"
						   "q2 a4 q4\n"
						   "q3 a5 q5\n"
						   "q3 a6 q6\n"
						   "q5 a7 q7\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut, &alphabet);
		CHECK(aut.final.size() == 4);
		CHECK(aut.is_in_lang(encode_word(&alphabet, {"a1", "a1", "a2", "a2"})));
		CHECK(aut.is_in_lang(encode_word(&alphabet, {"a1", "a1", "a2", "a2", "a3", "a3"})));
		CHECK(!aut.is_in_lang(encode_word(&alphabet, {"a1", "a1", "a2", "a2", "a3", "a3", "a4", "a4"})));
		CHECK(aut.is_in_lang(encode_word(&alphabet, {"a1", "a1", "a2", "a2", "a3", "a3", "a5", "a5", "a7", "a7"})));
	}

	SECTION("construct - final states given as true") {
		std::string file = "@NFT-bits\n"
						   "%Alphabet-auto\n"
						   "%Initial q0 q8\n"
						   "%Final \\true\n"
						   "q0 a1 q1\n"
						   "q1 a2 q2\n"
						   "q2 a3 q3\n"
						   "q2 a4 q4\n"
						   "q3 a5 q5\n"
						   "q3 a6 q6\n"
						   "q5 a7 q7\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		nft::builder::NameStateMap state_map;
		plumbing::construct(&aut, inter_aut, &alphabet, &state_map);
		CHECK(aut.final.size() == 9);
		CHECK(aut.final[state_map.at("0")]);
		CHECK(aut.final[state_map.at("1")]);
		CHECK(aut.final[state_map.at("2")]);
		CHECK(aut.final[state_map.at("3")]);
		CHECK(aut.final[state_map.at("4")]);
		CHECK(aut.final[state_map.at("5")]);
		CHECK(aut.final[state_map.at("6")]);
		CHECK(aut.final[state_map.at("7")]);
		CHECK(aut.final[state_map.at("8")]);
	}

	SECTION("construct - final states given as false") {
		std::string file = "@NFT-bits\n"
						   "%Alphabet-auto\n"
						   "%Initial q0 q8\n"
						   "%Final \\false\n"
						   "q0 a1 q1\n"
						   "q1 a2 q2\n"
						   "q2 a3 q3\n"
						   "q2 a4 q4\n"
						   "q3 a5 q5\n"
						   "q3 a6 q6\n"
						   "q5 a7 q7\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		nft::builder::NameStateMap state_map;
		plumbing::construct(&aut, inter_aut, &alphabet, &state_map);
		CHECK(aut.final.empty());
	}
} // }}}

TEST_CASE("mata::nft::make_complete()") {
	Nft nft{Nft::with_levels(3)};
	Nft result{Nft::with_levels(3)};
	auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b', 'c'});
	auto alphabet_symbols = [&] { return alphabet->get_alphabet_symbols(); };
	OrdVector<Symbol> symbols{alphabet_symbols()};

	std::optional<std::vector<State>> sinks{std::nullopt};

	const auto CHECK_SHARED = [&] {
		CHECK(are_equivalent(nft, result));
		for (State source{0}; source < result.num_of_states(); ++source) {
			for (const auto symbol : symbols) {
				const auto& state_post{result.delta[source]};
				auto state_post_it{state_post.find(symbol)};
				REQUIRE(state_post_it != state_post.end());
				for (const auto target : state_post_it->targets) {
					CHECK(result.levels.can_follow_for_states(source, target));
				}
			}
		}
		CHECK(result.is_complete(symbols));
		CHECK(result.levels.num_of_levels == nft.levels.num_of_levels);

		// Check sinks if any were provided.
		// CHECK(not result.make_complete(alphabet.get(), std::vector<State>{ sinks }));
		for (auto sinks_val{sinks.value_or(std::vector<State>{})}; const State sink : sinks_val) {
			for (const auto symbol : alphabet_symbols()) {
				CHECK(result.delta.contains(
					sink, symbol, static_cast<State>(((sink + 1) % sinks_val.size()) + *sinks_val.begin())
				));
			}
		}
	};

	SECTION("empty automaton, empty alphabet") {
		alphabet->clear();
		result = nft;
		result.make_complete(alphabet.get(), sinks);
		CHECK_SHARED();
	}

	SECTION("make_complete with levels.num_of_levels == 1") {
		nft.levels.num_of_levels = 1;
		nft.levels.set({0, 0, 0});
		nft.initial = {0};
		nft.final = {2};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);

		result = nft;
		result.make_complete(alphabet.get());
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

		result = nft;
		result.make_complete(alphabet.get());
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

		result = nft;
		result.make_complete(alphabet.get());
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

		result = nft;
		result.make_complete(alphabet.get());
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

		sinks = {6, 7, 8};

		result = nft;
		result.make_complete(alphabet.get(), sinks);
		CHECK_SHARED();
	}

	SECTION("posts with symbols outside the alphabet") {
		constexpr Symbol OUT_OF_ALPHABET{'z'}; // Above every symbol of the alphabet, below EPSILON.
		nft.levels.num_of_levels = 2;
		nft.levels.set({0, 1, 0, 1});
		nft.initial = {0};
		nft.final = {2};
		nft.delta.add(0, EPSILON, 1); // Only a foreign symbol: nothing of the alphabet is covered.
		nft.delta.add(1, 'a', 2);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(1, OUT_OF_ALPHABET, 2); // As many symbols as the alphabet has, yet 'c' is missing.
		nft.delta.add(2, 'a', 3);
		nft.delta.add(2, 'b', 3);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(2, EPSILON, 1); // Complete over the alphabet, with a foreign symbol on top.
		nft.delta.add(3, 'a', 0);
		nft.delta.add(3, 'b', 0);
		nft.delta.add(3, 'c', 0);

		result = nft;
		CHECK(result.make_complete(alphabet.get()));
		REQUIRE(result.num_of_states() == 6);
		constexpr State SINK_0{4};
		constexpr State SINK_1{5};

		// The foreign symbols survive, complete nothing, and the posts stay sorted.
		auto post_symbols = [&result](const State state) {
			std::vector<Symbol> symbols_of_post{};
			for (const SymbolPost& symbol_post : result.delta[state]) { symbols_of_post.push_back(symbol_post.symbol); }
			return symbols_of_post;
		};
		CHECK(post_symbols(0) == std::vector<Symbol>{'a', 'b', 'c', EPSILON});
		CHECK(post_symbols(1) == std::vector<Symbol>{'a', 'b', 'c', OUT_OF_ALPHABET});
		CHECK(post_symbols(2) == std::vector<Symbol>{'a', 'b', 'c', EPSILON});
		CHECK(post_symbols(3) == std::vector<Symbol>{'a', 'b', 'c'});
		CHECK(result.delta.contains(0, EPSILON, 1));
		CHECK(result.delta.contains(0, 'a', SINK_1));
		CHECK(result.delta.contains(1, OUT_OF_ALPHABET, 2));
		CHECK(result.delta.contains(1, 'c', SINK_0));
		CHECK(result.delta.contains(2, EPSILON, 1));
		for (const Symbol symbol : symbols) {
			CHECK(result.delta.contains(SINK_0, symbol, SINK_1));
			CHECK(result.delta.contains(SINK_1, symbol, SINK_0));
		}
		CHECK(result.delta.num_of_transitions() == nft.delta.num_of_transitions() + 4 + 2 * symbols.size());
		CHECK(are_equivalent(nft, result));
	}

	SECTION("complete transducer is not modified") {
		nft.levels.num_of_levels = 2;
		nft.levels.set({0, 1});
		nft.initial = {0};
		nft.final = {0};
		for (const Symbol symbol : symbols) {
			nft.delta.add(0, symbol, 1);
			nft.delta.add(1, symbol, 0);
		}
		nft.delta.add(1, EPSILON, 0);

		result = nft;
		CHECK(!result.make_complete(alphabet.get()));
		CHECK(result.delta.num_of_transitions() == nft.delta.num_of_transitions());
		CHECK(result.delta[0] == nft.delta[0]);
		CHECK(result.delta[1] == nft.delta[1]);
	}
}

TEST_CASE("mata::nft::revert()") { // {{{
	Nft aut(9);

	SECTION("empty automaton") {
		Nft result = revert(aut);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial.empty());
		REQUIRE(result.final.empty());
	}

	SECTION("no-transition automaton") {
		aut.initial.insert(1);
		aut.initial.insert(3);

		aut.final.insert(2);
		aut.final.insert(5);

		Nft result = revert(aut);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial[2]);
		REQUIRE(result.initial[5]);
		REQUIRE(result.final[1]);
		REQUIRE(result.final[3]);
	}

	SECTION("one-transition automaton") {
		aut.initial.insert(1);
		aut.final.insert(2);
		aut.delta.add(1, 'a', 2);

		Nft result = revert(aut);

		REQUIRE(result.initial[2]);
		REQUIRE(result.final[1]);
		REQUIRE(result.delta.contains(2, 'a', 1));
		REQUIRE(result.delta.num_of_transitions() == aut.delta.num_of_transitions());
	}

	SECTION("bigger automaton") {
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(7, 'a', 8);
		aut.final = {3};

		Nft result = revert(aut);
		// REQUIRE(result.final == StateSet({1, 2}));
		REQUIRE(StateSet(result.final) == StateSet({1, 2}));
		REQUIRE(result.delta.contains(2, 'a', 1));
		REQUIRE(result.delta.contains(3, 'a', 1));
		REQUIRE(result.delta.contains(4, 'b', 1));
		REQUIRE(result.delta.contains(2, 'a', 2));
		REQUIRE(result.delta.contains(3, 'a', 2));
		REQUIRE(result.delta.contains(4, 'b', 2));
		REQUIRE(result.delta.contains(4, 'b', 3));
		REQUIRE(result.delta.contains(7, 'c', 3));
		REQUIRE(result.delta.contains(2, 'b', 3));
		REQUIRE(result.delta.contains(8, 'a', 7));
		REQUIRE(StateSet(result.initial) == StateSet({3}));
	}

	SECTION("Automaton A") {
		Nft nft{11};
		FILL_WITH_AUT_A(nft);
		Nft res = revert(nft);
		CHECK(res.initial[5]);
		CHECK(res.final[1]);
		CHECK(res.final[3]);
		CHECK(res.delta.num_of_transitions() == 15);
		CHECK(res.delta.contains(5, 'a', 5));
		CHECK(res.delta.contains(5, 'a', 7));
		CHECK(res.delta.contains(9, 'a', 9));
		CHECK(res.delta.contains(9, 'c', 5));
		CHECK(res.delta.contains(9, 'b', 3));
		CHECK(res.delta.contains(7, 'a', 3));
		CHECK(res.delta.contains(7, 'a', 10));
		CHECK(res.delta.contains(7, 'b', 10));
		CHECK(res.delta.contains(7, 'c', 10));
		CHECK(res.delta.contains(7, 'b', 1));
		CHECK(res.delta.contains(3, 'a', 7));
		CHECK(res.delta.contains(3, 'c', 7));
		CHECK(res.delta.contains(3, 'a', 1));
		CHECK(res.delta.contains(1, 'b', 7));
		CHECK(res.delta.contains(10, 'a', 1));
	}

	SECTION("Automaton B") {
		Nft nft{15};
		FILL_WITH_AUT_B(nft);
		Nft res = revert(nft);
		CHECK(res.initial[2]);
		CHECK(res.initial[12]);
		CHECK(res.final[4]);
		CHECK(res.delta.num_of_transitions() == 12);
		CHECK(res.delta.contains(8, 'a', 4));
		CHECK(res.delta.contains(8, 'c', 4));
		CHECK(res.delta.contains(4, 'b', 8));
		CHECK(res.delta.contains(6, 'b', 4));
		CHECK(res.delta.contains(6, 'a', 4));
		CHECK(res.delta.contains(2, 'a', 6));
		CHECK(res.delta.contains(2, 'a', 0));
		CHECK(res.delta.contains(0, 'a', 2));
		CHECK(res.delta.contains(2, 'b', 2));
		CHECK(res.delta.contains(12, 'c', 2));
		CHECK(res.delta.contains(12, 'b', 14));
		CHECK(res.delta.contains(14, 'a', 12));
	}

	SECTION("revert preserves and maps the state levels - issue #763") {
		Nft nft = Nft::with_levels(3);
		const State q0 = nft.add_state_with_level(0);
		const State q1 = nft.add_state_with_level(0);
		nft.initial.insert(q0);
		nft.final.insert(q1);
		nft.insert_word(q0, Word{'a', 'b', 'c'}, q1);

		CHECK(nft.num_of_states() == 4);
		const State inner_level_1 = 2;
		const State inner_level_2 = 3;
		CHECK(nft.levels[inner_level_1] == 1);
		CHECK(nft.levels[inner_level_2] == 2);

		const Nft result = revert(nft);

		CHECK(result.num_of_states() == 4);
		CHECK(result.levels.size() == result.num_of_states());
		CHECK(result.levels.num_of_levels == 3);
		// Reversed tape order: a state on level l moves to level (3 - l) mod 3.
		CHECK(result.levels[q0] == 0);
		CHECK(result.levels[q1] == 0);
		CHECK(result.levels[inner_level_1] == 2);
		CHECK(result.levels[inner_level_2] == 1);
	}

	SECTION("minimize_brzozowski does not crash on a multi-level NFT - issue #763") {
		Nft nft = Nft::with_levels(3);
		const State q0 = nft.add_state_with_level(0);
		const State q1 = nft.add_state_with_level(0);
		nft.initial.insert(q0);
		nft.final.insert(q1);
		nft.insert_word(q0, Word{'a', 'b', 'c'}, q1);

		const Nft minimized = mata::nft::algorithms::minimize_brzozowski(nft);
		CHECK(minimized.num_of_states() > 0);
	}

} // }}}

TEST_CASE("mata::nft::Nft::is_deterministic()") { // {{{
	Nft aut('s' + 1);

	SECTION("(almost) empty automaton") {
		// no initial states
		REQUIRE(!aut.is_deterministic());

		// add an initial state
		aut.initial.insert('q');
		REQUIRE(aut.is_deterministic());

		// add the same initial state
		aut.initial.insert('q');
		REQUIRE(aut.is_deterministic());

		// add another initial state
		aut.initial.insert('r');
		REQUIRE(!aut.is_deterministic());

		// add a final state
		aut.final.insert('q');
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("trivial automata") {
		aut.initial.insert('q');
		aut.delta.add('q', 'a', 'r');
		REQUIRE(aut.is_deterministic());

		// unreachable states
		aut.delta.add('s', 'a', 'r');
		REQUIRE(aut.is_deterministic());

		// transitions over a different symbol
		aut.delta.add('q', 'b', 'h');
		REQUIRE(aut.is_deterministic());

		// nondeterminism
		aut.delta.add('q', 'a', 's');
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("DONT_CARE overlaps concrete symbols") {
		aut.initial = {'q'};
		aut.delta.add('q', DONT_CARE, 'r');
		REQUIRE(aut.is_deterministic());

		// Both transitions match 'a', but agree on the target.
		aut.delta.add('q', 'a', 'r');
		REQUIRE(aut.is_deterministic());

		// Both transitions match 'b' and disagree on the target.
		aut.delta.add('q', 'b', 's');
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("larger automaton 1") {
		FILL_WITH_AUT_A(aut);
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("larger automaton 2") {
		FILL_WITH_AUT_B(aut);
		REQUIRE(!aut.is_deterministic());
	}
} // }}}

TEST_CASE("mata::nft::Nft::is_complete() with DONT_CARE") {
	const OrdVector<Symbol> alphabet{'a', 'b'};
	Nft aut{Nft::with_levels(1, 2, {0})};
	aut.delta.add(0, DONT_CARE, 1);
	aut.delta.add(1, DONT_CARE, 1);

	SECTION("DONT_CARE covers every concrete alphabet symbol") { CHECK(aut.is_complete(alphabet)); }

	SECTION("EPSILON is allowed but does not affect completeness for a concrete alphabet") {
		aut.delta.add(0, EPSILON, 0);
		CHECK(aut.is_complete(alphabet));
	}

	SECTION("DONT_CARE does not cover EPSILON") {
		CHECK_FALSE(aut.is_complete(OrdVector<Symbol>{'a', EPSILON}));
		aut.delta.add(0, EPSILON, 0);
		aut.delta.add(1, EPSILON, 1);
		CHECK(aut.is_complete(OrdVector<Symbol>{'a', EPSILON}));
	}

	SECTION("unknown concrete transition symbol is rejected") {
		aut.delta.add(0, 'c', 0);
		CHECK_THROWS_WITH(
			aut.is_complete(alphabet), Catch::Matchers::ContainsSubstring("symbol that is not in the provided alphabet")
		);
	}
}

TEST_CASE("mata::nft::Nft::is_complete() with states beyond the delta size") {
	const OrdVector<Symbol> alphabet{'a'};
	Nft aut{Nft::with_levels(1, 1, {0})};

	SECTION("transition target") {
		aut.delta.add(0, 'a', 0);
		aut.delta.mutable_state_post(0) = StatePost{SymbolPost{'a', StateSet{0, 1}}};
		CHECK_FALSE(aut.is_complete(alphabet));
	}

	SECTION("initial state") {
		aut.initial = {1};
		CHECK_FALSE(aut.is_complete(alphabet));
	}
}

TEST_CASE("mata::nft::union_nondet() minimal") {
	Run one{{1, 1}, {}};
	Run zero{{0, 0}, {}};

	Nft lhs(2);
	lhs.initial.insert(0);
	lhs.delta.add(0, 0, 1);
	lhs.final.insert(1);
	CHECK(not lhs.is_in_lang(one));
	CHECK(lhs.is_in_lang(zero));

	Nft rhs(2);
	rhs.initial.insert(0);
	rhs.delta.add(0, 1, 1);
	rhs.final.insert(1);
	CHECK(rhs.is_in_lang(one));
	CHECK(not rhs.is_in_lang(zero));

	SECTION("failing minimal scenario") {
		Nft result = union_nondet(lhs, rhs);
		CHECK(result.is_in_lang(zero));
		// FIXME: Causes segfault due to UB in, most probably, `Nft::is_in_lang_by_levels()`.
		// CHECK(result.is_in_lang(one));
	}
}

TEST_CASE("mata::nft::unite_nondet_with()") {
	Nft lhs{};
	Nft rhs{};
	Nft result{};

	const auto CHECK_SHARED = [&](size_t max_word_length = std::numeric_limits<size_t>::max()) {
		// The result preserves all originally accepted words from input automata.
		for (const auto& word : lhs.get_words(max_word_length)) { CHECK(result.is_in_lang(word)); }
		for (const auto& word : rhs.get_words(max_word_length)) { CHECK(result.is_in_lang(word)); }

		// Result accepts no other words than those accepted by the input automata.
		for (const auto& word : result.get_words(max_word_length)) {
			const bool word_in_lhs_or_rhs = lhs.is_in_lang(word) || rhs.is_in_lang(word);
			CHECK(word_in_lhs_or_rhs);
		}
	};

	SECTION("empty automata") {
		lhs.unite_nondet_with(rhs);
		CHECK_SHARED();
	}

	SECTION("self union") {
		lhs.initial = {0};
		lhs.final = {1};
		lhs.insert_word(0, {'a', 'b'}, 1);
		const Nft original{lhs};

		lhs.unite_nondet_with(lhs);

		CHECK(lhs.is_identical(original));
		CHECK(lhs.levels.size() == lhs.num_of_states());
	}

	SECTION("empty right operand with allocated states") {
		lhs.initial = {0};
		lhs.final = {1};
		lhs.insert_word(0, {'a', 'b'}, 1);
		rhs = Nft{4};
		const Nft original{lhs};

		lhs.unite_nondet_with(rhs);

		CHECK(lhs.is_identical(original));
		CHECK(lhs.levels.size() == lhs.num_of_states());
	}

	SECTION("empty left operand with allocated states") {
		lhs = Nft{4};
		rhs.initial = {0};
		rhs.final = {1};
		rhs.insert_word(0, {'a', 'b'}, 1);
		auto alphabet =
			std::make_shared<AlphabetLevels>(AlphabetLevels{std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b'})});
		rhs.alphabets = alphabet;

		lhs.unite_nondet_with(rhs);

		CHECK(lhs.is_identical(rhs));
		CHECK(lhs.levels.size() == lhs.num_of_states());
		CHECK(lhs.alphabets == alphabet);
	}

	SECTION("simple NFTs") {
		lhs.initial.insert(0);
		lhs.final.insert(1);
		lhs.insert_word(0, {'a', 'b', 'c', 'd'}, 1);
		rhs.insert_word(0, {'e', 'f', 'g', 'h'}, 1);

		result = lhs;
		result.unite_nondet_with(rhs);
		CHECK_SHARED();
	}

	SECTION("NFTs with multiple initial/final states") {
		lhs.levels.num_of_levels = 3;
		lhs.initial.insert(0);
		lhs.initial.insert(1);
		lhs.final.insert(2);
		lhs.final.insert(3);
		lhs.insert_word(0, {'a', 'b', 'c'}, 2);
		lhs.insert_word(1, {'d', 'e', 'f'}, 3);

		rhs.levels.num_of_levels = 3;
		rhs.initial.insert(0);
		rhs.initial.insert(1);
		rhs.final.insert(2);
		rhs.final.insert(3);
		rhs.insert_word(0, {'g', 'h', 'i'}, 2);
		rhs.insert_word(1, {'j', 'k', 'l'}, 3);

		result = lhs;
		result.unite_nondet_with(rhs);
		CHECK_SHARED();
	}

	SECTION("NFTs with loops") {
		lhs.levels.num_of_levels = 3;
		lhs.initial.insert(0);
		lhs.final.insert(1);
		lhs.insert_word(0, {'a', 'b', 'c'}, 1);
		lhs.insert_word(1, {'d', 'e', 'f'}, 1);

		rhs.levels.num_of_levels = 3;
		rhs.initial.insert(0);
		rhs.final.insert(1);
		rhs.insert_word(0, {'g', 'h', 'i'}, 1);
		rhs.insert_word(1, {'j', 'k', 'l'}, 1);

		result = lhs;
		result.unite_nondet_with(rhs);
		CHECK_SHARED(15);
	}
}

TEST_CASE("mata::nft::remove_final()") {
	Nft aut('q' + 1);

	SECTION("Automaton B") {
		FILL_WITH_AUT_B(aut);
		CHECK(aut.final[2]);
		CHECK(aut.final[12]);
		aut.final.erase(12);
		CHECK(aut.final[2]);
		CHECK(!aut.final[12]);
	}
}

TEST_CASE("mata::nft::delta.remove()") {
	Nft aut('q' + 1);

	SECTION("Automaton B") {
		FILL_WITH_AUT_B(aut);
		aut.delta.add(1, 3, 4);
		aut.delta.add(1, 3, 5);

		SECTION("Simple remove") {
			CHECK(aut.delta.contains(1, 3, 4));
			CHECK(aut.delta.contains(1, 3, 5));
			aut.delta.remove(1, 3, 5);
			CHECK(aut.delta.contains(1, 3, 4));
			CHECK(!aut.delta.contains(1, 3, 5));
		}

		SECTION("Remove missing transition") { CHECK(!aut.delta.remove(1, 1, 5)); }

		SECTION("Remove the last state_to from targets") {
			CHECK(aut.delta.contains(6, 'a', 2));
			aut.delta.remove(6, 'a', 2);
			CHECK(!aut.delta.contains(6, 'a', 2));
			CHECK(aut.delta[6].empty());

			CHECK(aut.delta.contains(4, 'a', 8));
			CHECK(aut.delta.contains(4, 'c', 8));
			CHECK(aut.delta.contains(4, 'a', 6));
			CHECK(aut.delta.contains(4, 'b', 6));
			CHECK(aut.delta[4].size() == 3);
			aut.delta.remove(4, 'a', 6);
			CHECK(!aut.delta.contains(4, 'a', 6));
			CHECK(aut.delta.contains(4, 'b', 6));
			CHECK(aut.delta[4].size() == 3);

			aut.delta.remove(4, 'a', 8);
			CHECK(!aut.delta.contains(4, 'a', 8));
			CHECK(aut.delta.contains(4, 'c', 8));
			CHECK(aut.delta[4].size() == 2);

			aut.delta.remove(4, 'c', 8);
			CHECK(!aut.delta.contains(4, 'a', 8));
			CHECK(!aut.delta.contains(4, 'c', 8));
			CHECK(aut.delta[4].size() == 1);
		}
	}
}

TEST_CASE("mata::nft::get_trans_as_sequence(}") {
	Nft aut('q' + 1);
	std::vector<Transition> expected{};

	aut.delta.add(1, 2, 3);
	expected.emplace_back(1, 2, 3);
	aut.delta.add(1, 3, 4);
	expected.emplace_back(1, 3, 4);
	aut.delta.add(2, 3, 4);
	expected.emplace_back(2, 3, 4);

	const Delta::Transitions transitions{aut.delta.transitions()};
	REQUIRE(std::vector<Transition>{transitions.begin(), transitions.end()} == expected);
}

TEST_CASE("mata::nft::remove_epsilon()") {
	SECTION("1 tape") {
		Nft aut{20};
		FILL_WITH_AUT_A(aut);
		aut.remove_epsilon('c');
		REQUIRE(aut.delta.contains(10, 'a', 7));
		REQUIRE(aut.delta.contains(10, 'b', 7));
		REQUIRE(!aut.delta.contains(10, 'c', 7));
		REQUIRE(aut.delta.contains(7, 'a', 5));
		REQUIRE(aut.delta.contains(7, 'a', 3));
		REQUIRE(!aut.delta.contains(7, 'c', 3));
		REQUIRE(aut.delta.contains(7, 'b', 9));
		REQUIRE(aut.delta.contains(7, 'a', 7));
		REQUIRE(aut.delta.contains(5, 'a', 5));
		REQUIRE(!aut.delta.contains(5, 'c', 9));
		REQUIRE(aut.delta.contains(5, 'a', 9));
	}

	SECTION("one tape: a custom epsilon cycle shares exits and finality without dropping trailing states") {
		Nft aut{Nft::with_levels(1, 6, {0}, {2})};
		aut.delta.add(0, 'e', 1);
		aut.delta.add(1, 'e', 0);
		aut.delta.add(1, 'e', 2);
		aut.delta.add(0, 'a', 3);
		aut.delta.add(2, EPSILON, 4);

		Nft expected{Nft::with_levels(1, 6, {0}, {0, 1, 2})};
		expected.delta.add(0, 'a', 3);
		expected.delta.add(1, 'a', 3);
		for (State state{0}; state < 3; ++state) { expected.delta.add(state, EPSILON, 4); }

		CHECK(remove_epsilon(aut, 'e').is_identical(expected));
		aut.remove_epsilon('e');
		CHECK(aut.is_identical(expected));
		CHECK(aut.num_of_states() == 6);
	}

	SECTION("3 tapes") {
		Nft aut{4, {0}, {2}};
		aut.levels.num_of_levels = 3;
		aut.add_transition_by_levels(0, {'a', 'a', 'a'}, 1);
		aut.add_transition_by_levels(0, {'b', 'a', 'a'}, 3);
		aut.add_transition_by_levels(3, {'a', 'a', 'a'}, 2);
		aut.add_transition_by_levels(1, {'a', 'a', 'a'}, 2);
		aut.add_transition_by_levels(2, {'c', 'b', 'd'}, 2);
		aut.remove_epsilon('a');
		REQUIRE(aut.delta[0].size() == 2);
		CHECK(aut.delta[0].to_vector()[0].symbol == 'b');
		CHECK(aut.delta[0].to_vector()[1].symbol == 'c');
		REQUIRE(aut.delta[2].size() == 1);
		CHECK(aut.delta[0].to_vector()[1].targets == aut.delta[2].to_vector()[0].targets);
		REQUIRE(aut.delta[1].size() == 1);
		CHECK(aut.delta[1].to_vector()[0].symbol == 'c');
		CHECK(aut.delta[1].to_vector()[0].targets == aut.delta[2].to_vector()[0].targets);
		REQUIRE(aut.delta[3].size() == 1);
		CHECK(aut.delta[3].to_vector()[0].symbol == 'c');
		CHECK(aut.delta[3].to_vector()[0].targets == aut.delta[2].to_vector()[0].targets);
	}

	SECTION("issue #565") {
		Nft lhs(Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3}));
		lhs.delta.add(0, EPSILON, 1);
		lhs.delta.add(0, EPSILON, 3);
		lhs.delta.add(1, 'a', 2);
		lhs.delta.add(2, 'b', 3);

		Nft rhs(Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {0, 3}));
		rhs.delta.add(0, 'c', 1);
		rhs.delta.add(1, EPSILON, 2);
		rhs.delta.add(2, 'd', 3);

		Nft result = compose(lhs, rhs, 0, 1, false, JumpMode::RepeatSymbol);
		REQUIRE(result.is_in_lang({EPSILON, EPSILON, 'a', 'b', EPSILON}));
		result.remove_epsilon();
		REQUIRE(result.is_in_lang({EPSILON, EPSILON, 'a', 'b', EPSILON}));
	}

	SECTION("state shared by two epsilon predecessors") {
		// 0 -eps-> 2 -eps-> 4 looks like a run of its own, but state 2 is also reachable from state 1, whose run is
		// not safe. Deleting 2 -eps-> 4 used to leave state 1 with a dead end.
		Nft nft{Nft::with_levels(Levels{2, {0, 0, 1, 1, 0, 0}}, 6, {1}, {4, 5})};
		nft.delta.add(0, EPSILON, 2);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(2, EPSILON, 4);
		nft.delta.add(3, 'b', 5);

		const Nft result{remove_epsilon(nft)};
		CHECK(result.is_in_lang_by_levels({{}, {}}));
		CHECK(result.is_in_lang_by_levels({{}, {'b'}}));
		CHECK(are_equivalent(nft, result));
	}
}

TEST_CASE("Profile mata::nft::remove_epsilon()", "[.profiling]") {
	for (size_t n{}; n < 100'000; ++n) {
		Nft aut{20};
		FILL_WITH_AUT_A(aut);
		aut.remove_epsilon('c');
	}
}

TEST_CASE("mata::nft::get_num_of_trans()") {
	Nft aut{20};
	FILL_WITH_AUT_A(aut);
	REQUIRE(aut.delta.num_of_transitions() == 15);
}

TEST_CASE("mata::nft::get_one_letter_aut()") {
	Nft aut(11);
	Symbol abstract_symbol{'x'};
	FILL_WITH_AUT_A(aut);

	Nft digraph{aut.get_one_letter_aut()};

	REQUIRE(digraph.num_of_states() == aut.num_of_states());
	REQUIRE(digraph.delta.num_of_transitions() == 12);
	REQUIRE(digraph.delta.contains(1, abstract_symbol, 10));
	REQUIRE(digraph.delta.contains(10, abstract_symbol, 7));
	REQUIRE(!digraph.delta.contains(10, 'a', 7));
	REQUIRE(!digraph.delta.contains(10, 'b', 7));
	REQUIRE(!digraph.delta.contains(10, 'c', 7));
}

TEST_CASE("mata::nft::get_one_letter_aut() keeps EPSILON and unites the other symbols") {
	Nft aut{Nft::with_levels(2, 6, {0}, {5})};
	aut.levels[1] = 1;
	aut.levels[3] = 1;
	aut.delta.add(0, 'a', 3);
	aut.delta.add(0, 'b', 1);
	aut.delta.add(0, 'b', 3);
	aut.delta.add(0, 'c', 5);
	aut.delta.add(0, EPSILON, 1);
	aut.delta.add(0, EPSILON, 4);
	aut.delta.add(1, 'a', 2);
	aut.delta.add(1, 'b', 4);
	const Nft digraph{aut.get_one_letter_aut({1}, 'x')};
	REQUIRE(digraph.delta[0].size() == 2);
	CHECK(digraph.delta[0].get_successors('x') == SmallStateSet{1, 3, 5});
	CHECK(digraph.delta[0].get_successors(EPSILON) == SmallStateSet{1, 4});
	// The kept level is copied unchanged.
	CHECK(digraph.delta[1] == aut.delta[1]);
	CHECK(digraph.delta.num_of_transitions() == 7);
}

TEST_CASE("mata::nft::get_reachable_states()") {
	Nft aut{20};

	SECTION("Automaton A") {
		FILL_WITH_AUT_A(aut);
		aut.delta.remove(3, 'b', 9);
		aut.delta.remove(5, 'c', 9);
		aut.delta.remove(1, 'a', 10);

		StateSet reachable{aut.get_reachable_states()};
		CHECK(!reachable.contains(0));
		CHECK(reachable.contains(1));
		CHECK(!reachable.contains(2));
		CHECK(reachable.contains(3));
		CHECK(!reachable.contains(4));
		CHECK(reachable.contains(5));
		CHECK(!reachable.contains(6));
		CHECK(reachable.contains(7));
		CHECK(!reachable.contains(8));
		CHECK(!reachable.contains(9));
		CHECK(!reachable.contains(10));

		aut.initial.erase(1);
		aut.initial.erase(3);
		reachable = aut.get_reachable_states();
		CHECK(reachable.empty());
	}

	SECTION("Automaton B") {
		FILL_WITH_AUT_B(aut);
		aut.delta.remove(2, 'c', 12);
		aut.delta.remove(4, 'c', 8);
		aut.delta.remove(4, 'a', 8);

		auto reachable{aut.get_reachable_states()};
		CHECK(reachable.find(0) != reachable.end());
		CHECK(reachable.find(1) == reachable.end());
		CHECK(reachable.find(2) != reachable.end());
		CHECK(reachable.find(3) == reachable.end());
		CHECK(reachable.find(4) != reachable.end());
		CHECK(reachable.find(5) == reachable.end());
		CHECK(reachable.find(6) != reachable.end());
		CHECK(reachable.find(7) == reachable.end());
		CHECK(reachable.find(8) == reachable.end());
		CHECK(reachable.find(9) == reachable.end());
		CHECK(reachable.find(10) == reachable.end());
		CHECK(reachable.find(11) == reachable.end());
		CHECK(reachable.find(12) == reachable.end());
		CHECK(reachable.find(13) == reachable.end());
		CHECK(reachable.find(14) == reachable.end());

		aut.final.erase(2);
		reachable = aut.get_reachable_states();
		CHECK(reachable.size() == 4);
		CHECK(reachable.find(0) != reachable.end());
		CHECK(reachable.find(2) != reachable.end());
		CHECK(reachable.find(4) != reachable.end());
		CHECK(reachable.find(6) != reachable.end());
		CHECK(aut.get_useful_states().count() == 0);

		aut.final.insert(4);
		reachable = aut.get_reachable_states();
		CHECK(reachable.find(4) != reachable.end());
	}
}

TEST_CASE("mata::nft::trim() for profiling", "[.profiling],[trim]") {
	Nft aut{20};
	FILL_WITH_AUT_A(aut);
	aut.delta.remove(1, 'a', 10);

	for (size_t i{0}; i < 10'000; ++i) {
		Nft new_aut{aut};
		new_aut.trim();
	}
}

// TODO: make this a test for the new version
TEST_CASE("mata::nft::get_useful_states() for profiling", "[.profiling],[useful_states]") {
	Nft aut{20};
	FILL_WITH_AUT_A(aut);
	aut.delta.remove(1, 'a', 10);

	for (size_t i{0}; i < 10'000; ++i) { aut.get_useful_states(); }
}

TEST_CASE("mata::nft::trim() trivial") {
	Nft aut{1};
	aut.initial.insert(0);
	aut.final.insert(0);
	aut.trim();
}

TEST_CASE("mata::nft::trim()") {
	Nft orig_aut{20};
	FILL_WITH_AUT_A(orig_aut);
	orig_aut.delta.remove(1, 'a', 10);

	SECTION("Without state map") {
		Nft aut{orig_aut};
		aut.trim();
		CHECK(aut.initial.size() == orig_aut.initial.size());
		CHECK(aut.final.size() == orig_aut.final.size());
		CHECK(aut.num_of_states() == 4);
		for (const Word& word : get_shortest_words(orig_aut.to_nfa_copy())) { CHECK(aut.is_in_lang(Run{word, {}})); }

		aut.final.erase(2); // '2' is the new final state in the earlier trimmed automaton.
		aut.trim();
		CHECK(aut.delta.empty());
		CHECK(aut.num_of_states() == 0);
	}

	SECTION("With state map") {
		Nft aut{orig_aut};
		StateRenaming state_map{};
		aut.trim(&state_map);
		CHECK(aut.initial.size() == orig_aut.initial.size());
		CHECK(aut.final.size() == orig_aut.final.size());
		CHECK(aut.num_of_states() == 4);
		for (const Word& word : get_shortest_words(orig_aut.to_nfa_copy())) { CHECK(aut.is_in_lang(Run{word, {}})); }
		REQUIRE(state_map.size() == 4);
		CHECK(state_map.at(1) == 0);
		CHECK(state_map.at(3) == 1);
		CHECK(state_map.at(7) == 3);
		CHECK(state_map.at(5) == 2);

		aut.final.erase(2); // '2' is the new final state in the earlier trimmed automaton.
		aut.trim(&state_map);
		CHECK(aut.delta.empty());
		CHECK(aut.num_of_states() == 0);
		CHECK(state_map.empty());
	}
}

TEST_CASE("mata::nft::Nft::delta.empty()") {
	Nft aut{};

	SECTION("Empty automaton") { CHECK(aut.delta.empty()); }

	SECTION("No transitions automaton") {
		aut.add_state();
		CHECK(aut.delta.empty());
	}

	SECTION("Single state automaton with no transitions") {
		aut.add_state();
		aut.initial.insert(0);
		aut.final.insert(0);
		CHECK(aut.delta.empty());
	}

	SECTION("Single state automaton with transitions") {
		aut.add_state();
		aut.initial.insert(0);
		aut.final.insert(0);
		aut.delta.add(0, 'a', 0);
		CHECK(!aut.delta.empty());
	}

	SECTION("Single state automaton with transitions") {
		aut.add_state(1);
		aut.initial.insert(0);
		aut.final.insert(1);
		CHECK(aut.delta.empty());
	}

	SECTION("Single state automaton with transitions") {
		aut.add_state(1);
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.delta.add(0, 'a', 1);
		CHECK(!aut.delta.empty());
	}
}

TEST_CASE("mata::nft::delta.operator[]") {
	Nft aut{20};
	FILL_WITH_AUT_A(aut);
	REQUIRE(aut.delta.num_of_transitions() == 15);
	aut.delta[25];
	REQUIRE(aut.num_of_states() == 20);

	aut.delta.mutable_state_post(25);
	REQUIRE(aut.num_of_states() == 26);
	REQUIRE(aut.delta[25].empty());

	aut.delta.mutable_state_post(50);
	REQUIRE(aut.num_of_states() == 51);
	REQUIRE(aut.delta[50].empty());

	Nft aut1 = aut;
	aut1.delta.mutable_state_post(60);
	REQUIRE(aut1.num_of_states() == 61);
	REQUIRE(aut1.delta[60].empty());

	const Nft aut2 = aut;
	aut2.delta[60];
	REQUIRE(aut2.num_of_states() == 51);
	REQUIRE(aut2.delta[60].empty());
}

TEST_CASE("mata::nft::Nft::unify_(initial/final)()") {
	Nft nft{10};

	SECTION("No initial") {
		nft.unify_initial();
		CHECK(nft.num_of_states() == 10);
		CHECK(nft.initial.empty());
	}

	SECTION("initial==final unify final") {
		nft.initial.insert(0);
		nft.final.insert(0);
		nft.final.insert(1);
		nft.unify_final();
		REQUIRE(nft.num_of_states() == 11);
		CHECK(nft.final.size() == 1);
		CHECK(nft.final[10]);
		CHECK(nft.initial[10]);
	}

	SECTION("initial==final unify initial") {
		nft.initial.insert(0);
		nft.initial.insert(1);
		nft.final.insert(0);
		nft.unify_initial();
		REQUIRE(nft.num_of_states() == 11);
		CHECK(nft.initial.size() == 1);
		CHECK(nft.initial[10]);
		CHECK(nft.final[10]);
	}

	SECTION("Single initial") {
		nft.initial.insert(0);
		nft.unify_initial();
		CHECK(nft.num_of_states() == 10);
		CHECK(nft.initial.size() == 1);
		CHECK(nft.initial[0]);
	}

	SECTION("Multiple initial") {
		nft.initial.insert(0);
		nft.initial.insert(1);
		nft.unify_initial();
		CHECK(nft.num_of_states() == 11);
		CHECK(nft.initial.size() == 1);
		CHECK(nft.initial[10]);
	}

	SECTION("With transitions") {
		nft.initial.insert(0);
		nft.initial.insert(1);
		nft.delta.add(0, 'a', 3);
		nft.delta.add(1, 'b', 0);
		nft.delta.add(1, 'c', 1);
		nft.unify_initial();
		CHECK(nft.num_of_states() == 11);
		CHECK(nft.initial.size() == 1);
		CHECK(nft.initial[10]);
		CHECK(nft.delta.contains(10, 'a', 3));
		CHECK(nft.delta.contains(10, 'b', 0));
		CHECK(nft.delta.contains(10, 'c', 1));
		CHECK(nft.delta.contains(0, 'a', 3));
		CHECK(nft.delta.contains(1, 'b', 0));
		CHECK(nft.delta.contains(1, 'c', 1));
	}

	SECTION("No final") {
		nft.unify_final();
		CHECK(nft.num_of_states() == 10);
		CHECK(nft.final.empty());
	}

	SECTION("Single final") {
		nft.final.insert(0);
		nft.unify_final();
		CHECK(nft.num_of_states() == 10);
		CHECK(nft.final.size() == 1);
		CHECK(nft.final[0]);
	}

	SECTION("Multiple final") {
		nft.final.insert(0);
		nft.final.insert(1);
		nft.unify_final();
		CHECK(nft.num_of_states() == 11);
		CHECK(nft.final.size() == 1);
		CHECK(nft.final[10]);
	}

	SECTION("With transitions") {
		nft.final.insert(0);
		nft.final.insert(1);
		nft.delta.add(3, 'a', 0);
		nft.delta.add(4, 'b', 1);
		nft.delta.add(1, 'c', 1);
		nft.unify_final();
		CHECK(nft.num_of_states() == 11);
		CHECK(nft.final.size() == 1);
		CHECK(nft.final[10]);
		CHECK(nft.delta.contains(3, 'a', 10));
		CHECK(nft.delta.contains(4, 'b', 10));
		CHECK(nft.delta.contains(1, 'c', 10));
		CHECK(nft.delta.contains(3, 'a', 0));
		CHECK(nft.delta.contains(4, 'b', 1));
		CHECK(nft.delta.contains(1, 'c', 1));
	}

	SECTION("Initial states sharing symbols") {
		nft.initial.insert(0);
		nft.initial.insert(1);
		nft.delta.add(0, 'b', 5);
		nft.delta.add(0, 'a', 4);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(1, 'a', 4);
		nft.unify_initial();
		REQUIRE(nft.num_of_states() == 11);
		CHECK(nft.initial.size() == 1);
		CHECK(nft.initial[10]);
		const StatePost& new_state_post{nft.delta[10]};
		REQUIRE(new_state_post.size() == 2);
		std::vector<Symbol> new_state_symbols{};
		for (const SymbolPost& symbol_post : new_state_post) { new_state_symbols.push_back(symbol_post.symbol); }
		CHECK(new_state_symbols == std::vector<Symbol>{'a', 'b'});
		CHECK(new_state_post.get_successors('a') == StateSet{3, 4});
		CHECK(new_state_post.get_successors('b') == StateSet{5});
		CHECK(nft.levels.size() == nft.num_of_states());
		CHECK(nft.levels[10] == 0);
	}

	SECTION("Multiple final targets in a single symbol post") {
		nft.final.insert(0);
		nft.final.insert(1);
		nft.delta.add(3, 'a', 0);
		nft.delta.add(3, 'a', 1);
		nft.delta.add(3, 'a', 2);
		nft.delta.add(1, 'b', 1);
		nft.unify_final();
		REQUIRE(nft.num_of_states() == 11);
		CHECK(nft.final.size() == 1);
		CHECK(nft.final[10]);
		CHECK(nft.delta[3].get_successors('a') == StateSet{0, 1, 2, 10});
		CHECK(nft.delta[1].get_successors('b') == StateSet{1, 10});
		CHECK(nft.levels.size() == nft.num_of_states());
		CHECK(nft.levels[10] == 0);
	}

	SECTION("Forced new states without any initial and final state") {
		nft.delta.add(0, 'a', 1);
		nft.unify_initial(true);
		nft.unify_final(true);
		REQUIRE(nft.num_of_states() == 12);
		CHECK(nft.initial.size() == 1);
		CHECK(nft.initial[10]);
		CHECK(nft.final.size() == 1);
		CHECK(nft.final[11]);
		CHECK(nft.delta[10].empty());
		CHECK(nft.delta[0].get_successors('a') == StateSet{1});
		CHECK(nft.levels.size() == nft.num_of_states());
	}

	SECTION("Bug: NFT with empty string unifying initial/final repeatedly") {
		Nft aut{nfa::builder::create_from_regex("a*b*")};
		for (size_t i{0}; i < 8; ++i) {
			aut.unify_initial();
			aut.unify_final();
		}
		CHECK(true); // Check that the program does not seg fault.
	}
}

TEST_CASE("mata::nft::Nft::get_delta.epsilon_symbol_posts()") {
	Nft aut{20};
	FILL_WITH_AUT_A(aut);
	aut.delta.add(0, EPSILON, 3);
	aut.delta.add(3, EPSILON, 3);
	aut.delta.add(3, EPSILON, 4);

	auto state_eps_trans{aut.delta.epsilon_symbol_posts(0)};
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3});
	state_eps_trans = aut.delta.epsilon_symbol_posts(3);
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3, 4});

	aut.delta.add(8, 42, 3);
	aut.delta.add(8, 42, 4);
	aut.delta.add(8, 42, 6);

	state_eps_trans = aut.delta.epsilon_symbol_posts(8, 42);
	CHECK(state_eps_trans->symbol == 42);
	CHECK(state_eps_trans->targets == StateSet{3, 4, 6});

	CHECK(aut.delta.epsilon_symbol_posts(1) == aut.delta.state_post(1).end());
	CHECK(aut.delta.epsilon_symbol_posts(5) == aut.delta.state_post(5).end());
	CHECK(aut.delta.epsilon_symbol_posts(19) == aut.delta.state_post(19).end());

	StatePost state_post{aut.delta[0]};
	state_eps_trans = mata::nfa::Delta::epsilon_symbol_posts(state_post);
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3});
	state_post = aut.delta[3];
	state_eps_trans = Delta::epsilon_symbol_posts(state_post);
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3, 4});

	state_post = aut.delta.state_post(1);
	CHECK(aut.delta.epsilon_symbol_posts(state_post) == state_post.end());
	state_post = aut.delta.state_post(5);
	CHECK(aut.delta.epsilon_symbol_posts(state_post) == state_post.end());
	state_post = aut.delta.state_post(19);
	CHECK(aut.delta.epsilon_symbol_posts(state_post) == state_post.end());
}

TEST_CASE("mata::nft::Nft::delta()") { Delta delta(6); }

TEST_CASE("mata::nft::make_complement(): A segmentation fault") {
	Nft r(1);
	OnTheFlyAlphabet alph{};
	alph["a"];
	alph["b"];

	r.initial = {0};
	r.delta.add(0, 0, 0);
	REQUIRE(not r.is_complete(&alph));
	r.make_complete(&alph);
	REQUIRE(r.is_complete(&alph));
}

TEST_CASE("mata::nft:: create simple automata") {
	Nft nft{builder::create_empty_string_nft(1)};
	CHECK(nft.is_in_lang(Word{}));
	CHECK(get_word_lengths(nft.to_nfa_copy()) == std::set<std::pair<int, int>>{std::make_pair(0, 0)});

	auto alphabet = std::make_shared<OnTheFlyAlphabet>(OnTheFlyAlphabet{{"a", 0}, {"b", 1}, {"c", 2}});
	nft = builder::create_sigma_star_nft(alphabet, 1);
	CHECK(nft.is_in_lang(Word{}));
	CHECK(nft.is_in_lang({0}));
	CHECK(nft.is_in_lang({1}));
	CHECK(nft.is_in_lang({2}));
	CHECK(nft.is_in_lang({0, 1}));
	CHECK(nft.is_in_lang({1, 0}));
	CHECK(nft.is_in_lang({2, 2, 2}));
	CHECK(nft.is_in_lang({0, 1, 2, 2, 0, 1, 2, 1, 0, 0, 2, 1}));
	CHECK(!nft.is_in_lang({3}));

	// A null alphabet means no symbols, so only the empty string is accepted.
	nft = builder::create_sigma_star_nft(nullptr, 1);
	CHECK(nft.is_in_lang(Word{}));
	CHECK(!nft.is_in_lang({0}));

	// The alphabet overload has no default argument, so a call without arguments resolves to the DONT_CARE overload
	//  instead of being ambiguous.
	nft = builder::create_sigma_star_nft();
	CHECK(nft.levels.num_of_levels == DEFAULT_NUM_OF_LEVELS);
	CHECK(nft.is_in_lang({'a', 'b'}));
}

TEST_CASE("mata::nft::print_to_mata()") {
	Nft aut_big{Nft::with_levels(2, 9)};
	aut_big.initial = {1, 2};
	aut_big.delta.add(1, 'a', 2);
	aut_big.delta.add(1, 'a', 3);
	aut_big.delta.add(1, 'b', 4);
	aut_big.delta.add(2, 'a', 2);
	aut_big.delta.add(2, 'b', 2);
	aut_big.delta.add(2, 'a', 3);
	aut_big.delta.add(2, 'b', 4);
	aut_big.delta.add(3, 'b', 4);
	aut_big.delta.add(3, 'c', 7);
	aut_big.delta.add(3, 'b', 2);
	aut_big.delta.add(5, 'c', 3);
	aut_big.delta.add(7, 'a', 8);
	aut_big.final = {3};
	CHECK(are_equivalent(aut_big, nft::builder::parse_from_mata(aut_big.print_to_mata())));
}

TEST_CASE("mata::nft::print_to_mata() prints decimals to a stream set to another base") {
	Nft nft{Nft::with_levels(2, 12)};
	nft.initial = {10};
	nft.final = {11};
	nft.delta.add(10, 12, 11);
	std::ostringstream output;
	output << std::hex;
	nft.print_to_mata(output);
	CHECK(
		output.str() ==
		"@NFT-explicit\n%Alphabet-auto\n%Initial q10\n%Final q11\n%Levels q10:0 q11:0\n%LevelsNum 2\nq10 12 q11\n"
	);
	CHECK(output.str() == nft.print_to_mata());
}

TEST_CASE("mata::nft::print_to_mata() with names that need quoting (#1021)") {
	for (const std::string name :
		 {"foo bar", "#", "a|b", "(x)", "x\"y", "@at", "%p", "!", "&", "|", "a@b", "a%b", "q5", "n5", ""}) {
		// A name ending in a backslash cannot be quoted: the reader reads the closing \" as an escaped quote.
		auto alphabet{std::make_shared<OnTheFlyAlphabet>()};
		alphabet->add_new_symbol(name);
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2}, std::make_shared<AlphabetLevels>(alphabet))};
		nft.delta.add(0, alphabet->translate_symb(name), 1);
		nft.delta.add(1, alphabet->translate_symb(name), 2);
		const std::string printed{nft.print_to_mata()};

		auto read_alphabet{std::make_shared<OnTheFlyAlphabet>()};
		// The section-based construct() reads the %Levels lines, which the IntermediateAut-based one drops.
		const Nft read_back{nft::builder::construct(mata::parser::parse_mf(printed)[0], read_alphabet.get())};
		CHECK(are_equivalent(read_back, nft));
		CHECK(read_alphabet->get_symbol_map().contains(name));
	}
}

TEST_CASE("mata::nft::Nft::trim() bug") {
	Nft aut(5, {0}, {4});
	aut.delta.add(0, 122, 1);
	aut.delta.add(1, 98, 1);
	aut.delta.add(1, 122, 1);
	aut.delta.add(1, 97, 2);
	aut.delta.add(2, 122, 1);
	aut.delta.add(2, 97, 1);
	aut.delta.add(1, 97, 4);
	aut.delta.add(3, 97, 4);

	Nft aut_copy{aut};
	CHECK(are_equivalent(aut_copy.trim(), aut));
}

TEST_CASE("mata::nft::Nft::trim_reachable()") {
	// Every state is reachable; 3 -c-> 4 leads to no final state, and 4 is not final.
	Nft aut{Nft::with_levels(Levels{2, {0, 1, 0, 1, 0}}, 5, {0}, {2})};
	aut.delta.add(0, 'a', 1);
	aut.delta.add(1, 'b', 2);
	aut.delta.add(2, 'a', 3);
	aut.delta.add(0, 'c', 3);
	aut.delta.add(3, 'c', 4);
	aut.delta.add(3, 'd', 0);

	Nft expected{aut};
	StateRenaming expected_renaming{};
	expected.trim(&expected_renaming);
	StateRenaming renaming{};
	aut.trim_reachable(&renaming);
	CHECK(aut.num_of_states() == 4);
	CHECK(aut.is_identical(expected));
	CHECK(aut.levels == expected.levels);
	CHECK(renaming == expected_renaming);
}

TEST_CASE("mata::nft::get_useful_states_tarjan") {
	SECTION("Nft 1") {
		Nft aut(5, {0}, {4});
		aut.delta.add(0, 122, 1);
		aut.delta.add(1, 98, 1);
		aut.delta.add(1, 122, 1);
		aut.delta.add(1, 97, 2);
		aut.delta.add(2, 122, 1);
		aut.delta.add(2, 97, 1);
		aut.delta.add(1, 97, 4);
		aut.delta.add(3, 97, 4);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({1, 1, 1, 0, 1});
		CHECK(bv == ref);
	}

	SECTION("Empty NFT") {
		Nft aut;
		mata::BoolVector bv = aut.get_useful_states();
		CHECK(bv == mata::BoolVector({}));
	}

	SECTION("Single-state NFT") {
		Nft aut(1, {0}, {});
		mata::BoolVector bv = aut.get_useful_states();
		CHECK(bv == mata::BoolVector({0}));
	}

	SECTION("Single-state NFT acc") {
		Nft aut(1, {0}, {0});
		mata::BoolVector bv = aut.get_useful_states();
		CHECK(bv == mata::BoolVector({1}));
	}

	SECTION("Nft 2") {
		Nft aut(5, {0, 1}, {2});
		aut.delta.add(0, 122, 2);
		aut.delta.add(2, 98, 3);
		aut.delta.add(1, 98, 4);
		aut.delta.add(4, 97, 3);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({1, 0, 1, 0, 0});
		CHECK(bv == ref);
	}

	SECTION("Nft 3") {
		Nft aut(2, {0, 1}, {0, 1});
		aut.delta.add(0, 122, 0);
		aut.delta.add(1, 98, 1);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({1, 1});
		CHECK(bv == ref);
	}

	SECTION("Nft no final") {
		Nft aut(5, {0}, {});
		aut.delta.add(0, 122, 1);
		aut.delta.add(1, 98, 1);
		aut.delta.add(1, 122, 1);
		aut.delta.add(1, 97, 2);
		aut.delta.add(2, 122, 1);
		aut.delta.add(2, 97, 1);
		aut.delta.add(1, 97, 4);
		aut.delta.add(3, 97, 4);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({0, 0, 0, 0, 0});
		CHECK(bv == ref);
	}

	SECTION("more initials") {
		Nft aut(4, {0, 1, 2}, {0, 3});
		aut.delta.add(1, 48, 0);
		aut.delta.add(2, 53, 3);
		CHECK(aut.get_useful_states() == mata::BoolVector{1, 1, 1, 1});
	}
}

TEST_CASE("mata::nft::Nft::add_state()") {
	Nft nft{Nft::with_levels(4)};
	State state{nft.add_state()};
	CHECK(state == 0);
	CHECK(nft.levels[state] == 0);
	state = nft.add_state(4);
	CHECK(state == 4);
	CHECK(nft.levels[state] == 0);
	CHECK(nft.num_of_states() == 5);
	state = nft.add_state_with_level(3);
	CHECK(state == 5);
	CHECK(nft.levels[state] == 3);
	CHECK(nft.num_of_states() == 6);
	state = nft.add_state_with_level(12, 1);
	CHECK(state == 12);
	CHECK(nft.levels[state] == 1);
	CHECK(nft.num_of_states() == 13);
}

TEST_CASE("mata::nft::Nft::print_to_dot() handles DONT_CARE with a real alphabet") {
	// DONT_CARE is a sentinel symbol, not a real alphabet member, so it must be special-cased before being handed
	//  to Alphabet::reverse_translate_symbol() (mirroring how EPSILON is already special-cased), or printing throws
	//  for any alphabet that does not itself know about DONT_CARE (e.g. OnTheFlyAlphabet, EnumAlphabet).
	OnTheFlyAlphabet alphabet(std::vector<std::string>{"a", "b"});
	Delta delta;
	delta.add(0, alphabet.translate_symb("a"), 1);
	delta.add(1, DONT_CARE, 2);
	delta.add(2, EPSILON, 3);
	Nft nft(delta, {0}, {3});

	std::string dot;
	CHECK_NOTHROW(dot = nft.print_to_dot(false, false, -1, &alphabet));
	CHECK_THAT(dot, Catch::Matchers::ContainsSubstring("<dntcr>"));
	CHECK_THAT(dot, Catch::Matchers::ContainsSubstring("<eps>"));
}

TEST_CASE("mata::nft::Nft::print_to_dot() prints the edges of a state in ascending target order (#749)") {
	// Reproduces https://github.com/VeriFIT/mata/issues/749: hoisting the map grouping the symbols by target out of
	//  the per-source loop (in #915) kept its bucket count across sources, so the edges of a state printed in an
	//  order that depended on the states printed before it (state 1 printed 1 -> 14, 1 -> 2, 1 -> 1 here).
	Nft nft{15};
	for (State target{1}; target <= 14; ++target) { nft.delta.add(0, 0, target); }
	for (const State target : {1u, 2u, 14u}) { nft.delta.add(1, 0, target); }

	std::vector<std::string> edges_of_one;
	std::istringstream dot_lines{nft.print_to_dot()};
	for (std::string line; std::getline(dot_lines, line);) {
		if (line.starts_with("1 -> ")) { edges_of_one.push_back(line); }
	}
	CHECK(
		edges_of_one ==
		std::vector<std::string>{"1 -> 1 [label=\"0\"];", "1 -> 2 [label=\"0\"];", "1 -> 14 [label=\"0\"];"}
	);
}

TEST_CASE("mata::nft::Nft::add_transition() using a symbol name") {
	// 3-level NFT, source at level 0 and a pre-existing target at level 2: a jump spanning levels 0 and 1.
	Nft nft{Nft::with_levels({3, {0, 0, 2}}, 3)};
	nft.initial.insert(0);
	nft.final.insert(2);

	SECTION("per-level alphabets translating to the same symbol on every affected level create a jump transition") {
		auto a0 = std::make_shared<OnTheFlyAlphabet>();
		auto a1 = std::make_shared<OnTheFlyAlphabet>();
		auto a2 = std::make_shared<OnTheFlyAlphabet>();
		// Both a0 and a1 assign "x" the same (first, default-initial) symbol value.
		nft.alphabets =
			std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2}});

		nft.add_transition(0, "x", 2);

		CHECK(nft.num_of_states() == 3);
		CHECK(nft.delta.contains(0, a0->translate_symb("x"), 2));
		CHECK(a0->translate_symb("x") == a1->translate_symb("x"));
	}

	SECTION("per-level alphabets translating to different symbols unwind the jump into a sequence of transitions") {
		auto a0 = std::make_shared<OnTheFlyAlphabet>();
		auto a1 = std::make_shared<OnTheFlyAlphabet>(std::vector<std::string>{"y"});
		auto a2 = std::make_shared<OnTheFlyAlphabet>();
		// "x" is the first symbol on a0 (-> 0), but the second symbol on a1 (-> 1): they disagree.
		nft.alphabets =
			std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2}});

		nft.add_transition(0, "x", 2);

		REQUIRE(nft.num_of_states() == 4);
		const State inner{3};
		CHECK(nft.levels[inner] == 1);
		CHECK(nft.delta.contains(0, a0->translate_symb("x"), inner));
		CHECK(nft.delta.contains(inner, a1->translate_symb("x"), 2));
		CHECK(a0->translate_symb("x") != a1->translate_symb("x"));
	}

	SECTION("an explicit alphabet takes precedence over this->alphabets on every affected level") {
		auto a0 = std::make_shared<OnTheFlyAlphabet>();
		auto a1 = std::make_shared<OnTheFlyAlphabet>(std::vector<std::string>{"y"});
		nft.alphabets =
			std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a0}});
		OnTheFlyAlphabet override_alphabet{std::vector<std::string>{"x"}};

		nft.add_transition(0, "x", 2, &override_alphabet);

		// Using the same override_alphabet object for both affected levels always agrees, so a single jump
		//  transition is created, ignoring this->alphabets entirely.
		CHECK(nft.num_of_states() == 3);
		CHECK(nft.delta.contains(0, override_alphabet.translate_symb("x"), 2));
	}

	SECTION("adjacent levels (no jump) add a single ordinary transition") {
		OnTheFlyAlphabet alphabet{std::vector<std::string>{"x"}};
		Nft adjacent{Nft::with_levels({3, {0, 1}}, 2)};

		adjacent.add_transition(0, "x", 1, &alphabet);

		CHECK(adjacent.num_of_states() == 2);
		CHECK(adjacent.delta.contains(0, alphabet.translate_symb("x"), 1));
	}

	SECTION("throws when no alphabet is available for some affected level") {
		CHECK_THROWS_AS(nft.add_transition(0, "x", 2), std::runtime_error);
	}
}

TEST_CASE("mata::nft::symbols_match") {
	CHECK(symbols_match('a', 'a'));
	CHECK(not symbols_match('a', 'b'));
	CHECK(symbols_match(EPSILON, EPSILON));
	CHECK(not symbols_match('a', EPSILON));
	CHECK(not symbols_match(EPSILON, 'b'));
	CHECK(symbols_match(DONT_CARE, 'b'));
	CHECK(symbols_match('b', DONT_CARE));
	CHECK(not symbols_match(DONT_CARE, EPSILON));
	CHECK(not symbols_match(EPSILON, DONT_CARE));
}

TEST_CASE("mata::nft::Nft::mk_epsilon_closure() matches the shared Delta closure") {
	SECTION("an epsilon cycle terminates and closes over every state of the cycle") {
		Nft cyclic(3);
		cyclic.delta.add(0, EPSILON, 1);
		cyclic.delta.add(1, EPSILON, 2);
		cyclic.delta.add(2, EPSILON, 0);
		CHECK(cyclic.mk_epsilon_closure(StateSet{0}) == StateSet{0, 1, 2});
	}

	SECTION("a closure from several states follows every path and the cycles back into its sources") {
		// 0 has no epsilon post; 4 -> 6 -> {1, 5} -> 7 -> {3, 4}, and 3 -> 6 closes a second cycle.
		Nft paths(8);
		paths.delta.add(4, EPSILON, 6);
		paths.delta.add(6, EPSILON, 1);
		paths.delta.add(6, EPSILON, 5);
		paths.delta.add(1, EPSILON, 7);
		paths.delta.add(5, EPSILON, 7);
		paths.delta.add(7, EPSILON, 3);
		paths.delta.add(7, EPSILON, 4);
		paths.delta.add(3, EPSILON, 6);
		CHECK(paths.mk_epsilon_closure(StateSet{0, 4}) == StateSet{0, 1, 3, 4, 5, 6, 7});
	}

	SECTION("closures over several epsilon symbols") {
		Nft multi(4);
		multi.delta.add(0, EPSILON, 1);
		multi.delta.add(1, EPSILON - 1, 2);
		CHECK(multi.mk_epsilon_closure(StateSet{0}) == StateSet{0, 1});
		CHECK(multi.mk_epsilon_closure(StateSet{0}, {EPSILON, EPSILON - 1}) == StateSet{0, 1, 2});
	}

	SECTION("an empty epsilon list selects no epsilon, not the default one") {
		// The shared closure treats an empty list as the relation's own smallest epsilon; the wrapper's contract
		//  says an empty selection considers no symbols as epsilons.
		Nft with_epsilon(2);
		with_epsilon.delta.add(0, EPSILON, 1);
		CHECK(with_epsilon.mk_epsilon_closure(StateSet{0}, {}) == StateSet{0});
		CHECK(with_epsilon.mk_epsilon_closure(StateSet{0}, std::vector<Symbol>{}) == StateSet{0});

		Nft without_epsilon(2);
		without_epsilon.delta.add(0, 'a', 1);
		CHECK(without_epsilon.mk_epsilon_closure(StateSet{0}, {}) == StateSet{0});
		CHECK(without_epsilon.mk_epsilon_closure(StateSet{}, {}) == StateSet{});
	}
}

TEST_CASE("mata::nft::Nft::post() reuses a workspace across steps") {
	// 0 -eps-> 1 -a-> 2 -eps-> 3, 3 -eps-> 1 (a cycle back into the closure) and 3 -a-> 4.
	Nft aut(5);
	aut.delta.add(0, EPSILON, 1);
	aut.delta.add(1, 'a', 2);
	aut.delta.add(2, EPSILON, 3);
	aut.delta.add(3, EPSILON, 1);
	aut.delta.add(3, 'a', 4);

	SECTION("the workspace overload matches the overload without one") {
		PostWorkspace workspace{};
		CHECK(
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::BeforeAndAfter, workspace) ==
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::BeforeAndAfter)
		);
		CHECK(
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::Before, workspace) ==
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::Before)
		);
		CHECK(
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::After, workspace) ==
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::After)
		);
		CHECK(
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::None, workspace) ==
			aut.post(StateSet{0}, 'a', EpsilonClosureOpt::None)
		);
		CHECK(
			aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::BeforeAndAfter, workspace) ==
			aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::BeforeAndAfter)
		);
	}

	SECTION("chained steps over one workspace stay correct when the input aliases the previous result") {
		// The aliased input was the crash of #1159's fix: gathered is cleared while being read.
		PostWorkspace workspace{};
		StateSet current{0};
		current = aut.post(current, 'a', EpsilonClosureOpt::Before, workspace);
		CHECK(current == StateSet{2});
		current = aut.post(current, 'a', EpsilonClosureOpt::Before, workspace);
		CHECK(current == StateSet{2, 4});
	}

	SECTION("the closure reuses the workspace buffers and stays correct after a previous larger closure") {
		// The first closure is much larger than the second one, so the second call must shrink the buffers.
		PostWorkspace workspace{};
		CHECK(aut.mk_epsilon_closure(StateSet{0, 2}, {EPSILON}, workspace) == StateSet{0, 1, 2, 3});
		CHECK(aut.mk_epsilon_closure(StateSet{4}, {EPSILON}, workspace) == StateSet{4});
		CHECK(aut.mk_epsilon_closure(StateSet{2}, {EPSILON}, workspace) == StateSet{1, 2, 3});
	}
}
