#include <catch2/catch_test_macros.hpp>

#include "mata/utils/sparse-multiset.hh"

#include <cstddef>
#include <cstdint>
#include <iterator>
#include <map>
#include <random>
#include <set>
#include <utility>

namespace {

template <typename T>
void check_contents(const SparseMultiset<T>& sm,
                    const std::map<T, std::size_t>& expected,
                    std::size_t expected_domain) {
    REQUIRE(sm.domain_size() == expected_domain);
    CHECK(sm.size() == expected.size());
    CHECK(sm.empty() == expected.empty());

    std::set<T> iterated;
    for (T value : sm) {
        REQUIRE(static_cast<std::size_t>(value) < expected_domain);
        CHECK(iterated.insert(value).second);
        const auto entry = expected.find(value);
        REQUIRE(entry != expected.end());
        CHECK(sm.occurrences(value) == entry->second);
    }
    CHECK(iterated.size() == expected.size());

    for (std::size_t i = 0; i < expected_domain; ++i) {
        const T value = static_cast<T>(i);
        const auto entry = expected.find(value);
        const std::size_t count = entry == expected.end() ? 0 : entry->second;
        CHECK(sm.contains(value) == (count != 0));
        CHECK(sm.occurrences(value) == count);
        CHECK(sm[value] == count);
    }
}

}

TEST_CASE("mata::utils::SparseMultiset") {
    using SM = SparseMultiset<std::size_t>;

    SECTION("Initialization") {
        SM default_sm;
        CHECK(default_sm.domain_size() == 1);
        CHECK(default_sm.size() == 0);
        CHECK(default_sm.empty());
        CHECK_FALSE(default_sm.contains(0));

        SM zero_domain(0);
        CHECK(zero_domain.domain_size() == 1);
        CHECK(zero_domain.empty());

        SM sm(10);
        CHECK(sm.domain_size() == 10);
        CHECK(sm.size() == 0);
        CHECK(sm.empty());
        CHECK(sm.begin() == sm.end());
        check_contents(sm, {}, 10);
    }

    SECTION("Initializer-list construction") {
        SM empty({}, 10);
        check_contents(empty, {}, 10);

        SM sm({0, 1, 1, 1, 9}, 10);
        check_contents(sm, {{0, 1}, {1, 3}, {9, 1}}, 10);

        CHECK(sm.insert(1) == 4);
        CHECK(sm.size() == 3);
        CHECK(sm.occurrences(1) == 4);
    }

    SECTION("Insert new values and domain boundaries") {
        SM sm(10);
        CHECK(sm.insert(0) == 1);
        CHECK(sm.insert(9) == 1);
        CHECK(sm.insert(4) == 1);
        CHECK(sm.size() == 3);
        check_contents(sm, {{0, 1}, {4, 1}, {9, 1}}, 10);
    }

    SECTION("Insert duplicate values") {
        SM sm(10);
        CHECK(sm.insert(3) == 1);
        CHECK(sm.insert(3) == 2);
        CHECK(sm.insert(3) == 3);
        CHECK(sm.insert(7) == 1);
        CHECK(sm.insert(3) == 4);
        CHECK(sm.size() == 2);
        check_contents(sm, {{3, 4}, {7, 1}}, 10);
    }

    SECTION("Contains, occurrences and operator[]") {
        SM sm(10);
        check_contents(sm, {}, 10);

        sm.insert(2);
        sm.insert(2);
        sm.insert(8);

        const SM& const_sm = sm;
        CHECK(const_sm.contains(2));
        CHECK_FALSE(const_sm.contains(3));
        CHECK(const_sm.occurrences(2) == 2);
        CHECK(const_sm.occurrences(3) == 0);
        CHECK(const_sm[8] == 1);
        CHECK(const_sm[3] == 0);
        check_contents(sm, {{2, 2}, {8, 1}}, 10);
    }

    SECTION("Set count of an absent or present value") {
        SM sm(10);
        sm.set_count(4, 5);
        check_contents(sm, {{4, 5}}, 10);

        sm.set_count(4, 2);
        CHECK(sm.size() == 1);
        CHECK(sm.occurrences(4) == 2);

        sm.set_count(4, 8);
        CHECK(sm.size() == 1);
        CHECK(sm.occurrences(4) == 8);

        sm.set_count(4, 8);
        CHECK(sm.occurrences(4) == 8);

        sm.set_count(4, 1);
        CHECK(sm.occurrences(4) == 1);
        CHECK(sm.insert(4) == 2);
        check_contents(sm, {{4, 2}}, 10);
    }

    SECTION("Set count to zero") {
        SM sm(10);
        sm.set_count(3, 0);
        check_contents(sm, {}, 10);

        sm.set_count(3, 7);
        sm.set_count(6, 2);
        sm.set_count(3, 0);
        check_contents(sm, {{6, 2}}, 10);

        sm.set_count(3, 0);
        CHECK(sm.insert(3) == 1);
        check_contents(sm, {{3, 1}, {6, 2}}, 10);
    }

    SECTION("Erase from empty multiset and erase absent value") {
        SM sm(10);
        sm.erase(4);
        check_contents(sm, {}, 10);

        sm.set_count(2, 3);
        sm.erase(4);
        sm.erase(4);
        check_contents(sm, {{2, 3}}, 10);
    }

    SECTION("Erase the last dense element") {
        SM sm(10);
        sm.set_count(2, 3);
        sm.set_count(4, 5);
        sm.set_count(6, 7);
        sm.erase(6);
        check_contents(sm, {{2, 3}, {4, 5}}, 10);
        CHECK(sm.insert(6) == 1);
        check_contents(sm, {{2, 3}, {4, 5}, {6, 1}}, 10);
    }

    SECTION("Erase the first dense element") {
        SM sm(10);
        sm.set_count(2, 3);
        sm.set_count(4, 5);
        sm.set_count(6, 7);
        sm.erase(2);
        check_contents(sm, {{4, 5}, {6, 7}}, 10);
        sm.set_count(6, 9);
        CHECK(sm.occurrences(6) == 9);
        CHECK(sm.insert(2) == 1);
        check_contents(sm, {{2, 1}, {4, 5}, {6, 9}}, 10);
    }

    SECTION("Erase a middle dense element") {
        SM sm(10);
        sm.set_count(1, 2);
        sm.set_count(3, 4);
        sm.set_count(5, 6);
        sm.set_count(7, 8);
        sm.erase(3);
        check_contents(sm, {{1, 2}, {5, 6}, {7, 8}}, 10);
        CHECK(sm.insert(7) == 9);
        sm.erase(7);
        check_contents(sm, {{1, 2}, {5, 6}}, 10);
    }

    SECTION("Erase the only element and reinsert") {
        SM sm(10);
        sm.set_count(5, 10);
        sm.erase(5);
        check_contents(sm, {}, 10);
        CHECK(sm.insert(5) == 1);
        CHECK(sm.insert(5) == 2);
        check_contents(sm, {{5, 2}}, 10);
    }

    SECTION("Repeated erase and swap-with-last updates") {
        SM sm(12);
        for (std::size_t i = 0; i < 12; ++i) {
            sm.set_count(i, i + 1);
        }
        for (std::size_t i = 0; i < 12; i += 2) {
            sm.erase(i);
        }
        std::map<std::size_t, std::size_t> expected;
        for (std::size_t i = 1; i < 12; i += 2) {
            expected[i] = i + 1;
        }
        check_contents(sm, expected, 12);

        for (std::size_t i = 1; i < 12; i += 2) {
            sm.erase(i);
        }
        check_contents(sm, {}, 12);
    }

    SECTION("Clear an empty or populated multiset") {
        SM sm(10);
        sm.clear();
        check_contents(sm, {}, 10);

        sm.set_count(2, 5);
        sm.set_count(4, 8);
        sm.clear();
        check_contents(sm, {}, 10);

        CHECK(sm.insert(2) == 1);
        CHECK(sm.insert(4) == 1);
        check_contents(sm, {{2, 1}, {4, 1}}, 10);

        sm.clear();
        sm.clear();
        check_contents(sm, {}, 10);
        CHECK(sm.insert(4) == 1);
    }

    SECTION("Clear after erase and set_count") {
        SM sm(10);
        sm.set_count(1, 4);
        sm.set_count(3, 5);
        sm.erase(1);
        sm.clear();
        sm.set_count(1, 7);
        sm.set_count(3, 2);
        check_contents(sm, {{1, 7}, {3, 2}}, 10);
    }

    SECTION("Repeated generations") {
        SM sm(32);
        for (std::size_t round = 0; round < 1000; ++round) {
            sm.set_count(round % 32, round + 1);
            CHECK(sm.size() == 1);
            CHECK(sm.occurrences(round % 32) == round + 1);
            sm.clear();
            CHECK(sm.empty());
            CHECK(sm.occurrences(round % 32) == 0);
        }
        check_contents(sm, {}, 32);
    }

    SECTION("Extend domain while empty") {
        SM sm(5);
        sm.extend_domain(10);
        CHECK(sm.domain_size() == 10);
        sm.extend_domain(10);
        sm.extend_domain(7);
        sm.extend_domain(0);
        check_contents(sm, {}, 10);
        CHECK(sm.insert(9) == 1);
        check_contents(sm, {{9, 1}}, 10);
    }

    SECTION("Extend domain with existing counts") {
        SM sm(5);
        sm.set_count(0, 3);
        sm.set_count(4, 7);
        sm.extend_domain(12);
        check_contents(sm, {{0, 3}, {4, 7}}, 12);

        sm.set_count(11, 9);
        sm.erase(0);
        check_contents(sm, {{4, 7}, {11, 9}}, 12);

        sm.extend_domain(20);
        sm.insert(19);
        check_contents(sm, {{4, 7}, {11, 9}, {19, 1}}, 20);
    }

    SECTION("Extend domain after clear") {
        SM sm(3);
        sm.set_count(2, 9);
        sm.clear();
        sm.extend_domain(8);
        CHECK(sm.insert(2) == 1);
        CHECK(sm.insert(7) == 1);
        check_contents(sm, {{2, 1}, {7, 1}}, 8);
        sm.clear();
        check_contents(sm, {}, 8);
    }

    SECTION("Iteration over distinct values") {
        SM sm(10);
        sm.set_count(1, 3);
        sm.set_count(4, 6);
        sm.set_count(7, 2);

        const std::set<std::size_t> expected{1, 4, 7};
        const std::set<std::size_t> actual(sm.begin(), sm.end());
        CHECK(actual == expected);
        CHECK(std::distance(sm.begin(), sm.end()) == 3);

        const SM& const_sm = sm;
        const std::set<std::size_t> const_actual(const_sm.begin(), const_sm.end());
        const std::set<std::size_t> c_actual(const_sm.cbegin(), const_sm.cend());
        CHECK(const_actual == expected);
        CHECK(c_actual == expected);

        sm.erase(4);
        const std::set<std::size_t> after_erase(sm.begin(), sm.end());
        const std::set<std::size_t> expected_after_erase{1, 7};
        CHECK(after_erase == expected_after_erase);
        sm.clear();
        CHECK(sm.begin() == sm.end());
        CHECK(const_sm.cbegin() == const_sm.cend());
    }

    SECTION("Copy constructor preserves counts and is independent") {
        SM original(10);
        original.set_count(1, 4);
        original.set_count(3, 6);
        original.clear();
        original.set_count(3, 8);
        original.set_count(7, 2);

        SM copy(original);
        check_contents(copy, {{3, 8}, {7, 2}}, 10);
        copy.erase(3);
        copy.insert(1);
        check_contents(copy, {{1, 1}, {7, 2}}, 10);
        check_contents(original, {{3, 8}, {7, 2}}, 10);
    }

    SECTION("Copy assignment overwrites the target") {
        SM source(10);
        source.set_count(2, 5);
        source.set_count(9, 6);
        SM target(4);
        target.set_count(0, 9);
        target = source;
        check_contents(target, {{2, 5}, {9, 6}}, 10);

        source.clear();
        check_contents(target, {{2, 5}, {9, 6}}, 10);
        check_contents(source, {}, 10);

        target = target;
        check_contents(target, {{2, 5}, {9, 6}}, 10);
    }

    SECTION("Copy an empty multiset") {
        SM source(10);
        source.set_count(1, 7);
        source.clear();
        SM copy(source);
        check_contents(copy, {}, 10);
        CHECK(copy.insert(1) == 1);
        check_contents(copy, {{1, 1}}, 10);
    }

    SECTION("Move constructor transfers counts and domain") {
        SM source(10);
        source.set_count(2, 3);
        source.clear();
        source.set_count(4, 7);
        source.set_count(9, 2);
        SM moved(std::move(source));
        check_contents(moved, {{4, 7}, {9, 2}}, 10);
    }

    SECTION("Move assignment transfers counts and domain") {
        SM source(10);
        source.set_count(4, 7);
        source.set_count(9, 2);
        SM target(5);
        target.set_count(0, 6);
        target = std::move(source);
        check_contents(target, {{4, 7}, {9, 2}}, 10);
    }
}

TEST_CASE("mata::utils::SparseMultiset - other unsigned value types") {
    SparseMultiset<std::uint32_t> sm(8);
    CHECK(sm.insert(1) == 1);
    CHECK(sm.insert(1) == 2);
    sm.set_count(7, 4);
    check_contents(sm, {{1u, 2}, {7u, 4}}, 8);
    sm.erase(1);
    check_contents(sm, {{7u, 4}}, 8);
}