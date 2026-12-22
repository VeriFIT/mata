#ifndef MATA_SRC_NFA_RESIDUAL_BITS_HH
#define MATA_SRC_NFA_RESIDUAL_BITS_HH

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <vector>

#include "mata/nfa/types.hh"
#include "mata/utils/detail/bitmap.hh"

namespace mata::nfa::internal {

/// Word bitmap for dense macrostates in residual reduction. Sparse macrostates keep their sorted sets only.
class ResidualBits {
  public:
	// Reuse sorted-vector membership for small sets rather than allocate a bitmap for them.
	static constexpr size_t MIN_SIZE{32};

	ResidualBits() = default;

	explicit ResidualBits(const StateSet& states) {
		if (states.size() < MIN_SIZE) { return; }
		const utils::detail::BitmapWindow window{states.front(), states.back()};
		// Bound the bitmap payload by the size of the sorted set, even for widely spaced state IDs.
		if (window.num_of_words > states.size() / (sizeof(uint64_t) / sizeof(State))) { return; }
		first_word_ = window.first_word;
		words_.resize(window.num_of_words);
		mark(states);
	}

	bool empty() const { return words_.empty(); }

	/// Is @p states (optionally encoded as @p bits) a subset of this nonempty bitmap?
	bool contains(const StateSet& states, const ResidualBits& bits) const {
		if (bits.empty()) {
			if (states.empty()) { return true; }
			const size_t base{first_bit()};
			const utils::detail::BitSpan own{words_};
			if (states.front() < base || !own.holds(states.back() - base)) { return false; }
			return std::ranges::all_of(states, [&](const State state) { return own.test(state - base); });
		}
		if (bits.first_word_ < first_word_) { return false; }
		const size_t offset{bits.first_word_ - first_word_};
		if (offset + bits.words_.size() > words_.size()) { return false; }
		const uint64_t* const words{words_.data() + offset};
		for (size_t i{0}; i < bits.words_.size(); ++i) {
			if ((bits.words_[i] & ~words[i]) != 0) { return false; }
		}
		return true;
	}

	/// Add a known subset of @p owner, reusing its word window for the accumulator.
	void add_subset(const ResidualBits& owner, const StateSet& states, const ResidualBits& bits) {
		if (states.empty()) { return; }
		if (empty()) {
			first_word_ = owner.first_word_;
			words_.resize(owner.words_.size());
		}
		if (bits.empty()) {
			mark(states);
			return;
		}
		uint64_t* const words{words_.data() + (bits.first_word_ - first_word_)};
		for (size_t i{0}; i < bits.words_.size(); ++i) { words[i] |= bits.words_[i]; }
	}

	void clear() {
		words_.clear();
		first_word_ = 0;
	}

	bool operator==(const ResidualBits&) const = default;

  private:
	size_t first_word_{0};
	std::vector<uint64_t> words_{};

	size_t first_bit() const { return first_word_ * utils::detail::BitSpan<>::word_bits; }

	void mark(const StateSet& states) {
		const utils::detail::BitSpan bits{words_};
		const size_t base{first_bit()};
		for (const State state : states) { bits.set(state - base); }
	}
};

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_RESIDUAL_BITS_HH
