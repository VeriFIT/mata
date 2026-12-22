#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <initializer_list>
#include <limits>
#include <random>
#include <set>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/utils/detail/bitmap.hh"

using mata::utils::detail::bitmap_words;
using mata::utils::detail::BitmapWindow;
using mata::utils::detail::BitSpan;
using mata::utils::detail::PairGrid;

namespace {
std::vector<size_t> bits_of(const BitSpan<const uint64_t> bits) {
	std::vector<size_t> result{};
	bits.for_each([&](const size_t bit) { result.push_back(bit); });
	return result;
}
} // namespace

TEST_CASE("mata::utils::detail::bitmap_words") {
	CHECK(bitmap_words(0) == 0);
	CHECK(bitmap_words(1) == 1);
	CHECK(bitmap_words(63) == 1);
	CHECK(bitmap_words(64) == 1);
	CHECK(bitmap_words(65) == 2);
	CHECK(bitmap_words(128) == 2);
	CHECK(bitmap_words(129) == 3);
	CHECK(bitmap_words<uint32_t>(32) == 1);
	CHECK(bitmap_words<uint32_t>(33) == 2);
	// Rounding up must not wrap around for the largest bounds.
	constexpr size_t max{std::numeric_limits<size_t>::max()};
	CHECK(bitmap_words(max) == (max / 64) + 1);
	CHECK(bitmap_words(max - 62) == (max / 64) + 1);
	CHECK(bitmap_words(max - 63) == max / 64);
}

TEST_CASE("mata::utils::detail::BitmapWindow") {
	const BitmapWindow one_word{64, 127};
	CHECK(one_word.first_word == 1);
	CHECK(one_word.num_of_words == 1);
	CHECK(one_word.first_bit() == 64);
	const BitmapWindow straddling{63, 64};
	CHECK(straddling.first_word == 0);
	CHECK(straddling.num_of_words == 2);
	const BitmapWindow single{65, 65};
	CHECK(single.first_bit() == 64);
	CHECK(single.num_of_words == 1);
	const BitmapWindow narrow{130, 200};
	CHECK(narrow.first_bit() == 128);
	CHECK(narrow.num_of_words == 2);
	// Every bit of the range lands in the window, relative to its first bit.
	std::vector<uint64_t> words(narrow.num_of_words, 0);
	const BitSpan bits{words};
	for (size_t bit{130}; bit <= 200; ++bit) { CHECK(bits.claim(bit - narrow.first_bit())); }
	CHECK(!bits.holds(256 - narrow.first_bit()));
	const BitmapWindow<uint32_t> narrow32{130, 200};
	CHECK(narrow32.first_bit() == 128);
	CHECK(narrow32.num_of_words == 3);
}

TEST_CASE("mata::utils::detail::BitSpan") {
	SECTION("each bit of a domain fits the rounded-up words") {
		for (const size_t domain : std::initializer_list<size_t>{1, 63, 64, 65, 127, 128, 129}) {
			std::vector<uint64_t> words(bitmap_words(domain), 0);
			const BitSpan bits{words};
			for (size_t bit{0}; bit < domain; ++bit) {
				CHECK(bits.holds(bit));
				CHECK(bits.claim(bit));
			}
			CHECK(!bits.holds(64 * words.size()));
			std::vector<size_t> expected(domain);
			for (size_t bit{0}; bit < domain; ++bit) { expected[bit] = bit; }
			CHECK(bits_of(words) == expected);
		}
	}

	SECTION("boundary bits stay in their own words") {
		std::vector<uint64_t> words(3, 0);
		const BitSpan bits{words};
		for (const size_t bit : std::initializer_list<size_t>{0, 63, 64, 65, 127, 128, 191}) { bits.set(bit); }
		CHECK(words[0] == ((uint64_t{1} << 63) | 1));
		CHECK(words[1] == ((uint64_t{1} << 63) | 3));
		CHECK(words[2] == ((uint64_t{1} << 63) | 1));
		CHECK(bits.test(63));
		CHECK(bits.test(64));
		CHECK(!bits.test(62));
		CHECK(!bits.test(66));
		bits.reset(64);
		CHECK(!bits.test(64));
		CHECK(bits.test(63));
		CHECK(bits.test(65));
		CHECK(bits_of(words) == std::vector<size_t>{0, 63, 65, 127, 128, 191});
	}

	SECTION("claim sets a bit once") {
		std::vector<uint64_t> words(2, 0);
		const BitSpan bits{words};
		CHECK(bits.claim(64));
		CHECK(!bits.claim(64));
		CHECK(bits.test(64));
		CHECK(bits.claim(63));
		CHECK(!bits.claim(63));
	}

	SECTION("the domain ends with the last word") {
		std::vector<uint64_t> words(2, 0);
		const BitSpan bits{words};
		CHECK(bits.holds(0));
		CHECK(bits.holds(127));
		CHECK(!bits.holds(128));
		CHECK(!bits.holds(std::numeric_limits<size_t>::max()));
		CHECK(!BitSpan<uint64_t>{}.holds(0));
	}

	SECTION("clear_word_of clears the whole word and nothing else") {
		std::vector<uint64_t> words(3, 0);
		const BitSpan bits{words};
		for (const size_t bit : std::initializer_list<size_t>{1, 63, 64, 100, 128}) { bits.set(bit); }
		bits.clear_word_of(70);
		CHECK(bits_of(words) == std::vector<size_t>{1, 63, 128});
	}

	SECTION("drain visits in increasing order and clears every word") {
		std::mt19937 rng{42};
		std::uniform_int_distribution<size_t> dist{0, (64 * 17) - 1};
		std::vector<uint64_t> words(17, 0);
		const BitSpan bits{words};
		std::set<size_t> expected{};
		for (size_t i{0}; i < 300; ++i) {
			const size_t bit{dist(rng)};
			CHECK(bits.claim(bit) == expected.insert(bit).second);
		}
		std::vector<size_t> drained{};
		bits.drain([&](const size_t bit) { drained.push_back(bit); });
		CHECK(drained == std::vector<size_t>(expected.begin(), expected.end()));
		CHECK(std::ranges::all_of(words, [](const uint64_t word) { return word == 0; }));
	}

	SECTION("a window starting at a word boundary") {
		const size_t base{64 * 5};
		std::vector<uint64_t> words(2, 0);
		const BitSpan bits{words};
		for (const size_t state : std::initializer_list<size_t>{base + 127, base, base + 64, base + 63}) {
			bits.set(state - base);
		}
		std::vector<size_t> states{};
		bits.for_each([&](const size_t bit) { states.push_back(base + bit); });
		CHECK(states == std::vector<size_t>{base, base + 63, base + 64, base + 127});
	}

	SECTION("32-bit words") {
		std::vector<uint32_t> words(bitmap_words<uint32_t>(65), 0);
		REQUIRE(words.size() == 3);
		const BitSpan bits{words};
		for (const size_t bit : std::initializer_list<size_t>{31, 32, 64}) { CHECK(bits.claim(bit)); }
		CHECK(words == std::vector<uint32_t>{uint32_t{1} << 31, 1, 1});
		CHECK(!bits.holds(96));
		std::vector<size_t> visited{};
		BitSpan<const uint32_t>{words}.for_each([&](const size_t bit) { visited.push_back(bit); });
		CHECK(visited == std::vector<size_t>{31, 32, 64});
	}
}

TEST_CASE("mata::utils::detail::PairGrid") {
	SECTION("row-major indices of the pairs in the grid") {
		const PairGrid grid{4, 3};
		CHECK(grid.num_of_pairs() == 12);
		std::set<size_t> indices{};
		for (size_t row{0}; row < 4; ++row) {
			for (size_t column{0}; column < 3; ++column) {
				REQUIRE(grid.contains(row, column));
				const size_t index{grid.index(row, column)};
				CHECK(index < grid.num_of_pairs());
				CHECK(grid.row_of(index) == row);
				CHECK(grid.column_of(index) == column);
				indices.insert(index);
			}
		}
		CHECK(indices.size() == 12);
	}

	SECTION("pairs outside the grid are rejected") {
		const PairGrid grid{4, 3};
		// (0, 3) would alias (1, 0); (4, 0) would lie past the last pair.
		CHECK(!grid.contains(0, 3));
		CHECK(!grid.contains(4, 0));
		CHECK(grid.contains(3, 2));
	}

	SECTION("a wrapping row is rejected instead of aliasing a pair") {
		// With 64-bit states, row * columns wraps around for this row and would alias the pair (0, 1).
		constexpr size_t half_bits{std::numeric_limits<size_t>::digits / 2};
		constexpr size_t columns{size_t{1} << half_bits};
		const PairGrid grid{2, columns};
		constexpr size_t wrapping_row{size_t{1} << half_bits};
		CHECK((wrapping_row * columns) + 1 == 1);
		CHECK(!grid.contains(wrapping_row, 1));
		CHECK(grid.index(0, 1) == 1);
		CHECK(grid.index(1, columns - 1) == (2 * columns) - 1);
	}

	SECTION("fits bounds the number of pairs") {
		constexpr size_t max{std::numeric_limits<size_t>::max()};
		CHECK(PairGrid::fits(0, 0));
		CHECK(PairGrid::fits(max, 1));
		CHECK(PairGrid::fits(max, 0));
		CHECK(!PairGrid::fits(max, 2));
		constexpr size_t half_bits{std::numeric_limits<size_t>::digits / 2};
		CHECK(!PairGrid::fits(size_t{1} << half_bits, size_t{1} << half_bits));
		CHECK(PairGrid::fits(size_t{1} << half_bits, (size_t{1} << half_bits) - 1));
		CHECK(PairGrid::fits(8, 8, 64));
		CHECK(!PairGrid::fits(9, 8, 64));
		CHECK(!PairGrid::fits(8, 9, 64));
	}
}
