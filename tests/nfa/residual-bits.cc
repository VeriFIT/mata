#include "../../src/nfa/residual-bits.hh"

#include <catch2/catch_test_macros.hpp>

using mata::State;
using mata::nfa::StateSet;
using mata::nfa::internal::ResidualBits;

namespace {
StateSet range(const State begin, const State end) {
	StateSet states{};
	for (State q{begin}; q < end; ++q) { states.push_back(q); }
	return states;
}
} // namespace

TEST_CASE("Residual coverage across bitmap word boundaries") {
	const StateSet dense{range(128, 162)};
	const StateSet sparse{63, 64, 127, 191};
	StateSet owner{dense};
	owner.insert(sparse);
	const ResidualBits owner_bits{owner};
	SECTION("Subset checks distinguish outside words from missing bits inside the window") {
		for (const StateSet& states : {StateSet{}, {63}, {191}, {63, 64, 127, 128}, dense}) {
			CHECK(owner_bits.contains(states, ResidualBits{states}));
		}
		for (const StateSet& states : {StateSet{62}, {64, 66}, {128, 192}, range(129, 163), range(192, 226)}) {
			CHECK_FALSE(owner_bits.contains(states, ResidualBits{states}));
		}
		StateSet wide{dense};
		wide.insert(1'000'000'000);
		CHECK_FALSE(owner_bits.contains(wide, ResidualBits{wide}));
		const StateSet lower{range(64, 98)};
		CHECK_FALSE(ResidualBits{dense}.contains(lower, ResidualBits{lower}));
	}

	SECTION("Dense and sparse subsets together cover all the words") {
		ResidualBits united{};
		united.add_subset(owner_bits, dense, ResidualBits{dense});
		CHECK_FALSE(united == owner_bits);
		united.add_subset(owner_bits, sparse, ResidualBits{sparse});
		CHECK(united == owner_bits);
		united.clear();
		united.add_subset(owner_bits, sparse, ResidualBits{sparse});
		CHECK_FALSE(united == owner_bits);
		united.add_subset(owner_bits, dense, ResidualBits{dense});
		CHECK(united == owner_bits);
	}
}
