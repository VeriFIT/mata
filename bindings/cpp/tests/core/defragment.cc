#include <cstddef>
#include <utility>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/core/post.hh"
#include "mata/core/visits.hh"
#include "mata/types.hh"

namespace {

struct CountingEntry : mata::posts::PostEntry<mata::Symbol, mata::SmallStateSet> {
	using Base = mata::posts::PostEntry<mata::Symbol, mata::SmallStateSet>;
	using Base::Base;

	static inline size_t move_assignments{0};

	CountingEntry() = default;
	CountingEntry(const CountingEntry&) = default;
	CountingEntry(CountingEntry&&) = default;
	CountingEntry& operator=(const CountingEntry&) = default;
	CountingEntry& operator=(CountingEntry&& other) {
		++move_assignments;
		Base::operator=(std::move(other));
		return *this;
	}
};

} // namespace

TEST_CASE("mata::posts::defragment_in_place() compacts a post in linear work", "[core][defragment]") {
	constexpr mata::State num_entries{128};
	mata::posts::Post<CountingEntry> post{};
	for (mata::State state{0}; state < num_entries; ++state) { post.emplace_back(state, state); }
	mata::BoolVector is_staying(num_entries, false);
	is_staying.back() = true;
	const std::vector<mata::State> renaming(num_entries, 0);
	CountingEntry::move_assignments = 0;

	mata::posts::defragment_in_place(post, is_staying, renaming);

	REQUIRE(post.size() == 1);
	CHECK(post.front().key() == num_entries - 1);
	REQUIRE(post.front().nested().size() == 1);
	CHECK(post.front().nested().front() == 0);
	// Erasing each entry separately shifts the whole remaining suffix every time.
	CHECK(CountingEntry::move_assignments <= 1);
}
