/** @file
 * @brief A relation given by a partition and a relation on its blocks.
 */

#ifndef MATA_SIMLIB_UTIL_PARTITION_RELATION_HH
#define MATA_SIMLIB_UTIL_PARTITION_RELATION_HH

#include <algorithm>
#include <cassert>
#include <cstddef>
#include <limits>
#include <utility>
#include <vector>

namespace Simlib::Util {

/**
 * @brief A relation on the numbers from 0 to @c size() - 1, stored as the pair of a partition and a relation on its
 *  blocks that it is computed as.
 *
 * Number @c i is related to @c j iff the block of @c i is related to the block of @c j. The memory is linear in the
 *  number of elements plus the number of related pairs of blocks, where @c BinaryRelation needs a bit for every pair
 *  of elements.
 */
class PartitionRelation {
	std::vector<size_t> block_of_{};
	/// The row of block @c b is <tt>columns_[row_begin_[b]]</tt> to <tt>columns_[row_begin_[b + 1] - 1]</tt>, sorted.
	std::vector<size_t> row_begin_{0};
	std::vector<size_t> columns_{};

  public:
	PartitionRelation() = default;

	/// Starts a relation on the elements of @p block_of, the block of each of them. @c add_row() adds the rows.
	explicit PartitionRelation(std::vector<size_t> block_of) : block_of_{std::move(block_of)} {}

	/// Adds the row of the next block, the blocks from @p first to @p last that it is related to, in any order.
	template <class Iterator> void add_row(Iterator first, Iterator last) {
		const auto row{columns_.insert(columns_.end(), first, last)};
		std::sort(row, columns_.end());
		row_begin_.push_back(columns_.size());
	}

	size_t size() const { return block_of_.size(); }

	size_t blocks() const { return row_begin_.size() - 1; }

	size_t block_of(const size_t i) const { return block_of_[i]; }

	/// Whether block @p i is related to block @p j.
	bool get_blocks(const size_t i, const size_t j) const {
		assert(i < blocks() && j < blocks());
		const size_t* const columns{columns_.data()};
		return std::binary_search(columns + row_begin_[i], columns + row_begin_[i + 1], j);
	}

	/// Whether element @p i is related to element @p j.
	bool get(const size_t i, const size_t j) const {
		assert(i < size() && j < size());
		return get_blocks(block_of_[i], block_of_[j]);
	}

	/**
	 * @brief Maps each number to the representative of its class in the symmetric part of the relation.
	 *
	 * The same as @c BinaryRelation::get_symmetric_quotient_projection() of the relation on numbers, for a preorder.
	 *
	 * @param[out] projection The least number related both ways to each number.
	 */
	void get_symmetric_quotient_projection(std::vector<size_t>& projection) const {
		constexpr size_t no_element{std::numeric_limits<size_t>::max()};
		std::vector<size_t> least(blocks(), no_element);
		for (size_t i{size()}; i-- > 0;) { least[block_of_[i]] = i; }

		// The least element of the class of each block: the classes are the blocks related both ways.
		std::vector<size_t> class_least(blocks(), no_element);
		for (size_t block{0}; block < blocks(); ++block) {
			for (size_t k{row_begin_[block]}; k < row_begin_[block + 1]; ++k) {
				const size_t related{columns_[k]};
				if (least[related] < class_least[block] && get_blocks(related, block)) {
					class_least[block] = least[related];
				}
			}
		}

		projection.resize(size());
		for (size_t i{0}; i < size(); ++i) {
			projection[i] = class_least[block_of_[i]];
			assert(projection[i] <= i);
		}
	}
};

} // namespace Simlib::Util

#endif // MATA_SIMLIB_UTIL_PARTITION_RELATION_HH
