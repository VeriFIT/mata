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

TEST_CASE("CompactIndexMap") {

    SECTION("Create map") {
        simulation::detail::CompactIndexMap map = detail::CompactIndexMap();
        CHECK(!map.size());
        map.extend(10);
        CHECK(map.size() == 10);
        map.extend(71);
        CHECK(map.size() == 81);
        CHECK(map.empty() == -1);
    }

    SECTION("Fill map") {
        detail::CompactIndexMap map = detail::CompactIndexMap();
        map.extend(81);
        map.add_element(3);
        map.add_element(19);
        map.add_element(62);
        CHECK(map.get_num_of_keys() == 3);
        map.add_element(61);
        CHECK(map.get_num_of_keys() == 4);
        map.add_element(19);
        CHECK(map.get_num_of_keys() == 4);
        CHECK(map.has_key(3));
        CHECK(map.has_key(62));
        CHECK(!map.has_key(80));
        CHECK(!map.has_key(4));
    }

    SECTION("Get key") {
        detail::CompactIndexMap map = detail::CompactIndexMap();
        map.extend(81);
        map.add_element(3);
        map.add_element(19);
        map.add_element(62);
        map.add_element(61);
        CHECK(map.get(3) == 0);
        CHECK(map.get(19) == 1);
        CHECK(map.get(61) == 3);
        CHECK(map.get(62) == 2);
        CHECK(map.get(11) == map.empty());
    }

    SECTION("Create a too big key") {
        detail::CompactIndexMap map = detail::CompactIndexMap();
        map.extend(81); 
        CHECK(map.size() == 81);
        map.add_element(90);
        CHECK(map.size() == 91);
        CHECK(map.has_key(90));
        CHECK(map.get(90) == 0);
    }
}

TEST_CASE("Compact table") {

    SECTION("Create compact table") {
        detail::CompactTable table = detail::CompactTable();
        CHECK(table.num_of_rows() == 1);
        CHECK(table.num_of_used_keys() == 0);
        CHECK(table.num_of_vecs() == 1);
        detail::CompactTable table2 = detail::CompactTable(10, 48);
        CHECK(table2.num_of_rows() == 10);
        CHECK(table2.num_of_used_keys() == 48);
        CHECK(table2.num_of_vecs() == 1);
    }

    SECTION("Set and get values") {
        detail::CompactTable table = detail::CompactTable(48, 48);
        CHECK(table.num_of_rows() == 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 1);
        CHECK(table.get(18, 18) == 0);
        CHECK(table.get(18, 19) == 0);
        table.set(18, 18, 1);
        CHECK(table.num_of_rows() == 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 2);
        CHECK(table.get(18, 18) == 1);
        CHECK(table.get(18, 19) == 0);
        table.set(18, 19, 2);
        CHECK(table.num_of_rows() == 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 2);
        CHECK(table.get(18, 18) == 1);
        CHECK(table.get(18, 19) == 2);
        for(size_t i = 0; i < 32; ++i) {
            table.set(0, i, 1);
        }
        CHECK(table.num_of_rows() == 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 3);
        for(size_t i = 0; i < 32; ++i) {
            CHECK(table.get(0, i) == 1);
        }
        for(size_t i = 0; i < 32; ++i) {
            table.set(i, 40, 1);
        }
        CHECK(table.num_of_rows() == 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 35);
        for(size_t i = 0; i < 32; ++i) {
            CHECK(table.get(i, 40) == 1);
        }
    }

    SECTION("Copying row") {
        detail::CompactTable table = detail::CompactTable(48, 48);
        table.set(2, 2, 2);
        table.set(2, 3, 2);
        table.set(2, 40, 2);
        CHECK(table.num_of_rows() == 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 3);
        CHECK(table.get(2, 2) == 2);
        CHECK(table.get(2, 3) == 2);
        CHECK(table.get(2, 40) == 2);
        CHECK(table.get(2, 41) == 0);
        table.copy_row(2);
        CHECK(table.num_of_rows() == 49);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 3);
    }

    SECTION("Introducing keys") {
        detail::CompactTable table = detail::CompactTable(48, 48);
        CHECK(table.num_of_used_keys() == 48);
        CHECK(table.num_of_vecs() == 1);
        table.introduce_keys();
        CHECK(table.num_of_used_keys() == 49);
        CHECK(table.num_of_vecs() == 1);
        table.introduce_keys(31);
        CHECK(table.num_of_used_keys() == 80);
        CHECK(table.num_of_vecs() == 2);
        table.introduce_keys(64);
        CHECK(table.num_of_vecs() == 3);
        table.introduce_keys();
        CHECK(table.num_of_vecs() == 3);
    }
}

TEST_CASE("Smart counters") {
    SECTION("Creating smart counters") {
        detail::SmartCounters counters = detail::SmartCounters(1);
        CHECK(counters.get_num_of_keys() == 0);
        CHECK(counters.get_num_of_active_keys() == 0);
        CHECK(counters.get_num_of_rows() == 1);
    }

    SECTION("Adding keys and copying rows") {
        detail::SmartCounters counters = detail::SmartCounters(5);
        counters.resize_map(4);
        counters.copy_row(0);
        CHECK(counters.get_num_of_rows() == 2);
        CHECK(counters.get_num_of_keys() == 0);
        CHECK(counters.get_num_of_active_keys() == 0);
        counters.introduce_keys();
        CHECK(counters.get_num_of_rows() == 2);
        CHECK(counters.get_num_of_keys() == 0);
        CHECK(counters.get_num_of_active_keys() == 0);
        counters.copy_row(0);
        counters.copy_row(0);
        counters.copy_row(0);
        counters.copy_row(0);
        CHECK(counters.get_num_of_rows() == 6);
        CHECK(counters.get_num_of_keys() == 0);
        CHECK(counters.get_num_of_active_keys() == 0);
        for(size_t i = 0; i < 10; ++i) {
            counters.map_insert(i / 5, i % 5);
        }
        CHECK(counters.get_num_of_keys() == 10);
        CHECK(counters.get_num_of_active_keys() == 0);
        for(size_t i = 10; i < 20; ++i) {
            counters.map_insert(i / 5, i % 5);
        }
        CHECK(counters.get_num_of_keys() == 20);
        CHECK(counters.get_num_of_active_keys() == 0);
        counters.introduce_keys();
        CHECK(counters.get_num_of_keys() == 20);
        CHECK(counters.get_num_of_active_keys() == 20);
    }

    SECTION("Changing counters") {
        detail::SmartCounters counters = detail::SmartCounters(8);
        counters.resize_map(4);
        counters.copy_row(0);
        counters.copy_row(0);
        counters.copy_row(0);
        counters.copy_row(0);
        counters.map_insert(0, 1);
        counters.map_insert(0, 4);
        counters.map_insert(0, 5);
        counters.map_insert(0, 7);
        counters.map_insert(1, 0);
        counters.map_insert(1, 2);
        counters.map_insert(1, 3);
        counters.map_insert(2, 5);
        counters.map_insert(2, 6);
        counters.map_insert(3, 3);
        counters.introduce_keys();
        CHECK(counters.get_num_of_active_keys() == 10);
        CHECK(counters.get_num_of_rows() == 5);
        counters.set(1, 0, 0, 2);
        counters.set(7, 0, 0, 3);
        counters.set(3, 0, 1, 4);
        counters.inc(1, 0, 0);
        counters.dec(3, 0, 1);
        counters.dec(3, 0, 1);
        CHECK(counters.get(1, 0, 0) == 3);
        CHECK(counters.get(7, 0, 0) == 3);
        CHECK(counters.get(3, 0, 1) == 2);
        CHECK(counters.get(1, 1, 0) == 0);
        CHECK(counters.get(7, 1, 0) == 0);
        CHECK(counters.get(3, 1, 1) == 0);
        counters.copy_row(0);
        counters.copy_row(1);
        CHECK(counters.get_num_of_rows() == 7);
        CHECK(counters.get(1, 5, 0) == 3);
        CHECK(counters.get(7, 5, 0) == 3);
        CHECK(counters.get(3, 5, 1) == 2);
        CHECK(counters.get(1, 6, 0) == 0);
        CHECK(counters.get(7, 6, 0) == 0);
        CHECK(counters.get(3, 6, 1) == 0);

    }
}