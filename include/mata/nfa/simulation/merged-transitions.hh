#ifndef MATA_NFA_SIMULATION_MERGED_TRANSITIONS_HH
#define MATA_NFA_SIMULATION_MERGED_TRANSITIONS_HH

#include <cstddef>
#include <cstdint>
#include <iostream>
#include <vector>

#include "mata/nfa/simulation/flatten-nfa.hh"
#include "mata/utils/partition.hh"

namespace mata::nfa::simulation::detail {

    /**
    * Stores merged predecessor sets for a single symbol.
    *
    * Each current block and each historical partition tree node
    * is associated with a range of distinct predecessor states.
    * Ranges may overlap in the shared data pool; in particular,
    * a node and its leftmost descendant can share a prefix.
    *
    * Splitting a block updates its range and introduces ranges
    * for the new block and the two new tree nodes. The sets of
    * predecessors of existing historical nodes are preserved.
    * The order of states within a range is unspecified.
    */
    class MergedTransitions {
        private:

            struct Block {
                size_t first_{};
                size_t last_{};
            };

            struct StateRange {
                const size_t *begin_;
                const size_t *end_;
                inline const size_t *begin() const noexcept { return begin_; }
                inline const size_t *end() const noexcept { return end_; }
                inline bool empty() const noexcept { return begin_ == end_; }
            };

            size_t symbol_{0};
            /// Predecessor ranges indexed by current block indices.
            std::vector<Block> blocks_{};

            /// Predecessor ranges indexed by partition tree node indices.
            std::vector<Block> nodes_{};

            /// Shared storage of predecessor states.
            std::vector<size_t> data_{};
            size_t num_of_states_{};

        public:

            MergedTransitions(void) = default;

            MergedTransitions(FlattenNfa& aut, utils::Partition& part, size_t symbol);

            void split_block(FlattenNfa& aut, utils::Partition& part, size_t old_block_idx);

            StateRange get_block(size_t idx) const noexcept {
                const auto& block = blocks_[idx];
                return { data_.data() + block.first_, data_.data() + block.last_};
            }

            StateRange get_node(size_t idx) const noexcept {
                const auto& node = nodes_[idx];
                return { data_.data() + node.first_, data_.data() + node.last_};
            }

            void print_mt(void) {
                std::cout << "SYMBOL: " << symbol_ << std::endl;
                std::cout << "DATA:" << std::endl;
                for(size_t i = 0; i < data_.size(); ++i) {
                    std::cout << data_[i] << " ";
                }
                std::cout << std::endl;
                for(size_t i = 0; i < blocks_.size(); ++i) {
                    std::cout << "BLOCK " << i << ": ";
                    for(size_t idx = blocks_[i].first_; idx < blocks_[i].last_; ++idx) {
                        std::cout << data_[idx] << " ";
                    }
                    std::cout << "(" << blocks_[i].first_ << " " << blocks_[i].last_ << ")" << std::endl;
                }
                for(size_t i = 0; i < nodes_.size(); ++i) {
                    std::cout << "NODE " << i << ": ";
                    for(size_t idx = nodes_[i].first_; idx < nodes_[i].last_; ++idx) {
                        std::cout << data_[idx] << " ";
                    }
                    std::cout << "(" << nodes_[i].first_ << " " << nodes_[i].last_ << ")" << std::endl;
                }
            }
    };

}

#endif