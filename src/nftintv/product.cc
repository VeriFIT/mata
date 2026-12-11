/** @file
 * @brief Products of interval NFTs, computed on the intervals.
 *
 * The products have the languages of @c mata::nft::intersection() and @c mata::nft::algorithms::product() on the
 *  widened operands, whose construction (DONT_CARE does not match EPSILON, pending symbols restrict the rounds, and
 *  one-sided EPSILON is paired) reads as follows. A round from a pair (p, q) pairs a transition p -α-> p' with a
 *  transition q -β-> q':
 *  - The labels match when α = β, or when one of them is DONT_CARE and the other is not EPSILON. The product reads the
 *    label of the side that is not DONT_CARE, or DONT_CARE when both are.
 *  - A target on a nonzero level not above the source level of the other side is dropped: that transition was paired
 *    in an earlier round.
 *  - RepeatSymbol and NoJump: targets on one level make the pair (p', q'). Otherwise the side with the deeper target
 *    (level 0 is the deepest) stays in its source, inside its jump, and the other side moves. The new pair is pending
 *    on the label of the waiting side, and it has the level of the moving side. From a pair pending on a symbol a, a
 *    round reads a: α = β = a, or one of them is DONT_CARE and the other one a. From a pair pending on DONT_CARE, the
 *    waiting side, on the lower level, takes DONT_CARE transitions and the moving side anything but EPSILON. From a
 *    pair pending on EPSILON, which DONT_CARE does not match, a round reads EPSILON on both sides.
 *  - AppendDontCares: both sides move and the pair has the less advanced of their levels. A pair on two levels moves
 *    the less advanced side while the other side reads the padding of its jump: EPSILON after an EPSILON jump,
 *    DONT_CARE otherwise. An EPSILON continuation has its own pending state.
 *  - A pair that is not pending also takes a one-sided EPSILON move to the other side's level, except at level 0
 *    on multiple tapes, where a zero-to-zero EPSILON jump spans a whole round.
 *  - Every created pair, pending or not, is final when the final condition holds for it.
 *
 * With intervals, a pending pair cannot simply remember an interval: its later rounds would read the symbols of the
 *  interval independently, and the product would accept `(a, b)` where only `(x, x)` is allowed. So the rounds from a
 *  pair pending on a symbol, up to the pair where both sides land on one level, are explored when the pending pair
 *  appears, intersecting the labels read on the way. That region becomes one product jump, labelled by the
 *  intersection, from the pair where the region starts to the pair where it ends; a final pending pair inside the
 *  region becomes a jump to a final sink on its level. Levels grow in every round, so a region ends within one level
 *  cycle. DONT_CARE matches each symbol of the other side on its own, and EPSILON is a single symbol, so a pair
 *  pending on DONT_CARE or on EPSILON is a product state. Where nothing is pending, product states are created in the
 *  order of the NFT construction.
 */

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/two-dimensional-map.hh"

#include <algorithm>
#include <cstdint>
#include <functional>
#include <span>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mata::nftintv {

namespace {

using Entry = IntervalPost::Entry;
using ProductMap = std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>;

constexpr Interval ALL_SYMBOLS{0, EPSILON};

bool is_dont_care(const Entry& entry) { return entry.lo == DONT_CARE; }

/// The DONT_CARE or EPSILON singleton entry of @p post, which sort after every ordinary entry.
const Entry* special_entry(const IntervalPost& post, const Symbol symbol) {
	const std::span<const Entry> entries{post.entries()};
	for (auto entry{entries.rbegin()}; entry != entries.rend() && entry->lo >= DONT_CARE; ++entry) {
		if (entry->lo == symbol) { return &*entry; }
	}
	return nullptr;
}

/// The entries of @p post overlapping @p bound, which holds ordinary symbols only.
std::span<const Entry> overlapping(const IntervalPost& post, const Interval bound) {
	const std::span<const Entry> entries{post.entries()};
	const auto first{std::ranges::lower_bound(entries, bound.lo, {}, &Entry::hi)};
	const auto last{std::ranges::upper_bound(first, entries.end(), bound.hi, {}, &Entry::lo)};
	return {first, last};
}

/// Calls @p visit(overlap, lhs_entry, rhs_entry) for the overlaps of @p lhs and @p rhs within @p bound, in order.
template <typename Visit>
void for_each_overlap(
	const std::span<const Entry> lhs, const std::span<const Entry> rhs, const Interval bound, Visit&& visit
) {
	size_t i{0};
	size_t j{0};
	while (i < lhs.size() && j < rhs.size()) {
		const Entry& a{lhs[i]};
		const Entry& b{rhs[j]};
		const Symbol lo{std::max({a.lo, b.lo, bound.lo})};
		const Symbol hi{std::min({a.hi, b.hi, bound.hi})};
		if (lo <= hi) { visit(Interval{lo, hi}, a, b); }
		if (a.hi < b.hi) {
			++i;
		} else {
			++j;
		}
	}
}

Interval clip(const Entry& entry, const Interval bound) {
	return {std::max(entry.lo, bound.lo), std::min(entry.hi, bound.hi)};
}

class Product {
  public:
	Product(
		const NftIntv& lhs,
		const NftIntv& rhs,
		const std::function<bool(State, State)>& final_condition,
		ProductMap* const product_map,
		const JumpMode jump_mode
	)
		: lhs_{lhs},
		  rhs_{rhs},
		  final_condition_{final_condition},
		  product_map_{product_map},
		  repeat_{jump_mode != JumpMode::AppendDontCares},
		  result_{NftIntv::with_levels(lhs.levels.num_of_levels)},
		  plain_states_{lhs.num_of_states(), rhs.num_of_states()},
		  sinks_(lhs.levels.num_of_levels, Limits::max_state) {}
	Product(const Product&) = delete;
	Product& operator=(const Product&) = delete;

	NftIntv run() && {
		for (const State lhs_state : lhs_.initial) {
			for (const State rhs_state : rhs_.initial) {
				// As in the NFT product, initial states keep the default level whatever the levels of their pair.
				const State state{result_.add_state()};
				pairs_.push_back(Pair{lhs_state, rhs_state, Pending::Nothing});
				plain_states_.insert(lhs_state, rhs_state, state);
				if (product_map_ != nullptr) { (*product_map_)[{lhs_state, rhs_state}] = state; }
				worklist_.push_back(state);
				result_.initial.insert(state);
				if (final_condition_(lhs_state, rhs_state)) { result_.final.insert(state); }
			}
		}
		while (!worklist_.empty()) {
			const State source{worklist_.back()};
			worklist_.pop_back();
			const Pair pair{pairs_[source]};
			if (pair.pending == Pending::Nothing && try_direct_round(pair.lhs, pair.rhs)) {
				if (!direct_post_.empty()) { result_.delta.mutable_post(source) = std::move(direct_post_); }
				continue;
			}
			if (pair.pending == Pending::DontCare) {
				dont_care_round(pair.lhs, pair.rhs);
			} else if (!repeat_ && lhs_.levels[pair.lhs] != rhs_.levels[pair.rhs]) {
				append_round(pair);
			} else if (pair.pending == Pending::Epsilon) {
				epsilon_round(pair.lhs, pair.rhs);
			} else {
				plain_round(pair.lhs, pair.rhs);
			}
			build_post(source);
		}
		result_.delta.allocate(pairs_.size());
		return std::move(result_);
	}

  private:
	/// The symbol a product state is pending on.
	enum class Pending : uint8_t { Nothing, DontCare, Epsilon };
	/// The operand states of a product state. A final sink has no pair and is never processed.
	struct Pair {
		State lhs;
		State rhs;
		Pending pending;
	};
	/// A product transition from the state being processed.
	struct Item {
		Symbol lo;
		Symbol hi;
		State target;
	};

	State create(const State lhs_state, const State rhs_state, const Pending pending, const Level level) {
		const State state{result_.add_state_with_level(level)};
		pairs_.push_back(Pair{lhs_state, rhs_state, pending});
		// The first state created for a pair wins, plain or pending, as in the NFT product.
		if (product_map_ != nullptr) { product_map_->emplace(std::pair{lhs_state, rhs_state}, state); }
		worklist_.push_back(state);
		if (final_condition_(lhs_state, rhs_state)) { result_.final.insert(state); }
		return state;
	}

	Level product_level(const State lhs_state, const State rhs_state) const {
		const Level lhs_level{lhs_.levels[lhs_state]};
		const Level rhs_level{rhs_.levels[rhs_state]};
		return repeat_ || lhs_level == 0 || rhs_level == 0 ? std::max(lhs_level, rhs_level)
														   : std::min(lhs_level, rhs_level);
	}

	State plain_state(const State lhs_state, const State rhs_state) {
		const State existing{plain_states_.get(lhs_state, rhs_state)};
		if (existing != Limits::max_state) { return existing; }
		const State state{create(lhs_state, rhs_state, Pending::Nothing, product_level(lhs_state, rhs_state))};
		plain_states_.insert(lhs_state, rhs_state, state);
		return state;
	}

	/// The product state of the pair (@p lhs_state, @p rhs_state) pending on DONT_CARE or on EPSILON.
	State pending_state(const State lhs_state, const State rhs_state, const Pending pending) {
		auto& states{pending == Pending::DontCare ? dont_care_states_ : epsilon_states_};
		const auto [it, inserted]{states.try_emplace(std::pair{lhs_state, rhs_state}, Limits::max_state)};
		if (inserted) { it->second = create(lhs_state, rhs_state, pending, product_level(lhs_state, rhs_state)); }
		return it->second;
	}

	State sink(const Level level) {
		if (sinks_[level] == Limits::max_state) {
			sinks_[level] = result_.add_state_with_level(level);
			pairs_.push_back(Pair{Limits::max_state, Limits::max_state, Pending::Nothing});
			result_.final.insert(sinks_[level]);
		}
		return sinks_[level];
	}

	void add(const Interval label, const State target) { items_.push_back(Item{label.lo, label.hi, target}); }

	/// Pairs the targets of @p lhs_entry and @p rhs_entry, read by a round from (@p lhs_source, @p rhs_source) that
	///  reads @p label.
	void land(
		const Entry& lhs_entry,
		const Entry& rhs_entry,
		const Interval label,
		const State lhs_source,
		const State rhs_source
	) {
		const Level lhs_source_level{lhs_.levels[lhs_source]};
		const Level rhs_source_level{rhs_.levels[rhs_source]};
		for (const State lhs_target : lhs_entry.targets) {
			const Level lhs_level{lhs_.levels[lhs_target]};
			if (lhs_level != 0 && lhs_level <= rhs_source_level) { continue; }
			for (const State rhs_target : rhs_entry.targets) {
				const Level rhs_level{rhs_.levels[rhs_target]};
				if (rhs_level != 0 && rhs_level <= lhs_source_level) { continue; }
				if (lhs_level == rhs_level) {
					add(label, plain_state(lhs_target, rhs_target));
					continue;
				}
				if (!repeat_) {
					add(label, label.is_epsilon() ? pending_state(lhs_target, rhs_target, Pending::Epsilon)
												  : plain_state(lhs_target, rhs_target));
					continue;
				}
				const bool lhs_waits{rhs_level != 0 && (rhs_level < lhs_level || lhs_level == 0)};
				const State lhs_state{lhs_waits ? lhs_source : lhs_target};
				const State rhs_state{lhs_waits ? rhs_target : rhs_source};
				const Entry& waiting_entry{lhs_waits ? lhs_entry : rhs_entry};
				if (is_dont_care(waiting_entry)) {
					add(label, pending_state(lhs_state, rhs_state, Pending::DontCare));
				} else if (waiting_entry.interval().is_epsilon()) {
					add(label, pending_state(lhs_state, rhs_state, Pending::Epsilon));
				} else {
					region(lhs_state, rhs_state, label);
				}
			}
		}
	}

	/// Continues a region at the pending pair (@p lhs_state, @p rhs_state), which has read one symbol of the ordinary
	///  @p symbols on every level so far.
	void region(const State lhs_state, const State rhs_state, const Interval symbols) {
		if (final_condition_(lhs_state, rhs_state)) {
			add(symbols, sink(std::max(lhs_.levels[lhs_state], rhs_.levels[rhs_state])));
		}
		const IntervalPost& lhs_post{lhs_.delta[lhs_state]};
		const IntervalPost& rhs_post{rhs_.delta[rhs_state]};
		const std::span<const Entry> lhs_entries{overlapping(lhs_post, symbols)};
		const std::span<const Entry> rhs_entries{overlapping(rhs_post, symbols)};
		for_each_overlap(lhs_entries, rhs_entries, symbols, [&](const Interval label, const Entry& a, const Entry& b) {
			land(a, b, label, lhs_state, rhs_state);
		});
		// One DONT_CARE side matches the symbol of the other side, but two DONT_CAREs do not match a pending symbol.
		if (const Entry* const dont_care{special_entry(lhs_post, DONT_CARE)}) {
			for (const Entry& b : rhs_entries) { land(*dont_care, b, clip(b, symbols), lhs_state, rhs_state); }
		}
		if (const Entry* const dont_care{special_entry(rhs_post, DONT_CARE)}) {
			for (const Entry& a : lhs_entries) { land(a, *dont_care, clip(a, symbols), lhs_state, rhs_state); }
		}
	}

	/// Without DONT_CARE, EPSILON and jumps, the post is the list of overlaps with sorted, deduplicated targets, in
	///  increasing order. Anything else returns false and the caller collects the transitions as items instead; pairs
	///  created here are the same ones that path creates.
	bool try_direct_round(const State lhs_state, const State rhs_state) {
		if (!repeat_ && lhs_.levels[lhs_state] != rhs_.levels[rhs_state]) { return false; }
		const IntervalPost& lhs_post{lhs_.delta[lhs_state]};
		const IntervalPost& rhs_post{rhs_.delta[rhs_state]};
		if (!lhs_post.empty() && lhs_post.entries().back().lo >= DONT_CARE) { return false; }
		if (!rhs_post.empty() && rhs_post.entries().back().lo >= DONT_CARE) { return false; }
		direct_post_.clear();
		bool succeeded{true};
		for_each_overlap(
			lhs_post.entries(), rhs_post.entries(), ALL_SYMBOLS,
			[&](const Interval label, const Entry& a, const Entry& b) {
				if (!succeeded) { return; }
				targets_.clear();
				for (const State lhs_target : a.targets) {
					for (const State rhs_target : b.targets) {
						if (repeat_ && lhs_.levels[lhs_target] != rhs_.levels[rhs_target]) {
							succeeded = false;
							return;
						}
						targets_.push_back(plain_state(lhs_target, rhs_target));
					}
				}
				targets_.sort_and_rmdupl();
				direct_post_.append(label, Targets{targets_});
			}
		);
		return succeeded;
	}

	void plain_round(const State lhs_state, const State rhs_state) {
		const IntervalPost& lhs_post{lhs_.delta[lhs_state]};
		const IntervalPost& rhs_post{rhs_.delta[rhs_state]};
		for_each_overlap(
			lhs_post.entries(), rhs_post.entries(), ALL_SYMBOLS,
			[&](const Interval label, const Entry& a, const Entry& b) { land(a, b, label, lhs_state, rhs_state); }
		);
		const bool spans_round{
			lhs_.levels[lhs_state] == 0 && rhs_.levels[rhs_state] == 0 && lhs_.levels.num_of_levels > 1
		};
		if (!spans_round) {
			if (const Entry* const epsilon{special_entry(lhs_post, EPSILON)}) {
				for (const State target : epsilon->targets) {
					if (lhs_.levels[target] == rhs_.levels[rhs_state]) {
						add(Interval{EPSILON}, plain_state(target, rhs_state));
					}
				}
			}
			if (const Entry* const epsilon{special_entry(rhs_post, EPSILON)}) {
				for (const State target : epsilon->targets) {
					if (rhs_.levels[target] == lhs_.levels[lhs_state]) {
						add(Interval{EPSILON}, plain_state(lhs_state, target));
					}
				}
			}
		}
		if (const Entry* const dont_care{special_entry(lhs_post, DONT_CARE)}) {
			for (const Entry& b : rhs_post) {
				if (!b.interval().is_epsilon()) { land(*dont_care, b, b.interval(), lhs_state, rhs_state); }
			}
		}
		if (const Entry* const dont_care{special_entry(rhs_post, DONT_CARE)}) {
			for (const Entry& a : lhs_post) {
				if (!a.interval().is_epsilon()) { land(a, *dont_care, a.interval(), lhs_state, rhs_state); }
			}
		}
	}

	/// The waiting side, on the lower level, is bound to its DONT_CARE jump; the other side reads anything else.
	void dont_care_round(const State lhs_state, const State rhs_state) {
		const IntervalPost& lhs_post{lhs_.delta[lhs_state]};
		const IntervalPost& rhs_post{rhs_.delta[rhs_state]};
		if (lhs_.levels[lhs_state] < rhs_.levels[rhs_state]) {
			const Entry* const dont_care{special_entry(lhs_post, DONT_CARE)};
			if (dont_care == nullptr) { return; }
			for (const Entry& b : rhs_post) {
				if (!b.interval().is_epsilon()) { land(*dont_care, b, b.interval(), lhs_state, rhs_state); }
			}
		} else {
			const Entry* const dont_care{special_entry(rhs_post, DONT_CARE)};
			if (dont_care == nullptr) { return; }
			for (const Entry& a : lhs_post) {
				if (!a.interval().is_epsilon()) { land(a, *dont_care, a.interval(), lhs_state, rhs_state); }
			}
		}
	}

	/// The waiting side is bound to its EPSILON jump, and DONT_CARE does not match EPSILON: both sides read EPSILON.
	void epsilon_round(const State lhs_state, const State rhs_state) {
		const Entry* const lhs_epsilon{special_entry(lhs_.delta[lhs_state], EPSILON)};
		const Entry* const rhs_epsilon{special_entry(rhs_.delta[rhs_state], EPSILON)};
		if (lhs_epsilon != nullptr && rhs_epsilon != nullptr) {
			land(*lhs_epsilon, *rhs_epsilon, Interval{EPSILON}, lhs_state, rhs_state);
		}
	}

	/// The less advanced side moves alone, matching the waiting side's padding.
	void append_round(const Pair pair) {
		const auto round_position = [&](const Level level) -> size_t {
			return level == 0 ? lhs_.levels.num_of_levels : level;
		};
		const size_t lhs_position{round_position(lhs_.levels[pair.lhs])};
		const size_t rhs_position{round_position(rhs_.levels[pair.rhs])};
		const bool lhs_moves{lhs_position < rhs_position};
		const NftIntv& moving{lhs_moves ? lhs_ : rhs_};
		const IntervalPost& post{moving.delta[lhs_moves ? pair.lhs : pair.rhs]};
		const size_t waiting_position{lhs_moves ? rhs_position : lhs_position};
		const auto add_entry = [&](const Entry& entry) {
			for (const State target : entry.targets) {
				const State lhs_target{lhs_moves ? target : pair.lhs};
				const State rhs_target{lhs_moves ? pair.rhs : target};
				const bool pending{
					pair.pending == Pending::Epsilon && round_position(moving.levels[target]) != waiting_position
				};
				add(entry.interval(), pending ? pending_state(lhs_target, rhs_target, Pending::Epsilon)
											  : plain_state(lhs_target, rhs_target));
			}
		};
		if (pair.pending == Pending::Epsilon) {
			if (const Entry* const epsilon{special_entry(post, EPSILON)}) { add_entry(*epsilon); }
		} else {
			for (const Entry& entry : post) {
				if (!entry.interval().is_epsilon()) { add_entry(entry); }
			}
		}
	}

	/// Moves @c items_ into the post of @p source.
	void build_post(const State source) {
		if (items_.empty()) { return; }
		// The overlaps of a plain round arrive in increasing order, each with its targets; anything else is cut into
		//  pieces between all interval bounds first.
		bool ordered{true};
		for (size_t i{1}; i < items_.size() && ordered; ++i) {
			const Item& previous{items_[i - 1]};
			const Item& item{items_[i]};
			ordered = (item.lo == previous.lo && item.hi == previous.hi) || item.lo > previous.hi;
		}
		if (!ordered) { cut_into_pieces(); }
		IntervalPost post{};
		for (auto group{items_.begin()}; group != items_.end();) {
			const auto group_end{std::find_if(group, items_.end(), [&](const Item& item) {
				return item.lo != group->lo;
			})};
			std::sort(group, group_end, [](const Item& a, const Item& b) { return a.target < b.target; });
			Targets targets{};
			targets.reserve(static_cast<size_t>(group_end - group));
			for (auto item{group}; item != group_end; ++item) {
				if (targets.empty() || targets.back() != item->target) { targets.push_back(item->target); }
			}
			post.append(Interval{group->lo, group->hi}, std::move(targets));
			group = group_end;
		}
		result_.delta.mutable_post(source) = std::move(post);
		items_.clear();
	}

	/// Replaces @c items_ by their pieces between consecutive interval bounds, sorted by symbol.
	void cut_into_pieces() {
		bounds_.clear();
		for (const Item& item : items_) {
			bounds_.push_back(item.lo);
			bounds_.push_back(uint64_t{item.hi} + 1);
		}
		std::ranges::sort(bounds_);
		bounds_.erase(std::unique(bounds_.begin(), bounds_.end()), bounds_.end());
		pieces_.clear();
		for (const Item& item : items_) {
			for (auto bound{std::ranges::lower_bound(bounds_, uint64_t{item.lo})}; *bound <= item.hi; ++bound) {
				pieces_.push_back(
					Item{static_cast<Symbol>(*bound), static_cast<Symbol>(*std::next(bound) - 1), item.target}
				);
			}
		}
		std::ranges::sort(pieces_, {}, &Item::lo);
		std::swap(items_, pieces_);
	}

	const NftIntv& lhs_;
	const NftIntv& rhs_;
	const std::function<bool(State, State)>& final_condition_;
	ProductMap* const product_map_;
	const bool repeat_;
	NftIntv result_;
	mata::utils::TwoDimensionalMap<State, false> plain_states_;
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> dont_care_states_{};
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> epsilon_states_{};
	/// The final sink of each level, or @c Limits::max_state.
	std::vector<State> sinks_;
	std::vector<Pair> pairs_{};
	std::vector<State> worklist_{};
	IntervalPost direct_post_{};
	Targets targets_{};
	std::vector<Item> items_{};
	std::vector<Item> pieces_{};
	std::vector<uint64_t> bounds_{};
};

} // namespace

NftIntv intersection(
	const NftIntv& lhs,
	const NftIntv& rhs,
	ProductMap* const prod_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	if (lhs.levels.num_of_levels != rhs.levels.num_of_levels) {
		throw std::invalid_argument{
			"Cannot intersect NFTs with different numbers of levels: " + std::to_string(lhs.levels.num_of_levels) +
			" != " + std::to_string(rhs.levels.num_of_levels) + "."
		};
	}
	if (lhs.final.empty() || lhs.initial.empty() || rhs.initial.empty() || rhs.final.empty()) {
		return NftIntv::with_levels(lhs.levels.num_of_levels);
	}
	const auto both_final{[&](const State lhs_state, const State rhs_state) {
		return lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state);
	}};
	return algorithms::product(lhs, rhs, both_final, prod_map, jump_mode, lhs_first_aux_state, rhs_first_aux_state);
}

NftIntv algorithms::product(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	ProductMap* const product_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	MATA_ASSERT(lhs.levels.num_of_levels == rhs.levels.num_of_levels);
	if (lhs_first_aux_state != Limits::max_state || rhs_first_aux_state != Limits::max_state) {
		// Pairs of auxiliary states are skipped per state, not per region: keep the exact widened construction.
		return NftIntv::from_nft(
			nft::algorithms::product(
				lhs.to_nft(), rhs.to_nft(), final_condition, product_map, jump_mode, lhs_first_aux_state,
				rhs_first_aux_state
			)
		);
	}
	return Product{lhs, rhs, final_condition, product_map, jump_mode}.run();
}

} // namespace mata::nftintv
