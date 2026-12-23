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

TEST_CASE("mata::nft::minimize() for profiling", "[.profiling],[minimize]") {
	Nft aut(4);
	Nft result;

	aut.initial.insert(0);
	aut.final.insert(3);
	aut.delta.add(0, 46, 0);
	aut.delta.add(0, 47, 0);
	aut.delta.add(0, 58, 0);
	aut.delta.add(0, 58, 1);
	aut.delta.add(0, 64, 0);
	aut.delta.add(0, 64, 0);
	aut.delta.add(0, 82, 0);
	aut.delta.add(0, 92, 0);
	aut.delta.add(0, 98, 0);
	aut.delta.add(0, 100, 0);
	aut.delta.add(0, 103, 0);
	aut.delta.add(0, 109, 0);
	aut.delta.add(0, 110, 0);
	aut.delta.add(0, 111, 0);
	aut.delta.add(0, 114, 0);
	aut.delta.add(1, 47, 2);
	aut.delta.add(2, 47, 3);
	aut.delta.add(3, 46, 3);
	aut.delta.add(3, 47, 3);
	aut.delta.add(3, 58, 3);
	aut.delta.add(3, 64, 3);
	aut.delta.add(3, 82, 3);
	aut.delta.add(3, 92, 3);
	aut.delta.add(3, 98, 3);
	aut.delta.add(3, 100, 3);
	aut.delta.add(3, 103, 3);
	aut.delta.add(3, 109, 3);
	aut.delta.add(3, 110, 3);
	aut.delta.add(3, 111, 3);
	aut.delta.add(3, 114, 3);
	minimize(&result, aut);
}

TEST_CASE("mata::nft::minimize()", "[minimize]") {
	SECTION("Equivalent branches merge") {
		Nft aut{Nft::with_levels(2, 1, {0}, {0})};
		aut.insert_word(0, {'a', 'x'}, 0);
		aut.insert_word(0, {'b', 'x'}, 0);
		aut.insert_word(0, {'a', 'x'}, 0);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.is_deterministic());
		CHECK(minimized.num_of_states() == 2);
		CHECK(minimized.levels.num_of_levels == 2);
	}

	SECTION("Nondeterminism is resolved") {
		Nft aut{Nft::with_levels(2, 2, {0}, {1})};
		aut.insert_word(0, {'a', 'x'}, 1);
		aut.insert_word(0, {'a', 'y'}, 1);
		aut.insert_word(0, {'a', 'x', 'b', 'z'}, 1);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.is_deterministic());
		CHECK(minimized.num_of_states() == 5);
		CHECK(minimized.is_in_lang_by_levels({{'a', 'b'}, {'x', 'z'}}));
		CHECK_FALSE(minimized.is_in_lang_by_levels({{'a', 'b'}, {'y', 'z'}}));
	}

	SECTION("Jumps are read by the jump mode") {
		// (aaa)* and (b c c)* interleaved: a jump over a whole round, and a jump over the last two levels.
		Nft aut{Nft::with_levels(3, 1, {0}, {0})};
		const State middle{aut.add_state_with_level(1)};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', middle);
		aut.delta.add(middle, 'c', 0);
		const Nft repeated{minimize(aut, JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(repeated, aut, JumpMode::RepeatSymbol));
		CHECK_FALSE(repeated.contains_jump_transitions());
		CHECK(repeated.num_of_states() == 5);
		CHECK(repeated.is_in_lang_by_levels({{'b', 'a'}, {'c', 'a'}, {'c', 'a'}}));
		const Nft appended{minimize(aut, JumpMode::AppendDontCares)};
		CHECK(are_equivalent(appended, aut, JumpMode::AppendDontCares));
		CHECK_FALSE(appended.contains_jump_transitions());
		// After "a DONT_CARE" and "b c", only DONT_CARE completes the round.
		CHECK(appended.num_of_states() == 4);
	}

	SECTION("EPSILON is a literal symbol") {
		Nft aut{Nft::with_levels(2, 1, {0}, {0})};
		aut.insert_word(0, {'a', EPSILON}, 0);
		aut.insert_word(0, {EPSILON, 'a'}, 0);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.num_of_states() == 3);
		CHECK(minimized.is_in_lang_by_levels({{'a'}, {'a'}}));
		CHECK(minimized.is_in_lang_by_levels({{'a'}, {}}));
		CHECK_FALSE(minimized.is_in_lang_by_levels({{'b'}, {}}));
	}

	SECTION("Empty language") {
		Nft aut{Nft::with_levels(3, 1, {0}, {})};
		aut.insert_word(0, {'a', 'b', 'c'}, 0);
		const Nft minimized{minimize(aut)};
		CHECK(minimized.is_lang_empty());
		CHECK(minimized.num_of_states() == 1);
		CHECK(minimized.levels.num_of_levels == 3);
	}

	SECTION("One level, with the alphabets kept") {
		Nft aut{Nft::with_levels(1, 3, {0}, {1, 2})};
		aut.alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{std::make_shared<IntAlphabet>()});
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(2, 'b', 2);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.num_of_states() == 2);
		CHECK(minimized.alphabets == aut.alphabets);
	}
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

TEST_CASE("mata::nft::is_universal()") {
	// One level: the sections are NFA examples, which a transducer of more levels would read as jumps.
	Nft aut{Nft::with_levels(1, 6)};
	Run cex;
	ParameterMap params;

	const std::unordered_set<std::string> algorithms = {
		// "naive", // FIXME(nft): Uncomment when naive algorithm is implemented for NFTs.
		"antichains",
	};

	SECTION("empty automaton, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("empty automaton accepting epsilon, empty alphabet") {
		OnTheFlyAlphabet alph{};
		aut.initial = {1};
		aut.final = {1};

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
			REQUIRE(cex.word.empty());
		}
	}

	SECTION("empty automaton accepting epsilon") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a"}};
		aut.initial = {1};
		aut.final = {1};

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(!is_univ);
			const bool cex_word_is_a_or_b = cex.word == Word{alph["a"]} || cex.word == Word{alph["b"]};
			REQUIRE(cex_word_is_a_or_b);
		}
	}

	SECTION("automaton for a*b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("automaton for a* + b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(2, alph["b"], 2);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("automaton for (a + b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1};
		aut.final = {1};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(1, alph["b"], 1);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("automaton for eps + (a+b) + (a+b)(a+b)(a* + b*)") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1};
		aut.final = {1, 2, 3, 4, 5};

		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(1, alph["b"], 2);
		aut.delta.add(2, alph["a"], 3);
		aut.delta.add(2, alph["b"], 3);

		aut.delta.add(3, alph["a"], 4);
		aut.delta.add(4, alph["a"], 4);

		aut.delta.add(3, alph["b"], 5);
		aut.delta.add(5, alph["b"], 5);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(!is_univ);

			REQUIRE(cex.word.size() == 4);
			for (size_t i = 0; i < 4; ++i) {
				const bool cex_word_char_is_a_or_b = cex.word[i] == alph["a"] || cex.word[i] == alph["b"];
				REQUIRE(cex_word_char_is_a_or_b);
			}
			REQUIRE(cex.word[2] != cex.word[3]);
		}
	}

	SECTION("automaton for epsilon + a(a + b)* + b(a + b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 3};
		aut.final = {1, 2, 4};

		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);
		aut.delta.add(3, alph["b"], 4);
		aut.delta.add(4, alph["a"], 4);
		aut.delta.add(4, alph["b"], 4);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("example from Abdulla et al. TACAS'10") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2, 3};

		aut.delta.add(1, alph["b"], 1);
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(1, alph["b"], 4);
		aut.delta.add(2, alph["b"], 2);
		aut.delta.add(2, alph["a"], 3);
		aut.delta.add(3, alph["b"], 3);
		aut.delta.add(3, alph["a"], 1);
		aut.delta.add(4, alph["b"], 2);
		aut.delta.add(4, alph["b"], 3);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("subsumption-pruning in processed") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a"}};
		aut.initial = {1, 2};
		aut.final = {1};

		aut.delta.add(1, alph["a"], 1);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			aut.is_universal(alph, params), Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			aut.is_universal(alph, params), Catch::Matchers::ContainsSubstring("received an unknown value")
		);
	}
} // }}}

TEST_CASE("mata::nft::is_universal() over long jumps") {
	constexpr size_t num_of_levels{256};
	const EnumAlphabet alphabet{'a', 'b'};
	const ParameterMap params{{"algorithm", "antichains"}};
	Run cex{};

	SECTION("a DONT_CARE jump over the whole round") {
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0}}, 1, {0}, {0})};
		aut.delta.add(0, DONT_CARE, 0);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("jumps over the whole round repeating one symbol") {
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0}}, 1, {0}, {0})};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 0);
		CHECK_FALSE(aut.is_universal(alphabet, &cex, params));
		CHECK(cex.word.size() == num_of_levels);
		CHECK_FALSE(aut.is_in_lang(cex.word));
	}

	SECTION("jumps of different lengths") {
		// 0 -DONT_CARE-> 1 -x-> 0 for x = a, b, and 0 -a-> 0, from level 0 to level 100 and the end of the round.
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0, 100}}, 2, {0}, {0})};
		aut.delta.add(0, DONT_CARE, 1);
		aut.delta.add(0, 'a', 0);
		aut.delta.add(1, 'a', 0);
		aut.delta.add(1, 'b', 0);
		CHECK_FALSE(aut.is_universal(alphabet, &cex, params));
		CHECK(cex.word.size() % num_of_levels == 0);
		CHECK_FALSE(aut.is_in_lang(cex.word));

		aut.delta.add(1, DONT_CARE, 0);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("the alphabet of DONT_CARE alone reads any symbol") {
		// A jump over the whole round repeating 'a', which the DONT_CARE letter matches on every level.
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0}}, 1, {0}, {0})};
		aut.delta.add(0, 'a', 0);
		CHECK(aut.is_universal(EnumAlphabet{DONT_CARE}, params));
	}
}

TEST_CASE("mata::nft::is_universal() bounds level indexes and queued history") {
	const EnumAlphabet alphabet{'a'};
	const ParameterMap params{{"algorithm", "antichains"}};

	SECTION("only reached levels allocate antichains") {
		Nft aut{Nft::with_levels(100'000, 1, {0}, {0})};
		aut.delta.add(0, 'a', 0);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("completed suffixes leave the pending index") {
		constexpr State last{63};
		Nft aut{Nft::with_levels(1, last + 1)};
		for (State state{0}; state <= last; ++state) {
			aut.initial.insert(state);
			aut.final.insert(state);
			if (state < last) { aut.delta.add(state, 'a', state + 1); }
		}
		aut.delta.add(last, 'a', last);
		aut.delta.add(last, DONT_CARE, last);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("non-jump completed suffixes leave the worklist") {
		constexpr State last{63};
		Nft aut{Nft::with_levels(1, last + 1)};
		for (State state{0}; state <= last; ++state) {
			aut.initial.insert(state);
			aut.final.insert(state);
			if (state < last) { aut.delta.add(state, 'a', state + 1); }
		}
		aut.delta.add(last, 'a', last);
		CHECK(aut.is_universal(alphabet, params));
	}
}

TEST_CASE("mata::nft::is_included()") { // {{{
	Nft smaller(10);
	Nft bigger(16);
	Run cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
	};

	SECTION("{} <= {}, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);
		}
	}

	SECTION("{} <= {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		bigger.initial = {1};
		bigger.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(!is_incl);
		}
	}

	SECTION("{epsilon} <= {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};
		bigger.initial = {11};
		bigger.final = {11};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);
		}
	}

	SECTION("{epsilon} !<= {}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);

			REQUIRE(!is_incl);
			REQUIRE(cex.word.empty());

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(cex.word.empty());
			REQUIRE(is_incl);
		}
	}

	SECTION("a* + b* <= (a+b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1, 2};
		smaller.final = {1, 2};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(2, alph["b"], 2);

		bigger.initial = {11};
		bigger.final = {11};
		bigger.delta.add(11, alph["a"], 11);
		bigger.delta.add(11, alph["b"], 11);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(is_incl);

			is_incl = is_included(bigger, smaller, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(!is_incl);
		}
	}

	SECTION("(a+b)* !<= a* + b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1};
		smaller.final = {1};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(1, alph["b"], 1);

		bigger.initial = {11, 12};
		bigger.final = {11, 12};
		bigger.delta.add(11, alph["a"], 11);
		bigger.delta.add(12, alph["b"], 12);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);

			REQUIRE(!is_incl);
			REQUIRE(smaller.is_in_lang(cex.word));
			REQUIRE(!bigger.is_in_lang(cex.word));

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(is_incl);
		}
	}

	SECTION("(a+b)* !<= eps + (a+b) + (a+b)(a+b)(a* + b*)") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1};
		smaller.final = {1};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(1, alph["b"], 1);

		bigger.initial = {11};
		bigger.final = {11, 12, 13, 14, 15};

		bigger.delta.add(11, alph["a"], 12);
		bigger.delta.add(11, alph["b"], 12);
		bigger.delta.add(12, alph["a"], 13);
		bigger.delta.add(12, alph["b"], 13);

		bigger.delta.add(13, alph["a"], 14);
		bigger.delta.add(14, alph["a"], 14);

		bigger.delta.add(13, alph["b"], 15);
		bigger.delta.add(15, alph["b"], 15);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(!is_incl);

			// See the previous section: the counterexample is an NFT word of algorithm-dependent length.
			REQUIRE(smaller.is_in_lang(cex.word));
			REQUIRE(!bigger.is_in_lang(cex.word));
			for (const Symbol symbol : cex.word) {
				const bool cex_word_char_is_a_or_b = symbol == alph["a"] || symbol == alph["b"];
				REQUIRE(cex_word_char_is_a_or_b);
			}

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(is_incl);
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_NOTHROW(is_included(smaller, bigger, &alph));
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_NOTHROW(is_included(smaller, bigger, &alph));
	}
} // }}}

TEST_CASE("mata::nft::is_included() and are_equivalent() with a jump over 2^32 - 1 levels") {
	// The lazy exploration of jumps must not allocate per level of a jump the search does not read: no final state is
	//  reachable here, so it reads none.
	Nft nft{Nft::with_levels(std::numeric_limits<Level>::max())};
	nft.add_state_with_level(0);
	nft.add_state_with_level(0);
	nft.initial.insert(0);
	nft.delta.add(0, DONT_CARE, 1);
	nft.delta.add(1, 0, 0);
	CHECK(is_included(nft, nft));
	CHECK(are_equivalent(nft, nft));
}

TEST_CASE("mata::nft::are_equivalent") {
	Nft smaller(10);
	Nft bigger(16);
	Word cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
	};

	SECTION("{} == {}, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger));

			CHECK(are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller));
		}
	}

	SECTION("{} == {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		bigger.initial = {1};
		bigger.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(!are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("{epsilon} == {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};
		bigger.initial = {11};
		bigger.final = {11};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger));

			CHECK(are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller));
		}
	}

	SECTION("a* + b* == (a+b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1, 2};
		smaller.final = {1, 2};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(2, alph["b"], 2);

		bigger.initial = {11};
		bigger.final = {11};
		bigger.delta.add(11, alph["a"], 11);
		bigger.delta.add(11, alph["b"], 11);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			// TODO:what about we test the plumbing versions primarily?
			//  Debugging with the dispatcher is annoying.

			CHECK(!are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("a* != (a|b)*, was throwing exception") {
		Nft aut{nfa::builder::create_from_regex("a*")};
		Nft aut2{nfa::builder::create_from_regex("(a|b)*")};
		CHECK(!are_equivalent(aut, aut2));
	}

	SECTION("(a+b)* !<= eps + (a+b) + (a+b)(a+b)(a* + b*)") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1};
		smaller.final = {1};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(1, alph["b"], 1);

		bigger.initial = {11};
		bigger.final = {11, 12, 13, 14, 15};

		bigger.delta.add(11, alph["a"], 12);
		bigger.delta.add(11, alph["b"], 12);
		bigger.delta.add(12, alph["a"], 13);
		bigger.delta.add(12, alph["b"], 13);

		bigger.delta.add(13, alph["a"], 14);
		bigger.delta.add(14, alph["a"], 14);

		bigger.delta.add(13, alph["b"], 15);
		bigger.delta.add(15, alph["b"], 15);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(!are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_NOTHROW(are_equivalent(smaller, bigger));
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_NOTHROW(are_equivalent(smaller, bigger));
	}

	SECTION("naive equivalence keeps EPSILON as a per-level letter") {
		Nft nft{Nft::with_levels(2, 2, {0}, {1})};
		nft.insert_word(0, {'a', EPSILON}, 1);
		params["algorithm"] = "naive";
		CHECK(are_equivalent(nft, nft, JumpMode::RepeatSymbol, params));
		// `a` on the input tape with nothing on the output differs from the reverse; eliminating EPSILON from the
		//  unwound automata would read both as the single word `a`.
		Nft reversed{Nft::with_levels(2, 2, {0}, {1})};
		reversed.insert_word(0, {EPSILON, 'a'}, 1);
		CHECK(!are_equivalent(nft, reversed, JumpMode::RepeatSymbol, params));
	}
}

TEST_CASE("mata::nft comparison keeps wildcard-only languages non-empty") {
	// With no concrete letter, create_alphabet() is empty because DONT_CARE is no letter. The comparison still has to
	//  read the wildcard as matching the one-symbol words over any concrete letter, not drop its transitions.
	const Nft empty{Nft::with_levels(1, 2, {0}, {1})};
	const Nft wildcard = [] {
		Nft nft{Nft::with_levels(1, 2, {0}, {1})};
		nft.delta.add(0, DONT_CARE, 1);
		return nft;
	}();

	const Alphabet* const no_alphabet{nullptr};
	for (const char* const algorithm : {"naive", "antichains"}) {
		const ParameterMap params{{"algorithm", algorithm}};
		CHECK(!are_equivalent(wildcard, empty, no_alphabet, JumpMode::RepeatSymbol, params));
		CHECK(!is_included(wildcard, empty, no_alphabet, JumpMode::RepeatSymbol, params));
		CHECK(is_included(empty, wildcard, no_alphabet, JumpMode::RepeatSymbol, params));
	}
	CHECK(!are_equivalent(wildcard, empty));
	CHECK(!is_included(wildcard, empty));
	CHECK(is_included(empty, wildcard));
}

TEST_CASE("mata::nft naive inclusion keeps EPSILON among its complement symbols") {
	// The round 5 then EPSILON on two levels: EPSILON never appears in create_alphabet(), so the complement must get
	//  it explicitly, or the naive inclusion can miss the round entirely.
	const Nft ear{[&] {
		Nft nft{Nft::with_levels(2, 3, {0}, {2})};
		nft.levels.set({0, 1, 0});
		nft.delta.add(0, 5, 1);
		nft.delta.add(1, EPSILON, 2);
		return nft;
	}()};
	const Nft empty{Nft::with_levels(2, 3, {0}, {2})};
	for (const char* const algorithm : {"naive", "antichains"}) {
		const ParameterMap params{{"algorithm", algorithm}};
		CHECK(!is_included(ear, empty, nullptr, JumpMode::RepeatSymbol, params));
		CHECK(is_included(empty, ear, nullptr, JumpMode::RepeatSymbol, params));
		CHECK(!are_equivalent(ear, empty, nullptr, JumpMode::RepeatSymbol, params));
	}
	CHECK(!is_included(ear, empty));
	CHECK(!are_equivalent(ear, empty));
}

TEST_CASE("mata::nft naive inclusion reconstructs the counterexample in the smaller NFT") {
	const Nft smaller{[&] {
		Nft nft{Nft::with_levels(2, 4, {1}, {3})};
		nft.levels.set({0, 0, 1, 0});
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, 'a', 3);
		return nft;
	}()};
	const Nft empty{Nft::with_levels(2, 4, {0}, {3})};
	Run cex;
	REQUIRE_FALSE(algorithms::is_included_naive(smaller, empty, nullptr, &cex));
	CHECK(cex.path == std::vector<State>{1, 2, 3});
	CHECK(cex.word == Word{EPSILON, 'a'});
	CHECK(smaller.is_in_lang(cex));
	CHECK(!empty.is_in_lang(cex));
	const auto [word, found]{smaller.get_word_for_path(cex)};
	REQUIRE(found);
	CHECK(word.word == cex.word);
}

TEST_CASE("mata::nft naive inclusion preserves a separating witness label") {
	for (const State initial : {State{0}, State{2}}) {
		INFO("smaller initial state " << initial);
		Nft smaller{Nft::with_levels(1, 4, {initial}, {initial + 1})};
		smaller.delta.add(initial, 'a', initial + 1);
		smaller.delta.add(initial, 'b', initial + 1);
		Nft bigger{Nft::with_levels(1, 2, {0}, {1})};
		bigger.delta.add(0, 'a', 1);

		Run cex;
		REQUIRE_FALSE(algorithms::is_included_naive(smaller, bigger, nullptr, &cex));
		CHECK(cex.path == std::vector<State>{initial, initial + 1});
		CHECK(cex.word == Word{'b'});
		CHECK(smaller.is_in_lang(cex));
		CHECK(!bigger.is_in_lang(cex));
	}
}

TEST_CASE("mata::nft naive inclusion validates a counterexample without enumerating EPSILON jump outcomes") {
	// Replaying EPSILON^30 in the bigger by membership would explore all 2^30 consume-or-skip outcomes of its EPSILON
	//  jump into a dead sink.
	constexpr size_t num_of_levels{30};
	Nft smaller{Nft::with_levels(num_of_levels, num_of_levels + 1, {0}, {num_of_levels})};
	std::vector<State> path{0};
	for (State state{0}; state < num_of_levels; ++state) {
		smaller.levels[state] = static_cast<Level>(state);
		smaller.delta.add(state, EPSILON, state + 1);
		path.push_back(state + 1);
	}
	Nft bigger{Nft::with_levels(num_of_levels, 3, {0}, {2})};
	bigger.delta.add(0, EPSILON, 1);
	bigger.delta.add(0, 'a', 2);

	Run cex;
	REQUIRE_FALSE(algorithms::is_included_naive(smaller, bigger, nullptr, &cex));
	CHECK(cex.path == path);
	CHECK(cex.word == Word(num_of_levels, EPSILON));
}

TEST_CASE("mata::nft naive inclusion keeps DONT_CARE distinct from a synthesized EPSILON") {
	// The bigger transducer carries a DONT_CARE letter and one unreachable EPSILON loop; with EPSILON added to the
	//  complement alphabet, make_complete() would synthesize an EPSILON move on every state that misses it. The
	//  intersection's wildcard loop must not then overlap DONT_CARE against that synthetic EPSILON (the contract is
	//  DONT_CARE = every non-EPSILON symbol). Naive inclusion falls back to antichains here, since its lazy
	//  unwinding matches DONT_CARE against concrete symbols only. Without that fallthrough the self-inclusion is
	//  false. `compose_general_reference()` keeps the opposite semantics on purpose: its self-loop padding
	//  requires DONT_CARE to also match EPSILON, so naive cannot globally forbid the overlap.
	Nft t = Nft::with_levels(1, 3, {0}, {1});
	t.delta.add(0, DONT_CARE, 1);
	t.delta.add(2, EPSILON, 2);
	CHECK(algorithms::is_included_naive(t, t));
	CHECK(algorithms::is_included_antichains(t, t));
	// An explicit EPSILON round still must not match a DONT_CARE wildcard.
	const Nft eps{Nft::with_levels(1, 3, {0}, {1})};
	const Nft wc{Nft::with_levels(1, 3, {0}, {1})};
	const Nft eps_with{[&] {
		Nft nft{eps};
		nft.delta.add(0, EPSILON, 1);
		return nft;
	}()};
	const Nft wc_with{[&] {
		Nft nft{wc};
		nft.delta.add(0, DONT_CARE, 1);
		return nft;
	}()};
	CHECK(!is_included(eps_with, wc_with));
	CHECK(is_included(wc_with, wc_with));
	CHECK(!is_included(eps_with, wc_with, nullptr, JumpMode::RepeatSymbol, {{"algorithm", "naive"}}));
}

TEST_CASE("mata::nft naive inclusion complements AppendDontCares jumps with their padding intact") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft bigger{Nft::with_levels({2, {0, 0}}, 2, {0}, {1})};
	bigger.delta.add(0, 'a', 1);
	Nft smaller{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	smaller.delta.add(0, 'a', 1);
	smaller.delta.add(1, 'b', 2);

	const auto included = [&](const Nft& rhs) {
		return algorithms::is_included_naive(smaller, rhs, nullptr, nullptr, jump_mode);
	};
	REQUIRE(included(bigger.unwind_jumps({DONT_CARE}, jump_mode)));
	CHECK(included(bigger));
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

TEST_CASE("mata::nft::Levels") {
	Levels levels{};

	SECTION("empty") { CHECK(levels.count(3) == 0); }

	SECTION("construction") {
		levels = Levels{1};
		CHECK(levels.num_of_levels == 1);
		CHECK(levels.empty());
	}

	SECTION("construction 2") {
		levels = Levels{1, 2};
		CHECK(levels.num_of_levels == 1);
		CHECK(levels.size() == 2);
		CHECK(std::ranges::all_of(levels, [](const Level level) { return level == DEFAULT_LEVEL; }));
	}

	SECTION("construction 3") {
		levels = Levels{3, {2}};
		CHECK(levels.num_of_levels == 3);
		CHECK(levels.size() == 1);
		CHECK(levels == std::vector<Level>{2});
		CHECK(levels != Levels{2});
	}

	SECTION("construction 4") {
		levels = {3, 2};
		CHECK(levels.num_of_levels == 4);
		CHECK(levels.size() == 2);
		CHECK(levels == std::vector<Level>{3, 2});
		CHECK(levels != Levels{3, {2}});
	}

	SECTION("existing") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		CHECK(levels.count(0) == 3);
		CHECK(levels.count(1) == 2);
		CHECK(levels.count(2) == 1);
		CHECK(levels.count(4) == 1);
	}

	SECTION("non-existing") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		CHECK(levels.count(3) == 0);
		CHECK(levels.count(5) == 0);
	}

	SECTION("mata::nft::Levels::get_levels_of()") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		StateSet states = {0, 2, 4, 5};
		std::vector<Level> expected_levels = {1, 1, 4, 2};
		CHECK(levels.get_levels_of(states) == expected_levels);
	}

	SECTION("mata::nft::Levels::get_minimal_next_level_of()") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		StateSet states = {0, 1, 4, 5};
		CHECK(levels.get_minimal_next_level_of(states) == 1);
		states.erase(0);
		CHECK(levels.get_minimal_next_level_of(states) == 2);
		states.erase(5);
		CHECK(levels.get_minimal_next_level_of(states) == 4);
		states.erase(4);
		CHECK(levels.get_minimal_next_level_of(states) == 0);
	}

	SECTION("operator=(std::vector<Level>) and set(std::vector<Level>) behaviour") {
		levels = {1, 0, 1};
		levels.num_of_levels = 12;
		levels.set(std::vector<Level>{5, 6, 7});
		CHECK(levels.num_of_levels == 12);
		levels = std::vector<Level>{2, 2, 1};
		CHECK(levels.num_of_levels == 3);
		CHECK(levels == std::vector<Level>{2, 2, 1});
	}
}

TEST_CASE("mata::nft::Nft::invert_levels()") {
	SECTION("Simple 2 level tests") {
		SECTION("Linear") {
			Nft aut(3);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.levels = {2, {0, 1, 0}};
			aut.delta.add(0, 'a', 1);
			aut.delta.add(0, 'b', 1);
			aut.delta.add(1, 'c', 2);
			aut.delta.add(1, 'd', 2);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, 'd', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(1, 'b', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Diamond") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(0, 'b', 2);
			aut.delta.add(1, 'c', 3);
			aut.delta.add(2, 'd', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(4);
			expected.initial.insert(0);
			expected.final.insert(3);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 1, 0});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, 'd', 2);
			expected.delta.add(1, 'a', 3);
			expected.delta.add(2, 'b', 3);

			CHECK(aut_new.num_of_states() <= 4);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Branching") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(1, 'c', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(6);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.final.insert(5);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 1, 0, 0, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(0, 'c', 2);
			expected.delta.add(1, 'a', 3);
			expected.delta.add(2, 'a', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}
	}

	SECTION("jump_mode == RepeatSymbol") {
		SECTION("empty automaton") {
			Nft aut;
			Nft aut_new = invert_levels(aut);
			CHECK(aut_new.num_of_states() == 0);
			CHECK(are_equivalent(aut, aut_new));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("no transition only states") {
			Nft aut(3);
			aut.initial.insert(1);
			aut.final.insert(2);
			aut.levels = {2, {1, 0, 0}};
			Nft aut_new = invert_levels(aut);
			CHECK(aut_new.is_lang_empty());
			CHECK(aut_new.delta.num_of_transitions() == 0);
			CHECK(are_equivalent(aut, aut_new));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear - 2 levels") {
			Nft aut(3);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 2);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear 2 - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(3, 'd', 4);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear + long jump - 3 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(4);
			expected.initial.insert(0);
			expected.final.insert(3);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 2, 0});
			expected.delta.add(0, 'd', 3);
			expected.delta.add(0, 'c', 1);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'a', 3);

			CHECK(aut_new.num_of_states() <= 4);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear + long jump 2 - 4 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 4;
			aut.levels.set({0, 1, 3, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 2);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 4;
			expected.levels.set({0, 1, 3, 1, 0});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'a', 4);
			expected.delta.add(0, 'c', 3);
			expected.delta.add(3, 'd', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 5);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Complex - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(1, 'd', 4);
			aut.delta.add(2, 'c', 1);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(3, 'g', 4);
			aut.delta.add(4, 'f', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(9);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.final.insert(6);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 1, 1, 0, 1, 1});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(0, 'd', 8);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(2, 'g', 4);
			expected.delta.add(2, 'd', 5);
			expected.delta.add(3, 'c', 2);
			expected.delta.add(4, 'e', 6);
			expected.delta.add(5, 'c', 6);
			expected.delta.add(6, 'g', 7);
			expected.delta.add(7, 'f', 6);
			expected.delta.add(8, 'a', 6);

			CHECK(aut_new.num_of_states() <= 9);
			CHECK(aut_new.delta.num_of_transitions() <= 12);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Complex 2 - 3 levels") {
			Nft aut(6);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.final.insert(4);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0, 0, 2});
			aut.delta.add(0, 'a', 3);
			aut.delta.add(0, 'b', 2);
			aut.delta.add(0, 'c', 1);
			aut.delta.add(1, 'd', 2);
			aut.delta.add(1, 'f', 3);
			aut.delta.add(1, 'h', 4);
			aut.delta.add(1, 'i', 5);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(2, 'g', 4);
			aut.delta.add(5, 'j', 4);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(13);
			expected.initial.insert(0);
			expected.final.insert(10);
			expected.final.insert(11);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 1, 2, 2, 2, 1, 2, 1, 2, 0, 0, 1});
			expected.delta.add(0, 'a', 10);
			expected.delta.add(0, 'e', 1);
			expected.delta.add(0, 'e', 2);
			expected.delta.add(0, 'f', 4);
			expected.delta.add(0, 'h', 5);
			expected.delta.add(0, 'g', 6);
			expected.delta.add(0, 'j', 8);
			expected.delta.add(0, 'g', 12);
			expected.delta.add(1, 'b', 10);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 10);
			expected.delta.add(4, 'c', 10);
			expected.delta.add(5, 'c', 11);
			expected.delta.add(6, 'd', 7);
			expected.delta.add(7, 'c', 11);
			expected.delta.add(8, 'i', 9);
			expected.delta.add(9, 'c', 11);
			expected.delta.add(12, 'b', 11);

			CHECK(aut_new.num_of_states() <= 13);
			CHECK(aut_new.delta.num_of_transitions() <= 18);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}
	}

	SECTION("jump mode == AppendDontCares") {
		SECTION("empty automaton") {
			Nft aut;
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);
			CHECK(aut_new.num_of_states() == 0);
			CHECK(are_equivalent(aut, aut_new, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("no transition only states") {
			Nft aut(3);
			aut.initial.insert(1);
			aut.final.insert(2);
			aut.levels = {2, {1, 0, 0}};
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);
			CHECK(aut_new.is_lang_empty());
			CHECK(aut_new.delta.num_of_transitions() == 0);
			CHECK(are_equivalent(aut, aut_new, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear - 2 levels") {
			Nft aut(3);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.levels = {2, {0, 1, 0}};
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels = {2, {0, 1, 0}};
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 2);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear 2 - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(3, 'd', 4);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear + long jump - 4 levels, multiple symbols") {
			Nft aut(2);
			aut.initial.insert(0);
			aut.final.insert(1);
			aut.levels.num_of_levels = 4;
			aut.levels.set({0, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(0, 'b', 1);
			aut.delta.add(0, 'c', 1);
			aut.delta.add(0, 'd', 1);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels.num_of_levels = 4;
			expected.levels.set({0, 3, 0});
			expected.delta.add(0, DONT_CARE, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(1, 'c', 2);
			expected.delta.add(1, 'd', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 5);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear + long jump - 3 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 3);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(3);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 2, 0, 2});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, DONT_CARE, 4);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'a', 3);
			expected.delta.add(4, 'd', 3);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 5);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear + long jump 2 - 4 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 4;
			aut.levels.set({0, 1, 3, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 2);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(7);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 4;
			expected.levels.set({0, 1, 2, 3, 0, 1, 3});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, 'c', 5);
			expected.delta.add(1, DONT_CARE, 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'a', 4);
			expected.delta.add(5, DONT_CARE, 6);
			expected.delta.add(6, 'd', 4);

			CHECK(aut_new.num_of_states() <= 7);
			CHECK(aut_new.delta.num_of_transitions() <= 7);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Complex - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(1, 'd', 4);
			aut.delta.add(2, 'c', 1);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(3, 'g', 4);
			aut.delta.add(4, 'f', 3);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(9);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.final.insert(6);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 1, 1, 0, 1, 1});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(0, 'd', 8);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(2, 'g', 4);
			expected.delta.add(2, 'd', 5);
			expected.delta.add(3, 'c', 2);
			expected.delta.add(4, 'e', 6);
			expected.delta.add(5, 'c', 6);
			expected.delta.add(6, 'g', 7);
			expected.delta.add(7, 'f', 6);
			expected.delta.add(8, 'a', 6);

			CHECK(aut_new.num_of_states() <= 9);
			CHECK(aut_new.delta.num_of_transitions() <= 12);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Complex 2 - 3 levels") {
			Nft aut(6);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.final.insert(4);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0, 0, 2});
			aut.delta.add(0, 'a', 3);
			aut.delta.add(0, 'b', 2);
			aut.delta.add(0, 'c', 1);
			aut.delta.add(1, 'd', 2);
			aut.delta.add(1, 'f', 3);
			aut.delta.add(1, 'h', 4);
			aut.delta.add(1, 'i', 5);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(2, 'g', 4);
			aut.delta.add(5, 'j', 4);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(18);
			expected.initial.insert(0);
			expected.final.insert(10);
			expected.final.insert(11);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 1, 2, 2, 2, 1, 2, 1, 2, 0, 0, 1, 2, 2, 1, 1, 2});
			expected.delta.add(0, 'e', 1);
			expected.delta.add(0, 'e', 2);
			expected.delta.add(0, 'g', 6);
			expected.delta.add(0, 'j', 8);
			expected.delta.add(0, 'g', 12);
			expected.delta.add(0, DONT_CARE, 13);
			expected.delta.add(0, DONT_CARE, 15);
			expected.delta.add(0, DONT_CARE, 16);
			expected.delta.add(1, DONT_CARE, 14);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 10);
			expected.delta.add(4, 'c', 10);
			expected.delta.add(5, 'c', 11);
			expected.delta.add(6, 'd', 7);
			expected.delta.add(7, 'c', 11);
			expected.delta.add(8, 'i', 9);
			expected.delta.add(9, 'c', 11);
			expected.delta.add(12, DONT_CARE, 17);
			expected.delta.add(13, 'a', 10);
			expected.delta.add(14, 'b', 10);
			expected.delta.add(15, 'f', 4);
			expected.delta.add(16, 'h', 5);
			expected.delta.add(17, 'b', 11);

			CHECK(aut_new.num_of_states() <= 18);
			CHECK(aut_new.delta.num_of_transitions() <= 23);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}
	}

	SECTION("branching tails do not share an inverted inner state") {
		// h -a-> p, p -b-> q1, p -b-> q2, q1 -c-> t1, q2 -d-> t2. Only (a, b, c) reaches t1, so the inverted
		//  transducer must read (c, b, a) into t1 and must not read (d, b, a) into it. One inverted state per
		//  inner state would merge the two copies of p and accept the spurious tuple.
		Nft aut(6);
		aut.levels = {3, {0, 1, 2, 2, 0, 0}};
		aut.initial.insert(0);
		aut.final.insert(4);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(1, 'b', 3);
		aut.delta.add(2, 'c', 4);
		aut.delta.add(3, 'd', 5);
		Nft aut_new = invert_levels(aut);

		CHECK(aut_new.is_in_lang({Word{'c', 'b', 'a'}}));
		CHECK(!aut_new.is_in_lang({Word{'d', 'b', 'a'}}));
		CHECK(are_equivalent(invert_levels(aut_new), aut));
	}

	SECTION("layered diamond is inverted at the size of the input") {
		// One head, two states on each of the k-1 inner levels fully connected to the next level, one tail:
		//  2^(k-1) head -> tail paths, but a single (head, tail) context, so the result must stay input-sized.
		constexpr size_t num_of_levels{8};
		Nft aut{};
		aut.levels.num_of_levels = num_of_levels;
		const State head{aut.add_state_with_level(0)};
		aut.initial.insert(head);
		std::vector<std::vector<State>> layers(num_of_levels);
		for (size_t level{1}; level < num_of_levels; ++level) {
			layers[level].push_back(aut.add_state_with_level(static_cast<Level>(level)));
			layers[level].push_back(aut.add_state_with_level(static_cast<Level>(level)));
		}
		const State tail{aut.add_state_with_level(0)};
		aut.final.insert(tail);
		for (const State target : layers[1]) { aut.delta.add(head, 'a', target); }
		for (size_t level{1}; level + 1 < num_of_levels; ++level) {
			for (const State source : layers[level]) {
				for (const State target : layers[level + 1]) {
					aut.delta.add(source, static_cast<Symbol>('a' + level), target);
				}
			}
		}
		for (const State source : layers[num_of_levels - 1]) {
			aut.delta.add(source, static_cast<Symbol>('a' + num_of_levels - 1), tail);
		}
		Nft aut_new = invert_levels(aut);

		CHECK(aut_new.num_of_states() == aut.num_of_states());
		CHECK(aut_new.delta.num_of_transitions() == aut.delta.num_of_transitions());
		CHECK(are_equivalent(invert_levels(aut_new), aut));
	}

	SECTION("a cycle through inner states is rejected") {
		// h -a-> s, s -b-> s, s -c-> t: the self-loop makes the number of head -> tail paths infinite.
		Nft aut(3);
		aut.levels = {2, {0, 1, 0}};
		aut.initial.insert(0);
		aut.final.insert(2);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(1, 'c', 2);

		CHECK_THROWS_AS(invert_levels(aut), std::invalid_argument);
		CHECK_THROWS_AS(invert_levels(aut, JumpMode::AppendDontCares), std::invalid_argument);
	}
}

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
		aut.delta.mutable_state_post(0).find('a')->targets.insert(1);
		CHECK_FALSE(aut.is_complete(alphabet));
	}

	SECTION("initial state") {
		aut.initial = {1};
		CHECK_FALSE(aut.is_complete(alphabet));
	}
}

TEST_CASE("mata::nft::Nft::is_in_lang[_prefix][_by_levels]()") {
	Nft nft{Nft::with_levels(3)};
	auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b', 'c', 'd', 'e'});

	SECTION("empty automaton") {
		CHECK(nft.is_lang_empty());
		CHECK(not nft.is_in_lang(Word{}));
		CHECK(not nft.is_in_lang(Word{'a', 'b', 'c'}));
		CHECK(not nft.is_in_lang_prefix(Word{'a', 'a', 'c'}));
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'a'}, {'a'}}));
		CHECK(not nft.is_in_lang_prefix_by_levels({{'a'}, {'a'}, {'a'}}));
		CHECK_THROWS_AS(nft.is_in_lang(Word{'a'}), std::invalid_argument);
		CHECK_THROWS_AS(nft.is_in_lang_prefix(Word{'a'}), std::invalid_argument);
		CHECK_THROWS_AS(nft.is_in_lang_by_levels({{'a'}}), std::invalid_argument);
		CHECK_THROWS_AS(nft.is_in_lang_prefix_by_levels({{'a'}}), std::invalid_argument);
	}

	SECTION("simple automaton") {
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(1, DONT_CARE, 2);
		nft.delta.add(1, DONT_CARE, 3);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(3, 'd', 0);
		nft.delta.add(1, 'e', 3);
		nft.delta.add(3, EPSILON, 0);
		CHECK(not nft.is_lang_empty());
		CHECK(nft.is_in_lang({'a', 'b', 'c'}));
		CHECK(nft.is_in_lang_by_levels({{'a'}, {'b'}, {'c'}}));
		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'a'}, {'e', 'b'}, {'e', 'c'}}));

		CHECK(nft.is_in_lang({'a', 'b', 'c', 'a', 'e', 'e'}, true));
		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', 'a', 'b', 'c'}, true));

		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', EPSILON, EPSILON, EPSILON, 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang(Word{DONT_CARE, DONT_CARE, 'c', DONT_CARE, 'b', DONT_CARE}));
		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', DONT_CARE, DONT_CARE, 'c', 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang(Word{DONT_CARE, EPSILON, EPSILON, DONT_CARE, DONT_CARE, 'c', 'a', DONT_CARE, DONT_CARE}));
		CHECK(nft.is_in_lang(Word{'a', EPSILON, 'c', 'a', EPSILON, EPSILON, 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang(Word{'a', DONT_CARE, 'c', 'a', DONT_CARE, DONT_CARE, 'a', 'b', 'c'}));

		CHECK_THROWS_AS(nft.is_in_lang_prefix(Word{'a', 'b'}), std::invalid_argument);
	}

	SECTION("epsilon cycle") {
		// The epsilon cycle 0 -> 1 -> 2 -> 0 reads nothing, so the dedicated JumpMode::RepeatSymbol worklist, which
		//  makes progress only by reading, cannot terminate on this automaton: every query has to declare the cycle
		//  (the last argument) to be answered by the general post()-based algorithm instead.
		constexpr bool HAS_EPSILON_CYCLES{true};
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, EPSILON, 0);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);

		CHECK(nft.is_in_lang_by_levels({{'a'}, {'b'}, {'c'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(nft.is_in_lang(Word{'a', 'b', 'c'}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(nft.is_in_lang_prefix_by_levels({{'a'}, {'b'}, {'c'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		// The rejecting answers are the ones that have to exhaust the whole search space with the cycle in it.
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'b'}, {'d'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'b'}, {}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{}, {}, {}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_prefix_by_levels({{'a'}, {'b'}, {'d'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		// Going around the cycle up to state 2 reads nothing, so 'c' alone is read on the last level.
		CHECK(nft.is_in_lang_prefix_by_levels({{'a'}, {'d'}, {'c'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));

		// The automaton has no jump transitions, so every jump mode must give the same answers.
		for (const std::vector<Word>& level_words : std::vector<std::vector<Word>>{
				 {{'a'}, {'b'}, {'c'}}, {{'a'}, {'b'}, {'d'}}, {{'a'}, {'d'}, {'c'}}, {{'a'}, {'b'}, {}}, {{}, {}, {}}
			 }) {
			for (const bool match_prefix : {false, true}) {
				CHECK(
					nft.is_in_lang_by_levels(level_words, match_prefix, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES) ==
					nft.is_in_lang_by_levels(level_words, match_prefix, JumpMode::AppendDontCares, HAS_EPSILON_CYCLES)
				);
			}
		}
	}

	SECTION("epsilon self-loop") {
		constexpr bool HAS_EPSILON_CYCLES{true};
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.delta.add(0, EPSILON, 0); // The shortest cycle there is, and it reads nothing.
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);

		CHECK(nft.is_in_lang_by_levels({{'a'}, {'b'}, {'c'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'b'}, {'d'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{}, {}, {}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_prefix_by_levels({{'d'}, {'b'}, {'c'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
	}

	SECTION("ambiguous symbol-cycle membership") {
		nft = Nft::with_levels(2);
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 1);
		nft.initial.insert(0);
		nft.final.insert(0);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'a', 0);
		nft.delta.add(2, 'a', 0);

		// Each round of a's can take either branch, so an unbounded search expands 2^64 configurations
		// before it rejects the word. The expansion bound must fall back before then.
		std::vector<Word> rejecting_word(2, Word(64, 'a'));
		rejecting_word[0].push_back('b');
		rejecting_word[1].push_back('b');
		for (const bool match_prefix : {false, true}) {
			// The initial state is final, so the empty prefix is accepted.
			const bool expected{match_prefix};
			CHECK(nft.is_in_lang_by_levels(rejecting_word, match_prefix, JumpMode::AppendDontCares, true) == expected);
			for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::NoJump}) {
				CHECK(nft.is_in_lang_by_levels(rejecting_word, match_prefix, mode, false) == expected);
				CHECK(nft.is_in_lang_by_levels(rejecting_word, match_prefix, mode, true) == expected);
			}
		}
		// A DONT_CARE input matches ordinary symbol transitions too, including these two all-'a' branches.
		for (Word& word : rejecting_word) { word.back() = DONT_CARE; }
		CHECK(nft.is_in_lang_by_levels(rejecting_word));
		for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::NoJump}) {
			CHECK(nft.is_in_lang_by_levels(rejecting_word, false, mode, false));
		}
	}
}

TEST_CASE("mata::nft::Nft::read_word[_by_levels]()") {
	Nft nft{Nft::with_levels(3)};

	SECTION("empty automaton") {
		CHECK(nft.read_word(Word{}).empty());
		CHECK(nft.read_word(Word{'a', 'b', 'c'}).empty());
		CHECK(nft.read_word_by_levels({{'a'}, {'a'}, {'a'}}).empty());
		CHECK_THROWS_AS(nft.read_word_by_levels({{'a'}}), std::invalid_argument);
	}

	SECTION("simple automaton") {
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.add_state_with_level(4, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.final.insert(4);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(1, 'e', 4);
		nft.delta.add(3, 'a', 1); // Single-level-step loop back for a second round (no jump, no epsilon).

		CHECK(nft.read_word(Word{'a', 'b', 'c'}) == StateSet{3});
		CHECK(nft.read_word_by_levels({{'a'}, {'b'}, {'c'}}) == StateSet{3});
		CHECK(nft.read_word(Word{'a', 'b', 'd'}).empty());
		CHECK(nft.read_word_by_levels({{'a'}, {'b'}, {'d'}}).empty());
		// The jump transition 1 -e-> 4 spans levels 1 and 2 (target is level 0), repeating 'e' on both
		// (JumpMode::RepeatSymbol), so the word on level 2 must also supply a matching 'e'. This forces the fast
		// (single-step) path to abort mid-search and fall back to the general post()-based algorithm.
		CHECK(nft.read_word_by_levels({{'a'}, {'e'}, {'e'}}) == StateSet{4});
		CHECK(nft.read_word_by_levels({{'a'}, {'e'}, {}}).empty());

		// Looping back through the single-level-step chain 3 -a-> 1 and reading a second round.
		CHECK(nft.read_word(Word{'a', 'b', 'c', 'a', 'b', 'c'}) == StateSet{3});
		CHECK(nft.read_word_by_levels({{'a', 'a'}, {'b', 'b'}, {'c', 'c'}}) == StateSet{3});

		CHECK_THROWS_AS(nft.read_word(Word{'a', 'b'}), std::invalid_argument); // Not a multiple of num_of_levels.
		CHECK_THROWS_AS(nft.read_word_by_levels({{'a'}, {'b'}}), std::invalid_argument);
	}

	SECTION("epsilon transition out of the final reached state") {
		// The general post()-based algorithm epsilon-closes past a fully-consumed zero-level state by default
		// (epsilon_closure_after). This exercises that the fast (single-step) path correctly detects it cannot do
		// this itself and falls back, instead of returning a result that is silently missing state 4.
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.add_state_with_level(4, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.final.insert(4);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(3, EPSILON, 4);

		CHECK(nft.read_word(Word{'a', 'b', 'c'}) == StateSet{3, 4});
		CHECK(nft.read_word_by_levels({{'a'}, {'b'}, {'c'}}) == StateSet{3, 4});
	}

	SECTION("epsilon transition out of an initial state, empty word") {
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 0);
		nft.initial.insert(0);
		nft.final.insert(1);
		nft.delta.add(0, EPSILON, 1);

		CHECK(nft.read_word(Word{}) == StateSet{0, 1});
		CHECK(nft.read_word_by_levels({{}, {}, {}}) == StateSet{0, 1});
	}

	SECTION("large frontiers around the deduplication cutoff match post()") {
		for (const State num_targets : {State{31}, State{32}, State{33}}) {
			Nft large{Nft::with_levels(1, num_targets + 2, {0, 1})};
			for (const State source : {State{0}, State{1}}) {
				for (State target{2}; target < num_targets + 2; ++target) { large.delta.add(source, 'a', target); }
			}
			INFO("targets per source " << num_targets);
			CHECK(
				large.read_word_by_levels({{'a'}}) ==
				large.post(StateSet{large.initial.begin(), large.initial.end()}, 'a')
			);
		}
	}

	SECTION("strictly increasing large frontiers match post()") {
		constexpr State num_targets{40};
		Nft large{Nft::with_levels(1, num_targets + 1, {0})};
		for (State target{1}; target <= num_targets; ++target) { large.delta.add(0, 'a', target); }
		CHECK(
			large.read_word_by_levels({{'a'}}) == large.post(StateSet{large.initial.begin(), large.initial.end()}, 'a')
		);
	}

	SECTION("large DONT_CARE frontiers match post()") {
		constexpr State num_targets{40};
		Nft large{Nft::with_levels(1, num_targets + 2, {0, 1})};
		for (const State source : {State{0}, State{1}}) {
			for (State target{2}; target < num_targets + 2; ++target) {
				large.delta.add(source, 'a', target);
				large.delta.add(source, 'b', target);
			}
		}
		large.delta.add(0, DONT_CARE, 2);
		CHECK(
			large.read_word_by_levels({{DONT_CARE}}) ==
			large.post(StateSet{large.initial.begin(), large.initial.end()}, DONT_CARE)
		);
	}

	SECTION("sparse large frontiers match post()") {
		constexpr State num_targets{32};
		constexpr State target_stride{256};
		Nft large{Nft::with_levels(1, 2 + num_targets * target_stride, {0, 1})};
		for (const State source : {State{0}, State{1}}) {
			for (State i{0}; i < num_targets; ++i) { large.delta.add(source, 'a', 2 + i * target_stride); }
		}
		CHECK(
			large.read_word_by_levels({{'a'}}) == large.post(StateSet{large.initial.begin(), large.initial.end()}, 'a')
		);
	}
}

TEST_CASE("mata::nft::fw-direct-simulation()") { // {{{
	Nft aut;

	SECTION("empty automaton") {
		Simlib::Util::BinaryRelation result = compute_relation(aut);

		REQUIRE(result.size() == 0);
	}

	aut.add_state(8);
	SECTION("no-transition automaton") {
		aut.initial.insert(1);
		aut.initial.insert(3);

		aut.final.insert(2);
		aut.final.insert(5);

		Simlib::Util::BinaryRelation result = compute_relation(aut);
		REQUIRE(result.get(1, 3));
		REQUIRE(result.get(2, 5));
		REQUIRE(!result.get(5, 1));
		REQUIRE(!result.get(2, 3));
	}

	SECTION("small automaton") {
		aut.initial.insert(1);
		aut.final.insert(2);
		aut.delta.add(1, 'a', 4);
		aut.delta.add(4, 'b', 5);
		aut.delta.add(2, 'b', 5);
		aut.delta.add(1, 'b', 4);

		Simlib::Util::BinaryRelation result = compute_relation(aut);
		REQUIRE(result.get(4, 1));
		REQUIRE(!result.get(2, 5));
	}

	Nft aut_big(9);

	SECTION("bigger automaton") {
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

		Simlib::Util::BinaryRelation result = compute_relation(aut_big);
		REQUIRE(result.get(1, 2));
		REQUIRE(!result.get(2, 1));
		REQUIRE(!result.get(3, 1));
		REQUIRE(!result.get(3, 2));
		REQUIRE(result.get(4, 1));
		REQUIRE(result.get(4, 2));
		REQUIRE(result.get(4, 5));
		REQUIRE(!result.get(5, 2));
		REQUIRE(!result.get(5, 1));
		REQUIRE(result.get(7, 1));
		REQUIRE(result.get(7, 2));
		REQUIRE(result.get(8, 1));
		REQUIRE(result.get(8, 2));
		REQUIRE(result.get(8, 5));
	}

	SECTION("more than one level") {
		aut.add_state_with_level(0, 0);
		aut.add_state_with_level(1, 0);
		aut.add_state_with_level(2, 1);
		aut.add_state_with_level(3, 0);

		aut.initial.insert(0);
		aut.final.insert(3);

		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(2, 'a', 3);

		Simlib::Util::BinaryRelation sim_for_nfa = mata::nfa::algorithms::compute_relation(aut.to_nfa_copy());
		Simlib::Util::BinaryRelation sim_for_nft = compute_relation(aut);

		CHECK(sim_for_nfa.get(0, 0));
		CHECK(!sim_for_nfa.get(0, 1));
		CHECK(!sim_for_nfa.get(0, 2));
		CHECK(!sim_for_nfa.get(0, 3));
		CHECK(!sim_for_nfa.get(1, 0));
		CHECK(sim_for_nfa.get(1, 1));
		CHECK(sim_for_nfa.get(1, 2));
		CHECK(!sim_for_nfa.get(1, 3));
		CHECK(!sim_for_nfa.get(2, 0));
		CHECK(sim_for_nfa.get(2, 1));
		CHECK(sim_for_nfa.get(2, 2));
		CHECK(!sim_for_nfa.get(2, 3));
		CHECK(!sim_for_nfa.get(3, 0));
		CHECK(!sim_for_nfa.get(3, 1));
		CHECK(!sim_for_nfa.get(3, 2));
		CHECK(sim_for_nfa.get(3, 3));

		CHECK(sim_for_nft.get(0, 0));
		CHECK(!sim_for_nft.get(0, 1));
		CHECK(!sim_for_nft.get(0, 2));
		CHECK(!sim_for_nft.get(0, 3));
		CHECK(!sim_for_nft.get(1, 0));
		CHECK(sim_for_nft.get(1, 1));
		CHECK(!sim_for_nft.get(1, 2));
		CHECK(!sim_for_nft.get(1, 3));
		CHECK(!sim_for_nft.get(2, 0));
		CHECK(!sim_for_nft.get(2, 1));
		CHECK(sim_for_nft.get(2, 2));
		CHECK(!sim_for_nft.get(2, 3));
		CHECK(!sim_for_nft.get(3, 0));
		CHECK(!sim_for_nft.get(3, 1));
		CHECK(!sim_for_nft.get(3, 2));
		CHECK(sim_for_nft.get(3, 3));
	}

	// The level and final constraints used to be self-loops over `max_used_symbol + 1` and
	//  `max_used_symbol + 2 + level`. EPSILON is the largest `Symbol`, so an NFT that uses it made
	//  those markers wrap onto the real symbols 0, 1, 2, ... and states on different levels became
	//  indistinguishable from each other.
	SECTION("EPSILON in the delta does not relate states on different levels - issue #727") {
		Nft nft{Nft::with_levels(2, 3)};
		nft.levels[0] = 0;
		nft.levels[1] = 1;
		nft.levels[2] = 0;
		nft.initial.insert(0);
		nft.delta.add(2, EPSILON, 2); // Makes EPSILON the largest used symbol.
		nft.delta.add(0, 2, 0); // Symbol 2 is what the old level marker of level 0 wrapped onto.
		nft.delta.add(1, 1, 1); // Symbol 1 is what the old level marker of level 1 wrapped onto.
		REQUIRE(nft.delta.get_max_symbol() == EPSILON);

		const Simlib::Util::BinaryRelation relation{
			algorithms::compute_relation(nft, ParameterMap{{"relation", "simulation"}, {"direction", "forward"}})
		};
		CHECK(!relation.get(0, 1));
		CHECK(!relation.get(1, 0));
		CHECK(!relation.get(1, 2));
		CHECK(!relation.get(2, 1));

		// States 0 and 1 used to simulate each other, so the reduction merged two levels into one.
		const Nft reduced{reduce(nft, nullptr, ParameterMap{{"algorithm", "simulation"}})};
		CHECK(reduced.num_of_states() == 3);
		CHECK(reduced.levels.num_of_levels == 2);
	}
} // }}

TEST_CASE("mata::nft::reduce_size_by_simulation()") {
	Nft aut;
	StateRenaming state_renaming;

	SECTION("empty automaton") {
		Nft result = reduce(aut, &state_renaming);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial.empty());
		REQUIRE(result.final.empty());
	}

	SECTION("simple automaton") {
		aut.add_state(2);
		aut.initial.insert(1);

		aut.final.insert(2);
		Nft result = reduce(aut, &state_renaming);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial[state_renaming[1]]);
		REQUIRE(result.final[state_renaming[2]]);
		REQUIRE(result.num_of_states() == 2);
		REQUIRE(state_renaming[1] == state_renaming[0]);
		REQUIRE(state_renaming[2] != state_renaming[0]);
	}

	SECTION("big automaton") {
		aut.add_state(9);
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'b', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(5, 'c', 3);
		aut.delta.add(7, 'a', 8);
		aut.delta.add(9, 'b', 2);
		aut.delta.add(9, 'c', 0);
		aut.delta.add(0, 'a', 4);
		aut.final = {3, 9};

		Nft result = reduce(aut, &state_renaming);

		REQUIRE(result.num_of_states() == 6);
		REQUIRE(result.initial[state_renaming[1]]);
		REQUIRE(result.initial[state_renaming[2]]);
		REQUIRE(result.delta.contains(state_renaming[9], 'c', state_renaming[0]));
		REQUIRE(result.delta.contains(state_renaming[9], 'c', state_renaming[7]));
		REQUIRE(result.delta.contains(state_renaming[3], 'c', state_renaming[0]));
		REQUIRE(result.delta.contains(state_renaming[0], 'a', state_renaming[8]));
		REQUIRE(result.delta.contains(state_renaming[7], 'a', state_renaming[4]));
		REQUIRE(result.delta.contains(state_renaming[1], 'a', state_renaming[3]));
		REQUIRE(!result.delta.contains(state_renaming[3], 'b', state_renaming[4]));
		REQUIRE(result.delta.contains(state_renaming[2], 'a', state_renaming[2]));
		REQUIRE(result.final[state_renaming[9]]);
		REQUIRE(result.final[state_renaming[3]]);

		result = reduce(aut.trim(), &state_renaming);
		CHECK(result.num_of_states() == 3);
		CHECK(result.initial == SparseSet<State>{0, 1});
		CHECK(result.final == SparseSet<State>{2});
		CHECK(result.delta.num_of_transitions() == 6);
		CHECK(result.delta.contains(state_renaming[0], 'a', state_renaming[2]));
		CHECK(result.delta.contains(state_renaming[0], 'a', state_renaming[1]));
		CHECK(result.delta.contains(state_renaming[1], 'a', state_renaming[1]));
		CHECK(result.delta.contains(state_renaming[1], 'b', state_renaming[1]));
		CHECK(result.delta.contains(state_renaming[1], 'a', state_renaming[2]));
		CHECK(result.delta.contains(state_renaming[2], 'b', state_renaming[1]));
	}

	SECTION("no transitions from non-final state") {
		aut.delta.add(0, 'a', 1);
		aut.initial = {0};
		Nft result = reduce(aut.trim(), &state_renaming);
		CHECK(are_equivalent(result, aut));
	}

	SECTION("multiple tapes") {
		aut.add_state_with_level(0, 0);
		aut.add_state_with_level(1, 0);
		aut.initial = {0};
		aut.final = {1};
		aut.add_transition_by_levels(0, {'a', 'a'}, 1);
		aut.add_transition_by_levels(0, {'a', 'a'}, 1);
		aut.add_transition_by_levels(0, {'a', 'a'}, 1);
		REQUIRE(aut.num_of_states() == 5);
		Nft result = reduce(aut, &state_renaming);
		CHECK(are_equivalent(result, aut));
		REQUIRE(result.num_of_states() == 3);
		REQUIRE(state_renaming.size() == 5);
		State middle_state = state_renaming.at(2);
		CHECK(middle_state == state_renaming.at(3));
		CHECK(middle_state == state_renaming.at(4));
		CHECK(result.delta.contains(state_renaming.at(0), 'a', middle_state));
		CHECK(result.delta.contains(middle_state, 'a', state_renaming.at(1)));
		REQUIRE(result.levels.num_of_levels == 2);
		CHECK(result.levels[state_renaming.at(0)] == 0);
		CHECK(result.levels[state_renaming.at(1)] == 0);
		CHECK(result.levels[middle_state] == 1);
	}

	SECTION("states with identical successors on different levels stay apart") {
		// State 1 reads `a` on the second tape only; state 2 jumps over both tapes with it.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'b', 1);
		nft.delta.add(0, 'c', 2);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(2, 'a', 3);

		const Nft reduced{reduce(nft, &state_renaming)};
		CHECK(state_renaming.at(1) != state_renaming.at(2));
		CHECK(reduced.levels[state_renaming.at(1)] == 1);
		CHECK(reduced.levels[state_renaming.at(2)] == 0);
		CHECK(are_equivalent(nft, reduced));
	}

	SECTION("states whose successors become identical by a merge on different levels stay apart") {
		// States 3 and 4 are merged first; only then do states 1 and 2 have identical successors.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 0, 0}}, 5, {0}, {3, 4})};
		nft.delta.add(0, 'b', 1);
		nft.delta.add(0, 'c', 2);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(2, 'a', 4);

		const Nft reduced{reduce(nft, &state_renaming)};
		CHECK(state_renaming.at(3) == state_renaming.at(4));
		CHECK(state_renaming.at(1) != state_renaming.at(2));
		CHECK(reduced.levels[state_renaming.at(1)] == 1);
		CHECK(reduced.levels[state_renaming.at(2)] == 0);
		CHECK(are_equivalent(nft, reduced));
	}

	SECTION("mapped targets deduplicate exactly at the bitmap boundaries") {
		for (const State padding : {State{0}, State{60}, State{61}, State{64}, State{65}, State{2'100}}) {
			CAPTURE(padding);
			for (const State fanout : {State{31}, State{32}, State{33}, State{64}, State{65}, State{128}}) {
				CAPTURE(fanout);
				Nft nft{Nft::with_levels(1, padding + fanout + 1)};
				for (State q{0}; q < padding; ++q) {
					nft.final.insert(q);
					nft.delta.add(q, 2'000 + q, q);
				}
				for (State q{static_cast<State>(padding)}; q < padding + fanout; ++q) { nft.final.insert(q); }
				nft.initial.insert(padding + fanout);
				for (State q{static_cast<State>(padding)}; q < padding + fanout; ++q) {
					nft.delta.add(padding + fanout, 1, q);
				}

				const Nft reduced{reduce(nft, &state_renaming)};
				Nft expected{Nft::with_levels(Levels{1, std::vector<Level>(padding + 2, 0)}, padding + 2)};
				for (State q{0}; q < padding; ++q) {
					expected.final.insert(q);
					expected.delta.add(q, 2'000 + q, q);
				}
				expected.initial.insert(padding + 1);
				expected.final.insert(padding);
				expected.delta.add(padding + 1, 1, padding);

				CHECK(reduced.is_identical(expected));
				for (State q{0}; q < padding; ++q) { CHECK(state_renaming.at(q) == q); }
				for (State q{static_cast<State>(padding)}; q < padding + fanout; ++q) {
					CHECK(state_renaming.at(q) == padding);
				}
				CHECK(state_renaming.at(padding + fanout) == padding + 1);
			}
		}
	}

	// The marker self-loops that encoded "final" and "level" were derived from the largest used symbol
	//  in `Symbol` arithmetic. EPSILON is the largest `Symbol`, so an NFT using it wrapped the final
	//  marker onto symbol 0 and the level markers onto 1 + level; with DONT_CARE (EPSILON - 1) as the
	//  largest symbol the level markers wrapped onto the level numbers themselves. Either way the
	//  markers landed on real transitions and the reduction merged states it must keep apart.
	SECTION("EPSILON in the delta does not change the language - issue #727") {
		Nft nft{Nft::with_levels(Levels{1, std::vector<Level>(4, 0)}, 4, {0, 3}, {1})};
		nft.delta.add(0, 0, 0);
		nft.delta.add(3, 5, 1);
		nft.delta.add(0, EPSILON, 2);
		nft.delta.add(1, EPSILON, 2);

		const Nft reduced{reduce(nft)};
		const std::vector<Word> word{{5}};
		REQUIRE(nft.is_in_lang_by_levels(word));
		CHECK(reduced.is_in_lang_by_levels(word));
		CHECK(are_equivalent(nft, reduced));
	}

	SECTION("DONT_CARE as the largest symbol does not change the language - issue #727") {
		Nft nft{Nft::with_levels(Levels{1, std::vector<Level>(5, 0)}, 5, {0, 2}, {3})};
		nft.delta.add(0, 7, 1);
		nft.delta.add(1, 0, 1);
		nft.delta.add(1, 5, 3);
		nft.delta.add(2, 5, 3);
		nft.delta.add(3, DONT_CARE, 4);

		const Nft reduced{reduce(nft)};
		const std::vector<Word> word{{0, 5}};
		REQUIRE(!nft.is_in_lang_by_levels(word));
		CHECK(!reduced.is_in_lang_by_levels(word));
		CHECK(are_equivalent(nft, reduced));
	}
}

TEST_CASE("mata::nft::reduce() by bisimulation") {
	StateRenaming state_renaming;

	SECTION("states with the same predecessors merge, which simulation cannot do") {
		// States 1 and 2 are entered the same way but continue differently: neither simulates the other.
		Nft nft{Nft::with_levels(Levels{1, {0, 0, 0, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'b', 3);
		nft.delta.add(2, 'c', 3);
		REQUIRE(reduce(nft).num_of_states() == 4);

		const Nft reduced{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(reduced.num_of_states() == 3);
		CHECK(state_renaming.at(1) == state_renaming.at(2));
		CHECK(are_equivalent(reduced, nft));
	}

	SECTION("states with the same predecessors on different levels stay apart") {
		// State 1 reads the second tape; state 2 is a zero-level state reached by a jump over both tapes.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'b', 3);
		nft.delta.add(2, 'b', 3);

		const Nft reduced{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(state_renaming.at(1) != state_renaming.at(2));
		CHECK(reduced.levels[state_renaming.at(1)] == 1);
		CHECK(reduced.levels[state_renaming.at(2)] == 0);
		CHECK(are_equivalent(reduced, nft));
	}

	SECTION("an initial and a non-initial state with the same predecessors stay apart") {
		Nft nft{Nft::with_levels(Levels{1, {0, 0, 0}}, 3, {0, 1}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'b', 2);

		const Nft reduced{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(are_equivalent(reduced, nft));
		CHECK(!reduced.is_in_lang(Word{'a', 'a'}));
	}

	SECTION("one pair stops before the fixed point") {
		Nft nft{Nft::with_levels(1, 4)};
		nft.initial = {0};
		nft.final = {3};
		nft.delta.add(0, 1, 1);
		nft.delta.add(0, 1, 2);
		nft.delta.add(1, 1, 0);
		nft.delta.add(3, 0, 0);
		nft.delta.add(3, 3, 3);
		const Nft once{reduce(nft, &state_renaming, {{"algorithm", "bisimulation-once"}})};
		CHECK(once.num_of_states() == 2);
		CHECK(once.delta.num_of_transitions() == 3);
		CHECK(are_equivalent(once, nft));
		const Nft exhaustive{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(exhaustive.num_of_states() == 2);
		CHECK(exhaustive.delta.num_of_transitions() == 3);
		CHECK(are_equivalent(exhaustive, nft));

		Nft transitions_only{Nft::with_levels(1, 3)};
		transitions_only.initial = {0};
		transitions_only.final = {2};
		transitions_only.delta.add(2, 1, 1);
		transitions_only.delta.add(2, 1, 2);
		const Nft once_transitions{reduce(transitions_only, nullptr, {{"algorithm", "bisimulation-once"}})};
		CHECK(once_transitions.num_of_states() == 2);
		CHECK(once_transitions.delta.num_of_transitions() == 1);
		CHECK(are_equivalent(once_transitions, transitions_only));
		const Nft exhaustive_transitions{reduce(transitions_only, nullptr, {{"algorithm", "bisimulation"}})};
		CHECK(exhaustive_transitions.num_of_states() == 2);
		CHECK(exhaustive_transitions.delta.num_of_transitions() == 2);
		CHECK(are_equivalent(exhaustive_transitions, transitions_only));
	}

	SECTION("a level outside the declared range is rejected") {
		const Nft parsed{
			builder::parse_from_mata(std::string{"@NFT-explicit\n%LevelsNum 2\n%Levels q:3\n%Initial q\n%Final q\n"})
		};
		Nft missing{Nft::with_levels(Levels{2, {0, 0}}, 2, {0}, {1})};
		missing.levels.resize(1);
		for (const char* const algorithm : {"bisimulation", "bisimulation-once"}) {
			CHECK_THROWS_AS(reduce(parsed, nullptr, {{"algorithm", algorithm}}), std::invalid_argument);
			CHECK_THROWS_AS(reduce(missing, nullptr, {{"algorithm", algorithm}}), std::invalid_argument);
		}
	}

	SECTION("unused declared levels do not determine storage") {
		const Nft nft{
			builder::parse_from_mata(std::string{"@NFT-explicit\n%LevelsNum 100000000\n%Initial q\n%Final q\n"})
		};
		for (const char* const algorithm : {"bisimulation", "bisimulation-once"}) {
			const Nft reduced{reduce(nft, nullptr, {{"algorithm", algorithm}})};
			CHECK(reduced.num_of_states() == 1);
		}
	}

	SECTION("used levels above the number of states are kept apart") {
		constexpr Level high{99'999'998};
		// States 1 and 2 are bisimilar; state 3 differs from them only in its level.
		Nft nft{Nft::with_levels(Levels{100'000'000, {0, high, high, high + 1, 0}}, 5, {0}, {4})};
		for (State state{1}; state <= 3; ++state) {
			nft.delta.add(0, 'a', state);
			nft.delta.add(state, 'b', 4);
		}
		for (const char* const algorithm : {"bisimulation", "bisimulation-once"}) {
			const Nft reduced{reduce(nft, nullptr, {{"algorithm", algorithm}})};
			CHECK(reduced.num_of_states() == 4);
			CHECK(std::ranges::count(reduced.levels, high) == 1);
			CHECK(std::ranges::count(reduced.levels, high + 1) == 1);
		}
	}

	SECTION("many levels do not make distance seeding quadratic") {
		constexpr size_t num_of_levels{10'000};
		std::vector<Level> levels(num_of_levels + 1, 0);
		for (State state{1}; state < num_of_levels; ++state) { levels[state] = state; }
		Nft nft{Nft::with_levels(Levels{num_of_levels, std::move(levels)}, num_of_levels + 1, {0}, {num_of_levels})};
		for (State state{0}; state < num_of_levels; ++state) { nft.delta.add(state, 'a', state + 1); }
		const Nft reduced{reduce(nft, nullptr, {{"algorithm", "bisimulation-once"}})};
		CHECK(reduced.num_of_states() == num_of_levels + 1);
	}

	SECTION("empty automaton") {
		const Nft reduced{reduce(Nft{}, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(reduced.num_of_states() == 0);
		CHECK(state_renaming.empty());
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

TEST_CASE("ISSUE #613 - mata::nft::nft::is_in_lang()") {
	SECTION("DONT_CARE jump") {
		Nft nft{builder::create_sigma_star_nft(2)};
		CHECK(nft.is_in_lang({'a', 'b'}));
		CHECK(nft.is_in_lang({'a', 'a'}));
		CHECK(nft.is_in_lang({'b', 'a'}));

		Nft nft3{builder::create_sigma_star_nft(3)};
		CHECK(nft3.is_in_lang({'a', 'b', 'c'}));
	}

	SECTION("DONT_CARE in the word") {
		Nft nft{Nft::with_levels({2, {0}}, 1, {0}, {0})};
		nft.delta.add(0, 'x', 0);

		CHECK(nft.is_in_lang({'x', 'x'}));
		CHECK(nft.is_in_lang({DONT_CARE, 'x'}));
		CHECK(nft.is_in_lang({'x', DONT_CARE}));
		CHECK(!nft.is_in_lang({DONT_CARE, 'b'}));
		CHECK(!nft.is_in_lang({'b', DONT_CARE}));
	}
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

#if MATA_HAS_GENERATOR_SUPPORT
TEST_CASE("mata::nft::Nft::get_words()") {
	Nft nft{Nft::with_levels(3)};
	std::set<Word> words_expected{};

	const auto words_lazy_to_set = [&](size_t max_length) {
		std::set<Word> result;
		for (Word&& word : nft.get_words_lazy(max_length)) { result.insert(std::move(word)); }
		return result;
	};

	const auto CHECK_SHARED = [&]() {
		if (words_expected.empty()) {
			CHECK(nft.get_words().empty());
			CHECK(nft.get_words(0).empty());
			CHECK(nft.get_words(5).empty());
			CHECK(words_lazy_to_set(std::numeric_limits<size_t>::max()).empty());
			CHECK(words_lazy_to_set(0).empty());
			CHECK(words_lazy_to_set(5).empty());
			return;
		}

		const size_t word_length_max = std::ranges::max_element(words_expected, [](const Word& a, const Word& b) {
										   return a.size() < b.size();
									   })->size();
		const auto words_result{nft.get_words(word_length_max)};
		CHECK(words_result.size() == words_expected.size());
		for (const Word& word : words_expected) { CHECK(words_result.contains(word)); }

		// get_words_lazy() must agree with get_words() exactly, just yielded one word at a time.
		CHECK(words_lazy_to_set(word_length_max) == words_result);
	};

	SECTION("empty") {
		CHECK(nft.get_words().empty());
		CHECK(nft.get_words(0).empty());
		CHECK(nft.get_words(5).empty());
		CHECK(words_lazy_to_set(std::numeric_limits<size_t>::max()).empty());
		CHECK(words_lazy_to_set(0).empty());
		CHECK(words_lazy_to_set(5).empty());
	}

	SECTION("empty word") {
		nft = Nft{1, {0}, {0}};
		words_expected = {{}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - two final") {
		nft = Nft{7, {0}, {3, 6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(2, 3, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(2, 4, 3);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}, {0, 1, 3, 0, 1, 2}, {0, 1, 4, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths with epsilons") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 3, 6);
		nft.delta.add(5, EPSILON, 6);

		words_expected = {
			{0, 1, EPSILON, 0, 1, EPSILON},
			{0, 1, 2, 0, 1, EPSILON},
			{0, 1, EPSILON, 0, 1, 3},
			{0, 1, 2, 0, 1, 3},
		};
		CHECK_SHARED();
	}

	SECTION("Loop") {
		nft = Nft{4, {0}, {3}, {3, {0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 1);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}, {0, 1, 2, 0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("Jumps") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 6);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 4, 6);

		words_expected = {
			{0, EPSILON, EPSILON, 3, 3, 3}, {0, 1, 2, 3, 3, 3}, {0, EPSILON, EPSILON, 0, 1, 4}, {0, 1, 2, 0, 1, 4}
		};
		CHECK_SHARED();
	}
}

TEST_CASE("mata::nft::Nft::get_words_lazy() orders full and split jumps by spelled length") {
	Nft nft{5, {0}, {3}, {4, {0, 2, 0, 0, 0}}};
	nft.delta.add(0, 'b', 3);
	nft.delta.add(0, 'c', 1);
	nft.delta.add(1, EPSILON, 3);
	nft.delta.add(0, 'a', 2);
	nft.delta.add(2, 'd', 3);
	nft.delta.add(0, 'x', 4);
	nft.delta.add(4, 'x', 4);

	for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		const auto fill = [mode](Symbol symbol) { return mode == JumpMode::RepeatSymbol ? symbol : DONT_CARE; };
		const std::vector<Word> expected{
			{'b', fill('b'), fill('b'), fill('b')},
			{'c', fill('c'), EPSILON, EPSILON},
			{'a', fill('a'), fill('a'), fill('a'), 'd', fill('d'), fill('d'), fill('d')}
		};
		std::vector<Word> lazy;
		for (Word&& word : nft.get_words_lazy(2, mode)) { lazy.push_back(std::move(word)); }
		CHECK(lazy == expected);
		CHECK(nft.get_words(2, mode) == std::set<Word>{expected.begin(), expected.end()});
		CHECK(nft.get_words(1, mode) == std::set<Word>{expected.front()});
	}
}

TEST_CASE("mata::nft::Nft::get_words_lazy() - infinite language stays lazy") {
	// A single self-loop accepts an infinite language (all-zero words of every length). get_words() would never
	//  return on this automaton with its default (unbounded) max_length; get_words_lazy() must still let the caller
	//  stop after a handful of words.
	Nft nft{1, {0}, {0}, {1, {0}}};
	nft.delta.add(0, 0, 0);

	std::vector<Word> first_words;
	for (Word&& word : nft.get_words_lazy()) {
		first_words.push_back(std::move(word));
		if (first_words.size() == 5) { break; }
	}

	CHECK(first_words == std::vector<Word>{{}, {0}, {0, 0}, {0, 0, 0}, {0, 0, 0, 0}});
}

TEST_CASE("mata::nft::Nft::get_words_lazy() - stays lazy in memory on a wide language") {
	// A chain of k + 1 states over one level, both 'a' and 'b' from every state to the next, only the last state
	//  final: the language is every word of length k, 2^k of them. The first word must be yielded after a bounded
	//  amount of work and memory: the search may not build a whole depth (or the whole language) first.
	constexpr size_t k{40};
	Nft nft{k + 1, {0}, {k}, Levels{1, std::vector<Level>(k + 1, 0)}};
	for (State s{0}; s < k; ++s) {
		nft.delta.add(s, 'a', s + 1);
		nft.delta.add(s, 'b', s + 1);
	}

	Word word_expected(k, 'a');
	auto generator{nft.get_words_lazy(k)};
	auto it{generator.begin()};
	REQUIRE(it != generator.end());
	CHECK(*it == word_expected);

	// Destructing a partially consumed generator must not walk the rest of the language either.
}

TEST_CASE("mata::nft::Nft::get_words_lazy() - infinite branches do not starve other words") {
	constexpr Symbol a{0}, b{1}, c{2};

	SECTION("a branch that cannot be accepted") {
		// The loop on state 1 is never accepted; the only word, b, must come out, and the generator must end.
		Nft nft{3, {0, 1}, {2}, Levels{1, std::vector<Level>(3, 0)}};
		nft.delta.add(0, b, 2);
		nft.delta.add(1, a, 1);

		std::vector<Word> words;
		for (Word&& word : nft.get_words_lazy()) { words.push_back(std::move(word)); }
		CHECK(words == std::vector<Word>{{b}});
	}

	SECTION("an infinite branch that can be accepted") {
		// Every branch reaches a final state, but a, aa, aaa, ... are never accepted themselves; b must still come
		//  out before the infinite language a*c is explored.
		Nft nft{3, {0, 1}, {2}, Levels{1, std::vector<Level>(3, 0)}};
		nft.delta.add(0, b, 2);
		nft.delta.add(1, a, 1);
		nft.delta.add(1, c, 2);

		std::vector<Word> first_words;
		for (Word&& word : nft.get_words_lazy()) {
			first_words.push_back(std::move(word));
			if (first_words.size() == 4) { break; }
		}
		CHECK(first_words == std::vector<Word>{{b}, {c}, {a, c}, {a, a, c}});
	}
}

#else
TEST_CASE("mata::nft::Nft::get_words()") {
	Nft nft{Nft::with_levels(3)};
	std::set<Word> words_expected{};

	const auto CHECK_SHARED = [&]() {
		if (words_expected.empty()) {
			CHECK(nft.get_words().empty());
			CHECK(nft.get_words(0).empty());
			CHECK(nft.get_words(5).empty());
			return;
		}

		const size_t word_length_max = std::ranges::max_element(words_expected, [](const Word& a, const Word& b) {
										   return a.size() < b.size();
									   })->size();
		const auto words_result{nft.get_words(word_length_max)};
		CHECK(words_result.size() == words_expected.size());
		for (const Word& word : words_expected) { CHECK(words_result.contains(word)); }
	};

	SECTION("empty") {
		CHECK(nft.get_words().empty());
		CHECK(nft.get_words(0).empty());
		CHECK(nft.get_words(5).empty());
	}

	SECTION("empty word") {
		nft = Nft{1, {0}, {0}};
		words_expected = {{}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - two final") {
		nft = Nft{7, {0}, {3, 6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(2, 3, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(2, 4, 3);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}, {0, 1, 3, 0, 1, 2}, {0, 1, 4, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths with epsilons") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 3, 6);
		nft.delta.add(5, EPSILON, 6);

		words_expected = {
			{0, 1, EPSILON, 0, 1, EPSILON},
			{0, 1, 2, 0, 1, EPSILON},
			{0, 1, EPSILON, 0, 1, 3},
			{0, 1, 2, 0, 1, 3},
		};
		CHECK_SHARED();
	}

	SECTION("Loop") {
		nft = Nft{4, {0}, {3}, {3, {0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 1);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}, {0, 1, 2, 0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("Jumps") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 6);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 4, 6);

		words_expected = {
			{0, EPSILON, EPSILON, 3, 3, 3}, {0, 1, 2, 3, 3, 3}, {0, EPSILON, EPSILON, 0, 1, 4}, {0, 1, 2, 0, 1, 4}
		};
		CHECK_SHARED();
	}
}

#endif // MATA_HAS_GENERATOR_SUPPORT

TEST_CASE("mata::nft::Nft::get_words() - diamond chain") {
	// The NFT counterpart of the NFA diamond chain: k diamonds, each spelling 'a' on level 0 and 'b' on level 1
	//  through one of two middle states. The language is the single word (ab)^k, reached by 2^k accepting paths.
	constexpr size_t k{40};
	std::vector<Level> levels(3 * k + 1, 0);
	for (size_t i{0}; i < k; ++i) {
		levels[3 * i + 1] = 1;
		levels[3 * i + 2] = 1;
	}
	Nft nft{3 * k + 1, {0}, {3 * k}, Levels{2, levels}};
	for (State i{0}; i < k; ++i) {
		nft.delta.add(3 * i, 'a', 3 * i + 1);
		nft.delta.add(3 * i, 'a', 3 * i + 2);
		nft.delta.add(3 * i + 1, 'b', 3 * (i + 1));
		nft.delta.add(3 * i + 2, 'b', 3 * (i + 1));
	}

	Word word_expected;
	for (size_t i{0}; i < k; ++i) {
		word_expected.push_back('a');
		word_expected.push_back('b');
	}
	const std::set<Word> words_expected{word_expected};

	CHECK(nft.get_words(2 * k) == words_expected);
#if MATA_HAS_GENERATOR_SUPPORT
	std::set<Word> words_lazy;
	for (Word&& word : nft.get_words_lazy(2 * k)) { words_lazy.insert(std::move(word)); }
	CHECK(words_lazy == words_expected);
#endif // MATA_HAS_GENERATOR_SUPPORT
}

TEST_CASE("mata::nft::Nft::get_words() - diamond chain split by jumps") {
	// k diamonds over three levels, each spelling "aaa" in two transitions: either 'a' to level 1 and a jump over
	//  level 2 back to level 0, or a jump over level 1 to level 2 and 'a' back to level 0. With repeated jump
	//  symbols, the language is the single word a^(3k), split differently by each of the 2^k accepting paths.
	constexpr size_t k{40};
	std::vector<Level> levels(3 * k + 1, 0);
	for (size_t i{0}; i < k; ++i) {
		levels[3 * i + 1] = 1;
		levels[3 * i + 2] = 2;
	}
	Nft nft{3 * k + 1, {0}, {3 * k}, Levels{3, levels}};
	for (State i{0}; i < k; ++i) {
		nft.delta.add(3 * i, 'a', 3 * i + 1);
		nft.delta.add(3 * i + 1, 'a', 3 * (i + 1));
		nft.delta.add(3 * i, 'a', 3 * i + 2);
		nft.delta.add(3 * i + 2, 'a', 3 * (i + 1));
	}
	const std::set<Word> words_expected{Word(3 * k, 'a')};

	CHECK(nft.get_words(2 * k, JumpMode::RepeatSymbol) == words_expected);
#if MATA_HAS_GENERATOR_SUPPORT
	std::set<Word> words_lazy;
	for (Word&& word : nft.get_words_lazy(2 * k, JumpMode::RepeatSymbol)) { words_lazy.insert(std::move(word)); }
	CHECK(words_lazy == words_expected);
#endif // MATA_HAS_GENERATOR_SUPPORT
}

TEST_CASE("mata::nft::Nft::unwind_jump") {
#define REPLACE_DONT_CARE(delta, src, trg)                                                                             \
	delta.add(src, 0, trg);                                                                                            \
	(delta).add(src, 1, trg);
#define SPLIT_TRANSITION(delta, src, symbol, inter, trg)                                                               \
	(((symbol) == DONT_CARE) ? ((delta).add(src, 0, inter), (delta).add(src, 1, inter))                                \
							 : ((delta).add(src, symbol, inter)));                                                     \
	REPLACE_DONT_CARE(delta, inter, trg);
	SECTION("level_cnt == 1") {
		// Final states 3 and 4 are reachable only over DONT_CARE, so a missing expansion changes the language.
		Nft aut{Nft::with_levels({1, {0, 0, 0, 0, 0}}, 5, {0}, {3, 4})};
		aut.delta.add(0, 0, 1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, 0, 1);
		aut.delta.add(1, DONT_CARE, 3);
		aut.delta.add(2, DONT_CARE, 2);
		aut.delta.add(2, DONT_CARE, 4);
		aut.delta.add(3, 0, 1);
		aut.delta.add(3, DONT_CARE, 3);
		aut.delta.add(4, 1, 2);
		aut.delta.add(4, DONT_CARE, 4);

		Nft expected{Nft::with_levels({1, {0, 0, 0, 0, 0}}, 5, {0}, {3, 4})};
		expected.delta.add(0, 0, 1);
		expected.delta.add(0, 1, 2);
		expected.delta.add(1, 0, 1);
		REPLACE_DONT_CARE(expected.delta, 1, 3);
		REPLACE_DONT_CARE(expected.delta, 2, 2);
		REPLACE_DONT_CARE(expected.delta, 2, 4);
		expected.delta.add(3, 0, 1);
		REPLACE_DONT_CARE(expected.delta, 3, 3);
		expected.delta.add(4, 1, 2);
		REPLACE_DONT_CARE(expected.delta, 4, 4);

		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({0, 1}, JumpMode::AppendDontCares).to_nfa_move(), expected.to_nfa_copy()
			)
		);
		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)
					.unwind_jumps({0, 1}, JumpMode::AppendDontCares)
					.to_nfa_move(),
				expected.to_nfa_copy()
			)
		);
		CHECK(nft::are_equivalent(aut, expected, JumpMode::AppendDontCares));
	}

	SECTION("level_cnt == 2") {
		Nft aut{Nft::with_levels({2, {0, 1, 1, 0, 0, 0, 0}}, 7, {0}, {5, 6})};
		aut.delta.add(0, 0, 1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, DONT_CARE, 3);
		aut.delta.add(2, DONT_CARE, 4);
		aut.delta.add(3, 0, 3);
		aut.delta.add(3, 0, 5);
		aut.delta.add(4, DONT_CARE, 4);
		aut.delta.add(4, DONT_CARE, 6);
		aut.delta.add(5, DONT_CARE, 5);
		aut.delta.add(5, 0, 3);
		aut.delta.add(6, DONT_CARE, 6);
		aut.delta.add(6, 1, 4);

		Nft expected{Nft::with_levels({2, {0, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1}}, 15, {0}, {5, 6})};
		expected.delta.add(0, 0, 1);
		expected.delta.add(0, 1, 2);
		REPLACE_DONT_CARE(expected.delta, 1, 3);
		REPLACE_DONT_CARE(expected.delta, 2, 4);
		SPLIT_TRANSITION(expected.delta, 3, 0, 7, 3);
		SPLIT_TRANSITION(expected.delta, 3, 0, 8, 5);
		SPLIT_TRANSITION(expected.delta, 4, DONT_CARE, 10, 4);
		SPLIT_TRANSITION(expected.delta, 4, DONT_CARE, 12, 6);
		SPLIT_TRANSITION(expected.delta, 5, DONT_CARE, 13, 5);
		SPLIT_TRANSITION(expected.delta, 5, 0, 9, 3);
		SPLIT_TRANSITION(expected.delta, 6, DONT_CARE, 14, 6);
		SPLIT_TRANSITION(expected.delta, 6, 1, 11, 4);

		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({0, 1}, JumpMode::AppendDontCares).to_nfa_move(), expected.to_nfa_copy()
			)
		);
		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)
					.unwind_jumps({0, 1}, JumpMode::AppendDontCares)
					.to_nfa_move(),
				expected.to_nfa_copy()
			)
		);
		CHECK(nft::are_equivalent(aut, expected, JumpMode::AppendDontCares));
	}

	SECTION("level_cnt == 4") {
		Nft aut{Nft::with_levels({4, {0, 1, 1, 3, 3, 0, 0, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0}}, 17, {0}, {15, 16})};
		aut.delta.add(0, 0, 1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, 0, 3);
		aut.delta.add(2, DONT_CARE, 4);
		aut.delta.add(3, 0, 5);
		aut.delta.add(4, DONT_CARE, 6);
		aut.delta.add(5, 0, 5);
		aut.delta.add(5, 0, 7);
		aut.delta.add(6, DONT_CARE, 6);
		aut.delta.add(6, DONT_CARE, 8);
		aut.delta.add(7, 0, 9);
		aut.delta.add(8, DONT_CARE, 10);
		aut.delta.add(9, 0, 11);
		aut.delta.add(10, DONT_CARE, 12);
		aut.delta.add(11, 0, 13);
		aut.delta.add(12, DONT_CARE, 14);
		aut.delta.add(13, 0, 15);
		aut.delta.add(14, DONT_CARE, 16);

		Nft expected{Nft::with_levels(
			{4, {0, 1, 1, 3, 3, 0, 0, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0, 2, 2, 2, 1, 1, 3, 3, 1, 2, 1, 3, 3, 3, 3}}, 31, {0},
			{15, 16}
		)};
		expected.delta.add(0, 0, 1);
		expected.delta.add(0, 1, 2);
		SPLIT_TRANSITION(expected.delta, 1, 0, 17, 3);
		SPLIT_TRANSITION(expected.delta, 2, DONT_CARE, 18, 4);
		expected.delta.add(3, 0, 5);
		REPLACE_DONT_CARE(expected.delta, 4, 6);
		expected.delta.add(5, 0, 20);
		REPLACE_DONT_CARE(expected.delta, 20, 19);
		REPLACE_DONT_CARE(expected.delta, 19, 29);
		REPLACE_DONT_CARE(expected.delta, 29, 5);
		SPLIT_TRANSITION(expected.delta, 5, 0, 21, 7);
		REPLACE_DONT_CARE(expected.delta, 6, 24);
		REPLACE_DONT_CARE(expected.delta, 24, 25);
		REPLACE_DONT_CARE(expected.delta, 25, 30);
		REPLACE_DONT_CARE(expected.delta, 30, 6);
		SPLIT_TRANSITION(expected.delta, 6, DONT_CARE, 26, 8);
		SPLIT_TRANSITION(expected.delta, 7, 0, 22, 9);
		SPLIT_TRANSITION(expected.delta, 8, DONT_CARE, 27, 10);
		expected.delta.add(9, 0, 11);
		REPLACE_DONT_CARE(expected.delta, 10, 12);
		expected.delta.add(11, 0, 13);
		REPLACE_DONT_CARE(expected.delta, 12, 14);
		SPLIT_TRANSITION(expected.delta, 13, 0, 23, 15);
		SPLIT_TRANSITION(expected.delta, 14, DONT_CARE, 28, 16);

		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({0, 1}, JumpMode::AppendDontCares).to_nfa_move(), expected.to_nfa_copy()
			)
		);
		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)
					.unwind_jumps({0, 1}, JumpMode::AppendDontCares)
					.to_nfa_move(),
				expected.to_nfa_copy()
			)
		);
		CHECK(nft::are_equivalent(aut, expected, JumpMode::AppendDontCares));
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

TEST_CASE("mata::nft::project_out(jump_mode == JumpMode::AppendDontCares)") {
	SECTION("LINEAR") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		Nft atm(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0 = project_out(atm, OrdVector<Level>{0}, JumpMode::AppendDontCares);
			Nft proj0_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_expected.delta.add(0, 1, 1);
			proj0_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj0, proj0_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1 = project_out(atm, 1, JumpMode::AppendDontCares);
			Nft proj1_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_expected.delta.add(0, 0, 1);
			proj1_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj1, proj1_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2 = project_out(atm, 2, JumpMode::AppendDontCares);
			Nft proj2_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_expected.delta.add(0, 0, 1);
			proj2_expected.delta.add(1, 1, 2);
			CHECK(are_equivalent(proj2, proj2_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("LOOP") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 0);
		delta.add(3, 4, 3);

		Nft atm_loop(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_loop = project_out(atm_loop, 0, JumpMode::AppendDontCares);
			Nft proj0_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_loop_expected.delta.add(0, DONT_CARE, 0);
			proj0_loop_expected.delta.add(0, 1, 1);
			proj0_loop_expected.delta.add(1, 2, 2);
			proj0_loop_expected.delta.add(2, DONT_CARE, 2);
			CHECK(are_equivalent(proj0_loop, proj0_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_loop = project_out(atm_loop, 1, JumpMode::AppendDontCares);
			Nft proj1_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_loop_expected.delta.add(0, 3, 0);
			proj1_loop_expected.delta.add(0, 0, 1);
			proj1_loop_expected.delta.add(1, 2, 2);
			proj1_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj1_loop, proj1_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_loop = project_out(atm_loop, 2, JumpMode::AppendDontCares);
			Nft proj2_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_loop_expected.delta.add(0, 3, 0);
			proj2_loop_expected.delta.add(0, 0, 1);
			proj2_loop_expected.delta.add(1, 1, 2);
			proj2_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_loop, proj2_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			Nft atm_empty(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {}));
			CHECK_THROWS_AS(project_out(atm_empty, {0, 1, 2}, JumpMode::AppendDontCares), std::invalid_argument);
			// Nft proj012_empty = project_out(atm_empty, { 0, 1, 2 }, JumpMode::AppendDontCares);
			// CHECK(are_equivalent(proj012_empty, Nft::with_levels(0), JumpMode::AppendDontCares));
		}
	}

	SECTION("COMPLEX") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 3);
		delta.add(3, 4, 2);

		Nft nft_complex(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_complex = project_out(nft_complex, 0, JumpMode::AppendDontCares);
			Nft proj0_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_complex_expected.delta.add(0, 1, 1);
			proj0_complex_expected.delta.add(0, DONT_CARE, 2);
			proj0_complex_expected.delta.add(1, 2, 2);
			proj0_complex_expected.delta.add(2, DONT_CARE, 1);
			CHECK(are_equivalent(proj0_complex, proj0_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_complex = project_out(nft_complex, 1, JumpMode::AppendDontCares);
			Nft proj1_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_complex_expected.delta.add(0, 0, 1);
			proj1_complex_expected.delta.add(0, 3, 2);
			proj1_complex_expected.delta.add(1, 2, 2);
			proj1_complex_expected.delta.add(2, 4, 1);
			CHECK(are_equivalent(proj1_complex, proj1_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_complex = project_out(nft_complex, OrdVector<Level>{2}, JumpMode::AppendDontCares);
			Nft proj2_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_complex_expected.delta.add(0, 0, 1);
			proj2_complex_expected.delta.add(0, 3, 2);
			proj2_complex_expected.delta.add(1, 1, 2);
			proj2_complex_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));

			proj2_complex = project_to(nft_complex, OrdVector<Level>{2});
			proj2_complex_expected = Nft::with_levels({1, {0, 0}}, 2, {0}, {1});
			proj2_complex_expected.delta.add(0, 2, 1);
			proj2_complex_expected.delta.add(0, 3, 1);
			proj2_complex_expected.delta.add(1, 2, 1);
			CHECK(are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));
			proj2_complex_expected.delta.add(0, 0, 1);
			CHECK(!are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1") {
			Nft proj01_complex = project_out(nft_complex, {0, 1}, JumpMode::AppendDontCares);
			Nft proj01_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj01_complex_expected.delta.add(0, 2, 1);
			proj01_complex_expected.delta.add(0, DONT_CARE, 1);
			proj01_complex_expected.delta.add(1, 2, 1);
			CHECK(are_equivalent(proj01_complex, proj01_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 2") {
			Nft proj02_complex = project_out(nft_complex, {0, 2}, JumpMode::AppendDontCares);
			Nft proj02_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj02_complex_expected.delta.add(0, 1, 1);
			proj02_complex_expected.delta.add(0, DONT_CARE, 1);
			proj02_complex_expected.delta.add(1, DONT_CARE, 1);
			CHECK(are_equivalent(proj02_complex, proj02_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1, 2") {
			Nft proj12_complex = project_out(nft_complex, {1, 2}, JumpMode::AppendDontCares);
			Nft proj12_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj12_complex_expected.delta.add(0, 0, 1);
			proj12_complex_expected.delta.add(0, 3, 1);
			proj12_complex_expected.delta.add(1, 4, 1);
			CHECK(are_equivalent(proj12_complex, proj12_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			CHECK_THROWS_AS(project_out(nft_complex, {0, 1, 2}, JumpMode::AppendDontCares), std::invalid_argument);
			// Nft proj012_complex = project_out(nft_complex, { 0, 1, 2 }, JumpMode::AppendDontCares);
			// Nft proj012_complex_expected{ Nft::with_levels(0, 1, { 0 }, { 0 }) };
			// CHECK(are_equivalent(proj012_complex, proj012_complex_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("HARD") {
		Nft atm_hard(Nft::with_levels({6, {0, 1, 0, 2, 3, 4, 5, 0}}, {}, {0, 2}, {7}));
		atm_hard.delta.add(0, 1, 1);
		atm_hard.delta.add(2, 2, 1);
		atm_hard.delta.add(2, 3, 2);
		atm_hard.delta.add(1, 0, 3);
		atm_hard.delta.add(1, 10, 4);
		atm_hard.delta.add(3, 4, 4);
		atm_hard.delta.add(4, 5, 5);
		atm_hard.delta.add(5, 6, 6);
		atm_hard.delta.add(6, 7, 0);
		atm_hard.delta.add(6, 8, 7);
		atm_hard.delta.add(7, 9, 2);

		Nft proj_hard = project_out(atm_hard, {0, 3, 4, 5}, JumpMode::AppendDontCares);

		Nft proj_hard_expected{Nft::with_levels({2, {0, 0, 1, 0}}, 4, {0, 1}, {3})};
		proj_hard_expected.delta.add(0, 0, 2);
		proj_hard_expected.delta.add(0, 10, 3);
		proj_hard_expected.delta.add(1, 0, 2);
		proj_hard_expected.delta.add(1, 10, 3);
		proj_hard_expected.delta.add(1, DONT_CARE, 1);
		proj_hard_expected.delta.add(2, 4, 3);
		proj_hard_expected.delta.add(3, 10, 3);
		proj_hard_expected.delta.add(3, 0, 2);
		proj_hard_expected.delta.add(3, DONT_CARE, 1);
		CHECK(are_equivalent(proj_hard, proj_hard_expected, JumpMode::AppendDontCares));
	}
}

TEST_CASE("mata::nft::project_out(jump_mode == JumpMode::RepeatSymbol)") {
	SECTION("LINEAR") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		Nft atm(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0 = project_out(atm, 0);
			Nft proj0_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_expected.delta.add(0, 1, 1);
			proj0_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj0, proj0_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1 = project_out(atm, 1);
			Nft proj1_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_expected.delta.add(0, 0, 1);
			proj1_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj1, proj1_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2 = project_out(atm, 2);
			Nft proj2_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_expected.delta.add(0, 0, 1);
			proj2_expected.delta.add(1, 1, 2);
			CHECK(are_equivalent(proj2, proj2_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("LOOP") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 0);
		delta.add(3, 4, 3);

		Nft atm_loop(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_loop = project_out(atm_loop, 0);
			Nft proj0_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_loop_expected.delta.add(0, 3, 0);
			proj0_loop_expected.delta.add(0, 1, 1);
			proj0_loop_expected.delta.add(1, 2, 2);
			proj0_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj0_loop, proj0_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_loop = project_out(atm_loop, 1);
			Nft proj1_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_loop_expected.delta.add(0, 3, 0);
			proj1_loop_expected.delta.add(0, 0, 1);
			proj1_loop_expected.delta.add(1, 2, 2);
			proj1_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj1_loop, proj1_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_loop = project_out(atm_loop, 2);
			Nft proj2_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_loop_expected.delta.add(0, 3, 0);
			proj2_loop_expected.delta.add(0, 0, 1);
			proj2_loop_expected.delta.add(1, 1, 2);
			proj2_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_loop, proj2_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			Nft atm_empty(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {}));
			CHECK_THROWS_AS(project_out(atm_empty, {0, 1, 2}), std::invalid_argument);
			// Nft proj012_empty = project_out(atm_empty, { 0, 1, 2 });
			// CHECK(are_equivalent(proj012_empty, Nft::with_levels(0), JumpMode::AppendDontCares));
		}
	}

	SECTION("COMPLEX") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 3);
		delta.add(3, 4, 2);

		Nft atm_complex(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_complex = project_out(atm_complex, 0);
			Nft proj0_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_complex_expected.delta.add(0, 1, 1);
			proj0_complex_expected.delta.add(0, 3, 2);
			proj0_complex_expected.delta.add(1, 2, 2);
			proj0_complex_expected.delta.add(2, 4, 1);
			CHECK(are_equivalent(proj0_complex, proj0_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_complex = project_out(atm_complex, 1);
			Nft proj1_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_complex_expected.delta.add(0, 0, 1);
			proj1_complex_expected.delta.add(0, 3, 2);
			proj1_complex_expected.delta.add(1, 2, 2);
			proj1_complex_expected.delta.add(2, 4, 1);
			CHECK(are_equivalent(proj1_complex, proj1_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_complex = project_out(atm_complex, 2);
			Nft proj2_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_complex_expected.delta.add(0, 0, 1);
			proj2_complex_expected.delta.add(0, 3, 2);
			proj2_complex_expected.delta.add(1, 1, 2);
			proj2_complex_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1") {
			Nft proj01_complex = project_out(atm_complex, {0, 1});
			Nft proj01_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj01_complex_expected.delta.add(0, 2, 1);
			proj01_complex_expected.delta.add(0, 3, 1);
			proj01_complex_expected.delta.add(1, 2, 1);
			CHECK(are_equivalent(proj01_complex, proj01_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 2") {
			Nft proj02_complex = project_out(atm_complex, {0, 2});
			Nft proj02_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj02_complex_expected.delta.add(0, 1, 1);
			proj02_complex_expected.delta.add(0, 3, 1);
			proj02_complex_expected.delta.add(1, 4, 1);
			CHECK(are_equivalent(proj02_complex, proj02_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1, 2") {
			Nft proj12_complex = project_out(atm_complex, {1, 2});
			Nft proj12_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj12_complex_expected.delta.add(0, 0, 1);
			proj12_complex_expected.delta.add(0, 3, 1);
			proj12_complex_expected.delta.add(1, 4, 1);
			CHECK(are_equivalent(proj12_complex, proj12_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			CHECK_THROWS_AS(project_out(atm_complex, {0, 1, 2}), std::invalid_argument);
			// Nft proj012_complex = project_out(atm_complex, { 0, 1, 2 });
			// Nft proj012_complex_expected{ Nft::with_levels({0, {} }, 1, { 0 }, { 0 }) };
			// CHECK(are_equivalent(proj012_complex, proj012_complex_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("HARD") {
		Nft atm_hard(Nft::with_levels({6, {0, 1, 0, 2, 3, 4, 5, 0}}, {}, {0, 2}, {7}));
		atm_hard.delta.add(0, 1, 1);
		atm_hard.delta.add(2, 2, 1);
		atm_hard.delta.add(2, 3, 2);
		atm_hard.delta.add(1, 0, 3);
		atm_hard.delta.add(1, 10, 4);
		atm_hard.delta.add(3, 4, 4);
		atm_hard.delta.add(4, 5, 5);
		atm_hard.delta.add(5, 6, 6);
		atm_hard.delta.add(6, 7, 0);
		atm_hard.delta.add(6, 8, 7);
		atm_hard.delta.add(7, 9, 2);

		Nft proj_hard = project_out(atm_hard, {0, 3, 4, 5}, JumpMode::RepeatSymbol);

		Nft proj_hard_expected{Nft::with_levels({2, {0, 0, 1, 0}}, 4, {0, 1}, {3})};
		proj_hard_expected.delta.add(0, 0, 2);
		proj_hard_expected.delta.add(0, 10, 3);
		proj_hard_expected.delta.add(1, 0, 2);
		proj_hard_expected.delta.add(1, 10, 3);
		proj_hard_expected.delta.add(1, 3, 1);
		proj_hard_expected.delta.add(2, 4, 3);
		proj_hard_expected.delta.add(3, 10, 3);
		proj_hard_expected.delta.add(3, 0, 2);
		proj_hard_expected.delta.add(3, 9, 1);
		CHECK(are_equivalent(proj_hard, proj_hard_expected, JumpMode::AppendDontCares));
	}
}

TEST_CASE("mata::nft::project_to() onto every level keeps the transducer") {
	Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'b', 2);
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		CHECK(project_to(nft, OrdVector<Level>{0, 1}, jump_mode).is_identical(nft));
	}
}

TEST_CASE("mata::nft::project_out() preserves a sole retained post when projecting all nonzero levels") {
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 2, 0, 0}}, 6, {0}, {5})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, EPSILON, 2);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(3, 'b', 4);
		nft.delta.add(4, 'c', 5);
		return nft;
	}()};
	Nft expected{Nft::with_levels({1, {0, 0, 0}}, 3, {0}, {2})};
	expected.delta.add(0, 'a', 1);
	expected.delta.add(1, 'c', 2);

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		const Nft actual{project_out(input, OrdVector<Level>{1, 2}, jump_mode)};
		CHECK(are_equivalent(actual, expected, jump_mode));
	}
}

TEST_CASE("mata::nft::project_out() preserves a sole empty retained post when projecting a nonzero level") {
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		Nft empty_retained{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {0})};
		empty_retained.delta.add(0, EPSILON, 1);
		empty_retained.delta.add(1, EPSILON, 2);
		Nft expected_epsilon{Nft::with_levels({1, {0}}, 1, {0}, {0})};
		CHECK(are_equivalent(project_out(empty_retained, OrdVector<Level>{1}, jump_mode), expected_epsilon, jump_mode));
	}
}

TEST_CASE("mata::nft::project_out() keeps the domain of a symbol-to-symbol map linear") {
	// 0 -s-> s -s-> 0 for every symbol s: each projected state leads back to the state it came from, whose moves it
	//  would otherwise copy, giving the domain n states of n moves each.
	constexpr State num_of_symbols{64};
	Nft input{Nft::with_levels(2, num_of_symbols + 1, {0}, {0})};
	input.levels[0] = 0;
	Nft expected{Nft::with_levels(1, 1, {0}, {0})};
	for (State symbol{1}; symbol <= num_of_symbols; ++symbol) {
		input.levels[symbol] = 1;
		input.delta.add(0, symbol, symbol);
		input.delta.add(symbol, symbol, 0);
		expected.delta.add(0, symbol, 0);
	}
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		const Nft actual{project_to(input, 0, jump_mode)};
		CHECK(are_equivalent(actual, expected, jump_mode));
		CHECK(actual.num_of_states() == 1);
		CHECK(actual.delta.num_of_transitions() == num_of_symbols);
	}
}

TEST_CASE("mata::nft::project_out() handles a linear path across projected levels") {
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, 'a', 3);
		return nft;
	}()};
	const Nft expected{[] {
		Nft nft{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
		nft.delta.add(0, EPSILON, 1);
		return nft;
	}()};

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		for (const auto& levels_to_project : {OrdVector<Level>{1, 2}, OrdVector<Level>{0, 2}}) {
			const Nft actual{project_out(input, levels_to_project, jump_mode)};
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::project_out() handles cycles among input-useless states") {
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, {}, {0}, {0, 3})};
		nft.delta.add(0, 10, 1);
		nft.delta.add(1, EPSILON, 1);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(3, EPSILON, 2);
		return nft;
	}()};
	const Nft expected{Nft::with_levels({1, {0}}, 1, {0}, {0})};

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		for (const auto& levels_to_project : {OrdVector<Level>{1, 2}, OrdVector<Level>{0, 2}}) {
			const Nft actual{project_out(input, levels_to_project, jump_mode)};
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::project_out() keeps a useful path through projected states next to dead cycles") {
	// The useless cycle is still here, but the useful path must give the result a nonempty word: an expected
	//  automaton without transitions (the case above) would also accept a result with no transitions at all.
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0, 0}}, {}, {0}, {0, 4})};
		nft.delta.add(0, 10, 1); // Useful path 0 -a-> 1 -b-> 2 -c-> 4.
		nft.delta.add(1, 11, 2);
		nft.delta.add(2, 12, 4);
		nft.delta.add(1, EPSILON, 1); // Dead cycles.
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(3, EPSILON, 2);
		return nft;
	}()};

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		{ // Projecting the middle levels leaves symbol 10 of the useful path.
			const Nft actual{project_out(input, OrdVector<Level>{1, 2}, jump_mode)};
			CHECK(!actual.is_lang_empty());
			// The useful path's moves plus the epsilon cycles its middle states sit in.
			Nft expected{Nft::with_levels({1, {0, 0, 0}}, 3, {0}, {0, 1, 2})};
			expected.delta.add(0, 10, 1);
			expected.delta.add(1, EPSILON, 2);
			expected.delta.add(2, EPSILON, 2);
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
		{ // Projecting levels 0 and 2 leaves symbol 11, which is on level 1.
			const Nft actual{project_out(input, OrdVector<Level>{0, 2}, jump_mode)};
			CHECK(!actual.is_lang_empty());
			Nft expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {0, 1})};
			expected.delta.add(0, 11, 1);
			// EPSILON on a projected jump stays EPSILON in both modes.
			expected.delta.add(1, EPSILON, 1);
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::project_out() closure fixpoint does not use-after-free") {
	constexpr State A = 0, B = 1, Z = 2;
	constexpr size_t NUM_LEAVES = 32;

	Delta delta;
	delta.add(A, 'a', B);
	delta.add(A, 'b', Z);
	StateSet leaves;
	for (size_t i = 0; i < NUM_LEAVES; ++i) { leaves.insert(static_cast<State>(3 + i)); }
	delta.add(B, 'c', leaves);

	// All states share level 1, which is the level being projected out below.
	const std::vector<Level> levels_v(3 + NUM_LEAVES, 1);
	Nft nft{Nft::with_levels(Levels(2, levels_v), delta, {}, {})};

	Nft result;
	CHECK_NOTHROW(result = project_out(nft, 1));
	CHECK(result.num_of_states() == 0); // Nothing is final, so nothing survives trimming.
}

TEST_CASE("mata::nft::project_out() does not read useful_states out of bounds") {
	Delta delta;
	delta.add(1, 'x', 1);
	Nft nft{Nft::with_levels(Levels(2, {0, 1}), delta, {0}, {0})};

	Nft result;
	CHECK_NOTHROW(result = project_out(nft, 1));
	CHECK(result.num_of_states() == 1);
	CHECK(result.levels.size() == 1);
}

TEST_CASE("mata::nft::project_to()") {
	Nft nft;
	Nft projection;
	Nft expected;

	SECTION("linear") {
		nft = Nft::with_levels({3, {0, 1, 2, 0}}, {}, {0}, {3});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0}}, 2, {0}, {1});
		expected.delta.add(0, 2, 1);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("linear longer") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0, 0}}, {}, {0}, {2});
		expected.delta.add(0, 2, 1);
		expected.delta.add(1, 5, 2);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("linear longer symbol long jump") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(0, 'j', 6);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0, 0}}, {}, {0}, {2});
		expected.delta.add(0, 2, 1);
		expected.delta.add(1, 5, 2);
		expected.delta.add(0, 'j', 2);
		CHECK(nft::are_equivalent(projection, expected));
		expected.delta.add(0, 'b', 2);
		CHECK(!nft::are_equivalent(projection, expected));
	}

	SECTION("cycle longer") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0, 1, 2, 1, 2}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(3, 6, 7);
		nft.delta.add(7, 7, 8);
		nft.delta.add(8, 8, 0);
		nft.delta.add(6, 9, 9);
		nft.delta.add(9, 9, 10);
		nft.delta.add(10, 10, 0);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0, 0}}, {}, {0}, {2});
		expected.delta.add(0, 2, 1);
		expected.delta.add(1, 8, 0);
		expected.delta.add(1, 5, 2);
		expected.delta.add(2, 10, 0);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("cycle longer project to { 0, 2 }") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0, 1, 2, 1, 2}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(3, 6, 7);
		nft.delta.add(7, 7, 8);
		nft.delta.add(8, 8, 0);
		nft.delta.add(6, 9, 9);
		nft.delta.add(9, 9, 10);
		nft.delta.add(10, 10, 0);
		projection = project_to(nft, {0, 2});
		expected = Nft::with_levels({2, {0, 1, 0, 1, 0, 1, 0}}, {}, {0}, {6});
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 2, 3);
		expected.delta.add(3, 6, 4);
		expected.delta.add(3, 3, 5);
		expected.delta.add(4, 8, 0);
		expected.delta.add(5, 5, 6);
		expected.delta.add(6, 9, 7);
		expected.delta.add(7, 10, 0);
		// The expected automaton is the already-unwound projection: it has no consistent level assignment, so
		//  it cannot be unwound again. Compare the flattened relations explicitly (was implicit via the old
		//  silent fallback).
		CHECK(nfa::are_equivalent(projection.to_nfa_copy(), expected.to_nfa_copy()));
	}

	SECTION("cycle longer project to { 0, 2 } with epsilon and dont care symbols") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0, 1, 2, 1, 2}}, {}, {0}, {6});
		nft.delta.add(0, EPSILON, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(3, EPSILON, 7);
		nft.delta.add(7, 7, 8);
		nft.delta.add(8, DONT_CARE, 0);
		nft.delta.add(6, 9, 9);
		nft.delta.add(9, 10, 10);
		nft.delta.add(10, 11, 0);
		projection = project_to(nft, {0, 2});
		expected = Nft::with_levels({2, {0, 1, 0, 0, 1, 1, 0, 1}}, {}, {0}, {6});
		expected.delta.add(0, EPSILON, 1);
		expected.delta.add(1, 2, 3);
		expected.delta.add(3, EPSILON, 4);
		expected.delta.add(3, 3, 5);
		expected.delta.add(4, DONT_CARE, 0);
		expected.delta.add(5, 5, 6);
		expected.delta.add(6, 9, 7);
		expected.delta.add(7, 11, 0);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("self-loop of a state reached over projected levels") {
		nft = Nft::with_levels(2);
		const State p = nft.add_state_with_level(0);
		const State s = nft.add_state_with_level(1);
		const State c = nft.add_state_with_level(0);
		const State d = nft.add_state_with_level(0);
		const State f = nft.add_state_with_level(0);
		nft.initial.insert(p);
		nft.final.insert(f);
		nft.delta.add(p, 'x', s);
		nft.delta.add(s, 'y', c);
		nft.delta.add(s, 'z', d);
		nft.delta.add(c, 'a', c);
		nft.delta.add(c, 'e', f);
		nft.delta.add(d, 'b', f);
		projection = project_to(nft, 0);
		// The loop of c must not let 'b' follow 'a'.
		expected = Nft{nfa::builder::create_from_regex("(xa*e)|(xb)")};
		CHECK(nft::are_equivalent(projection, expected));
		CHECK(!projection.is_in_lang_by_levels({{'x', 'a', 'b'}}));
	}
}

TEST_CASE("mata::nft::project_out() and mata::nft::project_to() keep per-level alphabets in sync") {
	auto a0 = std::make_shared<IntAlphabet>();
	auto a1 = std::make_shared<IntAlphabet>();
	auto a2 = std::make_shared<IntAlphabet>();
	auto a3 = std::make_shared<IntAlphabet>();
	auto alphabets =
		std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2, a3}});

	Delta delta;
	delta.add(0, 0, 1);
	delta.add(1, 1, 2);
	delta.add(2, 2, 3);
	delta.add(3, 3, 4);
	Nft nft(Nft::with_levels({4, {0, 1, 2, 3, 0}}, delta, {0}, {4}, alphabets));

	SECTION("projecting out a middle level shifts the remaining alphabets") {
		Nft proj = project_out(nft, OrdVector<Level>{1}, JumpMode::AppendDontCares);
		REQUIRE(proj.alphabets != nullptr);
		REQUIRE(proj.alphabets->size() == 3);
		CHECK(proj.alphabets->for_level(0) == a0);
		CHECK(proj.alphabets->for_level(1) == a2);
		CHECK(proj.alphabets->for_level(2) == a3);
		// The original alphabets object must stay untouched (no aliasing corruption via the shared_ptr).
		REQUIRE(nft.alphabets->size() == 4);
		CHECK(nft.alphabets->for_level(1) == a1);
		// The AlphabetLevels *container* is legitimately a new object (its contents differ from nft.alphabets'),
		//  but each surviving level's underlying Alphabet instance is still the exact same shared one.
		CHECK(proj.alphabets != nft.alphabets);
		CHECK(a0.use_count() == 3); // local a0 + nft.alphabets' slot + proj.alphabets' slot.
		CHECK(a1.use_count() == 2); // local a1 + nft.alphabets' slot only (dropped from proj).
	}

	SECTION("projecting out non-contiguous levels") {
		Nft proj = project_out(nft, OrdVector<Level>{0, 2}, JumpMode::AppendDontCares);
		REQUIRE(proj.alphabets != nullptr);
		REQUIRE(proj.alphabets->size() == 2);
		CHECK(proj.alphabets->for_level(0) == a1);
		CHECK(proj.alphabets->for_level(1) == a3);
	}

	SECTION("project_to keeps the alphabets of the retained levels") {
		Nft proj = project_to(nft, OrdVector<Level>{1, 3});
		REQUIRE(proj.alphabets != nullptr);
		REQUIRE(proj.alphabets->size() == 2);
		CHECK(proj.alphabets->for_level(0) == a1);
		CHECK(proj.alphabets->for_level(1) == a3);
	}

	SECTION("Global mode alphabets pass through unchanged") {
		auto shared_alphabet = std::make_shared<IntAlphabet>();
		auto global_alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{shared_alphabet});
		Nft global_nft(Nft::with_levels({4, {0, 1, 2, 3, 0}}, delta, {0}, {4}, global_alphabets));

		Nft proj = project_out(global_nft, OrdVector<Level>{1}, JumpMode::AppendDontCares);
		REQUIRE(proj.alphabets != nullptr);
		CHECK(proj.alphabets->mode() == AlphabetLevels::Mode::Global);
		CHECK(proj.alphabets->for_level(0) == shared_alphabet);
		// Global mode is level-count-agnostic, so nothing needed to change: the AlphabetLevels *container* itself
		//  is shared with global_nft, not just its underlying alphabet.
		CHECK(proj.alphabets == global_nft.alphabets);
	}
}

TEST_CASE("mata::nft::insert_level() and mata::nft::insert_levels() keep per-level alphabets in sync") {
	auto a0 = std::make_shared<IntAlphabet>();
	auto a1 = std::make_shared<IntAlphabet>();
	auto a2 = std::make_shared<IntAlphabet>();
	auto alphabets =
		std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2}});

	Delta delta;
	delta.add(0, 0, 1);
	delta.add(1, 1, 2);
	delta.add(2, 2, 3);
	Nft nft(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}, alphabets));

	SECTION("insert_level inserts a null slot at the new level, shifting the rest") {
		Nft output_nft = insert_level(nft, 1, nullptr, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 4);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->at(1) == nullptr);
		CHECK(output_nft.alphabets->for_level(2) == a1);
		CHECK(output_nft.alphabets->for_level(3) == a2);
		// The original alphabets object must stay untouched (no aliasing corruption via the shared_ptr).
		REQUIRE(nft.alphabets->size() == 3);
		// The AlphabetLevels *container* is legitimately a new object, but each level's underlying Alphabet
		//  instance is still the exact same shared one.
		CHECK(output_nft.alphabets != nft.alphabets);
		CHECK(a0.use_count() == 3); // local a0 + nft.alphabets' slot + output_nft.alphabets' slot.
	}

	SECTION("insert_levels inserts null slots at every new position") {
		Nft output_nft = insert_levels(nft, {0, 0, 1, 1, 0, 1}, {}, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 6);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a1);
		CHECK(output_nft.alphabets->at(2) == nullptr);
		CHECK(output_nft.alphabets->at(3) == nullptr);
		CHECK(output_nft.alphabets->for_level(4) == a2);
		CHECK(output_nft.alphabets->at(5) == nullptr);
	}

	SECTION("Global mode alphabets pass through unchanged") {
		auto shared_alphabet = std::make_shared<IntAlphabet>();
		auto global_alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{shared_alphabet});
		Nft global_nft(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}, global_alphabets));

		Nft output_nft = insert_level(global_nft, 1, nullptr, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		CHECK(output_nft.alphabets->mode() == AlphabetLevels::Mode::Global);
		CHECK(output_nft.alphabets->for_level(0) == shared_alphabet);
		// Global mode is level-count-agnostic, so nothing needed to change: the AlphabetLevels *container* itself
		//  is shared with global_nft, not just its underlying alphabet.
		CHECK(output_nft.alphabets == global_nft.alphabets);
	}

	SECTION("insert_level fills the new level's slot with the given alphabet instead of null") {
		auto a3 = std::make_shared<IntAlphabet>();
		Nft output_nft = insert_level(nft, 1, a3, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 4);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a3);
		CHECK(output_nft.alphabets->for_level(2) == a1);
		CHECK(output_nft.alphabets->for_level(3) == a2);
	}

	SECTION("insert_levels fills every new slot with the given alphabets instead of null") {
		auto a3 = std::make_shared<IntAlphabet>();
		auto a4 = std::make_shared<IntAlphabet>();
		auto a5 = std::make_shared<IntAlphabet>();
		Nft output_nft = insert_levels(nft, {0, 0, 1, 1, 0, 1}, {a3, a4, a5}, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 6);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a1);
		CHECK(output_nft.alphabets->for_level(2) == a3);
		CHECK(output_nft.alphabets->for_level(3) == a4);
		CHECK(output_nft.alphabets->for_level(4) == a2);
		CHECK(output_nft.alphabets->for_level(5) == a5);
	}

	SECTION("insert_levels rejects a mismatched number of new_level_alphabets") {
		auto a3 = std::make_shared<IntAlphabet>();
		CHECK_THROWS_AS(insert_levels(nft, {0, 0, 1, 1, 0, 1}, {a3}, JumpMode::AppendDontCares), std::invalid_argument);
	}

	SECTION("insert_level beyond num_of_levels only assigns the alphabet to the requested level") {
		auto a3 = std::make_shared<IntAlphabet>();
		// nft has 3 levels (0, 1, 2); inserting level 4 pads with a new level 3 (no alphabet) before it.
		Nft output_nft = insert_level(nft, 4, a3, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 5);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a1);
		CHECK(output_nft.alphabets->for_level(2) == a2);
		CHECK(output_nft.alphabets->at(3) == nullptr);
		CHECK(output_nft.alphabets->for_level(4) == a3);
	}
}

TEST_CASE("mata::nft::insert_level() regression test for #684") {
	// Reproduces the scenario from https://github.com/VeriFIT/mata/issues/684: inserting a level used to leave its
	//  alphabet slot null, which made any operation resolving a per-level alphabet (e.g. reverse_translate_symbol,
	//  used internally by print_to_dot) throw.
	OnTheFlyAlphabet alph1(std::vector<std::string>{"aa", "b"});
	OnTheFlyAlphabet alph2(std::vector<std::string>{"c", "xy"});
	auto alph1_ptr = std::shared_ptr<Alphabet>(&alph1, [](Alphabet*) {});
	auto alph2_ptr = std::shared_ptr<Alphabet>(&alph2, [](Alphabet*) {});
	auto alphabets = std::make_shared<AlphabetLevels>(
		std::vector<std::shared_ptr<Alphabet>>{alph1_ptr, alph2_ptr}, AlphabetLevels::Mode::MultiLevel
	);
	Nft aut = Nft::with_levels(2, 1, {0}, {0}, alphabets);
	aut.insert_word_by_levels(0, {alph1.translate_word({"aa", "aa", "b"}), alph2.translate_word({"c", "xy", "xy"})});

	Nft inserted = insert_level(aut, 1, alph2_ptr, JumpMode::RepeatSymbol);
	REQUIRE(inserted.alphabets != nullptr);
	CHECK_NOTHROW(inserted.alphabets->for_level(1));
	CHECK(inserted.alphabets->for_level(1) == alph2_ptr);
	// The newly-inserted level's transitions carry DONT_CARE (there is no original data to reuse for it), which
	//  used to make print_to_dot() throw, since DONT_CARE was not special-cased like EPSILON is.
	CHECK_NOTHROW(inserted.print_to_dot());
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

TEST_CASE("mata::nft::insert_level() keeps DONT_CARE padding inside an EPSILON jump under AppendDontCares") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft jumping{Nft::with_levels(2, 2, {0}, {1})};
	jumping.delta.add(0, EPSILON, 1);
	Nft reference{Nft::with_levels(3, 2, {0}, {1})};
	reference.insert_word(0, {EPSILON, DONT_CARE, EPSILON}, 1);

	const Nft inserted{insert_level(jumping, 1, nullptr, jump_mode)};
	CHECK(are_equivalent(inserted, reference, jump_mode));
	CHECK(inserted.is_in_lang_by_levels({{}, {'a'}, {}}, false, jump_mode));
	CHECK_FALSE(inserted.is_in_lang_by_levels({{'a'}, {'a'}, {}}, false, jump_mode));
}

TEST_CASE("mata::nft::insert_level() and mata::nft::insert_levels()") {
	Delta delta;
	Nft input_nft, output_nft, expected_nft;

	SECTION("Linear - jump_mode == JumpMode::AppendDontCares") {
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, DONT_CARE, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 4") {
			output_nft = insert_level(input_nft, 4, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({5, {0, 1, 2, 3, 4, 0}}, 6, {0}, {5});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add levels according to the mask 100011") {
			output_nft = insert_levels(input_nft, {1, 0, 0, 0, 1, 1}, {}, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({6, {0, 1, 2, 3, 4, 5, 0}}, 7, {0}, {6});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}
	}

	SECTION("Linear - default_symbol = DONT_CARE, jump_mode == JumpMode::RepeatSymbol") {
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);

			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, DONT_CARE, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 4") {
			output_nft = insert_level(input_nft, 4);
			expected_nft = Nft::with_levels({5, {0, 1, 2, 3, 4, 0}}, 6, {0}, {5});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);

			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add levels according to the mask 100011") {
			output_nft = insert_levels(input_nft, {1, 0, 0, 0, 1, 1});
			expected_nft = Nft::with_levels({6, {0, 1, 2, 3, 4, 5, 0}}, 7, {0}, {6});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}
	}

	SECTION("loop - default_symbol = DONT_CARE, jump_mode == JumpMode::AppendDontCares") {
		delta.clear();
		delta.add(0, 4, 0);
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(3, 5, 3);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 1, 1}}, 7, {0}, {4});
			expected_nft.delta.add(0, DONT_CARE, 5);
			expected_nft.delta.add(5, 4, 0);
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, DONT_CARE, 6);
			expected_nft.delta.add(6, 5, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 1, 1, 2, 3, 2, 3}}, 11, {0}, {4});
			expected_nft.delta.add(0, 4, 5);
			expected_nft.delta.add(5, DONT_CARE, 7);
			expected_nft.delta.add(7, DONT_CARE, 8);
			expected_nft.delta.add(8, DONT_CARE, 0);
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, DONT_CARE, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, 5, 6);
			expected_nft.delta.add(6, DONT_CARE, 9);
			expected_nft.delta.add(9, DONT_CARE, 10);
			expected_nft.delta.add(10, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 2, 3, 2, 3}}, 9, {0}, {4});
			expected_nft.delta.add(0, 4, 7);
			expected_nft.delta.add(7, DONT_CARE, 8);
			expected_nft.delta.add(8, DONT_CARE, 0);
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, 5, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			expected_nft.delta.add(6, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 3, 3}}, 7, {0}, {4});
			expected_nft.delta.add(0, 4, 5);
			expected_nft.delta.add(5, DONT_CARE, 0);
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			expected_nft.delta.add(4, 5, 6);
			expected_nft.delta.add(6, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add levels according to the mask 1010011") {
			output_nft = insert_levels(input_nft, {1, 0, 1, 0, 0, 1, 1}, {}, JumpMode::AppendDontCares);
			expected_nft =
				Nft::with_levels({7, {0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6}}, 20, {0}, {7});
			expected_nft.delta.add(0, DONT_CARE, 8);
			expected_nft.delta.add(8, 4, 9);
			expected_nft.delta.add(9, DONT_CARE, 10);
			expected_nft.delta.add(10, DONT_CARE, 11);
			expected_nft.delta.add(11, DONT_CARE, 12);
			expected_nft.delta.add(12, DONT_CARE, 13);
			expected_nft.delta.add(13, DONT_CARE, 0);
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 1, 4);
			expected_nft.delta.add(4, 2, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			expected_nft.delta.add(6, DONT_CARE, 7);
			expected_nft.delta.add(7, DONT_CARE, 14);
			expected_nft.delta.add(14, 5, 15);
			expected_nft.delta.add(15, DONT_CARE, 16);
			expected_nft.delta.add(16, DONT_CARE, 17);
			expected_nft.delta.add(17, DONT_CARE, 18);
			expected_nft.delta.add(18, DONT_CARE, 19);
			expected_nft.delta.add(19, DONT_CARE, 7);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}
	}

	SECTION("complex - default_symbol = DONT_CARE, jump_mode == JumpMode::AppendDontCares") {
		delta.clear();
		delta.add(0, 0, 1);
		delta.add(0, 4, 2);
		delta.add(1, 1, 2);
		delta.add(1, 5, 3);
		delta.add(2, 2, 3);
		delta.add(3, 3, 0);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 2, 3, 0, 1, 1, 1}}, 7, {0}, {3});
			expected_nft.delta.add(0, DONT_CARE, 4);
			expected_nft.delta.add(0, DONT_CARE, 5);
			expected_nft.delta.add(4, 0, 1);
			expected_nft.delta.add(5, 4, 2);
			expected_nft.delta.add(1, 5, 3);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 6);
			expected_nft.delta.add(6, 3, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 3, 0, 2, 2, 2, 2}}, 8, {0}, {3});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(0, 4, 6);
			expected_nft.delta.add(1, DONT_CARE, 4);
			expected_nft.delta.add(1, DONT_CARE, 5);
			expected_nft.delta.add(4, 1, 2);
			expected_nft.delta.add(5, 5, 3);
			expected_nft.delta.add(6, DONT_CARE, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, 3, 7);
			expected_nft.delta.add(7, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 0, 2, 3, 2}}, 7, {0}, {3});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(0, 4, 2);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(1, 5, 4);
			expected_nft.delta.add(2, DONT_CARE, 5);
			expected_nft.delta.add(5, 2, 3);
			expected_nft.delta.add(4, DONT_CARE, 3);
			expected_nft.delta.add(3, 3, 6);
			expected_nft.delta.add(6, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 0, 3, 3, 3}}, 7, {0}, {3});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(0, 4, 2);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(1, 5, 4);
			expected_nft.delta.add(2, 2, 5);
			expected_nft.delta.add(5, DONT_CARE, 3);
			expected_nft.delta.add(4, DONT_CARE, 3);
			expected_nft.delta.add(3, 3, 6);
			expected_nft.delta.add(6, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add levels according to the mask 1010011") {
			output_nft = insert_levels(input_nft, {1, 0, 1, 0, 0, 1, 1}, {}, JumpMode::AppendDontCares);
			expected_nft =
				Nft::with_levels({7, {0, 2, 4, 0, 1, 1, 3, 3, 3, 5, 5, 6, 6, 1, 5, 6, 3, 2, 4, 2, 4}}, 21, {0}, {3});
			expected_nft.delta.add(0, DONT_CARE, 5);
			expected_nft.delta.add(5, 0, 1);
			expected_nft.delta.add(0, DONT_CARE, 4);
			expected_nft.delta.add(4, 4, 17);
			expected_nft.delta.add(17, DONT_CARE, 8);
			expected_nft.delta.add(8, DONT_CARE, 2);
			expected_nft.delta.add(1, DONT_CARE, 6);
			expected_nft.delta.add(1, DONT_CARE, 7);
			expected_nft.delta.add(6, 5, 18);
			expected_nft.delta.add(18, DONT_CARE, 9);
			expected_nft.delta.add(9, DONT_CARE, 11);
			expected_nft.delta.add(11, DONT_CARE, 3);
			expected_nft.delta.add(7, 1, 2);
			expected_nft.delta.add(2, 2, 10);
			expected_nft.delta.add(10, DONT_CARE, 12);
			expected_nft.delta.add(12, DONT_CARE, 3);
			expected_nft.delta.add(3, DONT_CARE, 13);
			expected_nft.delta.add(13, 3, 19);
			expected_nft.delta.add(19, DONT_CARE, 16);
			expected_nft.delta.add(16, DONT_CARE, 20);
			expected_nft.delta.add(20, DONT_CARE, 14);
			expected_nft.delta.add(14, DONT_CARE, 15);
			expected_nft.delta.add(15, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}
	}

	SECTION("Testing inner state reuse with JumpMode::RepeatSymbol.") {
		delta.clear();
		delta.add(0, 0, 1);
		delta.add(1, 1, 3);
		delta.add(1, 2, 3);
		delta.add(1, 3, 2);
		delta.add(2, 4, 3);

		input_nft = Nft::with_levels({4, {0, 1, 3, 0}}, delta, {0}, {3});

		output_nft = insert_levels(input_nft, {0, 1, 1, 0, 0, 1, 0}, {}, JumpMode::RepeatSymbol);
		CHECK(output_nft.num_of_states() == 13);
	}

	SECTION("Testing inner state reuse with JumpMode::AppendDontCares.") {
		delta.clear();
		delta.add(0, 0, 1);
		delta.add(1, 1, 3);
		delta.add(1, 2, 3);
		delta.add(1, 3, 2);
		delta.add(2, 4, 3);

		input_nft = Nft::with_levels({4, {0, 1, 3, 0}}, delta, {0}, {3});

		output_nft = insert_levels(input_nft, {0, 1, 1, 0, 0, 1, 0}, {}, JumpMode::AppendDontCares);
		CHECK(output_nft.num_of_states() == 9);
	}
}

TEST_CASE("mata::nft::Nft::insert_word()") {
	Delta delta;
	delta.add(0, 0, 1);
	delta.add(0, 4, 0);
	delta.add(1, 1, 2);
	delta.add(1, 5, 1);
	delta.add(2, 2, 3);
	delta.add(2, 6, 2);
	delta.add(3, 3, 4);
	delta.add(3, 7, 3);

	Nft nft, expected;

	SECTION("Insert 'a'") {
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("tgt is not specified") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {});
			State new_tgt = nft.insert_word(1, {'a'});
			nft.final.insert(new_tgt);

			expected = Nft::with_levels({1, {0, 0, 0, 0}}, 3, {0}, {2});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("Insert 'ab'") {
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("tgt is not specified") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {});
			State new_tgt = nft.insert_word(1, {'a', 'b'});
			nft.final.insert(new_tgt);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, 4, {0}, {3});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("Insert 'abcd'") {
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1, 2, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1, 2, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("tgt is not specified") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {});
			State new_tgt = nft.insert_word(1, {'a', 'b', 'c', 'd'});
			nft.final.insert(new_tgt);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0, 0}}, 6, {0}, {5});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'd', 5);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("add_transition_by_levels()") {
		// States 0, 1, 2 are the level-0 anchors declared upfront; insert_word() between two states with
		//  different levels throws, so the target states cannot be inner states of a previous word.
		nft = Nft::with_levels({3, {0, 0, 0}}, 3);
		nft.add_transition_by_levels(0, {'a', 'b', 'c'}, 1);
		nft.add_transition_by_levels(1, {'d', 'e', 'f'}, 2);

		expected = Nft::with_levels({3, {0, 0, 0, 1, 2, 1, 2}}, {});
		expected.delta.add(0, 'a', 3);
		expected.delta.add(3, 'b', 4);
		expected.delta.add(4, 'c', 1);
		expected.delta.add(1, 'd', 5);
		expected.delta.add(5, 'e', 6);
		expected.delta.add(6, 'f', 2);

		CHECK(are_equivalent(nft, expected));
	}
}

TEST_CASE("mata::nft::Nft::insert_identity()") {
	Nft nft, expected;
	SECTION("Creating an identity on two states (both initial and final) with empty delta.") {
		Delta delta{};
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			nft.insert_identity(0, 'a');
			nft.insert_identity(1, 'b');

			expected = Nft::with_levels({1, {0, 0}}, 2, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 0);
			expected.delta.add(1, 'b', 1);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 2") {
			nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
			nft.insert_identity(0, 'a');
			nft.insert_identity(1, 'b');

			expected = Nft::with_levels({2, {0, 0, 1, 1}}, 4, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'a', 0);
			expected.delta.add(1, 'b', 3);
			expected.delta.add(3, 'b', 1);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}

		SECTION("levels.num_of_levels == 4") {
			nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
			nft.insert_identity(0, 'a', JumpMode::AppendDontCares);
			nft.insert_identity(1, 'b', JumpMode::AppendDontCares);

			expected = Nft::with_levels({4, {0, 0, 1, 1, 2, 2, 3, 3}}, 8, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'a', 4);
			expected.delta.add(4, 'a', 6);
			expected.delta.add(6, 'a', 0);
			expected.delta.add(1, 'b', 3);
			expected.delta.add(3, 'b', 5);
			expected.delta.add(5, 'b', 7);
			expected.delta.add(7, 'b', 1);

			CHECK(are_equivalent(nft, expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("Creating an identity on a state with incoming and outcoming transitions.") {
		Delta delta{};
		delta.add(0, 'a', 1);
		delta.add(1, 'b', 2);

		SECTION("levels.num_of_levels == 1") {
			SECTION("symbols cnt == 1") {
				nft = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, 'c', JumpMode::AppendDontCares);

				expected = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
				expected.delta.add(1, 'c', 1);

				CHECK(are_equivalent(nft, expected, JumpMode::AppendDontCares));
			}

			SECTION("symbols cnt == 2") {
				nft = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, {'c', 'd'});

				expected = Nft::with_levels({1, {0, 0, 0, 0}}, delta, {0}, {2});
				expected.insert_identity(1, 'c');
				expected.insert_identity(1, 'd');

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}
		}

		SECTION("levels.num_of_levels == 2") {
			SECTION("symbols cnt == 1") {
				nft = Nft::with_levels({2, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, 'c');

				expected = Nft::with_levels({2, {0, 0, 0, 1}}, delta, {0}, {2});
				expected.delta.add(1, 'c', 3);
				expected.delta.add(3, 'c', 1);

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}

			SECTION("symbols cnt == 2") {
				nft = Nft::with_levels({2, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, {'c', 'd'}, JumpMode::AppendDontCares);

				expected = Nft::with_levels({2, {0, 0, 0, 1}}, delta, {0}, {2});
				expected.insert_identity(1, 'c', JumpMode::AppendDontCares);
				expected.insert_identity(1, 'd', JumpMode::AppendDontCares);

				CHECK(are_equivalent(nft, expected, JumpMode::AppendDontCares));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("symbols cnt == 1") {
				nft = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, 'c');

				expected = Nft::with_levels({4, {0, 0, 0, 1, 2, 3}}, delta, {0}, {2});
				expected.delta.add(1, 'c', 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, 'c', 5);
				expected.delta.add(5, 'c', 1);

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}

			SECTION("symbols cnt == 4") {
				nft = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, {'c', 'd', 'e', 'f'});

				expected = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
				expected.insert_identity(1, 'c');
				expected.insert_identity(1, 'd');
				expected.insert_identity(1, 'e');
				expected.insert_identity(1, 'f');

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}
		}
	}

	SECTION("Creating an identity on a state with only incoming transitions.") {
		Delta delta{};
		delta.add(0, 'a', 1);
		delta.add(1, 'b', 2);

		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
			nft.insert_identity(2, 'c');

			expected = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
			expected.delta.add(2, 'c', 2);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}

		SECTION("levels.num_of_levels == 2") {
			nft = Nft::with_levels({2, {0, 0, 0}}, delta, {0}, {2});
			nft.insert_identity(2, 'c');

			expected = Nft::with_levels({2, {0, 0, 0, 1}}, delta, {0}, {2});
			expected.delta.add(2, 'c', 3);
			expected.delta.add(3, 'c', 2);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}

		SECTION("levels.num_of_levels == 4") {
			nft = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
			nft.insert_identity(2, 'c');

			expected = Nft::with_levels({4, {0, 0, 0, 1, 2, 3}}, delta, {0}, {2});
			expected.delta.add(2, 'c', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'c', 5);
			expected.delta.add(5, 'c', 2);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}
	}
}

TEST_CASE("mata::nft::Nft::insert_identity() honours the jump mode - issue #791") {
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		for (const size_t num_of_levels : {size_t{1}, size_t{2}, size_t{3}, size_t{4}}) {
			CAPTURE(static_cast<int>(jump_mode), num_of_levels);
			Nft nft{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
			nft.insert_identity(0, {'a', 'b'}, jump_mode);

			// The explicit word loop through fresh inner states, one transition per level.
			Nft word_loop{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
			word_loop.insert_word(0, Word(num_of_levels, 'a'), 0);
			word_loop.insert_word(0, Word(num_of_levels, 'b'), 0);
			CHECK(are_equivalent(nft, word_loop, jump_mode));

			if (jump_mode == JumpMode::RepeatSymbol || num_of_levels == 1) {
				// One full-span self-loop per symbol.
				CHECK(nft.num_of_states() == 1);
				CHECK(nft.delta.num_of_transitions() == 2);
				CHECK(nft.contains_jump_transitions() == (num_of_levels > 1));
			} else {
				CHECK(nft.num_of_states() == 1 + 2 * (num_of_levels - 1));
				CHECK(nft.delta.num_of_transitions() == 2 * num_of_levels);
				CHECK(!nft.contains_jump_transitions());
			}

			for (const Word& word : {Word{}, Word{'a'}, Word{'b', 'a'}, Word{'a', 'a', 'b'}}) {
				CHECK(nft.is_in_lang_by_levels(std::vector<Word>(num_of_levels, word), false, jump_mode));
			}
			// Each level must read the same word: no DONT_CARE padding, no shifted or shortened copy.
			if (num_of_levels > 1) {
				for (const auto& [first, rest] : std::vector<std::pair<Word, Word>>{
						 {{'a'}, {'b'}}, {{'a', 'b'}, {'b', 'a'}}, {{'a'}, {'a', 'a'}}, {{'a'}, {}}, {{'c'}, {'c'}}
					 }) {
					std::vector<Word> level_words(num_of_levels, rest);
					level_words[0] = first;
					CHECK(!nft.is_in_lang_by_levels(level_words, false, jump_mode));
				}
			}
		}
	}

	SECTION("A state on a nonzero level gets the explicit loop in every mode") {
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
			CAPTURE(static_cast<int>(jump_mode));
			Nft nft{Nft::with_levels({2, {0, 1}}, 2, {0}, {0})};
			nft.delta.add(0, 'x', 1);
			nft.delta.add(1, 'y', 0);
			nft.insert_identity(1, 'c', jump_mode);
			CHECK(!nft.contains_jump_transitions());
			CHECK(nft.is_in_lang_by_levels({{'x', 'c'}, {'c', 'y'}}, false, jump_mode));
			CHECK(!nft.is_in_lang_by_levels({{'x', 'c'}, {'y'}}, false, jump_mode));
		}
	}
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

TEST_CASE("mata::nft::Nft::insert_word_by_levels()") {
	Nft nft, expected;

	SECTION("Inserting a word between two states (both initial and final) with empty delta.") {
		Delta delta{};

		SECTION("levels.num_of_levels == 1 && word_part.size() == 1") {
			nft = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			State new_tgt = nft.insert_word_by_levels(0, {{'a'}}, 1);
			CHECK(new_tgt == 1);

			expected = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 1);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 1 && word_part.size() == 2") {
			nft = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}}, 1);
			CHECK(new_tgt == 1);

			expected = Nft::with_levels({1, {0, 0, 0}}, delta, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'b', 1);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 1 && word_part.size() == 4") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0, 1}, {0, 1});
			State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}}, 1);
			CHECK(new_tgt == 1);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'd', 1);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("The source sate and target state are in delta.") {
		Delta delta;
		delta.add(0, 'w', 0);
		delta.add(0, 'y', 1);
		delta.add(1, 'x', 1);
		delta.add(1, 'z', 0);
		SECTION("levels.num_of_levels == 2") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 1);
				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'd', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'f', 5);
				expected.delta.add(5, 'c', 6);
				expected.delta.add(6, 'g', 7);
				expected.delta.add(7, 'd', 8);
				expected.delta.add(8, 'h', 1);

				CHECK(are_equivalent(nft, expected));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}, {'c'}, {'d'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, 'd', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}, {'e', 'f'}, {'g', 'h'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'e', 4);
				expected.delta.add(4, 'g', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'd', 7);
				expected.delta.add(7, 'f', 8);
				expected.delta.add(8, 'h', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(
					0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}, {'i', 'j', 'k', 'l'}, {'m', 'n', 'o', 'p'}}, 1
				);
				CHECK(new_tgt == 1);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, 'm', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, 'n', 9);
				expected.delta.add(9, 'c', 10);
				expected.delta.add(10, 'g', 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, 'o', 13);
				expected.delta.add(13, 'd', 14);
				expected.delta.add(14, 'h', 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, 'p', 1);

				CHECK(are_equivalent(nft, expected));
			}
		}
	}

	SECTION("The target state is not specified.") {
		Delta delta;
		delta.add(0, 'w', 0);
		delta.add(0, 'y', 1);
		delta.add(1, 'x', 1);
		delta.add(1, 'z', 0);

		SECTION("levels.num_of_levels == 2") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({2, {0, 0, 1, 0}}, delta, {0, 1}, {3});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 3);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0}}, delta, {0, 1}, {5});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'd', 5);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0, 1, 0, 1, 0}}, delta, {0, 1}, {9});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'f', 5);
				expected.delta.add(5, 'c', 6);
				expected.delta.add(6, 'g', 7);
				expected.delta.add(7, 'd', 8);
				expected.delta.add(8, 'h', 9);

				CHECK(are_equivalent(nft, expected));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}, {'c'}, {'d'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0}}, delta, {0, 1}, {5});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, 'd', 5);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}, {'e', 'f'}, {'g', 'h'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0}}, delta, {0, 1}, {9});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'e', 4);
				expected.delta.add(4, 'g', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'd', 7);
				expected.delta.add(7, 'f', 8);
				expected.delta.add(8, 'h', 9);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(
					0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}, {'i', 'j', 'k', 'l'}, {'m', 'n', 'o', 'p'}}
				);
				nft.final.insert(new_tgt);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0}}, delta, {0, 1}, {17});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, 'm', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, 'n', 9);
				expected.delta.add(9, 'c', 10);
				expected.delta.add(10, 'g', 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, 'o', 13);
				expected.delta.add(13, 'd', 14);
				expected.delta.add(14, 'h', 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, 'p', 17);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("The lengths of word pats dont have the same length.") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt =
					nft.insert_word_by_levels(0, {{'a', 'b'}, {'e', 'f', 'g', 'h'}, {'i', 'j', 'k', 'l'}, {}});
				nft.final.insert(new_tgt);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0}}, delta, {0, 1}, {17});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, EPSILON, 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, EPSILON, 9);
				expected.delta.add(9, EPSILON, 10);
				expected.delta.add(10, 'g', 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, EPSILON, 13);
				expected.delta.add(13, EPSILON, 14);
				expected.delta.add(14, 'h', 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, EPSILON, 17);

				CHECK(are_equivalent(nft, expected));
			}
		}
	}

	SECTION("The lengths of word parts dont have to match.") {
		Delta delta;
		delta.add(0, 'w', 0);
		delta.add(0, 'y', 1);
		delta.add(1, 'x', 1);
		delta.add(1, 'z', 0);

		SECTION("levels.num_of_levels == 2") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{}, {'b'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, EPSILON, 2);
				expected.delta.add(2, 'b', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}, {'e'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, EPSILON, 5);
				expected.delta.add(5, 'c', 6);
				expected.delta.add(6, EPSILON, 7);
				expected.delta.add(7, 'd', 8);
				expected.delta.add(8, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {}, {'c'}, {}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, EPSILON, 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'c', 'd'}, {}, {'g'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, EPSILON, 4);
				expected.delta.add(4, 'g', 5);
				expected.delta.add(5, EPSILON, 6);
				expected.delta.add(6, 'd', 7);
				expected.delta.add(7, EPSILON, 8);
				expected.delta.add(8, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt =
					nft.insert_word_by_levels(0, {{}, {'e', 'f'}, {'i', 'j', 'k', 'l'}, {'m', 'n', 'o', 'p'}}, 1);
				CHECK(new_tgt == 1);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, EPSILON, 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, 'm', 5);
				expected.delta.add(5, EPSILON, 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, 'n', 9);
				expected.delta.add(9, EPSILON, 10);
				expected.delta.add(10, EPSILON, 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, 'o', 13);
				expected.delta.add(13, EPSILON, 14);
				expected.delta.add(14, EPSILON, 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, 'p', 1);

				CHECK(are_equivalent(nft, expected));
			}
		}
	}

	SECTION("begin insertion from levels != 0") {
		SECTION("from level 1") {
			nft = Nft{};
			nft.levels.num_of_levels = 3;
			const State state_lvl1{nft.add_state_with_level(1)};
			const State target{nft.insert_word_by_levels(state_lvl1, {{'a', 'b', 'c'}, {'d', 'e'}, {'f'}})};
			CHECK(nft.levels[target] == 1);
			expected = Nft{};
			expected.levels.num_of_levels = 3;
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'f', 4);
			expected.delta.add(4, 'b', 5);
			expected.delta.add(5, 'e', 6);
			expected.delta.add(6, EPSILON, 7);
			expected.delta.add(7, 'c', 8);
			expected.delta.add(8, EPSILON, 9);
			expected.delta.add(9, EPSILON, 10);
			expected.levels.set({0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1});
			CHECK(are_equivalent(nft, expected));
		}

		SECTION("from level 2") {
			nft = Nft{};
			nft.levels.num_of_levels = 3;
			const State state_lvl2{nft.add_state_with_level(2)};
			const State target{nft.insert_word_by_levels(state_lvl2, {{'a', 'b', 'c'}, {'d', 'e'}, {'f'}})};
			CHECK(nft.levels[target] == 2);
			expected = Nft{};
			expected.levels.num_of_levels = 3;
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'f', 4);
			expected.delta.add(4, 'b', 5);
			expected.delta.add(5, 'e', 6);
			expected.delta.add(6, EPSILON, 7);
			expected.delta.add(7, 'c', 8);
			expected.delta.add(8, EPSILON, 9);
			expected.delta.add(9, EPSILON, 10);
			expected.levels.set({0, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2});
			CHECK(are_equivalent(nft, expected));
		}
	}
}

TEST_CASE("mata::nft::Nft::apply()") {
	SECTION("replace reluctant regex NFT") {
		Nfa nfa = nfa::builder::create_from_regex("da+b+ce");
		mata::EnumAlphabet alphabet{'a', 'b', 'c', 'd', 'e', 'f'};
		Nft nft{mata::applications::strings::replace::replace_reluctant_regex("a+b+c", {'f'}, &alphabet)};
		Nft nft_applied_nfa{nft.apply(nfa, 0, true, mata::nft::JumpMode::NoJump)};
		Nfa result{nft_applied_nfa.to_nfa_move()};
		result.remove_epsilon();
		result.trim();
		Nfa expected{};
		expected.initial.insert(0);
		expected.delta.add(0, 'd', 1);
		expected.delta.add(1, 'f', 2);
		expected.delta.add(2, 'e', 3);
		expected.final.insert(3);
		CHECK(nfa::are_equivalent(result, expected));
	}

	SECTION("replace reluctant literal NFT") {
		Nfa nfa = nfa::builder::create_from_regex("dabce");
		mata::EnumAlphabet alphabet{'a', 'b', 'c', 'd', 'e', 'f'};
		Nft nft{mata::applications::strings::replace::replace_reluctant_literal({'a', 'b', 'c'}, {'f'}, &alphabet)};
		Nft nft_applied_nfa{nft.apply(nfa, 0, true, JumpMode::NoJump)};
		Nfa result{nft_applied_nfa.to_nfa_move()};
		result.remove_epsilon();
		result.trim();
		Nfa expected{};
		expected.initial.insert(0);
		expected.delta.add(0, 'd', 1);
		expected.delta.add(1, 'f', 2);
		expected.delta.add(2, 'e', 3);
		expected.final.insert(3);
		CHECK(nfa::are_equivalent(result, expected));
	}

	SECTION("long literal image and preimage with silent rounds") {
		Nft nft{Nft::with_levels({2, {0, 0, 1, 1, 1, 0}}, 6, {0}, {1})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'b', 1);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(3, 'b', 5); // Matching but dead nondeterministic branch.
		nft.delta.add(1, EPSILON, 4);
		nft.delta.add(4, EPSILON, 1); // A cycle consuming neither tape.
		// Dead alternatives on the first round make this a large product without growing the expected image.
		for (size_t i{0}; i < 512; ++i) {
			const State dead{nft.add_state_with_level(1)};
			nft.delta.add(0, 'a', dead);
		}
		const mata::Word input(4'096, 'a'), output(4'096, 'b');
		const auto input_nfa{nfa::builder::create_single_word_nfa(input)};
		const auto output_nfa{nfa::builder::create_single_word_nfa(output)};
		for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::NoJump, JumpMode::AppendDontCares}) {
			CHECK(nfa::are_equivalent(nft.apply(input, 0, true, mode).to_nfa_move(), output_nfa));
			CHECK(nfa::are_equivalent(nft.apply(output, 1, true, mode).to_nfa_move(), input_nfa));
		}
		auto rejected{input};
		rejected.back() = 'c';
		CHECK(nft.apply(rejected).is_lang_empty());
	}

	SECTION("apply with 5 tapes") {
		Nfa nfa = nfa::builder::create_from_regex("(a|b)*");
		Nft nft{Nft::with_levels({5, {0, 0}}, 1, {0}, {0})};
		nft.insert_identity(0, 'a', JumpMode::NoJump);
		CHECK(nft.apply(nfa, 0, true, JumpMode::NoJump).levels.num_of_levels == 4);
		CHECK(nft.apply(nfa, 3, false, JumpMode::NoJump).levels.num_of_levels == 5);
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

TEST_CASE("mata::nft::Nft::unwind_jumps() validates level metadata") {
	SECTION("a short level vector is rejected instead of silently returning the transducer") {
		Nft nft{Nft::with_levels({2, {0, 1}}, 2, {0}, {1})};
		nft.delta.add(0, 'a', 1);
		// Add a state outside the level vector.
		nft.delta.add(0, 'b', 3);
		nft.final = {1, 3};
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
		REQUIRE_THROWS_AS(nft.unwind_jumps_inplace({DONT_CARE}), std::invalid_argument);
	}

	SECTION("a level at or above the number of levels is rejected") {
		Nft nft{Nft::with_levels(3, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.levels[2] = static_cast<Level>(nft.levels.num_of_levels);
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
	}

	SECTION("a transition back from the last level is rejected instead of unwound to a level that does not exist") {
		// 2 -> 1 walks over levels 2 and 0 without stopping at a level-0 state; unwinding gave its inner state level 3.
		Nft nft{Nft::with_levels({3, {0, 1, 2}}, 3, {0}, {0})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 1);
		nft.delta.add(2, 'a', 0);
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
		REQUIRE_THROWS_AS(nft.unwind_jumps_inplace({'a'}), std::invalid_argument);
	}

	SECTION("a transition that stays on its nonzero level is rejected") {
		Nft nft{Nft::with_levels({2, {0, 1, 1}}, 3, {0}, {0})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 0);
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
	}

	SECTION("an empty transducer has trivially consistent levels") {
		Nft nft{Nft::with_levels(2)};
		CHECK(nft.unwind_jumps().is_lang_empty());
	}
}

TEST_CASE("mata::nft inclusion and equivalence validate level metadata") {
	// The two-level relation {(a, a)}.
	Nft valid{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	valid.delta.add(0, 'a', 1);
	valid.delta.add(1, 'a', 2);
	const auto require_rejected = [&](const Nft& malformed) {
		for (const std::string algorithm : {"naive", "antichains"}) {
			const ParameterMap params{{"algorithm", algorithm}};
			CHECK_THROWS_AS(
				is_included(malformed, valid, nullptr, JumpMode::RepeatSymbol, params), std::invalid_argument
			);
			CHECK_THROWS_AS(
				is_included(valid, malformed, nullptr, JumpMode::RepeatSymbol, params), std::invalid_argument
			);
			CHECK_THROWS_AS(are_equivalent(malformed, valid, JumpMode::RepeatSymbol, params), std::invalid_argument);
			CHECK_THROWS_AS(are_equivalent(valid, malformed, JumpMode::RepeatSymbol, params), std::invalid_argument);
		}
	};

	SECTION("the operands are well-formed") {
		CHECK(is_included(valid, valid));
		CHECK(are_equivalent(valid, valid));
	}

	SECTION("a missing level vector is rejected") {
		Nft missing{Nft::with_levels(2)};
		missing.delta.add(0, 'a', 1);
		missing.delta.add(1, 'a', 2);
		missing.initial = {0};
		missing.final = {2};
		REQUIRE(missing.levels.empty());
		require_rejected(missing);
	}

	SECTION("a short level vector is rejected") {
		Nft short_levels{Nft::with_levels({2, {0, 1}}, 2, {0}, {2})};
		short_levels.delta.add(0, 'a', 1);
		short_levels.delta.add(1, 'a', 2);
		require_rejected(short_levels);
	}

	SECTION("a level at or above the number of levels is rejected") {
		Nft out_of_range{valid};
		out_of_range.levels[1] = static_cast<Level>(out_of_range.levels.num_of_levels);
		require_rejected(out_of_range);
	}

	SECTION("an initial state above level 0 is rejected") {
		Nft initial_at_one{valid};
		initial_at_one.initial.insert(1);
		require_rejected(initial_at_one);
	}

	SECTION("a final state above level 0 is rejected") {
		Nft final_at_one{valid};
		final_at_one.final.insert(1);
		require_rejected(final_at_one);
	}

	SECTION("malformed levels are rejected before the level counts are compared") {
		Nft out_of_range{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		out_of_range.delta.add(0, 'a', 1);
		out_of_range.delta.add(1, 'a', 2);
		out_of_range.delta.add(2, 'a', 3);
		out_of_range.levels[2] = 3;
		require_rejected(out_of_range);
	}

	SECTION("a transition that reaches neither a higher level nor level 0 is rejected") {
		Nft same_level{valid};
		same_level.delta.add(1, 'b', 1);
		require_rejected(same_level);
	}
}

TEST_CASE("mata::nft complement() and is_universal() accept only layered transducers") {
	const OrdVector<Symbol> symbols{'a', 'b'};
	const EnumAlphabet alphabet{symbols};
	SECTION("a transition back from the last level is rejected") {
		// Its complement used to hold a state on level 3 of 3, on which is_in_lang() crashed.
		Nft wrapping{Nft::with_levels({3, {0, 1, 2}}, 3, {0}, {0})};
		wrapping.delta.add(0, 'a', 1);
		wrapping.delta.add(1, 'a', 2);
		wrapping.delta.add(2, 'a', 1);
		wrapping.delta.add(2, 'b', 0);
		CHECK_THROWS_AS(complement(wrapping, symbols), std::invalid_argument);
		CHECK_THROWS_AS(wrapping.is_universal(alphabet), std::invalid_argument);
	}

	SECTION("a final state above level 0 is rejected also when jumps are read directly") {
		Nft final_at_one{Nft::with_levels({3, {0, 1, 0}}, 3, {0}, {2})};
		final_at_one.delta.add(0, 'a', 1);
		final_at_one.delta.add(1, 'a', 2);
		final_at_one.final.insert(1);
		CHECK_THROWS_AS(complement(final_at_one, symbols), std::invalid_argument);
		CHECK_THROWS_AS(final_at_one.is_universal(alphabet), std::invalid_argument);
	}

	SECTION("the complement of a transducer without initial states is layered and universal") {
		Nft empty{Nft::with_levels(3)};
		const Nft complemented{complement(empty, symbols)};
		CHECK(complemented.is_universal(alphabet));
		CHECK(complemented.is_in_lang({'a', 'b', 'a'}));
	}
}

TEST_CASE("mata::nft::Nft::unwind_jumps() on a transducer without jumps or DONT_CARE") {
	// Every transition advances exactly one level and no DONT_CARE is expanded: unwinding is an identity.
	Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'b', 2);
	nft.delta.add(2, 'c', 3);
	const Nft unwound{nft.unwind_jumps(OrdVector<Symbol>{49, 50})};
	CHECK(unwound.is_lang_empty() == nft.is_lang_empty());
	CHECK(unwound.num_of_states() == nft.num_of_states());
	CHECK(unwound.delta.num_of_transitions() == nft.delta.num_of_transitions());
}

TEST_CASE("mata::nft::Nft::wind_jumps()") {
	SECTION("a chain repeating one symbol becomes one jump under RepeatSymbol") {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 3);
		Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(wound, nft, JumpMode::RepeatSymbol));
		wound.trim();
		CHECK(wound.num_of_states() == 2);
		CHECK(wound.delta.num_of_transitions() == 1);
		CHECK(wound.contains_jump_transitions());
		// The jump does not read (a, DONT_CARE, DONT_CARE), so AppendDontCares has nothing to collapse.
		CHECK(nft.wind_jumps(JumpMode::AppendDontCares).delta.num_of_transitions() == 3);
	}

	SECTION("a symbol followed by DONT_CARE becomes one jump under AppendDontCares") {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, DONT_CARE, 2);
		nft.delta.add(2, DONT_CARE, 3);
		Nft wound{nft.wind_jumps(JumpMode::AppendDontCares)};
		CHECK(are_equivalent(wound, nft, JumpMode::AppendDontCares));
		wound.trim();
		CHECK(wound.delta.num_of_transitions() == 1);
		CHECK(wound.delta.contains(0, 'a', 1));
		// Under RepeatSymbol, only the DONT_CARE tail collapses.
		Nft repeated{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(repeated, nft, JumpMode::RepeatSymbol));
		repeated.trim();
		CHECK(repeated.delta.num_of_transitions() == 2);
	}

	SECTION("an EPSILON jump reads EPSILON on every level under AppendDontCares") {
		// It is the compact way to change state without reading anything, on every tape and over every level.
		Nft jump{Nft::with_levels({3, {0, 0}}, 2, {0}, {1})};
		jump.delta.add(0, EPSILON, 1);
		const Nft unwound{jump.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)};
		CHECK(are_equivalent(unwound, jump, JumpMode::AppendDontCares));
		CHECK(unwound.contains_jump_transitions() == false);
		for (const auto& post : unwound.delta) {
			for (const auto& symbol_post : post) { CHECK(symbol_post.symbol == EPSILON); }
		}
		for (const Nft* const automaton : std::initializer_list<const Nft*>{&jump, &unwound}) {
			CHECK(automaton->is_in_lang_by_levels({Word{}, Word{}, Word{}}, false, JumpMode::AppendDontCares));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{'a'}, Word{'b'}}, false, JumpMode::AppendDontCares));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{}, Word{'b'}}, false, JumpMode::AppendDontCares));
			CHECK(automaton->is_in_lang_prefix_by_levels({Word{}, Word{'a'}, Word{}}, JumpMode::AppendDontCares));
		}
		CHECK(jump.is_in_lang_by_levels({Word{}, Word{}, Word{}}, false, JumpMode::RepeatSymbol));
	}

	SECTION("EPSILON followed by DONT_CARE never winds into one EPSILON jump under AppendDontCares") {
		// The chain reads a symbol on level 1, but an EPSILON jump reads EPSILON everywhere.
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, DONT_CARE, 2);
		const Nft wound{nft.wind_jumps(JumpMode::AppendDontCares)};
		CHECK(wound.delta.contains(0, EPSILON, 1));
		CHECK(!wound.delta.contains(0, EPSILON, 2));
		for (const Nft* const automaton : std::initializer_list<const Nft*>{&nft, &wound}) {
			CHECK(automaton->is_in_lang_by_levels({Word{}, Word{'a'}}, false, JumpMode::AppendDontCares));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{}}, false, JumpMode::AppendDontCares));
		}
	}

	SECTION("an EPSILON chain becomes one EPSILON jump under AppendDontCares") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		const Nft wound{nft.wind_jumps(JumpMode::AppendDontCares)};
		CHECK(are_equivalent(wound, nft, JumpMode::AppendDontCares));
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
			CHECK(are_equivalent(wound, nft, jump_mode));
			CHECK(wound.is_in_lang_by_levels({Word{}, Word{}}, false, jump_mode));
			CHECK(nft.is_in_lang_by_levels({Word{}, Word{}}, false, jump_mode));
		}
	}

	SECTION("a single-symbol post reads EPSILON on the crossed levels of an EPSILON jump") {
		Nft jump{Nft::with_levels({3, {0, 0}}, 2, {0}, {1})};
		jump.delta.add(0, EPSILON, 1);
		CHECK(jump.post(StateSet{0}, 'a', 1, EpsilonClosureOpt::None, JumpMode::AppendDontCares) == StateSet{});
		CHECK(jump.post(StateSet{0}, EPSILON, 1, EpsilonClosureOpt::None, JumpMode::AppendDontCares) == StateSet{1});
		CHECK(jump.post(StateSet{0}, EPSILON, 1, EpsilonClosureOpt::None, JumpMode::RepeatSymbol) == StateSet{1});
	}

	SECTION("an EPSILON chain becomes one EPSILON jump under RepeatSymbol") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		const Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(wound.delta.contains(0, EPSILON, 2));
		for (const Nft* const automaton : std::initializer_list<const Nft*>{&nft, &wound}) {
			CHECK(automaton->is_in_lang_by_levels({Word{}, Word{}}, false, JumpMode::RepeatSymbol));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{'a'}}, false, JumpMode::RepeatSymbol));
		}
	}

	SECTION("a state reached by different symbols is skipped only by the matching one") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'b', 1);
		nft.delta.add(1, 'a', 2);
		const Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(wound, nft, JumpMode::RepeatSymbol));
		CHECK(wound.delta.contains(0, 'a', 2));
		CHECK(wound.delta.contains(0, 'b', 1));
		CHECK(!wound.delta.contains(0, 'a', 1));
	}

	SECTION("a state reading several symbols is kept") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(1, 'b', 2);
		const Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(wound.delta.num_of_transitions() == 3);
		CHECK(!wound.contains_jump_transitions());
	}

	SECTION("NoJump leaves the transducer unchanged") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		CHECK(nft.wind_jumps(JumpMode::NoJump).delta.num_of_transitions() == 2);
	}
}

TEST_CASE("mata::nft::Nft::unwind_jumps() reads a DONT_CARE among other replacements as no letter") {
	// A DONT_CARE over one level, then a DONT_CARE jump over levels 1 and 2.
	Nft nft{Nft::with_levels({3, {0, 1, 0}}, 3, {0}, {2})};
	nft.delta.add(0, DONT_CARE, 1);
	nft.delta.add(1, DONT_CARE, 2);
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		const Nft with_dont_care{nft.unwind_jumps({'a', DONT_CARE}, jump_mode)};
		CHECK(with_dont_care.delta.get_used_symbols() == OrdVector<Symbol>{'a'});
		CHECK(nfa::are_equivalent(with_dont_care.to_nfa_copy(), nft.unwind_jumps({'a'}, jump_mode).to_nfa_copy()));
	}
}

TEST_CASE("mata::nft::Nft::to_nfa_update_copy() flattens exactly as unwind_jumps()") {
	const OrdVector<Symbol> symbols{'a', 'b'};
	const auto require_flattened_as_unwound = [&](const Nft& nft, const OrdVector<Symbol>& replacements) {
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
			const mata::nfa::Nfa flattened{nft.to_nfa_update_copy(replacements, jump_mode)};
			const mata::nfa::Nfa unwound{nft.unwind_jumps(replacements, jump_mode).to_nfa_copy()};
			CHECK(flattened.is_identical(unwound));
		}
	};
	// The three-level relation {(a, b, a)} plus DONT_CARE on the second level.
	Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'b', 2);
	nft.delta.add(2, 'a', 3);

	SECTION("nothing to unwind: a copy of the transducer") {
		require_flattened_as_unwound(nft, symbols);
		CHECK(nft.to_nfa_update_copy(symbols).is_identical(nft.to_nfa_copy()));
	}

	SECTION("DONT_CARE kept as its own replacement") {
		nft.delta.add(1, DONT_CARE, 2);
		require_flattened_as_unwound(nft, {DONT_CARE});
		CHECK(nft.to_nfa_update_copy({DONT_CARE}).is_identical(nft.to_nfa_copy()));
	}

	SECTION("DONT_CARE spelled out") {
		nft.delta.add(1, DONT_CARE, 2);
		require_flattened_as_unwound(nft, symbols);
		// 1 -b-> 2 and 1 -DONT_CARE-> 2 become 1 -a-> 2 and 1 -b-> 2.
		CHECK(nft.to_nfa_update_copy(symbols).delta.num_of_transitions() == 4);
	}

	SECTION("a jump") {
		nft.delta.add(0, 'b', 3);
		require_flattened_as_unwound(nft, symbols);
		CHECK(nft.to_nfa_update_copy(symbols).num_of_states() == 6);
	}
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
