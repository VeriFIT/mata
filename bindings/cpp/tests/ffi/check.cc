#include "../../src/ffi/check.hh"

#include <functional>
#include <stdexcept>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_exception.hpp>

using mata::ffi::Guard;
using mata::ffi::Status;
using mata::ffi::Visitor;

namespace {

/// Calls the function for 0, 1, 2 and so on, as Rust code does, while it returns true.
Status call_while_true(const Visitor<bool(int)>& visitor) {
	for (int number{0}; visitor.call(number); ++number) {}
	return Status::Ok;
}

} // namespace

TEST_CASE("mata::ffi::Visitor") {
	std::vector<int> numbers{};

	SECTION("a function with a result") {
		const std::function<bool(int)> is_below_three{[&numbers](const int number) {
			numbers.push_back(number);
			return number < 3;
		}};
		const Visitor<bool(int)> visitor{is_below_three, false};
		visitor.check(call_while_true(visitor));
		CHECK(numbers == std::vector{0, 1, 2, 3});
	}

	SECTION("an exception is thrown after the call, and the function is not called again") {
		const std::function<bool(int)> fails_at_two{[&numbers](const int number) {
			numbers.push_back(number);
			if (number == 2) { throw std::out_of_range{"two"}; }
			return true;
		}};
		const Visitor<bool(int)> visitor{fails_at_two, false};
		const Status status{call_while_true(visitor)};
		CHECK(!visitor.call(5));
		CHECK_THROWS_MATCHES(visitor.check(status), std::out_of_range, Catch::Matchers::Message("two"));
		CHECK(numbers == std::vector{0, 1, 2});
	}

	SECTION("a failed call without an exception") {
		const std::function<bool(int)> unused{[](const int) { return true; }};
		const Visitor<bool(int)> visitor{unused, false};
		CHECK_THROWS_AS(visitor.check(Status::InvalidArgument), std::invalid_argument);
		CHECK_THROWS_AS(visitor.check(Status::RuntimeError), std::runtime_error);
		CHECK_THROWS_AS(visitor.check(Status::Panic), std::logic_error);
	}
}

TEST_CASE("mata::ffi::Guard") {
	Guard guard{};
	CHECK(guard.run(0, [] { return 1; }) == 1);
	CHECK(!guard.has_failed());
	CHECK_NOTHROW(guard.check(Status::Ok));

	CHECK(guard.run(0, []() -> int { throw std::out_of_range{"first"}; }) == 0);
	CHECK(guard.has_failed());
	CHECK(guard.run(0, [] { return 1; }) == 0);
	CHECK_THROWS_MATCHES(guard.check(Status::Panic), std::out_of_range, Catch::Matchers::Message("first"));
}
