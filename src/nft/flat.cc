/**
 * @file flat.cc
 * @brief PROTOTYPE (proto/nft-compose-flat): flat pair-arc NFTs and their composition; see mata/nft/flat.hh.
 */

#include "mata/nft/flat.hh"

#include <algorithm>
#include <bit>
#include <cstdint>
#include <limits>
#include <numeric>
#include <optional>
#include <vector>

namespace mata::nft::flat {

namespace {

constexpr State NO_STATE{std::numeric_limits<State>::max()};

/// One pair arc, for sorting.
struct Arc {
	Symbol input;
	Symbol output;
	State target;
};

/**
 * Open-addressing hash table from a result configuration (lhs state, rhs state, filter bit) to the result state.
 *  The key packs the configuration into 64 bits: lhs state below 2^31, rhs state below 2^32.
 */
class StateTable {
  public:
	explicit StateTable(const size_t expected) {
		size_t capacity{16};
		while (capacity < 2 * expected) { capacity <<= 1; }
		resize(capacity);
	}

	static std::uint64_t key(const State lhs, const State rhs, const std::uint8_t filter) {
		return (static_cast<std::uint64_t>(lhs) << 33) | (static_cast<std::uint64_t>(rhs) << 1) | filter;
	}

	/// The state stored for @p k, or @p fresh after storing it, and whether it was stored now.
	std::pair<State, bool> find_or_insert(const std::uint64_t k, const State fresh) {
		if (2 * (size_ + 1) > slots_.size()) { grow(); }
		size_t slot{hash(k)};
		while (true) {
			Slot& entry{slots_[slot]};
			if (entry.key == EMPTY) {
				entry.key = k;
				entry.value = fresh;
				++size_;
				return {fresh, true};
			}
			if (entry.key == k) { return {entry.value, false}; }
			slot = (slot + 1) & mask_;
		}
	}

  private:
	static constexpr std::uint64_t EMPTY{std::numeric_limits<std::uint64_t>::max()};
	/// Key and value side by side, so that a probe touches one cache line.
	struct Slot {
		std::uint64_t key;
		State value;
	};
	std::vector<Slot> slots_{};
	std::uint64_t mask_{0};
	int shift_{0};
	size_t size_{0};

	size_t hash(const std::uint64_t k) const {
		return static_cast<size_t>((k * 0x9E3779B97F4A7C15ULL) >> shift_);
	}

	void resize(const size_t capacity) {
		slots_.assign(capacity, Slot{EMPTY, NO_STATE});
		mask_ = capacity - 1;
		shift_ = 64 - std::countr_zero(capacity);
	}

	void grow() {
		std::vector<Slot> old{std::move(slots_)};
		resize(old.size() * 2);
		for (const Slot& entry : old) {
			if (entry.key == EMPTY) { continue; }
			size_t slot{hash(entry.key)};
			while (slots_[slot].key != EMPTY) { slot = (slot + 1) & mask_; }
			slots_[slot] = entry;
		}
	}
};

/// The first position in [first, last) of @p symbols holding at least @p symbol; galloping from @p first.
size_t gallop(const std::vector<Symbol>& symbols, size_t first, const size_t last, const Symbol symbol) {
	size_t step{1};
	size_t low{first};
	while (first < last && symbols[first] < symbol) {
		low = first + 1;
		first += step;
		step <<= 1;
	}
	const size_t high{std::min(first, last)};
	return static_cast<size_t>(
		std::lower_bound(symbols.begin() + static_cast<std::ptrdiff_t>(low),
						 symbols.begin() + static_cast<std::ptrdiff_t>(high), symbol) -
		symbols.begin()
	);
}

/// The first arc position of state @p s whose symbol on @p tape is EPSILON (EPSILON sorts last), or its end.
size_t epsilon_start(const FlatNft& aut, const std::vector<Symbol>& tape, const State s) {
	size_t pos{aut.offsets[s + 1]};
	while (pos > aut.offsets[s] && tape[pos - 1] == EPSILON) { --pos; }
	return pos;
}

thread_local ComposeStats stats{};

} // namespace

ComposeStats& last_compose_stats() { return stats; }

std::optional<FlatNft> FlatNft::from_nft(const Nft& nft) {
	if (nft.levels.num_of_levels != 2) { return std::nullopt; }
	const size_t n{nft.num_of_states()};
	std::vector<State> renaming(n, NO_STATE);
	State count{0};
	for (State s{0}; s < n; ++s) {
		if (nft.levels[s] == 0) {
			renaming[s] = count++;
		} else if (nft.levels[s] != 1) {
			return std::nullopt;
		}
	}
	FlatNft flat;
	flat.offsets.reserve(count + 1);
	flat.final.assign(count, 0);
	for (const State s : nft.initial) {
		if (s >= n || renaming[s] == NO_STATE) { return std::nullopt; }
		flat.initial.push_back(renaming[s]);
	}
	std::ranges::sort(flat.initial);
	flat.initial.erase(std::unique(flat.initial.begin(), flat.initial.end()), flat.initial.end());
	for (const State s : nft.final) {
		if (s >= n || renaming[s] == NO_STATE) { return std::nullopt; }
		flat.final[renaming[s]] = 1;
	}
	const size_t transitions{nft.delta.num_of_transitions()};
	flat.input.reserve(transitions / 2 + 1);
	flat.output.reserve(transitions / 2 + 1);
	flat.target.reserve(transitions / 2 + 1);
	for (State s{0}; s < n; ++s) {
		if (renaming[s] == NO_STATE) { continue; }
		for (const SymbolPost& post : nft.delta[s]) {
			if (post.symbol == DONT_CARE) { return std::nullopt; }
			for (const State middle : post.targets) {
				if (middle >= n) { return std::nullopt; }
				if (renaming[middle] != NO_STATE) {
					if (post.symbol != EPSILON) { return std::nullopt; } // A jump.
					flat.input.push_back(EPSILON);
					flat.output.push_back(EPSILON);
					flat.target.push_back(renaming[middle]);
					continue;
				}
				for (const SymbolPost& second : nft.delta[middle]) {
					if (second.symbol == DONT_CARE) { return std::nullopt; }
					for (const State t : second.targets) {
						if (t >= n || renaming[t] == NO_STATE) { return std::nullopt; }
						flat.input.push_back(post.symbol);
						flat.output.push_back(second.symbol);
						flat.target.push_back(renaming[t]);
					}
				}
			}
		}
		flat.offsets.push_back(static_cast<std::uint32_t>(flat.target.size()));
	}
	flat.order = ArcOrder::ByInput; // Symbol posts are sorted by symbol.
	return flat;
}

void FlatNft::sort_arcs(const ArcOrder new_order) {
	// Arcs of an identity (ArcOrder::Both) are already ordered by every tape.
	if (new_order == order || new_order == ArcOrder::None || order == ArcOrder::Both) { return; }
	std::vector<Arc> buffer;
	const std::vector<Symbol>& key{new_order == ArcOrder::ByInput ? input : output};
	for (size_t s{0}; s < num_of_states(); ++s) {
		const size_t first{offsets[s]};
		const size_t last{offsets[s + 1]};
		if (last - first < 2) { continue; }
		bool sorted{true};
		for (size_t i{first + 1}; i < last; ++i) {
			if (key[i] < key[i - 1]) {
				sorted = false;
				break;
			}
		}
		if (sorted) { continue; }
		buffer.clear();
		for (size_t i{first}; i < last; ++i) { buffer.push_back({input[i], output[i], target[i]}); }
		if (new_order == ArcOrder::ByInput) {
			std::ranges::stable_sort(buffer, {}, &Arc::input);
		} else {
			std::ranges::stable_sort(buffer, {}, &Arc::output);
		}
		for (size_t i{first}; i < last; ++i) {
			input[i] = buffer[i - first].input;
			output[i] = buffer[i - first].output;
			target[i] = buffer[i - first].target;
		}
	}
	order = new_order;
}

Nft FlatNft::to_nft() const {
	const size_t n{num_of_states()};
	// Every state's arcs, sorted by (input, output, target) and duplicate-free, one state at a time.
	std::vector<Arc> arcs;
	arcs.reserve(num_of_arcs());
	std::vector<std::uint32_t> arc_offsets(n + 1, 0);
	for (size_t s{0}; s < n; ++s) {
		const size_t begin{arcs.size()};
		for (size_t i{offsets[s]}; i < offsets[s + 1]; ++i) { arcs.push_back({input[i], output[i], target[i]}); }
		const auto range_begin{arcs.begin() + static_cast<std::ptrdiff_t>(begin)};
		std::sort(range_begin, arcs.end(), [](const Arc& a, const Arc& b) {
			return std::tie(a.input, a.output, a.target) < std::tie(b.input, b.output, b.target);
		});
		arcs.erase(
			std::unique(range_begin, arcs.end(), [](const Arc& a, const Arc& b) {
				return a.input == b.input && a.output == b.output && a.target == b.target;
			}),
			arcs.end()
		);
		arc_offsets[s + 1] = static_cast<std::uint32_t>(arcs.size());
	}
	DeltaBuilder builder(2 * n);
	// Level-0 states: one key per input symbol.
	State next_middle{static_cast<State>(n)};
	std::vector<std::pair<State, std::pair<std::uint32_t, std::uint32_t>>> middles; // (state, arc range).
	for (size_t s{0}; s < n; ++s) {
		builder.begin_state(static_cast<State>(s));
		size_t i{arc_offsets[s]};
		const size_t last{arc_offsets[s + 1]};
		while (i < last) {
			const Symbol symbol{arcs[i].input};
			builder.begin_key(symbol);
			size_t group_end{i};
			while (group_end < last && arcs[group_end].input == symbol) { ++group_end; }
			// EPSILON sorts last, so EPSILON:EPSILON arcs end the EPSILON group; they become EPSILON transitions from
			//  level 0 to level 0, whose (level-0) targets precede the level-1 state of the group's other arcs.
			size_t middle_end{group_end};
			if (symbol == EPSILON) {
				while (middle_end > i && arcs[middle_end - 1].output == EPSILON) { --middle_end; }
				for (size_t k{middle_end}; k < group_end; ++k) { builder.push_sorted_target(arcs[k].target); }
			}
			if (middle_end > i) {
				builder.push_sorted_target(next_middle); // Larger than every level-0 state.
				middles.push_back({next_middle, {static_cast<std::uint32_t>(i), static_cast<std::uint32_t>(middle_end)}});
				++next_middle;
			}
			builder.finish_key();
			i = group_end;
		}
		builder.finish_state();
	}
	// Level-1 states: one key per output symbol; the arcs of a group are sorted by (output, target).
	for (const auto& [middle, range] : middles) {
		builder.begin_state(middle);
		size_t i{range.first};
		while (i < range.second) {
			const Symbol symbol{arcs[i].output};
			builder.begin_key(symbol);
			while (i < range.second && arcs[i].output == symbol) {
				builder.push_sorted_target(arcs[i].target);
				++i;
			}
			builder.finish_key();
		}
		builder.finish_state();
	}
	std::vector<Level> levels(n + middles.size(), 0);
	std::fill(levels.begin() + static_cast<std::ptrdiff_t>(n), levels.end(), 1);
	utils::SparseSet<State> initial_states;
	for (const State s : initial) { initial_states.insert(s); }
	utils::SparseSet<State> final_states;
	for (size_t s{0}; s < n; ++s) {
		if (final[s]) { final_states.insert(static_cast<State>(s)); }
	}
	return Nft{builder.finish(), std::move(initial_states), std::move(final_states), Levels{2, std::move(levels)}};
}

FlatNft compose(const FlatNft& lhs_in, const FlatNft& rhs_in, const ComposeOptions options) {
	// Without an initial or a final state on either side the result is empty: return it without exploring, as
	//  nfa::intersection does.
	const auto has_final = [](const FlatNft& aut) { return std::ranges::find(aut.final, 1) != aut.final.end(); };
	if (lhs_in.initial.empty() || rhs_in.initial.empty() || !has_final(lhs_in) || !has_final(rhs_in)) {
		FlatNft empty;
		const bool identities{lhs_in.order == ArcOrder::Both && rhs_in.order == ArcOrder::Both};
		empty.order = identities ? ArcOrder::Both : ArcOrder::None;
		return empty;
	}
	// The LHS synchronizes on its output, the RHS on its input: each sorted so by that tape.
	std::optional<FlatNft> lhs_sorted;
	std::optional<FlatNft> rhs_sorted;
	if (lhs_in.order != ArcOrder::ByOutput && lhs_in.order != ArcOrder::Both) {
		lhs_sorted = lhs_in;
		lhs_sorted->sort_arcs(ArcOrder::ByOutput);
	}
	if (rhs_in.order != ArcOrder::ByInput && rhs_in.order != ArcOrder::Both) {
		rhs_sorted = rhs_in;
		rhs_sorted->sort_arcs(ArcOrder::ByInput);
	}
	const FlatNft& lhs{lhs_sorted ? *lhs_sorted : lhs_in};
	const FlatNft& rhs{rhs_sorted ? *rhs_sorted : rhs_in};

	FlatNft result;
	std::vector<State> pair_lhs;
	std::vector<State> pair_rhs;
	std::vector<std::uint8_t> pair_filter;
	StateTable table{1024}; // Grows with the product, not with the operands.
	const auto state_of{[&](const State l, const State r, const std::uint8_t filter) {
		const auto [state, inserted]{
			table.find_or_insert(StateTable::key(l, r, filter), static_cast<State>(pair_lhs.size()))
		};
		if (inserted) {
			pair_lhs.push_back(l);
			pair_rhs.push_back(r);
			pair_filter.push_back(filter);
		}
		return state;
	}};
	const auto emit{[&](const Symbol in, const Symbol out, const State t) {
		result.input.push_back(in);
		result.output.push_back(out);
		result.target.push_back(t);
	}};
	for (const State l : lhs.initial) {
		for (const State r : rhs.initial) { result.initial.push_back(state_of(l, r, 0)); }
	}

	for (size_t current{0}; current < pair_lhs.size(); ++current) {
		const State l{pair_lhs[current]};
		const State r{pair_rhs[current]};
		const std::uint8_t filter{pair_filter[current]};
		const size_t lhs_first{lhs.offsets[l]};
		const size_t lhs_eps{epsilon_start(lhs, lhs.output, l)};
		const size_t lhs_last{lhs.offsets[l + 1]};
		const size_t rhs_first{rhs.offsets[r]};
		const size_t rhs_eps{epsilon_start(rhs, rhs.input, r)};
		const size_t rhs_last{rhs.offsets[r + 1]};

		// Synchronized moves: merge the non-EPSILON ranges, galloping over the longer gaps.
		size_t i{lhs_first};
		size_t j{rhs_first};
		while (i < lhs_eps && j < rhs_eps) {
			const Symbol x{lhs.output[i]};
			const Symbol y{rhs.input[j]};
			if (x < y) {
				i = gallop(lhs.output, i + 1, lhs_eps, y);
			} else if (y < x) {
				j = gallop(rhs.input, j + 1, rhs_eps, x);
			} else {
				size_t i_end{i + 1};
				while (i_end < lhs_eps && lhs.output[i_end] == x) { ++i_end; }
				size_t j_end{j + 1};
				while (j_end < rhs_eps && rhs.input[j_end] == x) { ++j_end; }
				for (size_t a{i}; a < i_end; ++a) {
					for (size_t b{j}; b < j_end; ++b) {
						emit(lhs.input[a], rhs.output[b], state_of(lhs.target[a], rhs.target[b], 0));
					}
				}
				i = i_end;
				j = j_end;
			}
		}
		// LHS-only moves (EPSILON on the LHS output), only before any RHS-only move.
		if (filter == 0) {
			for (size_t a{lhs_eps}; a < lhs_last; ++a) {
				emit(lhs.input[a], EPSILON, state_of(lhs.target[a], r, 0));
			}
		}
		// RHS-only moves (EPSILON on the RHS input). Afterwards the LHS may not move alone; if it has no such move,
		//  the filter needs no bit. A non-final LHS state with no synchronizing move could never move again then.
		const bool lhs_has_only_move{lhs_eps < lhs_last};
		const bool lhs_stuck{!lhs.final[l] && lhs_eps == lhs_first};
		if (!lhs_stuck) {
			const std::uint8_t next_filter{lhs_has_only_move ? std::uint8_t{1} : std::uint8_t{0}};
			for (size_t b{rhs_eps}; b < rhs_last; ++b) {
				emit(EPSILON, rhs.output[b], state_of(l, rhs.target[b], next_filter));
			}
		}
		result.offsets.push_back(static_cast<std::uint32_t>(result.target.size()));
	}
	stats.pairs_created = pair_lhs.size();
	stats.arcs_created = result.target.size();

	// Trim: keep the states that reach a final state (all are reachable by construction).
	const size_t n{pair_lhs.size()};
	result.final.assign(n, 0);
	for (size_t s{0}; s < n; ++s) { result.final[s] = lhs.final[pair_lhs[s]] && rhs.final[pair_rhs[s]] ? 1 : 0; }
	// The product of two identities is an identity, and its arcs come out ordered: synchronized moves by ascending
	//  symbol, then the EPSILON moves.
	const ArcOrder result_order{
		lhs_in.order == ArcOrder::Both && rhs_in.order == ArcOrder::Both ? ArcOrder::Both : ArcOrder::None
	};
	if (!options.trim) {
		result.order = result_order;
		stats.pairs_kept = n;
		return result;
	}
	// Mark the states that reach a final state: a breadth-first search backward from the final states over a reverse
	//  index. Breadth-first, not depth-first: each wave reads the index in long ascending runs, while a stack jumps
	//  around it. On a 35 M-state intersection with 3 final states that is 1.8 s against 9.3 s.
	std::vector<std::uint32_t> reverse_offsets(n + 1, 0);
	for (const State t : result.target) { ++reverse_offsets[t + 1]; }
	std::partial_sum(reverse_offsets.begin(), reverse_offsets.end(), reverse_offsets.begin());
	std::vector<State> reverse_sources(result.target.size());
	{
		std::vector<std::uint32_t> fill{reverse_offsets.begin(), reverse_offsets.end() - 1};
		for (size_t s{0}; s < n; ++s) {
			for (size_t a{result.offsets[s]}; a < result.offsets[s + 1]; ++a) {
				reverse_sources[fill[result.target[a]]++] = static_cast<State>(s);
			}
		}
	}
	std::vector<std::uint64_t> useful((n + 63) / 64, 0);
	const auto is_useful = [&](const size_t s) { return (useful[s >> 6] >> (s & 63)) & 1; };
	const auto mark = [&](const size_t s) { useful[s >> 6] |= std::uint64_t{1} << (s & 63); };
	std::vector<State> queue;
	for (size_t s{0}; s < n; ++s) {
		if (result.final[s]) {
			mark(s);
			queue.push_back(static_cast<State>(s));
		}
	}
	for (size_t head{0}; head < queue.size(); ++head) {
		const State t{queue[head]};
		for (size_t k{reverse_offsets[t]}; k < reverse_offsets[t + 1]; ++k) {
			const State s{reverse_sources[k]};
			if (!is_useful(s)) {
				mark(s);
				queue.push_back(s);
			}
		}
	}
	size_t kept{0};
	for (const std::uint64_t word : useful) { kept += static_cast<size_t>(std::popcount(word)); }
	result.order = result_order; // Trimming keeps the order of the remaining arcs.
	stats.pairs_kept = kept;
	if (kept == n) { return result; } // Every state is useful, so every arc is kept, too.
	// Compact in place: the renaming keeps the order of states, so every state and arc moves to a lower or equal
	//  position, and nothing is overwritten before it is read.
	std::vector<State> renaming(n, NO_STATE);
	{
		State next{0};
		for (size_t s{0}; s < n; ++s) {
			if (is_useful(s)) { renaming[s] = next++; }
		}
	}
	size_t arcs{0};
	for (size_t s{0}; s < n; ++s) {
		if (!is_useful(s)) { continue; }
		const State into{renaming[s]};
		const size_t first{result.offsets[s]};
		const size_t last{result.offsets[s + 1]};
		result.offsets[into] = static_cast<std::uint32_t>(arcs);
		for (size_t a{first}; a < last; ++a) {
			const State t{renaming[result.target[a]]};
			if (t == NO_STATE) { continue; }
			result.input[arcs] = result.input[a];
			result.output[arcs] = result.output[a];
			result.target[arcs] = t;
			++arcs;
		}
		result.final[into] = result.final[s];
	}
	result.offsets[kept] = static_cast<std::uint32_t>(arcs);
	result.offsets.resize(kept + 1);
	result.final.resize(kept);
	result.input.resize(arcs);
	result.output.resize(arcs);
	result.target.resize(arcs);
	std::vector<State> initial;
	for (const State s : result.initial) {
		if (renaming[s] != NO_STATE) { initial.push_back(renaming[s]); }
	}
	std::ranges::sort(initial);
	initial.erase(std::unique(initial.begin(), initial.end()), initial.end());
	result.initial = std::move(initial);
	return result;
}

FlatNft compose(const std::vector<FlatNft>& sequence, const ComposeOptions options) {
	FlatNft result{sequence.at(0)};
	for (size_t k{1}; k < sequence.size(); ++k) { result = compose(result, sequence[k], options); }
	return result;
}

FlatNft identity(const nfa::Nfa& nfa) {
	FlatNft flat;
	const size_t n{nfa.num_of_states()};
	flat.offsets.reserve(n + 1);
	flat.final.assign(n, 0);
	for (State s{0}; s < n; ++s) {
		for (const SymbolPost& post : nfa.delta[s]) {
			for (const State t : post.targets) {
				flat.input.push_back(post.symbol);
				flat.output.push_back(post.symbol);
				flat.target.push_back(t);
			}
		}
		flat.offsets.push_back(static_cast<std::uint32_t>(flat.target.size()));
		if (nfa.final.contains(s)) { flat.final[s] = 1; }
	}
	for (const State s : nfa.initial) { flat.initial.push_back(s); }
	std::ranges::sort(flat.initial);
	flat.order = ArcOrder::Both; // Symbol posts are sorted by symbol, and input == output.
	return flat;
}

nfa::Nfa project_output(const FlatNft& nft) {
	const size_t n{nft.num_of_states()};
	DeltaBuilder builder(n);
	std::vector<std::pair<Symbol, State>> moves;
	for (size_t s{0}; s < n; ++s) {
		moves.clear();
		for (size_t a{nft.offsets[s]}; a < nft.offsets[s + 1]; ++a) { moves.emplace_back(nft.output[a], nft.target[a]); }
		std::ranges::sort(moves);
		moves.erase(std::unique(moves.begin(), moves.end()), moves.end());
		builder.begin_state(static_cast<State>(s));
		size_t i{0};
		while (i < moves.size()) {
			const Symbol symbol{moves[i].first};
			builder.begin_key(symbol);
			while (i < moves.size() && moves[i].first == symbol) {
				builder.push_sorted_target(moves[i].second);
				++i;
			}
			builder.finish_key();
		}
		builder.finish_state();
	}
	utils::SparseSet<State> initial_states;
	for (const State s : nft.initial) { initial_states.insert(s); }
	utils::SparseSet<State> final_states;
	for (size_t s{0}; s < n; ++s) {
		if (nft.final[s]) { final_states.insert(static_cast<State>(s)); }
	}
	return nfa::Nfa{builder.finish(), std::move(initial_states), std::move(final_states)};
}

nfa::Nfa apply(const nfa::Nfa& language, const FlatNft& nft) { return project_output(compose(identity(language), nft)); }

std::optional<Nft> compose(const Nft& lhs, const Nft& rhs) {
	std::optional<FlatNft> lhs_flat{FlatNft::from_nft(lhs)};
	if (!lhs_flat) { return std::nullopt; }
	std::optional<FlatNft> rhs_flat{FlatNft::from_nft(rhs)};
	if (!rhs_flat) { return std::nullopt; }
	return compose(*lhs_flat, *rhs_flat).to_nft();
}

} // namespace mata::nft::flat
