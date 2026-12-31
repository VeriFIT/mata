#include "mata/nft/types.hh"

#include <algorithm>
#include <list>
#include <type_traits>
#include <utility>
#include <vector>

#include <catch2/catch_test_macros.hpp>

using namespace mata::nft;

TEST_CASE("mata::nft::Levels from and to std::vector") {
	const std::vector<Level> vector{0, 2, 1};

	SECTION("constructors") {
		CHECK(Levels{vector} == vector);
		CHECK(Levels{vector}.num_of_levels == 3);
		CHECK(Levels{std::vector<Level>{0, 1}}.num_of_levels == 2);
		CHECK(Levels{std::vector<Level>{}}.num_of_levels == DEFAULT_NUM_OF_LEVELS);
		CHECK(Levels{5, vector} == vector);
		CHECK(Levels{5, vector}.num_of_levels == 5);
		CHECK(Levels{5, vector.begin(), vector.end()} == Levels{5, vector});
		const std::list<Level> list{0, 2, 1};
		CHECK(Levels{5, list.begin(), list.end()} == Levels{5, vector});
		CHECK(Levels{5, {0, 2, 1}} == Levels{5, vector});
		CHECK(Levels{5, {}}.empty());
		CHECK(Levels{4, 2, 3} == Levels{4, {3, 3}});
	}

	SECTION("comparison in both directions") {
		const Levels levels{3, vector};
		CHECK(levels == vector);
		CHECK(vector == levels);
		CHECK(levels != std::vector<Level>{0, 2});
		CHECK(std::vector<Level>{0, 2, 2} != levels);
	}

	SECTION("order") {
		CHECK(Levels{3, {0, 1}} < Levels{3, {0, 2}});
		CHECK(Levels{3, {0}} < Levels{3, {0, 0}});
		CHECK(Levels{2, {0, 1}} < Levels{3, {0, 1}});
	}

	SECTION("assignment and insertion") {
		Levels levels{};
		levels = vector;
		CHECK(levels.num_of_levels == 3);
		levels.assign(vector.begin(), vector.begin() + 2);
		CHECK(levels == std::vector<Level>{0, 2});
		levels.insert(levels.end(), vector.begin(), vector.end());
		CHECK(levels == std::vector<Level>{0, 2, 0, 2, 1});
		levels.insert(levels.begin() + 1, 2, 1);
		CHECK(levels == std::vector<Level>{0, 1, 1, 2, 0, 2, 1});
		levels.erase(std::ranges::remove(levels, Level{2}).begin(), levels.end());
		CHECK(levels == std::vector<Level>{0, 1, 1, 0, 1});
		CHECK(std::vector<Level>(levels.begin(), levels.end()) == levels);
		CHECK(levels.num_of_levels == 3);
	}

	SECTION("swap") {
		Levels levels{4, {3}};
		std::vector<Level> other{vector};
		levels.swap(other);
		CHECK(levels == Levels{4, vector});
		CHECK(other == std::vector<Level>{3});
	}
}

TEST_CASE("mata::nft::Levels moves") {
	static_assert(std::is_nothrow_move_constructible_v<Levels>);
	static_assert(std::is_nothrow_move_assignable_v<Levels>);

	Levels levels{3, {0, 1, 2}};
	const Level* const start{levels.data()};
	const Levels moved{std::move(levels)};
	CHECK(moved == Levels{3, {0, 1, 2}});
	CHECK(moved.data() == start);
}
