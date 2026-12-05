#ifndef MATA_UTILS_SPARSE_RELATION_HH
#define MATA_UTILS_SPARSE_RELATION_HH

#include <cassert>
#include <cstddef>
#include <iterator>
#include <vector>

namespace mata::utils {

class SparseRelation{
        public:

            class Cell{
                public:

                    size_t row{0};
                    size_t col{0};
                    
                    size_t left{0};
                    size_t right{0};
                    size_t up{0};
                    size_t down{0}; 
                    
                    Cell() = default;
                    Cell(size_t row_, size_t col_, size_t left_, size_t right_, size_t up_, size_t down_) :
                    row(row_), col(col_), left(left_), right(right_), up(up_), down(down_) { }
                };


        private:

            std::vector<size_t> rows_first{};
            std::vector<size_t> cols_first{};
            std::vector<size_t> rows_last{};
            std::vector<size_t> cols_last{};
            std::vector<Cell> pool{};

            size_t degree_{};

        public:

            SparseRelation(size_t degree = 1);
            void extend_and_copy(size_t row, size_t col);

            class RowIterator {
                private:
                
                    friend class SparseRelation;
                    SparseRelation *rel_{};
                    size_t current_cell_{};

                public:

                    RowIterator(SparseRelation* rel, size_t current_cell) : rel_(rel), current_cell_(current_cell) {}

                    using iterator_category = std::forward_iterator_tag;
                    using value_type = size_t;
                    using difference_type = std::ptrdiff_t;

                    size_t operator*() const { return rel_->pool[current_cell_].col; }

                    RowIterator& operator++() { 
                        current_cell_ = rel_->pool[current_cell_].right; 
                        return *this; 
                    }

                    bool operator==(const RowIterator& other) const { return current_cell_ == other.current_cell_; }
                    bool operator!=(const RowIterator& other) const { return current_cell_ != other.current_cell_; }

                    size_t cell() const noexcept { return current_cell_; }
            };

            class RowRange {
                private:

                    friend class SparseRelation;
                    SparseRelation *rel_{};
                    size_t row_{0};
                    size_t row_start_{0};
                    size_t row_end_{0};

                    RowRange(SparseRelation *rel, size_t row) : rel_(rel), row_(row),
                        row_start_(rel->rows_first[row]), row_end_(rel->rows_last[row]) {}

                public:

                    RowIterator begin() { return RowIterator(rel_, rel_->pool[row_start_].right); }
                    RowIterator end() { return RowIterator(rel_, row_end_); }      

                    RowIterator erase(RowIterator it) {
                        size_t current_cell = it.current_cell_;
                        if(current_cell == row_end_) { return it; }
                        size_t next = rel_->pool[current_cell].right;
                        rel_->unlink(current_cell);
                        return RowIterator(rel_, next);
                    }

                    size_t row(void) const noexcept { return row_; }
            };

            class ColIterator {
                private:
                
                    friend class SparseRelation;
                    SparseRelation *rel_{};
                    size_t current_cell_{};

                public:

                    ColIterator(SparseRelation* rel, size_t current_cell) : rel_(rel), current_cell_(current_cell) {}

                    using iterator_category = std::forward_iterator_tag;
                    using value_type = size_t;
                    using difference_type = std::ptrdiff_t;

                    size_t operator*() const { return rel_->pool[current_cell_].row; }

                    ColIterator& operator++() { current_cell_ = rel_->pool[current_cell_].down; return *this; }

                    bool operator==(const ColIterator& other) const { return current_cell_ == other.current_cell_; }
                    bool operator!=(const ColIterator& other) const { return current_cell_ != other.current_cell_; }

                    size_t cell() const noexcept { return current_cell_; }
            };

            class ColRange {
                private:

                    friend class SparseRelation;
                    SparseRelation *rel_{};
                    size_t col_{0};
                    size_t col_start_{0};
                    size_t col_end_{0};

                    ColRange(SparseRelation *rel, size_t col) : rel_(rel), col_(col),
                        col_start_(rel->cols_first[col]),  col_end_(rel->cols_last[col]) {}

                public:

                    ColIterator begin() { return ColIterator(rel_, rel_->pool[col_start_].down); }
                    ColIterator end() { return ColIterator(rel_, col_end_); }      

                    ColIterator erase(ColIterator it) {
                        size_t current_cell = it.current_cell_;
                        if(current_cell == col_end_) { return it; }
                        size_t next = rel_->pool[current_cell].down;
                        rel_->unlink(current_cell);
                        return ColIterator(rel_, next);
                    }

                    size_t col(void) const noexcept { return col_; }
            };

            RowRange row(size_t row) { assert(row < degree_); return RowRange(this, row); }
            ColRange col(size_t col) { assert(col < degree_); return ColRange(this, col); }

            RowRange row(size_t row) const { assert(row < degree_); return RowRange(const_cast<SparseRelation*>(this), row); }
            ColRange col(size_t col) const { assert(col < degree_); return ColRange(const_cast<SparseRelation*>(this), col); }

            bool get(size_t row_idx, size_t col_idx) const {
                assert(row_idx < degree_);
                assert(col_idx < degree_);

                for(size_t current_col : row(row_idx)) {
                    if(current_col == col_idx) { return true; }
                    if(current_col > col_idx) { return false; }
                }
                return false;
            }

            bool erase(size_t row_idx, size_t col_idx);

            size_t size() const noexcept { return degree_; }

            void set(size_t row_idx, size_t col_idx);

            size_t degree(void) const noexcept { return degree_; }

            void print_sr(void);

            void print_borders(void);

        private:

            void unlink(size_t cell_id) {
                auto& element = pool[cell_id];
                pool[element.left].right = element.right;
                pool[element.right].left = element.left;
                pool[element.up].down = element.down;
                pool[element.down].up = element.up;
            }

    };

}

#endif