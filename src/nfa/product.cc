/** @file
 * @brief NFA intersection (product) construction.
 */

// MATA headers
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/detail/flat-table.hh"
#include "mata/utils/two-dimensional-map.hh"
#include "product-internal.hh"
#include <algorithm>
#include <deque>
#include <functional>
#include <limits>
#include <optional>
#include <unordered_map>

using namespace mata::nfa;

namespace mata::nfa {

namespace {

/// Whether @p aut runs in the scalar product kernel: one initial state, one target per symbol post and, when
///  @p first_epsilon has a value, no symbol post at or above it (every symbol is then synchronized).
bool is_deterministic_epsilon_free(const Nfa& aut, const std::optional<Symbol> first_epsilon) {
	if (aut.initial.size() != 1) { return false; }
	const size_t aut_size{aut.num_of_states()};
	for (State state = 0; state < aut_size; ++state) {
		for (const SymbolPost& symbol_post : aut.delta[state]) {
			if (symbol_post.num_of_targets() != 1) { return false; }
			if (first_epsilon.has_value() && symbol_post.symbol >= *first_epsilon) { return false; }
		}
	}
	return true;
}

/**
 * @brief Product of two deterministic automata without epsilon symbol posts: a scalar two-pointer kernel.
 *
 * Every state post of both operands has a single target per symbol, so each shared symbol yields one product
 *  transition and no product state is reachable from two different pairs. The traversal and the numbering of the
 *  product states reproduce internal::product() exactly (stack worklist, states numbered at creation in symbol
 *  order), so product_map holds the same mapping as the generic code.
 */
Nfa dfa_product(
	const Nfa& lhs,
	const Nfa& rhs,
	const std::function<bool(State, State)>& final_condition,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* product_map
) {
	Nfa product{};
	utils::TwoDimensionalMap<State> product_storage{lhs.num_of_states(), rhs.num_of_states()};
	std::deque<State> worklist{};

	const State lhs_initial{*lhs.initial.begin()};
	const State rhs_initial{*rhs.initial.begin()};
	const State product_initial{product.add_state()};
	product_storage.insert(lhs_initial, rhs_initial, product_initial);
	if (product_map != nullptr) { (*product_map)[{lhs_initial, rhs_initial}] = product_initial; }
	worklist.push_back(product_initial);
	product.initial.insert(product_initial);
	if (final_condition(lhs_initial, rhs_initial)) { product.final.insert(product_initial); }

	while (!worklist.empty()) {
		const State product_source{worklist.back()};
		worklist.pop_back();
		const State lhs_source{product_storage.get_first_inverted(product_source)};
		const State rhs_source{product_storage.get_second_inverted(product_source)};
		const StatePost& lhs_state_post{lhs.delta[lhs_source]};
		const StatePost& rhs_state_post{rhs.delta[rhs_source]};

		// Built locally: add_state() below may reallocate the delta and invalidate a reference into it.
		StatePost product_state_post{};
		product_state_post.reserve(std::min(lhs_state_post.size(), rhs_state_post.size()));
		auto lhs_symbol_post{lhs_state_post.begin()};
		auto rhs_symbol_post{rhs_state_post.begin()};
		while (lhs_symbol_post != lhs_state_post.end() && rhs_symbol_post != rhs_state_post.end()) {
			if (lhs_symbol_post->symbol < rhs_symbol_post->symbol) {
				++lhs_symbol_post;
				continue;
			}
			if (rhs_symbol_post->symbol < lhs_symbol_post->symbol) {
				++rhs_symbol_post;
				continue;
			}

			const State lhs_target{lhs_symbol_post->targets.front()};
			const State rhs_target{rhs_symbol_post->targets.front()};
			State product_target{product_storage.get(lhs_target, rhs_target)};
			if (product_target == product_storage.no_value) {
				product_target = product.add_state();
				product_storage.insert(lhs_target, rhs_target, product_target);
				if (product_map != nullptr) { (*product_map)[{lhs_target, rhs_target}] = product_target; }
				worklist.push_back(product_target);
				if (final_condition(lhs_target, rhs_target)) { product.final.insert(product_target); }
			}
			product_state_post.push_back(SymbolPost{lhs_symbol_post->symbol, product_target});
			++lhs_symbol_post;
			++rhs_symbol_post;
		}
		product.delta.mutable_state_post(product_source) = std::move(product_state_post);
	}
	return product;
}
} // namespace

// TODO: move this method to nfa.hh? It is something one might want to use (e.g. for union, inclusion, equivalence of
// DFAs).
Nfa internal::product(
	const Nfa& lhs,
	const Nfa& rhs,
	const std::function<bool(State, State)>& final_condition,
	const std::optional<Symbol> first_epsilon,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* product_map
) {
	if (is_deterministic_epsilon_free(lhs, first_epsilon) && is_deterministic_epsilon_free(rhs, first_epsilon)) {
		return dfa_product(lhs, rhs, final_condition, product_map);
	}

	Nfa product{}; // The product automaton.
	utils::TwoDimensionalMap<State> product_storage{lhs.num_of_states(), rhs.num_of_states()};
	std::deque<State> worklist{}; // Set of product states to process.

	/**
	 * Add symbol_post for the product state (lhs,rhs) to the product, used for epsilons only (it is simpler for normal
	 * symbols).
	 * @param[in] pair_to_process Currently processed pair of original states.
	 * @param[in] new_product_symbol_post State transitions to add to the product.
	 */
	auto add_product_e_post = [&](const State lhs_source, const State rhs_source, SymbolPost& new_product_symbol_post) {
		if (new_product_symbol_post.empty()) { return; }

		const State product_source = product_storage.get(lhs_source, rhs_source);

		if (StatePost& product_state_post{product.delta.mutable_state_post(product_source)};
			product_state_post.empty() || new_product_symbol_post.symbol > product_state_post.back().symbol) {
			product_state_post.push_back(std::move(new_product_symbol_post));
		} else {
			if (const auto symbol_post_it = product_state_post.find(new_product_symbol_post.symbol);
				symbol_post_it == product_state_post.end()) {
				product_state_post.insert(std::move(new_product_symbol_post));
			}
			// Epsilons are not inserted in order, we insert all lhs epsilons and then all rhs epsilons.
			//  It can happen that we insert an e-transition from lhs and then another with the same e from rhs. Both
			//  sides can reach the same product state (e.g. with an e-self-loop on both sides), so this merge
			//  deduplicates.
			else {
				symbol_post_it->insert(new_product_symbol_post.targets);
			}
		}
	};

	/**
	 * Create product state if it does not exist in storage yet and fill in its symbol_post from lhs and rhs targets.
	 * @param[in] lhs_target Target state in NFA @c lhs.
	 * @param[in] rhs_target Target state in NFA @c rhs.
	 * @param[out] product_symbol_post New SymbolPost of the product state.
	 */
	auto create_product_state_and_symbol_post = [&](const State lhs_target, const State rhs_target,
													SymbolPost& product_symbol_post) {
		State product_target = product_storage.get(lhs_target, rhs_target);

		if (product_target == Limits::max_state) {
			product_target = product.add_state();
			MATA_ASSERT(product_target < Limits::max_state);

			product_storage.insert(lhs_target, rhs_target, product_target);
			if (product_map != nullptr) { (*product_map)[{lhs_target, rhs_target}] = product_target; }

			worklist.push_back(product_target);

			if (final_condition(lhs_target, rhs_target)) { product.final.insert(product_target); }
		}
		// The caller sorts @p product_symbol_post once it is complete: inserting the targets in a sorted order here
		//  would shift O(|targets|) elements per target, since the ids do not arrive in an increasing order.
		product_symbol_post.push_back(product_target);
	};

	// Initialize pairs to process with initial state pairs.
	for (const State lhs_initial_state : lhs.initial) {
		for (const State rhs_initial_state : rhs.initial) {
			// Update product with initial state pairs.
			const State product_initial_state = product.add_state();
			product_storage.insert(lhs_initial_state, rhs_initial_state, product_initial_state);
			if (product_map != nullptr) {
				(*product_map)[{lhs_initial_state, rhs_initial_state}] = product_initial_state;
			}
			worklist.push_back(product_initial_state);
			product.initial.insert(product_initial_state);
			if (final_condition(lhs_initial_state, rhs_initial_state)) { product.final.insert(product_initial_state); }
		}
	}

	while (!worklist.empty()) {
		const State product_source = worklist.back();
		worklist.pop_back();
		const State lhs_source = product_storage.get_first_inverted(product_source);
		const State rhs_source = product_storage.get_second_inverted(product_source);
		// Compute classic product for current state pair.
		const StatePost& lhs_state_post{lhs.delta[lhs_source]};
		const StatePost& rhs_state_post{rhs.delta[rhs_source]};
		// A nullopt mode leaves no one-sided symbols, so EPSILON goes through the synchronized merge too.
		const StatePost::const_iterator lhs_symbols_end{
			first_epsilon.has_value() ? lhs_state_post.first_epsilon_it(*first_epsilon) : lhs_state_post.end()
		};
		const StatePost::const_iterator rhs_symbols_end{
			first_epsilon.has_value() ? rhs_state_post.first_epsilon_it(*first_epsilon) : rhs_state_post.end()
		};

		// Find all transitions that have the same symbol for the first and the second state of the processed pair, and
		//  create a transition to every pair of a target of the first one and a target of the second one. Both state
		//  posts are sorted by symbol, so a single two-pointer merge finds the shared symbols.
		auto lhs_symbol_post{lhs_state_post.begin()};
		auto rhs_symbol_post{rhs_state_post.begin()};
		while (lhs_symbol_post != lhs_symbols_end && rhs_symbol_post != rhs_symbols_end) {
			if (lhs_symbol_post->symbol < rhs_symbol_post->symbol) {
				++lhs_symbol_post;
				continue;
			}
			if (rhs_symbol_post->symbol < lhs_symbol_post->symbol) {
				++rhs_symbol_post;
				continue;
			}

			SymbolPost product_symbol_post{lhs_symbol_post->symbol};
			product_symbol_post.targets.reserve(lhs_symbol_post->targets.size() * rhs_symbol_post->targets.size());
			for (const State lhs_target : lhs_symbol_post->targets) {
				for (const State rhs_target : rhs_symbol_post->targets) {
					create_product_state_and_symbol_post(lhs_target, rhs_target, product_symbol_post);
				}
			}
			// The pairs of this symbol post are pairwise distinct, hence so are their product states. Sorting them
			//  therefore restores the invariant of SymbolPost::targets, no deduplication is needed.
			std::ranges::sort(product_symbol_post.targets);
			// Here we are sure that we are working with the largest symbol so far, since we iterate through
			// the symbol posts of the lhs and rhs in order. So we can just push_back (not insert).
			product.delta.mutable_state_post(product_source).push_back(std::move(product_symbol_post));
			++lhs_symbol_post;
			++rhs_symbol_post;
		}

		// Add epsilon transitions, from lhs e-transitions.
		// TODO: handling of epsilons might not be ideal, don't know, it would need some brain cycles to improve.
		//  (handling of normal symbols is ok though)
		for (auto lhs_epsilon_post{lhs_symbols_end}; lhs_epsilon_post != lhs_state_post.end(); ++lhs_epsilon_post) {
			SymbolPost prod_symbol_post{lhs_epsilon_post->symbol};
			prod_symbol_post.targets.reserve(lhs_epsilon_post->targets.size());
			for (const State lhs_target : lhs_epsilon_post->targets) {
				create_product_state_and_symbol_post(lhs_target, rhs_source, prod_symbol_post);
			}
			// The pairs (lhs_target, rhs_source) are pairwise distinct, so sorting is enough here, too.
			std::ranges::sort(prod_symbol_post.targets);
			add_product_e_post(lhs_source, rhs_source, prod_symbol_post);
		}

		// Add epsilon transitions, from rhs e-transitions.
		for (auto rhs_epsilon_post{rhs_symbols_end}; rhs_epsilon_post != rhs_state_post.end(); ++rhs_epsilon_post) {
			SymbolPost prod_symbol_post{rhs_epsilon_post->symbol};
			prod_symbol_post.targets.reserve(rhs_epsilon_post->targets.size());
			for (const State rhs_target : rhs_epsilon_post->targets) {
				create_product_state_and_symbol_post(lhs_source, rhs_target, prod_symbol_post);
			}
			std::ranges::sort(prod_symbol_post.targets);
			add_product_e_post(lhs_source, rhs_source, prod_symbol_post);
		}
	}
	return product;
} // intersection().

Nfa mata::nfa::algorithms::product(
	const Nfa& lhs,
	const Nfa& rhs,
	const std::function<bool(State, State)>& final_condition,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* product_map
) {
	return internal::product(lhs, rhs, final_condition, first_epsilon, product_map);
}

namespace {

using StatePair = std::pair<State, State>;
using PairSet = utils::detail::FlatTable<StatePair, std::identity, utils::PairHash<State, State>, State>;
/// Predecessor (source pair, symbol) of visited pairs.
using Predecessors = std::unordered_map<StatePair, std::pair<StatePair, Symbol>, utils::PairHash<State, State>>;

/// Visited pairs at which a search first considers a bitmap over all pairs.
constexpr size_t MIN_PAIRS_FOR_BITMAP{64};
constexpr size_t MAX_BITMAP_WORDS{8'192};
/// A bitmap may span at most this many words per pair visited before it replaces the hash set.
constexpr size_t MAX_BITMAP_WORDS_PER_PAIR{16};

/// Number of visited pairs from which a bitmap over all pairs of @p lhs and @p rhs pays off, if it is small enough.
size_t bitmap_switch_point(const Nfa& lhs, const Nfa& rhs) {
	const size_t lhs_num_of_states{lhs.num_of_states()};
	const size_t rhs_num_of_states{rhs.num_of_states()};
	if (rhs_num_of_states == 0 || lhs_num_of_states > MAX_BITMAP_WORDS * 64 / rhs_num_of_states) {
		return std::numeric_limits<size_t>::max();
	}
	const size_t num_of_words{(lhs_num_of_states * rhs_num_of_states + 63) / 64};
	return std::max(MIN_PAIRS_FOR_BITMAP, num_of_words / MAX_BITMAP_WORDS_PER_PAIR);
}

/// Visits the product moves out of @p source. Returns false as soon as @p visit_pair does.
template <typename VisitPair>
bool visit_moves(
	const Nfa& lhs, const Nfa& rhs, const StatePair& source, const Symbol first_epsilon, VisitPair& visit_pair
) {
	const StatePost& lhs_state_post{lhs.delta[source.first]};
	const StatePost& rhs_state_post{rhs.delta[source.second]};
	// Epsilons sort after all normal symbols and move one side only.
	const StatePost::const_iterator lhs_epsilon_begin{lhs_state_post.first_epsilon_it(first_epsilon)};
	const StatePost::const_iterator rhs_epsilon_begin{rhs_state_post.first_epsilon_it(first_epsilon)};
	// Shared symbols: two-pointer merge over both sorted state posts, one product move per pair of targets.
	auto lhs_symbol_post{lhs_state_post.begin()};
	auto rhs_symbol_post{rhs_state_post.begin()};
	while (lhs_symbol_post != lhs_epsilon_begin && rhs_symbol_post != rhs_epsilon_begin) {
		if (lhs_symbol_post->symbol < rhs_symbol_post->symbol) {
			++lhs_symbol_post;
			continue;
		}
		if (rhs_symbol_post->symbol < lhs_symbol_post->symbol) {
			++rhs_symbol_post;
			continue;
		}
		for (const State lhs_target : lhs_symbol_post->targets) {
			for (const State rhs_target : rhs_symbol_post->targets) {
				if (!visit_pair({lhs_target, rhs_target}, source, lhs_symbol_post->symbol)) { return false; }
			}
		}
		++lhs_symbol_post;
		++rhs_symbol_post;
	}
	// Epsilon moves on the lhs side only.
	for (auto lhs_epsilon_post{lhs_epsilon_begin}; lhs_epsilon_post != lhs_state_post.end(); ++lhs_epsilon_post) {
		for (const State lhs_target : lhs_epsilon_post->targets) {
			if (!visit_pair({lhs_target, source.second}, source, lhs_epsilon_post->symbol)) { return false; }
		}
	}
	// Epsilon moves on the rhs side only.
	for (auto rhs_epsilon_post{rhs_epsilon_begin}; rhs_epsilon_post != rhs_state_post.end(); ++rhs_epsilon_post) {
		for (const State rhs_target : rhs_epsilon_post->targets) {
			if (!visit_pair({source.first, rhs_target}, source, rhs_epsilon_post->symbol)) { return false; }
		}
	}
	return true;
}

/// Records the newly visited @p pair, reached from @p source_pair over @p via_symbol. Returns false when @p pair is
///  final in both automata, which ends the search. Forced inline: a call per new pair costs small searches ~2.5%.
[[gnu::always_inline]] inline bool record_pair(
	const Nfa& lhs,
	const Nfa& rhs,
	Run* const witness,
	const StatePair& pair,
	const StatePair& source_pair,
	const Symbol via_symbol,
	Predecessors& predecessor,
	std::deque<StatePair>& worklist
) {
	// Initial pairs pass source_pair == pair and get no predecessor, so witness reconstruction stops at an initial
	//  pair.
	if (witness != nullptr && pair != source_pair) {
		predecessor.emplace(pair, std::make_pair(source_pair, via_symbol));
	}
	if (lhs.final.contains(pair.first) && rhs.final.contains(pair.second)) { return false; }
	worklist.push_back(pair);
	return true;
}

/// Continues the search of is_intersection_empty() with the pairs of @p visited moved to a bitmap over all pairs of
///  @p lhs and @p rhs: first the expansion of @p interrupted_source (or the initial pairs without one) again, which
///  skips the pairs visited already, and then from @p worklist. Pairs outside the bitmap stay in @p visited.
///  Returns the accepting pair found, if any.
[[gnu::noinline]] std::optional<StatePair> continue_with_bitmap(
	const Nfa& lhs,
	const Nfa& rhs,
	Run* const witness,
	const Symbol first_epsilon,
	const std::optional<StatePair> interrupted_source,
	PairSet& visited,
	Predecessors& predecessor,
	std::deque<StatePair>& worklist
) {
	const size_t lhs_num_of_states{lhs.num_of_states()};
	const size_t rhs_num_of_states{rhs.num_of_states()};
	const auto in_bitmap_domain = [&](const StatePair& pair) {
		return pair.first < lhs_num_of_states && pair.second < rhs_num_of_states;
	};
	std::vector<uint64_t> bitmap((lhs_num_of_states * rhs_num_of_states + 63) / 64, 0);
	for (const StatePair& visited_pair : visited.entries()) {
		if (!in_bitmap_domain(visited_pair)) { continue; }
		const size_t index{visited_pair.first * rhs_num_of_states + visited_pair.second};
		bitmap[index / 64] |= uint64_t{1} << (index % 64);
	}
	std::optional<StatePair> accepting_pair{};
	auto visit_pair = [&](const StatePair& pair, const StatePair& source_pair, const Symbol via_symbol) {
		if (!in_bitmap_domain(pair)) {
			if (!visited.insert(pair).second) { return true; }
		} else {
			const size_t index{pair.first * rhs_num_of_states + pair.second};
			uint64_t& word{bitmap[index / 64]};
			const uint64_t mask{uint64_t{1} << (index % 64)};
			if ((word & mask) != 0) { return true; }
			word |= mask;
		}
		if (record_pair(lhs, rhs, witness, pair, source_pair, via_symbol, predecessor, worklist)) { return true; }
		accepting_pair = pair;
		return false;
	};
	if (!interrupted_source.has_value()) {
		for (const State lhs_initial_state : lhs.initial) {
			for (const State rhs_initial_state : rhs.initial) {
				const StatePair pair{lhs_initial_state, rhs_initial_state};
				if (!visit_pair(pair, pair, 0)) { return accepting_pair; }
			}
		}
	} else if (!visit_moves(lhs, rhs, *interrupted_source, first_epsilon, visit_pair)) {
		return accepting_pair;
	}
	while (!worklist.empty()) {
		const StatePair source{worklist.back()};
		worklist.pop_back();
		if (!visit_moves(lhs, rhs, source, first_epsilon, visit_pair)) { break; }
	}
	return accepting_pair;
}

} // namespace

bool is_intersection_empty(const Nfa& lhs, const Nfa& rhs, Run* const witness, const Symbol first_epsilon) {
	PairSet visited{};
	// Predecessor (source pair, symbol) for every non-initial visited pair; allocated only when a witness is
	//  requested.
	Predecessors predecessor{};
	std::deque<StatePair> worklist{};

	std::optional<StatePair> accepting_pair{};

	// Small searches keep the hash table. Once a search has visited enough pairs, the expansion in progress stops and
	//  continue_with_bitmap() redoes it with a bitmap.
	size_t switch_point{MIN_PAIRS_FOR_BITMAP};
	bool switch_point_known{false};
	const auto reaches_switch_point = [&] {
		if (!switch_point_known) {
			switch_point = bitmap_switch_point(lhs, rhs);
			switch_point_known = true;
		}
		return visited.size() >= switch_point;
	};
	bool switch_to_bitmap{false};

	// Insert @p pair into the visit table. Returns false when the traversal should stop: a pair final in both
	//  automata was just discovered and recorded in @c accepting_pair, or the search switches to a bitmap.
	auto visit_pair = [&](const StatePair& pair, const StatePair& source_pair, const Symbol via_symbol) {
		if (!visited.insert(pair).second) { return true; }
		if (!record_pair(lhs, rhs, witness, pair, source_pair, via_symbol, predecessor, worklist)) {
			accepting_pair = pair;
			return false;
		}
		if (visited.size() >= switch_point && reaches_switch_point()) [[unlikely]] {
			switch_to_bitmap = true;
			return false;
		}
		return true;
	};

	for (const State lhs_initial_state : lhs.initial) {
		for (const State rhs_initial_state : rhs.initial) {
			if (!visit_pair({lhs_initial_state, rhs_initial_state}, {lhs_initial_state, rhs_initial_state}, 0)) {
				break;
			}
		}
		if (accepting_pair.has_value() || switch_to_bitmap) { break; }
	}
	if (switch_to_bitmap) {
		accepting_pair =
			continue_with_bitmap(lhs, rhs, witness, first_epsilon, std::nullopt, visited, predecessor, worklist);
	}

	while (!switch_to_bitmap && !accepting_pair.has_value() && !worklist.empty()) {
		const StatePair source{worklist.back()};
		worklist.pop_back();
		if (!visit_moves(lhs, rhs, source, first_epsilon, visit_pair) && switch_to_bitmap) {
			accepting_pair =
				continue_with_bitmap(lhs, rhs, witness, first_epsilon, source, visited, predecessor, worklist);
		}
	}

	if (!accepting_pair.has_value()) { return true; }

	if (witness != nullptr) {
		// Epsilon moves happen on one side only and are stripped: with the default first_epsilon, the witness
		//  replays in both automata with epsilon closure (Nfa::is_in_lang(run, use_epsilon = true)).
		Word reversed_word{};
		StatePair current{*accepting_pair};
		for (auto predecessor_it = predecessor.find(current); predecessor_it != predecessor.end();) {
			if (predecessor_it->second.second < first_epsilon) {
				reversed_word.push_back(predecessor_it->second.second);
			}
			current = predecessor_it->second.first;
			predecessor_it = predecessor.find(current);
		}
		witness->word.assign(reversed_word.rbegin(), reversed_word.rend());
	}
	return false;
} // is_intersection_empty().

} // namespace mata::nfa.
