#include <vector>

#include "mata/nfa/simulation.hh"

namespace mata::nfa::simulation {

/**
 * Separates final and non-final states into distinct blocks
 * and removes relation pairs violating the finality condition.
 *
 * Merged predecessor sets and the block relation are updated
 * after each split.
 */
void Simulation::split_by_final_states(void) {
    if(init_nfa_.final.empty() ||
       init_nfa_.final.size() == num_of_states_) {
        return;
    }

    part_.clear_markings();

    // Mark all final states.
    for(State state : init_nfa_.final) {
        part_.mark(state);
    }

    // Collect touched blocks before modifying the partition.
    std::vector<size_t> touched_blocks;
    for(size_t idx : part_.touched_blocks()) {
        touched_blocks.push_back(idx);
    }

    for(size_t idx : touched_blocks) {
        const auto split_pairs = part_.split_blocks_inner(idx);
        if(split_pairs.empty()) { continue; }

        const size_t idx_c = split_pairs.front().first_block_idx;
        sparse_rel_.extend_and_copy(idx_c, idx_c);

        for(size_t symbol : nfa_.get_valid_symbols()) {
            mt_[symbol].split_block(nfa_, part_, idx_c);
        }
    }

    // A non-final block cannot simulate a final block.
    // After splitting, every block is either fully marked
    // or entirely unmarked.
    for(size_t idx_d = 0; idx_d < part_.num_of_blocks(); ++idx_d) {
        if(part_.is_touched(idx_d)) { continue; }

        auto col_range = sparse_rel_.col(idx_d);
        for(auto it = col_range.begin(); it != col_range.end(); ) {
            if(part_.is_touched(*it)) {
                it = col_range.erase(it);
            } else {
                ++it;
            }
        }
    }

    part_.clear_markings();
}

/**
 * Initializes the partition-relation pair and the auxiliary data
 * structures before the main refinement loop.
 *
 * The partition is first refined by finality and enabled symbols.
 * Counters are then initialized as if the relation were universal,
 * and all missing relation pairs are recorded in the first worklist.
 * The first call to sim_update_data() accounts for these removals.
 *
 * Requires a nonempty input automaton and reset working structures.
 */
void Simulation::sim_init(void) {
    // Construct merged predecessor sets for representative symbols.
    // Keep an entry for every symbol index, including unused indices.
    mt_.reserve(num_of_symbols_);
    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
        if(nfa_.get_valid_symbols()[symbol]) {
            mt_.emplace_back(nfa_, part_, symbol);
        } else {
            mt_.emplace_back();
        }
    }

    // Finality splitting precedes initialization of the other
    // block- and node-indexed data structures.
    split_by_final_states();

    size_t num_of_blocks = part_.num_of_blocks();
    const size_t num_of_nodes = part_.num_of_nodes();

    for(size_t symbol : nfa_.get_valid_symbols()) {
        pred_repr[symbol].resize(num_of_blocks);
    }

    // Create one counter row per block and register columns only
    // for (representative block, symbol) pairs with outgoing transitions.
    for(size_t row = 1; row < num_of_blocks; ++row) {
        smart_counters_.copy_row(0);
    }
    smart_counters_.resize_map(num_of_blocks);
    for(size_t i = 0; i < num_of_blocks; ++i) {
        const State repr = part_.get_block_repr_of_block_idx(i);
        for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
            if(nfa_.get_valid_symbols()[symbol] && nfa_.has_successor(repr, symbol)) {
                smart_counters_.map_insert(i, symbol);
            }
        }
    }
    smart_counters_.introduce_keys();

    // Initialize block representatives and their predecessor lists.
    for(size_t block_idx = 0; block_idx < num_of_blocks; ++block_idx) {
        split_counts_.push_back(0);
        repr_.push_back(part_.get_block_repr_of_block_idx(block_idx));

        // Register each representative once per symbol and successor block.
        for(size_t symbol : nfa_.get_valid_symbols()) {
            noticed.clear();
            for(State state : nfa_.successors(repr_.back(), symbol)) {
                const size_t target_block_idx = part_.get_block_idx_of_state(state);
                if(!noticed[target_block_idx]) {
                    pred_repr[symbol][target_block_idx].emplace_back(repr_.back());
                    noticed.insert(target_block_idx);
                }
            }
        }
        noticed.clear();
    }

    // Initialize node-indexed removal lists and incoming symbols,
    // including the historical nodes created by finality splitting.
    for(size_t node_idx = 0; node_idx < num_of_nodes; ++node_idx) {
        in.emplace_back();
        not_rel_1.emplace_back();
        not_rel_2.emplace_back();
    }

    for(size_t symbol : nfa_.get_valid_symbols()) {
        for(size_t node_idx = 0; node_idx < num_of_nodes; ++node_idx) {
            if(!mt_[symbol].get_node(node_idx).empty()) {
                in[node_idx].push_back(symbol);
            }
        }
    }

    // Refine blocks by enabled symbols. After each split, remove
    // relation pairs whose simulator lacks a required outgoing symbol.
    for(size_t symbol : nfa_.get_valid_symbols()) {
        for(State from = 0; from < num_of_states_; ++from) {
            if(!nfa_.successors(from, symbol).empty()) {
                part_.mark(from);
            }
        }

        split_blocks();

        num_of_blocks = part_.num_of_blocks();
        for(size_t idx_d = 0; idx_d < num_of_blocks; ++idx_d) {
            if(part_.touched_blocks()[idx_d]) { continue; }

            auto sparse_col = sparse_rel_.col(idx_d);
            for(auto it = sparse_col.begin(); it != sparse_col.end(); ) {
                if(part_.touched_blocks()[*it]) {
                    it = sparse_col.erase(it);
                } else {
                    ++it;
                }
            }
        }
        part_.clear_markings();
    }

    // Reset provisional counter values produced by enabled-symbol
    // splitting and seed the first worklist with all missing pairs.
    for(size_t idx_c = 0; idx_c < num_of_blocks; ++idx_c) {
        const size_t idx_c_node = part_.get_node_idx_of_block_idx(idx_c);

        for(size_t idx_d = 0; idx_d < num_of_blocks; ++idx_d) {
            for(size_t symbol : nfa_.get_valid_symbols()) {
                smart_counters_.set(symbol, idx_c, idx_d, 0);
            }

            if(!sparse_rel_.get(idx_c, idx_d)) {
                const size_t idx_d_node = part_.get_node_idx_of_block_idx(idx_d);
                not_rel_1[idx_c_node].emplace_back(idx_d_node);
                refiner_1.insert(idx_c_node);
            }
        }
    }

    noticed.clear();

    // Initialize counters with respect to the universal block relation.
    // Each distinct successor block contributes one to the counter
    // for every relation row. Missing pairs will be accounted for
    // by sim_update_data() at the start of the first iteration.
    for(size_t idx_c = 0; idx_c < num_of_blocks; ++idx_c) {
        for(size_t symbol : in[part_.get_node_idx_of_block_idx(idx_c)]) {
            for(State to : mt_[symbol].get_block(idx_c)) {
                const size_t idx_to = part_.get_block_idx_of_state(to);
                if(to != repr_[idx_to]) { continue; }
                noticed.insert(idx_to);
            }

            for(size_t idx_e : noticed) {
                for(size_t idx_d = 0; idx_d < num_of_blocks; ++idx_d) {
                    smart_counters_.inc(symbol, idx_d, idx_e);
                }
            }
            noticed.clear();
        }
    }

    noticed.clear();
}

} // namespace mata::nfa::simulation
