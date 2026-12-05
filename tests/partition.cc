#include <catch2/catch_test_macros.hpp>

#include "mata/utils/partition.hh"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <random>
#include <sstream>
#include <set>
#include <string>
#include <utility>
#include <vector>

using mata::utils::Partition;
using mata::utils::SplitPair;
using mata::utils::State;

namespace {

using StateSet = std::set<State>;

StateSet states_of_block(const Partition& p, std::size_t block_idx) {
    StateSet result;
    for (const auto& item : p.get_block(block_idx)) {
        CHECK(result.insert(item.state()).second);
    }
    return result;
}

StateSet states_of_node(const Partition& p, std::size_t node_idx) {
    StateSet result;
    for (const auto& item : p.get_node(node_idx)) {
        CHECK(result.insert(item.state()).second);
    }
    return result;
}

std::set<std::size_t> blocks_of_node(const Partition& p, std::size_t node_idx) {
    std::set<std::size_t> result;
    auto range = p.get_blocks_in_node(node_idx);
    for (std::size_t block_idx : range) {
        CHECK(result.insert(block_idx).second);
    }
    return result;
}

void check_invariants(const Partition& p) {
    const auto n = p.num_of_states();
    const auto block_count = p.num_of_blocks();
    const auto node_count = p.num_of_nodes();

    REQUIRE(p.num_of_block_items() == n);
    CHECK(block_count <= n);
    CHECK(node_count >= block_count);
    if (n == 0) {
        CHECK(block_count == 0);
        CHECK(node_count == 0);
        CHECK(p.partition().empty());
        return;
    }
    REQUIRE(block_count > 0);
    REQUIRE(node_count <= 2 * n - 1);

    const auto exported = p.partition();
    REQUIRE(exported.size() == block_count);
    std::vector<std::size_t> occurrences(n, 0);
    std::vector<std::size_t> item_occurrences(n, 0);
    std::vector<bool> mapped_to_leaf(node_count, false);

    for (std::size_t state = 0; state < n; ++state) {
        const auto& si = p.get_state_info(state);
        REQUIRE(si.idx() == state);
        REQUIRE(si.block_item_idx() < n);
        REQUIRE(si.block_idx() < block_count);
        REQUIRE(si.node_idx() < node_count);

        const auto& item = p[state];
        CHECK(item.state() == state);
        CHECK(item.idx() == si.block_item_idx());
        CHECK(p.get_block_item(si.block_item_idx()).state() == state);
        CHECK(item.block().idx() == si.block_idx());
        CHECK(item.node().idx() == si.node_idx());
        CHECK(p.get_block_idx_of_state(state) == si.block_idx());
        CHECK(p.get_block_item_idx_of_state(state) == si.block_item_idx());
        CHECK(p.get_node_idx_of_state(state) == si.node_idx());
        CHECK(p.get_block_repr_of_state(state) == p.get_block_repr_of_block_idx(si.block_idx()));
        ++item_occurrences[si.block_item_idx()];
    }
    for (const auto count : item_occurrences) {
        CHECK(count == 1);
    }

    for (std::size_t block_idx = 0; block_idx < block_count; ++block_idx) {
        const auto& block = p.get_block(block_idx);
        REQUIRE(block.idx() == block_idx);
        const auto leaf_idx = block.node().idx();
        REQUIRE(leaf_idx < node_count);
        CHECK(!mapped_to_leaf[leaf_idx]);
        mapped_to_leaf[leaf_idx] = true;
        CHECK(p.is_leaf_node(leaf_idx));
        CHECK(p.get_node_idx_of_block_idx(block_idx) == leaf_idx);
        CHECK(p.get_size_of_block_idx(block_idx) == block.size());
        CHECK(p.get_block_repr_of_block_idx(block_idx) == block.first().state());
        REQUIRE(block.size() > 0);

        std::size_t iterated = 0;
        StateSet expected;
        for (const auto& item : block) {
            REQUIRE(item.state() < n);
            CHECK(item.idx() == block.first().idx() + iterated);
            CHECK(p.get_block_idx_of_state(item.state()) == block_idx);
            CHECK(p.get_node_idx_of_state(item.state()) == leaf_idx);
            CHECK(expected.insert(item.state()).second);
            ++occurrences[item.state()];
            ++iterated;
        }
        CHECK(iterated == block.size());
        CHECK(expected == StateSet(exported[block_idx].begin(), exported[block_idx].end()));
        CHECK(expected == states_of_block(p, block_idx));

        for (State state : expected) {
            const auto states = p.states_in_same_block(state);
            CHECK(StateSet(states.begin(), states.end()) == expected);
        }
    }
    for (const auto count : occurrences) {
        CHECK(count == 1);
    }

    for (std::size_t node_idx = 0; node_idx < node_count; ++node_idx) {
        const auto& node = p.get_node(node_idx);
        REQUIRE(node.idx() == node_idx);
        REQUIRE(node.first().idx() <= node.last().idx());
        REQUIRE(node.last().idx() < n);
        CHECK(node.size() == node.last().idx() - node.first().idx() + 1);
        CHECK(p.get_size_of_node_idx(node_idx) == node.size());
        CHECK(p.get_block_repr_of_node_idx(node_idx) == node.first().state());
        CHECK(p.get_block_idx_of_node_idx(node_idx) ==
              p.get_block_idx_of_state(node.first().state()));

        std::size_t count = 0;
        for (const auto& item : node) {
            CHECK(item.idx() == node.first().idx() + count);
            ++count;
        }
        CHECK(count == node.size());

        const auto left = node.left_child();
        const auto right = node.right_child();
        CHECK(left.has_value() == right.has_value());
        if (left) {
            REQUIRE(*left < node_count);
            REQUIRE(*right < node_count);
            const auto& l = p.get_node(*left);
            const auto& r = p.get_node(*right);
            CHECK(l.parent() == std::optional<std::size_t>{node_idx});
            CHECK(r.parent() == std::optional<std::size_t>{node_idx});
            CHECK(l.first().idx() == node.first().idx());
            CHECK(l.last().idx() + 1 == r.first().idx());
            CHECK(r.last().idx() == node.last().idx());
            CHECK(!mapped_to_leaf[node_idx]);
        } else {
            CHECK(mapped_to_leaf[node_idx]);
        }
        if (node.parent()) {
            REQUIRE(*node.parent() < node_count);
            const auto& parent = p.get_node(*node.parent());
            CHECK((parent.left_child() == std::optional<std::size_t>{node_idx} ||
                parent.right_child() == std::optional<std::size_t>{node_idx}));
        }

        std::set<std::size_t> expected_blocks;
        for (std::size_t block_idx = 0; block_idx < block_count; ++block_idx) {
            const auto& block = p.get_block(block_idx);
            const bool included = block.first().idx() >= node.first().idx() &&
                                  block.last().idx() <= node.last().idx();
            CHECK(p.node_contains_block(node_idx, block_idx) == included);
            CHECK(node.contains_block(block_idx) == included);
            if (included) {
                expected_blocks.insert(block_idx);
            }
        }
        CHECK(blocks_of_node(p, node_idx) == expected_blocks);
    }

    for (std::size_t a = 0; a < n; ++a) {
        CHECK(p.in_same_block(std::vector<State>{a}));
        for (std::size_t b = 0; b < n; ++b) {
            CHECK(p.in_same_block(a, b) ==
                  (p.get_block_idx_of_state(a) == p.get_block_idx_of_state(b)));
        }
    }
    CHECK(p.in_same_block(std::vector<State>{}));
}

void check_markings(const Partition& p, const StateSet& marked) {
    REQUIRE(p.num_of_marked_states() == marked.size());
    std::set<std::size_t> touched_expected;
    for (std::size_t state = 0; state < p.num_of_states(); ++state) {
        CHECK(p.is_marked(state) == (marked.count(state) != 0));
    }
    for (std::size_t block_idx = 0; block_idx < p.num_of_blocks(); ++block_idx) {
        std::size_t expected_count = 0;
        for (const auto& item : p.get_block(block_idx)) {
            expected_count += marked.count(item.state());
        }
        CHECK(p.touched_blocks().occurrences(block_idx) == expected_count);
        CHECK(p.is_touched(block_idx) == (expected_count != 0));
        CHECK(p.is_fully_marked(block_idx) ==
              (expected_count == p.get_size_of_block_idx(block_idx)));
        if (expected_count != 0) {
            touched_expected.insert(block_idx);
        }
    }
    CHECK(p.touched_blocks().size() == touched_expected.size());
    std::set<std::size_t> touched_actual;
    for (State block_idx : p.touched_blocks()) {
        CHECK(touched_actual.insert(block_idx).second);
    }
    CHECK(touched_actual == touched_expected);
}

using Model = std::vector<std::size_t>;

Model make_model(const Partition& p) {
    Model result(p.num_of_states());
    for (std::size_t state = 0; state < result.size(); ++state) {
        result[state] = p.get_block_idx_of_state(state);
    }
    return result;
}

void check_model(const Partition& p, const Model& model) {
    REQUIRE(model.size() == p.num_of_states());
    for (std::size_t state = 0; state < model.size(); ++state) {
        CHECK(p.get_block_idx_of_state(state) == model[state]);
    }
}

std::vector<SplitPair> refine_model(
    Model& model, const Partition& before, const StateSet& marked,
    std::optional<std::size_t> only_block = std::nullopt) {
    std::vector<SplitPair> splits;
    const auto old_blocks = before.num_of_blocks();
    for (std::size_t block_idx = 0; block_idx < old_blocks; ++block_idx) {
        if (only_block && *only_block != block_idx) {
            continue;
        }
        const auto members = states_of_block(before, block_idx);
        std::size_t number_marked = 0;
        for (State state : members) {
            number_marked += marked.count(state);
        }
        if (number_marked == 0 || number_marked == members.size()) {
            continue;
        }
        const bool representative_marked =
            marked.count(before.get_block_repr_of_block_idx(block_idx)) != 0;
        const auto new_block_idx = old_blocks + splits.size();
        const auto previous_node = before.get_node_idx_of_block_idx(block_idx);
        for (State state : members) {
            if ((marked.count(state) != 0) != representative_marked) {
                model[state] = new_block_idx;
            }
        }
        splits.emplace_back(block_idx, new_block_idx, previous_node);
    }
    return splits;
}

void check_splits(const std::vector<SplitPair>& actual,
                  const std::vector<SplitPair>& expected) {
    REQUIRE(actual.size() == expected.size());
    for (std::size_t i = 0; i < expected.size(); ++i) {
        CHECK(actual[i].first_block_idx == expected[i].first_block_idx);
        CHECK(actual[i].second_block_idx == expected[i].second_block_idx);
        CHECK(actual[i].node_idx == expected[i].node_idx);
    }
}

GenerationalSparseSet<State> make_markings(std::size_t domain_size,
                                           const StateSet& marked) {
    GenerationalSparseSet<State> result(domain_size);
    for (State state : marked) {
        CHECK(result.insert(state));
    }
    return result;
}

void split_externally(Partition& p, Model& model, const StateSet& marked,
                      std::optional<std::size_t> only_block = std::nullopt) {
    auto markings = make_markings(p.num_of_states(), marked);
    auto expected = refine_model(model, p, marked, only_block);
    const auto old_blocks = p.num_of_blocks();
    const auto old_nodes = p.num_of_nodes();
    const auto actual = only_block ? p.split_blocks(markings, *only_block)
                                   : p.split_blocks(markings);
    check_splits(actual, expected);
    CHECK(p.num_of_blocks() == old_blocks + expected.size());
    CHECK(p.num_of_nodes() == old_nodes + 2 * expected.size());
    check_model(p, model);
    check_invariants(p);
}

void split_internally(Partition& p, Model& model, const StateSet& marked,
                      std::size_t block_idx) {
    for (State state : marked) {
        p.mark(state);
    }
    auto expected = refine_model(model, p, marked, block_idx);
    const auto old_blocks = p.num_of_blocks();
    const auto old_nodes = p.num_of_nodes();
    const auto actual = p.split_blocks_inner(block_idx);
    check_splits(actual, expected);
    CHECK(p.num_of_blocks() == old_blocks + expected.size());
    CHECK(p.num_of_nodes() == old_nodes + 2 * expected.size());
    check_model(p, model);
    check_invariants(p);
    check_markings(p, marked);
}

struct NodeSnapshot {
    StateSet states;
    State representative;
};
using NodeSnapshots = std::vector<NodeSnapshot>;

void check_and_extend_history(const Partition& p, NodeSnapshots& history) {
    REQUIRE(history.size() <= p.num_of_nodes());
    for (std::size_t i = 0; i < history.size(); ++i) {
        CHECK(states_of_node(p, i) == history[i].states);
        CHECK(p.get_block_repr_of_node_idx(i) == history[i].representative);
    }
    for (std::size_t i = history.size(); i < p.num_of_nodes(); ++i) {
        history.push_back({states_of_node(p, i), p.get_block_repr_of_node_idx(i)});
    }
}

}

TEST_CASE("mata::utils::Partition - initialization", "[partition]") {
    SECTION("Default and zero-state partitions") {
        Partition default_partition;
        Partition empty(0);
        check_invariants(default_partition);
        check_invariants(empty);
        CHECK(default_partition == empty);
        CHECK(empty.in_same_block(std::vector<State>{}));
        CHECK(empty.num_of_marked_states() == 0);
        empty.clear_markings();
        CHECK(empty.touched_blocks().empty());
    }

    SECTION("One block and one state") {
        Partition p(1);
        check_invariants(p);
        CHECK(p.num_of_blocks() == 1);
        CHECK(p.num_of_nodes() == 1);
        CHECK(p.get_block(0).size() == 1);
        CHECK(p.get_block_repr_of_block_idx(0) == 0);
        CHECK(p.in_same_block(std::vector<State>{0, 0}));
    }

    SECTION("Implicit and explicitly supplied full block") {
        Partition p(10);
        Partition q(10, {{0, 1, 2, 3, 4, 5, 6, 7, 8, 9}});
        check_invariants(p);
        check_invariants(q);
        CHECK(p == q);
        CHECK(p.num_of_blocks() == 1);
        CHECK(p.num_of_nodes() == 1);
        CHECK(p.get_block_repr_of_state(9) == 0);
    }

    SECTION("Partial input creates a block with all missing states") {
        Partition p(10, {{0, 5, 8}, {9, 1}});
        check_invariants(p);
        CHECK(p.num_of_blocks() == 3);
        CHECK(p.num_of_nodes() == 3);
        CHECK(states_of_block(p, 0) == StateSet{0, 5, 8});
        CHECK(states_of_block(p, 1) == StateSet{1, 9});
        CHECK(states_of_block(p, 2) == StateSet{2, 3, 4, 6, 7});
        CHECK(p.get_block_repr_of_block_idx(0) == 0);
        CHECK(p.get_block_repr_of_block_idx(1) == 9);
        CHECK(p.get_block_repr_of_block_idx(2) == 2);
    }

    SECTION("Several blocks, arbitrary order, singletons") {
        Partition p(7, {{5, 1}, {6}, {4, 2}, {0}, {3}});
        check_invariants(p);
        CHECK(p.num_of_blocks() == 5);
        CHECK(p.num_of_nodes() == 5);
        CHECK(p.in_same_block(std::vector<State>{5, 1}));
        CHECK(p.in_same_block(std::vector<State>{4, 2}));
        CHECK_FALSE(p.in_same_block(0, 3));
        CHECK_FALSE(p.in_same_block(std::vector<State>{0, 1, 2}));
        CHECK(p.get_block_repr_of_block_idx(0) == 5);
    }
}

TEST_CASE("mata::utils::Partition - marking", "[partition]") {
    SECTION("Marking is idempotent and counts are per block") {
        Partition p(8, {{0, 2, 4}, {1, 3}, {5, 6, 7}});
        check_markings(p, {});
        p.mark(0);
        p.mark(0);
        p.mark(2);
        p.mark(1);
        p.mark(6);
        check_markings(p, {0, 1, 2, 6});
        CHECK(p.is_touched(0));
        CHECK_FALSE(p.is_fully_marked(0));
        CHECK(p.is_fully_marked(1) == false);
    }

    SECTION("Fully marked and untouched blocks") {
        Partition p(8, {{0, 2, 4}, {1, 3}, {5, 6, 7}});
        for (State state : StateSet{0, 2, 4, 1, 3}) {
            p.mark(state);
        }
        check_markings(p, {0, 1, 2, 3, 4});
        CHECK(p.is_fully_marked(0));
        CHECK(p.is_fully_marked(1));
        CHECK_FALSE(p.is_touched(2));
        CHECK_FALSE(p.is_fully_marked(2));
    }

    SECTION("Repeated clear and reuse") {
        Partition p(8, {{0, 2, 4}, {1, 3}, {5, 6, 7}});
        for (std::size_t iteration = 0; iteration < 128; ++iteration) {
            p.mark(0);
            p.mark(7);
            p.mark(7);
            check_markings(p, {0, 7});
            p.clear_markings();
            check_markings(p, {});
        }
    }
}

TEST_CASE("mata::utils::Partition - external splitting", "[partition]") {
    SECTION("Empty, fully marked, and singleton blocks stay unchanged") {
        Partition p(5);
        Model model = make_model(p);
        split_externally(p, model, {});
        split_externally(p, model, {0, 1, 2, 3, 4});
        split_externally(p, model, {0, 1});
        split_externally(p, model, {0, 1});
        split_externally(p, model, {0});
        split_externally(p, model, {1});
        split_externally(p, model, {2, 3, 4});
        split_externally(p, model, {2});
        split_externally(p, model, {3});
        CHECK(p.num_of_blocks() == 5);
        CHECK(p.num_of_nodes() == 9);
        split_externally(p, model, {0, 2, 4});
        CHECK(p.num_of_blocks() == 5);
    }

    SECTION("Global split affects several blocks in a single pass") {
        Partition p(10, {{0, 2, 4, 6}, {1, 3, 5, 7}, {8, 9}});
        Model model = make_model(p);
        split_externally(p, model, {0, 1, 3, 4, 8});
        CHECK(p.num_of_blocks() == 6);
        split_externally(p, model, {0, 2, 5, 6, 7, 9});
        split_externally(p, model, {0, 1, 2, 3, 4, 5, 6, 7, 8, 9});
        split_externally(p, model, {});
    }

    SECTION("Split only the selected block") {
        Partition p(8, {{0, 2, 4, 6}, {1, 3, 5, 7}});
        Model model = make_model(p);
        split_externally(p, model, {0, 1}, 1);
        CHECK(p.num_of_blocks() == 3);
        split_externally(p, model, {0, 2}, 0);
        CHECK(p.num_of_blocks() == 4);
        split_externally(p, model, {1, 3}, 2);
        split_externally(p, model, {}, 0);
    }

    SECTION("Representative stays in the original block") {
        Partition p(7);
        Model model = make_model(p);
        const State representative = p.get_block_repr_of_block_idx(0);
        split_externally(p, model, {2, 4, 6});
        CHECK(p.get_block_repr_of_block_idx(0) == representative);
        split_externally(p, model, {0, 1});
        CHECK(p.get_block_repr_of_block_idx(0) == representative);
    }
}

TEST_CASE("mata::utils::Partition - internal splitting", "[partition]") {
    SECTION("Markings remain consistent when representative is marked") {
        Partition p(6);
        Model model = make_model(p);
        split_internally(p, model, {0, 2, 4}, 0);
        split_internally(p, model, {0, 2, 4}, 1);
        p.clear_markings();
        check_markings(p, {});
    }

    SECTION("Markings remain consistent when representative is unmarked") {
        Partition p(6);
        Model model = make_model(p);
        split_internally(p, model, {1, 3, 5}, 0);
        split_internally(p, model, {1, 3, 5}, 1);
        p.clear_markings();
        check_markings(p, {});
    }

    SECTION("Several splits with marking additional states between steps") {
        Partition p(8);
        Model model = make_model(p);
        StateSet marked{0, 2, 4};
        split_internally(p, model, marked, 0);
        p.mark(6);
        marked.insert(6);
        auto predicted = refine_model(model, p, marked, 1);
        auto actual = p.split_blocks_inner(1);
        check_splits(actual, predicted);
        check_model(p, model);
        check_invariants(p);
        check_markings(p, marked);

        p.mark(3);
        marked.insert(3);
        predicted = refine_model(model, p, marked, 1);
        actual = p.split_blocks_inner(1);
        check_splits(actual, predicted);
        check_model(p, model);
        check_invariants(p);
        check_markings(p, marked);

        p.clear_markings();
        check_markings(p, {});
    }
}

TEST_CASE("mata::utils::Partition - historical nodes", "[partition]") {
    Partition p(9, {{0, 1, 2, 3, 4}, {5, 6, 7, 8}});
    Model model = make_model(p);
    NodeSnapshots history;
    check_and_extend_history(p, history);

    split_externally(p, model, {0, 2, 4, 5, 7});
    check_and_extend_history(p, history);
    split_externally(p, model, {0, 1, 5, 6});
    check_and_extend_history(p, history);
    split_externally(p, model, {2, 3, 6, 8});
    check_and_extend_history(p, history);
    split_externally(p, model, {0, 3, 4, 7, 8});
    check_and_extend_history(p, history);

    for (std::size_t node_idx = 0; node_idx < p.num_of_nodes(); ++node_idx) {
        const auto descendants = blocks_of_node(p, node_idx);
        StateSet union_of_leaf_states;
        for (std::size_t block_idx : descendants) {
            const auto members = states_of_block(p, block_idx);
            union_of_leaf_states.insert(members.begin(), members.end());
        }
        CHECK(union_of_leaf_states == states_of_node(p, node_idx));
    }
}

TEST_CASE("mata::utils::Partition - debug output", "[partition]") {
    Partition p(4);
    auto model = make_model(p);
    split_externally(p, model, {0, 2});
    p.mark(0);
    std::ostringstream out;
    out << p;
    const auto text = out.str();
    CHECK(text.find("NUM OF STATES: 4") != std::string::npos);
    CHECK(text.find("NUM OF BLOCKS: 2") != std::string::npos);
    CHECK(text.find("NUM OF NODES: 3") != std::string::npos);
    CHECK(text.find("STATE INFO:") != std::string::npos);
    CHECK(text.find("BLOCK ITEMS:") != std::string::npos);
    CHECK(text.find("MARKED:") != std::string::npos);
}

TEST_CASE("mata::utils::Partition - copying and moving", "[partition]") {
    Partition original(8);
    Model model = make_model(original);
    split_externally(original, model, {0, 2, 4, 6});
    original.mark(0);
    original.mark(1);

    SECTION("Copy construction preserves nodes and markings") {
        Partition copy(original);
        check_invariants(copy);
        CHECK(copy == original);
        CHECK(copy.num_of_nodes() == original.num_of_nodes());
        check_markings(copy, {0, 1});
        copy.clear_markings();
        auto copy_model = make_model(copy);
        split_externally(copy, copy_model, {0});
        CHECK(original.num_of_nodes() == 3);
        check_markings(original, {0, 1});
    }

    SECTION("Copy assignment over differently sized object") {
        Partition target(3, {{0}, {1}});
        target = original;
        check_invariants(target);
        CHECK(target == original);
        CHECK(target.num_of_nodes() == original.num_of_nodes());
        check_markings(target, {0, 1});
        target.clear_markings();
        CHECK(original.num_of_marked_states() == 2);
    }

    SECTION("Assignment from an empty partition") {
        Partition target(original);
        Partition empty;
        target = empty;
        check_invariants(target);
        CHECK(target == empty);
    }

    SECTION("Move construction creates a fully working destination") {
        Partition source(original);
        Partition moved(std::move(source));
        check_invariants(moved);
        CHECK(moved == original);
        check_markings(moved, {0, 1});
        moved.clear_markings();
        auto moved_model = make_model(moved);
        split_externally(moved, moved_model, {0, 1});
    }

    SECTION("Move assignment creates a fully working destination") {
        Partition source(original);
        Partition target(2);
        target = std::move(source);
        check_invariants(target);
        CHECK(target == original);
        check_markings(target, {0, 1});
    }
}

TEST_CASE("mata::utils::Partition - equality", "[partition]") {
    Partition a(8);
    Partition b(8);
    Partition different_domain(9);
    CHECK(a == b);
    CHECK_FALSE(a != b);
    CHECK(a != different_domain);

    auto marks = make_markings(8, {0, 1});
    a.split_blocks(marks);
    CHECK(a != b);
    CHECK(b != a);

    marks = make_markings(8, {2, 3});
    a.split_blocks(marks);
    marks = make_markings(8, {2, 3});
    b.split_blocks(marks);
    marks = make_markings(8, {0, 1});
    b.split_blocks(marks);
    CHECK(a == b);
    CHECK_FALSE(a != b);

    Partition same_blocks_different_input_order(8, {{2, 3}, {0, 1}});
    CHECK(a == same_blocks_different_input_order);
    CHECK(same_blocks_different_input_order == a);
}

TEST_CASE("mata::utils::Partition - deterministic differential tests", "[partition]") {
    for (std::uint32_t seed = 1; seed <= 6; ++seed) {
        std::mt19937 rng(0xC0FFEEu + seed);
        const std::size_t n = 3 + seed;
        Partition p(n);
        Model model = make_model(p);
        NodeSnapshots history;
        check_and_extend_history(p, history);

        for (std::size_t step = 0; step < 55; ++step) {
            StateSet marked;
            for (State state = 0; state < n; ++state) {
                if ((rng() % 3) == 0) {
                    marked.insert(state);
                }
            }
            const auto mode = rng() % 3;
            if (mode == 0) {
                split_externally(p, model, marked);
            } else if (mode == 1) {
                const auto chosen = rng() % p.num_of_blocks();
                split_externally(p, model, marked, chosen);
            } else {
                p.clear_markings();
                split_internally(p, model, marked, rng() % p.num_of_blocks());
                p.clear_markings();
                check_markings(p, {});
            }
            check_and_extend_history(p, history);
        }
    }
}

TEST_CASE("mata::utils::Partition - differential tests with multiple initial blocks", "[partition]") {
    for (std::uint32_t seed = 1; seed <= 8; ++seed) {
        std::mt19937 rng(0x5EEDu + seed);
        const std::size_t n = 6 + seed;
        std::vector<std::vector<State>> groups(4);
        for (State state = 0; state < n; ++state) {
            if ((rng() % 5) != 0) {
                groups[rng() % groups.size()].push_back(state);
            }
        }
        mata::utils::StateBlocks initial;
        for (const auto& group : groups) {
            if (!group.empty()) initial.push_back(group);
        }
        Partition p(n, initial);
        Model model = make_model(p);
        NodeSnapshots history;
        check_invariants(p);
        check_and_extend_history(p, history);
        for (std::size_t step = 0; step < 32; ++step) {
            StateSet marked;
            for (State state = 0; state < n; ++state) {
                if (rng() % 2 == 0) marked.insert(state);
            }
            if (rng() % 2 == 0) {
                split_externally(p, model, marked);
            } else {
                split_externally(p, model, marked, rng() % p.num_of_blocks());
            }
            check_and_extend_history(p, history);
        }
    }
}

TEST_CASE("mata::utils::Partition - self copy assignment regression", "[partition]") {
    Partition p(5, {{0, 1}, {2, 3}});
    const Partition expected(p);
    p = p;
    CHECK(p == expected);
    check_invariants(p);
}

TEST_CASE("mata::utils::Partition - self move assignment regression", "[partition]") {
    Partition p(5, {{0, 1}, {2, 3}});
    const Partition expected(p);
    Partition& alias = p;
    p = std::move(alias);
    CHECK(p == expected);
    check_invariants(p);
}

TEST_CASE("mata::utils::Partition - BlocksInNode reset regression", "[partition]") {
    Partition p(4);
    auto range = p.get_blocks_in_node(0);
    std::vector<std::size_t> first, second;
    for (auto block : range) first.push_back(block);
    range.reset();
    for (auto block : range) second.push_back(block);
    CHECK(first == second);
}

TEST_CASE("mata::utils::Partition - mixed marking contract", "[partition][.contract-review]") {
    Partition p(4);
    p.mark(0);
    p.mark(1);
    auto external = make_markings(4, {0});
    p.split_blocks(external);
    check_markings(p, {0, 1});
}
