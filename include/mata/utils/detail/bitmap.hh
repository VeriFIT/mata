/** @file
 * @brief Word arithmetic of dense bitmaps over caller-owned words.
 *
 * Internal: the dense fast paths of the library index states, classes or pairs with these helpers instead of
 *  repeating the word arithmetic, so that rounding and domain checks live in one place.
 */

#ifndef MATA_UTILS_DETAIL_BITMAP_HH
#define MATA_UTILS_DETAIL_BITMAP_HH

#include <bit>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <type_traits>
#include <utility>
#include <vector>

#include "mata/utils/assert.hh"

namespace mata::utils::detail {

/// Number of @p Word words that hold the bits [0, @p num_of_bits), rounded up. Cannot overflow.
template <std::unsigned_integral Word = uint64_t> constexpr size_t bitmap_words(const size_t num_of_bits) noexcept {
	constexpr size_t word_bits{std::numeric_limits<Word>::digits};
	return (num_of_bits / word_bits) + static_cast<size_t>(num_of_bits % word_bits != 0);
}

/// The words of a bitmap over the bits [@p min_bit, @p max_bit], with the first word aligned to the word size.
template <std::unsigned_integral Word = uint64_t> struct BitmapWindow {
	static constexpr size_t word_bits{std::numeric_limits<Word>::digits};
	size_t first_word;
	size_t num_of_words;

	constexpr BitmapWindow(const size_t min_bit, const size_t max_bit) noexcept
		: first_word{min_bit / word_bits},
		  num_of_words{(max_bit / word_bits) - first_word + 1} {
		MATA_ASSERT(min_bit <= max_bit, "min_bit={}, max_bit={}", min_bit, max_bit);
	}

	/// Bit @c b of the range is bit <tt>b - first_bit()</tt> of the window.
	constexpr size_t first_bit() const noexcept { return first_word * word_bits; }
};

/**
 * @brief Bits stored in caller-owned words; it neither allocates nor owns them.
 *
 * Bit @c b lives in word <tt>b / word_bits</tt> at position <tt>b % word_bits</tt>, so the set bits are visited in
 *  increasing order. A window over bits [base, ...) (see @c BitmapWindow) is indexed by <tt>b - base</tt>. A const
 *  @p Word gives a read-only view.
 */
template <class Word = uint64_t> class BitSpan {
	using Value = std::remove_const_t<Word>;
	static_assert(std::unsigned_integral<Value>);

  public:
	static constexpr size_t word_bits{std::numeric_limits<Value>::digits};

	constexpr BitSpan() noexcept = default;
	constexpr BitSpan(Word* const words, const size_t num_of_words) noexcept
		: words_{words},
		  num_of_words_{num_of_words} {}
	constexpr BitSpan(std::vector<Value>& words) noexcept // NOLINT(google-explicit-constructor)
		requires(!std::is_const_v<Word>)
		: BitSpan{words.data(), words.size()} {}
	constexpr BitSpan(const std::vector<Value>& words) noexcept // NOLINT(google-explicit-constructor)
		requires std::is_const_v<Word>
		: BitSpan{words.data(), words.size()} {}

	constexpr size_t num_of_words() const noexcept { return num_of_words_; }
	constexpr Word* words() const noexcept { return words_; }

	/// Whether the words hold @p bit. A bit past the logical domain may still land in the padding of the last word.
	constexpr bool holds(const size_t bit) const noexcept { return bit / word_bits < num_of_words_; }

	constexpr bool test(const size_t bit) const noexcept {
		MATA_ASSERT(holds(bit), "bit={}, num_of_words={}", bit, num_of_words_);
		return (words_[bit / word_bits] & mask(bit)) != 0;
	}

	constexpr void set(const size_t bit) const noexcept
		requires(!std::is_const_v<Word>)
	{
		MATA_ASSERT(holds(bit), "bit={}, num_of_words={}", bit, num_of_words_);
		words_[bit / word_bits] |= mask(bit);
	}

	constexpr void reset(const size_t bit) const noexcept
		requires(!std::is_const_v<Word>)
	{
		MATA_ASSERT(holds(bit), "bit={}, num_of_words={}", bit, num_of_words_);
		words_[bit / word_bits] &= ~mask(bit);
	}

	/// Set @p bit; whether it was clear before.
	constexpr bool claim(const size_t bit) const noexcept
		requires(!std::is_const_v<Word>)
	{
		MATA_ASSERT(holds(bit), "bit={}, num_of_words={}", bit, num_of_words_);
		Value& word{words_[bit / word_bits]};
		const Value bit_mask{mask(bit)};
		if ((word & bit_mask) != 0) { return false; }
		word |= bit_mask;
		return true;
	}

	/// Clear the whole word holding @p bit, together with the other bits in it.
	constexpr void clear_word_of(const size_t bit) const noexcept
		requires(!std::is_const_v<Word>)
	{
		MATA_ASSERT(holds(bit), "bit={}, num_of_words={}", bit, num_of_words_);
		words_[bit / word_bits] = 0;
	}

	/// Call @p function on each set bit, in increasing order.
	template <class Function> constexpr void for_each(Function&& function) const {
		for (size_t index{0}; index < num_of_words_; ++index) {
			for (Value bits{words_[index]}; bits != 0; bits &= bits - 1) {
				function((index * word_bits) + static_cast<size_t>(std::countr_zero(bits)));
			}
		}
	}

	/// Call @p function on each set bit, in increasing order, clearing all the words.
	template <class Function>
	constexpr void drain(Function&& function) const
		requires(!std::is_const_v<Word>)
	{
		for (size_t index{0}; index < num_of_words_; ++index) {
			for (Value bits{std::exchange(words_[index], 0)}; bits != 0; bits &= bits - 1) {
				function((index * word_bits) + static_cast<size_t>(std::countr_zero(bits)));
			}
		}
	}

  private:
	Word* words_{nullptr};
	size_t num_of_words_{0};

	static constexpr Value mask(const size_t bit) noexcept { return Value{1} << (bit % word_bits); }
};

template <std::unsigned_integral Word> BitSpan(std::vector<Word>&) -> BitSpan<Word>;
template <std::unsigned_integral Word> BitSpan(const std::vector<Word>&) -> BitSpan<const Word>;

/**
 * @brief Row-major numbering of the pairs in [0, num_of_rows) × [0, num_of_columns).
 *
 * Check both coordinates with @c contains() before taking an index: an out-of-grid row could wrap the product
 *  around and alias the index of another pair.
 */
class PairGrid {
  public:
	/// Whether @p num_of_rows × @p num_of_columns pairs number at most @p max_pairs.
	static constexpr bool fits(
		const size_t num_of_rows,
		const size_t num_of_columns,
		const size_t max_pairs = std::numeric_limits<size_t>::max()
	) noexcept {
		return num_of_columns == 0 || num_of_rows <= max_pairs / num_of_columns;
	}

	/// The pairs must be numbered by @c size_t: see @c fits().
	constexpr PairGrid(const size_t num_of_rows, const size_t num_of_columns) noexcept
		: num_of_rows_{num_of_rows},
		  num_of_columns_{num_of_columns} {
		MATA_ASSERT(fits(num_of_rows, num_of_columns));
	}

	constexpr size_t num_of_pairs() const noexcept { return num_of_rows_ * num_of_columns_; }

	constexpr bool contains(const size_t row, const size_t column) const noexcept {
		return row < num_of_rows_ && column < num_of_columns_;
	}

	/// The index of the pair (@p row, @p column), which must lie in the grid: check @c contains() first. Returning an
	///  optional instead made the dense pair visitation of intersection emptiness 2.5 times slower (GCC 16).
	constexpr size_t index(const size_t row, const size_t column) const noexcept {
		MATA_ASSERT(contains(row, column), "row={}, column={}", row, column);
		return (row * num_of_columns_) + column;
	}

	constexpr size_t row_of(const size_t index) const noexcept { return index / num_of_columns_; }
	constexpr size_t column_of(const size_t index) const noexcept { return index % num_of_columns_; }

  private:
	size_t num_of_rows_;
	size_t num_of_columns_;
};

} // namespace mata::utils::detail

#endif // MATA_UTILS_DETAIL_BITMAP_HH
