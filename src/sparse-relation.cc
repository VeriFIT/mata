#include "mata/utils/sparse-relation.hh"

#include <cassert>
#include <iostream>
#include <cstddef>

/***************************************
*                                      *
*           SPARSE RELATION            *
*                                      *
***************************************/

namespace mata::utils {

SparseRelation::SparseRelation(size_t degree) : degree_(degree) {
    for(size_t i = 0; i < degree; ++i) {
        pool.emplace_back(0, 0, 0, 4 * i + 1, 0, 0);
        pool.emplace_back(0, 0, 4 * i, 0, 0, 0);
        pool.emplace_back(0, 0, 0, 0, 0, 4 * i + 3);
        pool.emplace_back(0, 0, 0, 0, 4 * i + 2, 0);
        rows_first.push_back(4 * i);
        rows_last.push_back(4 * i + 1);
        cols_first.push_back(4 * i + 2);
        cols_last.push_back(4 * i + 3);
    }
}


void SparseRelation::extend_and_copy(size_t row, size_t col) {
    assert(row < degree_);
    assert(col < degree_);

    size_t new_row_first = pool.size();
    rows_first.emplace_back(pool.size());
    pool.emplace_back();

    size_t new_col_first = pool.size();
    cols_first.emplace_back(pool.size());
    pool.emplace_back();

    size_t new_row_last = pool.size();
    rows_last.emplace_back(pool.size());
    pool.emplace_back();

    size_t new_col_last = pool.size();
    cols_last.emplace_back(pool.size());
    pool.emplace_back();

    pool[new_row_first].right = new_row_last;
    pool[new_row_last].left = new_row_first;
    pool[new_col_first].down = new_col_last;
    pool[new_col_last].up = new_col_first;

    size_t prev_old_cell = rows_first[row];
    size_t next_old_cell = pool[prev_old_cell].right;
    size_t prev_new_cell = new_row_first;

    size_t old_row_last = rows_last[row];

    while(next_old_cell != old_row_last) {
        size_t current_col = pool[next_old_cell].col;
        size_t new_down = cols_last[current_col];
        size_t new_up = pool[new_down].up;
        size_t id = pool.size();
        pool.emplace_back(degree_, current_col, prev_new_cell, new_row_last, new_up, new_down);
        pool[prev_new_cell].right = id;
        pool[new_down].up = id;
        pool[new_up].down = id;
        pool[new_row_last].left = id;
        prev_new_cell = id;
        prev_old_cell = next_old_cell;
        next_old_cell = pool[next_old_cell].right;
    }

    prev_old_cell = cols_first[col];
    next_old_cell = pool[prev_old_cell].down;
    prev_new_cell = new_col_first;

    size_t old_col_last = cols_last[col];

    while(next_old_cell != old_col_last) {
        size_t current_row = pool[next_old_cell].row;
        size_t new_right = rows_last[current_row];
        size_t new_left = pool[new_right].left;
        size_t id = pool.size();
        pool.emplace_back(current_row, degree_, new_left, new_right, prev_new_cell, new_col_last);
        pool[prev_new_cell].down = id;
        pool[new_right].left = id;
        pool[new_left].right = id;
        pool[new_col_last].up = id;
        prev_new_cell = id;
        prev_old_cell = next_old_cell;
        next_old_cell = pool[next_old_cell].down;
    }

    auto last_diag = pool[pool[rows_last.back()].left];
    if(!(last_diag.row == degree_ && last_diag.col == degree_)) {
        size_t id = pool.size();
        pool.emplace_back(degree_, degree_, pool[new_row_last].left, new_row_last, pool[new_col_last].up, new_col_last);
        pool[pool[new_row_last].left].right = id;
        pool[pool[new_col_last].up].down = id;
        pool[new_row_last].left = id;
        pool[new_col_last].up = id;
    }
    ++degree_;
}

bool SparseRelation::erase(size_t row_idx, size_t col_idx) {
    if(row_idx >= degree_ || col_idx >= degree_) {
        return false;
    }
    auto row_range = row(row_idx);
    for(auto it = row_range.begin(); it != row_range.end(); ++it) {
        if(*it == col_idx) { 
            unlink(it.cell()); 
            return true;
        }

        if(*it > col_idx) { return false; }
    }
    return false;
}

void SparseRelation::set(size_t row_idx, size_t col_idx) {
    assert(row_idx < degree_);
    assert(col_idx < degree_);

    size_t row_elem = rows_first[row_idx];
    size_t row_stop = rows_last[row_idx];

    while(pool[row_elem].right != row_stop) {
        size_t next = pool[row_elem].right;
        auto& next_elem = pool[next];
        if(next_elem.col == col_idx) { return; }
        if(next_elem.col > col_idx) { break; }
        row_elem = next;
    }

    size_t col_elem = cols_first[col_idx];
    size_t col_stop = cols_last[col_idx];

    while(pool[col_elem].down != col_stop) {
        auto& current_elem = pool[pool[col_elem].down];
        if(current_elem.row > row_idx) { break; }
        col_elem = pool[col_elem].down;
    }

    pool.push_back(Cell(row_idx, col_idx, row_elem, pool[row_elem].right, col_elem, pool[col_elem].down));
    size_t new_idx = pool.size() - 1;
    auto& current_row_elem = pool[row_elem];
    auto& current_col_elem = pool[col_elem];
    pool[current_row_elem.right].left = new_idx;
    pool[current_col_elem.down].up = new_idx;
    current_row_elem.right = new_idx;
    current_col_elem.down = new_idx;
}

}