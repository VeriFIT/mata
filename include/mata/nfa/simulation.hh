#ifndef MATA_NFA_SIMULATION_HH
#define MATA_NFA_SIMULATION_HH

#include <cstddef>
#include <utility>
#include <vector>
#include <cassert>
#include <stdexcept>

#include "mata/utils/partition.hh"
#include "mata/nfa/simulation/merged-transitions.hh"
#include "mata/utils/generational-sparse-set.hh"
#include "mata/utils/partition-relation-pair.hh"
#include "mata/utils/sparse-relation.hh"
#include "mata/nfa/simulation/flatten-nfa.hh"
#include "mata/nfa/simulation/smart-counters.hh"
#include "mata/nfa/nfa.hh"


namespace mata::nfa::simulation {

/**
 * @brief Computes forward direct simulation over an NFA.
 *
 * The algorithm iteratively refines a partition-relation pair
 * by splitting blocks and removing invalid relation pairs.
 *
 * To avoid redundant computations, it maintains historical
 * partition tree nodes, merged predecessor sets, and counters
 * associated with block representatives.
 *
 * A relation pair (B, D) means that states of block D
 * are candidates for simulating states of block B.
 *
 * The object can be reused for multiple computations over
 * the same automaton and initial partition-relation pair.
 */
class Simulation {

    using MergedTransitions = detail::MergedTransitions;
    using SparseRelation = mata::utils::SparseRelation;
    using SmartCounters = detail::SmartCounters;
    using FlattenNfa = detail::FlattenNfa;

    using Partition = utils::Partition;
    using PartitionRelationPair = utils::PartitionRelationPair;

    using State = utils::State;
    
    private:
        // Input automaton and its preprocessed representation.

        /// Original input automaton.
        Nfa init_nfa_;

        /// Preprocessed automaton providing efficient transition access.
        FlattenNfa nfa_{};

        /// Merged predecessor sets indexed by symbol.
        std::vector<MergedTransitions> mt_{};

        // Current and initial partition-relation pairs.

        /// Current partition of states into blocks.
        Partition part_{};

        /// Current candidate simulation relation over blocks.
        SparseRelation sparse_rel_{};

        /// Initial partition restored before each computation.
        Partition init_part_{};

        /// Initial relation restored before each computation.
        SparseRelation init_sparse_rel_{};

        /**
        * Counters tracking distinct successor blocks of block
        * representatives with respect to the candidate relation.
        * Their updates after relation removals are deferred.
        */
        SmartCounters smart_counters_{};

        /// Representative state of each current block.
        std::vector<State> repr_{};

        /**
        * Removed relation pairs to be processed in the current iteration.
        * Both the outer indices and the stored indices refer to
        * partition tree nodes rather than current blocks.
        */
        std::vector<std::vector<size_t>> not_rel_1{};

        /// Removed relation pairs collected for the next iteration.
        std::vector<std::vector<size_t>> not_rel_2{};

        /// Incoming symbols of each partition tree node.
        std::vector<std::vector<size_t>> in{};

        /**
        * Representative predecessors of current blocks.
        * Indexed by symbol and block index.
        * Each list contains distinct representative states.
        */
        std::vector<std::vector<std::vector<size_t>>> pred_repr{};

        /// Temporary buffer used when updating predecessor lists.
        std::vector<size_t> pred_tmp{};

        /// Refiner nodes processed in the current iteration.
        GenerationalSparseSet<size_t> refiner_1{};

        /// Refiner nodes collected for the next iteration.
        GenerationalSparseSet<size_t> refiner_2{};

        /// Temporary counters used during second-type splitting.
        std::vector<size_t> split_counts_{};

        /// Auxiliary sets of touched block indices.
        GenerationalSparseSet<size_t> touched_1{};
        GenerationalSparseSet<size_t> touched_2{};

        /// Auxiliary set used for marking and duplicate elimination.
        GenerationalSparseSet<size_t> noticed{};

        /// Symbol index domain size, including unused symbol indices.
        size_t num_of_symbols_ = 0;

        /// Number of states of the input automaton.
        size_t num_of_states_ = 0;

        void reset_working_state(void);
        void split_by_final_states(void);
        void sim_init(void);
        void split_update_data(size_t idx_c, size_t idx_d);
        bool split_first(void);
        size_t split_first_correction(size_t former_num_of_blocks);
        bool split_second(void);
        void refine(void);
        void split_blocks(void);
        bool at_least_one_split(size_t idx_b, size_t symbol);
        void sim_update_data(void);
        
        void refine_notice(size_t idx_a, size_t symbol);
        void refine_remove(size_t idx_a, size_t symbol);

        /**
        * Returns the size of the symbol index domain.
        * Epsilon transitions are not supported.
        */
        size_t get_num_of_symbols(void) const {
            const Symbol max_symbol = init_nfa_.delta.get_max_symbol();

            if(max_symbol == EPSILON) {
                throw std::invalid_argument(
                    "Simulation requires an epsilon-free automaton.");
            }

            return static_cast<size_t>(max_symbol) + 1;
        }
        
        void split_update_data_prepare(size_t idx_c, size_t idx_d);

        void run_simulation(void);

    public:
    
        /**
        * Constructs a simulation object with the universal initial
        * relation over the states of the given automaton.
        */
        Simulation(const Nfa& nfa) : init_nfa_(nfa) {
            num_of_symbols_ = get_num_of_symbols();
            init_part_ = Partition(init_nfa_.num_of_states());

            init_sparse_rel_ = SparseRelation(init_part_.num_of_blocks());

            if(init_part_.num_of_blocks() != 0) {
                init_sparse_rel_.set(0, 0);
            }

            nfa_ = FlattenNfa(init_nfa_, num_of_symbols_);
        }
            
        /**
        * @brief Computes the simulation relation over the input automaton.
        *
        * @return The resulting partition-relation pair representing
        *         the computed simulation relation.
        */
        PartitionRelationPair compute_simulation(void);

        /**
        * @brief Reduces the input automaton using simulation.
        *
        * Merges simulation-equivalent states and removes transitions
        * dominated by other transitions with the same symbol.
        *
        * @return The simulation-reduced automaton.
        */
        Nfa compute_reduced_nfa(void);
        
}; // Simulation

}

#endif // MATA_NFA_SIMULATION_HH
