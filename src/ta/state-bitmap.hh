#ifndef MATA_TA_STATE_BITMAP_HH
#define MATA_TA_STATE_BITMAP_HH

#include "mata/ta/ta.hh"

#include <algorithm>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace mata::ta::internal {

constexpr size_t max_state_bitmap_bits{1U << 16U};
constexpr size_t membership_bitmap_threshold{16};

inline size_t state_bitmap_words(const size_t num_states) { return (num_states + 63U) / 64U; }

inline bool use_membership_bitmap(const StateSet& states, const size_t num_states) {
	return states.size() >= membership_bitmap_threshold && num_states <= max_state_bitmap_bits;
}

inline std::vector<uint64_t> make_membership_bitmap(const StateSet& states, const size_t num_states) {
	std::vector<uint64_t> bitmap{};
	if (!use_membership_bitmap(states, num_states)) { return bitmap; }
	bitmap.assign(state_bitmap_words(num_states), 0);
	for (const State state : states) { bitmap[state / 64U] |= uint64_t{1} << (state % 64U); }
	return bitmap;
}

inline bool bitmap_contains(const std::vector<uint64_t>& bitmap, const State state) {
	return (bitmap[state / 64U] & (uint64_t{1} << (state % 64U))) != 0;
}

inline StateSet state_set_from_bitmap(const std::vector<uint64_t>& bitmap) {
	std::vector<State> states{};
	for (size_t word{0}; word < bitmap.size(); ++word) {
		for (uint64_t bits{bitmap[word]}; bits != 0; bits &= bits - 1) {
			states.push_back(static_cast<State>(word * 64U + static_cast<size_t>(std::countr_zero(bits))));
		}
	}
	return StateSet{utils::sorted_unique, std::move(states)};
}

class AdaptiveTargetSet {
  public:
	explicit AdaptiveTargetSet(const size_t num_states) : num_states_{num_states} {
		if (num_states <= max_state_bitmap_bits) {
			bitmap_threshold_ = std::max<size_t>(128, 8 * state_bitmap_words(num_states));
		}
	}

	void insert(const State target) {
		if (!bitmap_.empty()) {
			bitmap_[target / 64U] |= uint64_t{1} << (target % 64U);
			return;
		}
		sparse_.insert(target);
		if (bitmap_threshold_ == 0 || ++references_ < bitmap_threshold_) { return; }
		bitmap_.assign(state_bitmap_words(num_states_), 0);
		for (const State state : sparse_) { bitmap_[state / 64U] |= uint64_t{1} << (state % 64U); }
		sparse_ = {};
	}

	StateSet take() {
		if (bitmap_.empty()) { return std::move(sparse_); }
		return state_set_from_bitmap(bitmap_);
	}

  private:
	size_t num_states_;
	size_t bitmap_threshold_{};
	size_t references_{};
	StateSet sparse_{};
	std::vector<uint64_t> bitmap_{};
};

} // namespace mata::ta::internal

#endif // MATA_TA_STATE_BITMAP_HH
