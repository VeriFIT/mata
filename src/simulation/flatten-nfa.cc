#include "mata/nfa/simulation/flatten-nfa.hh"

#include <cassert>
#include <utility>
#include <vector>

namespace mata::nfa::simulation::detail {

/***************************************
*                                      *
*             FLATTEN NFA              *
*                                      *
***************************************/

FlattenNfa::FlattenNfa(const Nfa& aut, size_t num_of_symbols) : num_of_symbols_(num_of_symbols) {
    num_of_states_ = aut.num_of_states();
    targets_.resize(num_of_symbols_);
    offsets_.resize(num_of_symbols_);
    rev_targets_.resize(num_of_symbols_);
    rev_offsets_.resize(num_of_symbols_);
    hashers_.resize(num_of_symbols_);
    out_symbols_.resize(num_of_states_);
    valid_symbols_.reserve(num_of_symbols_);
    symbol_repr_.resize(num_of_symbols_);
    std::vector<size_t> rev_counts(num_of_states_+1, 0);
    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
        offsets_[symbol].reserve(num_of_states_ + 1);
        rev_offsets_[symbol].resize(num_of_states_ + 1, 0);
        symbol_repr_[symbol] = symbol;
    }
    std::vector<size_t> sym_idx(num_of_symbols_, 0);
    for(size_t state = 0; state < num_of_states_; ++state) {
        for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
            offsets_[symbol].push_back(sym_idx[symbol]);
        }
        for(const SymbolPost& post : aut.delta[state]) {
            out_symbols_[state].push_back(post.symbol);
            for(size_t target : post.targets) {
                targets_[post.symbol].push_back(target);
                hashers_[post.symbol].add_transition(uint32_t(state), uint32_t(target));
                ++rev_offsets_[post.symbol][target];
                ++sym_idx[post.symbol];
            }
        }
    }
    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
        offsets_[symbol].push_back(sym_idx[symbol]);
        if(targets_[symbol].size()) { valid_symbols_.insert(symbol); }
    }
    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
        size_t cumsum = 0;
        std::swap(rev_counts, rev_offsets_[symbol]);
        for(size_t source = 0; source < num_of_states_; ++source) {
            cumsum += rev_counts[source];
            rev_offsets_[symbol][source + 1] = cumsum;
        }
        rev_targets_[symbol].resize(cumsum);
        for(size_t source = 0; source < num_of_states_; ++source) {
            for(size_t target : successors(source, symbol)) {
                rev_targets_[symbol][rev_offsets_[symbol][target + 1] - rev_counts[target]] = source;
                --rev_counts[target];
            }
        }
    }
    if(num_of_symbols_ == 1) { return; }
    size_t num_of_buckets = get_bucket_count();
    std::vector<std::vector<size_t>> buckets(num_of_buckets);
    for(size_t symbol = 0; symbol < num_of_symbols_; ++symbol) {
        hash::HashTuple hash_tuple = hashers_[symbol].get_hashes();
        buckets[get_bucket_idx(hash_tuple.hash1, hash_tuple.hash2, num_of_buckets)].push_back(symbol);
    }
    utils::SparseSet<size_t> bucket_collision{};
    for(size_t bucket_idx = 0; bucket_idx < num_of_buckets; ++bucket_idx) {
        size_t bucket_size = buckets[bucket_idx].size();
        if(bucket_size > 1) {
            bucket_collision.clear();
            for(size_t i = 0; i < bucket_size; ++i) {
                for(size_t j = i + 1; j < bucket_size; ++j) {
                    if(bucket_collision[j]) { continue; }
                    size_t symbol1 = buckets[bucket_idx][i];
                    size_t symbol2 = buckets[bucket_idx][j];
                    hash::HashTuple hash_tuple1 = hashers_[symbol1].get_hashes();
                    hash::HashTuple hash_tuple2 = hashers_[symbol2].get_hashes();
                    if(hash_tuple1.hash1 != hash_tuple2.hash1 || hash_tuple1.hash2 != hash_tuple2.hash2) { continue; }
                    if(are_interchangeable(symbol1, symbol2)) {
                        bucket_collision.insert(j);
                        valid_symbols_.erase(symbol2);
                        symbol_repr_[symbol2] = symbol1;
                    }
                }
            }
        }
    }
}

bool FlattenNfa::are_interchangeable(size_t symbol1, size_t symbol2) {
    assert(symbol1 < num_of_symbols_ && symbol2 < num_of_symbols_ && "Nonexisting symbols occured.");
    if(symbol1 == symbol2) { return true; }
    if(targets_[symbol1].size() != targets_[symbol2].size()) { return false; }
    for(size_t source = 0; source < num_of_states_; ++source) {
        if(offsets_[symbol1][source] != offsets_[symbol2][source] ) { return false; }
    }
    size_t num_of_targets = targets_[symbol1].size();
    for(size_t target = 0; target < num_of_targets; ++target) {
        if(targets_[symbol1][target] != targets_[symbol2][target]) {
            return false;
        }
    }
    return true;
}

}