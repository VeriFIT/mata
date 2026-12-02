/* bdd.cc -- Tests for BDD-style automata.
 */

#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/bdd/bdd.hh"
#include "mata/nfa/nfa.hh"

using namespace mata::bdd;
using mata::Symbol;
using mata::Word;
using mata::nfa::Nfa;

namespace {

/// Whether @p bdd accepts the word of bit vectors @p letters, read as their bits one by one.
bool accepts(const Bdd& bdd, const std::vector<std::vector<Symbol>>& letters) {
	Bdd unpacked{bdd};
	unpacked.unpack();
	const Nfa bits{unpacked.delta, unpacked.initial, unpacked.final};
	Word word{};
	for (const std::vector<Symbol>& letter : letters) { word.insert(word.end(), letter.begin(), letter.end()); }
	return bits.is_in_lang(word);
}

/// The automaton over two levels for "the first bit is 1": the bit on level 1 is skipped by a jump.
Bdd first_bit_is_one() {
	Bdd bdd{2};
	const State state{bdd.add_state_with_level(0)};
	bdd.initial.insert(state);
	bdd.final.insert(state);
	bdd.delta.add(state, ONE, state);
	return bdd;
}

/// The automaton over three levels for "the bit on level 2 is 1", with all the levels spelled out.
Bdd last_bit_is_one_unpacked() {
	Bdd bdd{3};
	const State start{bdd.add_state_with_level(0)};
	const State first{bdd.add_state_with_level(1)};
	const State second{bdd.add_state_with_level(2)};
	bdd.initial.insert(start);
	bdd.final.insert(start);
	bdd.delta.add(start, ZERO, first);
	bdd.delta.add(start, ONE, first);
	bdd.delta.add(first, ZERO, second);
	bdd.delta.add(first, ONE, second);
	bdd.delta.add(second, ONE, start);
	return bdd;
}

} // namespace

TEST_CASE("mata::bdd::Bdd::is_valid()") {
	SECTION("A jump to the end of the letter") { CHECK(first_bit_is_one().is_valid()); }

	SECTION("Transitions going down within a letter") {
		Bdd bdd{3};
		const State start{bdd.add_state_with_level(0)};
		const State high{bdd.add_state_with_level(2)};
		const State low{bdd.add_state_with_level(1)};
		bdd.initial.insert(start);
		bdd.delta.add(start, ZERO, high);
		bdd.delta.add(high, ZERO, low);
		CHECK(!bdd.is_valid());
	}

	SECTION("A final state with a level other than 0") {
		Bdd bdd{2};
		const State start{bdd.add_state_with_level(0)};
		const State inner{bdd.add_state_with_level(1)};
		bdd.initial.insert(start);
		bdd.final.insert(inner);
		bdd.delta.add(start, ZERO, inner);
		CHECK(!bdd.is_valid());
	}

	SECTION("A symbol other than a bit") {
		Bdd bdd{1};
		const State start{bdd.add_state_with_level(0)};
		bdd.initial.insert(start);
		bdd.delta.add(start, 2, start);
		CHECK(!bdd.is_valid());
	}
}

TEST_CASE("mata::bdd::Bdd jumps read any bits on the skipped levels") {
	const Bdd bdd{first_bit_is_one()};
	CHECK(bdd.contains_jump_transitions());
	CHECK(accepts(bdd, {}));
	CHECK(accepts(bdd, {{1, 0}}));
	CHECK(accepts(bdd, {{1, 1}, {1, 0}}));
	CHECK(!accepts(bdd, {{0, 1}}));
	CHECK(!accepts(bdd, {{1, 1}, {0, 0}}));
}

TEST_CASE("mata::bdd::Bdd::unpack() and pack()") {
	SECTION("Unpacking removes the jumps and keeps the language") {
		Bdd unpacked{first_bit_is_one()};
		unpacked.unpack();
		CHECK(unpacked.is_valid());
		CHECK(!unpacked.contains_jump_transitions());
		CHECK(unpacked.is_deterministic());
		CHECK(accepts(unpacked, {{1, 0}, {1, 1}}));
		CHECK(!accepts(unpacked, {{0, 1}}));
	}

	SECTION("Packing an unpacked automaton gives back the jumps") {
		Bdd packed{last_bit_is_one_unpacked()};
		packed.pack();
		CHECK(packed.is_valid());
		CHECK(packed.is_packed());
		CHECK(packed.is_deterministic());
		CHECK(packed.contains_jump_transitions());
		// The start state skips the two don't-care levels and reads the last bit.
		CHECK(packed.num_of_states() == 2);
		CHECK(accepts(packed, {{0, 1, 1}, {1, 0, 1}}));
		CHECK(!accepts(packed, {{1, 1, 0}}));
	}

	SECTION("Unpacking and packing again gives an automaton of the same size") {
		Bdd packed{last_bit_is_one_unpacked()};
		packed.pack();
		Bdd repacked{packed};
		repacked.unpack();
		repacked.pack();
		CHECK(repacked.num_of_states() == packed.num_of_states());
		CHECK(repacked.delta.num_of_transitions() == packed.delta.num_of_transitions());
	}

	SECTION("A nondeterministic automaton is packed by removing the redundant states only") {
		Bdd bdd{2};
		const State start{bdd.add_state_with_level(0)};
		const State inner{bdd.add_state_with_level(1)};
		const State other{bdd.add_state_with_level(0)};
		bdd.initial.insert(start);
		bdd.final.insert(start);
		bdd.final.insert(other);
		bdd.delta.add(start, ZERO, inner);
		bdd.delta.add(start, ZERO, other);
		bdd.delta.add(inner, ZERO, start);
		bdd.delta.add(inner, ONE, start);
		bdd.delta.add(other, ONE, start);
		bdd.pack();
		CHECK(bdd.is_valid());
		CHECK(bdd.is_packed());
		CHECK(accepts(bdd, {{0, 1}}));
		CHECK(accepts(bdd, {{0, 0}}));
		CHECK(!accepts(bdd, {{1, 0}}));
	}

	SECTION("States whose equivalence depends on a state in a cycle through them becoming redundant") {
		// Both final states accept every word: one reads any letter by a jump, the other one through a state on level
		//  1 whose transitions lead to both of them.
		Bdd bdd{2};
		const State through{bdd.add_state_with_level(0)};
		const State inner{bdd.add_state_with_level(1)};
		const State jumping{bdd.add_state_with_level(0)};
		bdd.initial.insert(through);
		bdd.final.insert(through);
		bdd.final.insert(jumping);
		bdd.delta.add(through, ZERO, inner);
		bdd.delta.add(through, ONE, inner);
		bdd.delta.add(inner, ZERO, through);
		bdd.delta.add(inner, ONE, jumping);
		bdd.delta.add(jumping, ZERO, jumping);
		bdd.delta.add(jumping, ONE, jumping);
		bdd.pack();
		CHECK(bdd.is_packed());
		CHECK(bdd.num_of_states() == 1);
		CHECK(accepts(bdd, {{0, 1}, {1, 0}}));
	}

	SECTION("The empty language") {
		Bdd bdd{2};
		bdd.initial.insert(bdd.add_state_with_level(0));
		bdd.pack();
		CHECK(bdd.is_lang_empty());
	}
}

TEST_CASE("mata::bdd operations on small automata") {
	const Bdd first_one{first_bit_is_one()};
	Bdd second_one{2};
	{
		const State start{second_one.add_state_with_level(0)};
		const State inner{second_one.add_state_with_level(1)};
		second_one.initial.insert(start);
		second_one.final.insert(start);
		second_one.delta.add(start, ZERO, inner);
		second_one.delta.add(start, ONE, inner);
		second_one.delta.add(inner, ONE, start);
		second_one.pack();
	}

	SECTION("Intersection") {
		const Bdd result{intersection(first_one, second_one)};
		CHECK(result.is_valid());
		CHECK(result.is_deterministic());
		CHECK(accepts(result, {{1, 1}, {1, 1}}));
		CHECK(!accepts(result, {{1, 0}}));
		CHECK(!accepts(result, {{0, 1}}));
	}

	SECTION("Union keeps determinism") {
		const Bdd result{union_det(first_one, second_one)};
		CHECK(result.is_valid());
		CHECK(result.is_deterministic());
		CHECK(accepts(result, {{1, 0}, {1, 1}}));
		CHECK(accepts(result, {{0, 1}, {1, 1}}));
		CHECK(!accepts(result, {{0, 0}}));
		CHECK(!accepts(result, {{1, 0}, {0, 1}}));
	}

	SECTION("Complement") {
		const Bdd result{complement(first_one)};
		CHECK(result.is_valid());
		CHECK(result.is_deterministic());
		CHECK(!accepts(result, {}));
		CHECK(accepts(result, {{0, 1}}));
		CHECK(accepts(result, {{1, 1}, {0, 0}}));
		CHECK(!accepts(result, {{1, 0}, {1, 1}}));
	}

	SECTION("Projection") {
		// Projecting out the first bit: every word with the second bit 1 everywhere.
		const Bdd result{project_out(intersection(first_one, second_one), Level{0})};
		CHECK(result.is_valid());
		CHECK(result.is_deterministic());
		CHECK(result.num_of_levels() == 1);
		CHECK(accepts(result, {{1}, {1}}));
		CHECK(!accepts(result, {{1}, {0}}));
	}
}
