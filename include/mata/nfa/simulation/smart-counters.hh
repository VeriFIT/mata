#ifndef MATA_NFA_SIMULATION_SMART_COUNTERS_HH
#define MATA_NFA_SIMULATION_SMART_COUNTERS_HH

#include <cassert>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <vector>

namespace mata::nfa::simulation::detail {

    /**
     * Maps sparse non-negative integer keys to consecutive indices.
     * Assigned indices remain unchanged; unmapped keys use the sentinel -1.
     */
    class CompactIndexMap{
    
        private:

            static constexpr int32_t empty_ = -1;

            std::vector<int32_t> map_{};
            int32_t num_of_keys_{0};

        public:

            CompactIndexMap() = default;
            /// Extends the key domain by the given number of elements.
            void extend(size_t num_of_elements) {
                assert(num_of_elements <= map_.max_size() - map_.size());
                map_.resize(map_.size() + num_of_elements, empty_);
            }

            /// Registers a key unless it already has a compact index.
            void add_element(size_t element) {
                if(element >= map_.size()) { map_.resize(element + 1, empty_); };
                if(map_[element] != empty_) { return; }
                assert(num_of_keys_ != std::numeric_limits<int32_t>::max());
                map_[element] = num_of_keys_++;            
            }

            /// Returns the sentinel for unmapped or out-of-domain keys.
            [[nodiscard]] inline int32_t get_safe(size_t idx) const noexcept {
                if(idx >= map_.size()) { return empty_; }
                return map_[idx];
            }

            /// Returns the compact index or sentinel; the key must be in the domain.
            [[nodiscard]] inline int32_t get(size_t idx) const noexcept { 
                assert(idx < map_.size());
                return map_[idx]; 
            }

            bool has_key(size_t idx) const noexcept {
                if(idx >= map_.size()) { return false; }
                return map_[idx] != empty_;
            }

            inline int32_t get_num_of_keys(void) const noexcept { return num_of_keys_; }
            inline int32_t empty(void) const noexcept { return empty_; }
            inline size_t size(void) const noexcept { return map_.size(); }
    };


    /**
     * Dynamically extensible table using chunk-level copy-on-write.
     * Rows store indices into a shared pool of fixed-size chunks.
     * Copying a row shares its chunks; writes separate only the affected chunk.
     * Newly introduced keys are initialized to zero.
     */
    class CompactTable{

        private:

            /// Number of cells in a shared chunk.
            static constexpr int32_t row_size = 32;

            // Reserve one chunk per row even if no keys are active yet.
            // Division and remainder avoid overflow in ceiling division.
            static size_t chunks_for_keys(size_t keys) noexcept {
                return keys == 0 ? 1 : keys / row_size + (keys % row_size != 0);
            }

            typedef struct SharedVec{
                std::vector<size_t> data_{};
                /// Number of references from row entries, not distinct rows.
                size_t participants_{0};

                SharedVec(size_t participants = 1) : participants_(participants) {
                    data_.resize(row_size, 0);
                }

            }SharedVector;

            
            /// Chunk indices of individual rows.
            std::vector<std::vector<size_t>> rows_{};
            /// Pool of shared chunks.
            std::vector<SharedVector> data_pool_{};
            /// Number of currently accessible keys in each row.
            size_t used_keys_{0};

        public:

            CompactTable() : CompactTable(1, 0) {}

            CompactTable(size_t num_of_rows, size_t num_of_keys) {
                rows_.resize(num_of_rows);

                const size_t num_of_vectors = chunks_for_keys(num_of_keys);
                if(num_of_rows != 0) {
                    data_pool_.emplace_back(num_of_rows * num_of_vectors);
                }

                for(size_t row = 0; row < num_of_rows; ++row) { 
                    rows_[row].resize(num_of_vectors, 0);
                }

                used_keys_ = num_of_keys;
            }

            size_t get(size_t row_idx, size_t key) const noexcept {
                assert(row_idx < rows_.size());
                assert(key < used_keys_);
                return data_pool_[rows_[row_idx][key / row_size]].data_[key % row_size];
            }

            size_t num_of_used_keys(void) const noexcept { return used_keys_; }
            size_t num_of_rows(void) const noexcept { return rows_.size(); }
            size_t num_of_vecs(void) const noexcept { return data_pool_.size(); }
            /// Fraction of allocated logical chunk cells saved by sharing.
            double ratio_of_saved_cells(void) const noexcept {
                size_t saved = 0;
                size_t all = 0;
                size_t num_of_pools = data_pool_.size();
                for(size_t i = 0; i < num_of_pools; ++i) {
                    saved += (data_pool_[i].participants_ - 1) * row_size;
                    all += data_pool_[i].participants_ * row_size;
                }
                return all == 0 ? 0.0 : double(saved) / double(all);
            }


        private:

            /// Returns an exclusively owned chunk, copying it only if shared.
            size_t separate_vec(size_t vec_idx) {
                assert(vec_idx < data_pool_.size());
                if(data_pool_[vec_idx].participants_ == 1) { return vec_idx; }
                data_pool_.push_back(data_pool_[vec_idx]);
                --data_pool_[vec_idx].participants_;
                data_pool_[data_pool_.size() - 1].participants_ = 1;
                return data_pool_.size() - 1;
            }

        public:

            void set(size_t row_idx, size_t key, size_t value) {
                assert(row_idx < rows_.size());
                if(value == get(row_idx, key)) { return; }
                size_t vec_idx = rows_[row_idx][key / row_size];
                size_t new_vec_idx = separate_vec(vec_idx);
                if(vec_idx != new_vec_idx) {
                    rows_[row_idx][key / row_size] = new_vec_idx;
                }
                data_pool_[new_vec_idx].data_[key % row_size] = value;
            }

            void inc(size_t row_idx, size_t key) {
                assert(row_idx < rows_.size());
                assert(key < used_keys_);
                size_t vec_idx = rows_[row_idx][key / row_size];
                size_t new_vec_idx = separate_vec(vec_idx);
                if(vec_idx != new_vec_idx) {
                    rows_[row_idx][key / row_size] = new_vec_idx;
                }
                ++data_pool_[new_vec_idx].data_[key % row_size];
            }

            void dec(size_t row_idx, size_t key) {
                assert(row_idx < rows_.size());
                assert(key < used_keys_);
                assert(get(row_idx, key) > 0 && "Counter underflow");
                size_t vec_idx = rows_[row_idx][key / row_size];
                size_t new_vec_idx = separate_vec(vec_idx);
                if(vec_idx != new_vec_idx) {
                    rows_[row_idx][key / row_size] = new_vec_idx;
                }
                --data_pool_[new_vec_idx].data_[key % row_size];
            }

            /// Appends a row sharing the chunks of the source row.
            void copy_row(size_t row_idx) {
                assert(row_idx < rows_.size());
                rows_.push_back(rows_[row_idx]);
                size_t num_of_vecs = rows_.back().size();
                for(size_t i = 0; i < num_of_vecs; ++i) {
                    ++data_pool_[rows_.back()[i]].participants_;
                }
            }

            /// Appends zero-initialized keys to all rows.
            void introduce_keys(size_t num_of_keys = 1) {
                assert(used_keys_ <= std::numeric_limits<size_t>::max() - num_of_keys);
                if(num_of_keys < 1) { return; }
                const size_t old_vecs = chunks_for_keys(used_keys_);
                used_keys_ += num_of_keys;
                const size_t new_vecs = chunks_for_keys(used_keys_);
                size_t num_of_added_vecs = new_vecs - old_vecs;
                if(num_of_added_vecs && !rows_.empty()) {
                    size_t num_of_rows = rows_.size();
                    size_t new_vec_idx = data_pool_.size();
                    data_pool_.emplace_back(num_of_added_vecs * num_of_rows);                
                    for(size_t row = 0; row < num_of_rows; ++row) {
                        rows_[row].resize(rows_[row].size() + num_of_added_vecs, new_vec_idx);
                    }
                }
            }
    };


    /**
     * Stores simulation counters with compact columns for (block, symbol) pairs.
     *
     * A counter get(a, B, D) counts distinct successor blocks of the
     * representative of D under symbol a that are related to B, when
     * the simulation data structures are synchronized.
     *
     * Only registered (D, a) pairs occupy table columns. Registration
     * via map_insert() is followed by introduce_keys() before access.
     * Unregistered pairs read as zero and updates to them are ignored.
     * Rows are indexed by blocks and may share chunks after copying.
     */
    class SmartCounters {
        private:
            CompactTable data_{};
            CompactIndexMap map_{};

            /// Number of registered keys, including pending keys.
            size_t num_of_keys_{0};
            /// Number of keys already introduced into the table.
            size_t num_of_active_keys_{0};
            size_t num_of_symbols_{0};

        public: 
            
            SmartCounters() = default;
            SmartCounters(size_t num_of_symbols) : num_of_symbols_(num_of_symbols) {};

            inline size_t get_num_of_keys(void) const noexcept { return num_of_keys_; }
            inline size_t get_num_of_active_keys(void) const noexcept { return num_of_active_keys_; }
            inline size_t get_num_of_rows(void) const noexcept { return data_.num_of_rows(); }

            /// Extends the map to accommodate the given number of blocks.
            inline void resize_map(size_t num_of_blocks) {
                map_.extend(num_of_blocks * num_of_symbols_ - map_.size());
            }

            /// Registers a block-symbol pair for subsequent activation.
            inline void map_insert(size_t num_of_block, size_t symbol) {
                assert(symbol < num_of_symbols_);
                size_t key = num_of_block * num_of_symbols_ + symbol;
                if(map_.has_key(key)) { return; }
                map_.add_element(key);
                ++num_of_keys_;
            }

            /// Activates all newly registered keys and initializes them to zero.
            inline void introduce_keys(void) {
                data_.introduce_keys(num_of_keys_ - num_of_active_keys_);
                num_of_active_keys_ = num_of_keys_;
            }

            inline void copy_row(size_t row_idx) { data_.copy_row(row_idx); }

            size_t get(size_t symbol, size_t row_idx, size_t col_idx) const {
                assert(symbol < num_of_symbols_);
                size_t key = col_idx * num_of_symbols_ + symbol; 
                if(!map_.has_key(key)) { return 0; }
                return data_.get(row_idx, size_t(map_.get(key)));
            }

            void set(size_t symbol, size_t row_idx, size_t col_idx, size_t value) {
                assert(symbol < num_of_symbols_);
                size_t key = col_idx * num_of_symbols_ + symbol; 
                if(!map_.has_key(key)) { return; }
                data_.set(row_idx, size_t(map_.get(key)), value);
            }

            void inc(size_t symbol, size_t row_idx, size_t col_idx) {
                assert(symbol < num_of_symbols_);
                size_t key = col_idx * num_of_symbols_ + symbol; 
                if(!map_.has_key(key)) { return; }
                data_.inc(row_idx, size_t(map_.get(key)));
            }

            void dec(size_t symbol, size_t row_idx, size_t col_idx) {
                assert(symbol < num_of_symbols_);
                size_t key = col_idx * num_of_symbols_ + symbol; 
                if(!map_.has_key(key)) { return; }
                data_.dec(row_idx, size_t(map_.get(key)));
            }

            /// Fraction of allocated logical chunk cells saved by sharing.
            double ratio_of_saved_cells(void) const noexcept {
                return data_.ratio_of_saved_cells();
            }
    };

}

#endif
