#include <catch2/catch_test_macros.hpp>
#include "mata/nfa/nfa.hh"
#include "mata/nfa/simulation.hh"

#include "utils.hh"
#include <cmath>
#include <random>

#include "mata/utils/sparse-set.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfa/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/plumbing.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/parser/re2parser.hh"
using namespace mata::nfa;
using namespace mata::utils;
using namespace mata::parser;
using namespace mata::nfa::algorithms;

using NfaSim = simulation::Simulation;
using namespace simulation;

TEST_CASE("SparseRelation") {
    
    SECTION("Creating Sparse relation") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        CHECK(sr.degree() == 1);
        std::vector<size_t> cols{};
        std::vector<size_t> rows{};
        for(size_t el : sr.row(0)) {
            cols.push_back(el);
        }
        for(size_t el : sr.col(0)) {
            rows.push_back(el);
        }
        CHECK(cols[0] == 0);
        CHECK(rows[0] == 0);
        CHECK(cols.size() == rows.size());
        CHECK(cols.size() == 1);
        CHECK(sr.get(0, 0));
    }

    SECTION("Extend and copy") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        for(size_t i = 0; i < 5; ++i) {
            sr.extend_and_copy(0, 0);
        }
        for(size_t i = 0; i < 5; ++i) {
            for(size_t j = 0; j < 5; ++j) {
                sr.get(i, j);
            }
        }

        std::vector<size_t> cols{};
        std::vector<size_t> rows{};
        for(size_t el : sr.row(0)) {
            cols.push_back(el);
        }
        for(size_t el : sr.col(0)) {
            rows.push_back(el);
        }
        for(size_t i = 0; i < 5; ++i) {
            CHECK(cols[i] == i);
            CHECK(rows[i] == i);
        }
    }

    SECTION("Erase element") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        for(size_t i = 0; i < 4; ++i) {
            sr.extend_and_copy(0, 0);
        }
        auto rel_row = sr.row(0);
        for (auto it = rel_row.begin(); it != rel_row.end(); ) {
            size_t col = *it;
            if (  col == 0 || col == 2 || col == 3 ) {
                it = rel_row.erase(it);
            } else {
                ++it;
            }
        }
        std::vector<size_t> cols{};
        for(size_t el : sr.row(0)) {
            cols.push_back(el);
        }
        CHECK(cols[0] == 1);
        CHECK(cols[1] == 4);
        CHECK(cols.size() == 2);
        CHECK(!sr.get(0, 0));
        CHECK(sr.get(0, 1));
        CHECK(!sr.get(0, 2));
        CHECK(!sr.get(0, 3));
        CHECK(sr.get(0, 4));
    }

    SECTION("Erase element by indices") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        for(size_t i = 0; i < 2; ++i) {
            sr.extend_and_copy(0, 0);
        }

        sr.erase(0, 0);
        sr.erase(0, 2);
        sr.erase(1, 1);
        sr.erase(2, 0);
        sr.erase(2, 1);
        CHECK(!sr.get(0, 0));
        CHECK(sr.get(0, 1));
        CHECK(!sr.get(0, 2));
        CHECK(sr.get(1, 0));
        CHECK(!sr.get(1, 1));
        CHECK(sr.get(1, 2));
        CHECK(!sr.get(2, 0));
        CHECK(!sr.get(2, 1));
        CHECK(sr.get(2, 2));
    }

    SECTION("Empty relation") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        auto rel_row = sr.row(0);
        for(auto it = rel_row.begin(); it != rel_row.end(); ) {
            it = rel_row.erase(it);
        }
        CHECK(!sr.get(0, 0));
        for(auto it = rel_row.begin(); it != rel_row.end(); ) {
            CHECK(false);
        }
    }

    SECTION("Erase diagonal element") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        for(size_t i = 0; i < 2; ++i) {
            sr.extend_and_copy(0, 0);
        }
        sr.erase(2, 2);
        sr.extend_and_copy(2, 2);
        CHECK(sr.get(0, 0));
        CHECK(sr.get(0, 1));
        CHECK(sr.get(0, 2));
        CHECK(sr.get(0, 3));
        CHECK(sr.get(1, 0));
        CHECK(sr.get(1, 1));
        CHECK(sr.get(1, 2));
        CHECK(sr.get(1, 3));
        CHECK(sr.get(2, 0));
        CHECK(sr.get(2, 1));
        CHECK(!sr.get(2, 2));
        CHECK(!sr.get(2, 3));
        CHECK(sr.get(3, 0));
        CHECK(sr.get(3, 1));
        CHECK(!sr.get(3, 2));
        CHECK(sr.get(3, 3));
        
    }

    SECTION("Erase nonexisting element") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation();
        sr.set(0, 0);
        for(size_t i = 0; i < 2; ++i) {
            sr.extend_and_copy(0, 0);
        }
        sr.erase(1, 1);
        sr.extend_and_copy(1, 1);
        sr.erase(3, 1);
        CHECK(sr.get(0, 0));
        CHECK(sr.get(0, 1));
        CHECK(sr.get(0, 2));
        CHECK(sr.get(0, 3));
        CHECK(sr.get(1, 0));
        CHECK(!sr.get(1, 1));
        CHECK(sr.get(1, 2));
        CHECK(!sr.get(1, 3));
        CHECK(sr.get(2, 0));
        CHECK(sr.get(2, 1));
        CHECK(sr.get(2, 2));
        CHECK(sr.get(2, 3));
        CHECK(sr.get(3, 0));
        CHECK(!sr.get(3, 1));
        CHECK(sr.get(3, 2));
        CHECK(sr.get(3, 3));
    }

    SECTION("Creating greater domain") {
        mata::utils::SparseRelation sr = mata::utils::SparseRelation(4);
        sr.set(0, 0);
        sr.set(0, 0);
        sr.set(2, 1);
        sr.set(2, 3);
    }

    SECTION("Insert row out of order") {
        SparseRelation sr(4);

        sr.set(0, 3);
        sr.set(0, 1);
        sr.set(0, 2);
        sr.set(0, 0);

        std::vector<size_t> row{};
        for(size_t col : sr.row(0)) {
            row.push_back(col);
        }

        CHECK(row == std::vector<size_t>{0, 1, 2, 3});
    }

    SECTION("Insert column out of order") {
        SparseRelation sr(4);

        sr.set(3, 0);
        sr.set(1, 0);
        sr.set(2, 0);
        sr.set(0, 0);

        std::vector<size_t> col{};
        for(size_t row : sr.col(0)) {
            col.push_back(row);
        }

        CHECK(col == std::vector<size_t>{0, 1, 2, 3});
    }

    SECTION("Reinsert erased element") {
        SparseRelation sr(4);

        sr.set(1, 2);
        CHECK(sr.get(1, 2));

        CHECK(sr.erase(1, 2));
        CHECK_FALSE(sr.get(1, 2));

        sr.set(1, 2);
        CHECK(sr.get(1, 2));
    }

}