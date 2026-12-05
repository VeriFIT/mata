#include <vector>
#include <utility>

#include "mata/nfa/simulation.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/generational-sparse-set.hh"
#include "mata/utils/partition-relation-pair.hh"
#include "mata/utils/partition.hh"

using PartitionRelationPair = mata::utils::PartitionRelationPair;

namespace mata::nfa::simulation{

/***************************************
*                                      *
*              SIMULATION              *
*                                      *
***************************************/



/**
 * Resets the working data structures and restores the initial
 * partition-relation pair, allowing the Simulation object to be reused.
 */
void Simulation::reset_working_state() {
    num_of_states_ = init_nfa_.num_of_states();
    num_of_symbols_ = get_num_of_symbols();

    mt_.clear();
    in.clear();
    repr_.clear();
    split_counts_.clear();
    pred_tmp.clear();
    touched_1.clear();
    touched_2.clear();
    not_rel_1.clear();
    not_rel_2.clear();

    const size_t node_capacity = 2 * num_of_states_ + 1;


    // limited by maximal number of nodes
    not_rel_1.reserve(node_capacity);
    not_rel_2.reserve(node_capacity);

    // limited by maximal number of blocks
    touched_1.extend_domain(node_capacity);
    touched_2.extend_domain(node_capacity);

    // limited by maximal number of nodes
    refiner_1 = GenerationalSparseSet<size_t>(node_capacity);
    refiner_2 = GenerationalSparseSet<size_t>(node_capacity);

    pred_tmp.reserve(num_of_states_);

    pred_repr.clear();
    pred_repr.resize(num_of_symbols_);

    noticed = GenerationalSparseSet<size_t>(
        num_of_states_ + num_of_symbols_);

    smart_counters_ = SmartCounters(num_of_symbols_);

    // reusage of the the initial partition-relation pair
    part_ = init_part_;
    sparse_rel_ = init_sparse_rel_;
}

void Simulation::run_simulation(void) {
    reset_working_state();

    sim_init();
    refiner_2.clear();
    while(!refiner_1.empty()) {
        // Update counters to reflect the previously removed
        // relation pairs.
        sim_update_data();

        // Stabilize the partition with respect to the current refiners.
        while(true) {
            size_t former_blocks = part_.num_of_blocks();
            if(split_first()) {

                // Correct the first-type splits until no further
                // blocks are created.
                while(true) {
                    size_t processed = split_first_correction(former_blocks);
                    if(part_.num_of_blocks() == processed) { break; }
                    former_blocks = processed;
                }
            }

            // Second-type splits may require further first-type splits.
            if(!split_second()) { break; }
        }
        refine();
    }


}

/** Key function which computes simulation over a non-deterministic
* automaton.
* @brief computes a simulation
* @return returns simulation over an automaton
*/
PartitionRelationPair Simulation::compute_simulation(void) {
    // automaton with no states produces a trivial preorder
    if(!init_nfa_.num_of_states()) { 
        return PartitionRelationPair(0);
    }
    run_simulation();
    return PartitionRelationPair(std::move(part_), std::move(sparse_rel_));
}

Nfa Simulation::compute_reduced_nfa(void) {
    if(!init_nfa_.num_of_states()) { return Nfa{}; }

    run_simulation();
    const size_t num_of_blocks = part_.num_of_blocks();

    Nfa result = Nfa(num_of_blocks);

    // Map initial and final states to their corresponding blocks.
    for(State state : init_nfa_.initial) {
        result.initial.insert(part_.get_block_idx_of_state(state));
    }

    for(State state : init_nfa_.final) {
        result.final.insert(part_.get_block_idx_of_state(state));
    }

    // Construct transitions using the block representatives.
    for(size_t block_idx = 0; block_idx < num_of_blocks; ++block_idx) {
        const State repr = part_.get_block_repr_of_block_idx(block_idx);
        for(Symbol symbol : nfa_.out_symbols(repr)) {
            const Symbol counter_symbol = nfa_.symbol_repr(symbol);
            for(State target : nfa_.successors(repr, symbol)) {
                const size_t target_block = part_.get_block_idx_of_state(target);

                // Skip targets simulated by another reachable block.
                if(smart_counters_.get(counter_symbol, target_block, block_idx) > 1) {
                    continue;
                }
                result.delta.add(block_idx, symbol, target_block);
            }
        }
    }

    return result;
}



}