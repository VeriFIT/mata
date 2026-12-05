#ifndef MATA_NFA_SIMULATION_FLATTEN_NFA_HH
#define MATA_NFA_SIMULATION_FLATTEN_NFA_HH

#include <cstddef>
#include <cstdint>
#include <iostream>
#include <vector>

#include "mata/nfa/nfa.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::nfa::simulation::detail {

namespace hash {
        static constexpr uint64_t ADDITIVE_CONST = 0x9e3779b97f4a7c15ull;
        static constexpr uint64_t MULTIPLICATIVE_CONST_ONE  = 0xbf58476d1ce4e5b9ull;
        static constexpr uint64_t MULTIPLICATIVE_CONST_TWO  = 0x94d049bb133111ebull;

        static constexpr unsigned SHIFT_ONE = 30u;
        static constexpr unsigned SHIFT_TWO = 27u;
        static constexpr unsigned SHIFT_THREE = 31u;
        static constexpr unsigned SHIFT_FOUR = 32u;

        static constexpr uint64_t DEFAULT_ACC_ONE = 0x243f6a8885a308d3ull;
        static constexpr uint64_t DEFAULT_ACC_TWO = 0x9e3779b97f4a7c15ull;

        static constexpr uint64_t DEFAULT_SEED_ONE = 0x1bd11bdaa9fc1a22ull;
        static constexpr uint64_t DEFAULT_SEED_TWO = 0x57fefc2d2d0a3f4bull;

        constexpr uint64_t splitmix64(uint64_t val) noexcept {
            val += ADDITIVE_CONST;
            val = (val ^ (val >> SHIFT_ONE)) * MULTIPLICATIVE_CONST_ONE;
            val = (val ^ (val >> SHIFT_TWO)) * MULTIPLICATIVE_CONST_TWO;
            return val ^ (val >> SHIFT_THREE);
        }

        constexpr uint64_t encode_transition(uint32_t source, uint32_t target, uint64_t seed) noexcept {
            return splitmix64((uint64_t(source) << SHIFT_FOUR) ^ uint64_t(target) ^ seed);
        }

        struct HashTuple { std::uint64_t hash1, hash2; };

        class NfaHasher {
            private:
                uint64_t acc1_ = DEFAULT_ACC_ONE;
                uint64_t acc2_ = DEFAULT_ACC_TWO;
                uint64_t seed1_ = DEFAULT_SEED_ONE;
                uint64_t seed2_ = DEFAULT_SEED_TWO;
                uint32_t num_of_transitions_ = 0;

            public:
                constexpr NfaHasher(uint64_t seed1 = DEFAULT_SEED_ONE, uint64_t seed2 = DEFAULT_SEED_TWO) noexcept :
                    seed1_(seed1), seed2_(seed2) {}
                
                constexpr void reset() noexcept {
                    acc1_ = DEFAULT_ACC_ONE;
                    acc2_ = DEFAULT_ACC_TWO;
                    num_of_transitions_ = 0;
                }

                inline void add_transition(uint32_t source, uint32_t target) noexcept {
                    ++num_of_transitions_;
                    const uint64_t code1 = encode_transition(source, target, seed1_);
                    const uint64_t code2 = encode_transition(source, target, seed2_);
                    acc1_ ^= code1;
                    acc2_ ^= code2;
                }

                constexpr HashTuple get_hashes(void) const noexcept {
                    return {
                        acc1_ ^ num_of_transitions_ * MULTIPLICATIVE_CONST_ONE,
                        acc2_ ^ num_of_transitions_ * MULTIPLICATIVE_CONST_TWO
                    };
                }
        };
    }

    class FlattenNfa{
        private:

            struct StateRange {
                const size_t *begin_;
                const size_t *end_;
                inline const size_t *begin() const noexcept { return begin_; }
                inline const size_t *end() const noexcept { return end_; }
                inline bool empty() const noexcept { return begin_ == end_; }
            };

            std::vector<std::vector<size_t>> targets_{};
            std::vector<std::vector<size_t>> offsets_{};
            std::vector<std::vector<size_t>> rev_targets_{};
            std::vector<std::vector<size_t>> rev_offsets_{};
            std::vector<std::vector<size_t>> out_symbols_{};
            std::vector<hash::NfaHasher> hashers_{};
            utils::SparseSet<size_t> valid_symbols_{};
            size_t num_of_states_{};
            size_t num_of_symbols_{};
            std::vector<Symbol> symbol_repr_{};

        public:
            
            FlattenNfa(void) = default;
            FlattenNfa(const Nfa& aut, size_t num_of_symbols);
            const utils::SparseSet<size_t>& get_valid_symbols(void) const { return valid_symbols_; }

            bool has_successor(size_t state, size_t symbol) const noexcept { return (offsets_[symbol][state + 1] - offsets_[symbol][state]); }

            size_t get_bucket_count(void) {
                size_t border = (num_of_symbols_ + 3) / 4;
                size_t buckets = 1;
                while(buckets < border) { buckets <<= 1; }
                return buckets;
            }

            inline uint32_t get_bucket_idx(uint64_t hash1, uint64_t hash2, size_t num_of_buckets) noexcept {
                return uint32_t(hash::splitmix64(hash1 + hash::ADDITIVE_CONST * hash2) % num_of_buckets);
            }

            size_t num_of_states() const { return num_of_states_; }

            inline StateRange successors(size_t state, size_t symbol = 0) const noexcept {
                const size_t first = offsets_[symbol][state];
                const size_t last = offsets_[symbol][state + 1];
                return StateRange{targets_[symbol].data() + first, targets_[symbol].data() + last};
            }

            inline StateRange predecessors(size_t state, size_t symbol = 0) const noexcept {
                const size_t first = rev_offsets_[symbol][state];
                const size_t last = rev_offsets_[symbol][state + 1];
                return StateRange{rev_targets_[symbol].data() + first, rev_targets_[symbol].data() + last};
            }

            const std::vector<size_t>& out_symbols(size_t state) const noexcept { return out_symbols_[state]; }

            void print_nfa(void) {
                std::cout << num_of_symbols_ << " ";
                std::cout << "AUTOMATON: " << std::endl;
                for(size_t state = 0; state < num_of_states_; ++state) {
                    std::cout << state << ": " << std::endl;
                    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
                        std::cout << "   " << symbol << " -> ";
                        for(auto target : successors(state, symbol)) {
                        std::cout << target << " ";
                        }
                        std::cout << std::endl;
                    }
                    std::cout << std::endl;
                }
                for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
                    std::cout << "HASHES FOR THE SYMBOL " << symbol << ": " 
                        << hashers_[symbol].get_hashes().hash1 << " " << hashers_[symbol].get_hashes().hash2 << std::endl;
                }
            }

            void print_rev_nfa(void) {
                std::cout << num_of_symbols_ << " ";
                std::cout << "AUTOMATON: " << std::endl;
                for(size_t state = 0; state < num_of_states_; ++state) {
                    std::cout << state << ": " << std::endl;
                    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
                        std::cout << "   " << symbol << " -> ";
                        for(auto target : predecessors(state, symbol)) {
                        std::cout << target << " ";
                        }
                        std::cout << std::endl;
                    }
                    std::cout << std::endl;
                }
            }

            bool are_interchangeable(size_t symbol1, size_t symbol2);

            size_t symbol_repr(Symbol symbol) const noexcept { return symbol_repr_[symbol]; }
    };

}

#endif