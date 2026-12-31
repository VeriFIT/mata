#include <cstddef>
#include <limits>
#include <stdexcept>
#include <string>

#include <catch2/catch_test_macros.hpp>

#include "mata/alphabet.hh"
#include "mata/nfa/builder.hh"
#include "mata/ta/ta.hh"

using mata::OnTheFlyAlphabet;
using mata::nfa::Nfa;
using mata::nfa::State;
using mata::nfa::builder::NameStateMap;

TEST_CASE("mata::ffi: numbers of no state") {
	constexpr State NO_STATE{std::numeric_limits<State>::max()};

	SECTION("a name with such a number gets a new state") {
		for (const std::string name : {"q1", "sink"}) {
			CAPTURE(name);
			OnTheFlyAlphabet alphabet{};
			NameStateMap states{{name, NO_STATE}, {"other", 3}};
			const std::string text{"@NFA-explicit\n%Initial " + name + "\n%Final \\true\n" + name + " a r\n"};
			const Nfa nfa{mata::nfa::builder::parse_from_mata(text, &alphabet, &states)};
			CHECK(nfa.num_of_states() <= 4);
			CHECK(nfa.initial.size() == 1);
			CHECK(!nfa.final.contains(NO_STATE));
			CHECK(nfa.is_in_lang(mata::Word{alphabet["a"]}));
		}
	}

	SECTION("a tree automaton with too many states") {
		if constexpr (sizeof(State) < sizeof(std::size_t)) {
			const mata::ta::Ta automaton{mata::ta::Delta{}, mata::StateSet{}, std::size_t{NO_STATE} + 1};
			CHECK_THROWS_AS(automaton.is_lang_empty(), std::overflow_error);
		}
	}
}
