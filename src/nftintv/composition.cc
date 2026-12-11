/** @file
 * @brief Native composition: the no-jump fast engine, the identity-jump product, and exact widening elsewhere.
 *
 * A narrowed RepeatSymbol interval pending in a jump belongs in the joint-configuration identity. The fast engine
 * deliberately does not handle such pending intervals. Operands of one or two levels whose jumps are two-level
 * identities use the identity-jump product instead, which never separates a jump from its copy; other jumped
 * operands, and all general composition entry points, keep the widened construction.
 */

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/two-dimensional-map.hh"
#include "mata/utils/utils.hh"

#include <algorithm>
#include <array>
#include <cstdint>
#include <deque>
#include <format>
#include <map>
#include <optional>
#include <queue>
#include <stdexcept>
#include <string_view>
#include <tuple>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mata::nftintv {
namespace {

using Entry = IntervalPost::Entry;
using mata::nfaintv::IntervalPostBuilder;
using mata::utils::OrdVector;
using mata::utils::SparseSet;
using mata::utils::TwoDimensionalMap;

size_t count_result_levels(
	const NftIntv& lhs, const NftIntv& rhs, const size_t num_of_sync_levels, const bool project_out_sync_levels
) {
	const size_t removed{num_of_sync_levels * (project_out_sync_levels ? 2 : 1)};
	const size_t kept{lhs.levels.num_of_levels + rhs.levels.num_of_levels};
	return kept > removed ? kept - removed : 0;
}

void check_sync_level_in_range(
	const std::string_view caller, const std::string_view side, const NftIntv& aut, const Level level
) {
	if (level >= aut.levels.num_of_levels) {
		throw std::invalid_argument(
			std::format(
				"{}: synchronization level {} is out of range for the {} NFT with {} levels.", caller, level, side,
				aut.levels.num_of_levels
			)
		);
	}
}

void check_result_num_of_levels(
	const std::string_view caller,
	const NftIntv& lhs,
	const NftIntv& rhs,
	const size_t num_of_sync_levels,
	const bool project_out_sync_levels
) {
	if (count_result_levels(lhs, rhs, num_of_sync_levels, project_out_sync_levels) == 0) {
		throw std::invalid_argument(
			std::format(
				"{}: composing {} and {} levels on {} synchronization level(s){} leaves no levels.", caller,
				lhs.levels.num_of_levels, rhs.levels.num_of_levels, num_of_sync_levels,
				project_out_sync_levels ? " projected out" : ""
			)
		);
	}
}

void check_sync_levels(
	const std::string_view caller, const std::string_view side, const NftIntv& aut, const OrdVector<Level>& levels
) {
	if (std::ranges::adjacent_find(levels, std::greater_equal{}) != levels.end()) {
		throw std::invalid_argument(
			std::format("{}: the {} synchronization levels must be strictly increasing.", caller, side)
		);
	}
	check_sync_level_in_range(caller, side, aut, levels.back());
}

void validate_composition_request(
	const std::string_view caller,
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels
) {
	if (lhs_sync_levels.size() != rhs_sync_levels.size() || lhs_sync_levels.empty()) {
		throw std::invalid_argument(
			std::format(
				"{}: requires a non-empty pair of synchronization level vectors of the same size: got sizes {} and {}.",
				caller, lhs_sync_levels.size(), rhs_sync_levels.size()
			)
		);
	}
	check_sync_levels(caller, "lhs", lhs, lhs_sync_levels);
	check_sync_levels(caller, "rhs", rhs, rhs_sync_levels);
	check_result_num_of_levels(caller, lhs, rhs, lhs_sync_levels.size(), project_out_sync_levels);
}

void normalize_fully(NftIntv& result, const JumpMode jump_mode) {
	if (jump_mode == JumpMode::NoJump) { result = remove_epsilon(result); }
	result.trim();
	result = reduce(result);
}

enum class SynchronizationType : uint8_t {
	Undefined = 0b0000'0000,
	OnlyOnSymbol = 0b0000'0001,
	OnlyOnEpsilon = 0b0000'0010,
	OnEpsilonAndSymbol = 0b0000'0011,
	UnderComputation = 0b0000'0100,
};
SynchronizationType operator|(const SynchronizationType lhs, const SynchronizationType rhs) {
	return static_cast<SynchronizationType>(static_cast<uint8_t>(lhs) | static_cast<uint8_t>(rhs));
}
SynchronizationType& operator|=(SynchronizationType& lhs, const SynchronizationType rhs) {
	lhs = lhs | rhs;
	return lhs;
}
bool exist_intersection(const SynchronizationType lhs, const SynchronizationType rhs) {
	return (static_cast<uint8_t>(lhs) & static_cast<uint8_t>(rhs)) != 0;
}
bool exist_synchronization(const SynchronizationType lhs, const SynchronizationType rhs) {
	return exist_intersection(lhs, SynchronizationType::OnlyOnSymbol) &&
		   exist_intersection(rhs, SynchronizationType::OnlyOnSymbol);
}

uint64_t synchronization_symbol_bit(const Symbol symbol) {
	if (symbol == DONT_CARE) { return ~uint64_t{0}; }
	return uint64_t{1} << ((static_cast<uint64_t>(symbol) * 0x9E'37'79'B9'7F'4A'7C'15ULL) >> 58);
}
uint64_t synchronization_symbols(const Interval interval) {
	if (interval.lo == DONT_CARE) { return ~uint64_t{0}; }
	if (interval.is_epsilon()) { return 0; }
	// A long interval conservatively claims every hash bucket; no symbol enumeration is needed.
	if (interval.size() > 64) { return ~uint64_t{0}; }
	uint64_t result{0};
	for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
		result |= synchronization_symbol_bit(static_cast<Symbol>(symbol));
	}
	return result;
}

enum class EpsilonFilterMode : uint8_t { LhsMayMoveAlone = 0, RhsMovedAlone = 1 };
constexpr size_t NUMBER_OF_EPSILON_FILTER_MODES = 2;
enum class EpsilonFilterAction : uint8_t {
	SilentLhsOnlyMove,
	NonSilentLhsOnlyMove,
	SilentRhsOnlyMove,
	NonSilentRhsOnlyMove,
};
std::optional<EpsilonFilterMode> epsilon_filter_step(
	const EpsilonFilterMode mode,
	const EpsilonFilterAction action,
	const bool lhs_has_a_silent_lhs_only_move,
	const bool lhs_gets_stuck_without_moving
) {
	if (action == EpsilonFilterAction::NonSilentLhsOnlyMove || action == EpsilonFilterAction::NonSilentRhsOnlyMove) {
		return EpsilonFilterMode::LhsMayMoveAlone;
	}
	if (action == EpsilonFilterAction::SilentLhsOnlyMove) {
		if (mode == EpsilonFilterMode::RhsMovedAlone) { return std::nullopt; }
		return EpsilonFilterMode::LhsMayMoveAlone;
	}
	if (mode == EpsilonFilterMode::RhsMovedAlone) { return EpsilonFilterMode::RhsMovedAlone; }
	if (lhs_gets_stuck_without_moving) { return std::nullopt; }
	return lhs_has_a_silent_lhs_only_move ? EpsilonFilterMode::RhsMovedAlone : EpsilonFilterMode::LhsMayMoveAlone;
}

template <typename OnViolation> bool has_no_jump_shape(const NftIntv& aut, OnViolation&& on_violation) {
	const size_t num_of_levels{aut.levels.num_of_levels};
	for (State source{0}; source < aut.num_of_states(); ++source) {
		const Level source_level{aut.levels[source]};
		const auto next_level{static_cast<Level>((source_level + 1) % num_of_levels)};
		for (const Entry& entry : aut.delta[source]) {
			for (const State target : entry.targets) {
				const Level target_level{aut.levels[target]};
				if (target_level != next_level &&
					!(entry.interval().is_epsilon() && source_level == 0 && target_level == 0)) {
					on_violation(source, entry.interval(), target);
					return false;
				}
			}
		}
	}
	return true;
}

bool reads_jump_mode_alike(const NftIntv& aut, const JumpMode jump_mode) {
	const bool allows_fast_epsilon{aut.levels.num_of_levels > 1 && jump_mode != JumpMode::AppendDontCares};
	for (State state{0}; state < aut.num_of_states(); ++state) {
		const IntervalPost& post{aut.delta[state]};
		for (auto it{post.end()}; it != post.begin() && std::prev(it)->lo >= DONT_CARE; --it) {
			if (std::prev(it)->lo == DONT_CARE || !allows_fast_epsilon) { return false; }
		}
	}
	return has_no_jump_shape(aut, [](State, Interval, State) {});
}

bool native_fast_worthwhile(const NftIntv& lhs, const NftIntv& rhs) {
	// Per-symbol posts make the interval engine's extra construction cost dominate. Use it when intervals at
	// least halve the number of stored (label, target) pairs; explicit compose_fast() remains available in either case.
	long double entries{0};
	long double widened{0};
	for (const NftIntv* const aut : {&lhs, &rhs}) {
		for (State source{0}; source < aut->num_of_states(); ++source) {
			for (const Entry& entry : aut->delta[source]) {
				const auto target_count = static_cast<long double>(entry.targets.size());
				entries = entries + target_count;
				widened = widened + static_cast<long double>(entry.interval().size()) * target_count;
			}
		}
	}
	return entries > 0 && widened >= 2 * entries;
}

#include "composition-fast.hh"

Level level_of(const NftIntv& aut, const State state) {
	return state < aut.levels.size() ? aut.levels[state] : DEFAULT_LEVEL;
}

/// One level without DONT_CARE, or two levels whose only transitions besides level 0 to 1 and 1 to 0 are jumps from
///  level 0 to level 0 (a RepeatSymbol identity, or a whole-round EPSILON) and also without DONT_CARE.
bool has_identity_jump_shape(const NftIntv& aut) {
	const size_t num_of_levels{aut.levels.num_of_levels};
	if (num_of_levels != 1 && num_of_levels != 2) { return false; }
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		const Level source_level{level_of(aut, source)};
		if (source_level >= num_of_levels) { return false; }
		for (const Entry& entry : aut.delta[source]) {
			if (entry.lo >= DONT_CARE && entry.lo != EPSILON) { return false; }
			for (const State target : entry.targets) {
				const Level target_level{level_of(aut, target)};
				if (target_level >= num_of_levels || (source_level == 1 && target_level == 1)) { return false; }
			}
		}
	}
	return true;
}

/// Has the two-level @p aut a jump over ordinary symbols?
bool has_symbol_jump(const NftIntv& aut) {
	if (aut.levels.num_of_levels != 2) { return false; }
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		if (level_of(aut, source) != 0) { continue; }
		for (const Entry& entry : aut.delta[source]) {
			if (entry.interval().is_epsilon()) { continue; }
			if (std::ranges::any_of(entry.targets, [&](const State target) { return level_of(aut, target) == 0; })) {
				return true;
			}
		}
	}
	return false;
}

/// Calls @p on_overlap(overlap, entry) for every entry of @p post overlapping @p interval.
template <typename OnOverlap>
void for_each_overlap(const Interval interval, const IntervalPost& post, OnOverlap&& on_overlap) {
	const auto entries{post.entries()};
	auto entry{std::ranges::lower_bound(entries, interval.lo, {}, &Entry::hi)};
	for (; entry != entries.end() && entry->lo <= interval.hi; ++entry) {
		on_overlap(Interval{std::max(entry->lo, interval.lo), std::min(entry->hi, interval.hi)}, *entry);
	}
}

/// Calls @p on_overlap(overlap, lhs_entry, rhs_entry) for every pair of overlapping entries of the two posts.
template <typename OnOverlap>
void for_each_overlap(const IntervalPost& lhs, const IntervalPost& rhs, OnOverlap&& on_overlap) {
	auto lhs_entry{lhs.begin()};
	auto rhs_entry{rhs.begin()};
	while (lhs_entry != lhs.end() && rhs_entry != rhs.end()) {
		const Symbol lo{std::max(lhs_entry->lo, rhs_entry->lo)};
		const Symbol hi{std::min(lhs_entry->hi, rhs_entry->hi)};
		if (lo <= hi) { on_overlap(Interval{lo, hi}, *lhs_entry, *rhs_entry); }
		if (lhs_entry->hi < rhs_entry->hi) {
			++lhs_entry;
		} else {
			++rhs_entry;
		}
	}
}

/**
 * @brief The composition of operands of one or two levels whose jumps are two-level identities, on one
 *  synchronization level read first by the rhs, without enumerating the symbols of any interval.
 *
 * It builds the tuples @c mata::nft::compose() builds through its general composition on the widened operands: a round
 * of the result pairs a round of each operand, or a round of one operand with the other idling on EPSILON on all its
 * levels (never both idling), whose synchronization labels are equal; EPSILON equals only EPSILON. A two-level
 * operand reads its round as an edge to a level-1 mid state and an edge back, or as a jump `[a,b]`, which reads one
 * `x` in `[a,b]` on both levels; a whole-round EPSILON jump reads EPSILON on both. A one-level operand has no free
 * level. Every round is one of:
 *
 * | shape (result levels)    | lhs round        | rhs round        | result round, sync overlap `I`                 |
 * | ------------------------ | ---------------- | ---------------- | ---------------------------------------------- |
 * | Chain (lf, [s], rf)      | edges (f, s)     | edges (s', r)    | edges (f, [I], r)                              |
 * |                          | jump x           | edges (s', r)    | jump `I` over (lf, s), then edge r; kept: I, r |
 * |                          | edges (f, s)     | jump x           | edge f, then jump `I` over (s, rf)             |
 * |                          | jump x           | jump x           | jump `I` over all levels                       |
 * | Parallel ([s], lf, rf)   | edges (s, f)     | edges (s', r)    | edges ([I], f, r)                              |
 * |                          | jump x           | edges (s', r)    | jump `I` over (s, lf), then edge r; kept: I, r |
 * |                          | edges (s, f)     | jump x           | projected: edges (f, I); kept: x on s and rf   |
 * |                          | jump x           | jump x           | jump `I` over all levels                       |
 *
 * where "kept: ..." gives the projected result when it differs. A jump is never separated from its copy unless the
 * copy is projected out, and the projected synchronization only constrains `x` to `I`, so no result state remembers
 * a symbol. The kept Parallel rhs jump against lhs edges, `(x, f, x)`, has its copies on non-adjacent levels and no
 * jump to represent it: @c compose_identity_jumps() leaves it to the widened composition. A one-level operand reads
 * its round as an edge to a level-0 state; a projected result of one level is built kept and then projected.
 *
 * Result states, each reached by every path leading to it, so that its rounds read independently of its history:
 * `Top(q, p)` at level 0; Chain `LhsMid(m, p)`, the lhs at its mid state `m`; `RhsMid(q', n)`, the lhs done at `q'`
 * and the rhs at its mid state `n`; Parallel `BothMid(m, n)`; and projected Parallel `Pending(q', p', I)`, both done
 * but for the rhs jump copy over `I`. Virtual mid states stand for idling and EPSILON jumps: they read EPSILON to
 * one state.
 */
class IdentityJumpComposer {
  public:
	/// Chain: the lhs reads its free level before the synchronization; Parallel: after it. The rhs reads it first.
	enum class Shape : uint8_t { Chain, Parallel };

	/// @pre Chain has a two-level lhs, Parallel a two-level rhs. A projected result has two levels.
	IdentityJumpComposer(const NftIntv& lhs, const NftIntv& rhs, const Shape shape, const bool project_out)
		: lhs_{lhs},
		  rhs_{rhs},
		  shape_{shape},
		  project_out_{project_out},
		  lhs_free_{lhs.levels.num_of_levels == 2},
		  rhs_free_{rhs.levels.num_of_levels == 2},
		  num_of_lhs_states_{static_cast<State>(lhs.num_of_states())},
		  num_of_rhs_states_{static_cast<State>(rhs.num_of_states())},
		  num_of_levels_{size_t{lhs_free_} + size_t{rhs_free_} + (project_out ? 0 : 1)} {
		MATA_ASSERT(shape == Shape::Chain ? lhs_free_ : rhs_free_);
		MATA_ASSERT(!project_out || num_of_levels_ == 2);
	}

	NftIntv run() {
		for (const State lhs_root : lhs_.initial) {
			for (const State rhs_root : rhs_.initial) { initial_.insert(top(lhs_root, rhs_root)); }
		}
		while (!worklist_.empty()) {
			const State source{worklist_.back()};
			worklist_.pop_back();
			expand(source);
		}
		Delta delta{nodes_.size()};
		IntervalPostBuilder builder{};
		for (State source{0}; source < posts_.size(); ++source) {
			for (const auto& [label, target] : posts_[source]) { builder.add(label, target); }
			delta.mutable_post(source) = builder.build();
		}
		std::vector<Level> levels{};
		levels.reserve(nodes_.size());
		for (const Node& node : nodes_) { levels.push_back(level_of_kind(node.kind)); }
		return NftIntv::with_levels(
			Levels{num_of_levels_, std::move(levels)}, std::move(delta), std::move(initial_), std::move(final_)
		);
	}

  private:
	enum class Kind : uint8_t { Top, LhsMid, RhsMid, BothMid, Pending };
	struct Node {
		Kind kind;
		State first;
		State second;
		Interval pending;
	};
	using PairMap = std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>;

	Level level_of_kind(const Kind kind) const {
		switch (kind) {
			case Kind::Top:
				return 0;
			case Kind::LhsMid:
			case Kind::BothMid:
				return 1;
			default:
				return static_cast<Level>(num_of_levels_ - 1);
		}
	}

	State state_for(const Kind kind, const State first, const State second, const Interval pending, State& slot) {
		slot = static_cast<State>(nodes_.size());
		nodes_.push_back({kind, first, second, pending});
		posts_.emplace_back();
		worklist_.push_back(slot);
		return slot;
	}
	State state(const Kind kind, const State first, const State second) {
		const auto [it, inserted]{maps_[static_cast<size_t>(kind)].try_emplace({first, second}, 0)};
		if (!inserted) { return it->second; }
		return state_for(kind, first, second, {}, it->second);
	}
	State top(const State q, const State p) {
		const auto [it, inserted]{maps_[static_cast<size_t>(Kind::Top)].try_emplace({q, p}, 0)};
		if (!inserted) { return it->second; }
		const State result{state_for(Kind::Top, q, p, {}, it->second)};
		if (lhs_.final.contains(q) && rhs_.final.contains(p)) { final_.insert(result); }
		return result;
	}
	State pending(const State q, const State p, const Interval interval) {
		const auto [it, inserted]{pending_.try_emplace({q, p, interval.lo, interval.hi}, 0)};
		if (!inserted) { return it->second; }
		return state_for(Kind::Pending, q, p, interval, it->second);
	}

	void add(const State source, const Interval label, const State target) {
		posts_[source].emplace_back(label, target);
	}

	// Virtual mid states: an lhs mid `lhs_states + q` and an rhs mid `rhs_states + p` read EPSILON to q and p. A Chain
	//  lhs mid from `2 * lhs_states` on is an EPSILON jump, which may meet an idling rhs, unlike an idling lhs.
	State lhs_virtual_target(const State mid) const {
		return mid >= 2 * num_of_lhs_states_ ? mid - 2 * num_of_lhs_states_ : mid - num_of_lhs_states_;
	}
	template <typename OnEdge> void for_each_lhs_second(const State mid, OnEdge&& on_edge) const {
		if (mid >= num_of_lhs_states_) { return on_edge(Interval{EPSILON}, lhs_virtual_target(mid)); }
		for (const Entry& entry : lhs_.delta[mid]) {
			for (const State target : entry.targets) { on_edge(entry.interval(), target); }
		}
	}
	template <typename OnEdge> void for_each_rhs_second(const State mid, OnEdge&& on_edge) const {
		if (mid >= num_of_rhs_states_) { return on_edge(Interval{EPSILON}, mid - num_of_rhs_states_); }
		for (const Entry& entry : rhs_.delta[mid]) {
			for (const State target : entry.targets) { on_edge(entry.interval(), target); }
		}
	}

	void expand(const State source) {
		const Node node{nodes_[source]};
		switch (node.kind) {
			case Kind::Top:
				if (shape_ == Shape::Chain) {
					expand_chain_top(source, node.first, node.second);
				} else {
					expand_parallel_top(source, node.first, node.second);
				}
				break;
			case Kind::LhsMid:
				expand_lhs_mid(source, node.first, node.second);
				break;
			case Kind::RhsMid:
				for_each_rhs_second(node.second, [&](const Interval label, const State target) {
					add(source, label, top(node.first, target));
				});
				break;
			case Kind::BothMid:
				for_each_lhs_second(node.first, [&](const Interval label, const State target) {
					add(source, label, state(Kind::RhsMid, target, node.second));
				});
				break;
			case Kind::Pending:
				add(source, node.pending, top(node.first, node.second));
				break;
		}
	}

	void expand_chain_top(const State source, const State q, const State p) {
		const IntervalPost& rhs_post{rhs_.delta[p]};
		for (const Entry& entry : lhs_.delta[q]) {
			for (const State target : entry.targets) {
				if (level_of(lhs_, target) == 1) {
					add(source, entry.interval(), state(Kind::LhsMid, target, p));
				} else if (entry.interval().is_epsilon()) {
					add(source, entry.interval(), state(Kind::LhsMid, 2 * num_of_lhs_states_ + target, p));
				} else {
					// The jump symbol is the lf symbol and the synchronization one: `I` becomes a jump over both.
					for_each_overlap(entry.interval(), rhs_post, [&](const Interval overlap, const Entry& rhs_entry) {
						for (const State rhs_target : rhs_entry.targets) {
							if (rhs_free_ && level_of(rhs_, rhs_target) == 1) {
								add(source, overlap, state(Kind::RhsMid, target, rhs_target));
							} else {
								add(source, overlap, top(target, rhs_target));
							}
						}
					});
				}
			}
		}
		if (rhs_post.find(EPSILON) != nullptr) {
			add(source, Interval{EPSILON}, state(Kind::LhsMid, num_of_lhs_states_ + q, p));
		}
	}

	void expand_lhs_mid(const State source, const State mid, const State p) {
		const auto synchronize = [&](const Interval overlap, const State lhs_target, const State rhs_target) {
			if (!rhs_free_) { return add(source, overlap, top(lhs_target, rhs_target)); }
			if (level_of(rhs_, rhs_target) == 1) {
				if (!project_out_) { return add(source, overlap, state(Kind::RhsMid, lhs_target, rhs_target)); }
				for_each_rhs_second(rhs_target, [&](const Interval label, const State target) {
					add(source, label, top(lhs_target, target));
				});
			} else if (overlap.is_epsilon()) {
				if (!project_out_) {
					return add(source, overlap, state(Kind::RhsMid, lhs_target, num_of_rhs_states_ + rhs_target));
				}
				add(source, overlap, top(lhs_target, rhs_target));
			} else {
				// The rhs jump symbol is the synchronization one and the rf one: kept, `I` is a jump over both.
				add(source, overlap, top(lhs_target, rhs_target));
			}
		};
		const IntervalPost& rhs_post{rhs_.delta[p]};
		if (mid < num_of_lhs_states_) {
			for_each_overlap(
				lhs_.delta[mid], rhs_post, [&](const Interval overlap, const Entry& lhs_entry, const Entry& rhs_entry) {
					for (const State lhs_target : lhs_entry.targets) {
						for (const State rhs_target : rhs_entry.targets) {
							synchronize(overlap, lhs_target, rhs_target);
						}
					}
				}
			);
		} else if (const Targets* const rhs_targets{rhs_post.find(EPSILON)}; rhs_targets != nullptr) {
			for (const State rhs_target : *rhs_targets) {
				synchronize(Interval{EPSILON}, lhs_virtual_target(mid), rhs_target);
			}
		}
		// The rhs idles with an lhs that reads EPSILON on the synchronization, unless the lhs idles too.
		const auto idle_rhs = [&](const State lhs_target) {
			if (rhs_free_ && !project_out_) {
				return add(source, Interval{EPSILON}, state(Kind::RhsMid, lhs_target, num_of_rhs_states_ + p));
			}
			add(source, Interval{EPSILON}, top(lhs_target, p));
		};
		if (mid < num_of_lhs_states_) {
			if (const Targets* const lhs_targets{lhs_.delta[mid].find(EPSILON)}; lhs_targets != nullptr) {
				for (const State lhs_target : *lhs_targets) { idle_rhs(lhs_target); }
			}
		} else if (mid >= 2 * num_of_lhs_states_) {
			idle_rhs(lhs_virtual_target(mid));
		}
	}

	/// What a Parallel operand does after its synchronization read: goes to a (virtual) mid state, jumps to a level-0
	///  state, or, with one level, is done at a level-0 state.
	enum class After : uint8_t { Mid, Jump, Done };
	std::pair<After, State> lhs_after(const Interval overlap, const State target) const {
		if (!lhs_free_) { return {After::Done, target}; }
		if (level_of(lhs_, target) == 1) { return {After::Mid, target}; }
		if (overlap.is_epsilon()) { return {After::Mid, num_of_lhs_states_ + target}; }
		return {After::Jump, target};
	}
	std::pair<After, State> rhs_after(const Interval overlap, const State target) const {
		if (level_of(rhs_, target) == 1) { return {After::Mid, target}; }
		if (overlap.is_epsilon()) { return {After::Mid, num_of_rhs_states_ + target}; }
		return {After::Jump, target};
	}

	void expand_parallel_top(const State source, const State q, const State p) {
		const auto synchronize = [&](const Interval overlap, const std::pair<After, State> lhs,
									 const std::pair<After, State> rhs) {
			const auto [lhs_after, lhs_state]{lhs};
			const auto [rhs_after, rhs_state]{rhs};
			if (rhs_after == After::Jump) {
				if (lhs_after != After::Mid) { return add(source, overlap, top(lhs_state, rhs_state)); }
				// Kept, `x` would be on the synchronization and rf, around an independent lf.
				MATA_ASSERT(project_out_);
				for_each_lhs_second(lhs_state, [&](const Interval label, const State target) {
					add(source, label, pending(target, rhs_state, overlap));
				});
			} else if (lhs_after != After::Mid) {
				add(source, overlap, state(Kind::RhsMid, lhs_state, rhs_state));
			} else if (!project_out_) {
				add(source, overlap, state(Kind::BothMid, lhs_state, rhs_state));
			} else {
				for_each_lhs_second(lhs_state, [&](const Interval label, const State target) {
					add(source, label, state(Kind::RhsMid, target, rhs_state));
				});
			}
		};
		const IntervalPost& lhs_post{lhs_.delta[q]};
		const IntervalPost& rhs_post{rhs_.delta[p]};
		for_each_overlap(
			lhs_post, rhs_post, [&](const Interval overlap, const Entry& lhs_entry, const Entry& rhs_entry) {
				for (const State lhs_target : lhs_entry.targets) {
					for (const State rhs_target : rhs_entry.targets) {
						synchronize(overlap, lhs_after(overlap, lhs_target), rhs_after(overlap, rhs_target));
					}
				}
			}
		);
		const Interval epsilon{EPSILON};
		if (const Targets* const rhs_targets{rhs_post.find(EPSILON)}; rhs_targets != nullptr) {
			const std::pair<After, State> idle{
				lhs_free_ ? After::Mid : After::Done, lhs_free_ ? num_of_lhs_states_ + q : q
			};
			for (const State rhs_target : *rhs_targets) { synchronize(epsilon, idle, rhs_after(epsilon, rhs_target)); }
		}
		if (const Targets* const lhs_targets{lhs_post.find(EPSILON)}; lhs_targets != nullptr) {
			const std::pair<After, State> idle{After::Mid, num_of_rhs_states_ + p};
			for (const State lhs_target : *lhs_targets) { synchronize(epsilon, lhs_after(epsilon, lhs_target), idle); }
		}
	}

	const NftIntv& lhs_;
	const NftIntv& rhs_;
	const Shape shape_;
	const bool project_out_;
	const bool lhs_free_;
	const bool rhs_free_;
	const State num_of_lhs_states_;
	const State num_of_rhs_states_;
	const size_t num_of_levels_;

	std::vector<Node> nodes_{};
	std::vector<std::vector<std::pair<Interval, State>>> posts_{};
	std::vector<State> worklist_{};
	std::array<PairMap, 5> maps_{};
	std::map<std::tuple<State, State, Symbol, Symbol>, State> pending_{};
	SparseSet<State> initial_{};
	SparseSet<State> final_{};
};

} // namespace

std::optional<NftIntv> algorithms::compose_identity_jumps(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	check_sync_level_in_range("compose_identity_jumps", "lhs", lhs, lhs_sync_level);
	check_sync_level_in_range("compose_identity_jumps", "rhs", rhs, rhs_sync_level);
	check_result_num_of_levels("compose_identity_jumps", lhs, rhs, 1, project_out_sync_levels);
	// Without symbol jumps, mata::nft::compose() uses its fast composition, whose tuples this product need not repeat.
	if (!has_identity_jump_shape(lhs) || !has_identity_jump_shape(rhs) ||
		!(has_symbol_jump(lhs) || has_symbol_jump(rhs))) {
		return std::nullopt;
	}
	using Shape = IdentityJumpComposer::Shape;
	const bool lhs_free{lhs.levels.num_of_levels == 2};
	const bool rhs_free{rhs.levels.num_of_levels == 2};
	// Swapping the operands keeps the order of the result levels: the free levels read before the synchronization
	//  come first, those read after it last, and only one operand has either.
	const NftIntv* first{&lhs};
	const NftIntv* second{&rhs};
	Shape shape{Shape::Chain};
	if (lhs_sync_level == 0 && rhs_sync_level == 0) {
		if (!lhs_free && !rhs_free) { return std::nullopt; }
		shape = Shape::Parallel;
		if (!rhs_free) { std::swap(first, second); }
		if (!project_out_sync_levels && first->levels.num_of_levels == 2 && has_symbol_jump(*second)) {
			return std::nullopt;
		}
	} else if (rhs_free && rhs_sync_level == 1 && lhs_sync_level == 0) {
		std::swap(first, second);
	} else if (!lhs_free || lhs_sync_level != 1 || rhs_sync_level != 0) {
		return std::nullopt;
	}
	const bool one_level_result{project_out_sync_levels && !(lhs_free && rhs_free)};
	NftIntv result{IdentityJumpComposer{*first, *second, shape, project_out_sync_levels && !one_level_result}.run()};
	if (one_level_result) {
		// Chain keeps (lf, s) and Parallel (s, rf).
		result = project_out(result, shape == Shape::Chain ? 1 : 0, JumpMode::RepeatSymbol);
	}
	result.trim();
	if (normalization == CompositionNormalization::Full) { normalize_fully(result, JumpMode::RepeatSymbol); }
	return result;
}

std::optional<NftIntv> algorithms::compose_general_direct(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	std::optional<mata::nft::Nft> result{nft::algorithms::compose_general_direct(
		lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	)};
	if (!result.has_value()) { return std::nullopt; }
	return NftIntv::from_nft(*result);
}

NftIntv algorithms::compose_general(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return NftIntv::from_nft(
		nft::algorithms::compose_general(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode,
			normalization
		)
	);
}

NftIntv algorithms::compose_fast(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return compose_fast_checked(
		"compose_fast", lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, jump_mode, normalization
	);
}

NftIntv algorithms::compose_fast_no_jump(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	return compose_fast_checked(
		"compose_fast_no_jump", lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, JumpMode::NoJump,
		normalization
	);
}

NftIntv compose(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionMode composition_mode,
	const CompositionNormalization normalization
) {
	validate_composition_request("compose", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels);
	switch (composition_mode) {
		case CompositionMode::FastNoJump:
			if (jump_mode != JumpMode::NoJump) {
				throw std::invalid_argument("FastNoJump composition mode only supports NoJump jump mode.");
			}
			if (lhs_sync_levels.size() != 1 || rhs_sync_levels.size() != 1) {
				throw std::invalid_argument(
					"FastNoJump composition mode only supports a single synchronization level per NFT."
				);
			}
			return algorithms::compose_fast_no_jump(
				lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels, normalization
			);
		case CompositionMode::Auto:
			if (lhs_sync_levels.size() == 1 &&
				(jump_mode == JumpMode::NoJump ||
				 (reads_jump_mode_alike(lhs, jump_mode) && reads_jump_mode_alike(rhs, jump_mode)))) {
				if (native_fast_worthwhile(lhs, rhs)) {
					return algorithms::compose_fast(
						lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels,
						JumpMode::NoJump, normalization
					);
				}
				return NftIntv::from_nft(
					nft::compose(
						lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels,
						jump_mode, composition_mode, normalization
					)
				);
			}
			// The identity-jump product builds what the general composition builds; jump-free operands keep the
			//  fast composition above, as in mata::nft.
			if (lhs_sync_levels.size() == 1 && jump_mode == JumpMode::RepeatSymbol) {
				if (std::optional<NftIntv> result{algorithms::compose_identity_jumps(
						lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels,
						normalization
					)}) {
					return std::move(*result);
				}
			}
			[[fallthrough]];
		case CompositionMode::General:
			return algorithms::compose_general(
				lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
			);
		default:
			throw std::invalid_argument(
				"compose: unsupported composition mode " + std::to_string(static_cast<int>(composition_mode)) + "."
			);
	}
}

} // namespace mata::nftintv
