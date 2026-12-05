#include <utility>

#include "mata/nfa/simulation.hh"

namespace mata::nfa::simulation {

/**
 * Collects candidate simulator blocks whose representatives
 * have no remaining successor in a block related to A.
 *
 * Only predecessors of nodes recently removed from the
 * relation with A need to be inspected.
 *
 * @param idx_a index of the refiner node A
 * @param symbol processed symbol
 */
void Simulation::refine_notice(size_t idx_a, size_t symbol) {
    const auto& block = part_.get_node(idx_a).first().block();
    size_t block_idx = block.idx();
    for(const size_t& idx_b : not_rel_1[idx_a]) {
        for(const State& e : mt_[symbol].get_node(idx_b)) {
                const size_t block_idx_e = part_.get_block_idx_of_state(e);

                if(!smart_counters_.get(symbol, block_idx, block_idx_e)) {
                    noticed.insert(block_idx_e);
                }
        }
    }
}

/**
 * Removes invalid relation pairs between predecessor blocks
 * of node A and blocks collected by refine_notice().
 *
 * Removed relation pairs are recorded using partition tree
 * node indices for processing in the next iteration.
 *
 * @param idx_a index of the refiner node A
 * @param symbol processed symbol
 */
void Simulation::refine_remove(size_t idx_a, size_t symbol) {
    touched_1.clear();

    // Collect distinct predecessor blocks of node A.
    for(const State& c : mt_[symbol].get_node(idx_a)) {
        size_t bl_idx_c = part_.get_block_idx_of_state(c);
        touched_1.insert(bl_idx_c);   
    }

    for(size_t bl_idx_c : touched_1) {
        auto row_range = sparse_rel_.row(bl_idx_c);
        for(auto it = row_range.begin(); it != row_range.end(); ) {
            if(!noticed[*it]) { 
                ++it;
                continue; 
            }
            size_t n_idx_c = part_.get_node_idx_of_block_idx(bl_idx_c);
            size_t n_idx_d = part_.get_node_idx_of_block_idx(*it);
            it = row_range.erase(it);
            not_rel_2[n_idx_c].emplace_back(n_idx_d);
            refiner_2.insert(n_idx_c);
        }
    }
    touched_1.clear();
}

/**
 * Refines the current candidate simulation relation with
 * respect to all current refiners and their incoming symbols.
 *
 * Newly removed relation pairs are collected separately
 * and processed in the next iteration.
 */
void Simulation::refine(void) {
    for(const size_t& idx_a : refiner_1) {
        for(const size_t& symbol : in[idx_a]) {
            refine_notice(idx_a, symbol);           
            refine_remove(idx_a, symbol);
            noticed.clear();    
        } 
        not_rel_1[idx_a].clear();
    }
    refiner_1.clear();

    // Promote the newly collected refiners and relation
    // removals to be processed in the next iteration.
    std::swap(not_rel_1, not_rel_2);
    std::swap(refiner_1, refiner_2);
}

/**
 * Updates counters to account for relation pairs recorded
 * in not_rel_1.
 *
 * Counter updates are deferred until the beginning of
 * the next refinement iteration. Only representatives
 * with a transition into the removed target block
 * need to be considered.
 *
 * The recorded relation removals are retained for the
 * subsequent splitting and refinement phases.
 */
void Simulation::sim_update_data(void) {
    for(const size_t& idx_b : refiner_1) {
        const auto& block_b = part_.get_node(idx_b).first().block();
        size_t block_b_idx = block_b.idx();
        for(const auto& symbol : in[idx_b]) {        
            for(const size_t& idx_e : not_rel_1[idx_b]) {
                size_t idx_block_e = part_.get_node(idx_e).first().block().idx();
                for(size_t state : pred_repr[symbol][idx_block_e]) {
                    smart_counters_.dec(symbol, block_b_idx,part_.get_block_idx_of_state(state));
                }
            }
        }
    }      
}

}