/** @file
 * @brief Implementation of synchronized-symbol-post-iterator for the automaton.
 */

#include "mata/synchronized-symbol-post-iterator.hh"

#include "unite-target-sets.hh"

#include <algorithm>
#include <cstdint>
#include <utility>
#include <vector>

using namespace mata;

StateSet SynchronizedExistentialSymbolPostIterator::unify_targets() const {
	if (!is_synchronized()) { return {}; }
	return internal::unite_target_sets(
		get_current(),
		[](const StatePost::const_iterator& symbol_post_it) -> const SmallStateSet& { return symbol_post_it->targets; },
		unify_words_, unify_buffer_
	);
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
