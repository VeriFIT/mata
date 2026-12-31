/** @file
 * @brief A binary relation stored as a matrix of bits.
 *
 * Copyright (c) 2011 Jiri Simacek <isimacek@fit.vutbr.cz>, from the library Simlib.
 */

#ifndef MATA_SIMLIB_UTIL_BINARY_RELATION_HH
#define MATA_SIMLIB_UTIL_BINARY_RELATION_HH

#include <algorithm>
#include <cassert>
#include <cstddef>
#include <limits>
#include <ostream>
#include <utility>
#include <vector>

namespace Simlib::Util {

/// A binary relation on the numbers from 0 to @c size() - 1.
class BinaryRelation {
	std::vector<bool> data_;
	/// The space for the pairs of one number, at least @c size_.
	size_t row_size_;
	size_t size_{0};

	/// Maps each number to the least one that @p is_related relates to it.
	template <typename IsRelated> void project(std::vector<size_t>& projection, const IsRelated& is_related) const {
		constexpr size_t undefined{std::numeric_limits<size_t>::max()};
		projection.assign(size_, undefined);
		for (size_t row{0}; row < size_; ++row) {
			if (projection[row] != undefined) { continue; }

			projection[row] = row;
			for (size_t column{row + 1}; column < size_; ++column) {
				if (is_related(row, column)) {
					assert(projection[column] == undefined);
					projection[column] = row;
				}
			}
		}
	}

  protected:
	void realloc(const size_t new_row_size, const bool def_val) {
		assert(0 < new_row_size);

		std::vector<bool> grown(new_row_size * new_row_size, def_val);
		for (size_t row{0}; row < size_; ++row) {
			for (size_t column{0}; column < size_; ++column) {
				grown[(row * new_row_size) + column] = get(row, column);
			}
		}
		data_ = std::move(grown);
		row_size_ = new_row_size;
	}

	void grow(const size_t new_size, const bool def_val = false) {
		assert(row_size_ <= new_size);

		size_t new_row_size{row_size_};
		while (new_row_size <= new_size) { new_row_size <<= 1; }
		realloc(new_row_size, def_val);
	}

  public:
	using IndexType = std::vector<std::vector<size_t>>;

	BinaryRelation(const size_t size = 0, const bool def_val = false, const size_t row_size = 16)
		: data_(row_size * row_size, def_val),
		  row_size_{row_size} {
		resize(size, def_val);
	}

	BinaryRelation(const std::vector<std::vector<bool>>& rel) : BinaryRelation{rel.size()} {
		for (size_t row{0}; row < size_; ++row) {
			assert(rel[row].size() == size_);
			for (size_t column{0}; column < size_; ++column) { set(row, column, rel[row][column]); }
		}
	}

	void reset(const bool def_val) { std::ranges::fill(data_, def_val); }

	/// Adds or removes the last numbers. Pairs with an added number are in the relation iff @p def_val.
	void resize(const size_t size, const bool def_val = false) {
		if (row_size_ < size) {
			// An empty relation is sized exactly: rounding the rows up to a power of two, which amortizes alloc() and
			//  split(), would quadruple the memory of a large relation in the worst case.
			if (size_ == 0) {
				realloc(size, def_val);
			} else {
				grow(size, def_val);
			}
		} else {
			// The space of the added pairs can hold other values, for instance those of removed numbers.
			for (size_t row{0}; row < size; ++row) {
				for (size_t column{row < size_ ? size_ : 0}; column < size; ++column) {
					data_[(row * row_size_) + column] = def_val;
				}
			}
		}
		size_ = size;
	}

	/// Adds a number without any pairs and returns it.
	size_t alloc() {
		resize(size_ + 1);
		return size_ - 1;
	}

	/// Adds a number with the pairs of @p i and returns it. It is related to itself iff @p reflexive.
	size_t split(const size_t i, const bool reflexive = true) {
		assert(i < size_);

		const size_t added{alloc()};
		for (size_t other{0}; other < added; ++other) {
			set(other, added, get(other, i));
			set(added, other, get(i, other));
		}
		set(added, added, reflexive);
		return added;
	}

	bool get(const size_t row, const size_t column) const {
		assert(row < size_ && column < size_);
		return data_[(row * row_size_) + column];
	}

	void set(const size_t row, const size_t column, const bool value) {
		assert(row < size_ && column < size_);
		data_[(row * row_size_) + column] = value;
	}

	size_t size() const { return size_; }

	/// Whether @p row and @p column are related both ways.
	bool sym(const size_t row, const size_t column) const { return get(row, column) && get(column, row); }

	/// Maps each number of an equivalence to the least number of its class.
	void build_equivalence_classes(std::vector<size_t>& head_index) const {
		std::vector<size_t> head;
		build_equivalence_classes(head_index, head);
		for (size_t& index : head_index) { index = head[index]; }
	}

	/// Numbers the classes of an equivalence.
	/// @param[out] index The class of each number.
	/// @param[out] head The least number of each class.
	void build_equivalence_classes(std::vector<size_t>& index, std::vector<size_t>& head) const {
		index.resize(size_);
		head.clear();
		for (size_t i{0}; i < size_; ++i) {
			const auto found{std::ranges::find_if(head, [&](const size_t other) { return sym(i, other); })};
			index[i] = static_cast<size_t>(found - head.begin());
			if (found == head.end()) { head.push_back(i); }
		}
	}

	/// Keeps the pairs that are in @p rhs too.
	BinaryRelation& operator&=(const BinaryRelation& rhs) {
		assert(size_ == rhs.size_);

		for (size_t row{0}; row < size_; ++row) {
			for (size_t column{0}; column < size_; ++column) {
				set(row, column, get(row, column) && rhs.get(row, column));
			}
		}
		return *this;
	}

	/// Stores the transposed relation in @p dst and returns it.
	BinaryRelation& transposed(BinaryRelation& dst) const {
		dst.resize(size_);
		for (size_t row{0}; row < size_; ++row) {
			for (size_t column{0}; column < size_; ++column) { dst.set(column, row, get(row, column)); }
		}
		return dst;
	}

	/**
	 * @brief Maps each number to its images.
	 *
	 * @param[out] dst Gets all @c y with @c x related to @c y appended at @c x.
	 */
	void build_index(IndexType& dst) const {
		dst.resize(size_);
		for (size_t row{0}; row < size_; ++row) {
			for (size_t column{0}; column < size_; ++column) {
				if (get(row, column)) { dst[row].push_back(column); }
			}
		}
	}

	/**
	 * @brief Maps each number to its co-images.
	 *
	 * @param[out] dst Gets all @c y related to @c x appended at @c x.
	 */
	void build_inv_index(IndexType& dst) const {
		dst.resize(size_);
		for (size_t row{0}; row < size_; ++row) {
			for (size_t column{0}; column < size_; ++column) {
				if (get(row, column)) { dst[column].push_back(row); }
			}
		}
	}

	/// Calls @c build_index() for @p ind and @c build_inv_index() for @p inv.
	void build_index(IndexType& ind, IndexType& inv) const {
		build_index(ind);
		build_inv_index(inv);
	}

	/// Keeps the pairs whose reverse is in the relation too.
	void restrict_to_symmetric() {
		for (size_t row{0}; row < size_; ++row) {
			for (size_t column{row + 1}; column < size_; ++column) {
				const bool is_symmetric{sym(row, column)};
				set(row, column, is_symmetric);
				set(column, row, is_symmetric);
			}
		}
	}

	/**
	 * @brief Maps each number to the representative of its class.
	 *
	 * @pre The relation is an equivalence.
	 * @param[out] projection The least number of the class of each number.
	 */
	void get_quotient_projection(std::vector<size_t>& projection) const {
		project(projection, [this](const size_t row, const size_t column) { return get(row, column); });
	}

	/**
	 * @brief Maps each number to the representative of its class in the symmetric part of the relation.
	 *
	 * For a preorder, this is @c restrict_to_symmetric() followed by @c get_quotient_projection(), but it neither
	 *  copies nor changes the relation.
	 *
	 * @param[out] projection The least number related both ways to each number.
	 */
	void get_symmetric_quotient_projection(std::vector<size_t>& projection) const {
		project(projection, [this](const size_t row, const size_t column) { return sym(row, column); });
	}

	friend std::ostream& operator<<(std::ostream& os, const BinaryRelation& relation) {
		for (size_t row{0}; row < relation.size_; ++row) {
			for (size_t column{0}; column < relation.size_; ++column) { os << relation.get(row, column); }
			os << '\n';
		}
		return os;
	}
};

} // namespace Simlib::Util

#endif // MATA_SIMLIB_UTIL_BINARY_RELATION_HH
