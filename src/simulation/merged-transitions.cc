#include <cstddef>
#include <cstdint>
#include <iostream>
#include <vector>
#include <queue>
#include <utility>

#include "mata/utils/sparse-set.hh"

#include "mata/nfa/simulation/merged-transitions.hh"

/***************************************
*                                      *
*          MERGED TRANSITIONS          *
*                                      *
***************************************/

namespace mata::nfa::simulation::detail {

/**
* Builds predecessor ranges for each tree in the partition forest.
* Along a left-child path, ancestor ranges extend the range of
* the leftmost leaf by appending only previously unseen predecessors.
* Right subtrees are processed separately.
*/
MergedTransitions::MergedTransitions(FlattenNfa& aut, utils::Partition& part, size_t symbol) {
    symbol_ = symbol;
    num_of_states_ = aut.num_of_states();
    blocks_.reserve(num_of_states_);
    nodes_.reserve(2 * num_of_states_ + 1);
    blocks_.resize(part.num_of_blocks());
    nodes_.resize(part.num_of_nodes());
    utils::SparseSet<size_t> targets{};
    utils::SparseSet<size_t> new_targets{};
    targets.reserve(num_of_states_);
    new_targets.reserve(num_of_states_);
    size_t max_ancestor_idx = 0;
    while(max_ancestor_idx < part.num_of_nodes() && !part.get_node(max_ancestor_idx).parent()) {
        std::queue<size_t> ancestors_worklist{};
        ancestors_worklist.push(max_ancestor_idx);
        while(!ancestors_worklist.empty()) {
            size_t current_ancestor = ancestors_worklist.front();
            ancestors_worklist.pop();
            size_t current_node_idx = current_ancestor;
            while(part.get_node(current_node_idx).left_child()) {
                current_node_idx = *part.get_node(current_node_idx).left_child();
            }
            new_targets.clear();
            targets.clear();
            size_t first_idx = data_.size();
            while(true){
                for(auto& block_item : part.get_node(current_node_idx)) {
                    for(size_t state : aut.predecessors(block_item.state(), symbol_)) {
                        if(!targets[state]) { 
                            targets.insert(state);
                            new_targets.insert(state);
                        }
                    }
                }
                for(size_t state : new_targets) {
                    data_.push_back(state);
                }
                new_targets.clear();
                nodes_[current_node_idx] = Block{first_idx, data_.size()};
                if(!part.get_node(current_node_idx).left_child()) {
                    blocks_[part.get_node(current_node_idx).first().block().idx()] = Block{first_idx, data_.size()};
                } else {
                    ancestors_worklist.push(*part.get_node(current_node_idx).right_child());
                }
                if(current_node_idx == current_ancestor) { break; }
                current_node_idx = *part.get_node(current_node_idx).parent();
            }
        }
        ++max_ancestor_idx;
    }
}

/**
 * Redistributes the predecessor set of a split block.
 * Predecessors of the retained block stay in a prefix of its old range.
 * Predecessors of the new block are appended to the shared storage.
 * A state reaching both child blocks belongs to both ranges.
 *
 * Swaps inside the old range preserve the predecessor sets of all
 * existing historical nodes that share this storage.
 */
void MergedTransitions::split_block(FlattenNfa& aut, utils::Partition& part, size_t old_block_idx) {
    size_t old_first = blocks_[old_block_idx].first_;
    size_t old_last = blocks_[old_block_idx].last_;
    size_t new_block_idx = blocks_.size();
    blocks_.emplace_back(Block{data_.size(), data_.size()});
    size_t source = old_first;
    while(source < old_last) {
        bool old_found = false;
        bool new_found = false;
        for(size_t target : aut.successors(data_[source], symbol_)) {
            size_t target_block_idx = part.get_block_idx_of_state(target);
            if(target_block_idx == old_block_idx) {
                old_found = true;
            } else if(target_block_idx == new_block_idx) {
                new_found = true;
            }
        }
        if(new_found) {
            blocks_[new_block_idx].last_++;
            data_.push_back(data_[source]);
        }
        if(!old_found) {
            old_last--;
            blocks_[old_block_idx].last_--;
            std::swap(data_[old_last], data_[source]);
        } else {
            source++;
        }
    }
    if(part.get_node(part.num_of_nodes() - 1).first().block().idx() ==
        old_block_idx) {
        nodes_.push_back(blocks_[new_block_idx]);
        nodes_.push_back(blocks_[old_block_idx]);
    } else {
        nodes_.push_back(blocks_[old_block_idx]);
        nodes_.push_back(blocks_[new_block_idx]);
    }
}

}