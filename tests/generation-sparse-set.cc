
#include <cstddef>
#include <set>
#include <utility>
#include <iterator>

#include <catch2/catch_test_macros.hpp>

#include "mata/utils/generational-sparse-set.hh"

TEST_CASE("mata::utils::GenerationalSparseSet") {

    using GSS = GenerationalSparseSet<std::size_t>;

    SECTION("Initialization") {
        GSS gss1;
        GSS gss2(0);
        GSS gss3(1);
        GSS gss4(10);
        GSS gss5(15);

        CHECK(gss1.domain_size() == 1);
        CHECK(gss2.domain_size() == 1);
        CHECK(gss3.domain_size() == 1);
        CHECK(gss4.domain_size() == 10);
        CHECK(gss5.domain_size() == 15);

        CHECK(gss1.size() == 0);
        CHECK(gss2.size() == 0);
        CHECK(gss3.size() == 0);
        CHECK(gss4.size() == 0);
        CHECK(gss5.size() == 0);

        CHECK(gss1.empty());
        CHECK(gss2.empty());
        CHECK(gss3.empty());
        CHECK(gss4.empty());
        CHECK(gss5.empty());
    }

    SECTION("Initialization with values") {
        GSS gss1({1, 3, 5}, 10);
        GSS gss2({1, 1, 3, 3, 5}, 10);
        GSS gss3({}, 10);

        CHECK(gss1.domain_size() == 10);
        CHECK(gss1.size() == 3);
        CHECK(gss1.contains(1));
        CHECK(gss1.contains(3));
        CHECK(gss1.contains(5));

        CHECK(gss2.domain_size() == 10);
        CHECK(gss2.size() == 3);
        CHECK(gss2.contains(1));
        CHECK(gss2.contains(3));
        CHECK(gss2.contains(5));

        CHECK(gss3.domain_size() == 10);
        CHECK(gss3.size() == 0);
        CHECK(gss3.empty());
    }

    SECTION("Extend domain") {
        GSS gss(10);

        CHECK(gss.domain_size() == 10);

        gss.extend_domain(20);
        CHECK(gss.domain_size() == 20);

        gss.extend_domain(15);
        CHECK(gss.domain_size() == 20);

        gss.extend_domain(20);
        CHECK(gss.domain_size() == 20);

        gss.extend_domain(0);
        CHECK(gss.domain_size() == 20);

        CHECK(gss.size() == 0);
        CHECK(gss.empty());
    }

    SECTION("Extend domain with existing elements") {
        GSS gss(5);

        gss.insert(0);
        gss.insert(2);
        gss.insert(4);

        REQUIRE(gss.size() == 3);

        gss.extend_domain(10);

        CHECK(gss.domain_size() == 10);
        CHECK(gss.size() == 3);

        CHECK(gss.contains(0));
        CHECK(gss.contains(2));
        CHECK(gss.contains(4));

        CHECK(gss.insert(5));
        CHECK(gss.insert(9));

        CHECK(gss.size() == 5);
        CHECK(gss.contains(5));
        CHECK(gss.contains(9));

        gss.extend_domain(20);

        CHECK(gss.domain_size() == 20);
        CHECK(gss.size() == 5);

        CHECK(gss.contains(0));
        CHECK(gss.contains(2));
        CHECK(gss.contains(4));
        CHECK(gss.contains(5));
        CHECK(gss.contains(9));
    }

    SECTION("Insert") {
        GSS gss(10);

        CHECK(gss.insert(3));
        CHECK(gss.size() == 1);
        CHECK_FALSE(gss.empty());
        CHECK(gss.contains(3));

        CHECK(gss.insert(5));
        CHECK(gss.size() == 2);
        CHECK(gss.contains(5));

        CHECK(gss.insert(7));
        CHECK(gss.size() == 3);
        CHECK(gss.contains(7));

        CHECK_FALSE(gss.insert(3));
        CHECK_FALSE(gss.insert(5));
        CHECK_FALSE(gss.insert(7));

        CHECK(gss.size() == 3);
    }

    SECTION("Insert domain boundaries") {
        GSS gss(10);

        CHECK(gss.insert(0));
        CHECK(gss.insert(9));

        CHECK(gss.size() == 2);
        CHECK(gss.contains(0));
        CHECK(gss.contains(9));
    }

    SECTION("Contains") {
        GSS gss(10);

        for (std::size_t i = 0; i < 10; ++i) {
            CHECK_FALSE(gss.contains(i));
        }

        gss.insert(1);
        gss.insert(3);
        gss.insert(5);

        for (std::size_t i = 0; i < 10; ++i) {
            CHECK(gss.contains(i) == (i == 1 || i == 3 || i == 5));
        }
    }

    SECTION("Operator[]") {
        GSS gss(10);

        gss.insert(2);
        gss.insert(4);
        gss.insert(6);

        for (std::size_t i = 0; i < 10; ++i) {
            CHECK(gss[i] == gss.contains(i));
        }

        gss.erase(4);

        CHECK_FALSE(gss[4]);
        CHECK(gss[2]);
        CHECK(gss[6]);

        gss.clear();

        for (std::size_t i = 0; i < 10; ++i) {
            CHECK_FALSE(gss[i]);
        }
    }

    SECTION("Clear") {
        GSS gss(10);

        gss.insert(1);
        gss.insert(3);
        gss.insert(5);

        REQUIRE(gss.size() == 3);

        gss.clear();

        CHECK(gss.empty());
        CHECK(gss.size() == 0);
        CHECK(gss.domain_size() == 10);

        for (std::size_t i = 0; i < 10; ++i) {
            CHECK_FALSE(gss.contains(i));
        }
    }

    SECTION("Clear empty set") {
        GSS gss(10);

        CHECK(gss.empty());

        gss.clear();

        CHECK(gss.empty());
        CHECK(gss.size() == 0);
        CHECK(gss.domain_size() == 10);

        CHECK(gss.insert(5));
        CHECK(gss.contains(5));
    }

    SECTION("Insert after clear") {
        GSS gss(10);

        gss.insert(1);
        gss.insert(3);
        gss.insert(5);

        gss.clear();

        CHECK(gss.insert(1));
        CHECK(gss.insert(3));

        CHECK(gss.size() == 2);

        CHECK(gss.contains(1));
        CHECK(gss.contains(3));
        CHECK_FALSE(gss.contains(5));

        CHECK_FALSE(gss.insert(1));
        CHECK(gss.size() == 2);
    }

    SECTION("Repeated clearing") {
        GSS gss(100);

        for (std::size_t iteration = 0; iteration < 1000; ++iteration) {
            CHECK(gss.empty());

            for (std::size_t i = 0; i < 100; ++i) {
                CHECK(gss.insert(i));
            }

            CHECK(gss.size() == 100);

            for (std::size_t i = 0; i < 100; ++i) {
                CHECK(gss.contains(i));
            }

            gss.clear();
        }

        CHECK(gss.empty());

        for (std::size_t i = 0; i < 100; ++i) {
            CHECK_FALSE(gss.contains(i));
        }
    }

    SECTION("Erase") {
        GSS gss(10);

        gss.insert(1);
        gss.insert(3);
        gss.insert(5);

        REQUIRE(gss.size() == 3);

        gss.erase(3);

        CHECK(gss.size() == 2);
        CHECK_FALSE(gss.contains(3));
        CHECK(gss.contains(1));
        CHECK(gss.contains(5));

        gss.erase(3);

        CHECK(gss.size() == 2);

        gss.erase(1);
        gss.erase(5);

        CHECK(gss.empty());
        CHECK(gss.size() == 0);
    }

    SECTION("Erase from empty set") {
        GSS gss(10);

        gss.erase(5);

        CHECK(gss.empty());
        CHECK(gss.size() == 0);

        CHECK_FALSE(gss.contains(5));
    }

    SECTION("Erase and reinsert") {
        GSS gss(10);

        gss.insert(2);
        gss.insert(4);
        gss.insert(6);

        gss.erase(4);

        CHECK_FALSE(gss.contains(4));
        CHECK(gss.size() == 2);

        CHECK(gss.insert(4));

        CHECK(gss.contains(4));
        CHECK(gss.size() == 3);

        CHECK_FALSE(gss.insert(4));
        CHECK(gss.size() == 3);
    }

    SECTION("Erase after clear") {
        GSS gss(10);

        gss.insert(2);
        gss.insert(4);

        gss.clear();

        gss.erase(2);

        CHECK(gss.empty());

        CHECK(gss.insert(2));
        CHECK(gss.insert(4));

        gss.erase(2);

        CHECK_FALSE(gss.contains(2));
        CHECK(gss.contains(4));
        CHECK(gss.size() == 1);
    }

    SECTION("Iteration") {
        GSS gss(10);

        gss.insert(1);
        gss.insert(3);
        gss.insert(5);

        const std::set<std::size_t> expected{1, 3, 5};
        const std::set<std::size_t> actual(gss.begin(), gss.end());

        CHECK(actual == expected);

        CHECK(std::distance(gss.begin(), gss.end()) == 3);

        gss.erase(3);

        const std::set<std::size_t> expected_after_erase{1, 5};
        const std::set<std::size_t> actual_after_erase(gss.begin(), gss.end());

        CHECK(actual_after_erase == expected_after_erase);

        gss.clear();

        CHECK(gss.begin() == gss.end());
    }

    SECTION("Const iteration") {
        GSS gss(10);

        gss.insert(1);
        gss.insert(3);
        gss.insert(5);

        const GSS& const_gss = gss;

        const std::set<std::size_t> expected{1, 3, 5};

        const std::set<std::size_t> actual1(
            const_gss.begin(), const_gss.end()
        );

        const std::set<std::size_t> actual2(
            const_gss.cbegin(), const_gss.cend()
        );

        CHECK(actual1 == expected);
        CHECK(actual2 == expected);
    }

    SECTION("Copy constructor") {
        GSS original(10);

        original.insert(1);
        original.insert(3);
        original.insert(5);

        GSS copy(original);

        CHECK(copy.domain_size() == 10);
        CHECK(copy.size() == 3);

        CHECK(copy.contains(1));
        CHECK(copy.contains(3));
        CHECK(copy.contains(5));

        copy.erase(3);
        copy.insert(7);

        CHECK(original.contains(3));
        CHECK_FALSE(original.contains(7));

        CHECK_FALSE(copy.contains(3));
        CHECK(copy.contains(7));
    }

    SECTION("Copy assignment") {
        GSS source(10);
        GSS target(5);

        source.insert(1);
        source.insert(3);
        source.insert(9);

        target.insert(2);

        target = source;

        CHECK(target.domain_size() == 10);
        CHECK(target.size() == 3);

        CHECK(target.contains(1));
        CHECK(target.contains(3));
        CHECK(target.contains(9));

        CHECK_FALSE(target.contains(2));

        source.clear();

        CHECK(source.empty());
        CHECK(target.size() == 3);
    }

    SECTION("Copy after clear") {
        GSS original(10);

        original.insert(1);
        original.insert(3);

        original.clear();

        original.insert(5);

        GSS copy(original);

        CHECK(copy.size() == 1);

        CHECK_FALSE(copy.contains(1));
        CHECK_FALSE(copy.contains(3));
        CHECK(copy.contains(5));

        copy.clear();

        CHECK(copy.empty());
        CHECK(original.contains(5));
    }

    SECTION("Move constructor") {
        GSS original(10);

        original.insert(1);
        original.insert(3);
        original.insert(5);

        GSS moved(std::move(original));

        CHECK(moved.domain_size() == 10);
        CHECK(moved.size() == 3);

        CHECK(moved.contains(1));
        CHECK(moved.contains(3));
        CHECK(moved.contains(5));
    }

    SECTION("Move assignment") {
        GSS source(10);
        GSS target(5);

        source.insert(1);
        source.insert(3);
        source.insert(5);

        target.insert(2);

        target = std::move(source);

        CHECK(target.domain_size() == 10);
        CHECK(target.size() == 3);

        CHECK(target.contains(1));
        CHECK(target.contains(3));
        CHECK(target.contains(5));

        CHECK_FALSE(target.contains(2));
    }
}