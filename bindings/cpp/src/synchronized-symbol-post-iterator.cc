/** @file
 * @brief Implementation of synchronized-symbol-post-iterator for the automaton.
 */

#include "mata/synchronized-symbol-post-iterator.hh"

#include "mata/utils/detail/bitmap.hh"

#include <algorithm>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <vector>

using namespace mata;

namespace {

/**
 * @brief The union of the targets of @p symbol_posts.
 *
 * One set is copied and two are merged. More are marked in a bitmap over the words spanning the targets when there
 *  are no more words than targets, which costs the targets and the words instead of a sort; otherwise they are sorted
 *  once. @p words and @p buffer are reused scratch.
 */
StateSet unite_targets(
	const std::vector<StatePost::const_iterator>& symbol_posts, std::vector<uint64_t>& words, std::vector<State>& buffer
) {
	if (symbol_posts.empty()) { return {}; }
	if (symbol_posts.size() == 1) {
		const SmallStateSet& targets{symbol_posts.front()->targets};
		StateSet result{StateSet::with_reserved(targets.size())};
		std::ranges::copy(targets, std::back_inserter(result));
		return result;
	}
	if (symbol_posts.size() == 2) {
		const SmallStateSet& lhs{symbol_posts.front()->targets};
		const SmallStateSet& rhs{symbol_posts.back()->targets};
		StateSet result{StateSet::with_reserved(lhs.size() + rhs.size())};
		std::ranges::set_union(lhs, rhs, std::back_inserter(result));
		return result;
	}

	size_t num_of_targets{0};
	State min_target{Limits::max_state};
	State max_target{0};
	for (const StatePost::const_iterator symbol_post : symbol_posts) {
		const SmallStateSet& targets{symbol_post->targets};
		if (targets.empty()) { continue; }
		num_of_targets += targets.size();
		min_target = std::min(min_target, targets.front());
		max_target = std::max(max_target, targets.back());
	}
	if (num_of_targets == 0) { return {}; }

	const utils::detail::BitmapWindow window{min_target, max_target};
	if (window.num_of_words <= num_of_targets) {
		words.assign(window.num_of_words, 0);
		const utils::detail::BitSpan bits{words};
		for (const StatePost::const_iterator symbol_post : symbol_posts) {
			for (const State target : symbol_post->targets) { bits.set(target - window.first_bit()); }
		}
		size_t num_of_unique{0};
		for (const uint64_t word : words) { num_of_unique += static_cast<size_t>(std::popcount(word)); }
		StateSet result{StateSet::with_reserved(num_of_unique)};
		bits.for_each([&](const size_t bit) { result.push_back(static_cast<State>(window.first_bit() + bit)); });
		return result;
	}

	buffer.clear();
	buffer.reserve(num_of_targets);
	for (const StatePost::const_iterator symbol_post : symbol_posts) {
		const SmallStateSet& targets{symbol_post->targets};
		buffer.insert(buffer.end(), targets.begin(), targets.end());
	}
	std::ranges::sort(buffer);
	buffer.erase(std::ranges::unique(buffer).begin(), buffer.end());
	// The buffer is reused by the next call, so its content is copied out rather than moved.
	StateSet result{StateSet::with_reserved(buffer.size())};
	for (const State target : buffer) { result.push_back(target); }
	return result;
}

} // namespace

StateSet SynchronizedExistentialSymbolPostIterator::unify_targets() const {
	if (!is_synchronized()) { return {}; }
	return unite_targets(get_current(), unify_words_, unify_buffer_);
}

bool SynchronizedExistentialSymbolPostIterator::synchronize_with(const Symbol sync_symbol) {
	do {
		if (is_synchronized()) {
			if (const auto current_min_symbol_post_it = get_current_minimum();
				current_min_symbol_post_it->symbol >= sync_symbol) {
				break;
			}
		}
	} while (advance());
	return is_synchronized() && get_current_minimum()->symbol == sync_symbol;
}

bool SynchronizedExistentialSymbolPostIterator::synchronize_with(const SymbolPost& sync) {
	return synchronize_with(sync.symbol);
}
