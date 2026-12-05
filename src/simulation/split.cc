#include <utility>
#include <vector>

#include "mata/nfa/simulation.hh"

namespace mata::nfa::simulation {

/**
 * Splits all partially marked blocks into marked and unmarked
 * subsets and updates the associated simulation data structures.
 *
 * The original block retains its representative state.
 * The other subset is assigned a new block index.
 */
void Simulation::split_blocks() {
    // Collect the blocks before splitting, since splitting modifies
    // the set of touched blocks.
    std::vector<size_t> unprocessed_blocks{};
    for(size_t block_idx : part_.touched_blocks()) {
        if(!part_.is_fully_marked(block_idx)) {
            unprocessed_blocks.emplace_back(block_idx);
        }
    }
    for(size_t block_idx : unprocessed_blocks) {
        std::vector<utils::SplitPair> split_pairs =
            part_.split_blocks_inner(block_idx);
        // Update the auxiliary structures immediately after each split.
        if(!split_pairs.empty()) {
            size_t idx_c = split_pairs.front().first_block_idx;
            size_t idx_d = split_pairs.front().second_block_idx;
            split_update_data(idx_c, idx_d);
        }
    }
}

/**
 * Extends the simulation data structures after splitting a block.
 *
 * A split introduces one new block and two new partition tree
 * nodes. The new block initially inherits the relation and
 * the counter row of the original block.
 *
 * @param idx_c index of the block retaining the old representative
 * @param idx_d index of the newly created block
 */
void Simulation::split_update_data_prepare(size_t idx_c, size_t idx_d) {

    for(size_t symbol : nfa_.get_valid_symbols()) {
        mt_[symbol].split_block(nfa_, part_, idx_c);
        pred_repr[symbol].emplace_back();
    }
    split_counts_.emplace_back(0);
    in.emplace_back();
    in.emplace_back();
    sparse_rel_.extend_and_copy(idx_c, idx_c);
    repr_.push_back(repr_[idx_c]);

    // Inherit the counter row and introduce keys for the outgoing
    // symbols of the new representative.
    smart_counters_.copy_row(idx_c);
    smart_counters_.resize_map(part_.num_of_blocks());
    for(size_t symbol : nfa_.get_valid_symbols()) {
        if(nfa_.has_successor(part_.get_block_repr_of_block_idx(idx_d), symbol)) {
            smart_counters_.map_insert(idx_d, symbol);
        }
    }
    smart_counters_.introduce_keys();
}

/**
 * Updates predecessor lists, counters and node metadata after a split.
 *
 * The original representative remains in block idx_c, so its
 * outgoing transitions do not need to be recomputed from scratch.
 * The new representative of idx_d must be registered separately.
 *
 * @param idx_c index of the block retaining the old representative
 * @param idx_d index of the newly created block
 */
void Simulation::split_update_data(size_t idx_c, size_t idx_d) {
    const size_t idx_c_node = part_.get_node_idx_of_block_idx(idx_c);
    const size_t idx_d_node = part_.get_node_idx_of_block_idx(idx_d);
    const size_t parent_node_idx = part_.get_node(idx_c_node).parent().value();

    split_update_data_prepare(idx_c, idx_d);

    // Redistribute the old representative predecessors between the two
    // child blocks. A representative may occur in both lists.
    for(size_t symbol : nfa_.get_valid_symbols()) {
        pred_tmp.clear();
        for(size_t state : pred_repr[symbol][idx_c]) {
            bool old_found = false;
            bool new_found = false;
            for(size_t s : nfa_.successors(state, symbol)) {
                const size_t target_block_idx = part_.get_block_idx_of_state(s);
                if(target_block_idx == idx_c) {
                    old_found = true;
                } else if(target_block_idx == idx_d) {
                    new_found = true;
                }
                if(old_found && new_found) { break; }
            }
            if(old_found) { pred_tmp.push_back(state); }
            if(new_found) { pred_repr[symbol][idx_d].push_back(state); }
        }
        std::swap(pred_tmp, pred_repr[symbol][idx_c]);
        pred_tmp.clear();
    }
    noticed.clear();

    // An existing representative reaching both child blocks now reaches
    // one additional distinct block. Increment the affected counter rows.
    for(size_t symbol : in[parent_node_idx]) {
        for(auto e : pred_repr[symbol][idx_c]) {
            touched_1.insert(part_.get_block_idx_of_state(e));
        }

        for(auto e : pred_repr[symbol][idx_d]) {
            size_t idx_e = part_.get_block_idx_of_state(e);
            if(touched_1[idx_e]) { touched_2.insert(idx_e); }
        }

        for(const size_t& idx_e : touched_2) {

            auto col_range = sparse_rel_.col(idx_c);
            for(auto it = col_range.begin(); it != col_range.end(); ++it) {
                smart_counters_.inc(symbol, *it, idx_e);
            }

        }
        touched_1.clear();
        touched_2.clear();
    }

    // Initialize the counter column of the newly selected representative.
    repr_[idx_d] = part_.get_block_repr_of_block_idx(idx_d);
    touched_1.clear();
    noticed.clear();

    for(size_t symbol : nfa_.out_symbols(repr_[idx_d])) {
        if(!nfa_.get_valid_symbols()[symbol]) { continue; }
        for(const State& e : nfa_.successors(repr_[idx_d], symbol)) {
            touched_1.insert(part_.get_block_idx_of_state(e));
        }
        for(const size_t& idx_e : touched_1) {

            auto col_range = sparse_rel_.col(idx_e);
            for(auto it = col_range.begin(); it != col_range.end(); ++it) {
                smart_counters_.inc(symbol, *it, idx_d);
            }

        }
        touched_1.clear();
    }

    // Determine incoming symbols of the two new tree nodes.
    for(size_t symbol : in[parent_node_idx]) {
        if(!mt_[symbol].get_node(idx_c_node).empty()) {
            in[idx_c_node].push_back(symbol);
        }
        if(!mt_[symbol].get_node(idx_d_node).empty()) {
            in[idx_d_node].push_back(symbol);
        }
    }

    // Register the new representative once per symbol and successor block.
    for(size_t symbol : nfa_.out_symbols(repr_.back())) {
        if(!nfa_.get_valid_symbols()[symbol]) { continue; }
        noticed.clear();
        for(size_t state : nfa_.successors(repr_.back(), symbol)) {
            size_t block_idx = part_.get_block_idx_of_state(state);
            if(!noticed[block_idx]) {
                pred_repr[symbol][block_idx].push_back(repr_.back());
                noticed.insert(block_idx);
            }
        }
    }

    noticed.clear();

    // Allocate empty removal lists for the two new tree nodes.
    not_rel_1.emplace_back();
    not_rel_1.emplace_back();
    not_rel_2.emplace_back();
    not_rel_2.emplace_back();
}

/**
 * Checks whether a predecessor of node B belongs to a block whose
 * representative has no successor in a block related to B's
 * current representative block.
 *
 * @param idx_b index of the refiner node B
 * @param symbol processed symbol
 * @return true if such a predecessor exists
 */
bool Simulation::at_least_one_split(size_t idx_b, size_t symbol) {
    size_t block_b_idx = part_.get_node(idx_b).first().block().idx();
    for(State state : mt_[symbol].get_node(idx_b)) {
        if(!smart_counters_.get(symbol, block_b_idx, part_.get_block_idx_of_state(state))) {
            return true;
        }
    }

    return false;
}

/**
 * Performs first-type splitting for each relevant refiner and symbol.
 * Marks predecessors of all blocks related to the current
 * representative block of the refiner.
 *
 * @return true if at least one new block was created
 */
bool Simulation::split_first(void) {
    size_t num_of_blocks = part_.num_of_blocks();
    for(const size_t& idx_b : refiner_1) {
        const auto& block_b = part_.get_node(idx_b).first().block();
        for(size_t symbol : in[idx_b]) {
            if(!at_least_one_split(idx_b, symbol)) { continue; }

            auto row_range = sparse_rel_.row(block_b.idx());
            for(auto it = row_range.begin(); it != row_range.end(); ++it) {
                for(const State& e : mt_[symbol].get_block(*it)) {
                    part_.mark(e);
                }
            }

            split_blocks();
            part_.clear_markings();
        }
    }
    return num_of_blocks != part_.num_of_blocks();
}

/**
 * Revisits first-type splitting for blocks created since the
 * previous pass. The newly selected representatives may expose
 * violations that were not detected using the old representatives.
 *
 * @param former_num_of_blocks number of blocks before the previous pass
 * @return number of blocks at entry, delimiting the processed range
 */
size_t Simulation::split_first_correction(size_t former_num_of_blocks) {
    // Blocks created during this pass are processed in the next pass.
    const size_t current_num_of_blocks = part_.num_of_blocks();
    for(size_t new_block = former_num_of_blocks; new_block < current_num_of_blocks; ++new_block) {
        for(const size_t& idx_b : refiner_1) {
            for(size_t symbol : in[idx_b]) {
                const auto& block_b = part_.get_node(idx_b).first().block();
                const size_t block_b_idx = block_b.idx();
                if(smart_counters_.get(symbol, block_b_idx, new_block)) { continue; }
                // Mark predecessors of the entire historical node.
                bool split = false;
                for(size_t state : mt_[symbol].get_node(idx_b)) {
                    if(!split && part_.get_block_idx_of_state(state) == new_block) {
                        split = true;
                    }
                    part_.mark(state);
                }
                if(!split) {
                    part_.clear_markings();
                    continue;
                }
                // Add predecessors of related blocks outside the node.
                auto row_range = sparse_rel_.row(block_b_idx);
                for(auto it = row_range.begin(); it != row_range.end(); ++it) {
                    if(part_.node_contains_block(idx_b, *it)) { continue; }
                    for(const State& e : mt_[symbol].get_block(*it)) {
                        part_.mark(e);
                    }
                }
                split_blocks();
                part_.clear_markings();
            }
        }
    }
    return current_num_of_blocks;
}

/**
 * Performs second-type splitting using the blocks contained in
 * each historical refiner node A.
 *
 * Compares the number of distinct successor blocks inside A with
 * the corresponding simulation counter and marks predecessors
 * of A in blocks for which these counts agree.
 *
 * @return true if at least one new block was created
 */
bool Simulation::split_second(void) {
    size_t num_of_blocks = part_.num_of_blocks();
    for(const size_t& idx_a : refiner_1) {
        const auto& node_a = part_.get_node(idx_a);
        const auto& block_a = node_a.first().block();
        for(const auto& symbol : in[idx_a]) {

            // Count distinct successor blocks inside A per representative.
            for(size_t idx_b : part_.get_blocks_in_node(idx_a)) {
                for(size_t state : pred_repr[symbol][idx_b]) {
                    size_t idx_e = part_.get_block_idx_of_state(state);
                    noticed.insert(idx_e);
                }
                for(const size_t& noticed_idx : noticed) {
                    split_counts_[noticed_idx]++;
                    touched_1.insert(noticed_idx);
                }
                noticed.clear();
            }

            // Identify blocks whose representative has matching counts.
            // Reset only counters that were used for this symbol.
            for(const size_t& idx_e : touched_1) {
                if(smart_counters_.get(symbol, block_a.idx(), idx_e) == split_counts_[idx_e]) {
                    touched_2.insert(idx_e);
                }

                split_counts_[idx_e] = 0;
            }
            for(const State& e : mt_[symbol].get_node(idx_a)) {
                if(touched_2[part_.get_block_idx_of_state(e)]) {
                    part_.mark(e);
                }
            }
            touched_1.clear();
            touched_2.clear();

            split_blocks();
            part_.clear_markings();

        }
    }
    return num_of_blocks != part_.num_of_blocks();
}

}
