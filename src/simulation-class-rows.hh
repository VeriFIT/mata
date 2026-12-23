/** @file
 * @brief Rows of bits of a simulation among the classes of a quotient, shared by the NFA and NFT quotients.
 */

#ifndef MATA_SIMULATION_CLASS_ROWS_HH
#define MATA_SIMULATION_CLASS_ROWS_HH

#include <algorithm>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <vector>

#include "mata/types.hh"
#include "mata/utils/detail/bitmap.hh"

namespace mata::simulation {

/**
 * @brief The simulation among the classes of a quotient as rows of bits, to drop the simulated targets of wide posts a
 *  word at a time.
 *
 * quotient_by() keeps a target class of a post only if no other target class of the post simulates it, which takes
 *  the square of the number of distinct target classes in queries of the relation. When the posts are wide enough for
 *  these squares to add up to several times the square of the number of classes, the relation among the classes is read
 * once into rows of bits instead (bit j of row i: class j simulates class i, i != j), and a post is the and of a row
 * with the set of its target classes per target. Otherwise nothing is built.
 */
class ClassSimulationRows {
  public:
	template <class Automaton, class Relation, class ClassOf>
	ClassSimulationRows(
		const Automaton& aut,
		const Relation& sim_relation,
		const std::vector<State>& representative_of_class,
		ClassOf&& class_of
	) {
		constexpr size_t max_classes{8'192}; // Rows of at most 8 MiB.
		const size_t num_of_classes{representative_of_class.size()};
		if (num_of_classes > max_classes) { return; }
		const size_t rows_work{num_of_classes * num_of_classes};
		size_t pairwise_work{0};
		for (const State q : representative_of_class) {
			for (const auto& symbol_post : aut.delta[q]) {
				const size_t width{symbol_post.targets.size()};
				if (width >= MIN_WIDTH) { pairwise_work += width * width; }
			}
			if (pairwise_work >= 4 * rows_work) { break; }
		}
		if (pairwise_work < 4 * rows_work) { return; }
		// The raw widths only upper-bound the old loop, which first deduplicates the target classes. Now that the
		//  rows look profitable, pay for the exact count: many targets sharing a class can shrink the work arbitrarily.
		pairwise_work = 0;
		for (const State q : representative_of_class) {
			for (const auto& symbol_post : aut.delta[q]) {
				const size_t width{symbol_post.targets.size()};
				if (width < MIN_WIDTH) { continue; }
				SmallStateSet distinct_classes{};
				for (const State target : symbol_post.targets) { distinct_classes.insert(class_of(target)); }
				const size_t distinct{distinct_classes.size()};
				pairwise_work += distinct * distinct;
			}
			if (pairwise_work >= 4 * rows_work) { break; }
		}
		if (pairwise_work < 4 * rows_work) { return; }
		num_of_words_ = utils::detail::bitmap_words(num_of_classes);
		rows_.assign(num_of_classes * num_of_words_, 0);
		for (size_t i{0}; i < num_of_classes; ++i) {
			const utils::detail::BitSpan row{rows_.data() + (i * num_of_words_), num_of_words_};
			for (size_t j{0}; j < num_of_classes; ++j) {
				if (i != j && sim_relation.get(representative_of_class[i], representative_of_class[j])) { row.set(j); }
			}
		}
	}

	size_t num_of_words() const { return num_of_words_; }

	bool applies_to(const size_t width) const { return !rows_.empty() && width >= MIN_WIDTH; }

	/// Insert into @p kept, in increasing order, the classes (by @p class_of) of @p targets that no other of them
	///  simulates. @p mask holds @c num_of_words() zero words, as on return.
	template <class Targets>
	void keep_unsimulated(
		const Targets& targets, const std::vector<State>& class_of, std::vector<uint64_t>& mask, SmallStateSet& kept
	) const {
		const utils::detail::BitSpan bits{mask};
		size_t first_word{num_of_words_};
		size_t last_word{0};
		for (const State target : targets) {
			const size_t target_class{class_of[target]};
			bits.set(target_class);
			first_word = std::min(first_word, target_class / 64);
			last_word = std::max(last_word, target_class / 64);
		}
		for (size_t word{first_word}; word <= last_word; ++word) {
			for (uint64_t classes{mask[word]}; classes != 0; classes &= classes - 1) {
				const size_t target_class{(word * 64) + static_cast<size_t>(std::countr_zero(classes))};
				const uint64_t* const row{rows_.data() + (target_class * num_of_words_)};
				bool simulated{false};
				for (size_t other{first_word}; other <= last_word && !simulated; ++other) {
					simulated = (row[other] & mask[other]) != 0;
				}
				if (!simulated) { kept.insert(static_cast<State>(target_class)); }
			}
		}
		std::fill(
			mask.begin() + static_cast<std::ptrdiff_t>(first_word),
			mask.begin() + static_cast<std::ptrdiff_t>(last_word) + 1, 0
		);
	}

  private:
	/// Posts narrower than this keep the pairwise queries.
	static constexpr size_t MIN_WIDTH{16};
	size_t num_of_words_{0};
	std::vector<uint64_t> rows_{};
};

} // namespace mata::simulation

#endif // MATA_SIMULATION_CLASS_ROWS_HH
