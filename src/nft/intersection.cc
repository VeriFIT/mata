/** @file
 * @brief Intersection of NFTs.
 */

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/two-dimensional-map.hh"
#include "mata/utils/utils.hh"

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <functional>
#include <map>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <vector>

using namespace mata::nft;

namespace {
using ProductMap = std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>;
} // Anonymous namespace.

namespace mata::nft {
Nft intersection(
	const Nft& lhs,
	const Nft& rhs,
	ProductMap* prod_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	auto both_final = [&](const State lhs_state, const State rhs_state) {
		return lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state);
	};

	if (lhs.levels.num_of_levels != rhs.levels.num_of_levels) {
		throw std::invalid_argument{
			"Cannot intersect NFTs with different numbers of levels: " + std::to_string(lhs.levels.num_of_levels) +
			" != " + std::to_string(rhs.levels.num_of_levels) + "."
		};
	}
	if (lhs.final.empty() || lhs.initial.empty() || rhs.initial.empty() || rhs.final.empty()) {
		return Nft::with_levels(lhs.levels.num_of_levels);
	}

	return algorithms::product(lhs, rhs, both_final, prod_map, jump_mode, lhs_first_aux_state, rhs_first_aux_state);
}

static Nft product_impl(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	ProductMap* product_map,
	JumpMode jump_mode,
	State lhs_first_aux_state,
	State rhs_first_aux_state,
	bool dont_care_matches_epsilon,
	bool pending_symbol_restrictions,
	bool pair_one_sided_epsilon
);

// TODO: move this method to nft.hh? It is something one might want to use (e.g. for union, inclusion, equivalence of
// DFAs).
Nft mata::nft::algorithms::product(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	ProductMap* product_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	return product_impl(
		lhs, rhs, final_condition, product_map, jump_mode, lhs_first_aux_state, rhs_first_aux_state, false, true, true
	);
}

Nft mata::nft::algorithms::composition_product(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	// A side waiting inside a kept jump must continue with the symbol it started: composing a jump with another
	//  transition of its source state would accept tuples outside the relation.
	return product_impl(
		lhs, rhs, final_condition, nullptr, jump_mode, lhs_first_aux_state, rhs_first_aux_state, true, true, false
	);
}

static Nft product_impl(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	ProductMap* product_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state,
	const bool dont_care_matches_epsilon,
	const bool pending_symbol_restrictions,
	const bool pair_one_sided_epsilon
) {
	MATA_ASSERT(lhs.levels.num_of_levels == rhs.levels.num_of_levels);

	Nft product{}; // The product automaton.
	product.levels.num_of_levels = lhs.levels.num_of_levels;
	utils::TwoDimensionalMap<State> product_storage{lhs.num_of_states(), rhs.num_of_states()};
	std::deque<State> worklist{}; // Set of product states to process.
	// Targets of the symbol post being built, unsorted and possibly repeated. One buffer serves every symbol post: it
	//  grows only with the targets actually appended, and each post receives an exact-size copy. Reserving |T1|*|T2|
	//  per post instead would keep that capacity in the product even when the jump modes skip or merge most pairs.
	std::vector<State> product_targets{};
	// Posts with a long pending-target prefix use at most 8 KiB to suppress duplicates before sorting: waiting in
	//  one operand is what makes different target pairs collapse to one pending product state. Others keep sort/dedup.
	constexpr State bitmap_state_limit{1U << 16U};
	constexpr size_t bitmap_min_targets{128};
	std::vector<std::uint64_t> product_target_bitmap{};
	auto finalize_product_targets = [&] {
		// Most posts have at most one target: skip the call that would find them sorted and unique.
		if (product_targets.size() > 1) { utils::sort_and_rmdupl(product_targets); }
		if (product_target_bitmap.empty()) { return; }
		for (const State target : product_targets) {
			if (target < bitmap_state_limit && target / 64 < product_target_bitmap.size()) {
				product_target_bitmap[target / 64] &= ~(std::uint64_t{1} << (target % 64));
			}
		}
	};
	// A pending product state has a continuation label in addition to its operand pair. Keep it separate
	// from product_storage, which maps each pair to only its plain state.
	std::unordered_map<State, std::pair<std::pair<State, State>, Symbol>> pending_storage{};
	// Lookup index for pending product states, keyed by the (lhs, rhs) pair and the pending symbol. A pair may
	//  carry several pending states, one per pending symbol, and it may also have a plain state in
	//  @c product_storage, so the product-state-id-keyed @c pending_storage above cannot serve lookups.
	std::map<std::pair<std::pair<State, State>, Symbol>, State> pending_lookup{};
	// Under AppendDontCares the deeper target waits. Only EPSILON padding needs its own product state:
	// DONT_CARE padding is implicit whenever the two levels differ and there is no pending symbol.
	// The position of @p level in a round, where level 0 ends the round.
	const auto round_position = [&](const Level level) -> size_t {
		return level == 0 ? product.levels.num_of_levels : level;
	};

	/**
	 * Create product state if it does not exist in storage yet and append it to @c product_targets.
	 * @param[in] lhs_target Target state in NFT @c lhs.
	 * @param[in] rhs_target Target state in NFT @c rhs.
	 */
	auto create_product_state_and_symbol_post = [&] [[gnu::always_inline]] (
													const State lhs_target, const State rhs_target,
													const std::optional<Symbol> pending_symbol = std::nullopt
												) {
		// Two auxiliary states can not create a product state.
		if (lhs_first_aux_state <= lhs_target && rhs_first_aux_state <= rhs_target) { return; }
		const State pair_state = product_storage.get(lhs_target, rhs_target);
		State product_target = pair_state;
		if (pending_symbol.has_value()) {
			// A pair may carry several pending states, one per pending symbol, and also a plain state in
			//  @c product_storage: pending states are keyed by (pair, symbol) in @c pending_lookup.
			const auto pending_it = pending_lookup.find({{lhs_target, rhs_target}, *pending_symbol});
			product_target = pending_it != pending_lookup.end() ? pending_it->second : Limits::max_state;
		}

		if (product_target == Limits::max_state) {
			product_target = product.add_state_with_level(
				(jump_mode != JumpMode::AppendDontCares || lhs.levels[lhs_target] == 0 || rhs.levels[rhs_target] == 0)
					? std::max(lhs.levels[lhs_target], rhs.levels[rhs_target])
					: std::min(lhs.levels[lhs_target], rhs.levels[rhs_target])
			);
			MATA_ASSERT(product_target < Limits::max_state);

			if (!pending_symbol.has_value()) {
				product_storage.insert(lhs_target, rhs_target, product_target);
			} else {
				pending_storage[product_target] = {{lhs_target, rhs_target}, *pending_symbol};
				pending_lookup[{{lhs_target, rhs_target}, *pending_symbol}] = product_target;
			}
			if (product_map != nullptr) {
				// Pending pairs go in too: the first-created state for a pair wins, plain or pending.
				product_map->emplace(std::pair<State, State>{lhs_target, rhs_target}, product_target);
			}
			worklist.push_back(product_target);

			if (final_condition(lhs_target, rhs_target)) { product.final.insert(product_target); }
		}
		if (!product_target_bitmap.empty() && product_target < bitmap_state_limit) {
			const size_t word_index{product_target / 64};
			if (word_index >= product_target_bitmap.size()) {
				const size_t max_words{bitmap_state_limit / 64};
				product_target_bitmap.resize(
					std::min(max_words, std::max(word_index + 1, 2 * product_target_bitmap.size()))
				);
			}
			const std::uint64_t mask{std::uint64_t{1} << (product_target % 64)};
			if ((product_target_bitmap[word_index] & mask) != 0) { return; }
			product_target_bitmap[word_index] |= mask;
		}
		// The caller finalizes @c product_targets once the symbol post is complete: inserting targets in sorted
		//  order here would shift O(|targets|) elements per target, since ids do not arrive in increasing order.
		product_targets.push_back(product_target);
		if (pending_symbol.has_value() && product_targets.size() == bitmap_min_targets &&
			product_target_bitmap.empty()) {
			utils::sort_and_rmdupl(product_targets);
			const size_t bounded_states{
				std::min<size_t>(bitmap_state_limit, std::max<size_t>(product.num_of_states(), 64))
			};
			const size_t bitmap_words{(bounded_states + 63) / 64};
			product_target_bitmap.resize(bitmap_words, 0);
			for (const State target : product_targets) {
				if (target < bitmap_state_limit) {
					product_target_bitmap[target / 64] |= std::uint64_t{1} << (target % 64);
				}
			}
		}
	};

	// If DONT_CARE is not present in the given dont_care_state_post, no action is taken.
	// For each transition in specific_state_post and each target found in dont_care_state_post using find(DONT_CARE),
	// a corresponding transition and product state are created.
	auto process_dont_care = [&](const State dont_care_src, const State specific_src, const bool dont_care_on_lhs,
								 const State product_source, const std::optional<Symbol> pending_symbol) {
		const Level dont_care_src_level = dont_care_on_lhs ? lhs.levels[dont_care_src] : rhs.levels[dont_care_src];
		const Level specific_src_level = dont_care_on_lhs ? rhs.levels[specific_src] : lhs.levels[specific_src];
		const StatePost& dont_care_state_post = dont_care_on_lhs ? lhs.delta[dont_care_src] : rhs.delta[dont_care_src];
		const StatePost& specific_state_post = dont_care_on_lhs ? rhs.delta[specific_src] : lhs.delta[specific_src];
		const auto dont_care_symbol_post_it = dont_care_state_post.find(DONT_CARE);
		if (dont_care_symbol_post_it == dont_care_state_post.end()) { return; }
		for (const auto& specific_symbol_post : specific_state_post) {
			// The classic two-pointer merge already handles DONT_CARE with DONT_CARE.
			if (specific_symbol_post.symbol == DONT_CARE ||
				(!dont_care_matches_epsilon && specific_symbol_post.symbol == EPSILON)) {
				continue;
			}
			if (pending_symbol_restrictions && pending_symbol.has_value()) {
				// A side mid-way through a DONT_CARE jump continues on its DONT_CARE transitions, which match any
				//  symbol of the other side. The waiting side is the one behind, on the lower level of the round.
				const bool dont_care_side_resumes_dont_care{
					*pending_symbol == DONT_CARE && dont_care_src_level < specific_src_level
				};
				if (!dont_care_side_resumes_dont_care && specific_symbol_post.symbol != *pending_symbol) { continue; }
			}
			product_targets.clear();
			for (const State dont_care_target : dont_care_symbol_post_it->targets) {
				const Level dont_care_target_level =
					dont_care_on_lhs ? lhs.levels[dont_care_target] : rhs.levels[dont_care_target];
				for (const State specific_target : specific_symbol_post.targets) {
					const Level specific_target_level =
						dont_care_on_lhs ? rhs.levels[specific_target] : lhs.levels[specific_target];
					// When using JumpMode::RepeatSymbol, we wait in the source state that has a deeper target.
					// Because of this we need to, in the next iteration, forbid transitions that have been already
					// passed.
					if ((dont_care_target_level != 0 && dont_care_target_level <= specific_src_level) ||
						(specific_target_level != 0 && specific_target_level <= dont_care_src_level)) {
						continue;
					}

					const bool targets_are_on_the_same_level = dont_care_target_level == specific_target_level;
					const bool dont_care_target_is_deeper =
						specific_target_level != 0 &&
						(specific_target_level < dont_care_target_level || dont_care_target_level == 0);
					const bool specific_target_is_deeper =
						dont_care_target_level != 0 &&
						(dont_care_target_level < specific_target_level || specific_target_level == 0);

					// If jump_mode is AppendDONT_CAREs, we should wait in the deeper state.
					// If jump_mode is RepeatSymbol, we should wait in the source state that has a deeper target.
					State lhs_target;
					State rhs_target;
					if (dont_care_on_lhs) {
						lhs_target = (jump_mode == JumpMode::AppendDontCares || targets_are_on_the_same_level ||
									  specific_target_is_deeper)
										 ? dont_care_target
										 : dont_care_src;
						rhs_target = (jump_mode == JumpMode::AppendDontCares || targets_are_on_the_same_level ||
									  dont_care_target_is_deeper)
										 ? specific_target
										 : specific_src;
					} else {
						lhs_target = (jump_mode == JumpMode::AppendDontCares || targets_are_on_the_same_level ||
									  dont_care_target_is_deeper)
										 ? specific_target
										 : specific_src;
						rhs_target = (jump_mode == JumpMode::AppendDontCares || targets_are_on_the_same_level ||
									  specific_target_is_deeper)
										 ? dont_care_target
										 : dont_care_src;
					}
					// The side that waits (stays in its source state by the rule above) starts or continues a jump
					//  of this symbol: stamp the pending symbol exactly like the classic-product loop above does,
					//  else a waiting side mid-jump loses the rest of its jump when its round is matched by a
					//  DONT_CARE transition instead of a specific symbol. A waiting DONT_CARE side is bound to
					//  DONT_CARE: it resumes via another DONT_CARE round, which matches any symbol, but not via
					//  another jump of its source state, which would have to have read this symbol already.
					std::optional<Symbol> new_pending{};
					if (jump_mode == JumpMode::AppendDontCares) {
						if (specific_target_is_deeper && specific_symbol_post.symbol == EPSILON) {
							new_pending = EPSILON;
						}
					} else if (pending_symbol_restrictions) {
						if (specific_target_is_deeper) {
							new_pending = specific_symbol_post.symbol;
						} else if (dont_care_target_is_deeper) {
							new_pending = DONT_CARE;
						}
					}
					create_product_state_and_symbol_post(lhs_target, rhs_target, new_pending);
				}
			}
			// Unlike in the NFA product, a side can wait in its source state, so two combinations of targets can give
			//  the same product state within one symbol post: deduplicate, do not only sort.
			finalize_product_targets();
			if (product_targets.empty()) { continue; }
			StatePost& product_state_post{product.delta.mutable_state_post(product_source)};
			const Symbol symbol{specific_symbol_post.symbol};
			if (product_state_post.empty() || product_state_post.back().symbol < symbol) {
				product_state_post.emplace_back(symbol, std::span<const State>{product_targets});
				continue;
			}
			const auto product_state_post_find_it = product_state_post.find(symbol);
			if (product_state_post_find_it == product_state_post.end()) {
				product_state_post.insert(SymbolPost{symbol, std::span<const State>{product_targets}});
			} else {
				// Every incoming target follows the ones stored so far (they may be older product states read back
				//  from product_storage, not just newly created ones), so the merge appends them in order. Reserve the
				//  exact combined size first: SmallOrdVector would otherwise keep doubling the capacity on append.
				if (product_state_post_find_it->targets.back() < product_targets.front()) {
					product_state_post_find_it->targets.reserve(
						product_state_post_find_it->targets.size() + product_targets.size()
					);
				}
				product_state_post_find_it->targets.insert(std::span<const State>{product_targets});
			}
		}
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
		;
		worklist.pop_back();
		const auto pending_it = pending_storage.find(product_source);
		const State lhs_source = pending_it != pending_storage.end()
									 ? pending_it->second.first.first
									 : product_storage.get_first_inverted(product_source);
		const State rhs_source = pending_it != pending_storage.end()
									 ? pending_it->second.first.second
									 : product_storage.get_second_inverted(product_source);
		const Level lhs_source_level = lhs.levels[lhs_source];
		const Level rhs_source_level = rhs.levels[rhs_source];
		const bool sources_are_on_the_same_level = lhs_source_level == rhs_source_level;
		const bool rhs_source_is_deeper = (lhs_source_level < rhs_source_level && lhs_source_level != 0) ||
										  (lhs_source_level != 0 && rhs_source_level == 0);
		// In the repeating modes the pending symbol binds a partially read jump to its original label.
		// Under AppendDontCares it distinguishes EPSILON padding from the default DONT_CARE.
		const std::optional<Symbol> pending_symbol{
			pending_it != pending_storage.end() ? std::optional<Symbol>{pending_it->second.second} : std::nullopt
		};

		if (sources_are_on_the_same_level || jump_mode != JumpMode::AppendDontCares) {
			// Compute classic product for current state pair. Both state posts are sorted by symbol, so a single
			//  two-pointer merge finds the symbols they share.
			const StatePost& lhs_state_post{lhs.delta[lhs_source]};
			const StatePost& rhs_state_post{rhs.delta[rhs_source]};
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
				if (pending_symbol_restrictions && pending_symbol && lhs_symbol_post->symbol != *pending_symbol) {
					// Not the pending symbol: the waiting side cannot take part in this round.
					++lhs_symbol_post;
					++rhs_symbol_post;
					continue;
				}

				// Create a transition from the processed pair to every pair of a target of the first move and a
				//  target of the second one.
				const Symbol symbol{lhs_symbol_post->symbol};
				product_targets.clear();
				for (const State lhs_target : lhs_symbol_post->targets) {
					const Level lhs_target_level = lhs.levels[lhs_target];
					for (const State rhs_target : rhs_symbol_post->targets) {
						const Level rhs_target_level = rhs.levels[rhs_target];
						// When using JumpMode::RepeatSymbol, we wait in the source state that has a deeper target.
						// Because of this we need to, in the next iteration, forbid transitions that has been already
						// passed.
						if ((lhs_target_level != 0 && lhs_target_level <= rhs_source_level) ||
							(rhs_target_level != 0 && rhs_target_level <= lhs_source_level)) {
							continue;
						}

						const bool targets_are_on_the_same_level = lhs_target_level == rhs_target_level;
						const bool lhs_target_is_deeper =
							rhs_target_level != 0 && (rhs_target_level < lhs_target_level || lhs_target_level == 0);
						const bool rhs_target_is_deeper =
							lhs_target_level != 0 && (lhs_target_level < rhs_target_level || rhs_target_level == 0);

						// If jump_mode is AppendDONT_CAREs, we should wait in the deeper state.
						// If jump_mode is RepeatSymbol, we should wait in the source state that has a deeper target.
						const State lhs_state = (jump_mode == JumpMode::AppendDontCares ||
												 targets_are_on_the_same_level || rhs_target_is_deeper)
													? lhs_target
													: lhs_source;
						const State rhs_state = (jump_mode == JumpMode::AppendDontCares ||
												 targets_are_on_the_same_level || lhs_target_is_deeper)
													? rhs_target
													: rhs_source;

						// The side that waits (stays in its source state by the rule above) starts a jump here: it
						//  has consumed the first level of a multi-level transition of this symbol and must
						//  continue with the same symbol on the next round. Stamp the target product state with
						//  that pending symbol so the restriction binds from the round after this one (the
						//  source's own pending, if any, is already consumed by the round that just fired).
						//  Compare against the rule outcome, not state ids: a move can keep the same state id (a
						//  level-0 self-loop), and a waiting side keeps its source id, so ids alone cannot tell
						//  the two apart. A DONT_CARE jump binds the continuation to DONT_CARE likewise.
						std::optional<Symbol> new_pending{};
						if (jump_mode == JumpMode::AppendDontCares) {
							if (!targets_are_on_the_same_level && symbol == EPSILON) { new_pending = EPSILON; }
						} else if (pending_symbol_restrictions) {
							const bool lhs_waits =
								lhs_state == lhs_source && !(targets_are_on_the_same_level || rhs_target_is_deeper);
							const bool rhs_waits =
								rhs_state == rhs_source && !(targets_are_on_the_same_level || lhs_target_is_deeper);
							if (lhs_waits != rhs_waits) { new_pending = symbol; }
						}
						create_product_state_and_symbol_post(lhs_state, rhs_state, new_pending);
					}
				}
				// Unlike in the NFA product, a side can wait in its source state, so two combinations of targets can
				//  give the same product state within one symbol post: deduplicate, do not only sort.
				finalize_product_targets();
				++lhs_symbol_post;
				++rhs_symbol_post;
				if (product_targets.empty()) { continue; }
				// Here we are sure that we are working with the largest symbol so far, since we iterate through
				// the symbol posts of the lhs and rhs in order. So we can just push_back (not insert).
				product.delta.mutable_state_post(product_source)
					.push_back(SymbolPost{symbol, std::span<const State>{product_targets}});
			}

			// A genuine same-level EPSILON move can change one operand's state without advancing the other.
			// At level 0 on multiple tapes it instead spans a whole round, so it must match EPSILON on
			//  the other side just like its unwound chain. Preserve this shortcut on one level. Composition
			//  waits via explicit loops and does not use it.
			const bool spans_round{
				sources_are_on_the_same_level && lhs_source_level == 0 && product.levels.num_of_levels > 1
			};
			if (pair_one_sided_epsilon && !pending_symbol.has_value() && !spans_round) {
				for (const bool lhs_moves : {true, false}) {
					const StatePost& moving_state_post{lhs_moves ? lhs.delta[lhs_source] : rhs.delta[rhs_source]};
					const State staying_state{lhs_moves ? rhs_source : lhs_source};
					const auto epsilon_post_it = moving_state_post.find(EPSILON);
					if (epsilon_post_it == moving_state_post.end()) { continue; }
					product_targets.clear();
					for (const State moving_target : epsilon_post_it->targets) {
						// Only a same-level EPSILON target keeps the pair on a synchronized round.
						if (lhs.levels[lhs_moves ? moving_target : staying_state] !=
							rhs.levels[lhs_moves ? staying_state : moving_target]) {
							continue;
						}
						if (lhs_moves) {
							create_product_state_and_symbol_post(moving_target, staying_state);
						} else {
							create_product_state_and_symbol_post(staying_state, moving_target);
						}
					}
					finalize_product_targets();
					if (product_targets.empty()) { continue; }
					// The two-sided merge above may already have created the EPSILON post: merge into it
					//  instead of appending a duplicate post, which would hide targets from the lookups.
					StatePost& product_state_post{product.delta.mutable_state_post(product_source)};
					const auto product_eps_post_it = product_state_post.find(EPSILON);
					if (product_eps_post_it == product_state_post.end()) {
						product_state_post.push_back(SymbolPost{EPSILON, std::span<const State>{product_targets}});
					} else {
						product_eps_post_it->targets.insert(std::span<const State>{product_targets});
					}
				}
			}

			process_dont_care(lhs_source, rhs_source, true, product_source, pending_symbol);
			process_dont_care(rhs_source, lhs_source, false, product_source, pending_symbol);
		} else {
			// The deeper side waits, reading its padding (@c pending_symbol) while the other side moves up to its
			// level.
			const bool lhs_moves{rhs_source_is_deeper};
			const Nft& moving{lhs_moves ? lhs : rhs};
			const State moving_source{lhs_moves ? lhs_source : rhs_source};
			const State waiting_source{lhs_moves ? rhs_source : lhs_source};
			const size_t waiting_position{round_position(lhs_moves ? rhs_source_level : lhs_source_level)};
			const Symbol padding{pending_symbol.value_or(DONT_CARE)};
			for (const auto& symbol_post : moving.delta[moving_source]) {
				const Symbol symbol{symbol_post.symbol};
				if (!symbols_match(padding, symbol) &&
					!(dont_care_matches_epsilon && (padding == DONT_CARE || symbol == DONT_CARE))) {
					continue;
				}
				product_targets.clear();
				for (const State target : symbol_post.targets) {
					std::optional<Symbol> new_pending{};
					const size_t target_position{round_position(moving.levels[target])};
					if (target_position < waiting_position) {
						new_pending = pending_symbol;
					} else if (target_position > waiting_position && symbol == EPSILON) {
						new_pending = EPSILON;
					}
					if (lhs_moves) {
						create_product_state_and_symbol_post(target, waiting_source, new_pending);
					} else {
						create_product_state_and_symbol_post(waiting_source, target, new_pending);
					}
				}
				finalize_product_targets();
				if (product_targets.empty()) { continue; }
				const Symbol emitted{symbol == DONT_CARE ? padding : symbol};
				StatePost& post{product.delta.mutable_state_post(product_source)};
				// A DONT_CARE matched with EPSILON also emits EPSILON, the last symbol in the post.
				if (!post.empty() && post.back().symbol == emitted) {
					post.back().targets.insert(std::span<const State>{product_targets});
				} else {
					post.push_back(SymbolPost{emitted, std::span<const State>{product_targets}});
				}
			}
		}
	}
	return product;
} // intersection().
} // namespace mata::nft.
