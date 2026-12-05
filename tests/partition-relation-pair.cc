#include <algorithm>
#include <initializer_list>
#include <utility>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/utils/partition-relation-pair.hh"

using namespace mata::utils;

namespace {

Relation make_relation(
    size_t size,
    std::initializer_list<std::pair<size_t, size_t>> pairs
) {
    Relation relation(size);

    for(const auto& [row, col] : pairs) {
        relation.set(row, col);
    }

    return relation;
}

} // namespace

TEST_CASE("mata::utils::PartitionRelationPair") {

    SECTION("Single-block partition") {
        PartitionRelationPair prp(5);

        REQUIRE(prp.num_of_states() == 5);
        REQUIRE(prp.num_of_blocks() == 1);
        REQUIRE(prp.relation.size() == 1);

        prp.relate_blocks(0, 0);

        CHECK(prp.related_blocks(0, 0));
        CHECK(prp.related_states(0, 0));
        CHECK(prp.related_states(0, 4));
        CHECK(prp.related_states(3, 1));

        auto block = prp.partition_block(2);
        std::sort(block.begin(), block.end());
        CHECK(block == std::vector<State>{0, 1, 2, 3, 4});

        prp.unrelate_blocks(0, 0);
        CHECK_FALSE(prp.related_blocks(0, 0));
        CHECK_FALSE(prp.related_states(0, 4));
    }

    SECTION("Construction from existing partition and relation") {
        Partition partition(5, {{0, 1}, {2}});
        Relation relation = make_relation(
            3,
            {
                {0, 0},
                {0, 1},
                {1, 1},
                {2, 2},
            }
        );

        PartitionRelationPair prp(
            std::move(partition),
            std::move(relation)
        );

        REQUIRE(prp.num_of_states() == 5);
        REQUIRE(prp.num_of_blocks() == 3);
        REQUIRE(prp.relation.size() == 3);

        CHECK(prp.related_states(0, 1));
        CHECK(prp.related_states(0, 2));
        CHECK_FALSE(prp.related_states(0, 3));

        CHECK(prp.related_blocks(0, 0));
        CHECK(prp.related_blocks(0, 1));
        CHECK_FALSE(prp.related_blocks(1, 0));

        prp.unrelate_blocks(0, 1);
        CHECK_FALSE(prp.related_blocks(0, 1));
        CHECK_FALSE(prp.related_states(0, 2));

        prp.relate_blocks(1, 0);
        CHECK(prp.related_blocks(1, 0));
        CHECK(prp.related_states(2, 0));
    }

    SECTION("Construction from partition and relation vectors") {
        StateBlocks blocks = {{0, 1}, {2}};
        std::vector<size_t> relation_pairs = {
            0, 0,
            0, 1,
            1, 1,
            2, 2,
        };

        PartitionRelationPair prp(
            5,
            blocks,
            relation_pairs
        );

        REQUIRE(prp.num_of_states() == 5);
        REQUIRE(prp.num_of_blocks() == 3);
        REQUIRE(prp.relation.size() == 3);

        CHECK(prp.related_states(0, 1));
        CHECK(prp.related_states(0, 2));
        CHECK_FALSE(prp.related_states(0, 3));
        CHECK_FALSE(prp.related_states(2, 0));

        // States omitted from StateBlocks are collected into the final block.
        CHECK(prp.related_states(3, 4));
    }

    SECTION("Equality is independent of block numbering") {
        Partition first_partition(5, {{0, 1}, {2}});
        Relation first_relation = make_relation(
            3,
            {
                {0, 0},
                {0, 1},
                {1, 1},
                {2, 2},
            }
        );

        PartitionRelationPair first(
            std::move(first_partition),
            std::move(first_relation)
        );

        // Same blocks, but the first two have exchanged indices.
        Partition second_partition(5, {{2}, {0, 1}});
        Relation second_relation = make_relation(
            3,
            {
                {0, 0},
                {1, 0},
                {1, 1},
                {2, 2},
            }
        );

        PartitionRelationPair second(
            std::move(second_partition),
            std::move(second_relation)
        );

        CHECK(first == second);

        second.relate_blocks(0, 2);
        CHECK_FALSE(first == second);
    }

    SECTION("Empty partition and relation") {
    PartitionRelationPair prp(0);

    CHECK(prp.num_of_states() == 0);
    CHECK(prp.num_of_blocks() == 0);
    CHECK(prp.relation.size() == 0);
    }

    SECTION("Relation with omitted blocks") {
        PartitionRelationPair prp(
            3, {{0}, {1}, {2}}, {0, 0}
        );

        REQUIRE(prp.relation.size() == 3);
        CHECK(prp.related_blocks(0, 0));
        CHECK_FALSE(prp.related_blocks(1, 1));
        CHECK_FALSE(prp.related_blocks(2, 2));
    }
}
