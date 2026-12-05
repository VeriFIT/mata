/** @file partitionrelation_pair.hh
 *  @brief Definition of a partition-relation pair.
 *
 *  This file contains definition of partition-relation pair and operations
 *  which allow us to manipulate with it.
 *
 *  Description:
 *
 *  A partition-relation pair is a tuple (P, Rel). It is an efficient
 *  representation of a preorder/quasiorder R, which is a reflexive and
 *  transitive binary relation.
 *  In this context, we consider a carrier set S which contains all
 *  natural numbers from 0 to |S|-1. These numbers are called states.
 *  P is a partition of S which corresponds to an equivalence relation
 *  induced by the preorder R.
 *  Rel is a partial order over P.
 *  Thus, (P, Rel) corresponds to a preorder relation R over states S.
 *  
 *  The partition P is represented by the Partition class,
 *  while the relation Rel is represented by the SparseRelation class.
 *
 *  Two states are related iff their corresponding blocks are related.
 *
 *  During partition refinement, the represented relation need not
 *  necessarily be a preorder.
 *
 *  @author Tomáš Kocourek
 */

#ifndef _PARTITION_RELATION_PAIR_HH_
#define _PARTITION_RELATION_PAIR_HH_

#include <iostream>
#include <vector>
#include <cassert>
#include <utility>

#include "mata/utils/partition.hh"
#include "mata/utils/sparse-relation.hh"

namespace mata::utils {

/************************************************************************
*
*
*
*                         PARTITION-RELATION PAIR
*
*
*
*************************************************************************/

using Relation = SparseRelation;

class PartitionRelationPair {
    public:
    
        Partition partition{};
        Relation relation{0};
    
    private:
            
        /**
        * Constructs a relation from a sequence of block-index pairs.
        * Blocks not occurring in the sequence are still represented
        * in the resulting relation.
        */
        Relation pairs_to_relation(size_t num_of_blocks, const std::vector<size_t>& pairs) {

            assert(pairs.size() % 2 == 0 &&
                "The pairs vector must contain an even number of indices.");

            Relation rel(num_of_blocks);

            for(size_t idx = 0; idx < pairs.size(); idx += 2) {
                assert(pairs[idx] < num_of_blocks);
                assert(pairs[idx + 1] < num_of_blocks);

                rel.set(pairs[idx], pairs[idx + 1]);
            }

            return rel;
        }
        
    public:
            
        PartitionRelationPair(size_t num_of_states)
            : partition(num_of_states), relation(partition.num_of_blocks()) {

            if(num_of_states != 0) {
                relation.set(0, 0);
            }
        }

        PartitionRelationPair(Partition part, Relation rel)
            : partition(std::move(part)), relation(std::move(rel)) {

            assert(partition.num_of_blocks() == relation.size());
        }

        PartitionRelationPair(
            size_t num_of_states, const StateBlocks& part, const std::vector<size_t>& pairs)
            : partition(num_of_states, part), relation(pairs_to_relation(partition.num_of_blocks(), pairs)) {}

            
        PartitionRelationPair(const PartitionRelationPair&) = default;
        PartitionRelationPair& operator=(const PartitionRelationPair&) = default;

        size_t num_of_states(void) const {
            return partition.num_of_states();}
        
        size_t num_of_blocks(void) const {
            return partition.num_of_blocks();}
            
        bool related_states(State fst, State snd) const {
            assert(fst < partition.num_of_states());
            assert(snd < partition.num_of_states());    
            size_t fst_block_idx = partition.get_block_idx_of_state(fst);
            size_t snd_block_idx = partition.get_block_idx_of_state(snd);
            return relation.get(fst_block_idx, snd_block_idx);
        }
        
        bool related_blocks(size_t fst, size_t snd) const {
            assert(fst < partition.num_of_blocks());
            assert(snd < partition.num_of_blocks());    
            return relation.get(fst, snd);
        }

        void relate_blocks(size_t fst, size_t snd) {
            assert(fst < partition.num_of_blocks());
            assert(snd < partition.num_of_blocks());    
            relation.set(fst, snd);
        }
        
        void unrelate_blocks(size_t fst, size_t snd) {
            assert(fst < partition.num_of_blocks());
            assert(snd < partition.num_of_blocks());    
            relation.erase(fst, snd);
        }
        
        std::vector<State> partition_block(State state) const {
            assert(state < partition.num_of_states());
            return partition.states_in_same_block(state);
        }
        
        /**
        * Compares two partition-relation pairs independently of
        * the numbering of their blocks and the history of splitting.
        */
        bool operator==(const PartitionRelationPair& other) const {
            if(partition != other.partition) { return false; }
            if(relation.size() != other.relation.size()) { return false; }

            const size_t num_of_blocks = relation.size();
            
            // Map each block to the corresponding block in the other partition.
            std::vector<size_t> block_map(num_of_blocks);

            for(size_t block = 0; block < num_of_blocks; ++block) {
                State repr = partition.get_block(block).first().state();

                block_map[block] = other.partition.get_block_idx_of_state(repr);
            }

            std::vector<size_t> marked(num_of_blocks, num_of_blocks);

            for(size_t row = 0; row < num_of_blocks; ++row) {
                const size_t other_row = block_map[row];
                size_t other_count = 0;
                for(size_t other_col : other.relation.row(other_row)) {
                    marked[other_col] = row;
                    ++other_count;
                }

                size_t count = 0;
                for(size_t col : relation.row(row)) {
                    if(marked[block_map[col]] != row) { return false; }
                    ++count;
                }

                if(count != other_count) { return false; }
            }
            return true;
        }
        
        friend std::ostream& operator<<(
            std::ostream& os, const PartitionRelationPair& prp) {
        
            os << "PARTITION:" << std::endl << prp.partition << std::endl;
            os << "RELATION:" << std::endl;

            for(size_t row = 0; row < prp.relation.size(); ++row) {
                for(size_t col = 0; col < prp.relation.size(); ++col) {
                    os << prp.relation.get(row, col);
                }

                os << std::endl;
            }
            return os;
        }
        
}; // PartitionRelationPair



}

#endif
