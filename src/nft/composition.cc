/** @file
 * @brief Composition of two NFTs.
 */

#include <algorithm>
#include <array>
#include <cstdint>
#include <deque>
#include <format>
#include <functional>
#include <iterator>
#include <optional>
#include <queue>
#include <ranges>
#include <stdexcept>
#include <string_view>
#include <type_traits>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/two-dimensional-map.hh"

using namespace mata::utils;

namespace {
using mata::Symbol;
using namespace mata::nft;

/**
 * Enum class for a state flag to indicate which synchronization
 * types (synchronization on epsilon or symbol) can be reached from the state.
 * The synchronization type helps to determine if a state from lhs can
 * at some point in the next levels synchronize with a state from rhs.
 * The following table shows all possible combinations of synchronization types
 * for lhs and rhs states, and whether they can synchronize or if one of them will wait
 * because there is an EPSILON on the synchronization in the other that it
 * could not synchronize with.
 *
 * You can notice that we do not want to synchronize on EPSILONs.
 * This is a part of the optimization to avoid creating redundant EPSILON transitions.
 * For more details, see https://cs.nyu.edu/~mohri/pub/nway.pdf Figure 3.
 *                       ||                   RHS sync type
 *    LHS sync type      ||  OnlyOnSymbol  |  OnlyOnEpsilon  |  OnEpsilonAndSymbol
 * ======================||================|=================|======================
 *                       ||   synchronize  |                 |      synchronize
 *      OnlyOnSymbol     ||                |   wait on LHS   |      wait on LHS
 *                       ||                |                 |
 * ----------------------||----------------|-----------------|----------------------
 *                       ||                |                 |
 *     OnlyOnEpsilon     ||                |   wait on LHS   |      wait on LHS
 *                       ||   wait on RHS  |   wait on RHS   |      wait on RHS
 * ----------------------||----------------|-----------------|----------------------
 *                       ||   synchronize  |                 |      synchronize
 *  OnEpsilonAndSymbol   ||                |   wait on LHS   |      wait on LHS
 *                       ||   wait on RHS  |   wait on RHS   |      wait on RHS
 * =================================================================================
 *
 * A state with the type Undefined neither synchronizes nor makes the other one wait.
 */
enum class SynchronizationType : uint8_t {
	/// No synchronization can be reached from the state: it has passed its synchronization level, or it is on or before
	///  it but cannot reach one (a dead end). Only the level of the state tells the two apart.
	Undefined = 0b0000'0000,
	OnlyOnSymbol = 0b0000'0001, ///< Synchronization on symbol.
	OnlyOnEpsilon = 0b0000'0010, ///< Synchronization on EPSILON.
	OnEpsilonAndSymbol = 0b0000'0011, ///< Synchronization on EPSILON and symbol.
	UnderComputation = 0b0000'0100 ///< The synchronization is being computed (only a helper value).
};
inline SynchronizationType operator|(SynchronizationType lhs, SynchronizationType rhs) {
	return static_cast<SynchronizationType>(static_cast<uint8_t>(lhs) | static_cast<uint8_t>(rhs));
}
inline SynchronizationType& operator|=(SynchronizationType& lhs, SynchronizationType rhs) {
	lhs = lhs | rhs;
	return lhs;
}
inline bool exist_intersection(SynchronizationType lhs, SynchronizationType rhs) {
	return (static_cast<uint8_t>(lhs) & static_cast<uint8_t>(rhs)) != 0;
}
/// Whether a state of each type can reach a synchronization on a symbol, see the table above.
inline bool exist_synchronization(SynchronizationType lhs, SynchronizationType rhs) {
	return exist_intersection(lhs, SynchronizationType::OnlyOnSymbol) &&
		   exist_intersection(rhs, SynchronizationType::OnlyOnSymbol);
}

/// A conservative synchronization symbol signature, with close symbols spread by a multiplicative hash.
uint64_t synchronization_symbol_bit(const Symbol symbol) {
	if (symbol == DONT_CARE) { return ~uint64_t{0}; }
	return uint64_t{1} << ((static_cast<uint64_t>(symbol) * 0x9E'37'79'B9'7F'4A'7C'15ULL) >> 58);
}

/**
 * @brief Filter state of the EPSILON-composition filter of Mohri (https://cs.nyu.edu/~mohri/pub/nway.pdf).
 *
 * The unfiltered composer explores every interleaving of independent one-sided moves of the operands,
 * so n silent EPSILON moves on each side already build n^2 configurations for a relation that is a
 * single tuple. The filter state is a part of the composition key of two zero-level states and keeps
 * only the canonical interleaving, in which every silent LHS-only move comes before any silent
 * RHS-only move. A one-sided move is *silent* if it emits EPSILONs only, i.e., it is a fast EPSILON
 * transition or a whole-round EPSILON move of a one-level NFT. Silent moves of either side commute
 * even on the flattened word of the result: each of them appends the same count of EPSILONs and its
 * availability depends only on its own side's state, so every accepted interleaving has a canonical
 * representative with the very same word, and pruning the rest does not change the language of the
 * result. One-sided moves emitting real symbols (multi-level waiting rounds) do not commute on the
 * flattened word, so they are not reordered: they always stay allowed and reset the filter to
 * LhsMayMoveAlone.
 */
enum class EpsilonFilterMode : uint8_t {
	LhsMayMoveAlone = 0, ///< No silent RHS-only move happened yet; both sides may move alone.
	RhsMovedAlone = 1, ///< A silent RHS-only move happened; silent LHS-only moves are refused.
};
constexpr size_t NUMBER_OF_EPSILON_FILTER_MODES = 2;

/// A one-sided move of a composition step, classified by the EPSILON it does or does not emit.
enum class EpsilonFilterAction : uint8_t {
	SilentLhsOnlyMove, ///< A fast EPSILON of the LHS or a waiting round of a one-level LHS.
	NonSilentLhsOnlyMove, ///< A waiting round of a multi-level LHS.
	SilentRhsOnlyMove, ///< A fast EPSILON of the RHS or a waiting round of a one-level RHS.
	NonSilentRhsOnlyMove, ///< A waiting round of a multi-level RHS.
};

/**
 * @brief Compute the next filter mode for a one-sided move, or refuse the move.
 *
 * @param mode The filter mode of the source configuration.
 * @param action The kind of the one-sided move being taken.
 * @param lhs_has_a_silent_lhs_only_move Whether the LHS state can still move alone silently
 *                                       (a fast EPSILON move of it or a waiting round of a
 *                                       one-level LHS exists).
 * @param lhs_gets_stuck_without_moving Whether every move of the LHS state is a silent LHS-only
 *                                      move and the LHS state is not final, so that the LHS could
 *                                      never move again once the filter refuses its silent moves.
 * @return The filter mode of the target configuration, or std::nullopt if the move is refused.
 */
inline std::optional<EpsilonFilterMode> epsilon_filter_step(
	const EpsilonFilterMode mode,
	const EpsilonFilterAction action,
	const bool lhs_has_a_silent_lhs_only_move,
	const bool lhs_gets_stuck_without_moving
) {
	if (action == EpsilonFilterAction::NonSilentLhsOnlyMove || action == EpsilonFilterAction::NonSilentRhsOnlyMove) {
		// A move emitting real symbols is not reordered; it starts a fresh interleaving.
		return EpsilonFilterMode::LhsMayMoveAlone;
	}
	if (action == EpsilonFilterAction::SilentLhsOnlyMove) {
		// The canonical schedule runs every silent LHS-only move before any silent RHS-only move,
		// so once the RHS has moved alone silently, a silent LHS-only move is refused from this
		// configuration; its canonical counterpart came before the silent RHS-only moves.
		if (mode == EpsilonFilterMode::RhsMovedAlone) { return std::nullopt; }
		return EpsilonFilterMode::LhsMayMoveAlone;
	}
	if (mode == EpsilonFilterMode::RhsMovedAlone) { return EpsilonFilterMode::RhsMovedAlone; }
	if (lhs_gets_stuck_without_moving) {
		// After switching the filter, the LHS could never move again, so the move would be dead.
		return std::nullopt;
	}
	// If the LHS has no silent LHS-only move at all, the two filter modes coincide for it;
	// keep the LhsMayMoveAlone mode instead of splitting the pair by the mode to no effect.
	return lhs_has_a_silent_lhs_only_move ? EpsilonFilterMode::RhsMovedAlone : EpsilonFilterMode::LhsMayMoveAlone;
}

/// Whether @p state has a fast EPSILON transition (an EPSILON transition to another zero-level state)
/// in @p nft; @p state must be a zero-level state itself. @p Operand is an @c Nft or a @c CursorOperand.
template <typename Operand> bool has_fast_epsilon_move(const Operand& nft, const State state) {
	if (nft.levels.num_of_levels == 1) { return false; }
	const auto epsilon_post_it = nft.delta[state].find(EPSILON);
	if (epsilon_post_it == nft.delta[state].end()) { return false; }
	return std::ranges::any_of(epsilon_post_it->targets, [&nft](const State target) {
		return nft.levels[target] == 0;
	});
}

/// Whether every outgoing transition of @p state is a silent LHS-only move, i.e., an EPSILON
/// transition to another zero-level state (a fast EPSILON transition), or any EPSILON transition
/// of a one-level NFT; @p state must be a zero-level state of the LHS. A state with no outgoing
/// transition at all trivially qualifies.
template <typename Operand> bool has_only_silent_lhs_only_moves(const Operand& nft, const State state) {
	const StatePost& state_post = nft.delta[state];
	for (const SymbolPost& symbol_post : state_post) {
		if (symbol_post.symbol != EPSILON) { return false; }
		if (nft.levels.num_of_levels != 1 &&
			std::ranges::any_of(symbol_post.targets, [&nft](const State target) { return nft.levels[target] != 0; })) {
			// An EPSILON on the synchronization level starts a non-silent waiting round of a
			// multi-level NFT, which the filter does not reorder.
			return false;
		}
	}
	return true;
}

/// Whether @p rhs can ever make a silent RHS-only move: a fast EPSILON transition, or a waiting round of a one-level
/// RHS. Only such a move switches the EPSILON-composition filter, so without one the filter keeps every configuration
/// in the LhsMayMoveAlone mode and refuses nothing.
template <typename Operand> bool can_move_alone_silently(const Operand& rhs) {
	if (rhs.levels.num_of_levels == 1) { return true; }
	const size_t num_of_states{rhs.num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		if (rhs.levels[state] == 0 && has_fast_epsilon_move(rhs, state)) { return true; }
	}
	return false;
}

/**
 * @brief An operand of the fast composition that reads its jump transitions without unwinding them.
 *
 * The composer moves one operand at a time through the levels of its round before and after the synchronization
 *  level, which are consecutive levels of the result, so it copies a jump that stays on one side of the
 *  synchronization level as one jump of the result over as many levels. Only a jump that covers the synchronization
 *  level after its first level, or the level after it, needs a place inside it: the operands read the
 *  synchronization level together, and the composer leaves it one level at a time. A place is a state of the NFT or
 *  a cursor of the jumps of a symbol post on one of these two levels, numbered after the states, whatever the length
 *  of the jumps. A cursor reads the symbol of the post under @c JumpMode::RepeatSymbol and DONT_CARE under
 *  @c JumpMode::AppendDontCares; the one on the synchronization level leads to the targets of the jumps that end on
 *  the next level and to the cursor of the next level if a jump ends later, which leads to the later targets in one
 *  jump. A state with such a jump reads a post of its own, in which the cursor replaces the targets of the jumps;
 *  every other state reads its post in the NFT, which is not copied.
 *
 * The composer reads a place through the members it reads an @c Nft by. Under @c JumpMode::RepeatSymbol, an EPSILON
 *  transition between two zero-level states of a multi-level NFT is the fast EPSILON transition the composer reads as a
 *  whole round of EPSILON anyway, so it gets no cursor.
 */
class CursorOperand {
  public:
	/// The posts of the places.
	struct PlacePosts {
		std::vector<const StatePost*> posts{};
		const StatePost& operator[](const State place) const { return *posts[place]; }
	};
	/// The levels of the places.
	struct PlaceLevels {
		std::vector<Level> levels{};
		size_t num_of_levels{0};
		Level operator[](const State place) const { return levels[place]; }
	};

	PlacePosts delta{};
	PlaceLevels levels{};
	const mata::utils::SparseSet<State>& initial;
	const mata::utils::SparseSet<State>& final; ///< No cursor is final: the cursors are numbered after the states.
	const JumpMode jump_mode; ///< The jump mode the operand and the composition result are read in.

	/// @throws std::invalid_argument When a transition of @p nft goes to an earlier level of its round.
	CursorOperand(const Nft& nft, const JumpMode jump_mode, const Level sync_level)
		: initial{nft.initial},
		  final{nft.final},
		  jump_mode{jump_mode} {
		MATA_ASSERT(jump_mode != JumpMode::NoJump);
		const size_t num_of_states{nft.num_of_states()};
		const size_t num_of_levels{nft.levels.num_of_levels};
		levels.num_of_levels = num_of_levels;
		levels.levels.assign(nft.levels.begin(), nft.levels.end());
		levels.levels.resize(num_of_states, 0);
		delta.posts.resize(num_of_states);
		// The level a transition into @p target ends on, num_of_levels for a zero-level target.
		const auto end_of{[&](const State target) -> size_t {
			return levels.levels[target] == 0 ? num_of_levels : levels.levels[target];
		}};
		const auto add_cursor{[&](const Level level, SymbolPost&& symbol_post) {
			const auto cursor{static_cast<State>(levels.levels.size())};
			StatePost& cursor_post{own_posts_.emplace_back()};
			cursor_post.push_back(std::move(symbol_post));
			delta.posts.push_back(&cursor_post);
			levels.levels.push_back(level);
			return cursor;
		}};
		for (State source{0}; source < num_of_states; ++source) {
			const StatePost& state_post{nft.delta[source]};
			delta.posts[source] = &state_post;
			const Level source_level{levels.levels[source]};
			const auto is_jump{[&](const Symbol symbol, const State target) {
				const size_t end{end_of(target)};
				if (end <= source_level) {
					throw std::invalid_argument(
						std::format(
							"compose_fast: the transition {} -{}-> {} goes from level {} back to level {}.", source,
							symbol, target, source_level, end
						)
					);
				}
				return end > source_level + 1u && !(symbol == EPSILON && end == num_of_levels && source_level == 0);
			}};
			// A jump covers the synchronization level after its first level, or starts on it and covers the next one.
			const auto needs_cursor{[&](const Symbol symbol, const State target) {
				return is_jump(symbol, target) && source_level <= sync_level && end_of(target) > sync_level;
			}};
			bool needs_own_post{false};
			for (const SymbolPost& symbol_post : state_post) {
				for (const State target : symbol_post.targets) {
					if (!is_jump(symbol_post.symbol, target)) { continue; }
					has_jumps_ = true;
					jumps_after_sync_ = jumps_after_sync_ || source_level == sync_level + 1u;
					needs_own_post = needs_own_post || (source_level <= sync_level && end_of(target) > sync_level);
				}
			}
			if (!needs_own_post) { continue; }
			StatePost& own_post{own_posts_.emplace_back()};
			for (const SymbolPost& symbol_post : state_post) {
				// An EPSILON jump reads EPSILON on every level in every jump mode.
				const Symbol cursor_symbol{
					jump_mode == JumpMode::RepeatSymbol || symbol_post.symbol == EPSILON ? symbol_post.symbol
																						 : DONT_CARE
				};
				SymbolPost own_symbol_post{symbol_post.symbol};
				SymbolPost sync_cursor_post{cursor_symbol};
				SymbolPost next_cursor_post{cursor_symbol};
				for (const State target : symbol_post.targets) {
					if (!needs_cursor(symbol_post.symbol, target)) {
						own_symbol_post.targets.push_back(target);
					} else if (end_of(target) == sync_level + 1u) {
						sync_cursor_post.targets.push_back(target);
					} else {
						// The next cursor jumps on only to a target past the level after it.
						jumps_after_sync_ = jumps_after_sync_ || end_of(target) > sync_level + 2u;
						next_cursor_post.targets.push_back(target);
					}
				}
				// The cursors are numbered after the states, so pushing them back keeps the targets sorted.
				if (!next_cursor_post.targets.empty()) {
					const State next_cursor{
						add_cursor(static_cast<Level>(sync_level + 1), std::move(next_cursor_post))
					};
					(source_level == sync_level ? own_symbol_post : sync_cursor_post).targets.push_back(next_cursor);
				}
				if (!sync_cursor_post.targets.empty()) {
					own_symbol_post.targets.push_back(add_cursor(sync_level, std::move(sync_cursor_post)));
				}
				own_post.push_back(std::move(own_symbol_post));
			}
			delta.posts[source] = &own_post;
		}
	}

	size_t num_of_states() const { return levels.levels.size(); }

	/// Whether the operand has a jump transition other than a fast EPSILON transition.
	bool has_jumps() const { return has_jumps_; }
	/// Whether a place on the level after the synchronization level has a jump transition.
	bool jumps_after_sync() const { return jumps_after_sync_; }

  private:
	std::deque<StatePost>
		own_posts_{}; ///< The posts of the states with a jump over a cursor and of the cursors, at stable addresses.
	bool has_jumps_{false};
	bool jumps_after_sync_{false};
};

/// The jump mode the composition of @p operand reads its result in: an @c Nft operand has no jumps.
JumpMode result_jump_mode(const Nft&) { return JumpMode::NoJump; }
JumpMode result_jump_mode(const CursorOperand& operand) { return operand.jump_mode; }
/// Whether a place of @p operand on the level after its synchronization level has a jump transition.
bool jumps_after_sync(const Nft&) { return false; }
bool jumps_after_sync(const CursorOperand& operand) { return operand.jumps_after_sync(); }
/// Whether the composer may meet a jump transition, other than a fast EPSILON transition, in an @p Operand.
template <typename Operand> constexpr bool reads_jumps_v{false};
template <> constexpr bool reads_jumps_v<CursorOperand>{true};

/// Maps every state above level zero of a two-level @c Nft with exactly one transition, which reads a symbol and goes
/// to a zero-level state, to one state with the same transition; a state of any other form maps to itself. Computed
/// on the first query of a state, without an allocation per state.
class SameMoveRepresentatives {
  public:
	explicit SameMoveRepresentatives(const Nft& nft)
		: nft_{nft},
		  representative_(nft.num_of_states(), Limits::max_state),
		  by_move_{make_by_move(nft)} {
		MATA_ASSERT(nft.levels.num_of_levels == 2);
	}

	State operator()(const State state) {
		if (representative_[state] != Limits::max_state) { return representative_[state]; }
		const StatePost& state_post{nft_.delta[state]};
		State representative{state};
		if (nft_.levels[state] != 0 && state_post.size() == 1 && state_post.front().targets.size() == 1 &&
			!nft_.initial.contains(state) && !nft_.final.contains(state)) {
#if SIZE_MAX > UINT32_MAX
			representative = static_cast<State>(
				by_move_.insert_if_absent(state_post.front().targets.front(), state_post.front().symbol, state).first
			);
#else
			representative =
				by_move_.try_emplace({state_post.front().targets.front(), state_post.front().symbol}, state)
					.first->second;
#endif
		}
		representative_[state] = representative;
		return representative;
	}

  private:
#if SIZE_MAX > UINT32_MAX
	using ByMove = TwoDimensionalMap<uint64_t, false>;

	static ByMove make_by_move(const Nft& nft) {
		return {nft.num_of_states(), uint64_t{std::numeric_limits<Symbol>::max()} + 1};
	}
#else
	// A 32-bit size_t cannot express the dimension needed for every 32-bit Symbol.
	using ByMove = std::unordered_map<std::pair<State, Symbol>, State, PairHash<State, Symbol>>;

	static ByMove make_by_move(const Nft&) { return {}; }
#endif

	const Nft& nft_;
	std::vector<State> representative_;
	/// (target, symbol) to the first state queried with that one transition.
	ByMove by_move_;
};

/// The number of states of a composition from which it shares the states that end a round (see
///  @c compose_fast_with()); a composition this small takes well under a millisecond.
constexpr size_t ROUND_END_SHARING_STATES{size_t{1} << 12};

/// A state pair of the composition worklist with its state in the result, so that popping it needs no lookup in the
/// map of composition states, and the EPSILON-composition filter mode it was reached in when @p UseFilter is set.
template <bool UseFilter> struct CompositionKey {
	State lhs_state;
	State rhs_state;
	State composition_state;
	EpsilonFilterMode epsilon_filter_mode;

	CompositionKey(
		const State lhs_state,
		const State rhs_state,
		const State composition_state,
		const EpsilonFilterMode epsilon_filter_mode
	)
		: lhs_state{lhs_state},
		  rhs_state{rhs_state},
		  composition_state{composition_state},
		  epsilon_filter_mode{epsilon_filter_mode} {}
	EpsilonFilterMode mode() const { return epsilon_filter_mode; }
};

/// Without the filter, every configuration stays in the LhsMayMoveAlone mode, so the key does not store it.
template <> struct CompositionKey<false> {
	State lhs_state;
	State rhs_state;
	State composition_state;

	CompositionKey(
		const State lhs_state,
		const State rhs_state,
		const State composition_state,
		[[maybe_unused]] const EpsilonFilterMode mode
	)
		: lhs_state{lhs_state},
		  rhs_state{rhs_state},
		  composition_state{composition_state} {
		MATA_ASSERT(mode == EpsilonFilterMode::LhsMayMoveAlone);
	}
	static constexpr EpsilonFilterMode mode() { return EpsilonFilterMode::LhsMayMoveAlone; }
};

/**
 * @brief A class to hold properties related to synchronization during the composition of NFTs.
 * This simplifies passing multiple synchronization-related parameters.
 *
 * The properties of a state are computed when first asked for, from the part of its round it reaches, so that a
 *  composition that explores only a part of an operand (e.g. the application to a word) does not pay for the rest.
 */
template <typename Operand> class SynchronizationProperties {
  public:
	// A stack-allocated helper that borrows the composed transducer for its lifetime; it is never copied nor assigned.
	const Operand& nft;
	Level sync_level;
	size_t num_of_levels_before_sync;
	size_t num_of_levels_after_sync;

	SynchronizationProperties(const Operand& nft, const Level sync_level)
		: nft(nft),
		  sync_level(sync_level),
		  num_of_levels_before_sync(sync_level),
		  num_of_levels_after_sync(nft.levels.num_of_levels - sync_level - 1),
		  sync_types_vec(nft.num_of_states(), SynchronizationType::Undefined),
		  sync_symbols_vec(nft.num_of_states(), 0),
		  computed_(nft.num_of_states(), false) {}

	/// The type of synchronization that follows @p state in its round.
	SynchronizationType sync_type(const State state) const {
		if (!computed_[state]) { compute_from(state); }
		return sync_types_vec[state];
	}

	/// Whether @p state may read a symbol on the synchronization level of its round that @p other_state of @p other
	///  can synchronize with on its own: a constant-time test that never refutes a pair that can synchronize.
	bool may_share_a_symbol(const State state, const SynchronizationProperties& other, const State other_state) const {
		if (!computed_[state]) { compute_from(state); }
		if (!other.computed_[other_state]) { other.compute_from(other_state); }
		return (sync_symbols_vec[state] & other.sync_symbols_vec[other_state]) != 0;
	}

  private:
	mutable std::vector<SynchronizationType> sync_types_vec;
	/// For each state on or before its synchronization level, a signature of the symbols but EPSILON it can read on
	///  that level: one of 64 bits per symbol, all of them for @c DONT_CARE, which matches every symbol but EPSILON.
	///  Two states whose signatures do not intersect read no symbol both can synchronize on.
	mutable std::vector<uint64_t> sync_symbols_vec;
	mutable mata::BoolVector computed_;
	mutable std::vector<State> stack_{};

	/**
	 * @brief Sets the type of synchronization that follows @p root, and of every state it needs on the way.
	 *
	 * The scope of the synchronization type ends at the next zero-level state. A state past its synchronization
	 *  level has none; a state on it reads its own; any other state combines the types of its children.
	 */
	void compute_from(const State root) const {
		// A post-order traversal over a stack instead of recursion. A state is pushed back under
		//  SynchronizationType::UnderComputation before its children, and combines them when popped again.
		stack_.push_back(root);
		while (!stack_.empty()) {
			const State state = stack_.back();
			stack_.pop_back();
			// A state with multiple transitions to the same target can push the target several times before the
			//  first occurrence is processed. See https://github.com/VeriFIT/mata/pull/673.
			if (computed_[state]) { continue; }
			const Level state_level = nft.levels[state];
			const StatePost& state_post = nft.delta[state];
			SynchronizationType current_sync_type = sync_types_vec[state];
			MATA_ASSERT(
				current_sync_type == SynchronizationType::Undefined ||
				current_sync_type == SynchronizationType::UnderComputation
			);

			// If it has been visited, then we know that it has already been computed for its children.
			if (current_sync_type == SynchronizationType::UnderComputation) {
				// Combine the synchronization types of its children.
				current_sync_type = SynchronizationType::Undefined;
				uint64_t current_sync_symbols{0};
				for (const SymbolPost& symbol_post : state_post) {
					for (const State target : symbol_post.targets) {
						// Skip fast EPSILON transitions.
						if (symbol_post.symbol == EPSILON && nft.levels.num_of_levels != 1 && nft.levels[target] == 0) {
							MATA_ASSERT(state_level == 0);
							continue;
						}
						MATA_ASSERT(nft.levels[target] > nft.levels[state]);
						MATA_ASSERT(computed_[target]);
						current_sync_type |= sync_types_vec[target];
						current_sync_symbols |= sync_symbols_vec[target];
					}
				}
				sync_types_vec[state] = current_sync_type;
				sync_symbols_vec[state] = current_sync_symbols;
				computed_[state] = true;
				continue; // We already visited its children.
			}

			// Past the synchronization level, nothing synchronizes before the round ends.
			if (state_level > sync_level) {
				computed_[state] = true;
				continue;
			}

			// If we are on the sync level, we can determine the synchronization type.
			if (state_level == sync_level) {
				if (const auto epsilon_post_it = state_post.find(EPSILON); epsilon_post_it != state_post.end()) {
					// We don't want to count fast EPSILON transitions.
					const bool has_not_only_fast_epsilon =
						(state_level != 0 || nft.levels.num_of_levels == 1 ||
						 std::ranges::any_of(epsilon_post_it->targets, [this](const State target) {
							 return nft.levels[target] != 0;
						 }));
					if (has_not_only_fast_epsilon) { current_sync_type = SynchronizationType::OnlyOnEpsilon; }
					if (state_post.size() > 1) { current_sync_type |= SynchronizationType::OnlyOnSymbol; }
				} else if (!state_post.empty()) {
					current_sync_type = SynchronizationType::OnlyOnSymbol;
				}
				sync_types_vec[state] = current_sync_type;
				uint64_t current_sync_symbols{0};
				for (const SymbolPost& symbol_post : state_post) {
					if (symbol_post.symbol != EPSILON) {
						current_sync_symbols |= synchronization_symbol_bit(symbol_post.symbol);
					}
				}
				sync_symbols_vec[state] = current_sync_symbols;
				computed_[state] = true;
				continue; // No need to visit its children.
			}

			// We need to visit its children.
			sync_types_vec[state] = SynchronizationType::UnderComputation; // Mark this state as under computation.
			stack_.push_back(state); // Push it back to the stack to compute it later.
			for (const SymbolPost& symbol_post : state_post) {
				for (const State target : symbol_post.targets) {
					// Skip fast EPSILON transitions.
					if (symbol_post.symbol == EPSILON && nft.levels.num_of_levels != 1 && nft.levels[target] == 0) {
						MATA_ASSERT(state_level == 0);
						continue;
					}
					MATA_ASSERT(nft.levels[target] > nft.levels[state]);
					MATA_ASSERT(sync_types_vec[target] != SynchronizationType::UnderComputation);
					if (!computed_[target]) { stack_.push_back(target); }
				}
			}
		}
	}
};

} // namespace

namespace mata::nft {

namespace {
/// @brief Number of levels the composition leaves, or 0 if it leaves none.
size_t count_result_levels(
	const Nft& lhs, const Nft& rhs, const size_t num_of_sync_levels, const bool project_out_sync_levels
) {
	const size_t removed{num_of_sync_levels * (project_out_sync_levels ? 2 : 1)};
	const size_t kept{lhs.levels.num_of_levels + rhs.levels.num_of_levels};
	return kept > removed ? kept - removed : 0;
}

void check_sync_level_in_range(
	const std::string_view caller, const std::string_view side, const Nft& nft, const Level level
) {
	if (level >= nft.levels.num_of_levels) {
		throw std::invalid_argument(
			std::format(
				"{}: synchronization level {} is out of range for the {} NFT with {} levels.", caller, level, side,
				nft.levels.num_of_levels
			)
		);
	}
}

void check_result_num_of_levels(
	const std::string_view caller,
	const Nft& lhs,
	const Nft& rhs,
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
	const std::string_view caller, const std::string_view side, const Nft& nft, const OrdVector<Level>& sync_levels
) {
	// `OrdVector`'s constructors sort and deduplicate, but `push_back()` does not, and the composition subtracts
	//  consecutive levels unsigned.
	if (std::ranges::adjacent_find(sync_levels, std::greater_equal{}) != sync_levels.end()) {
		throw std::invalid_argument(
			std::format("{}: the {} synchronization levels must be strictly increasing.", caller, side)
		);
	}
	check_sync_level_in_range(caller, side, nft, sync_levels.back());
}

/// @brief Check everything the composition engines assume about the request, in Release too.
void validate_composition_request(
	const std::string_view caller,
	const Nft& lhs,
	const Nft& rhs,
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

/// Why the fast composer created a result state. Both normalization rules treat the generated kinds alike.
enum class GeneratedKind : uint8_t {
	Semantic, ///< A configuration of the two operands. No normalization rule eliminates it.
	Padding, ///< An inner state of an EPSILON chain padding a one-sided move to a whole round.
	ProjectedBridge, ///< An inner state of the EPSILON chain replacing an EPSILON synchronization while waiting.
	Waiting, ///< A state of the waiting loop over a stationary operand state.
};

/**
 * @brief What the fast composer records about its result, for the normalization of the result.
 *
 * The builder keeps these invariants: a generated state has a nonzero level, it is neither initial nor final, and
 *  it gets an incoming transition when it is created. @c in_degree of a state is at least the number of its
 *  incoming transitions: every insertion of a target counts, a repeated one too, which only makes the
 *  normalization more conservative.
 */
struct GeneratedStates {
	std::vector<GeneratedKind> kind{}; ///< Indexed by state; the states past its end are @c Semantic.
	/// Indexed by state; the states past its end have none. An eliminated generated state has 0.
	std::vector<State> in_degree{};
	std::vector<State> states{}; ///< The generated states in the order of their creation.
	std::vector<State> epsilon_sources{}; ///< Zero-level states that got an EPSILON transition, possibly repeated.

	void add(const State state, const GeneratedKind generated_kind) {
		MATA_ASSERT(generated_kind != GeneratedKind::Semantic);
		if (state >= kind.size()) { kind.resize(state + 1, GeneratedKind::Semantic); }
		kind[state] = generated_kind;
		states.push_back(state);
	}

	bool is_generated(const State state) const { return state < kind.size() && kind[state] != GeneratedKind::Semantic; }

	State in_degree_of(const State state) const { return state < in_degree.size() ? in_degree[state] : 0; }

	/// Count one more incoming transition of each of @p targets.
	void link(const SmallStateSet& targets) {
		if (const State max_target{targets.back()}; max_target >= in_degree.size()) {
			in_degree.resize(std::max<size_t>(max_target + 1, in_degree.size() * 2), 0);
		}
		for (const State target : targets) { ++in_degree[target]; }
	}
};

/// A whole-round EPSILON run: @c source -EPSILON-> @c head -EPSILON-> ... -EPSILON-> @c end, with zero-level
///  @c source and @c end and generated inner states, each with exactly one incoming and one outgoing transition.
///  In a one-level result, @c head is @c end and there are no inner states. A transition of the run is a jump only
///  where the result reads a jump over EPSILON as EPSILON on every level it covers.
struct EpsilonRound {
	State source;
	State head;
	State end;
};

/**
 * @brief Normalizes the result of the fast composer on the states it generated.
 *
 * Rule "close a whole-round EPSILON run": the zero-level source of an @c EpsilonRound takes over the outgoing
 *  transitions and the finality of the run's end, and the run's transitions and inner states go away.
 *  Invariant: the run reads EPSILON on every level, so the source accepts after it exactly what the end accepts,
 *  and the inner states are reachable through the run only, so nothing else loses them. If the run is the only way
 *  into a non-initial end, the end's transitions move to the source and the end is left unreachable; otherwise the
 *  source gets a copy, and the run is closed only if the copy does not outgrow the run. The runs are closed in
 *  reverse topological order, so the transitions an end hands over are final; the runs inside nontrivial strongly
 *  connected components (EPSILON cycles), and the runs into them, are left unchanged.
 *
 * Rule "merge identical generated states": generated states of the same level whose outgoing transitions are the
 *  same, after the targets merged already are replaced by their representatives, become one state. Invariant: such
 *  states are neither initial nor final and read the same continuations of the same tuples, so redirecting their
 *  incoming transitions to the representative keeps the relation and the level of every remaining state. The rule
 *  runs after the construction ends, when every state is complete, from the last level down, so the targets of a
 *  state are merged before the state is compared.
 *
 * Neither rule eliminates a @c GeneratedKind::Semantic state, it can only leave one unreachable. The compaction
 *  removes the eliminated states and those, or, if the result is to be trimmed anyway, every useless state.
 */
class GeneratedStatesNormalizer {
  public:
	/// @p jump_mode is the one @p result is read in.
	GeneratedStatesNormalizer(Nft& result, GeneratedStates& generated, const JumpMode jump_mode)
		: result_{result},
		  generated_{generated},
		  jump_mode_{jump_mode} {}

	void run(const bool trim_result) {
		close_epsilon_rounds();
		merge_identical_states();
		compact(trim_result);
	}

  private:
	struct Node {
		State state;
		State low_link;
		size_t rounds_begin;
		size_t rounds_end;
		bool on_stack;
		bool in_cycle;
	};

	Nft& result_;
	GeneratedStates& generated_;
	const JumpMode jump_mode_;
	size_t num_of_closed_rounds_{0};
	std::vector<State> dead_ends_{}; ///< The zero-level ends of closed runs that lost their only predecessor.
	/// The representative of each merged generated state; @c Limits::max_state for the others.
	std::vector<State> representative_{};
	size_t num_of_merged_states_{0};

	/// Whether the EPSILON transition from @p source to @p target reads EPSILON on every level it covers: it covers one
	///  level, or it is a jump and jumps repeat their symbol.
	bool reads_only_epsilon(const State source, const State target) const {
		if (jump_mode_ != JumpMode::AppendDontCares || result_.levels.num_of_levels == 1) { return true; }
		const Level target_level{result_.levels[target]};
		return (target_level == 0 ? result_.levels.num_of_levels : target_level) == result_.levels[source] + 1u;
	}

	/// The zero-level end of the whole-round EPSILON run entered by an EPSILON transition to @p head, or
	///  @c Limits::max_state if an inner state is not a generated state with exactly one incoming and one outgoing
	///  transition, both over EPSILON and reading EPSILON on every level.
	State end_of_private_epsilon_round(const State head) const {
		State state{head};
		while (result_.levels[state] != 0) {
			if (!generated_.is_generated(state) || generated_.in_degree_of(state) != 1) { return Limits::max_state; }
			const StatePost& state_post{result_.delta[state]};
			if (state_post.size() != 1 || state_post.front().symbol != EPSILON ||
				state_post.front().targets.size() != 1) {
				return Limits::max_state;
			}
			const State next{state_post.front().targets.front()};
			if (!reads_only_epsilon(state, next)) { return Limits::max_state; }
			// The levels increase until the run wraps around to level 0, so the walk ends.
			MATA_ASSERT(result_.levels[next] == 0 || result_.levels[next] > result_.levels[state]);
			state = next;
		}
		return state;
	}

	void collect_rounds(const State source, std::vector<EpsilonRound>& rounds) const {
		const StatePost& state_post{result_.delta[source]};
		// EPSILON is the greatest symbol.
		if (state_post.empty() || state_post.back().symbol != EPSILON) { return; }
		for (const State head : state_post.back().targets) {
			if (!reads_only_epsilon(source, head)) { continue; }
			if (const State end{end_of_private_epsilon_round(head)}; end != Limits::max_state) {
				rounds.push_back({source, head, end});
			}
		}
	}

	/// Tarjan's algorithm over the graph of the runs: it finishes the components in reverse topological order,
	///  which is the order in which the runs can be closed, and a run never waits for its own cycle.
	void close_epsilon_rounds() {
		if (generated_.epsilon_sources.empty()) { return; }
		// A node is identified by its index in `nodes`, which is also its Tarjan index.
		std::vector<State> node_of(result_.num_of_states(), Limits::max_state);
		std::vector<Node> nodes{};
		std::vector<EpsilonRound> rounds{};
		std::vector<State> component_stack{};
		std::vector<std::pair<State, size_t>> call_stack{}; // A node and its next round to follow.

		const auto visit = [&](const State state) {
			const auto node{static_cast<State>(nodes.size())};
			const size_t rounds_begin{rounds.size()};
			collect_rounds(state, rounds);
			nodes.push_back(
				Node{
					.state = state,
					.low_link = node,
					.rounds_begin = rounds_begin,
					.rounds_end = rounds.size(),
					.on_stack = true,
					.in_cycle = false
				}
			);
			node_of[state] = node;
			component_stack.push_back(node);
			call_stack.emplace_back(node, rounds_begin);
		};

		for (const State source : generated_.epsilon_sources) {
			if (node_of[source] != Limits::max_state) { continue; }
			visit(source);
			while (!call_stack.empty()) {
				const State node{call_stack.back().first};
				if (const size_t round_index{call_stack.back().second}; round_index < nodes[node].rounds_end) {
					++call_stack.back().second;
					const State end{rounds[round_index].end};
					if (const State end_node{node_of[end]}; end_node == Limits::max_state) {
						visit(end);
					} else if (nodes[end_node].on_stack) {
						nodes[node].low_link = std::min(nodes[node].low_link, end_node);
					}
					continue;
				}
				call_stack.pop_back();
				if (!call_stack.empty()) {
					State& parent_low_link{nodes[call_stack.back().first].low_link};
					parent_low_link = std::min(parent_low_link, nodes[node].low_link);
				}
				if (nodes[node].low_link != node) { continue; }

				// `node` is the root of a finished component, the top of the stack down to it.
				const auto component_begin{
					std::ranges::find(component_stack.rbegin(), component_stack.rend(), node).base() - 1
				};
				const auto node_rounds{std::ranges::subrange(
					rounds.begin() + static_cast<std::ptrdiff_t>(nodes[node].rounds_begin),
					rounds.begin() + static_cast<std::ptrdiff_t>(nodes[node].rounds_end)
				)};
				const bool in_cycle{
					component_stack.end() - component_begin > 1 ||
					std::ranges::any_of(node_rounds, [&](const EpsilonRound& round) {
						return round.end == nodes[node].state;
					})
				};
				for (auto member_it{component_begin}; member_it != component_stack.end(); ++member_it) {
					Node& member{nodes[*member_it]};
					member.on_stack = false;
					member.in_cycle = in_cycle;
				}
				if (!in_cycle) {
					for (size_t i{nodes[node].rounds_begin}; i < nodes[node].rounds_end; ++i) {
						if (!nodes[node_of[rounds[i].end]].in_cycle) { close_round(rounds[i]); }
					}
				}
				component_stack.erase(component_begin, component_stack.end());
			}
		}
	}

	void close_round(const EpsilonRound& round) {
		MATA_ASSERT(round.source != round.end);
		MATA_ASSERT(end_of_private_epsilon_round(round.head) == round.end);
		size_t num_of_inner_states{0};
		for (State state{round.head}; state != round.end; state = result_.delta[state].front().targets.front()) {
			++num_of_inner_states;
		}
		// The end dies with the run iff the run is its only way in; its transitions then move to the source.
		const bool end_dies{generated_.in_degree_of(round.end) == 1 && !result_.initial.contains(round.end)};
		if (!end_dies) {
			// Otherwise the source gets a copy of them, which must not grow the result.
			size_t num_of_copied{0};
			for (const SymbolPost& symbol_post : result_.delta[round.end]) {
				num_of_copied += symbol_post.targets.size();
			}
			const size_t num_of_removed{num_of_inner_states + 1};
			if (num_of_copied > num_of_removed || (num_of_copied == num_of_removed && num_of_inner_states == 0)) {
				return;
			}
		}

		StatePost& source_post{result_.delta.mutable_state_post(round.source)};
		MATA_ASSERT(!source_post.empty() && source_post.back().symbol == EPSILON);
		source_post.back().targets.erase(round.head);
		if (source_post.back().targets.empty()) { source_post.erase(std::prev(source_post.end())); }
		for (State state{round.head}; state != round.end;) {
			MATA_ASSERT(generated_.is_generated(state), "No rule eliminates a semantic state.");
			StatePost& state_post{result_.delta.mutable_state_post(state)};
			const State next{state_post.front().targets.front()};
			state_post.clear();
			generated_.in_degree[state] = 0;
			state = next;
		}
		--generated_.in_degree[round.end];
		if (end_dies) { dead_ends_.push_back(round.end); }

		take_over_post(round.source, round.end, end_dies);
		if (result_.final.contains(round.end)) { result_.final.insert(round.source); }
		++num_of_closed_rounds_;
	}

	/// Add the transitions of @p from to @p to, merging the two posts in one pass; with @p move, @p from loses them.
	void take_over_post(const State to, const State from, const bool move) {
		if (from >= result_.delta.num_of_states() || result_.delta[from].empty()) { return; }
		// Neither call grows the delta: `to` had an EPSILON transition, `from` has some transition.
		StatePost& to_post{result_.delta.mutable_state_post(to)};
		StatePost& from_post{result_.delta.mutable_state_post(from)};
		if (!move) {
			for (const SymbolPost& symbol_post : from_post) { generated_.link(symbol_post.targets); }
		}
		if (to_post.empty() && move) {
			// Exchange rather than move: 'from_post' is cleared below and has to be in a known state.
			to_post = std::exchange(from_post, {});
		} else if (to_post.empty()) {
			to_post = from_post;
		} else {
			StatePost::VectorType merged{};
			merged.reserve(to_post.size() + from_post.size());
			auto to_it{to_post.begin()};
			auto from_it{from_post.begin()};
			while (to_it != to_post.end() || from_it != from_post.end()) {
				if (from_it == from_post.end() || (to_it != to_post.end() && to_it->symbol < from_it->symbol)) {
					merged.push_back(std::move(*to_it++));
				} else if (to_it == to_post.end() || from_it->symbol < to_it->symbol) {
					merged.push_back(move ? std::move(*from_it++) : *from_it++);
				} else {
					to_it->targets.insert(from_it->targets);
					merged.push_back(std::move(*to_it++));
					++from_it;
				}
			}
			to_post = StatePost{utils::sorted_unique, std::move(merged)};
		}
		if (move) { from_post.clear(); }
	}

	struct FlatPostHash {
		size_t operator()(const std::vector<State>& flat_post) const {
			size_t hash{flat_post.size()};
			for (const State value : flat_post) {
				hash ^= std::hash<State>{}(value) + 0x9e'37'79'b9'7f'4a'7c'15ULL + (hash << 6) + (hash >> 2);
			}
			return hash;
		}
	};

	State representative_of(const State state) const {
		if (!generated_.is_generated(state) || representative_.empty()) { return state; }
		const State representative{representative_[state]};
		return representative == Limits::max_state ? state : representative;
	}

	void merge_identical_states() {
		if (result_.levels.num_of_levels < 2) { return; }
		size_t num_live{0};
		for (const State state : generated_.states) {
			if (generated_.in_degree_of(state) != 0) { ++num_live; }
		}
		if (num_live < 2) { return; }
		// Stable sorting keeps creation order within a level and visits only occupied levels.
		std::vector<State> by_level{};
		by_level.reserve(num_live);
		for (const State state : generated_.states) {
			if (generated_.in_degree_of(state) != 0) { by_level.push_back(state); }
		}
		std::ranges::stable_sort(by_level, {}, [&](const State state) { return result_.levels[state]; });

		representative_.assign(result_.num_of_states(), Limits::max_state);
		// Most generated states forward one symbol to one target: those are grouped by sorting, the rest by hashing.
		struct SingleTransition {
			Symbol symbol;
			State target;
			State state;
			auto operator<=>(const SingleTransition&) const = default;
		};
		std::vector<SingleTransition> single_transitions{};
		std::unordered_map<std::vector<State>, State, FlatPostHash> by_flat_post{};
		std::vector<State> flat_post{};
		const auto merge{[&](const State state, const State representative) {
			if (representative == state) { return; }
			representative_[state] = representative;
			++num_of_merged_states_;
		}};
		auto level_end{by_level.end()};
		while (level_end != by_level.begin()) {
			const Level level{result_.levels[*std::prev(level_end)]};
			const auto level_begin{std::find_if_not(
									   std::make_reverse_iterator(level_end),
									   std::make_reverse_iterator(by_level.begin()),
									   [&](const State state) { return result_.levels[state] == level; }
			).base()};
			single_transitions.clear();
			by_flat_post.clear();
			for (auto state_it{level_begin}; state_it != level_end; ++state_it) {
				const State state{*state_it};
				MATA_ASSERT(!result_.initial.contains(state) && !result_.final.contains(state));
				const StatePost& state_post{result_.delta[state]};
				if (state_post.size() == 1 && state_post.front().targets.size() == 1) {
					single_transitions.push_back(
						{state_post.front().symbol, representative_of(state_post.front().targets.front()), state}
					);
					continue;
				}
				flat_post.clear();
				for (const SymbolPost& symbol_post : state_post) {
					flat_post.push_back(symbol_post.symbol);
					flat_post.push_back(static_cast<State>(symbol_post.targets.size()));
					const size_t targets_begin{flat_post.size()};
					for (const State target : symbol_post.targets) { flat_post.push_back(representative_of(target)); }
					std::sort(flat_post.begin() + static_cast<std::ptrdiff_t>(targets_begin), flat_post.end());
				}
				// Targets merged into one representative are counted twice, which only misses a merge.
				merge(state, by_flat_post.try_emplace(flat_post, state).first->second);
			}
			// The smallest state of a group represents it.
			std::ranges::sort(single_transitions);
			for (size_t group_begin{0}, i{0}; i < single_transitions.size(); ++i) {
				const SingleTransition& transition{single_transitions[i]};
				const SingleTransition& first{single_transitions[group_begin]};
				if (transition.symbol != first.symbol || transition.target != first.target) {
					group_begin = i;
				} else {
					merge(transition.state, first.state);
				}
			}
			level_end = level_begin;
		}
	}

	/// Point every transition into a merged state at its representative.
	void redirect_to_representatives() {
		for (State source{0}; source < result_.delta.num_of_states(); ++source) {
			for (SymbolPost& symbol_post : result_.delta.mutable_state_post(source)) {
				bool redirected{false};
				for (State& target : symbol_post.targets) {
					if (const State representative{representative_of(target)}; representative != target) {
						target = representative;
						redirected = true;
					}
				}
				if (redirected) { symbol_post.targets.sort_and_rmdupl(); }
			}
		}
	}

	/// Remove the eliminated states: the inner states of the closed runs, the ends that died, and the merged states.
	///  With @p trim_result, the useless states too, which include all the eliminated ones, as nothing reaches them.
	void compact(const bool trim_result) {
		if (num_of_merged_states_ > 0) { redirect_to_representatives(); }
		if (trim_result) {
			result_.trim();
			return;
		}
		if (num_of_closed_rounds_ == 0 && num_of_merged_states_ == 0) { return; }

		const size_t num_of_states{result_.num_of_states()};
		BoolVector staying(num_of_states, true);
		for (const State state : generated_.states) {
			if (generated_.in_degree_of(state) == 0 || representative_of(state) != state) { staying[state] = false; }
		}
		for (const State state : dead_ends_) { staying[state] = false; }
		std::vector<State> renaming(num_of_states, Limits::max_state);
		for (State state{0}, num_of_staying{0}; state < num_of_states; ++state) {
			if (staying[state]) { renaming[state] = num_of_staying++; }
		}
		result_.delta.allocate(num_of_states);
		result_.delta.defragment(staying, renaming);
		State moved{0};
		// `levels` may hold more entries than there are states.
		result_.levels.erase(
			std::ranges::remove_if(
				result_.levels,
				[&](Level&) {
					const State state{moved++};
					return state >= num_of_states || !staying[state];
				}
			).begin(),
			result_.levels.end()
		);
		const auto is_staying{[&](const State state) { return static_cast<bool>(staying[state]); }};
		const auto rename{[&](const State state) { return renaming[state]; }};
		result_.initial.filter(is_staying);
		result_.final.filter(is_staying);
		result_.initial.rename(rename);
		result_.final.rename(rename);
		result_.initial.truncate();
		result_.final.truncate();
	}
};

/// The generic part of @c CompositionNormalization::Full, run after the composer's own normalization.
void normalize_fully(Nft& result, const JumpMode jump_mode) {
	std::shared_ptr<AlphabetLevels> alphabets{result.alphabets};
	// `remove_epsilon()` takes every transition for one level long.
	if (jump_mode == JumpMode::NoJump) { result = remove_epsilon(result); }
	result.trim();
	result = reduce(result);
	result.alphabets = std::move(alphabets);
}
} // namespace

std::shared_ptr<mata::AlphabetLevels> compose_alphabets(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels
) {
	validate_composition_request(
		"compose_alphabets", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels
	);
	if (lhs.alphabets == nullptr || rhs.alphabets == nullptr) { return nullptr; }

	// Raw slot for a level, honoring Global (single shared alphabet) vs MultiLevel (per-level) mode.
	auto slot_for_level = [](const mata::AlphabetLevels& alphabets,
							 const Level level) -> std::shared_ptr<mata::Alphabet> {
		return alphabets.mode() == mata::AlphabetLevels::Mode::Global ? alphabets.at(0) : alphabets.at(level);
	};

	std::vector<std::shared_ptr<mata::Alphabet>> composed_alphabets;
	composed_alphabets.reserve(lhs.levels.num_of_levels + rhs.levels.num_of_levels);

	const size_t num_of_sync_levels = lhs_sync_levels.size();
	auto lhs_sync_it = lhs_sync_levels.cbegin();
	auto rhs_sync_it = rhs_sync_levels.cbegin();
	Level lhs_lvl{0};
	Level rhs_lvl{0};
	for (size_t i{0}; i < num_of_sync_levels; ++i) {
		for (; lhs_lvl < *lhs_sync_it; ++lhs_lvl) {
			composed_alphabets.push_back(slot_for_level(*lhs.alphabets, lhs_lvl));
		}
		for (; rhs_lvl < *rhs_sync_it; ++rhs_lvl) {
			composed_alphabets.push_back(slot_for_level(*rhs.alphabets, rhs_lvl));
		}
		if (!project_out_sync_levels) {
			if (slot_for_level(*lhs.alphabets, *lhs_sync_it) != slot_for_level(*rhs.alphabets, *rhs_sync_it)) {
				throw std::invalid_argument(
					std::format(
						"compose_alphabets: lhs and rhs must share the same alphabet instance on their kept "
						"synchronization levels {} and {}.",
						*lhs_sync_it, *rhs_sync_it
					)
				);
			}
			composed_alphabets.push_back(slot_for_level(*lhs.alphabets, *lhs_sync_it));
		}
		++lhs_lvl;
		++rhs_lvl; // Skip over the synchronization level itself (already handled above).
		++lhs_sync_it;
		++rhs_sync_it;
	}
	for (; lhs_lvl < lhs.levels.num_of_levels; ++lhs_lvl) {
		composed_alphabets.push_back(slot_for_level(*lhs.alphabets, lhs_lvl));
	}
	for (; rhs_lvl < rhs.levels.num_of_levels; ++rhs_lvl) {
		composed_alphabets.push_back(slot_for_level(*rhs.alphabets, rhs_lvl));
	}

	return std::make_shared<mata::AlphabetLevels>(std::move(composed_alphabets));
}

namespace {
/// Whether @p nft has EPSILON transitions only between zero-level states, the fast EPSILON transitions, and every other
///  transition goes to the next level of its round: the transitions @c JumpMode::NoJump reads. Calls
///  @p on_violation(source, symbol, target) on the first transition that breaks this, and returns false then.
template <typename OnViolation> bool has_no_jump_shape(const Nft& nft, OnViolation&& on_violation) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	const size_t num_of_states{nft.num_of_states()};
	for (State source{0}; source < num_of_states; ++source) {
		const Level source_level{nft.levels[source]};
		const auto next_level{static_cast<Level>((source_level + 1) % num_of_levels)};
		for (const SymbolPost& symbol_post : nft.delta[source]) {
			for (const State target : symbol_post.targets) {
				const Level target_level{nft.levels[target]};
				if (target_level != next_level &&
					!(symbol_post.symbol == EPSILON && source_level == 0 && target_level == 0)) {
					on_violation(source, symbol_post.symbol, target);
					return false;
				}
			}
		}
	}
	return true;
}

bool has_no_cursor_jumps(const Nft& nft, const JumpMode jump_mode) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	if (nft.levels.size() < nft.num_of_states()) { return false; }
	for (State source{0}; source < nft.num_of_states(); ++source) {
		const Level source_level{nft.levels[source]};
		for (const SymbolPost& symbol_post : nft.delta[source]) {
			for (const State target : symbol_post.targets) {
				const size_t end{nft.levels[target] == 0 ? num_of_levels : nft.levels[target]};
				if (end <= source_level || (end > source_level + 1u &&
											!(jump_mode == JumpMode::RepeatSymbol && symbol_post.symbol == EPSILON &&
											  end == num_of_levels && source_level == 0))) {
					return false;
				}
			}
		}
	}
	return true;
}

/// @throws std::invalid_argument Naming @p caller and the transition when @p nft (the @p side operand) has a
///  transition @c JumpMode::NoJump does not read; see @c has_no_jump_shape().
void check_no_jump_shape(const std::string_view caller, const std::string_view side, const Nft& nft) {
	has_no_jump_shape(nft, [&](const State source, const Symbol symbol, const State target) {
		throw std::invalid_argument(
			std::format(
				"{}: the {} transition {} -{}-> {} goes from level {} to level {}, which JumpMode::NoJump does not "
				"read: a transition goes to the next level, or is an EPSILON transition from level 0 to level 0.",
				caller, side, source, symbol, target, nft.levels[source], nft.levels[target]
			)
		);
	});
}

/**
 * Whether the fast composition, which reads @p nft with @c JumpMode::NoJump, composes it as the general composition
 *  does under @p jump_mode, up to the placement of EPSILON: @p nft has no jump transitions, so the jump mode does not
 *  matter, no DONT_CARE, which the two compositions match differently (#763), and EPSILON only on fast EPSILON
 *  transitions, which both read as a whole round of EPSILON. A one-level @p nft has no fast EPSILON transitions, and
 *  @c JumpMode::AppendDontCares is left to the general composition.
 */
bool reads_jump_mode_alike(const Nft& nft, const JumpMode jump_mode) {
	const bool allows_fast_epsilon{nft.levels.num_of_levels > 1 && jump_mode != JumpMode::AppendDontCares};
	static_assert(DONT_CARE + 1 == EPSILON, "DONT_CARE and EPSILON are expected to sort last in a state post");
	const size_t num_of_levels{nft.levels.num_of_levels};
	const size_t num_of_states{nft.num_of_states()};
	// One pass over the transitions, as has_no_jump_shape() checks the shape: the EPSILON transitions left are fast
	//  ones exactly when they keep to the shape JumpMode::NoJump reads.
	for (State source{0}; source < num_of_states; ++source) {
		const StatePost& state_post{nft.delta[source]};
		for (auto it{state_post.end()}; it != state_post.begin() && std::prev(it)->symbol >= DONT_CARE; --it) {
			if (std::prev(it)->symbol == DONT_CARE || !allows_fast_epsilon) { return false; }
		}
		const Level source_level{nft.levels[source]};
		const auto next_level{static_cast<Level>((source_level + 1) % num_of_levels)};
		for (const SymbolPost& symbol_post : state_post) {
			for (const State target : symbol_post.targets) {
				const Level target_level{nft.levels[target]};
				if (target_level != next_level &&
					!(symbol_post.symbol == EPSILON && source_level == 0 && target_level == 0)) {
					return false;
				}
			}
		}
	}
	return true;
}
} // namespace

namespace algorithms {
namespace {
Nft compose_fast_checked(
	std::string_view caller,
	const Nft& lhs,
	const Nft& rhs,
	Level lhs_sync_level,
	Level rhs_sync_level,
	bool project_out_sync_levels,
	JumpMode jump_mode,
	CompositionNormalization normalization,
	bool check_operands
);
} // namespace
} // namespace algorithms

// Dispatch function for composition modes.
Nft compose(
	const Nft& lhs,
	const Nft& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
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
			return algorithms::compose_fast_checked(
				"compose", lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels,
				JumpMode::NoJump, normalization, true
			);
		case CompositionMode::Auto:
			// Operands that read alike under jump_mode keep to the no-jump shape and are not checked again.
			if (lhs_sync_levels.size() == 1 &&
				(jump_mode == JumpMode::NoJump ||
				 (reads_jump_mode_alike(lhs, jump_mode) && reads_jump_mode_alike(rhs, jump_mode)))) {
				return algorithms::compose_fast_checked(
					"compose", lhs, rhs, lhs_sync_levels.front(), rhs_sync_levels.front(), project_out_sync_levels,
					JumpMode::NoJump, normalization, jump_mode == JumpMode::NoJump
				);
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

namespace algorithms {
namespace {
/// The body of @c compose_fast(), with the EPSILON-composition filter compiled in only when @p UseFilter is set; the
/// inputs are validated by the caller. With @p normalize_generated, the builder records the states it generates and
/// normalizes the result on them (@c CompositionNormalization::GeneratedOnly). @p Operand is an @c Nft without jump
/// transitions (fast EPSILON transitions apart) or a @c CursorOperand, whose result reads its jumps in the jump mode
/// of the operands; the result has no alphabets. @p schedule drives the construction: it is given a function that
/// builds the result until it has more than the given number of states and returns whether the result is complete,
/// which it may call again to continue. It returns whether to keep the result, which has to be complete then;
/// otherwise nothing is returned.
template <bool UseFilter, typename Operand, typename Schedule>
std::optional<Nft> compose_fast_with(
	const Operand& lhs,
	const Operand& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const bool normalize_generated,
	Schedule&& schedule
) {
	// Number of Levels and States.
	const size_t lhs_num_of_states = lhs.num_of_states();
	const size_t rhs_num_of_states = rhs.num_of_states();
	const size_t result_num_of_levels =
		lhs.levels.num_of_levels + rhs.levels.num_of_levels - (project_out_sync_levels ? (2) : 1);
	MATA_ASSERT(result_num_of_levels > 0);

	// Initialize the synchronization properties for both NFTs.
	const SynchronizationProperties lhs_sync_props(lhs, lhs_sync_level);
	const SynchronizationProperties rhs_sync_props(rhs, rhs_sync_level);

	Nft result{};
	result.levels.num_of_levels = result_num_of_levels;
	// Use composition storage without tracking inverted indices,
	// because waiting in virtual states would spoil the inverse mapping.
	// The EPSILON-composition filter mode is a part of the key of zero-level states only: after a
	// synchronized symbol both modes coincide again, so the intermediate configurations of a
	// synchronized round are shared in the LhsMayMoveAlone map.
	std::array<TwoDimensionalMap<State, false>, UseFilter ? NUMBER_OF_EPSILON_FILTER_MODES : 1> composition_storage{
		[&]<size_t... Index>(std::index_sequence<Index...>) {
			return std::array{((void) Index, TwoDimensionalMap<State, false>{lhs_num_of_states, rhs_num_of_states})...};
		}(std::make_index_sequence<UseFilter ? NUMBER_OF_EPSILON_FILTER_MODES : 1>{})
	};
	/// The state map of the zero-level configurations reached in @p epsilon_filter_mode.
	const auto storage_for{[&](const EpsilonFilterMode epsilon_filter_mode) -> TwoDimensionalMap<State, false>& {
		if constexpr (UseFilter) {
			return composition_storage[static_cast<size_t>(epsilon_filter_mode)];
		} else {
			MATA_ASSERT(epsilon_filter_mode == EpsilonFilterMode::LhsMayMoveAlone);
			return composition_storage[0];
		}
	}};
	struct WaitingKey {
		State stationary;
		State running;
		Level result_level;
		EpsilonFilterMode epsilon_filter_mode;
		bool is_lhs_waiting;
		bool operator==(const WaitingKey&) const = default;
	};
	struct WaitingKeyHash {
		size_t operator()(const WaitingKey& key) const {
			size_t hash{hash_combine(HASH_SEED, key.stationary)};
			hash = hash_combine(hash, key.running);
			hash = hash_combine(hash, key.result_level);
			hash = hash_combine(hash, key.epsilon_filter_mode);
			return hash_combine(hash, key.is_lhs_waiting);
		}
	};
	// The synchronization block is fixed for one fast composition; every other field that decides the continuation
	//  of a waiting state is in the key.
	std::unordered_map<WaitingKey, State, WaitingKeyHash> waiting_state_storage;
	struct PaddingSuffixKey {
		State target;
		size_t path_length;
		Level source_level;
		GeneratedKind kind;
		bool operator==(const PaddingSuffixKey&) const = default;
	};
	struct PaddingSuffixKeyHash {
		size_t operator()(const PaddingSuffixKey& key) const {
			size_t hash{hash_combine(HASH_SEED, key.target)};
			hash = hash_combine(hash, key.path_length);
			hash = hash_combine(hash, key.source_level);
			return hash_combine(hash, key.kind);
		}
	};
	// Maps a complete continuation to the first state of its already-built EPSILON suffix.
	std::unordered_map<PaddingSuffixKey, State, PaddingSuffixKeyHash> padding_suffix_storage;
	GeneratedStates generated{};

	// I use a queue for the worklist to process states in a breadth-first manner.
	// This helps the branch prediction in the CPU because all processed states
	// are likely to be at the same level and thus enter the same branch.
	std::queue<CompositionKey<UseFilter>> worklist;

	/**
	 * @brief Efficiently inserts a symbol post into the delta of the result NFT.
	 *
	 * @param source The source state of the transition.
	 * @param symbol_post The symbol post to insert.
	 */
	auto insert_symbol_post_to_delta = [&](const State source, SymbolPost&& symbol_post) {
		MATA_ASSERT(not symbol_post.targets.empty());
		if (normalize_generated) {
			if (symbol_post.symbol == EPSILON && result.levels[source] == 0) {
				generated.epsilon_sources.push_back(source);
			}
			generated.link(symbol_post.targets);
		}
		auto& mutable_state_post = result.delta.mutable_state_post(source);
		if (const auto symbol_post_it = mutable_state_post.find(symbol_post.symbol);
			symbol_post_it != mutable_state_post.end()) {
			// The symbol post already exists, just add the targets.
			symbol_post_it->targets.insert(symbol_post.targets);
			return;
		}
		// The symbol post does not exist.
		if (mutable_state_post.empty() || mutable_state_post.back().symbol < symbol_post.symbol) {
			// It is the greatest symbol, just add it to the end.
			mutable_state_post.push_back(std::move(symbol_post));
			return;
		}
		// Use insert method to insert at the correct position.
		mutable_state_post.insert(std::move(symbol_post));
	};

	// The result reads an EPSILON jump as EPSILON on every level it covers under RepeatSymbol, so an EPSILON chain,
	//  whose inner states have one continuation each, is one jump there.
	const bool chains_epsilon_in_one_jump{reads_jumps_v<Operand> && result_jump_mode(lhs) == JumpMode::RepeatSymbol};

	/**
	 * @brief Creates a chain of EPSILON transitions of the given length starting from the source state, a single
	 * EPSILON jump if @c chains_epsilon_in_one_jump.
	 *
	 * @param source The source state from which the EPSILON transitions will start.
	 * @param common_path_length The length of the EPSILON transition chain to create.
	 * @param kind Why the chain is created.
	 * @return The last state in the created EPSILON transition chain.
	 */
	auto create_epsilon_transition_with_common_path = [&](const State source, const size_t common_path_length,
														  const GeneratedKind kind = GeneratedKind::Padding) {
		MATA_ASSERT(source < result.num_of_states());
		State current_source = source;
		Level current_level = result.levels[current_source];
		const size_t step{chains_epsilon_in_one_jump && common_path_length > 0 ? common_path_length : 1};
		for (size_t i = 0; i < common_path_length; i += step) {
			SymbolPost symbol_post{EPSILON};
			current_level = static_cast<Level>(current_level + step);
			const State new_composition_state = result.add_state_with_level(current_level);
			if (normalize_generated) { generated.add(new_composition_state, kind); }
			MATA_ASSERT(current_level < result.levels.num_of_levels);
			symbol_post.push_back(new_composition_state);
			insert_symbol_post_to_delta(current_source, std::move(symbol_post));
			current_source = new_composition_state;
		}
		return current_source;
	};

	// Share a suffix only when its sole target and every property of the path match; equal-looking prefixes are not
	//  enough. Multi-target paths keep their existing common prefix within one expansion.
	auto connect_epsilon_path = [&](const State source, const size_t common_path_length, const GeneratedKind kind,
									SymbolPost&& symbol_post) {
		MATA_ASSERT(!symbol_post.targets.empty());
		if (common_path_length == 0 || symbol_post.targets.size() != 1) {
			const State internal_state = create_epsilon_transition_with_common_path(source, common_path_length, kind);
			insert_symbol_post_to_delta(internal_state, std::move(symbol_post));
			return;
		}

		const State target{symbol_post.targets.front()};
		const PaddingSuffixKey key{target, common_path_length, result.levels[source], kind};
		if (const auto it{padding_suffix_storage.find(key)}; it != padding_suffix_storage.end()) {
			SymbolPost first_transition{EPSILON};
			first_transition.push_back(it->second);
			insert_symbol_post_to_delta(source, std::move(first_transition));
			return;
		}

		const State first_state{static_cast<State>(result.num_of_states())};
		const State internal_state = create_epsilon_transition_with_common_path(source, common_path_length, kind);
		insert_symbol_post_to_delta(internal_state, std::move(symbol_post));
		padding_suffix_storage.emplace(key, first_state);
	};

	/**
	 * @brief Creates an EPSILON transition from source to target, possibly with a common path in between, or one
	 *  EPSILON jump if @c chains_epsilon_in_one_jump.
	 * @param source The source state of the EPSILON transition.
	 * @param target The target state of the EPSILON transition.
	 */
	auto create_epsilon_transition_with_target = [&](const State source, const State target) {
		MATA_ASSERT(source < result.num_of_states() && target < result.num_of_states());
		const Level source_level = result.levels[source];
		const Level target_level = result.levels[target];
		const size_t common_path_length =
			(target_level == 0 ? result.levels.num_of_levels : target_level) - source_level - 1;
		SymbolPost symbol_post{EPSILON};
		symbol_post.insert(target);
		if (chains_epsilon_in_one_jump) {
			insert_symbol_post_to_delta(source, std::move(symbol_post));
			return;
		}
		connect_epsilon_path(source, common_path_length, GeneratedKind::Padding, std::move(symbol_post));
	};

	/**
	 * @brief Creates a new composition state for the given pair of states, if it does not already exist.
	 *
	 * @param first The first state (from lhs or rhs).
	 * @param second The second state (from rhs or lhs).
	 * @param level The level of the new composition state.
	 * @param is_first_lhs If true, @p first is from the lhs NFT; otherwise, it is from the rhs NFT.
	 * @param epsilon_filter_mode The EPSILON-filter mode the pair is reached in; only zero-level states
	 *                            are split by the mode, which therefore defaults to the mode shared by
	 *                            all synchronized rounds.
	 * @param composition_state_to_add If provided, this is the state to be added to the result NFT;
	 *                                 if not provided, a new state will be created.
	 *
	 * @return The composition state for the given pair of states.
	 */
	auto create_composition_state = [&](const State first, const State second, const Level level,
										const bool is_first_lhs = true,
										const EpsilonFilterMode epsilon_filter_mode =
											EpsilonFilterMode::LhsMayMoveAlone,
										const State composition_state_to_add = Limits::max_state) {
		const auto key = is_first_lhs ? std::make_pair(first, second) : std::make_pair(second, first);
		MATA_ASSERT(
			level == 0 || epsilon_filter_mode == EpsilonFilterMode::LhsMayMoveAlone,
			"Only zero-level configurations are split by the EPSILON filter mode"
		);

		TwoDimensionalMap<State, false>& storage = storage_for(epsilon_filter_mode);
		const State next_state = composition_state_to_add != Limits::max_state
									 ? composition_state_to_add
									 : static_cast<State>(result.num_of_states());
		const auto [new_state, inserted]{storage.insert_if_absent(key.first, key.second, next_state)};
		if (!inserted) {
			MATA_ASSERT(result.levels[new_state] == level);
			return new_state;
		}
		MATA_ASSERT(composition_state_to_add == Limits::max_state || result.levels[composition_state_to_add] == level);

		// The state must not be created before the insertion above: a duplicate configuration must leave the result
		// alone.
		if (composition_state_to_add == Limits::max_state) { result.add_state_with_level(level); }
		if (level == 0) {
			// If the level is zero, check for final states and add the state to the worklist.
			if ((is_first_lhs && lhs.final.contains(first) && rhs.final.contains(second)) ||
				(!is_first_lhs && rhs.final.contains(first) && lhs.final.contains(second))) {
				result.final.insert(new_state);
			}
		}
		worklist.push({key.first, key.second, new_state, epsilon_filter_mode});
		return new_state;
	};

	auto intern_waiting_state = [&](const State stationary, const State running, const Level result_level,
									const bool is_lhs_waiting, const EpsilonFilterMode epsilon_filter_mode,
									std::queue<std::pair<State, State>>& waiting_worklist) {
		const WaitingKey key{stationary, running, result_level, epsilon_filter_mode, is_lhs_waiting};
		auto [it, inserted]{waiting_state_storage.try_emplace(key, Limits::max_state)};
		if (inserted) {
			it->second = result.add_state_with_level(result_level);
			if (normalize_generated) { generated.add(it->second, GeneratedKind::Waiting); }
			waiting_worklist.emplace(it->second, running);
		}
		MATA_ASSERT(result.levels[it->second] == result_level);
		return it->second;
	};

	// Composing two two-level NFTs on the output of the LHS and the input of the RHS with the synchronization level
	//  projected out, a pair of an LHS state on its synchronization level and an RHS zero-level state is only
	//  synchronized: its post has, for every LHS move `s` to `q'` and RHS move `s` to `m`, the moves of `m` to
	//  `r'`, each to the pair `(q', r')`. These (q', m) pairs, with every `m` of one move replaced by one RHS state
	//  with the same move, determine the post, so pairs with the same ones share one state. Composing with a replace
	//  transducer, whose states between its two levels mostly have the same move, builds a state for every
	//  transition of the result otherwise. Pairs with DONT_CARE, which synchronizes apart, are built as before.
	const bool shares_round_ends{
		std::is_same_v<Operand, Nft> && project_out_sync_levels && lhs.levels.num_of_levels == 2 &&
		lhs_sync_level == 1 && rhs.levels.num_of_levels == 2 && rhs_sync_level == 0
	};
	// Created when the result reaches ROUND_END_SHARING_STATES states: a smaller composition shares few states and
	//  pays more for the keys than it saves, and the pairs built before then are only not shared.
	std::optional<std::conditional_t<std::is_same_v<Operand, Nft>, SameMoveRepresentatives, int>> rhs_representatives{};
	bool sharing_off_{false};
	// Most keys are one (q', m) pair, kept in a map like that of the composition states; the others by their pairs.
	std::optional<TwoDimensionalMap<State, false>> single_pair_round_ends{};
	struct RoundEndKeyHash {
		size_t operator()(const std::vector<State>& key) const { return hash_range(key.begin(), key.end()); }
	};
	std::unordered_map<std::vector<State>, State, RoundEndKeyHash> round_end_states{};
	std::vector<std::pair<State, State>> round_end_pairs{};
	std::vector<State> round_end_key{};
	// DONT_CARE and EPSILON sort last in a state post.
	static_assert(DONT_CARE + 1 == EPSILON, "DONT_CARE and EPSILON are expected to sort last in a state post");
	const auto reads_dont_care{[](const StatePost& state_post) {
		auto it{state_post.end()};
		for (int checked{0}; checked < 2 && it != state_post.begin(); ++checked) {
			if ((--it)->symbol == DONT_CARE) { return true; }
		}
		return false;
	}};

	/**
	 * @brief The composition state of the pair of @p lhs_state on the LHS synchronization level and the zero-level
	 *  @p rhs_state, shared with the pairs that have the same post; only when @c shares_round_ends.
	 */
	auto create_round_end_state = [&](const State lhs_state, const State rhs_state) -> State {
		if constexpr (std::is_same_v<Operand, Nft>) {
			if (!rhs_representatives.has_value()) {
				if (!sharing_off_ && result.delta.num_of_states() < ROUND_END_SHARING_STATES) {
					return create_composition_state(lhs_state, rhs_state, 1);
				}
				if (!sharing_off_) {
					size_t level1_states{0};
					size_t level1_distinct_posts{0};
					{
						std::unordered_set<uint64_t> seen{};
						seen.reserve(rhs_num_of_states);
						for (State s{0}; s < rhs_num_of_states; ++s) {
							if (rhs.levels[s] != 1) { continue; }
							const StatePost& post{rhs.delta[s]};
							if (post.size() != 1 || post.front().targets.size() != 1) { continue; }
							++level1_states;
							seen.insert(
								(static_cast<uint64_t>(post.front().targets.front()) << 32) | post.front().symbol
							);
						}
						level1_distinct_posts = seen.size();
					}
					if (level1_distinct_posts * 3 >= level1_states * 2) { sharing_off_ = true; }
				}
				if (sharing_off_) { return create_composition_state(lhs_state, rhs_state, 1); }
				rhs_representatives.emplace(rhs);
				single_pair_round_ends.emplace(lhs_num_of_states, rhs_num_of_states);
			}
			TwoDimensionalMap<State, false>& storage{storage_for(EpsilonFilterMode::LhsMayMoveAlone)};
			if (const State existing{storage.get(lhs_state, rhs_state)};
				existing != TwoDimensionalMap<State, false>::no_value) {
				return existing;
			}
			const StatePost& lhs_post{lhs.delta[lhs_state]};
			const StatePost& rhs_post{rhs.delta[rhs_state]};
			if (reads_dont_care(lhs_post) || reads_dont_care(rhs_post)) {
				return create_composition_state(lhs_state, rhs_state, 1);
			}
			// The (q', m) pairs, sorted and without duplicates; EPSILON does not synchronize with EPSILON.
			round_end_pairs.clear();
			for (const SymbolPost& lhs_symbol_post : lhs_post) {
				if (lhs_symbol_post.symbol == EPSILON) { continue; }
				const auto rhs_symbol_post{rhs_post.find(lhs_symbol_post.symbol)};
				if (rhs_symbol_post == rhs_post.end()) { continue; }
				for (const State lhs_target : lhs_symbol_post.targets) {
					for (const State rhs_target : rhs_symbol_post->targets) {
						round_end_pairs.emplace_back(lhs_target, (*rhs_representatives)(rhs_target));
					}
				}
			}
			if (round_end_pairs.size() > 1) {
				std::ranges::sort(round_end_pairs);
				round_end_pairs.erase(
					std::unique(round_end_pairs.begin(), round_end_pairs.end()), round_end_pairs.end()
				);
			}
			if (round_end_pairs.size() == 1) {
				const auto [lhs_target, rhs_target]{round_end_pairs.front()};
				const auto [shared, inserted]{single_pair_round_ends->insert_if_absent(
					lhs_target, rhs_target, static_cast<State>(result.num_of_states())
				)};
				if (!inserted) {
					storage.insert(lhs_state, rhs_state, shared);
					return shared;
				}
				return create_composition_state(lhs_state, rhs_state, 1);
			}
			round_end_key.clear();
			for (const auto& [lhs_target, rhs_target] : round_end_pairs) {
				round_end_key.push_back(lhs_target);
				round_end_key.push_back(rhs_target);
			}
			const auto [shared, inserted]{
				round_end_states.try_emplace(round_end_key, static_cast<State>(result.num_of_states()))
			};
			if (!inserted) {
				storage.insert(lhs_state, rhs_state, shared->second);
				return shared->second;
			}
			return create_composition_state(lhs_state, rhs_state, 1);
		} else {
			return create_composition_state(lhs_state, rhs_state, 1);
		}
	};

	// Reused by every synchronization, which keeps their buffers. Neither use nests: synchronize() is not reached from
	//  its own iteration, and combine_targets() not from its own.
	mata::utils::SynchronizedUniversalIterator<StatePost::const_iterator> sync_iterator(2);
	mata::utils::SynchronizedExistentialIterator<StatePost::const_iterator> moving_sync_iterator{};

	/**
	 * @brief Perform the synchronization of the LHS and RHS at the given state pair.
	 *
	 * @param composition_state The state in the composition NFT from which the synchronization result will proceed.
	 * @param lhs_state The state in the LHS NFT being synchronized.
	 * @param rhs_state The state in the RHS NFT being synchronized.
	 * @param reconnect If true, the synchronization will use the specified symbol on the resulting
	 *                  synchronization transition, virtually reconnecting the predecessors of
	 *                  the synchronization level to its successors; otherwise, it will simply
	 *                  synchronize and keep or remove the synchronization level depending on
	 *                  the project_out_sync_levels flag.
	 * @param reconnection_symbol The symbol to use for the reconnection transition if reconnect is true.
	 */
	auto synchronize = [&](const State composition_state, const State lhs_state, const State rhs_state,
						   const bool reconnect = false, const Symbol reconnection_symbol = Limits::max_symbol) {
		const Level composition_state_level = result.levels[composition_state];
		// A reconnection ends the round, as neither operand has a level after the synchronization one, also when it
		//  follows a jump into the synchronization level.
		const auto composition_target_level =
			reconnect ? Level{0} : static_cast<Level>((composition_state_level + 1) % result.levels.num_of_levels);
		// When projecting out the synchronization levels, and we do not want to connect their
		// predecessors to their successors, we simply perform the synchronization, note the reached targets,
		// and remove (vanish) the synchronization level and its transition from the result NFT.
		const bool vanish_sync_level = !reconnect && project_out_sync_levels;
		std::optional<SymbolPost> reconnection_post{};
		bool reconnection_targets_unordered{false};
		if (reconnect) { reconnection_post.emplace(reconnection_symbol); }

		// Helper function to combine LHS and RHS targets over the given symbol.
		auto combine_targets = [&](const SmallStateSet& lhs_sync_targets, const SmallStateSet& rhs_sync_targets,
								   const Symbol symbol) {
			if (!vanish_sync_level) {
				// Do a standard combination of targets. Reconnection maps every match to one symbol, so collect all its
				//  targets in one post instead of merging that post into the delta once per match.
				if (reconnect) {
					for (const State lhs_sync_target : lhs_sync_targets) {
						for (const State rhs_sync_target : rhs_sync_targets) {
							const State target{
								create_composition_state(lhs_sync_target, rhs_sync_target, composition_target_level)
							};
							if (!reconnection_post->targets.empty()) {
								if (reconnection_post->targets.back() == target) { continue; }
								if (reconnection_post->targets.back() > target) {
									reconnection_targets_unordered = true;
								}
							}
							reconnection_post->targets.push_back(target);
						}
					}
					return;
				}
				SymbolPost symbol_post{symbol};
				for (const State lhs_sync_target : lhs_sync_targets) {
					for (const State rhs_sync_target : rhs_sync_targets) {
						symbol_post.insert(
							create_composition_state(lhs_sync_target, rhs_sync_target, composition_target_level)
						);
					}
				}
				insert_symbol_post_to_delta(composition_state, std::move(symbol_post));
				return;
			}

			// The synchronization level will vanish.
			// We know that there is at least one transition in LHS or RHS after the synchronization.
			// We are going to use those transitions to connect composition_state to their targets.
			const bool is_remaining_transition_in_lhs = lhs_sync_level + 1 < lhs.levels.num_of_levels;
			MATA_ASSERT(is_remaining_transition_in_lhs || rhs_sync_level + 1 < rhs.levels.num_of_levels);

			const SmallStateSet& moving_sync_targets =
				is_remaining_transition_in_lhs ? lhs_sync_targets : rhs_sync_targets;
			const SmallStateSet& static_sync_targets =
				is_remaining_transition_in_lhs ? rhs_sync_targets : lhs_sync_targets;
			const Operand& moving_nft = is_remaining_transition_in_lhs ? lhs : rhs;
			const Level moving_sync_level = is_remaining_transition_in_lhs ? lhs_sync_level : rhs_sync_level;
			const bool moving_jumps{jumps_after_sync(moving_nft)};

			// The targets of one move of the moving side, each paired with every static target.
			const auto add_moving_targets = [&](SymbolPost& symbol_post, const SymbolPost& moving_next_targets) {
				for (const State moving_next_target : moving_next_targets.targets) {
					// A jump from the level after the vanished synchronization level spans as many result levels;
					//  any other transition ends on the composition target level.
					Level target_level{composition_target_level};
					if (moving_jumps) {
						const Level moving_next_level{moving_nft.levels[moving_next_target]};
						target_level = static_cast<Level>(
							(composition_state_level +
							 (moving_next_level == 0 ? moving_nft.levels.num_of_levels : moving_next_level) -
							 moving_sync_level - 1) %
							result.levels.num_of_levels
						);
					}
					for (const State static_sync_target : static_sync_targets) {
						symbol_post.insert(create_composition_state(
							moving_next_target, static_sync_target, target_level, is_remaining_transition_in_lhs
						));
					}
				}
			};
			// Mostly one target: its post is already merged by symbol, so it needs no synchronized iteration.
			if (moving_sync_targets.size() == 1) {
				for (const SymbolPost& moving_next_targets : moving_nft.delta[moving_sync_targets.front()]) {
					SymbolPost symbol_post{moving_next_targets.symbol};
					add_moving_targets(symbol_post, moving_next_targets);
					insert_symbol_post_to_delta(composition_state, std::move(symbol_post));
				}
				return;
			}
			moving_sync_iterator.reset(moving_sync_targets.size());
			for (const State moving_sync_target : moving_sync_targets) {
				mata::utils::push_back(moving_sync_iterator, moving_nft.delta[moving_sync_target]);
			}
			while (moving_sync_iterator.advance()) {
				const std::vector<StatePost::const_iterator>& same_symbol_posts{moving_sync_iterator.get_current()};
				MATA_ASSERT(!same_symbol_posts.empty());
				SymbolPost symbol_post{same_symbol_posts[0]->symbol};
				for (const auto& moving_next_targets : same_symbol_posts) {
					add_moving_targets(symbol_post, *moving_next_targets);
				}
				insert_symbol_post_to_delta(composition_state, std::move(symbol_post));
			}
		};

		// Helper function to perform synchronization on DONT_CARE transitions.
		auto synchronization_on_dont_care = [&](const State dont_care_state, const State other_state,
												const bool is_dont_care_lhs) {
			const Operand& dont_care_nft = is_dont_care_lhs ? lhs : rhs;
			const Operand& other_nft = is_dont_care_lhs ? rhs : lhs;

			auto dont_care_sync_it = dont_care_nft.delta[dont_care_state].find(DONT_CARE);
			if (dont_care_sync_it != dont_care_nft.delta[dont_care_state].end()) {
				for (const SymbolPost& symbol_post : other_nft.delta[other_state]) {
					// DONT_CARE is not synchronized with EPSILON, and DONT_CARE with DONT_CARE has been synchronized
					//  by the synchronized iterator already.
					if (symbol_post.symbol == EPSILON || symbol_post.symbol == DONT_CARE) { continue; }
					const Symbol symbol = reconnect ? reconnection_symbol : symbol_post.symbol;
					if (is_dont_care_lhs) {
						combine_targets(dont_care_sync_it->targets, symbol_post.targets, symbol);
					} else {
						combine_targets(symbol_post.targets, dont_care_sync_it->targets, symbol);
					}
				}
			}
		};

		// The body of the synchronization.
		sync_iterator.reset();
		mata::utils::push_back(sync_iterator, lhs.delta[lhs_state]);
		mata::utils::push_back(sync_iterator, rhs.delta[rhs_state]);
		while (sync_iterator.advance()) {
			const std::vector<StatePost::const_iterator>& same_symbol_posts{sync_iterator.get_current()};
			MATA_ASSERT(same_symbol_posts.size() == 2); // One move per state in the pair.
			const Symbol symbol = reconnect ? reconnection_symbol : same_symbol_posts[0]->symbol;

			if (same_symbol_posts[0]->symbol == EPSILON) {
				// We don't want to synchronize EPSILON with EPSILON.
				// This creates a redundant EPSILON transitions in this implementation.
				// This is an optimization according to https://cs.nyu.edu/~mohri/pub/nway.pdf Figure 3.
				continue;
			}
			combine_targets(same_symbol_posts[0]->targets, same_symbol_posts[1]->targets, symbol);
		}

		synchronization_on_dont_care(lhs_state, rhs_state, true);
		synchronization_on_dont_care(rhs_state, lhs_state, false);
		if (reconnection_post && !reconnection_post->targets.empty()) {
			if (reconnection_targets_unordered) { reconnection_post->targets.sort_and_rmdupl(); }
			insert_symbol_post_to_delta(composition_state, std::move(*reconnection_post));
		}
	};

	/**
	 * @brief Copy transitions from the copy NFT to the composition NFT.
	 *
	 * @param composition_state The source state in the composition NFT from which the transitions will be connected.
	 * @param copy_state The state in the copy NFT from which the transitions will be copied.
	 * @param stationar_state The state in the other NFT (the stationary NFT) that does not move.
	 * @param is_copy_state_lhs If true, the copy_state is from the LHS NFT; otherwise, it is from the RHS NFT.
	 * @param waiting_worklist If set, the function is called from the waiting simulation,
	 *                         meaning that we are waiting in the virtual loop at the stationary state,
	 *                         and we will use the waiting_worklist to store the next state pairs.
	 */
	auto copy_transition = [&](const State composition_state, const State copy_state, const State stationar_state,
							   const bool is_copy_state_lhs,
							   const EpsilonFilterMode epsilon_filter_mode = EpsilonFilterMode::LhsMayMoveAlone,
							   std::queue<std::pair<State, State>>* waiting_worklist = nullptr) {
		const auto& copy_sync_props = is_copy_state_lhs ? lhs_sync_props : rhs_sync_props;
		const auto& stationar_sync_props = is_copy_state_lhs ? rhs_sync_props : lhs_sync_props;
		const Operand& copy_nft = copy_sync_props.nft;
		const Level composition_state_level = result.levels[composition_state];
		const Level copy_state_level = copy_nft.levels[copy_state];
		const Level stationar_state_level = stationar_sync_props.nft.levels[stationar_state];
		const Level copy_sync_level = copy_sync_props.sync_level;

		// It may happen that
		// 1) we want to project out synchronization levels,
		// 2) there are no transitions after the synchronization level in both NFTs, and
		// 3) targets of the copy_state are at the synchronization level.
		// In this case, we are going to need to perform synchronization here and use
		// the copied transitions to connect directly to the next zero-level states.
		const bool handle_synchronization_in_place =
			project_out_sync_levels && stationar_sync_props.num_of_levels_after_sync == 0 &&
			copy_sync_props.num_of_levels_after_sync == 0 &&
			(!is_copy_state_lhs || stationar_sync_props.num_of_levels_before_sync == 0) &&
			(waiting_worklist != nullptr || stationar_state_level == stationar_sync_props.sync_level);

		const StatePost& copy_state_post{copy_nft.delta[copy_state]};
		// The copied moves mostly all land in the post of composition_state: reserve it once instead of growing it
		//  one symbol at a time.
		if (copy_state_post.size() > 1) {
			if (StatePost& composition_post{result.delta.mutable_state_post(composition_state)};
				composition_post.empty()) {
				composition_post.reserve(copy_state_post.size());
			}
		}
		for (const SymbolPost& copy_symbol_post : copy_state_post) {
			SymbolPost symbol_post{copy_symbol_post.symbol};
			for (const State copy_target : copy_symbol_post.targets) {
				if (copy_symbol_post.symbol == EPSILON && copy_state_level == 0 && copy_nft.levels.num_of_levels != 1 &&
					copy_nft.levels[copy_target] == 0) {
					// Skip fast EPSILON transitions.
					continue;
				}

				const Level target_level = copy_nft.levels[copy_target];
				// It makes sense to continue only if we believe that we will not get stuck
				// later due to an inability to synchronize. When this function is called
				// from the waiting simulation, we are interested in only synchronizations on EPSILON.
				// Undefined marks both a target past its synchronization level (or ending the round), which always
				// continues, and a dead end on or before it, which never synchronizes; only the level tells them apart.
				// Until the copied side passes its synchronization level, neither has the stationary one, so both
				//  read their next synchronization symbols in this round and must share one.
				const bool can_synchronize_in_the_future =
					target_level == 0 || target_level > copy_sync_level ||
					(waiting_worklist != nullptr
						 ? exist_intersection(
							   copy_sync_props.sync_type(copy_target), SynchronizationType::OnlyOnEpsilon
						   )
						 : exist_synchronization(
							   stationar_sync_props.sync_type(stationar_state), copy_sync_props.sync_type(copy_target)
						   ) && copy_sync_props.may_share_a_symbol(copy_target, stationar_sync_props, stationar_state));
				if (!can_synchronize_in_the_future) {
					// There is no way we would be able to synchronize in the future.
					// We do not need to explore this path further.
					continue;
				}

				const size_t trans_len =
					(target_level == 0 ? copy_nft.levels.num_of_levels : target_level) - copy_state_level;
				MATA_ASSERT(target_level == 0 || target_level > copy_state_level);
				MATA_ASSERT(trans_len > 0);

				if (handle_synchronization_in_place && target_level == copy_sync_level) {
					// The target is at the synchronization level that will be projected out.
					// We know that there are no transitions after the synchronization level
					// in any of the NFTs. Therefore, we must perform the synchronization here
					// and connect this transition directly to the next zero-level state.
					if (waiting_worklist != nullptr) {
						// We have been called from the waiting simulation.
						// We are waiting in the stationary state.
						// During this, only EPSILON synchronizations are allowed.
						const auto& copy_eps_symbol_post = copy_nft.delta[copy_target].find(EPSILON);
						// A dead end never gets here: its type has no EPSILON.
						MATA_ASSERT(copy_eps_symbol_post != copy_nft.delta[copy_target].end());
						for (const State sync_target : copy_eps_symbol_post->targets) {
							MATA_ASSERT(copy_nft.levels[sync_target] == 0);
							symbol_post.insert(create_composition_state(
								sync_target, stationar_state, 0, is_copy_state_lhs, epsilon_filter_mode
							));
						}
						// We do not need to add new pairs to the waiting_worklist,
						// because, if necessary, they have already been added to the main
						// worklist by the create_composition_state function.
					} else {
						// We encountered a standard synchronization and need to synchronize the LHS and RHS.
						// Call the synchronization function with the reconnection parameters set.
						// This point can be reached only if there is not transition in the LHS and we are
						// copying transitions from the RHS, or if the synchronization in the RHS occurs
						// on the 0-level, and we are copying transitions from the LHS.
						MATA_ASSERT(!is_copy_state_lhs || rhs_sync_level == 0);
						if (!is_copy_state_lhs) {
							synchronize(composition_state, stationar_state, copy_target, true, copy_symbol_post.symbol);
						} else {
							synchronize(composition_state, copy_target, stationar_state, true, copy_symbol_post.symbol);
						}
					}
				} else {
					// We are not at a synchronization point.
					// We just need to copy the transition.
					const auto new_composition_state_level =
						static_cast<Level>((composition_state_level + trans_len) % result.levels.num_of_levels);
					if (waiting_worklist != nullptr && new_composition_state_level != 0) {
						// We are not connecting to the zero-level state, and we were
						// called from the waiting simulation. Therefore, we need to create an auxiliary state
						// that will not be tracked in the composition_storage. We cannot use composition_storage
						// because, while waiting in the stationary state, we are not exactly at that state,
						// but rather in virtual (nonexistent) states of the waiting loop over it.
						// A waiting state is expanded once: a cache hit only adds the transition.
						const State new_composition_state{intern_waiting_state(
							stationar_state, copy_target, new_composition_state_level, !is_copy_state_lhs,
							epsilon_filter_mode, *waiting_worklist
						)};
						// A cached waiting state can be smaller than a target added before it.
						symbol_post.insert(new_composition_state);
					} else {
						// Just copy this transition.
						symbol_post.insert(
							shares_round_ends && is_copy_state_lhs && new_composition_state_level == 1 &&
									target_level == lhs_sync_level && stationar_state_level == 0
								? create_round_end_state(copy_target, stationar_state)
								: create_composition_state(
									  copy_target, stationar_state, new_composition_state_level, is_copy_state_lhs,
									  epsilon_filter_mode
								  )
						);
					}
				}
			}
			if (!symbol_post.targets.empty()) {
				insert_symbol_post_to_delta(composition_state, std::move(symbol_post));
			}
		}
	};

	/**
	 * @brief Models the "waiting" in one of the NFTs when it cannot synchronize
	 * with the other NFT doe to a lacking EPSILON on the synchronization level.
	 *
	 * For example, if there is an EPSILON transition at the synchronization level
	 * in the RHS, and the LHS cannot synchronize on it, then the LHS must "wait"
	 * in its root (zero-level) state that precedes the synchronization. Meanwhile,
	 * the RHS continues from its corresponding root state, traversing the problematic
	 * EPSILON synchronization to the next zero-level state. The RHS behaves as if it
	 * is interleaving with the LHS transitions (LHS transitions always occur before RHS
	 * transitions), but it will insert an EPSILON for each such transition from the LHS.
	 *
	 * A special case arises when we want to project out synchronization levels,
	 * but there are no transitions following them in either the LHS or RHS (i.e.,
	 * the synchronization level is the last level in both NFTs). In this situation,
	 * one state before the synchronization level, we need to connect the successors
	 * of such states to the zero-level state that follows the synchronization level.
	 *
	 * @param composition_root_state The root state of the composition NFT.
	 * @param waiting_root_state The root state of the NFT that is waiting (either LHS or RHS).
	 * @param running_root_state The root state of the NFT that is running (either LHS or RHS).
	 * @param is_lhs_waiting If true, the waiting root is from the LHS;
	 *                       otherwise, it is from the RHS.
	 * @param epsilon_filter_mode The EPSILON-filter mode the zero-level successors of this one-sided
	 *                            move are reached in.
	 */
	auto model_waiting = [&](const State composition_root_state, const State waiting_root_state,
							 const State running_root_state, const bool is_lhs_waiting,
							 const EpsilonFilterMode epsilon_filter_mode) {
		const auto& running_sync_props = is_lhs_waiting ? rhs_sync_props : lhs_sync_props;
		const auto& waiting_sync_props = is_lhs_waiting ? lhs_sync_props : rhs_sync_props;
		const Level sync_level = running_sync_props.sync_level;
		const auto& running_levels = running_sync_props.nft.levels;
		const auto& running_delta = running_sync_props.nft.delta;
		const size_t running_num_of_levels = running_sync_props.nft.levels.num_of_levels;
		const size_t running_trans_after_sync = running_sync_props.num_of_levels_after_sync;
		const size_t waiting_trans_before_sync = waiting_sync_props.num_of_levels_before_sync;
		const size_t waiting_trans_after_sync = waiting_sync_props.num_of_levels_after_sync;
		// EPSILON synchronization is handled differently here than in the main loop.
		// To avoid redundant transitions caused by early branching, we replace each
		// EPSILON synchronization with N EPSILON transitions, where:
		// - Add waiting_trans_before_sync to N if NOT waiting in LHS
		//   (RHS transitions go after LHS, just before the synchronization).
		// - Add waiting_trans_after_sync to N if waiting in LHS, or if there are no
		//   running transitions after the synchronization.
		// - Add 1 to N if synchronization levels are NOT being projected out.
		// The first N-1 EPSILON transitions are common for all targets,
		// and only the last EPSILON transition is used to connect to the appropriate targets.

		const size_t num_of_epsilons_to_replace_sync =
			((is_lhs_waiting ? 0 : waiting_trans_before_sync) +
			 ((is_lhs_waiting || running_trans_after_sync == 0) ? waiting_trans_after_sync : 0) +
			 (project_out_sync_levels ? 0 : 1));

		// A special case we need to handle here.
		// In some cases, the running NFT has only one level.
		// This can happen when applying NFA to NFT. In that case,
		// we can and need to simply add EPSILON transitions to the targets
		// of the EPSILON transitions from the running root state.
		if (running_num_of_levels == 1) {
			// The EPSILON move of a one-level operand is a whole round of EPSILON in the result, however many
			//  EPSILONs would replace a synchronization elsewhere; none, e.g., when the LHS waits on its last
			//  level, which is the projected synchronization level.
			const auto epsilon_target_it = running_delta[running_root_state].find(EPSILON);
			// There has to be some EPSILON transition. Otherwise, there would be no reason to wait.
			MATA_ASSERT(epsilon_target_it != running_delta[running_root_state].end());
			const StateSet new_composition_targets;
			const State new_composition_state =
				create_epsilon_transition_with_common_path(composition_root_state, result.levels.num_of_levels - 1);
			SymbolPost symbol_post{EPSILON};
			for (const State epsilon_target : epsilon_target_it->targets) {
				MATA_ASSERT(running_levels[epsilon_target] == 0);
				symbol_post.insert(
					create_composition_state(waiting_root_state, epsilon_target, 0, is_lhs_waiting, epsilon_filter_mode)
				);
			}
			// This function ensures that the transitions are added in the most optimal way.
			// It creates one common path for all targets and then use only the last transitions of
			// that path to connect to all targets.
			insert_symbol_post_to_delta(new_composition_state, std::move(symbol_post));
			return;
		}

		// Initialization of the local worklist.
		// I chose to use a queue instead of a stack to help the branch predictor
		// with conditions inside the loop. With the queue, the algorithm hits the
		// same branch more often, because all states being explored advance "together".
		std::queue<std::pair<State, State>> worklist;
		State first_composition_state = composition_root_state;
		if (is_lhs_waiting && waiting_trans_before_sync > 0) {
			// Since LHS is waiting and LHS transitions have to be put before
			// RHS transitions, we now add waiting_trans_before_sync EPSILON
			// transitions. Doing this here simplifies the conditions in the loop below.
			first_composition_state =
				create_epsilon_transition_with_common_path(composition_root_state, waiting_trans_before_sync);
		}
		worklist.emplace(first_composition_state, running_root_state);

		// The main loop of the waiting simulation.
		while (!worklist.empty()) {
			auto [composition_state, running_state] = worklist.front();
			worklist.pop();
			const Level running_state_level = running_levels[running_state];
			// If the synchronization level is on 0. Than we can be careful to not use it
			// again when encountering next zero-level states in the running NFT.
			const bool first_running_transition =
				(running_state == running_root_state && composition_state == first_composition_state);
			const bool is_sync_level =
				running_state_level == sync_level && (running_state_level != 0 || first_running_transition);
			if (is_sync_level) {
				// We are at the synchronization level.
				const bool is_last_running_transition =
					(running_state_level == running_sync_props.nft.levels.num_of_levels - 1);

				// It cannot happen that the synchronization level is projected out
				// and there are no other transitions to add before reaching the next zero-level state.
				// This is because such a scenario would already be handled by the copy_transition function.
				MATA_ASSERT(
					!project_out_sync_levels || !is_last_running_transition || waiting_trans_after_sync > 0 ||
					(!is_lhs_waiting && waiting_sync_props.num_of_levels_before_sync > 0)
				);

				// Do the EPSILON synchronization.
				// We cannot use the synchronize function here, because we want to
				// focus only on the EPSILON transitions.
				const auto& running_epsilon_post_it = running_delta[running_state].find(EPSILON);
				// There should be an EPSILON transition. It has been told by the SynchronizationType.
				MATA_ASSERT(running_epsilon_post_it != running_delta[running_state].end());

				// The synchronization is replaced by N EPSILON transitions. Build their common N-1 prefix only after
				// the
				//  targets are known, so a single-target path can share the whole suffix with an earlier expansion.
				const size_t common_path_length{
					num_of_epsilons_to_replace_sync > 0 ? num_of_epsilons_to_replace_sync - 1 : 0
				};
				const Level synchronized_source_level{
					static_cast<Level>(result.levels[composition_state] + common_path_length)
				};
				SymbolPost epsilon_symbol_post{EPSILON};
				for (const State running_epsilon_target : running_epsilon_post_it->targets) {
					if (running_state_level == 0 && running_num_of_levels != 1 &&
						running_levels[running_epsilon_target] == 0) {
						// Skip fast EPSILON transitions.
						continue;
					}
					MATA_ASSERT(
						running_levels[running_epsilon_target] == 0 ||
						running_levels[running_epsilon_target] > running_state_level
					);
					if (num_of_epsilons_to_replace_sync == 0 && !is_last_running_transition) {
						// This synchronization level is being projected out (it will vanish).
						// There are no EPSILON transitions to add before or after the synchronization level.
						// However, we are sure, that there will be a least one "running" transition after this.
						worklist.emplace(composition_state, running_epsilon_target);
					} else if (is_last_running_transition) {
						// We are connecting to the zero-level state, therefore we have to
						// create a new composition state that will be put into the main worklist
						// (side effect of the create_composition_state).
						MATA_ASSERT(synchronized_source_level + 1 == result.levels.num_of_levels);
						MATA_ASSERT(
							synchronized_source_level + (num_of_epsilons_to_replace_sync >= 1 ? 1 : 0) ==
							result.levels.num_of_levels
						);
						epsilon_symbol_post.insert(create_composition_state(
							waiting_root_state, running_epsilon_target, 0, is_lhs_waiting, epsilon_filter_mode
						));
					} else {
						// We are connecting to the next state in the waiting loop,
						// so we simply add a transition to the next state and
						// continue the waiting.
						MATA_ASSERT(synchronized_source_level + 1 < result.levels.num_of_levels);
						const State new_composition_state{intern_waiting_state(
							waiting_root_state, running_epsilon_target, synchronized_source_level + 1, is_lhs_waiting,
							epsilon_filter_mode, worklist
						)};
						// A cached waiting state can be smaller than a target added before it.
						epsilon_symbol_post.insert(new_composition_state);
					}
				}
				if (!epsilon_symbol_post.targets.empty()) {
					connect_epsilon_path(
						composition_state, common_path_length, GeneratedKind::ProjectedBridge,
						std::move(epsilon_symbol_post)
					);
				}
			} else if (running_state_level == 0 && !first_running_transition) {
				// We are at a leaf zero-level state in the running NFT.
				// We will create a connection to the zero-level state in the composition NFT
				// and continue exploring that state in the main composition loop
				// (i.e., we push it to the main worklist, if not already visited).
				// Note: This situation can only occur if the waiting NFT is the RHS,
				// because RHS transitions follow LHS transitions. Moreover, the last
				// transition in the running LHS NFT should not be at the synchronization
				// level; otherwise, it would be handled by the condition above.
				MATA_ASSERT(!is_lhs_waiting);
				MATA_ASSERT(sync_level != running_sync_props.nft.levels.num_of_levels - 1);
				MATA_ASSERT(waiting_trans_after_sync > 0);
				MATA_ASSERT(
					(result.levels[composition_state] + waiting_trans_after_sync) == result.levels.num_of_levels
				);
				create_epsilon_transition_with_target(
					composition_state,
					create_composition_state(running_state, waiting_root_state, 0, true, epsilon_filter_mode)
				);
			} else {
				// We are at an internal (non-sync) level in the running NFT.
				// We can simply copy the transitions to the next states.
				// We do not need to worry that the target state might be at the
				// synchronization level with no further transitions in either
				// the LHS or RHS after it, because such cases will be handled
				// inside the copy_transition function.
				copy_transition(
					composition_state, running_state, waiting_root_state, !is_lhs_waiting, epsilon_filter_mode,
					&worklist
				);
			}
		}
	};

	/**
	 * @brief Process potential fast EPSILON transitions (transitions over EPSILON,
	 * between two zero-level states).
	 *
	 * Fast EPSILON moves of both sides emit EPSILONs only, so the LHS-only moves, the RHS-only
	 * moves and the simultaneous moves all cover the same advance. The EPSILON filter keeps the
	 * canonical route through them: the simultaneous (Cartesian) move equals the LHS-then-RHS
	 * route and is dropped, the LHS-only moves of the other interleavings are refused by the
	 * filter mode, and every allowed RHS-only move either switches the filter or stays in the
	 * LhsMayMoveAlone mode when the LHS cannot move alone anymore.
	 *
	 * @param composition_state The state in the resulting composition NFT.
	 * @param lhs_src The source state of a potential EPSILON transition in the LHS NFT.
	 * @param rhs_src The source state of a potential EPSILON transition in the RHS NFT.
	 * @param epsilon_filter_mode The filter mode of the source configuration.
	 * @param lhs_has_a_silent_lhs_only_move Whether the LHS state can still move alone silently.
	 * @param lhs_gets_stuck_without_moving Whether every move of the LHS state is a silent LHS-only
	 *                                      move and the LHS state is not final.
	 */
	auto process_fast_epsilon_transitions = [&](const State composition_state, const State lhs_src, const State rhs_src,
												const EpsilonFilterMode epsilon_filter_mode,
												const bool lhs_has_a_silent_lhs_only_move,
												const bool lhs_gets_stuck_without_moving) {
		MATA_ASSERT(lhs.levels[lhs_src] == 0 && rhs.levels[rhs_src] == 0);
		const auto lhs_eps_post_it = lhs.delta[lhs_src].find(EPSILON);
		const auto rhs_eps_post_it = rhs.delta[rhs_src].find(EPSILON);
		const bool lhs_eps_exists = lhs_eps_post_it != lhs.delta[lhs_src].end();
		const bool rhs_eps_exists = rhs_eps_post_it != rhs.delta[rhs_src].end();
		// Without an EPSILON post on either side there is no fast EPSILON transition, and nothing to allocate for.
		if (!lhs_eps_exists && !rhs_eps_exists) { return; }

		StateSet filtered_lhs_fast_eps_targets{lhs_src};
		StateSet filtered_rhs_fast_eps_targets{rhs_src};
		if (lhs_eps_exists && lhs.levels.num_of_levels != 1) {
			std::copy_if(
				lhs_eps_post_it->targets.cbegin(), lhs_eps_post_it->targets.cend(),
				std::back_inserter(filtered_lhs_fast_eps_targets), [&](State s) { return lhs.levels[s] == 0; }
			);
		}
		if (rhs_eps_exists && rhs.levels.num_of_levels != 1) {
			std::copy_if(
				rhs_eps_post_it->targets.cbegin(), rhs_eps_post_it->targets.cend(),
				std::back_inserter(filtered_rhs_fast_eps_targets), [&](State s) { return rhs.levels[s] == 0; }
			);
		}

		if (filtered_lhs_fast_eps_targets.size() == 1 && filtered_rhs_fast_eps_targets.size() == 1) {
			// There are no fast EPSILON transitions to process.
			return;
		}

		// The one-sided fast EPSILON moves the filter allows, with the filter mode of their targets.
		std::vector<State> lhs_only_targets;
		std::vector<std::pair<State, EpsilonFilterMode>> rhs_only_targets;
		if (epsilon_filter_mode == EpsilonFilterMode::LhsMayMoveAlone) {
			for (const State lhs_target : filtered_lhs_fast_eps_targets) {
				if (lhs_target != lhs_src) { lhs_only_targets.push_back(lhs_target); }
			}
		}
		for (const State rhs_target : filtered_rhs_fast_eps_targets) {
			if (rhs_target == rhs_src) { continue; }
			if (const std::optional<EpsilonFilterMode> next_mode = epsilon_filter_step(
					epsilon_filter_mode, EpsilonFilterAction::SilentRhsOnlyMove, lhs_has_a_silent_lhs_only_move,
					lhs_gets_stuck_without_moving
				)) {
				rhs_only_targets.emplace_back(rhs_target, *next_mode);
			}
		}
		if (lhs_only_targets.empty() && rhs_only_targets.empty()) {
			// The filter refused every fast EPSILON move.
			return;
		}

		// Create a common path of EPSILON transitions to connect to all the allowed one-sided moves.
		// Branch only at the last level of that common path.
		MATA_ASSERT(result.levels.num_of_levels > 0);
		const size_t common_path_len = result_num_of_levels - 1;
		const State source = create_epsilon_transition_with_common_path(composition_state, common_path_len);

		SymbolPost symbol_post{EPSILON};
		for (const State lhs_target : lhs_only_targets) {
			symbol_post.insert(
				create_composition_state(lhs_target, rhs_src, 0, true, EpsilonFilterMode::LhsMayMoveAlone)
			);
		}
		for (const auto& [rhs_target, next_mode] : rhs_only_targets) {
			symbol_post.insert(create_composition_state(lhs_src, rhs_target, 0, true, next_mode));
		}
		insert_symbol_post_to_delta(source, std::move(symbol_post));
	};

	// Initialization of the main worklist.
	for (const State lhs_root : lhs.initial) {
		for (const State rhs_root : rhs.initial) {
			// Get the root state in the result NFT
			result.initial.insert(create_composition_state(lhs_root, rhs_root, 0));
		}
	}

	// The main loop of the composition algorithm, which stops between two configurations.
	const auto build_until = [&](const size_t max_num_of_states) -> bool {
		while (not worklist.empty()) {
			// Every added state is allocated in the delta, whose size is inline; Nft::num_of_states() is a call.
			if (result.delta.num_of_states() > max_num_of_states) { return false; }
			const CompositionKey<UseFilter> key{worklist.front()};
			worklist.pop();
			const State lhs_state{key.lhs_state};
			const State rhs_state{key.rhs_state};
			const EpsilonFilterMode epsilon_filter_mode{key.mode()};
			const State composition_state{key.composition_state};
			MATA_ASSERT(composition_state == storage_for(epsilon_filter_mode).get(lhs_state, rhs_state));
			const Level lhs_level = lhs.levels[lhs_state];
			const Level rhs_level = rhs.levels[rhs_state];
			const SynchronizationType lhs_sync_type = lhs_sync_props.sync_type(lhs_state);
			const SynchronizationType rhs_sync_type = rhs_sync_props.sync_type(rhs_state);

			if (lhs_level == 0 and rhs_level == 0) {
				// We are at the zero-level states before any synchronization level.
				// Now is the time to decide whether to continue synchronization and/or
				// to wait in the lhs_state and/or rhs_state. This is necessary when
				// there is a synchronization where one of the transducers has an EPSILON
				// and the other has an alphabet symbol. Note that if future synchronization
				// is impossible due to the EPSILON, we will simulate waiting in the zero-level
				// state of the transducer that does not have that EPSILON.

				// TODO: Optimize/reduce the number of similar combination of waiting simulations.
				// You can see the table defining operations for pair of synchronization types
				// in the documentation of the SynchronizationType enum class.
				const bool perform_wait_on_lhs = exist_intersection(rhs_sync_type, SynchronizationType::OnlyOnEpsilon);
				const bool perform_wait_on_rhs = exist_intersection(lhs_sync_type, SynchronizationType::OnlyOnEpsilon);
				const bool can_synchronize_in_the_future =
					exist_synchronization(lhs_sync_type, rhs_sync_type) &&
					lhs_sync_props.may_share_a_symbol(lhs_state, rhs_sync_props, rhs_state);

				// The inputs of the EPSILON-composition filter. A silent LHS-only move is a fast EPSILON
				// move of the LHS or a waiting round of a one-level LHS. The LHS gets stuck once the
				// filter refuses its silent moves if every move of its state is a silent LHS-only move
				// (and the state is not final); in that case a silent move of the RHS would lead nowhere.
				// The filter reads both only for a silent RHS-only move, so they are not computed for the pairs
				// where the RHS cannot move alone silently, nor at all without the filter.
				const bool rhs_may_move_alone_silently{
					UseFilter && ((perform_wait_on_lhs && rhs_sync_props.nft.levels.num_of_levels == 1) ||
								  has_fast_epsilon_move(rhs_sync_props.nft, rhs_state))
				};
				const bool lhs_has_a_silent_lhs_only_move =
					rhs_may_move_alone_silently &&
					(has_fast_epsilon_move(lhs_sync_props.nft, lhs_state) ||
					 (perform_wait_on_rhs && lhs_sync_props.nft.levels.num_of_levels == 1));
				const bool lhs_gets_stuck_without_moving = rhs_may_move_alone_silently &&
														   !lhs.final.contains(lhs_state) &&
														   has_only_silent_lhs_only_moves(lhs, lhs_state);

				// Process potential fast EPSILON transitions.
				process_fast_epsilon_transitions(
					composition_state, lhs_state, rhs_state, epsilon_filter_mode, lhs_has_a_silent_lhs_only_move,
					lhs_gets_stuck_without_moving
				);

				if (perform_wait_on_lhs) {
					// LHS is waiting (i.e., there is an EPSILON in the RHS that LHS can not synchronize on).
					const bool is_a_silent_move = rhs_sync_props.nft.levels.num_of_levels == 1;
					const std::optional<EpsilonFilterMode> next_mode = epsilon_filter_step(
						epsilon_filter_mode,
						is_a_silent_move ? EpsilonFilterAction::SilentRhsOnlyMove
										 : EpsilonFilterAction::NonSilentRhsOnlyMove,
						lhs_has_a_silent_lhs_only_move, lhs_gets_stuck_without_moving
					);
					if (next_mode) { model_waiting(composition_state, lhs_state, rhs_state, true, *next_mode); }
				}
				if (perform_wait_on_rhs) {
					// RHS is waiting (i.e., there is an EPSILON in the LHS that RHS can not synchronize on).
					const bool is_a_silent_move = lhs_sync_props.nft.levels.num_of_levels == 1;
					const std::optional<EpsilonFilterMode> next_mode = epsilon_filter_step(
						epsilon_filter_mode,
						is_a_silent_move ? EpsilonFilterAction::SilentLhsOnlyMove
										 : EpsilonFilterAction::NonSilentLhsOnlyMove,
						lhs_has_a_silent_lhs_only_move, lhs_gets_stuck_without_moving
					);
					if (next_mode) { model_waiting(composition_state, rhs_state, lhs_state, false, *next_mode); }
				}
				if (!can_synchronize_in_the_future) {
					// There is no way to perform the synchronization after these states.
					// Therefore, it does not make sense to continue exploring this pair.
					continue;
				}
			}

			// It makes sense to continue only if we believe that synchronization is possible,
			// or if we have already passed the synchronization level (i.e., lhs_sync_type ==
			// SynchronizationType::Undefined or rhs_sync_type == SynchronizationType::Undefined).
			MATA_ASSERT(
				exist_synchronization(lhs_sync_type, rhs_sync_type) ||
				(lhs_level == 0 && rhs_level > 0 && rhs_sync_type == SynchronizationType::Undefined) ||
				(rhs_level == 0 && lhs_level > 0 && lhs_sync_type == SynchronizationType::Undefined) ||
				(lhs_level > lhs_sync_level && rhs_level > rhs_sync_level &&
				 lhs_sync_type == SynchronizationType::Undefined && rhs_sync_type == SynchronizationType::Undefined)
			);

			// Both LHS and RHS can take a step if they are not at the synchronization level.
			// The LHS always moves before the RHS (i.e., lhs_level < rhs_level).
			// However, there is a special case when lhs_level < rhs_level, but the LHS cannot move.
			// This occurs when the LHS has already reached its last (leave) zero-level state,
			// which happens if there are no transitions after the synchronization level in the LHS.
			const bool do_step_in_lhs = lhs_level != lhs_sync_level && (lhs_level != 0 || rhs_level == 0);
			const bool do_step_in_rhs = rhs_level != rhs_sync_level;

			if (do_step_in_lhs) {
				// Always try to do the step in the LHS first.
				// We don't need to worry about the case when this is the last
				// transition in the LHS, the RHS is already at the synchronization level,
				// and we are projecting out the synchronization levels.
				// In such situation, the copy_transition function will handle it.
				copy_transition(composition_state, lhs_state, rhs_state, true);
			} else if (do_step_in_rhs) {
				// LHS is probably at the synchronization level or at the last (leave) zero-level state.
				// It's time for RHS to make a step.
				// We don't need to worry about the case when this is the last
				// transition in the RHS, the LHS is already at the synchronization level,
				// and we are projecting out the synchronization levels.
				// In such situation, the copy_transition function will handle it.
				copy_transition(composition_state, rhs_state, lhs_state, false);
			} else {
				// Both LHS and RHS are at the synchronization level.
				// Synchronization at this point is only possible if:
				// 1) There is at least one transition in either the LHS or
				//    RHS that follows the synchronization level
				//    (so we can connect to their successors), or
				// 2) We are not projecting out the synchronization levels.
				//    In this case, we use the synchronization transition to
				//    connect to the zero-level successors that follow.
				MATA_ASSERT(lhs_level == lhs_sync_level && rhs_level == rhs_sync_level);
				MATA_ASSERT(
					!project_out_sync_levels || lhs_sync_props.num_of_levels_after_sync > 0 ||
					rhs_sync_props.num_of_levels_after_sync > 0
				);
				synchronize(composition_state, lhs_state, rhs_state);
			}
		}
		return true;
	};
	if (!schedule(build_until)) { return std::nullopt; }

	if (normalize_generated) {
		// One compaction serves both the normalization and the trim.
		GeneratedStatesNormalizer{result, generated, result_jump_mode(lhs)}.run(project_out_sync_levels);
	} else if (project_out_sync_levels) {
		// TODO: Make trim on demand.
		result.trim();
	}

	return result;
}

/// Run @c compose_fast_with() with the EPSILON-composition filter if @p rhs needs it. The filter switches only on a
///  silent move of the RHS alone. Without one it keeps every configuration in the LhsMayMoveAlone mode and refuses
///  nothing, so the composition runs without its bookkeeping.
template <typename Operand, typename Schedule>
std::optional<Nft> compose_fast_choosing_filter(
	const Operand& lhs,
	const Operand& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const bool normalize_generated,
	Schedule&& schedule
) {
	return can_move_alone_silently(rhs)
			   ? compose_fast_with<true>(
					 lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, normalize_generated, schedule
				 )
			   : compose_fast_with<false>(
					 lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, normalize_generated, schedule
				 );
}

/// @c compose_fast_choosing_filter() built in one go.
template <typename Operand>
Nft compose_fast_at_once(
	const Operand& lhs,
	const Operand& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const bool normalize_generated
) {
	std::optional<Nft> result{compose_fast_choosing_filter(
		lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, normalize_generated,
		[](const auto& build_until) { return build_until(SIZE_MAX); }
	)};
	MATA_ASSERT(result.has_value());
	return std::move(*result);
}

/// The states a composition may build before the other direction takes its first turn; a composition this small
///  takes milliseconds, so most compositions are built forward only.
constexpr size_t INITIAL_DIRECTION_BUDGET{size_t{1} << 16};

/**
 * @brief The trimmed fast composition of operands without jump transitions, built forward or as the reverse of the
 *  composition of the reverted operands, whichever finishes first.
 *
 * Reverting an NFT reverses the order of its levels (@c revert()), so the reverted composition synchronizes level
 *  `n - 1 - l` of an operand of `n` levels instead of level `l`, and composing the reverted RHS with the reverted LHS
 *  keeps the order of the levels of the result. The forward composition builds every state reachable from the
 *  initial states, the reverted one every state from which a final state is reachable; trimming keeps the states
 *  that are both, so either direction gives the same trimmed relation. On the transducers of string constraints,
 *  either direction can build tens of times more states than the other, and only building them tells which. The two
 *  directions take turns with a state budget doubled every round. The forward composition of the first turn is
 *  thrown away: most compositions finish in it, or in the first turn of the reverted one, which is built faster
 *  in the memory the forward one has just freed. From then on each direction continues where it stopped, so the
 *  composition builds at most a small multiple of the states of the cheaper direction. The forward composer then
 *  runs inside the schedule of the reverted one, which keeps both ordinary functions: suspending the composer as a
 *  coroutine makes every composition slower, also those that never take turns. The result has no alphabets.
 */
Nft compose_fast_trimmed(
	const Nft& lhs,
	const Nft& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels
) {
	// The composer trims a result without the synchronization levels itself.
	const auto trimmed = [&](Nft& result) -> Nft& {
		if (!project_out_sync_levels) { result.trim(); }
		return result;
	};
	const auto compose_forward = [&](auto&& schedule) {
		return compose_fast_choosing_filter(
			lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, false, schedule
		);
	};
	size_t budget{INITIAL_DIRECTION_BUDGET};
	if (std::optional<Nft> forward{compose_forward([&](const auto& build_forward) { return build_forward(budget); })};
		forward.has_value()) {
		return std::move(trimmed(*forward));
	}
	const Nft reverted_lhs{revert(lhs)};
	const Nft reverted_rhs{revert(rhs)};
	std::optional<Nft> forward{};
	std::optional<Nft> backward{compose_fast_choosing_filter(
		reverted_rhs, reverted_lhs, static_cast<Level>(rhs.levels.num_of_levels - 1 - rhs_sync_level),
		static_cast<Level>(lhs.levels.num_of_levels - 1 - lhs_sync_level), project_out_sync_levels, false,
		[&](const auto& build_backward) {
			if (build_backward(budget)) { return true; }
			bool backward_finished{false};
			forward = compose_forward([&](const auto& build_forward) {
				while (true) {
					budget = budget > SIZE_MAX / 2 ? SIZE_MAX : budget * 2;
					if (build_forward(budget)) { return true; }
					if (build_backward(budget)) {
						backward_finished = true;
						return false;
					}
				}
			});
			return backward_finished;
		}
	)};
	if (forward.has_value()) { return std::move(trimmed(*forward)); }
	return revert(trimmed(*backward));
}

/// The body of @c compose_fast(), @c compose_fast_no_jump() and the fast path of @c compose(), which name themselves
///  @p caller in their errors. Under @c JumpMode::NoJump, @p check_operands checks the no-jump shape of the operands;
///  only a caller that has checked it already leaves it unset.
Nft compose_fast_checked(
	const std::string_view caller,
	const Nft& lhs,
	const Nft& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization,
	const bool check_operands
) {
	check_sync_level_in_range(caller, "lhs", lhs, lhs_sync_level);
	check_sync_level_in_range(caller, "rhs", rhs, rhs_sync_level);
	check_result_num_of_levels(caller, lhs, rhs, 1, project_out_sync_levels);
	const bool normalize_generated{
		normalization == CompositionNormalization::GeneratedOnly || normalization == CompositionNormalization::Full
	};
	// Operands that read as they are race both directions only when the caller asks for the trimmed result: on most
	//  compositions the forward one is the cheaper, and the turns of the reverted one are wasted there.
	const auto compose_plain = [&]() {
		if (normalization == CompositionNormalization::Trim) {
			return compose_fast_trimmed(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels);
		}
		return compose_fast_at_once(
			lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, normalize_generated
		);
	};
	Nft result{};
	bool may_have_jumps{false};
	if (jump_mode == JumpMode::NoJump) {
		if (check_operands) {
			check_no_jump_shape(caller, "lhs", lhs);
			check_no_jump_shape(caller, "rhs", rhs);
		}
		result = compose_plain();
	} else if (lhs.levels.num_of_levels <= 3 && rhs.levels.num_of_levels <= 3 && has_no_cursor_jumps(lhs, jump_mode) &&
			   has_no_cursor_jumps(rhs, jump_mode)) {
		result = compose_plain();
	} else {
		const CursorOperand lhs_operand{lhs, jump_mode, lhs_sync_level};
		const CursorOperand rhs_operand{rhs, jump_mode, rhs_sync_level};
		// Without a jump the operands read as they are, and the composer reads them without the indirection.
		if (!lhs_operand.has_jumps() && !rhs_operand.has_jumps()) {
			result = compose_plain();
		} else {
			may_have_jumps = true;
			result = compose_fast_at_once(
				lhs_operand, rhs_operand, lhs_sync_level, rhs_sync_level, project_out_sync_levels, normalize_generated
			);
			if (normalization == CompositionNormalization::Trim && !project_out_sync_levels) { result.trim(); }
		}
	}
	result.alphabets = compose_alphabets(
		lhs, rhs, OrdVector<Level>{lhs_sync_level}, OrdVector<Level>{rhs_sync_level}, project_out_sync_levels
	);
	// A result with jumps reads them in the jump mode of the operands, unlike remove_epsilon().
	if (normalization == CompositionNormalization::Full) {
		normalize_fully(result, may_have_jumps && result.contains_jump_transitions() ? jump_mode : JumpMode::NoJump);
	}
	return result;
}
} // namespace
} // namespace algorithms

Nft algorithms::compose_fast(
	const Nft& lhs,
	const Nft& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return compose_fast_checked(
		"compose_fast", lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, jump_mode, normalization,
		true
	);
}

Nft algorithms::compose_fast_no_jump(
	const Nft& lhs,
	const Nft& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	return compose_fast_checked(
		"compose_fast_no_jump", lhs, rhs, lhs_sync_level, rhs_sync_level, project_out_sync_levels, JumpMode::NoJump,
		normalization, true
	);
}

algorithms::CompositionSchedule::CompositionSchedule(
	const size_t lhs_num_of_levels,
	const size_t rhs_num_of_levels,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels
) {
	MATA_ASSERT(lhs_sync_levels.size() == rhs_sync_levels.size());
	positions.reserve(lhs_num_of_levels + rhs_num_of_levels - lhs_sync_levels.size());
	Level lhs_level{0};
	Level rhs_level{0};
	// The levels only one operand reads before its level @p lhs_end or @p rhs_end: those of `lhs` first.
	auto append_one_sided_levels = [&](const size_t lhs_end, const size_t rhs_end) {
		// Once an operand has read its last level, its state is a zero-level state again.
		const Level waiting_rhs_level{rhs_level == rhs_num_of_levels ? Level{0} : rhs_level};
		for (; lhs_level < lhs_end; ++lhs_level) { positions.push_back({Owner::Lhs, lhs_level, waiting_rhs_level}); }
		const Level waiting_lhs_level{lhs_level == lhs_num_of_levels ? Level{0} : lhs_level};
		for (; rhs_level < rhs_end; ++rhs_level) { positions.push_back({Owner::Rhs, waiting_lhs_level, rhs_level}); }
	};
	for (auto lhs_sync_it{lhs_sync_levels.cbegin()}, rhs_sync_it{rhs_sync_levels.cbegin()};
		 lhs_sync_it != lhs_sync_levels.cend(); ++lhs_sync_it, ++rhs_sync_it) {
		append_one_sided_levels(*lhs_sync_it, *rhs_sync_it);
		positions.push_back({Owner::Sync, lhs_level++, rhs_level++});
	}
	append_one_sided_levels(lhs_num_of_levels, rhs_num_of_levels);
}

BoolVector algorithms::CompositionSchedule::lhs_new_levels_mask() const {
	BoolVector mask(positions.size(), false);
	for (size_t i{0}; i < positions.size(); ++i) { mask[i] = positions[i].owner == Owner::Rhs; }
	return mask;
}

BoolVector algorithms::CompositionSchedule::rhs_new_levels_mask() const {
	BoolVector mask(positions.size(), false);
	for (size_t i{0}; i < positions.size(); ++i) { mask[i] = positions[i].owner == Owner::Lhs; }
	return mask;
}

OrdVector<Level> algorithms::CompositionSchedule::sync_positions() const {
	OrdVector<Level> sync_positions{};
	for (size_t i{0}; i < positions.size(); ++i) {
		if (positions[i].owner == Owner::Sync) { sync_positions.push_back(static_cast<Level>(i)); }
	}
	return sync_positions;
}

namespace {
using algorithms::CompositionSchedule;

/// How the direct general composition reads an operand, see @c read_directly().
struct DirectReading {
	/// Whether it reads the operand as the pipeline of @c compose_general_reference() does: every transition goes to
	///  a later level of its round or ends the round.
	bool is_read;
	/// Whether the operand has a jump transition (@c Nft::contains_jump_transitions()).
	bool has_jumps;
};

/// How the direct general composition reads @p nft.
DirectReading read_directly(const Nft& nft) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	bool has_jumps{false};
	for (State source{0}; source < nft.num_of_states(); ++source) {
		const Level source_level{nft.levels[source]};
		if (source_level >= num_of_levels) { return {false, has_jumps}; }
		for (const SymbolPost& symbol_post : nft.delta[source]) {
			for (const State target : symbol_post.targets) {
				const Level target_level{nft.levels[target]};
				if (target_level >= num_of_levels || (target_level != 0 && target_level <= source_level)) {
					return {false, has_jumps};
				}
				has_jumps = has_jumps || (target_level == 0 ? num_of_levels : target_level) != source_level + size_t{1};
			}
		}
	}
	return {true, has_jumps};
}

/// Whether @p symbol matches the EPSILON a waiting operand reads: EPSILON itself, or DONT_CARE, which the product of
///  the pipeline matches with EPSILON too (#561).
constexpr bool matches_epsilon(const Symbol symbol) { return symbol == EPSILON || symbol == DONT_CARE; }

/// The synchronization type of reading @p symbol on a synchronization level: DONT_CARE matches both kinds.
constexpr SynchronizationType sync_type_of(const Symbol symbol) {
	if (symbol == EPSILON) { return SynchronizationType::OnlyOnEpsilon; }
	if (symbol == DONT_CARE) { return SynchronizationType::OnEpsilonAndSymbol; }
	return SynchronizationType::OnlyOnSymbol;
}

/**
 * @brief Pair the groups of reads of two operands on a synchronization level both of them read.
 *
 * The groups of each operand have a @c symbol each, in increasing order. Equal symbols synchronize, and DONT_CARE
 *  synchronizes with every symbol of the other operand, EPSILON included, as in the product of the pipeline (#561);
 *  @p on_pair gets the symbol the pair emits, which is DONT_CARE only for DONT_CARE against DONT_CARE.
 */
template <typename LhsGroups, typename RhsGroups, typename OnPair>
void synchronize(const LhsGroups& lhs_groups, const RhsGroups& rhs_groups, OnPair&& on_pair) {
	const auto symbol_of{[](const auto& group) { return group.symbol; }};
	const auto lhs_dont_care{std::ranges::lower_bound(lhs_groups, DONT_CARE, {}, symbol_of)};
	const bool lhs_has_dont_care{lhs_dont_care != std::ranges::end(lhs_groups) && lhs_dont_care->symbol == DONT_CARE};
	if (lhs_has_dont_care) {
		for (const auto& rhs_group : rhs_groups) { on_pair(rhs_group.symbol, *lhs_dont_care, rhs_group); }
	}
	if (const auto rhs_dont_care{std::ranges::lower_bound(rhs_groups, DONT_CARE, {}, symbol_of)};
		rhs_dont_care != std::ranges::end(rhs_groups) && rhs_dont_care->symbol == DONT_CARE) {
		for (const auto& lhs_group : lhs_groups) {
			if (lhs_group.symbol != DONT_CARE) { on_pair(lhs_group.symbol, lhs_group, *rhs_dont_care); }
		}
	}
	// A two-pointer merge finds the other shared symbols, EPSILON included.
	auto lhs_group{std::ranges::begin(lhs_groups)};
	auto rhs_group{std::ranges::begin(rhs_groups)};
	while (lhs_group != std::ranges::end(lhs_groups) && rhs_group != std::ranges::end(rhs_groups)) {
		if (lhs_group->symbol < rhs_group->symbol) {
			++lhs_group;
		} else if (rhs_group->symbol < lhs_group->symbol) {
			++rhs_group;
		} else {
			if (lhs_group->symbol != DONT_CARE) { on_pair(lhs_group->symbol, *lhs_group, *rhs_group); }
			++lhs_group;
			++rhs_group;
		}
	}
}

/**
 * @brief What each state of an operand can still do in its round, computed backwards over the levels.
 *
 * A round of an operand runs from a zero-level state over every level back to a zero-level state. The direct
 *  composition takes a round of each operand together, or a round of one operand while the other one waits: the
 *  waiting operand reads EPSILON on every synchronization level, so the moving one has to read EPSILON (or DONT_CARE)
 *  there too. A jump transition reads its symbol on each level it covers (@c JumpMode::RepeatSymbol and
 *  @c JumpMode::NoJump, which the pipeline reads alike), or on its first level and DONT_CARE on the others
 *  (@c JumpMode::AppendDontCares).
 *
 * A place of the operand that is not a state, a cursor inside a jump transition (@c DirectOperand), is not looked
 *  ahead: it may still do anything. Neither is a state with a jump transition of an operand that chooses its jumps
 *  again (@c DirectOperand::may_choose_again()), which can combine its jump transitions.
 */
class RoundLookahead {
  public:
	/// Look ahead in the operand @p nft with @p num_of_places places, see @c DirectOperand.
	RoundLookahead(
		const Nft& nft,
		const OrdVector<Level>& sync_levels,
		const size_t num_of_places,
		const JumpMode jump_mode,
		const bool chooses_again
	)
		: facts_(num_of_places, ANYTHING),
		  // Signatures are written only for real states; cursor entries fall back to ALL_SYMBOLS in sync_symbols_of().
		  sync_symbols_(nft.num_of_states(), ~uint64_t{0}) {
		const size_t num_of_levels{nft.levels.num_of_levels};
		BoolVector is_sync(num_of_levels, false);
		for (const Level level : sync_levels) { is_sync[level] = true; }
		// The first synchronization level from each level on, or num_of_levels if there is none.
		std::vector<size_t> first_sync(num_of_levels + 1, num_of_levels);
		for (size_t level{num_of_levels}; level-- > 0;) {
			first_sync[level] = is_sync[level] ? level : first_sync[level + 1];
		}
		std::vector<std::vector<State>> states_by_level(num_of_levels);
		for (State state{0}; state < nft.num_of_states(); ++state) {
			if (nft.levels[state] < num_of_levels) { states_by_level[nft.levels[state]].push_back(state); }
		}
		// A transition goes to a later level or to a zero-level state, which ends the round, so the facts of its
		//  targets are known before those of its source.
		for (size_t level{num_of_levels}; level-- > 0;) {
			for (const State state : states_by_level[level]) {
				uint8_t facts{0};
				uint64_t sync_symbols{0};
				for (const SymbolPost& symbol_post : nft.delta[state]) {
					// The symbol the transitions read on the levels they jump over.
					const Symbol later_symbol{
						jump_mode == JumpMode::AppendDontCares && symbol_post.symbol != EPSILON ? DONT_CARE
																								: symbol_post.symbol
					};
					for (const State target : symbol_post.targets) {
						const size_t end{nft.levels[target] == 0 ? num_of_levels : nft.levels[target]};
						if (chooses_again && end != level + 1) {
							facts = ANYTHING;
							sync_symbols = ALL_SYMBOLS;
						}
						const uint8_t target_facts{nft.levels[target] == 0 ? FINISHED : facts_[target]};
						facts |= target_facts & CAN_FINISH;
						const bool reads_sync_first{is_sync[level] != 0};
						const bool reads_sync_later{first_sync[level + 1] < end};
						if ((!reads_sync_first || matches_epsilon(symbol_post.symbol)) &&
							(!reads_sync_later || matches_epsilon(later_symbol)) && (target_facts & CAN_WAIT) != 0) {
							facts |= CAN_WAIT;
						}
						if (reads_sync_first || reads_sync_later) {
							if ((target_facts & CAN_FINISH) != 0) {
								const Symbol sync_symbol{reads_sync_first ? symbol_post.symbol : later_symbol};
								facts |= static_cast<uint8_t>(sync_type_of(sync_symbol));
								if (sync_symbol != EPSILON) { sync_symbols |= synchronization_symbol_bit(sync_symbol); }
							}
						} else if (first_sync[end] < num_of_levels) {
							facts |= target_facts & SYNC_TYPE;
							sync_symbols |= sync_symbols_of(target);
						}
					}
				}
				facts_[state] = facts;
				sync_symbols_[state] = sync_symbols;
			}
		}
	}

	/// What @p place can read on the next synchronization level of its round on a path that finishes the round.
	SynchronizationType sync_type(const State place) const {
		return static_cast<SynchronizationType>(facts_of(place) & SYNC_TYPE);
	}
	/// Whether @p place can finish its round.
	bool can_finish(const State place) const { return (facts_of(place) & CAN_FINISH) != 0; }
	/// Whether @p place can finish its round reading EPSILON on each synchronization level left, as it has to while
	///  the other operand waits.
	bool can_finish_alone(const State place) const { return (facts_of(place) & CAN_WAIT) != 0; }
	/// A conservative test for sharing a label on the next synchronization level of a finishable round.
	bool may_share_a_symbol(const State place, const RoundLookahead& other, const State other_place) const {
		return (sync_symbols_of(place) & other.sync_symbols_of(other_place)) != 0;
	}

  private:
	static constexpr uint8_t SYNC_TYPE{static_cast<uint8_t>(SynchronizationType::OnEpsilonAndSymbol)};
	static constexpr uint8_t CAN_FINISH{0b0000'0100};
	static constexpr uint8_t CAN_WAIT{0b0000'1000};
	static constexpr uint8_t FINISHED{CAN_FINISH | CAN_WAIT};
	static constexpr uint8_t ANYTHING{SYNC_TYPE | FINISHED};
	static constexpr uint64_t ALL_SYMBOLS{~uint64_t{0}};

	uint8_t facts_of(const State place) const { return facts_[place]; }
	uint64_t sync_symbols_of(const State place) const {
		return place < sync_symbols_.size() ? sync_symbols_[place] : ALL_SYMBOLS;
	}

	std::vector<uint8_t> facts_;
	std::vector<uint64_t> sync_symbols_;
};

/**
 * @brief An operand of the direct general composition as it reads the aligned levels.
 *
 * A place of the operand is one of its states, or a cursor inside its jump transitions, numbered after the states: a
 *  source state and one of its symbol posts with a jump transition. The symbol was read on the first level of the
 *  jump; the cursor stands for the targets of the symbol post not reached yet and reads the symbol again
 *  (@c JumpMode::RepeatSymbol, @c JumpMode::NoJump) or DONT_CARE (@c JumpMode::AppendDontCares) on each level up to
 *  them, without inner states. @c next_change() tells how far the cursor goes on doing only that, so a run of such
 *  levels need not be read level by level.
 *
 * Outside AppendDontCares, the pipeline keeps the jump transitions of an operand only when it inserts no level
 *  into it, that is, when the operand reads every aligned level; otherwise @c insert_levels() spells each jump out
 *  level by level. AppendDontCares unwinds them before alignment. Inside such a
 *  kept jump, @c product() under @c JumpMode::RepeatSymbol or @c JumpMode::NoJump leaves the operand in the source
 *  state, and on each level where the copy of the other operand is at a state, it reads any transition of the
 *  source state that ends later: the operand chooses its jump again (@c may_choose_again()). The cursor does the
 *  same, so the relation stays the one of the pipeline.
 */
class DirectOperand {
  public:
	DirectOperand(
		const Nft& nft,
		const bool contains_jumps,
		const CompositionSchedule& schedule,
		const bool is_lhs,
		const OrdVector<Level>& sync_levels,
		const JumpMode jump_mode
	)
		: nft_{nft},
		  num_of_states_{nft.num_of_states()},
		  jump_mode_{jump_mode},
		  cursors_{contains_jumps ? cursors_of(nft) : Cursors{}},
		  is_padded_{nft.levels.num_of_levels < schedule.positions.size()},
		  chooses_again_{!is_padded_ && jump_mode != JumpMode::AppendDontCares && has_jumps()},
		  lookahead_{nft, sync_levels, num_of_places(), jump_mode, chooses_again_} {
		const size_t num_of_positions{schedule.positions.size()};
		next_level_.resize(num_of_positions, 0);
		for (size_t position{0}; position + 1 < num_of_positions; ++position) {
			const CompositionSchedule::Position& next{schedule.positions[position + 1]};
			next_level_[position] = is_lhs ? next.lhs_level : next.rhs_level;
		}
		if (has_jumps()) {
			read_position_.resize(nft.levels.num_of_levels, num_of_positions);
			for (size_t position{0}; position < num_of_positions; ++position) {
				const CompositionSchedule::Position& at{schedule.positions[position]};
				if (reads(schedule, is_lhs, position)) {
					read_position_[is_lhs ? at.lhs_level : at.rhs_level] = position;
				}
			}
			// The widest jump, in aligned levels from its first one up to the one that reaches its last target.
			for (size_t cursor{0}; cursor < cursors_.symbol_post.size(); ++cursor) {
				const auto [source, symbol_post]{cursor_of(static_cast<State>(num_of_states_ + cursor))};
				size_t end{0};
				for (const State target : symbol_post->targets) { end = std::max(end, end_of(target)); }
				max_jump_span_ =
					std::max(max_jump_span_, read_position_[end - 1] - read_position_[nft.levels[source]] + 1);
			}
		}
		if (is_padded_) {
			// insert_levels() gives the padded copy a state on each level the operand reads, on the level after it,
			//  and on level 0; it jumps over the other inserted levels.
			has_padded_state_at_.resize(num_of_positions, true);
			for (size_t position{1}; position < num_of_positions; ++position) {
				has_padded_state_at_[position] =
					reads(schedule, is_lhs, position) || reads(schedule, is_lhs, position - 1);
			}
		}
	}

	/// Prepare following runs (@c next_change()), read as in the constructor; @p follows_single_moves under a jump
	/// mode.
	void prepare_runs(const CompositionSchedule& schedule, const bool is_lhs, const bool follows_single_moves) {
		const size_t num_of_positions{schedule.positions.size()};
		level_at_.resize(num_of_positions, 0);
		next_read_.resize(num_of_positions + 1, num_of_positions);
		for (size_t position{num_of_positions}; position-- > 0;) {
			const CompositionSchedule::Position& at{schedule.positions[position]};
			level_at_[position] = is_lhs ? at.lhs_level : at.rhs_level;
			next_read_[position] = reads(schedule, is_lhs, position) ? position : next_read_[position + 1];
		}
		if (is_padded_) {
			next_padded_state_.resize(num_of_positions + 1, num_of_positions);
			for (size_t position{num_of_positions}; position-- > 0;) {
				next_padded_state_[position] =
					has_padded_state_at_[position] != 0 ? position : next_padded_state_[position + 1];
			}
		}
		find_cursor_ends();
		if (follows_single_moves) {
			has_single_transition_.resize(num_of_states_, false);
			for (State state{0}; state < num_of_states_; ++state) {
				const StatePost& state_post{nft_.delta[state]};
				has_single_transition_[state] = state_post.size() == 1 && state_post.begin()->targets.size() == 1;
			}
		}
	}

	/// An upper bound on the number of places of @p nft.
	static size_t max_num_of_places(const Nft& nft) {
		size_t num_of_places{nft.num_of_states()};
		for (State state{0}; state < nft.num_of_states(); ++state) { num_of_places += nft.delta[state].size(); }
		return num_of_places;
	}

	/// A run of reads on one symbol: the indices of their places in @c Reads::targets.
	struct ReadRun {
		Symbol symbol;
		size_t begin;
		size_t end;
	};
	/// Reads grouped by symbol, in increasing order.
	struct Reads {
		std::vector<State> targets{};
		std::vector<ReadRun> runs{};
	};

	const Nft& nft() const { return nft_; }
	const RoundLookahead& lookahead() const { return lookahead_; }
	/// The number of places: the states, then the cursors.
	size_t num_of_places() const { return num_of_states_ + cursors_.symbol_post.size(); }
	bool has_jumps() const { return !cursors_.symbol_post.empty(); }
	/// The number of aligned levels the widest jump transition spans, 0 without jumps.
	size_t max_jump_span() const { return max_jump_span_; }
	bool is_state(const State place) const { return place < num_of_states_; }
	bool has_single_transition(const State state) const { return has_single_transition_[state] != 0; }

	/// Whether the operand at @p place may choose its jump again, which it does on an aligned level where the other
	///  operand is at a state (@c has_state_at()).
	bool may_choose_again(const State place) const { return chooses_again_ && place >= num_of_states_; }
	/**
	 * @brief Whether the copy of the operand the pipeline builds is at a state, not inside a jump, on the aligned
	 *  level @p position when the operand is at @p place.
	 *
	 * A waiting operand, which goes along its self-loop, is at a state on every level.
	 */
	bool has_state_at(const State place, const size_t position, const bool waits) const {
		if (waits) { return true; }
		if (is_padded_) { return has_padded_state_at_[position] != 0; }
		return place < num_of_states_;
	}

	/// The first aligned level from @p position on where @c has_state_at() holds while the operand stays at @p place,
	///  or the number of aligned levels if there is none.
	size_t next_state_position(const State place, const size_t position, const bool waits) const {
		if (waits || (!is_padded_ && place < num_of_states_)) { return position; }
		if (is_padded_) { return next_padded_state_[position]; }
		return num_of_positions();
	}

	/**
	 * @brief The first aligned level from @p position on where the operand at @p place, reading its round, may do
	 *  anything but stay at its cursor and read the symbol of the cursor, or the number of aligned levels if there is
	 *  none.
	 *
	 * That is the first level the operand reads from a state, the level where its cursor reaches its next target,
	 *  or the first level where it may choose its jump again and gain a move by it, the other operand being at a
	 *  state from @p other_state_from on (@c next_state_position()).
	 */
	size_t next_change(const State place, const size_t position, const size_t other_state_from) const {
		const size_t read{next_read_[position]};
		if (place < num_of_states_) { return read; }
		MATA_ASSERT(read < num_of_positions());
		const size_t cursor{place - num_of_states_};
		const size_t level{level_at_[read]};
		const auto ends_end{
			cursors_.target_ends.begin() + static_cast<std::ptrdiff_t>(cursors_.ends_begin[cursor + 1])
		};
		const auto next_end{std::upper_bound(
			cursors_.target_ends.begin() + static_cast<std::ptrdiff_t>(cursors_.ends_begin[cursor]), ends_end, level
		)};
		MATA_ASSERT(next_end != ends_end);
		size_t change{read_position_[*next_end - 1]};
		// Choosing again adds the moves of the other symbol posts of the source while one of them has a target on
		//  the level after the one read, or later.
		if (const size_t other_end{cursors_.other_end[cursor]}; chooses_again_ && level < other_end) {
			if (const size_t chooses_from{std::max(read, other_state_from)};
				chooses_from <= read_position_[other_end - 1]) {
				change = std::min(change, chooses_from);
			}
		}
		return change;
	}

	/// The symbol the operand reads at the cursor @p place on a level where it reaches no target.
	Symbol cursor_symbol(const State place) const {
		MATA_ASSERT(place >= num_of_states_);
		return symbol_inside(*cursor_of(place).second);
	}

	/// Whether reading the aligned level @p position from @p place, choosing the jump again with @p chooses_again,
	///  may give a single read: a cheap test that rules out most branching.
	bool may_read_once(const State place, const size_t position, const bool chooses_again) const {
		if (place < num_of_states_) { return has_single_transition_[place] != 0; }
		if (chooses_again) { return false; }
		// Without a target on the next level, the cursor only reads its symbol.
		const size_t cursor{place - num_of_states_};
		return !std::binary_search(
				   cursors_.target_ends.begin() + static_cast<std::ptrdiff_t>(cursors_.ends_begin[cursor]),
				   cursors_.target_ends.begin() + static_cast<std::ptrdiff_t>(cursors_.ends_begin[cursor + 1]),
				   size_t{level_at_[position]} + 1
			   ) ||
			   cursor_of(place).second->targets.size() == 1;
	}

	/// The symbol of the single read from @p place, see @c may_read_once().
	Symbol single_read_symbol(const State place) const {
		return place < num_of_states_ ? nft_.delta[place].begin()->symbol : cursor_symbol(place);
	}

	/// Whether the state @p place may read @p symbol, or DONT_CARE, which matches it, at most once: a cheap test.
	bool may_read_once_matching(const State place, const Symbol symbol) const {
		if (place >= num_of_states_ || symbol == DONT_CARE) { return false; }
		const StatePost& state_post{nft_.delta[place]};
		size_t num_of_targets{0};
		for (const Symbol matching : {symbol, DONT_CARE}) {
			if (const auto symbol_post{state_post.find(matching)}; symbol_post != state_post.end()) {
				num_of_targets += symbol_post->targets.size();
			}
		}
		return num_of_targets <= 1;
	}

	/**
	 * @brief Read the aligned level @p position, one the operand reads, from @p place: call @p on_read with each
	 *  symbol read and the place after it.
	 *
	 * With @p chooses_again, a cursor reads every transition of its source state that ends later, see
	 *  @c may_choose_again().
	 */
	template <typename OnRead>
	void read_level(const State place, const size_t position, const bool chooses_again, OnRead&& on_read) const {
		const Level next_level{next_level_[position]};
		if (place < num_of_states_ || chooses_again) {
			const State source{place < num_of_states_ ? place : cursor_of(place).first};
			const StatePost& state_post{nft_.delta[source]};
			for (auto symbol_post{state_post.begin()}; symbol_post != state_post.end(); ++symbol_post) {
				read_symbol_post(source, symbol_post, symbol_post->symbol, next_level, on_read);
			}
			return;
		}
		const auto [source, symbol_post]{cursor_of(place)};
		read_symbol_post(source, symbol_post, symbol_inside(*symbol_post), next_level, on_read);
	}

	/// Read as the other @c read_level() into @p reads.
	void read_level(const State place, const size_t position, const bool chooses_again, Reads& reads) const {
		reads.targets.clear();
		reads.runs.clear();
		read_level(place, position, chooses_again, [&](const Symbol symbol, const State target) {
			if (reads.runs.empty() || reads.runs.back().symbol != symbol) {
				reads.runs.push_back({symbol, reads.targets.size(), reads.targets.size()});
			}
			reads.targets.push_back(target);
			++reads.runs.back().end;
		});
	}

	/// As the first @c read_level(), restricted to the reads of @p symbol.
	template <typename OnRead>
	void read_level(
		const State place, const size_t position, const bool chooses_again, const Symbol symbol, OnRead&& on_read
	) const {
		const Level next_level{next_level_[position]};
		if (place < num_of_states_ || chooses_again) {
			const State source{place < num_of_states_ ? place : cursor_of(place).first};
			const StatePost& state_post{nft_.delta[source]};
			if (const auto symbol_post{state_post.find(symbol)}; symbol_post != state_post.end()) {
				read_symbol_post(source, symbol_post, symbol, next_level, on_read);
			}
			return;
		}
		const auto [source, symbol_post]{cursor_of(place)};
		if (symbol_inside(*symbol_post) == symbol) {
			read_symbol_post(source, symbol_post, symbol, next_level, on_read);
		}
	}

  private:
	/// The symbol a jump along @p symbol_post reads on the levels after its first one.
	Symbol symbol_inside(const SymbolPost& symbol_post) const {
		return jump_mode_ == JumpMode::AppendDontCares && symbol_post.symbol != EPSILON ? DONT_CARE
																						: symbol_post.symbol;
	}

	/// Read @p symbol along @p symbol_post of @p source: reach its targets on @p next_level, and keep a cursor for its
	///  targets further on.
	template <typename OnRead>
	void read_symbol_post(
		const State source,
		const StatePost::const_iterator symbol_post,
		const Symbol symbol,
		const Level next_level,
		OnRead&& on_read
	) const {
		if (!has_jumps()) {
			// Without jumps, every target is on the next level.
			for (const State target : symbol_post->targets) { on_read(symbol, target); }
			return;
		}
		bool goes_on{false};
		for (const State target : symbol_post->targets) {
			const Level target_level{nft_.levels[target]};
			if (target_level == next_level) {
				on_read(symbol, target);
			} else if (next_level != 0 && (target_level == 0 || target_level > next_level)) {
				goes_on = true;
			}
		}
		if (goes_on) { on_read(symbol, cursor(source, symbol_post)); }
	}

	/// The cursors of an operand: one for each symbol post with a jump transition.
	struct Cursors {
		/// Indexed by state: the index of its first symbol post among all symbol posts.
		std::vector<size_t> first_symbol_post{};
		/// Indexed by symbol post: its cursor, or @c Limits::max_state.
		std::vector<State> of_symbol_post{};
		/// Indexed by cursor: its source state and the index of its symbol post in the post of the source.
		std::vector<std::pair<State, size_t>> symbol_post{};
		/// The ends of the targets of each cursor, sorted and unique, from @c ends_begin[cursor] up to
		///  @c ends_begin[cursor + 1], once @c find_cursor_ends() has run. The end of a target is its level, or the
		///  number of levels for level 0.
		std::vector<size_t> target_ends{};
		std::vector<size_t> ends_begin{};
		/// Indexed by cursor, once @c find_cursor_ends() has run: the latest end of a target of another symbol post of
		///  its source, 0 if there is none.
		std::vector<size_t> other_end{};
	};
	static Cursors cursors_of(const Nft& nft, const bool padded = false) {
		Cursors cursors{};
		const size_t num_of_levels{nft.levels.num_of_levels};
		cursors.first_symbol_post.reserve(nft.num_of_states() + 1);
		for (State source{0}; source < nft.num_of_states(); ++source) {
			cursors.first_symbol_post.push_back(cursors.of_symbol_post.size());
			const size_t next_level{nft.levels[source] + size_t{1}};
			size_t index{0};
			for (const SymbolPost& symbol_post : nft.delta[source]) {
				// Alignment can insert levels into a transition that is not a jump in the original operand.
				const bool jumps{padded || std::ranges::any_of(symbol_post.targets, [&](const State target) {
									 return (nft.levels[target] == 0 ? num_of_levels : nft.levels[target]) !=
											next_level;
								 })};
				cursors.of_symbol_post.push_back(Limits::max_state);
				if (jumps) {
					cursors.of_symbol_post.back() = static_cast<State>(cursors.symbol_post.size());
					cursors.symbol_post.emplace_back(source, index);
				}
				++index;
			}
		}
		cursors.first_symbol_post.push_back(cursors.of_symbol_post.size());
		return cursors;
	}

	/// The end of a transition to @p target: its level, or the number of levels for level 0.
	size_t end_of(const State target) const {
		return nft_.levels[target] == 0 ? nft_.levels.num_of_levels : nft_.levels[target];
	}

	/// Fill the target ends of the cursors (@c Cursors::target_ends, @c Cursors::other_end), which following runs
	/// needs.
	void find_cursor_ends() {
		// The two latest ends of the symbol posts of the source of the current cursor, and the index of the latest.
		State source{Limits::max_state};
		size_t latest_end{0};
		size_t second_latest_end{0};
		size_t latest_index{0};
		for (size_t cursor{0}; cursor < cursors_.symbol_post.size(); ++cursor) {
			const auto [cursor_source, index]{cursors_.symbol_post[cursor]};
			if (cursor_source != source) {
				source = cursor_source;
				latest_end = second_latest_end = latest_index = 0;
				size_t post_index{0};
				for (const SymbolPost& symbol_post : nft_.delta[source]) {
					size_t post_end{0};
					for (const State target : symbol_post.targets) { post_end = std::max(post_end, end_of(target)); }
					if (post_end > latest_end) {
						second_latest_end = latest_end;
						latest_end = post_end;
						latest_index = post_index;
					} else {
						second_latest_end = std::max(second_latest_end, post_end);
					}
					++post_index;
				}
			}
			cursors_.other_end.push_back(index == latest_index ? second_latest_end : latest_end);
			const auto ends_begin{static_cast<std::ptrdiff_t>(cursors_.target_ends.size())};
			cursors_.ends_begin.push_back(cursors_.target_ends.size());
			for (const State target : cursor_of(static_cast<State>(num_of_states_ + cursor)).second->targets) {
				cursors_.target_ends.push_back(end_of(target));
			}
			std::sort(cursors_.target_ends.begin() + ends_begin, cursors_.target_ends.end());
			cursors_.target_ends.erase(
				std::unique(cursors_.target_ends.begin() + ends_begin, cursors_.target_ends.end()),
				cursors_.target_ends.end()
			);
		}
		cursors_.ends_begin.push_back(cursors_.target_ends.size());
	}

	State cursor(const State source, const StatePost::const_iterator symbol_post) const {
		const State cursor{
			cursors_.of_symbol_post
				[cursors_.first_symbol_post[source] + static_cast<size_t>(symbol_post - nft_.delta[source].begin())]
		};
		MATA_ASSERT(cursor != Limits::max_state);
		return static_cast<State>(num_of_states_ + cursor);
	}
	std::pair<State, StatePost::const_iterator> cursor_of(const State place) const {
		const auto [source, index]{cursors_.symbol_post[place - num_of_states_]};
		return {source, nft_.delta[source].begin() + static_cast<std::ptrdiff_t>(index)};
	}

	/// Whether the operand, the LHS if @p is_lhs, reads the aligned level @p position of @p schedule.
	static bool reads(const CompositionSchedule& schedule, const bool is_lhs, const size_t position) {
		const CompositionSchedule::Owner owner{schedule.positions[position].owner};
		return owner == CompositionSchedule::Owner::Sync ||
			   owner == (is_lhs ? CompositionSchedule::Owner::Lhs : CompositionSchedule::Owner::Rhs);
	}

	const Nft& nft_;
	const size_t num_of_states_;
	const JumpMode jump_mode_;
	/// Empty without jump transitions.
	Cursors cursors_;
	/// Whether the pipeline inserts levels into the operand.
	const bool is_padded_;
	const bool chooses_again_;
	const RoundLookahead lookahead_;
	/// Indexed by aligned level, for a padded operand: whether its padded copy is at a state on it, and, once
	///  @c prepare_runs() has run, the first aligned level from it on where it is (one more entry, for the end of the
	///  round).
	BoolVector has_padded_state_at_{};
	std::vector<size_t> next_padded_state_{};
	/// Indexed by aligned level: the level of the operand after reading it, 0 at the end of the round.
	std::vector<Level> next_level_{};
	/// Indexed by aligned level, once @c prepare_runs() has run: the level of the operand when it is read
	///  (@c CompositionSchedule::Position).
	std::vector<Level> level_at_{};
	/// Indexed by aligned level, and one more entry for the end of the round, once @c prepare_runs() has run: the first
	///  aligned level from it on the operand reads.
	std::vector<size_t> next_read_{};
	/// Indexed by level of the operand with jumps: the aligned level it is read on.
	std::vector<size_t> read_position_{};
	/// Indexed by state, once @c prepare_runs() has run under a jump mode: whether it has a single transition.
	BoolVector has_single_transition_{};
	size_t max_jump_span_{0};

	size_t num_of_positions() const { return next_level_.size(); }
};

/**
 * @brief The general composition of two NFTs by a traversal of the aligned configurations reachable from the
 *  initial pairs.
 *
 * The pipeline of @c compose_general_reference() pads copies of the operands to the aligned levels, adds a whole-round
 *  self-loop of EPSILON and DONT_CARE to each of their zero-level states, and builds their product. A round of that
 *  product is a round of both operands, or a round of one operand against the self-loop of the other one. This class
 *  builds exactly these rounds over the original operands: a configuration is a pair of operand places (a state, or
 *  a cursor inside a jump transition, see @c DirectOperand), the aligned level read next (@c CompositionSchedule), and
 *  which operands move in the current round; a padded level is a cursor move that emits the symbol of the operand
 *  reading it, or EPSILON for an operand waiting in its self-loop.
 *  On a synchronization level, DONT_CARE matches every symbol of the other operand and emits it, EPSILON included, as
 *  the product of the pipeline does (#561); so a moving operand reads DONT_CARE against a waiting one as EPSILON.
 *  The result has the same relation as the pipeline result, EPSILON included, except that a round where both
 *  operands would wait does not exist (the pipeline has one only when all aligned levels are a single
 *  synchronization level, which is left to it).
 *
 * Pruning, none of which changes the relation:
 * - A configuration is created only when both operands can still synchronize in the round (the synchronization
 *   types of the fast composer), and a waiting round only when the moving operand can read EPSILON on every
 *   synchronization level left.
 * - When every level of both operands is a synchronization level, a round of one operand alone emits nothing but
 *   EPSILON. Such rounds of the two operands commute, so the EPSILON-composition filter of the fast composer keeps
 *   only the interleavings in which the LHS moves alone before the RHS does.
 *
 * A projected synchronization level gets no result level: reading it is a step of the move that reads the kept level
 *  before it, which goes on to the configurations after it.
 *
 * Where both operands stay inside their jumps or at states that do not read yet, every level has a single move up to
 *  the next level where anything can change, which is found without reading the levels in between
 *  (@c follow_run()). Under @c JumpMode::RepeatSymbol and @c JumpMode::AppendDontCares, a move goes on along such
 *  levels, and along any further levels with a single move, as one result jump transition, as far as the kept levels
 *  emit what the jump reads. A configuration created on such a stretch reads it through fresh states
 *  (@c read_stretch()), one per jump transition, or one per kept level under @c JumpMode::NoJump. Runs are followed
 *  only once an operand has a jump of at least @c MIN_RUN_SPAN aligned levels.
 */
class DirectGeneralComposer {
  public:
	DirectGeneralComposer(
		const Nft& lhs,
		const Nft& rhs,
		const bool lhs_has_jumps,
		const bool rhs_has_jumps,
		const CompositionSchedule& schedule,
		const OrdVector<Level>& lhs_sync_levels,
		const OrdVector<Level>& rhs_sync_levels,
		const bool project_out_sync_levels,
		const JumpMode jump_mode
	)
		: lhs_{lhs, lhs_has_jumps, schedule, true, lhs_sync_levels, jump_mode},
		  rhs_{rhs, rhs_has_jumps, schedule, false, rhs_sync_levels, jump_mode},
		  schedule_{schedule},
		  num_of_positions_{schedule.positions.size()},
		  jump_mode_{jump_mode},
		  follows_runs_{std::max(lhs_.max_jump_span(), rhs_.max_jump_span()) >= MIN_RUN_SPAN},
		  lhs_alone_action_{
			  lhs.levels.num_of_levels == lhs_sync_levels.size() ? EpsilonFilterAction::SilentLhsOnlyMove
																 : EpsilonFilterAction::NonSilentLhsOnlyMove
		  },
		  rhs_alone_action_{
			  rhs.levels.num_of_levels == rhs_sync_levels.size() ? EpsilonFilterAction::SilentRhsOnlyMove
																 : EpsilonFilterAction::NonSilentRhsOnlyMove
		  },
		  num_of_filter_modes_{
			  lhs_alone_action_ == EpsilonFilterAction::SilentLhsOnlyMove &&
					  rhs_alone_action_ == EpsilonFilterAction::SilentRhsOnlyMove
				  ? NUMBER_OF_EPSILON_FILTER_MODES
				  : 1
		  },
		  num_of_layers_{num_of_filter_modes_ + NUMBER_OF_MODES * (num_of_positions_ - 1)},
		  configurations_{lhs_.num_of_places() * num_of_layers_, rhs_.num_of_places()},
		  lhs_reads_(num_of_positions_),
		  rhs_reads_(num_of_positions_) {
		MATA_ASSERT(num_of_positions_ > 1);
		is_sync_ahead_.resize(num_of_positions_ + 1, false);
		is_lhs_done_.resize(num_of_positions_ + 1, true);
		is_rhs_done_.resize(num_of_positions_ + 1, true);
		for (size_t position{num_of_positions_}; position-- > 0;) {
			const CompositionSchedule::Owner owner{schedule.positions[position].owner};
			is_sync_ahead_[position] = owner == CompositionSchedule::Owner::Sync || is_sync_ahead_[position + 1];
			is_lhs_done_[position] = owner == CompositionSchedule::Owner::Rhs && is_lhs_done_[position + 1];
			is_rhs_done_[position] = owner == CompositionSchedule::Owner::Lhs && is_rhs_done_[position + 1];
		}
		is_projected_.resize(num_of_positions_, false);
		result_level_.resize(num_of_positions_, 0);
		for (size_t position{0}; position < num_of_positions_; ++position) {
			is_projected_[position] =
				project_out_sync_levels && schedule.positions[position].owner == CompositionSchedule::Owner::Sync;
			result_level_[position] = num_of_result_levels_;
			if (!is_projected_[position]) { ++num_of_result_levels_; }
		}
		MATA_ASSERT(num_of_result_levels_ > 0);
		if (!follows_runs_) { return; }
		lhs_.prepare_runs(schedule, true, jump_mode != JumpMode::NoJump);
		rhs_.prepare_runs(schedule, false, jump_mode != JumpMode::NoJump);
		for (auto& next : next_of_owner_) { next.assign(num_of_positions_ + 1, num_of_positions_); }
		for (auto& next : next_kept_of_owner_) { next.assign(num_of_positions_ + 1, num_of_positions_); }
		same_flags_until_.resize(num_of_positions_, 0);
		for (size_t position{num_of_positions_}; position-- > 0;) {
			for (size_t owner{0}; owner < NUMBER_OF_OWNERS; ++owner) {
				next_of_owner_[owner][position] = next_of_owner_[owner][position + 1];
				next_kept_of_owner_[owner][position] = next_kept_of_owner_[owner][position + 1];
			}
			const auto owner{static_cast<size_t>(schedule.positions[position].owner)};
			next_of_owner_[owner][position] = position;
			if (!is_projected_[position]) { next_kept_of_owner_[owner][position] = position; }
			const bool has_same_flags{
				position + 1 < num_of_positions_ && is_sync_ahead_[position] == is_sync_ahead_[position + 1] &&
				is_lhs_done_[position] == is_lhs_done_[position + 1] &&
				is_rhs_done_[position] == is_rhs_done_[position + 1]
			};
			same_flags_until_[position] = has_same_flags ? same_flags_until_[position + 1] : position;
		}
		last_kept_.resize(num_of_positions_, num_of_positions_);
		for (size_t position{0}; position < num_of_positions_; ++position) {
			if (!is_projected_[position]) {
				last_kept_[position] = position;
			} else if (position > 0) {
				last_kept_[position] = last_kept_[position - 1];
			}
		}
	}

	/// Whether the configurations of @p lhs and @p rhs on @p num_of_positions positions can be numbered.
	static bool fits(const Nft& lhs, const Nft& rhs, const size_t num_of_positions) {
		const size_t num_of_layers{NUMBER_OF_EPSILON_FILTER_MODES + NUMBER_OF_MODES * (num_of_positions - 1)};
		return DirectOperand::max_num_of_places(lhs) < (Limits::max_state - 1) / num_of_layers &&
			   DirectOperand::max_num_of_places(rhs) < Limits::max_state;
	}

	/// Build the composition.
	Nft compose() {
		SparseSet<State> initial{};
		for (const State lhs_initial : lhs_.nft().initial) {
			for (const State rhs_initial : rhs_.nft().initial) {
				initial.insert(intern(lhs_initial, rhs_initial, start_layer(EpsilonFilterMode::LhsMayMoveAlone), 0));
			}
		}
		// The states are numbered in the order they are found, so expanding them in that order is a breadth-first
		//  search that appends the post of each state to the delta in order.
		for (State source{0}; source < configuration_of_.size(); ++source) { expand(source); }
		return Nft::with_levels(
			Levels{num_of_result_levels_, std::move(levels_)}, delta_builder_.finish(), std::move(initial),
			std::move(final_)
		);
	}

  private:
	/// Which operands move in the current round.
	enum class Mode : uint8_t {
		Both = 0, ///< Both operands read a round.
		LhsAlone = 1, ///< The LHS reads a round, the RHS waits in its zero-level state.
		RhsAlone = 2, ///< The RHS reads a round, the LHS waits in its zero-level state.
	};
	static constexpr size_t NUMBER_OF_MODES{3};
	static constexpr size_t NUMBER_OF_OWNERS{3};
	/// The jump span, in aligned levels, from which runs are followed. Set conservatively above the measured break-even
	///  (k = 4): shorter spans regress multi-sync random inputs, where runs stop early.
	static constexpr size_t MIN_RUN_SPAN{16};

	/// A configuration: the operand places and the layer, which encodes either the filter mode of a configuration at
	///  the start of a round, where the places are zero-level states, or the aligned level read next and the mode of
	///  the round. A fresh state of read_stretch() has the layer num_of_layers_ and the index of its move in
	///  chain_moves_ as @c lhs.
	struct Configuration {
		State lhs;
		State rhs;
		size_t layer;
	};

	size_t start_layer(const EpsilonFilterMode filter_mode) const {
		MATA_ASSERT(static_cast<size_t>(filter_mode) < num_of_filter_modes_);
		return static_cast<size_t>(filter_mode);
	}
	size_t inner_layer(const size_t position, const Mode mode) const {
		MATA_ASSERT(0 < position && position < num_of_positions_);
		return num_of_filter_modes_ + NUMBER_OF_MODES * (position - 1) + static_cast<size_t>(mode);
	}

	/// The state of the configuration, created on the first visit.
	State intern(const State lhs_state, const State rhs_state, const size_t layer, const Level level) {
		const State row{static_cast<State>(lhs_state * num_of_layers_ + layer)};
		// The number the configuration would get: the states are numbered by their creation.
		const auto [state, inserted]{
			configurations_.insert_if_absent(row, rhs_state, static_cast<State>(configuration_of_.size()))
		};
		if (!inserted) { return state; }
		configuration_of_.push_back({lhs_state, rhs_state, layer});
		levels_.push_back(level);
		if (layer < num_of_filter_modes_ && lhs_.nft().final.contains(lhs_state) &&
			rhs_.nft().final.contains(rhs_state)) {
			final_.insert(state);
		}
		return state;
	}

	/**
	 * @brief Read the aligned level @p position from the operand places in @p mode: call @p on_move with the emitted
	 *  symbol and the operand places after each move.
	 */
	template <typename OnMove>
	void read_level(
		const State lhs_place, const State rhs_place, const size_t position, const Mode mode, OnMove&& on_move
	) {
		const bool lhs_chooses_again{
			lhs_.may_choose_again(lhs_place) && rhs_.has_state_at(rhs_place, position, mode == Mode::LhsAlone)
		};
		const bool rhs_chooses_again{
			rhs_.may_choose_again(rhs_place) && lhs_.has_state_at(lhs_place, position, mode == Mode::RhsAlone)
		};
		switch (schedule_.positions[position].owner) {
			case CompositionSchedule::Owner::Lhs:
				if (mode == Mode::RhsAlone) {
					on_move(EPSILON, lhs_place, rhs_place);
					return;
				}
				lhs_.read_level(
					lhs_place, position, lhs_chooses_again,
					[&](const Symbol symbol, const State lhs_target) { on_move(symbol, lhs_target, rhs_place); }
				);
				return;
			case CompositionSchedule::Owner::Rhs:
				if (mode == Mode::LhsAlone) {
					on_move(EPSILON, lhs_place, rhs_place);
					return;
				}
				rhs_.read_level(
					rhs_place, position, rhs_chooses_again,
					[&](const Symbol symbol, const State rhs_target) { on_move(symbol, lhs_place, rhs_target); }
				);
				return;
			case CompositionSchedule::Owner::Sync:
				break;
		}
		if (mode == Mode::LhsAlone) {
			// The waiting RHS reads EPSILON on its own levels, which EPSILON and DONT_CARE match.
			for (const Symbol symbol : {DONT_CARE, EPSILON}) {
				lhs_.read_level(lhs_place, position, lhs_chooses_again, symbol, [&](Symbol, const State lhs_target) {
					on_move(EPSILON, lhs_target, rhs_place);
				});
			}
			return;
		}
		if (mode == Mode::RhsAlone) {
			for (const Symbol symbol : {DONT_CARE, EPSILON}) {
				rhs_.read_level(rhs_place, position, rhs_chooses_again, symbol, [&](Symbol, const State rhs_target) {
					on_move(EPSILON, lhs_place, rhs_target);
				});
			}
			return;
		}
		if (!lhs_.has_jumps() && !rhs_.has_jumps()) {
			// Every target of a state of an operand without jumps is on its next level.
			synchronize(
				lhs_.nft().delta[lhs_place], rhs_.nft().delta[rhs_place],
				[&](const Symbol symbol, const SymbolPost& lhs_symbol_post, const SymbolPost& rhs_symbol_post) {
					for (const State lhs_target : lhs_symbol_post.targets) {
						for (const State rhs_target : rhs_symbol_post.targets) {
							on_move(symbol, lhs_target, rhs_target);
						}
					}
				}
			);
			return;
		}
		// A move on a later level reads into the buffers of that level.
		DirectOperand::Reads& lhs_reads{lhs_reads_[position]};
		lhs_.read_level(lhs_place, position, lhs_chooses_again, lhs_reads);
		if (lhs_reads.runs.empty()) { return; }
		DirectOperand::Reads& rhs_reads{rhs_reads_[position]};
		rhs_.read_level(rhs_place, position, rhs_chooses_again, rhs_reads);
		synchronize(
			lhs_reads.runs, rhs_reads.runs,
			[&](const Symbol symbol, const DirectOperand::ReadRun& lhs_run, const DirectOperand::ReadRun& rhs_run) {
				for (size_t lhs_index{lhs_run.begin}; lhs_index < lhs_run.end; ++lhs_index) {
					for (size_t rhs_index{rhs_run.begin}; rhs_index < rhs_run.end; ++rhs_index) {
						on_move(symbol, lhs_reads.targets[lhs_index], rhs_reads.targets[rhs_index]);
					}
				}
			}
		);
	}

	/// Whether a round in @p mode can still be finished from the operand states before the aligned level @p position.
	bool can_finish(const State lhs_state, const State rhs_state, const size_t position, const Mode mode) const {
		switch (mode) {
			case Mode::Both:
				if (is_sync_ahead_[position]) {
					const SynchronizationType lhs_sync_type{lhs_.lookahead().sync_type(lhs_state)};
					const SynchronizationType rhs_sync_type{rhs_.lookahead().sync_type(rhs_state)};
					return exist_intersection(lhs_sync_type, rhs_sync_type) &&
						   (!exist_synchronization(lhs_sync_type, rhs_sync_type) ||
							// EPSILON has no signature bit, but general composition can synchronize two EPSILON moves.
							(exist_intersection(lhs_sync_type, SynchronizationType::OnlyOnEpsilon) &&
							 exist_intersection(rhs_sync_type, SynchronizationType::OnlyOnEpsilon)) ||
							lhs_.lookahead().may_share_a_symbol(lhs_state, rhs_.lookahead(), rhs_state));
				}
				return (is_lhs_done_[position] || lhs_.lookahead().can_finish(lhs_state)) &&
					   (is_rhs_done_[position] || rhs_.lookahead().can_finish(rhs_state));
			case Mode::LhsAlone:
				return is_lhs_done_[position] || lhs_.lookahead().can_finish_alone(lhs_state);
			case Mode::RhsAlone:
				return is_rhs_done_[position] || rhs_.lookahead().can_finish_alone(rhs_state);
		}
		return false;
	}

	/// The filter mode after a round in @p mode. A round of the RHS alone leaves the LHS state as it was, and the
	///  filter refuses no round of the RHS alone, so the result does not depend on the mode the round started in.
	EpsilonFilterMode filter_mode_after(const Mode mode, const State lhs_state) const {
		if (mode != Mode::RhsAlone) { return EpsilonFilterMode::LhsMayMoveAlone; }
		return epsilon_filter_step(
				   EpsilonFilterMode::LhsMayMoveAlone, rhs_alone_action_,
				   lhs_alone_action_ == EpsilonFilterAction::SilentLhsOnlyMove &&
					   lhs_.lookahead().can_finish_alone(lhs_state),
				   false
		)
			.value();
	}

	/// A move inside a round on its way through the projected levels: the symbol it emits on its kept level and the
	///  operand places it has reached.
	struct Step {
		Symbol symbol;
		State lhs;
		State rhs;
		auto operator<=>(const Step&) const = default;
	};

	/// Where a run of moves stops: the operand places before the aligned level @c position, which is kept, or at the
	///  end of the round.
	struct RunEnd {
		State lhs;
		State rhs;
		size_t position;
	};
	/// The start of a run whose emitted symbol is fixed by @c RunStart::symbol.
	struct RunStart {
		Symbol symbol;
		State lhs;
		State rhs;
		size_t position;
		Mode mode;
		bool operator==(const RunStart&) const = default;
	};
	struct RunStartHash {
		size_t operator()(const RunStart& start) const {
			size_t hash{std::hash<Symbol>{}(start.symbol)};
			const auto mix{[&](const size_t value) {
				hash ^= value + 0x9e'37'79'b9'7f'4a'7c'15ULL + (hash << 6) + (hash >> 2);
			}};
			mix(start.lhs);
			mix(start.rhs);
			mix(start.position);
			mix(static_cast<size_t>(start.mode));
			return hash;
		}
	};

	/**
	 * @brief The symbol emitted in @p mode on an aligned level of @p owner that neither operand reads from a state, or
	 *  nothing if the operands cannot read it.
	 */
	std::optional<Symbol> symbol_on(
		const CompositionSchedule::Owner owner, const State lhs_place, const State rhs_place, const Mode mode
	) const {
		switch (owner) {
			case CompositionSchedule::Owner::Lhs:
				return mode == Mode::RhsAlone ? EPSILON : lhs_.cursor_symbol(lhs_place);
			case CompositionSchedule::Owner::Rhs:
				return mode == Mode::LhsAlone ? EPSILON : rhs_.cursor_symbol(rhs_place);
			case CompositionSchedule::Owner::Sync:
				break;
		}
		if (mode != Mode::Both) {
			const Symbol symbol{mode == Mode::LhsAlone ? lhs_.cursor_symbol(lhs_place) : rhs_.cursor_symbol(rhs_place)};
			if (!matches_epsilon(symbol)) { return std::nullopt; }
			return EPSILON;
		}
		const Symbol lhs_symbol{lhs_.cursor_symbol(lhs_place)};
		const Symbol rhs_symbol{rhs_.cursor_symbol(rhs_place)};
		if (lhs_symbol == DONT_CARE) { return rhs_symbol; }
		if (rhs_symbol == DONT_CARE || lhs_symbol == rhs_symbol) { return lhs_symbol; }
		return std::nullopt;
	}

	/**
	 * @brief Whether reading the aligned level @p position from the operand places in @p mode may have a single move,
	 *  and one that emits @p symbol if given: a cheap test on the operands that read it, see
	 *  @c DirectOperand::may_read_once().
	 *
	 * On a synchronization level both operands read, a single read of one operand leaves only the reads of the other
	 *  one that match its symbol.
	 */
	bool may_have_single_move(
		const State lhs_place,
		const State rhs_place,
		const size_t position,
		const Mode mode,
		const std::optional<Symbol> symbol
	) const {
		const CompositionSchedule::Owner owner{schedule_.positions[position].owner};
		const bool lhs_reads{mode != Mode::RhsAlone && owner != CompositionSchedule::Owner::Rhs};
		const bool rhs_reads{mode != Mode::LhsAlone && owner != CompositionSchedule::Owner::Lhs};
		const bool lhs_reads_once{
			!lhs_reads ||
			lhs_.may_read_once(
				lhs_place, position,
				lhs_.may_choose_again(lhs_place) && rhs_.has_state_at(rhs_place, position, mode == Mode::LhsAlone)
			)
		};
		const bool rhs_reads_once{
			!rhs_reads ||
			rhs_.may_read_once(
				rhs_place, position,
				rhs_.may_choose_again(rhs_place) && lhs_.has_state_at(lhs_place, position, mode == Mode::RhsAlone)
			)
		};
		const auto emits{[&](const Symbol emitted) { return !symbol.has_value() || *symbol == emitted; }};
		if (lhs_reads && rhs_reads) {
			// A single read of one operand picks the reads of the other one that match its symbol, as synchronize().
			if (lhs_reads_once && rhs_reads_once) {
				const Symbol lhs_symbol{lhs_.single_read_symbol(lhs_place)};
				const Symbol rhs_symbol{rhs_.single_read_symbol(rhs_place)};
				if (lhs_symbol == DONT_CARE) { return emits(rhs_symbol); }
				// Symbols that do not match leave no move, which the read finds.
				return (rhs_symbol != DONT_CARE && lhs_symbol != rhs_symbol) || emits(lhs_symbol);
			}
			if (lhs_reads_once) {
				const Symbol lhs_symbol{lhs_.single_read_symbol(lhs_place)};
				return rhs_.may_read_once_matching(rhs_place, lhs_symbol) && emits(lhs_symbol);
			}
			if (rhs_reads_once) {
				const Symbol rhs_symbol{rhs_.single_read_symbol(rhs_place)};
				return lhs_.may_read_once_matching(lhs_place, rhs_symbol) && emits(rhs_symbol);
			}
			return false;
		}
		if (!lhs_reads_once || !rhs_reads_once) { return false; }
		// An operand moving alone emits EPSILON on a synchronization level, and on the levels of the waiting one.
		if (owner == CompositionSchedule::Owner::Sync) { return emits(EPSILON); }
		if (lhs_reads) { return emits(lhs_.single_read_symbol(lhs_place)); }
		if (rhs_reads) { return emits(rhs_.single_read_symbol(rhs_place)); }
		return emits(EPSILON);
	}

	/**
	 * @brief Follow the moves in @p mode from the operand places @p lhs_place and @p rhs_place before the kept aligned
	 *  level @p position while every aligned level has a single move and every kept one emits @p symbol: where they
	 *  stop, or nothing if they die before. Without @p symbol, they stop at the first level where the places may
	 *  change instead: the stretch of @c read_stretch().
	 *
	 * A configuration on the way would have that move as its only continuation, so a result jump transition from the
	 *  configuration before the run to the one where it stops reads the same as the chain through them. The levels
	 *  where both operands stay at their cursors or at states they do not read are not read one by one: from
	 *  @p position up to the next level where an operand may change (@c DirectOperand::next_change()) or the facts
	 *  @c can_finish() looks at change, the places, and the symbol emitted on each owner of a level, stay the same.
	 *  Only the levels in between are read. Out of line, see @c follow_run_of_move().
	 */
	[[gnu::noinline]] std::optional<RunEnd> follow_run(
		State lhs_place, State rhs_place, size_t position, const Mode mode, const std::optional<Symbol> symbol
	) {
		run_cache_origins_.clear();
		if (symbol.has_value()) {
			const RunStart start{*symbol, lhs_place, rhs_place, position, mode};
			if (const auto cached{run_cache_.find(start)}; cached != run_cache_.end()) { return cached->second; }
		}
		// A suffix has the same stop unless it starts after that stop, where it has a newer last kept level.
		const auto finish{[&](std::optional<RunEnd> end) {
			if (symbol.has_value()) {
				for (const RunStart& origin : run_cache_origins_) {
					if (!end.has_value() || origin.position <= end->position) { run_cache_.try_emplace(origin, end); }
				}
			}
			return end;
		}};
		RunEnd stop{lhs_place, rhs_place, position};
		while (position < num_of_positions_) {
			if (symbol.has_value()) { run_cache_origins_.push_back({*symbol, lhs_place, rhs_place, position, mode}); }
			const bool is_kept{!is_projected_[position]};
			if (is_kept) { stop = {lhs_place, rhs_place, position}; }
			size_t end{next_change(lhs_place, rhs_place, position, mode)};
			if (end > position) {
				if (position + 1 < num_of_positions_) {
					if (!can_finish(lhs_place, rhs_place, position + 1, mode)) { return finish(std::nullopt); }
					end = std::min(end, same_flags_until_[position + 1]);
				}
				size_t symbol_change{end};
				for (size_t owner{0}; owner < NUMBER_OF_OWNERS; ++owner) {
					if (next_of_owner_[owner][position] >= end) { continue; }
					const std::optional<Symbol> emitted{
						symbol_on(static_cast<CompositionSchedule::Owner>(owner), lhs_place, rhs_place, mode)
					};
					if (!emitted.has_value()) { return finish(std::nullopt); }
					if (symbol.has_value() && *emitted != *symbol) {
						symbol_change = std::min(symbol_change, next_kept_of_owner_[owner][position]);
					}
				}
				if (symbol.has_value()) {
					for (size_t skipped{position + 1}; skipped < end; ++skipped) {
						run_cache_origins_.push_back({*symbol, lhs_place, rhs_place, skipped, mode});
					}
				}
				if (symbol_change < end) { return finish(RunEnd{lhs_place, rhs_place, symbol_change}); }
				if (const size_t kept{last_kept_[end - 1]}; kept < num_of_positions_ && kept >= position) {
					stop = {lhs_place, rhs_place, kept};
				}
				position = end;
				continue;
			}
			// Reading a level that branches anyway would only repeat the work of the configuration stopped at.
			if (!symbol.has_value() ||
				!may_have_single_move(
					lhs_place, rhs_place, position, mode, is_kept ? symbol : std::optional<Symbol>{}
				)) {
				return finish(stop);
			}
			// The single move, if it is one; a projected level emits nothing.
			std::vector<Step>& moves{run_steps_};
			moves.clear();
			read_steps(Step{EPSILON, lhs_place, rhs_place}, position, mode, moves);
			std::ranges::sort(moves);
			const auto [duplicates_begin, duplicates_end]{std::ranges::unique(moves)};
			moves.erase(duplicates_begin, duplicates_end);
			if (moves.empty()) { return finish(std::nullopt); }
			if (moves.size() > 1 || (is_kept && moves.front().symbol != *symbol)) { return finish(stop); }
			lhs_place = moves.front().lhs;
			rhs_place = moves.front().rhs;
			++position;
		}
		return finish(RunEnd{lhs_place, rhs_place, num_of_positions_});
	}

	/// Read the aligned level @p position in @p mode from the places of @p step into @p next_steps: the moves that can
	///  still finish the round, with the symbol they emit on a kept level, or the one of @p step on a projected level.
	void read_steps(const Step& step, const size_t position, const Mode mode, std::vector<Step>& next_steps) {
		const bool is_kept{!is_projected_[position]};
		read_level(
			step.lhs, step.rhs, position, mode,
			[&](const Symbol symbol, const State lhs_target, const State rhs_target) {
				if (position + 1 == num_of_positions_ || can_finish(lhs_target, rhs_target, position + 1, mode)) {
					next_steps.push_back({is_kept ? symbol : step.symbol, lhs_target, rhs_target});
				}
			}
		);
	}

	/**
	 * @brief Record the moves in @p mode that read the first kept aligned level from @p position on, from the operand
	 *  places @p lhs_place and @p rhs_place.
	 *
	 * A projected synchronization level has no transition of its own. Projected levels before the kept one, which only
	 *  the start of a round has, are read on the way to it; those after it are steps of the moves, which reach the
	 *  configurations before the next kept level or at the end of the round. The steps reached on each level are
	 *  deduplicated before the next level is read, so the work is bounded by the configurations of each level, not by
	 *  the paths through the projected levels, which can be exponentially many.
	 */
	void read_kept_level(const State lhs_place, const State rhs_place, size_t position, const Mode mode) {
		std::vector<Step>& steps{steps_};
		std::vector<Step>& next_steps{next_steps_};
		steps.assign(1, Step{EPSILON, lhs_place, rhs_place});
		bool has_read_kept_level{false};
		for (; position < num_of_positions_ && !steps.empty(); ++position) {
			const bool is_kept{!is_projected_[position]};
			if (is_kept && has_read_kept_level) { break; }
			next_steps.clear();
			for (const Step& step : steps) { read_steps(step, position, mode, next_steps); }
			has_read_kept_level = has_read_kept_level || is_kept;
			std::ranges::sort(next_steps);
			const auto [duplicates_begin, duplicates_end]{std::ranges::unique(next_steps)};
			next_steps.erase(duplicates_begin, duplicates_end);
			std::swap(steps, next_steps);
		}
		if (follows_runs_ && position != num_of_positions_ && jump_mode_ != JumpMode::NoJump) {
			for (const Step& step : steps) {
				if (const std::optional<RunEnd> end{
						follow_run_of_move(step.symbol, step.lhs, step.rhs, position, mode)
					}) {
					moves_.emplace_back(step.symbol, intern_run_end(*end, mode));
				}
			}
			return;
		}
		for (const Step& step : steps) {
			moves_.emplace_back(step.symbol, intern_run_end({step.lhs, step.rhs, position}, mode));
		}
	}

	/**
	 * @brief Where a move in @p mode that emits @p symbol and reaches the operand places @p lhs_place and
	 *  @p rhs_place before the kept aligned level @p position goes: under a jump mode, to the end of the run it
	 *  starts (@c follow_run()) as a jump transition, which reads @p symbol on the levels after its first one under
	 *  @c JumpMode::RepeatSymbol and DONT_CARE under @c JumpMode::AppendDontCares; nowhere if the run dies.
	 */
	std::optional<RunEnd> run_of_move(
		const Symbol symbol, const State lhs_place, const State rhs_place, const size_t position, const Mode mode
	) {
		if (!follows_runs_ || position == num_of_positions_ || jump_mode_ == JumpMode::NoJump) {
			return RunEnd{lhs_place, rhs_place, position};
		}
		return follow_run_of_move(symbol, lhs_place, rhs_place, position, mode);
	}

	/// The part of @c run_of_move() that follows the run. The members that start following runs stay out of line:
	///  inlined into the per-level reading, they take GCC's inlining budget for this file from it and slow down
	///  jump-free operands, which never follow a run.
	[[gnu::noinline]] std::optional<RunEnd> follow_run_of_move(
		const Symbol symbol, const State lhs_place, const State rhs_place, const size_t position, const Mode mode
	) {
		const Symbol run_symbol{jump_mode_ == JumpMode::RepeatSymbol || symbol == EPSILON ? symbol : DONT_CARE};
		// The common case, a move to states that branch on the next level, is decided without following the run.
		if (branches_from_state(lhs_place, rhs_place, position, mode)) {
			return RunEnd{lhs_place, rhs_place, position};
		}
		return follow_run(lhs_place, rhs_place, position, mode, run_symbol);
	}

	/**
	 * @brief The first aligned level from @p position on where an operand moving in @p mode from @p lhs_place or
	 *  @p rhs_place may change (@c DirectOperand::next_change()): @p position itself where one reads it from a state.
	 */
	size_t next_change(const State lhs_place, const State rhs_place, const size_t position, const Mode mode) const {
		if (reads_from_state(lhs_place, rhs_place, position, mode)) { return position; }
		size_t change{num_of_positions_};
		if (mode != Mode::RhsAlone) {
			change = lhs_.next_change(
				lhs_place, position, rhs_.next_state_position(rhs_place, position, mode == Mode::LhsAlone)
			);
		}
		if (mode != Mode::LhsAlone) {
			change = std::min(
				change, rhs_.next_change(
							rhs_place, position, lhs_.next_state_position(lhs_place, position, mode == Mode::RhsAlone)
						)
			);
		}
		return change;
	}

	/// Whether an operand moving in @p mode reads the aligned level @p position from a state.
	bool reads_from_state(const State lhs_place, const State rhs_place, const size_t position, const Mode mode) const {
		const CompositionSchedule::Owner owner{schedule_.positions[position].owner};
		return (mode != Mode::RhsAlone && owner != CompositionSchedule::Owner::Rhs && lhs_.is_state(lhs_place)) ||
			   (mode != Mode::LhsAlone && owner != CompositionSchedule::Owner::Lhs && rhs_.is_state(rhs_place));
	}

	/**
	 * @brief Whether a run stops before the aligned level @p position, read from the operand places in @p mode, as it
	 *  likely branches there: an operand reads it from a state with several transitions, and the other one does not
	 *  read it from a single transition, which could pick one of them. A cheaper first test than
	 *  @c may_have_single_move().
	 */
	bool branches_from_state(
		const State lhs_place, const State rhs_place, const size_t position, const Mode mode
	) const {
		const CompositionSchedule::Owner owner{schedule_.positions[position].owner};
		const bool lhs_reads{mode != Mode::RhsAlone && owner != CompositionSchedule::Owner::Rhs};
		const bool rhs_reads{mode != Mode::LhsAlone && owner != CompositionSchedule::Owner::Lhs};
		const bool lhs_branches{lhs_reads && lhs_.is_state(lhs_place) && !lhs_.has_single_transition(lhs_place)};
		const bool rhs_branches{rhs_reads && rhs_.is_state(rhs_place) && !rhs_.has_single_transition(rhs_place)};
		return lhs_reads && rhs_reads ? lhs_branches && rhs_branches : lhs_branches || rhs_branches;
	}

	/// The state of the configuration where a run in @p mode ends.
	State intern_run_end(const RunEnd& end, const Mode mode) {
		if (end.position == num_of_positions_) {
			return intern(end.lhs, end.rhs, start_layer(filter_mode_after(mode, end.lhs)), 0);
		}
		return intern(end.lhs, end.rhs, inner_layer(end.position, mode), result_level_[end.position]);
	}

	/// A fresh state on the result level @p level, not a configuration, whose single move goes to @c chain_moves_.
	State add_chain_state(const Level level) {
		const auto state{static_cast<State>(configuration_of_.size())};
		configuration_of_.push_back({static_cast<State>(chain_moves_.size()), 0, num_of_layers_});
		chain_moves_.emplace_back(EPSILON, Limits::max_state);
		levels_.push_back(level);
		return state;
	}

	/// The first kept aligned level from @p position on, or the number of aligned levels if there is none.
	size_t next_kept(const size_t position) const {
		return std::min(
			{next_kept_of_owner_[0][position], next_kept_of_owner_[1][position], next_kept_of_owner_[2][position]}
		);
	}

	/**
	 * @brief Record the moves in @p mode over the stretch of aligned levels from @p position up to @p stop, where the
	 *  operands stay at @p lhs_place and @p rhs_place (@c follow_run() without a symbol).
	 *
	 * Each configuration on the stretch would have a single move, so none is created: the moves go through fresh
	 *  states, one per kept level under @c JumpMode::NoJump and one per run (@c run_of_move()) otherwise, up to the
	 *  configuration where the stretch, or the last run, ends. Out of line, see @c follow_run_of_move().
	 */
	[[gnu::noinline]] void read_stretch(
		const State lhs_place, const State rhs_place, size_t position, const Mode mode, const size_t stop
	) {
		// The move of the last fresh state, if any; the first move is one of the expanded configuration.
		std::optional<size_t> chain_move{};
		while (true) {
			const Symbol symbol{*symbol_on(schedule_.positions[position].owner, lhs_place, rhs_place, mode)};
			const std::optional<RunEnd> end{run_of_move(symbol, lhs_place, rhs_place, next_kept(position + 1), mode)};
			if (!end.has_value()) { return; }
			const bool leaves_stretch{end->position >= stop};
			const State target{
				leaves_stretch ? intern_run_end(*end, mode) : add_chain_state(result_level_[end->position])
			};
			if (chain_move.has_value()) {
				chain_moves_[*chain_move] = {symbol, target};
			} else {
				moves_.emplace_back(symbol, target);
			}
			if (leaves_stretch) { return; }
			chain_move = chain_moves_.size() - 1;
			position = end->position;
		}
	}

	/**
	 * @brief Record the moves in @p mode from the operand places @p lhs_place and @p rhs_place before the inner aligned
	 *  level @p position, through the stretch from there if there is one (@c read_stretch()). Out of line, see
	 *  @c follow_run_of_move().
	 */
	[[gnu::noinline]] void
		read_inner_level(const State lhs_place, const State rhs_place, const size_t position, const Mode mode) {
		// A configuration that reads its level from a state has no stretch.
		if (reads_from_state(lhs_place, rhs_place, position, mode)) {
			read_kept_level(lhs_place, rhs_place, position, mode);
			return;
		}
		const std::optional<RunEnd> stretch{follow_run(lhs_place, rhs_place, position, mode, std::nullopt)};
		if (!stretch.has_value()) { return; }
		if (stretch->position > position) {
			read_stretch(lhs_place, rhs_place, position, mode, stretch->position);
		} else {
			read_kept_level(lhs_place, rhs_place, position, mode);
		}
	}

	void expand(const State source) {
		const auto [lhs_state, rhs_state, layer] = configuration_of_[source];
		moves_.clear();
		if (layer < num_of_filter_modes_) {
			const auto filter_mode{static_cast<EpsilonFilterMode>(layer)};
			if (can_finish(lhs_state, rhs_state, 0, Mode::Both)) {
				read_kept_level(lhs_state, rhs_state, 0, Mode::Both);
			}
			if (lhs_.lookahead().can_finish_alone(lhs_state) &&
				epsilon_filter_step(filter_mode, lhs_alone_action_, false, false).has_value()) {
				read_kept_level(lhs_state, rhs_state, 0, Mode::LhsAlone);
			}
			if (rhs_.lookahead().can_finish_alone(rhs_state)) {
				read_kept_level(lhs_state, rhs_state, 0, Mode::RhsAlone);
			}
		} else if (layer == num_of_layers_) {
			if (const std::pair<Symbol, State>& move{chain_moves_[lhs_state]}; move.second != Limits::max_state) {
				moves_.push_back(move);
			}
		} else {
			const size_t inner{layer - num_of_filter_modes_};
			const size_t position{inner / NUMBER_OF_MODES + 1};
			const auto mode{static_cast<Mode>(inner % NUMBER_OF_MODES)};
			if (follows_runs_) {
				read_inner_level(lhs_state, rhs_state, position, mode);
			} else {
				read_kept_level(lhs_state, rhs_state, position, mode);
			}
		}
		if (moves_.empty()) { return; }
		std::ranges::sort(moves_);
		const auto [duplicates_begin, duplicates_end]{std::ranges::unique(moves_)};
		moves_.erase(duplicates_begin, duplicates_end);
		delta_builder_.begin_state(source);
		for (size_t index{0}; index < moves_.size(); ++index) {
			if (index == 0 || moves_[index - 1].first != moves_[index].first) {
				if (index != 0) { delta_builder_.finish_key(); }
				delta_builder_.begin_key(moves_[index].first);
			}
			delta_builder_.push_sorted_target(moves_[index].second);
		}
		delta_builder_.finish_key();
		delta_builder_.finish_state();
	}

	DirectOperand lhs_;
	DirectOperand rhs_;
	const CompositionSchedule& schedule_;
	const size_t num_of_positions_;
	const JumpMode jump_mode_;
	/// Whether runs are followed, which only a jump of at least @c MIN_RUN_SPAN aligned levels pays off: otherwise,
	///  the runs are short, and reading every level as it comes is cheaper than looking for them.
	const bool follows_runs_;
	const EpsilonFilterAction lhs_alone_action_;
	const EpsilonFilterAction rhs_alone_action_;
	const size_t num_of_filter_modes_;
	const size_t num_of_layers_;
	/// Indexed by aligned level: whether a synchronization level is read at it or later in the round, and whether
	///  the LHS or the RHS has read all its levels of the round before it.
	BoolVector is_sync_ahead_{};
	BoolVector is_lhs_done_{};
	BoolVector is_rhs_done_{};
	/// Indexed by aligned level: whether it is projected out, and the result level of a configuration before it.
	BoolVector is_projected_{};
	std::vector<Level> result_level_{};
	Level num_of_result_levels_{0};
	/// Indexed by owner (@c CompositionSchedule::Owner) and aligned level, and one more entry for the end of the
	///  round: the first aligned level from it on with that owner, and the first such kept one.
	std::array<std::vector<size_t>, NUMBER_OF_OWNERS> next_of_owner_{};
	std::array<std::vector<size_t>, NUMBER_OF_OWNERS> next_kept_of_owner_{};
	/// Indexed by aligned level: the last aligned level from it on where the facts @c can_finish() looks at
	///  (@c is_sync_ahead_, @c is_lhs_done_, @c is_rhs_done_) stay the same.
	std::vector<size_t> same_flags_until_{};
	/// Indexed by aligned level: the last kept aligned level up to it, or the number of aligned levels if there is
	/// none.
	std::vector<size_t> last_kept_{};
	/// The result state of each configuration, keyed by the pair of the LHS state and the layer, and the RHS state.
	TwoDimensionalMap<State, false> configurations_;
	std::vector<Configuration> configuration_of_{};
	std::vector<Level> levels_{};
	SparseSet<State> final_{};
	nfa::DeltaBuilder delta_builder_{};
	std::vector<std::pair<Symbol, State>> moves_{};
	/// The move of each fresh state of read_stretch(), with Limits::max_state as the target until it is known or if
	///  the run dies.
	std::vector<std::pair<Symbol, State>> chain_moves_{};
	/// The steps of read_kept_level() on the current level and on the next one.
	std::vector<Step> steps_{};
	std::vector<Step> next_steps_{};
	/// The moves follow_run() reads on a level.
	std::vector<Step> run_steps_{};
	std::unordered_map<RunStart, std::optional<RunEnd>, RunStartHash> run_cache_{};
	std::vector<RunStart> run_cache_origins_{};
	/// Indexed by aligned level: the reads of each operand on a synchronization level both operands read.
	std::vector<DirectOperand::Reads> lhs_reads_;
	std::vector<DirectOperand::Reads> rhs_reads_;
};

/// The body of @c compose_general_direct() for a validated request.
std::optional<Nft> compose_directly(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	const CompositionSchedule schedule{
		lhs.levels.num_of_levels, rhs.levels.num_of_levels, lhs_sync_levels, rhs_sync_levels
	};
	// A single aligned level is a single synchronization level, where the pipeline also synchronizes the
	//  self-loops of the two operands into an EPSILON self-loop of the result.
	if (schedule.positions.size() == 1) { return std::nullopt; }
	const DirectReading lhs_reading{read_directly(lhs)};
	if (!lhs_reading.is_read) { return std::nullopt; }
	const DirectReading rhs_reading{read_directly(rhs)};
	if (!rhs_reading.is_read || !DirectGeneralComposer::fits(lhs, rhs, schedule.positions.size())) {
		return std::nullopt;
	}
	Nft result{DirectGeneralComposer{
		lhs, rhs, lhs_reading.has_jumps, rhs_reading.has_jumps, schedule, lhs_sync_levels, rhs_sync_levels,
		project_out_sync_levels, jump_mode
	}
				   .compose()};
	// A projected result is trimmed, as the pipeline one is.
	if (project_out_sync_levels || normalization == CompositionNormalization::Trim) { result.trim(); }
	result.alphabets = compose_alphabets(lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels);
	if (normalization == CompositionNormalization::Full) { normalize_fully(result, jump_mode); }
	return result;
}
} // namespace

std::optional<Nft> algorithms::compose_general_direct(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	validate_composition_request(
		"compose_general_direct", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels
	);
	return compose_directly(
		lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	);
}

Nft algorithms::compose_general(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	validate_composition_request(
		"compose_general", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels
	);
	if (std::optional<Nft> direct{compose_directly(
			lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
		)}) {
		return std::move(*direct);
	}
	return compose_general_reference(
		lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	);
}

Nft algorithms::compose_general_reference(
	const Nft& lhs,
	const Nft& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	validate_composition_request(
		"compose_general_reference", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels
	);

	// Inserts loop into the given Nft for each state with level 0.
	// The loop word is constructed using the EPSILON symbol for all levels, except for the levels
	// where is_dont_care_on_transition is true, in which case the DONT_CARE symbol is used.
	auto insert_self_loops = [&](Nft& nft, const BoolVector& is_dont_care_on_transition) {
		Word loop_word(nft.levels.num_of_levels, EPSILON);
		for (size_t i{0}; i < nft.levels.num_of_levels; i++) {
			if (is_dont_care_on_transition[i]) { loop_word[i] = DONT_CARE; }
		}

		const size_t original_num_of_states = nft.num_of_states();
		for (State s{0}; s < original_num_of_states; s++) {
			if (nft.levels[s] == 0) { nft.insert_word(s, loop_word, s); }
		}
	};

	const CompositionSchedule schedule{
		lhs.levels.num_of_levels, rhs.levels.num_of_levels, lhs_sync_levels, rhs_sync_levels
	};
	const BoolVector lhs_new_levels_mask{schedule.lhs_new_levels_mask()};
	const BoolVector rhs_new_levels_mask{schedule.rhs_new_levels_mask()};
	const OrdVector<Level> sync_levels_to_project_out{schedule.sync_positions()};

	// AppendDontCares reads each jump once, so unwind it before alignment: the inserted levels then get the waiting
	//  DONT_CARE padding, while an EPSILON jump keeps reading EPSILON on its own levels. RepeatSymbol may choose the
	//  jumps again and must keep them for product().
	const auto prepare_operand = [&](const Nft& operand, const BoolVector& new_levels_mask) {
		if (jump_mode == JumpMode::AppendDontCares) {
			return insert_levels(operand.unwind_jumps({DONT_CARE}, jump_mode), new_levels_mask, {}, jump_mode);
		}
		return insert_levels(operand, new_levels_mask, {}, jump_mode);
	};
	Nft lhs_synced{prepare_operand(lhs, lhs_new_levels_mask)};
	Nft rhs_synced{prepare_operand(rhs, rhs_new_levels_mask)};

	// Two auxiliary states (states from inserted loops) can not create a product state.
	const auto lhs_first_aux_state{static_cast<State>(lhs_synced.num_of_states())};
	const auto rhs_first_aux_state{static_cast<State>(rhs_synced.num_of_states())};

	// Insert self-loops into lhs and rhs to ensure synchronization on epsilon transitions.
	insert_self_loops(lhs_synced, lhs_new_levels_mask);
	insert_self_loops(rhs_synced, rhs_new_levels_mask);

	const auto both_final = [&](const State lhs_state, const State rhs_state) {
		return lhs_synced.final.contains(lhs_state) && rhs_synced.final.contains(rhs_state);
	};
	Nft result{
		(lhs_synced.final.empty() || lhs_synced.initial.empty() || rhs_synced.initial.empty() ||
		 rhs_synced.final.empty())
			? Nft::with_levels(lhs_synced.levels.num_of_levels)
			: composition_product(
				  lhs_synced, rhs_synced, both_final, jump_mode, lhs_first_aux_state, rhs_first_aux_state
			  )
	};
	if (project_out_sync_levels) {
		// `project_out()` allocates per state and runs its closure over all of them, and only trims at the end.
		result.trim();
		result = project_out(result, sync_levels_to_project_out, jump_mode);
	}

	result.alphabets = compose_alphabets(lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels);
	// The general composer generates no states of its own, so only `Full` and `Trim` have anything to do.
	if (normalization == CompositionNormalization::Full) {
		normalize_fully(result, jump_mode);
	} else if (normalization == CompositionNormalization::Trim && !project_out_sync_levels) {
		result.trim();
	}

	return result;
}

} // namespace mata::nft
