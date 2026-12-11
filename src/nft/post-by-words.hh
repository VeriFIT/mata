/** @file
 * @brief The multiword post of NFTs, shared by @c nft::Nft and @c nftintv::NftIntv; not installed.
 */

#ifndef MATA_SRC_NFT_POST_BY_WORDS_HH_
#define MATA_SRC_NFT_POST_BY_WORDS_HH_

#include <algorithm>
#include <array>
#include <cstdint>
#include <functional>
#include <limits>
#include <queue>
#include <span>
#include <stdexcept>
#include <type_traits>
#include <unordered_set>
#include <utility>
#include <vector>

#include "mata/nft/types.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/utils.hh"

namespace mata::nft::internal {

/// When the multiword search of Nft::post() halts early.
struct PostStop {
	/// The public predicate of Nft::post(), called with the reading-head positions of all levels; null if unset.
	const std::function<bool(State, const std::vector<size_t>&)>* is_early_exit_config{nullptr};
	/// Halt at a final zero-level state with all input consumed, or with any input if @c match_prefix. Membership
	/// only needs this, and it compares position ids, so no configuration is decoded for it.
	bool at_final{false};
	bool match_prefix{false};
};

/// A multiword Nft::post() query. A configuration keeps the reading-head positions of the used levels only:
/// projected-out levels never move.
struct PostQuery {
	const StateSet& states;
	StateSet* visited_zero_level_states;
	bool epsilon_closure_after;
	JumpMode jump_mode;
	PostStop stop;
	size_t num_of_levels;
	std::vector<Level> used_levels; ///< Ascending.
	std::vector<const Word*> used_words; ///< The word of each used level.
	std::vector<size_t> num_of_used_below; ///< For each level up to and including num_of_levels.
	/// The end is never reached when a projected-out level has a word: its reading head never moves.
	bool end_reachable;
};

/// Reading-head positions of the used levels as one mixed-radix rank below 2^32: used level i contributes
/// position * stride[i], so advancing the used levels [first, last) adds a difference of stride prefix sums.
/// @p WIDTH is the number of used levels, or std::dynamic_extent. A fixed width unrolls the decoding: with one used
/// level the rank is the position itself, two used levels take one division.
template <size_t WIDTH> class RankedPositions {
  public:
	static constexpr bool ranked{true};
	using Tuple = std::conditional_t<WIDTH == std::dynamic_extent, std::vector<uint32_t>, std::array<uint32_t, WIDTH>>;

	/// @p radices: word length + 1 for each used level, with a product @p num_of_ids that fits in 32 bits.
	RankedPositions(const std::vector<uint64_t>& radices, const uint64_t num_of_ids) : num_of_ids_{num_of_ids} {
		MATA_ASSERT(WIDTH == std::dynamic_extent || WIDTH == radices.size());
		MATA_ASSERT(num_of_ids <= std::numeric_limits<uint32_t>::max());
		if constexpr (WIDTH == std::dynamic_extent) {
			radices_.resize(radices.size());
			stride_sums_.resize(radices.size() + 1);
		}
		uint32_t stride{1};
		for (size_t used{0}; used < radices.size(); ++used) {
			radices_[used] = static_cast<uint32_t>(radices[used]);
			stride_sums_[used + 1] = stride_sums_[used] + stride;
			end_id_ += (radices_[used] - 1) * stride;
			stride *= radices_[used];
		}
	}

	static uint32_t start_id() { return 0; }
	uint32_t end_id() const { return end_id_; }
	uint64_t num_of_ids() const { return num_of_ids_; }

	void decode(uint32_t id, Tuple& tuple) const {
		if constexpr (WIDTH == std::dynamic_extent) {
			tuple.resize(radices_.size());
			if (tuple.empty()) { return; }
		}
		const size_t last{tuple.size() - 1};
		for (size_t used{0}; used < last; ++used) {
			tuple[used] = id % radices_[used];
			id /= radices_[used];
		}
		tuple[last] = id; // The rank is below the product of the radices.
	}

	/// The id of configuration @p id, whose positions are @p tuple, with the used levels [first, last) advanced.
	uint32_t advance(const uint32_t id, const Tuple& /*tuple*/, const size_t first, const size_t last) const {
		return id + (stride_sums_[last] - stride_sums_[first]);
	}

  private:
	Tuple radices_{};
	/// Prefix sums of the strides: stride_sums_[i] is the sum of the strides of the used levels below i.
	std::conditional_t<WIDTH == std::dynamic_extent, std::vector<uint32_t>, std::array<uint32_t, WIDTH + 1>>
		stride_sums_{};
	uint32_t end_id_{0};
	uint64_t num_of_ids_;
};

/// Reading-head positions of the used levels hash-consed into fixed-width blocks of one append-only arena, for when
/// the ranks would not fit in 32 bits: an id indexes its block. A successor is built in reused scratch storage and
/// looked up there, so a tuple is copied only when it is new.
class InternedPositions {
  public:
	// Read through the template parameter as 'Positions::ranked', which cppcheck does not follow.
	// cppcheck-suppress unusedStructMember
	static constexpr bool ranked{false};
	using Tuple = std::vector<size_t>;

	/// @p ends: the word length of each used level.
	explicit InternedPositions(const std::vector<size_t>& ends)
		: width_{ends.size()},
		  slots_(64, 0),
		  scratch_(width_, 0),
		  start_id_{intern(scratch_)},
		  end_id_{intern(ends)} {}

	uint32_t start_id() const { return start_id_; }
	uint32_t end_id() const { return end_id_; }
	uint64_t num_of_ids() const { return hashes_.size(); }

	void decode(const uint32_t id, Tuple& tuple) const {
		const auto block{tuples_.begin() + static_cast<std::ptrdiff_t>(id * width_)};
		tuple.assign(block, block + static_cast<std::ptrdiff_t>(width_));
	}

	/// The id of configuration @p id, with the used levels [first, last) advanced.
	uint32_t advance(const uint32_t id, const Tuple& /*tuple*/, const size_t first, const size_t last) {
		decode(id, scratch_);
		for (size_t used{first}; used < last; ++used) { ++scratch_[used]; }
		return intern(scratch_);
	}

  private:
	/// Open addressing with linear probing over the ids, at most half full; the hash of each tuple is kept.
	uint32_t intern(const Tuple& tuple) {
		const size_t hash{utils::hash_range(tuple.begin(), tuple.end())};
		size_t slot{hash & (slots_.size() - 1)};
		for (; slots_[slot] != 0; slot = (slot + 1) & (slots_.size() - 1)) {
			const uint32_t id{slots_[slot] - 1};
			if (hashes_[id] == hash &&
				std::equal(tuple.begin(), tuple.end(), tuples_.begin() + static_cast<std::ptrdiff_t>(id * width_))) {
				return id;
			}
		}
		const auto id{static_cast<uint32_t>(hashes_.size())};
		slots_[slot] = id + 1;
		hashes_.push_back(hash);
		tuples_.insert(tuples_.end(), tuple.begin(), tuple.end());
		if (2 * hashes_.size() > slots_.size()) { grow(); }
		return id;
	}

	void grow() {
		slots_.assign(2 * slots_.size(), 0);
		for (uint32_t id{0}; id < hashes_.size(); ++id) {
			size_t slot{hashes_[id] & (slots_.size() - 1)};
			while (slots_[slot] != 0) { slot = (slot + 1) & (slots_.size() - 1); }
			slots_[slot] = id + 1;
		}
	}

	size_t width_;
	std::vector<size_t> tuples_{}; ///< The arena: the tuple of id i at [i * width_, (i + 1) * width_).
	std::vector<size_t> hashes_{}; ///< The hash of each tuple, by id.
	std::vector<uint32_t> slots_; ///< id + 1, or 0 for an empty slot.
	Tuple scratch_{};
	uint32_t start_id_{0};
	uint32_t end_id_{0};
};

/**
 * @brief Which outgoing transitions of an expanded state can fire.
 *
 * All of them when the level of the state reads nothing or reads DONT_CARE next. Otherwise the EPSILON transitions
 *  and, unless @c symbol is EPSILON, the transitions reading @c symbol and DONT_CARE.
 */
struct MoveFilter {
	bool all;
	/// The next input symbol of the level of the state; EPSILON when the level reads nothing or has no input left.
	Symbol symbol;
};

/**
 * @brief The search of the multiword post over configurations (positions id, state), with @p positions for the
 *  reading-head positions. Sets @p stopped when @c query.stop halted it.
 *
 * @p moves(query, state, filter, positions_of_used_levels, expand) calls `expand(symbol, targets)` for the outgoing
 *  transitions of @p state that @p filter admits, in ascending symbol order, and returns as soon as @c expand returns
 *  true (the search stopped). It may skip a symbol whose transitions behave exactly as those of a lower symbol already
 *  expanded, since every configuration is discovered once.
 */
template <class Aut, class Positions, class Moves>
StateSet
	search_by_words(const Aut& nft, const PostQuery& query, Positions& positions, bool& stopped, const Moves& moves) {
	StateSet result{};
	const uint32_t end_id{positions.end_id()};
	const size_t num_of_states{nft.num_of_states()};

	// `visited` deduplicates configurations (so the search terminates even on cyclic inputs), keyed on the packed
	// (positions_id, state) pair. With 32-bit states the pair packs losslessly into one uint64; a 64-bit build
	// checks that the states fit (in post_by_words()). When the ids are ranks, a search that keeps going moves to a
	// bitmap over all (rank, state) pairs: no hashing and no allocation per configuration. It moves once the set
	// holds 1/256 of the bitmap's bits, so a search that ends after a few configurations never pays for clearing the
	// bitmap.
	const auto pack = [](const uint32_t positions_id, const State state) -> uint64_t {
		return (static_cast<uint64_t>(positions_id) << 32U) | static_cast<uint32_t>(state);
	};
	constexpr uint64_t max_visited_bits{uint64_t{1} << 27U}; // 16 MiB.
	const bool bitmap_fits{
		Positions::ranked && positions.num_of_ids() <= max_visited_bits / std::max<size_t>(num_of_states, 1)
	};
	const size_t bitmap_bits{bitmap_fits ? static_cast<size_t>(positions.num_of_ids() * num_of_states) : 0};
	std::unordered_set<uint64_t> visited;
	std::vector<bool> visited_bitmap{};
	auto mark_visited = [&](const uint32_t positions_id, const State state) {
		if (visited_bitmap.empty()) {
			if (!visited.insert(pack(positions_id, state)).second) { return false; }
			if (!bitmap_fits || visited.size() < bitmap_bits / 256) { return true; }
			visited_bitmap.resize(bitmap_bits);
			for (const uint64_t packed : visited) {
				visited_bitmap[((packed >> 32U) * num_of_states) + (packed & 0xFF'FF'FF'FFU)] = true;
			}
			visited = {};
			return true;
		}
		auto bit{visited_bitmap[(static_cast<size_t>(positions_id) * num_of_states) + state]};
		if (bit) { return false; }
		bit = true;
		return true;
	};

	const bool best_first{query.stop.at_final || query.stop.is_early_exit_config != nullptr};
	struct QueueItem {
		size_t consumed; // total input symbols read so far; higher = closer to a full (accepting) match
		uint32_t positions_id;
		State state;
		bool operator<(const QueueItem& other) const { return consumed < other.consumed; } // max-heap on consumed
	};
	std::priority_queue<QueueItem> best_first_queue; // used when best_first
	std::vector<std::pair<uint32_t, State>> stack; // used otherwise
	// The undecided links of EPSILON jumps (see expand_epsilon_link), a max-heap on consumed when best_first.
	struct EpsilonLink {
		size_t consumed;
		uint32_t positions_id;
		uint32_t used; // the used level the link reads
		State target; // the target of the jump
		bool operator<(const EpsilonLink& other) const { return consumed < other.consumed; }
	};
	std::vector<EpsilonLink> epsilon_links;

	// Positions of the used levels of the configuration being expanded, and of a discovered one together with the
	// positions of all levels when the public early-exit predicate needs them.
	typename Positions::Tuple current_positions{};
	typename Positions::Tuple discovered_positions{};
	std::vector<size_t> discovered_level_positions{};

	// Registers a freshly reached configuration: deduplicates it, tests the stop condition (which may halt the whole
	// search, matching a final state as soon as it is generated rather than when it is later expanded), and
	// otherwise queues it for expansion. @p consumed counts the input symbols read to reach it.
	auto discover = [&](const uint32_t positions_id, const State target, const size_t consumed) {
		if (stopped || !mark_visited(positions_id, target)) { return; }
		if (query.stop.at_final) {
			if (nft.levels[target] == 0 &&
				(query.stop.match_prefix || (query.end_reachable && positions_id == end_id)) &&
				nft.final.contains(target)) {
				stopped = true;
				return;
			}
		} else if (query.stop.is_early_exit_config != nullptr) {
			positions.decode(positions_id, discovered_positions);
			discovered_level_positions.assign(query.num_of_levels, 0);
			for (size_t used{0}; used < query.used_levels.size(); ++used) {
				discovered_level_positions[query.used_levels[used]] = discovered_positions[used];
			}
			if ((*query.stop.is_early_exit_config)(target, discovered_level_positions)) {
				stopped = true;
				return;
			}
		}
		if (best_first) {
			best_first_queue.push({consumed, positions_id, target});
		} else {
			stack.emplace_back(positions_id, target);
		}
	};

	// Decides the link on used level @p used of an EPSILON jump to @p target from @c current_positions, the positions
	// of @p positions_id: it consumes a literal EPSILON or moves silently, independently of the other links. Deciding
	// the links one at a time lets best-first search follow the most consuming continuation first.
	auto expand_epsilon_link = [&](const uint32_t positions_id, const State target, const size_t used,
								   const size_t consumed) {
		const Level target_level{nft.levels[target]};
		const size_t last_used{
			query.num_of_used_below[target_level == 0 ? nft.levels.num_of_levels : static_cast<size_t>(target_level)]
		};
		const auto reach = [&](const uint32_t next_positions_id, const size_t next_consumed) {
			if (used + 1 == last_used) {
				discover(next_positions_id, target, next_consumed);
				return;
			}
			epsilon_links.push_back({next_consumed, next_positions_id, static_cast<uint32_t>(used + 1), target});
			if (best_first) { std::push_heap(epsilon_links.begin(), epsilon_links.end()); }
		};
		const Word& word{*query.used_words[used]};
		if (current_positions[used] < word.size() && word[current_positions[used]] == EPSILON) {
			reach(positions.advance(positions_id, current_positions, used, used + 1), consumed + 1);
			if (stopped) { return; }
		}
		reach(positions_id, consumed);
	};

	for (const State state : query.states) { discover(positions.start_id(), state, 0); }

	// Two symbols match iff they are equal, or one is DONT_CARE and neither is EPSILON.
	// EPSILON matches only EPSILON. (The same relation as nft::symbols_match.)
	auto symbols_match = [](const Symbol a, const Symbol b) {
		return (a == EPSILON || b == EPSILON) ? (a == EPSILON && b == EPSILON)
											  : (a == b || a == DONT_CARE || b == DONT_CARE);
	};

	while (!stopped && (!epsilon_links.empty() || (best_first ? !best_first_queue.empty() : !stack.empty()))) {
		if (!epsilon_links.empty() && (!best_first || best_first_queue.empty() ||
									   epsilon_links.front().consumed >= best_first_queue.top().consumed)) {
			if (best_first) { std::pop_heap(epsilon_links.begin(), epsilon_links.end()); }
			const EpsilonLink link{epsilon_links.back()};
			epsilon_links.pop_back();
			positions.decode(link.positions_id, current_positions);
			expand_epsilon_link(link.positions_id, link.target, link.used, link.consumed);
			continue;
		}
		// Best-first (most input consumed) when short-circuiting, depth-first otherwise (see the worklist comment).
		uint32_t current_positions_id;
		State current_state;
		size_t current_consumed{0};
		if (best_first) {
			const QueueItem top{best_first_queue.top()};
			best_first_queue.pop();
			current_positions_id = top.positions_id;
			current_state = top.state;
			current_consumed = top.consumed;
		} else {
			const std::pair<uint32_t, State> top{stack.back()};
			stack.pop_back();
			current_positions_id = top.first;
			current_state = top.second;
		}
		positions.decode(current_positions_id, current_positions);
		const Level current_level{nft.levels[current_state]};

		if (current_level == 0) {
			if (query.visited_zero_level_states != nullptr) {
				// Keep track of visited zero level states. This is useful for the is_prefix_in_lang function.
				query.visited_zero_level_states->insert(current_state);
			}
			if (query.end_reachable && current_positions_id == end_id) {
				// A zero-level state reached with all tape symbols consumed.
				result.insert(current_state);
				if (!query.epsilon_closure_after) {
					continue; // No need to explore further unless we are computing the epsilon closure.
				}
			}
		}

		// Expand one outgoing transition (possibly a jump) of the current state.
		auto expand = [&](const Symbol transition_symbol, const auto& targets) {
			for (const State target : targets) {
				const Level target_level{nft.levels[target]};
				// The (possibly jumping) transition reads one symbol on each level it spans: [current_level,
				// stop_level). On a jump the symbol is repeated, or replaced by DONT_CARE for the trailing levels in
				// JumpMode::AppendDontCares. Projected-out levels of the span are taken without reading anything, so
				// only the used levels [first_used, last_used) of the span are read.
				const size_t stop_level{target_level == 0 ? nft.levels.num_of_levels : target_level};
				const size_t first_used{query.num_of_used_below[current_level]};
				const size_t last_used{query.num_of_used_below[stop_level]};

				if (transition_symbol == EPSILON && last_used - first_used > 1) {
					// An unwound EPSILON chain consumes a literal EPSILON or moves silently at each link.
					expand_epsilon_link(current_positions_id, target, first_used, current_consumed);
					if (stopped) { return true; }
					continue;
				}

				// Consuming step: check that one input symbol can be read on each used level of the span. A level
				// with no input left cannot be read, so the step fails. Because exhaustion is detected by the
				// reading-head position (not an EPSILON sentinel), a literal EPSILON symbol in an input word is
				// matched and consumed here by an EPSILON transition. The successor id is computed only once the
				// whole span is known to be readable, so a mismatching transition costs nothing more.
				bool consumed{true};
				for (size_t used{first_used}; used < last_used; ++used) {
					const Symbol expected = (transition_symbol == EPSILON || query.used_levels[used] == current_level ||
											 query.jump_mode != JumpMode::AppendDontCares)
												? transition_symbol
												: DONT_CARE;
					const Word& word{*query.used_words[used]};
					if (current_positions[used] >= word.size() ||
						!symbols_match(expected, word[current_positions[used]])) {
						consumed = false;
						break;
					}
				}
				if (consumed) {
					discover(
						positions.advance(current_positions_id, current_positions, first_used, last_used), target,
						current_consumed + (last_used - first_used)
					);
					if (stopped) { return true; }
				}

				// An EPSILON move can also be taken silently.
				if (transition_symbol == EPSILON) {
					discover(current_positions_id, target, current_consumed);
					if (stopped) { return true; }
				}
			}
			return false;
		};

		// Pick only the outgoing transitions that can possibly fire, instead of scanning them all.
		const size_t current_used{query.num_of_used_below[current_level]};
		const bool current_is_used{current_used < query.num_of_used_below[current_level + 1]};
		const bool current_has_symbol{
			current_is_used && current_positions[current_used] < query.used_words[current_used]->size()
		};
		const Symbol current_symbol{
			current_has_symbol ? (*query.used_words[current_used])[current_positions[current_used]] : EPSILON
		};
		moves(
			query, current_state,
			MoveFilter{.all = !current_is_used || current_symbol == DONT_CARE, .symbol = current_symbol},
			current_positions, expand
		);
	}

	return result;
}

/**
 * @brief The multiword post of @p nft (see @c Nft::post()), halting as @p stop says. Sets @p stopped when it did.
 *
 * @p no_transitions says that @p nft has no transitions; @p moves picks transitions as in @c search_by_words().
 */
template <class Aut, class Moves>
StateSet post_by_words(
	const Aut& nft,
	const bool no_transitions,
	const StateSet& states,
	const std::vector<Word>& tape_symbols,
	const BoolVector& use_tape,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode,
	const PostStop& stop,
	bool& stopped,
	const Moves& moves
) {
	MATA_ASSERT(std::ranges::all_of(states, [&](const State state) { return nft.levels[state] == 0; }));
	// With no transitions the only reachable configurations are the initial states with their reading heads still at
	// the start, so the input is fully consumed iff every word is empty.
	const bool all_input_consumed{std::ranges::all_of(tape_symbols, [](const Word& word) { return word.empty(); })};
	if (no_transitions) {
		// Honor the stop condition here too.
		if (stop.at_final) {
			for (const State state : states) {
				if ((stop.match_prefix || all_input_consumed) && nft.final.contains(state)) {
					stopped = true;
					return StateSet{state};
				}
			}
		} else if (stop.is_early_exit_config != nullptr) {
			const std::vector<size_t> start_positions(tape_symbols.size(), 0);
			for (const State state : states) {
				if ((*stop.is_early_exit_config)(state, start_positions)) {
					stopped = true;
					return StateSet{state};
				}
			}
		}
		if (visited_zero_level_states != nullptr) {
			// Keep track of visited zero level states.
			// This is useful for is_prefix_in_lang function.
			visited_zero_level_states->insert(states);
		}
		// If all tape symbols are empty (all words are epsilon), we can return existing zero level states.
		return all_input_consumed ? states : StateSet{};
	}
	if constexpr (sizeof(State) > sizeof(uint32_t)) {
		if (nft.num_of_states() > std::numeric_limits<uint32_t>::max()) {
			throw std::overflow_error("Nft::post: the NFT has more states than fit into 32 bits");
		}
	}

	PostQuery query{
		.states = states,
		.visited_zero_level_states = visited_zero_level_states,
		.epsilon_closure_after = epsilon_closure_after,
		.jump_mode = jump_mode,
		.stop = stop,
		.num_of_levels = tape_symbols.size(),
		.used_levels = {},
		.used_words = {},
		.num_of_used_below = {},
		.end_reachable = true,
	};
	std::vector<size_t> ends{};
	for (Level level{0}; level < tape_symbols.size(); ++level) {
		query.num_of_used_below.push_back(query.used_levels.size());
		if (!use_tape[level]) {
			if (!tape_symbols[level].empty()) { query.end_reachable = false; }
			continue;
		}
		query.used_levels.push_back(level);
		query.used_words.push_back(&tape_symbols[level]);
		ends.push_back(tape_symbols[level].size());
	}
	query.num_of_used_below.push_back(query.used_levels.size());

	// A configuration's reading-head positions get a 32-bit id. When the number of position tuples, the product of
	// (word length + 1) over the used levels, fits in 32 bits, the id is the mixed-radix rank of the tuple, and no
	// position tuple is copied, hashed or stored. One and two used levels, the common cases, get their own
	// instantiation. Larger inputs intern the position tuples instead, and the id indexes them.
	std::vector<uint64_t> radices{};
	uint64_t num_of_tuples{1};
	for (const size_t end : ends) {
		const uint64_t radix{uint64_t{end} + 1};
		if (radix > std::numeric_limits<uint32_t>::max() / num_of_tuples) {
			InternedPositions positions{ends};
			return search_by_words(nft, query, positions, stopped, moves);
		}
		radices.push_back(radix);
		num_of_tuples *= radix;
	}
	switch (radices.size()) {
		case 1: {
			RankedPositions<1> positions{radices, num_of_tuples};
			return search_by_words(nft, query, positions, stopped, moves);
		}
		case 2: {
			RankedPositions<2> positions{radices, num_of_tuples};
			return search_by_words(nft, query, positions, stopped, moves);
		}
		default: {
			RankedPositions<std::dynamic_extent> positions{radices, num_of_tuples};
			return search_by_words(nft, query, positions, stopped, moves);
		}
	}
}

} // namespace mata::nft::internal

#endif // MATA_SRC_NFT_POST_BY_WORDS_HH_
