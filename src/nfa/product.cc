/** @file
 * @brief NFA intersection (product) construction.
 */

// MATA headers
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/two-dimensional-map.hh"
#include "product-internal.hh"
#include <algorithm>
#include <deque>
#include <functional>
#include <optional>
#include <unordered_map>
#include <unordered_set>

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

bool is_intersection_empty(const Nfa& lhs, const Nfa& rhs, Run* const witness, const Symbol first_epsilon) {
	using StatePair = std::pair<State, State>;

	std::unordered_set<StatePair, utils::PairHash<State, State>> visited{};
	std::vector<uint64_t> visited_bitmap{};
	size_t bitmap_rhs_num_of_states{};
	// Predecessor (source pair, symbol) for every non-initial visited pair; allocated only when a witness is
	//  requested.
	std::unordered_map<StatePair, std::pair<StatePair, Symbol>, utils::PairHash<State, State>> predecessor{};
	std::deque<StatePair> worklist{};

	std::optional<StatePair> accepting_pair{};

	// Insert @p pair into the visit table. Returns false when the traversal should stop (a pair final in both
	//  automata was just discovered and recorded in @c accepting_pair).
	auto visit_pair =
		[&] [[gnu::always_inline]] (const StatePair& pair, const StatePair& source_pair, const Symbol via_symbol) {
			bool is_new{};
			if (visited_bitmap.empty()) {
				is_new = visited.insert(pair).second;
				if (is_new && visited.size() == 64) {
					constexpr size_t max_bitmap_words{8'192};
					const size_t bitmap_lhs_num_of_states{lhs.num_of_states()};
					bitmap_rhs_num_of_states = rhs.num_of_states();
					if (bitmap_rhs_num_of_states != 0 &&
						bitmap_lhs_num_of_states <= max_bitmap_words * 64 / bitmap_rhs_num_of_states) {
						const size_t num_of_pairs{bitmap_lhs_num_of_states * bitmap_rhs_num_of_states};
						visited_bitmap.assign((num_of_pairs + 63) / 64, 0);
						for (const StatePair& visited_pair : visited) {
							if (visited_pair.second >= bitmap_rhs_num_of_states) { continue; }
							const size_t index{visited_pair.first * bitmap_rhs_num_of_states + visited_pair.second};
							const size_t word_index{index / 64};
							if (word_index >= visited_bitmap.size()) { continue; }
							visited_bitmap[word_index] |= uint64_t{1} << (index % 64);
						}
					}
				}
			} else {
				const size_t index{pair.first * bitmap_rhs_num_of_states + pair.second};
				const size_t word_index{index / 64};
				if (pair.second >= bitmap_rhs_num_of_states || word_index >= visited_bitmap.size()) {
					is_new = visited.insert(pair).second;
				} else {
					uint64_t& word{visited_bitmap[word_index]};
					const uint64_t mask{uint64_t{1} << (index % 64)};
					is_new = (word & mask) == 0;
					word |= mask;
				}
			}
			if (!is_new) { return true; }
			// Initial pairs pass source_pair == pair and get no predecessor, so witness reconstruction stops at
			//  an initial pair.
			if (witness != nullptr && pair != source_pair) {
				predecessor.emplace(pair, std::make_pair(source_pair, via_symbol));
			}
			if (lhs.final.contains(pair.first) && rhs.final.contains(pair.second)) {
				accepting_pair = pair;
				return false;
			}
			worklist.push_back(pair);
			return true;
		};

	for (const State lhs_initial_state : lhs.initial) {
		for (const State rhs_initial_state : rhs.initial) {
			if (!visit_pair({lhs_initial_state, rhs_initial_state}, {lhs_initial_state, rhs_initial_state}, 0)) {
				break;
			}
		}
		if (accepting_pair.has_value()) { break; }
	}

	while (!accepting_pair.has_value() && !worklist.empty()) {
		const StatePair source{worklist.back()};
		worklist.pop_back();
		const StatePost& lhs_state_post{lhs.delta[source.first]};
		const StatePost& rhs_state_post{rhs.delta[source.second]};
		// Epsilons sort after all normal symbols and move one side only.
		const StatePost::const_iterator lhs_epsilon_begin{lhs_state_post.first_epsilon_it(first_epsilon)};
		const StatePost::const_iterator rhs_epsilon_begin{rhs_state_post.first_epsilon_it(first_epsilon)};

		// Shared symbols: two-pointer merge over both sorted state posts, one product move per pair of targets.
		auto lhs_symbol_post{lhs_state_post.begin()};
		auto rhs_symbol_post{rhs_state_post.begin()};
		bool stop{false};
		while (!stop && lhs_symbol_post != lhs_epsilon_begin && rhs_symbol_post != rhs_epsilon_begin) {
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
					if (!visit_pair({lhs_target, rhs_target}, source, lhs_symbol_post->symbol)) {
						stop = true;
						break;
					}
				}
				if (stop) { break; }
			}
			++lhs_symbol_post;
			++rhs_symbol_post;
		}

		// Epsilon moves on the lhs side only.
		for (auto lhs_epsilon_post{lhs_epsilon_begin}; !stop && lhs_epsilon_post != lhs_state_post.end();
			 ++lhs_epsilon_post) {
			for (const State lhs_target : lhs_epsilon_post->targets) {
				if (!visit_pair({lhs_target, source.second}, source, lhs_epsilon_post->symbol)) {
					stop = true;
					break;
				}
			}
		}

		// Epsilon moves on the rhs side only.
		for (auto rhs_epsilon_post{rhs_epsilon_begin}; !stop && rhs_epsilon_post != rhs_state_post.end();
			 ++rhs_epsilon_post) {
			for (const State rhs_target : rhs_epsilon_post->targets) {
				if (!visit_pair({source.first, rhs_target}, source, rhs_epsilon_post->symbol)) {
					stop = true;
					break;
				}
			}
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
