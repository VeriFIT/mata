/**
 * @file tests/utils.cc
 * @brief Unit tests for mata::utils.
 */

#include <cstdint>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/utils/utils.hh"

using namespace mata::utils;

TEST_CASE("mata::utils::to_string()") {
	SECTION("a char is printed as the character") { CHECK(to_string('a') == "a"); }

	SECTION("a byte-sized integer is printed as its number") {
		CHECK(to_string(std::uint8_t{97}) == "97");
		CHECK(to_string(std::int8_t{-3}) == "-3");
		CHECK(to_string(std::vector<std::uint8_t>{0, 1, 97, 10}) == "[0, 1, 97, 10]");
	}
}

namespace {
struct Opaque {};
} // namespace

TEST_CASE("mata::utils::format_or_unprintable()") {
	CHECK(format_or_unprintable(42) == "42");
	CHECK(format_or_unprintable('a') == "a");
	CHECK(format_or_unprintable(std::string{"word"}) == "word");
	CHECK(format_or_unprintable(Opaque{}) == "<unprintable>");
}

TEST_CASE("mata::enumerate() and mata::filter_indices() own their predicate") {
	const std::vector<std::string> names{"ab", "c", "de", "f"};
	auto length{std::make_shared<size_t>(1)};
	const std::weak_ptr<size_t> observer{length};
	auto is_longer{[length = std::move(length)](const std::string& name) { return name.size() > *length; }};

	SECTION("indices") {
		auto view{mata::filter_indices(names, std::move(is_longer))};
		REQUIRE_FALSE(observer.expired());
		std::vector<size_t> indices{};
		for (const size_t index : view) { indices.push_back(index); }
		CHECK(indices == std::vector<size_t>{0, 2});
	}

	SECTION("indices with their items") {
		auto view{mata::enumerate(names, std::move(is_longer))};
		REQUIRE_FALSE(observer.expired());
		std::vector<std::pair<size_t, std::string>> items{};
		for (const auto& item : view) { items.push_back(item); }
		CHECK(items == std::vector<std::pair<size_t, std::string>>{{0, "ab"}, {2, "de"}});
	}
}
