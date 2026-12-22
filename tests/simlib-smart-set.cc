#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/simlib/util/smart_set.hh"

using Simlib::Util::SmartSet;

namespace {
std::vector<SmartSet::Key> keys(const SmartSet& set) { return {set.begin(), set.end()}; }
} // namespace

TEST_CASE("Simlib::Util::SmartSet adds after erasing its last element") {
	SmartSet set{8};

	SECTION("the only element") {
		set.add(3);
		set.remove(3);
		CHECK(set.empty());
		set.add(5);
		CHECK(keys(set) == std::vector<SmartSet::Key>{5});
		CHECK(set.size() == 1);
	}

	SECTION("the tail behind other elements") {
		set.add(1);
		set.add(2);
		set.add(4);
		set.remove_strict(4);
		set.add(6);
		set.add(7);
		CHECK(keys(set) == std::vector<SmartSet::Key>{1, 2, 6, 7});
		CHECK(set.size() == 4);
		CHECK(!set.contains(4));
	}

	SECTION("by init with a zero count") {
		set.init(2, 1);
		set.init(5, 2);
		set.init(5, 0);
		set.init(3, 1);
		CHECK(keys(set) == std::vector<SmartSet::Key>{2, 3});
		CHECK(set.count(3) == 1);
	}
}
