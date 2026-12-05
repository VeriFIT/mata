#include <catch2/catch_test_macros.hpp>

#include <cstddef>
#include <cstdint>

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfa/simulation.hh"
#include "mata/utils/partition-relation-pair.hh"

using namespace mata::nfa;
using namespace mata::nfa::algorithms;

namespace {

using PRP = mata::utils::PartitionRelationPair;
using SimlibRel = Simlib::Util::BinaryRelation;
using NfaSim = simulation::Simulation;

// Compare the induced state relations, independently of block numbering.
bool sim_eq(const PRP& first, const SimlibRel& second) {
    if(first.num_of_states() != second.size() ||
       first.num_of_blocks() != first.relation.size()) {
        return false;
    }

    for(State from = 0; from < first.num_of_states(); ++from) {
        for(State to = 0; to < first.num_of_states(); ++to) {
            if(first.related_states(from, to) != second.get(from, to)) {
                return false;
            }
        }
    }
    return true;
}

void check_simulation(const Nfa& aut) {
    const PRP prp = NfaSim(aut).compute_simulation();
    const SimlibRel reference = compute_relation(aut);
    CHECK(sim_eq(prp, reference));
}

// Enumerate every transition relation over one symbol and every final set.
// This helper is used only for n <= 4, so the bit mask fits into uint64_t.
void check_all_one_symbol_automata(size_t n) {
    const std::uint64_t count = std::uint64_t{1} << (n * n + n);
    for(std::uint64_t mask = 0; mask < count; ++mask) {
        CAPTURE(n, mask);
        Nfa aut(n);
        std::uint64_t bits = mask;

        for(State from = 0; from < n; ++from) {
            for(State to = 0; to < n; ++to) {
                if(bits & 1) { aut.delta.add(from, 0, to); }
                bits >>= 1;
            }
        }
        for(State state = 0; state < n; ++state) {
            if(bits & 1) { aut.final.insert(state); }
            bits >>= 1;
        }

        // Stop at the first counterexample; the mask identifies the input.
        const PRP prp = NfaSim(aut).compute_simulation();
        REQUIRE(sim_eq(prp, compute_relation(aut)));
    }
}

} // namespace

TEST_CASE("mata::utils::Simulation") {
    SECTION("Empty automaton") {
        Nfa aut(0);
        NfaSim simulation(aut);

        const PRP prp = simulation.compute_simulation();
        CHECK(prp.num_of_states() == 0);
        CHECK(prp.num_of_blocks() == 0);
        CHECK(prp.relation.size() == 0);
        CHECK(simulation.compute_reduced_nfa().num_of_states() == 0);
    }

    SECTION("One state automata") {
        Nfa aut(1);
        check_simulation(aut);
        aut.final = {0};
        check_simulation(aut);
        aut.delta.add(0, 0, 0);
        aut.final = {};
        check_simulation(aut);
        aut.final = {0};
        check_simulation(aut);
    }

    SECTION("Final and nonfinal states without transitions") {
        Nfa aut(3);
        aut.final = {0, 2};

        const PRP prp = NfaSim(aut).compute_simulation();
        CHECK(prp.num_of_blocks() == 2);
        CHECK(prp.related_states(0, 2));
        CHECK(prp.related_states(2, 0));
        CHECK(prp.related_states(1, 0));
        CHECK_FALSE(prp.related_states(0, 1));
        CHECK(sim_eq(prp, compute_relation(aut)));
    }

    SECTION("Final states with different outgoing transitions") {
        Nfa aut(2);
        aut.final = {0, 1};
        aut.delta.add(0, 0, 0);
        check_simulation(aut);
    }

    SECTION("Two symbols and nondeterministic transitions") {
        Nfa aut(4);
        aut.delta.add(0, 0, 0);
        aut.delta.add(0, 1, 1);
        aut.delta.add(0, 1, 3);
        aut.delta.add(1, 1, 1);
        aut.delta.add(1, 0, 2);
        check_simulation(aut);
    }

    SECTION("Nondeterministic successors with different finality") {
        Nfa aut(3);
        aut.final = {0};
        aut.delta.add(1, 0, 0);
        aut.delta.add(1, 0, 1);
        aut.delta.add(2, 0, 1);
        check_simulation(aut);
    }

    SECTION("Repeated simulation computation") {
        Nfa aut(3);
        aut.final = {0};
        aut.delta.add(1, 0, 0);
        aut.delta.add(1, 0, 1);
        aut.delta.add(2, 0, 1);

        NfaSim simulation(aut);
        const PRP first = simulation.compute_simulation();
        const PRP second = simulation.compute_simulation();

        CHECK(first == second);
        CHECK(sim_eq(first, compute_relation(aut)));
    }

    SECTION("Multiple successors and a second symbol") {
        Nfa aut(4);
        aut.final = {0};
        aut.delta.add(1, 0, 0);
        aut.delta.add(2, 0, 2);
        aut.delta.add(3, 0, 0);
        aut.delta.add(3, 0, 1);
        aut.delta.add(3, 0, 2);
        aut.delta.add(3, 1, 3);
        check_simulation(aut);
    }

    SECTION("Chain with an isolated state") {
        Nfa aut(4);
        aut.delta.add(0, 0, 2);
        aut.delta.add(1, 0, 0);
        check_simulation(aut);
    }

    SECTION("Multiple successors with a self-loop") {
        Nfa aut(4);
        aut.final = {0};
        aut.delta.add(1, 0, 0);
        aut.delta.add(2, 0, 2);
        aut.delta.add(3, 0, 0);
        aut.delta.add(3, 0, 1);
        check_simulation(aut);
    }

    SECTION("Overlapping successor sets") {
        Nfa aut(4);
        aut.initial = {1};
        aut.final = {2};
        aut.delta.add(0, 0, 1);
        aut.delta.add(0, 0, 2);
        aut.delta.add(0, 0, 3);
        aut.delta.add(1, 0, 2);
        aut.delta.add(1, 0, 3);
        check_simulation(aut);
    }

    SECTION("Path through a final state") {
        Nfa aut(5);
        aut.initial = {0};
        aut.final = {2};
        aut.delta.add(0, 0, 1);
        aut.delta.add(1, 0, 2);
        aut.delta.add(2, 0, 3);
        aut.delta.add(3, 0, 4);
        check_simulation(aut);
    }

    SECTION("Cycles with mixed finality") {
        Nfa aut(3);
        aut.final = {0, 1};
        aut.delta.add(0, 0, 0);
        aut.delta.add(0, 0, 1);
        aut.delta.add(1, 0, 2);
        aut.delta.add(2, 0, 1);
        aut.delta.add(2, 0, 0);
        check_simulation(aut);
    }

    SECTION("Self-loops with and without a final successor") {
        Nfa aut(4);
        aut.final = {0};
        aut.delta.add(1, 0, 0);
        aut.delta.add(2, 0, 0);
        aut.delta.add(2, 0, 2);
        aut.delta.add(3, 0, 3);
        check_simulation(aut);
    }

    SECTION("Different distances to a final state") {
        Nfa aut(4);
        aut.final = {0};
        aut.delta.add(1, 0, 0);
        aut.delta.add(2, 0, 1);
        aut.delta.add(3, 0, 0);
        aut.delta.add(3, 0, 1);
        check_simulation(aut);
    }

    SECTION("Transitions between final states") {
        Nfa aut(4);
        aut.final = {0, 3};
        aut.delta.add(0, 0, 3);
        aut.delta.add(2, 0, 0);
        check_simulation(aut);
    }

    SECTION("Overlapping successor sets with cycles") {
        Nfa aut(4);
        aut.final = {1, 2};
        aut.delta.add(1, 0, 0);
        aut.delta.add(2, 0, 0);
        aut.delta.add(2, 0, 1);
        aut.delta.add(1, 0, 3);
        aut.delta.add(3, 0, 1);
        aut.delta.add(3, 0, 2);
        aut.delta.add(3, 0, 3);
        check_simulation(aut);
    }

    SECTION("Cycles leading to distinct final states") {
        Nfa aut(5);
        aut.final = {0, 2};
        aut.delta.add(1, 0, 2);
        aut.delta.add(2, 0, 2);
        aut.delta.add(3, 0, 3);
        aut.delta.add(3, 0, 4);
        aut.delta.add(4, 0, 0);
        aut.delta.add(4, 0, 3);
        check_simulation(aut);
    }

    SECTION("Symbols with identical transition relations") {
        Nfa aut(3);
        aut.initial = {0};
        aut.final = {2};
        for(mata::Symbol symbol : {0, 1}) {
            aut.delta.add(0, symbol, 1);
            aut.delta.add(0, symbol, 2);
        }
        check_simulation(aut);

        const Nfa reduced = NfaSim(aut).compute_reduced_nfa();
        CHECK(are_equivalent(aut, reduced));
        CHECK(reduced.delta.num_of_transitions() == 2);
    }

    SECTION("Simulation reduction removes a dominated transition") {
        Nfa aut(3);
        aut.initial = {0};
        aut.final = {2};
        aut.delta.add(0, 0, 1);
        aut.delta.add(0, 0, 2);

        NfaSim simulation(aut);
        const Nfa reduced = simulation.compute_reduced_nfa();

        CHECK(are_equivalent(aut, reduced));
        CHECK(reduced.num_of_states() == 3);
        CHECK(reduced.delta.num_of_transitions() == 1);
    }

    SECTION("Simulation reduction merges equivalent states") {
        Nfa aut(3);
        aut.initial = {0};
        aut.final = {1, 2};
        aut.delta.add(0, 0, 1);
        aut.delta.add(0, 0, 2);

        NfaSim simulation(aut);
        const PRP before = simulation.compute_simulation();
        const Nfa reduced = simulation.compute_reduced_nfa();
        const PRP after = simulation.compute_simulation();

        CHECK(before == after);
        CHECK(sim_eq(after, compute_relation(aut)));
        CHECK(are_equivalent(aut, reduced));
        CHECK(reduced.num_of_states() == 2);
        CHECK(reduced.delta.num_of_transitions() == 1);
    }

    SECTION("All two-state automata over one symbol") {
        check_all_one_symbol_automata(2);
    }

    SECTION("All three-state automata over one symbol") {
        check_all_one_symbol_automata(3);
    }
}

// Keep the expensive exhaustive test out of the default test run.
TEST_CASE("mata::utils::Simulation exhaustive four-state automata", "[.][simulation]") {
    check_all_one_symbol_automata(4);
}
