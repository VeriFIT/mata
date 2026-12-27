/** @file
 * @brief Relation-preserving normalization of symbol placement in NFTs.
 */

#include <algorithm>
#include <deque>
#include <map>
#include <span>
#include <stdexcept>
#include <tuple>
#include <unordered_map>
#include <utility>
#include <vector>

#include "mata/core/graph-index.hh"
#include "mata/nft/nft.hh"
#include "nft-internal.hh"

using namespace mata;
using namespace mata::nft;

namespace {

/// A token and the rest of its chain. The nodes of a tape are owned by one container, not by each other: releasing
/// a chain link by link would recurse as deep as the chain is long.
struct TokenNode {
	Symbol symbol;
	const TokenNode* tail;
	const TokenNode* skip;
	size_t skip_distance;
};

/// A token and the tail it is appended to; two equal chains are the same sequence.
struct TokenKey {
	Symbol symbol;
	const TokenNode* tail;
	bool operator==(const TokenKey&) const = default;
};

struct TokenKeyHash {
	size_t operator()(const TokenKey& key) const {
		return utils::hash_combine(std::hash<Symbol>{}(key.symbol), key.tail);
	}
};

/// Owns the nodes of a tape and keeps their addresses when it grows. Equal chains are stored once: comparing two
/// prefixes stops at their first shared node, which separate equal copies would never reach.
struct TokenNodes {
	std::deque<TokenNode> nodes{};
	std::unordered_map<TokenKey, size_t, TokenKeyHash> interned{};
};

// Lowbit skip links keep indexing into a shared witness suffix logarithmic.
const TokenNode* node_at(const TokenNode* node, size_t index) {
	while (index > 0) {
		if (node->skip && node->skip_distance <= index) {
			index -= node->skip_distance;
			node = node->skip;
		} else {
			--index;
			node = node->tail;
		}
	}
	return node;
}

/// A prefix of the shared token chain. Shortening it only changes the length.
struct Prefix {
	const TokenNode* tokens{nullptr};
	size_t length{0};
};

struct Graph {
	std::vector<Transition> arcs{};
	std::vector<size_t> offsets{};
	std::vector<size_t> incoming{};

	std::span<const size_t> arcs_to(const State target) const {
		return std::span<const size_t>{incoming}.subspan(offsets[target], offsets[target + 1] - offsets[target]);
	}
};

Graph make_graph(const Nft& nft) {
	Graph graph{};
	graph.arcs.reserve(nft.delta.num_of_transitions());
	graph.offsets.resize(nft.num_of_states() + 1, 0);
	for (const Transition& arc : nft.delta.transitions()) {
		graph.arcs.push_back(arc);
		++graph.offsets[arc.target + 1];
	}
	graph.incoming.resize(mata::internal::prepare_cursors(graph.offsets));
	for (size_t i{0}; i < graph.arcs.size(); ++i) {
		const State target{graph.arcs[i].target};
		graph.incoming[graph.offsets[target + 1]++] = i;
	}
	return graph;
}

Prefix append_token(TokenNodes& nodes, const Symbol symbol, const Prefix& suffix) {
	const size_t length{suffix.length + 1};
	const auto [it, inserted]{nodes.interned.try_emplace(TokenKey{symbol, suffix.tokens}, nodes.nodes.size())};
	if (!inserted) { return Prefix{.tokens = &nodes.nodes[it->second], .length = length}; }
	const size_t skip_distance{length & (~length + 1)};
	nodes.nodes.push_back(
		TokenNode{
			.symbol = symbol,
			.tail = suffix.tokens,
			.skip = skip_distance == length ? nullptr : node_at(suffix.tokens, skip_distance - 1),
			.skip_distance = skip_distance
		}
	);
	return Prefix{.tokens = &nodes.nodes.back(), .length = length};
}

Symbol symbol_at(const Prefix& prefix, const size_t index) {
	MATA_ASSERT(index < prefix.length);
	return node_at(prefix.tokens, index)->symbol;
}

size_t candidate_length(const bool token_on_arc, const Prefix& suffix) {
	return static_cast<size_t>(token_on_arc) + suffix.length;
}

/// Length of the common prefix of @p current and the token on the arc followed by @p suffix.
size_t lcp_with_arc(const Prefix& current, const bool token_on_arc, const Symbol symbol, const Prefix& suffix) {
	const size_t bound{std::min(current.length, candidate_length(token_on_arc, suffix))};
	const TokenNode* current_node{current.tokens};
	const TokenNode* suffix_node{suffix.tokens};
	size_t matched{0};
	while (matched < bound) {
		const bool reads_arc{token_on_arc && matched == 0};
		// Past the arc, both cursors are at the same position: on one node, they share the rest of the chain.
		if (!reads_arc && current_node == suffix_node) { return bound; }
		if (current_node->symbol != (reads_arc ? symbol : suffix_node->symbol)) { break; }
		current_node = current_node->tail;
		if (!reads_arc) { suffix_node = suffix_node->tail; }
		++matched;
	}
	return matched;
}

/// One finite accepting path per state, independent of the tape being normalized.
struct WitnessPaths {
	std::vector<State> targets{};
	std::vector<Symbol> symbols{};
	std::vector<State> order{};
};

WitnessPaths witness_paths(const Nft& nft, const Graph& graph) {
	const size_t num_of_states{nft.num_of_states()};
	WitnessPaths paths{};
	paths.targets.resize(num_of_states, Limits::max_state);
	paths.symbols.resize(num_of_states, EPSILON);
	std::deque<State> worklist{};
	for (const State state : nft.final) {
		paths.targets[state] = state;
		paths.order.push_back(state);
		worklist.push_back(state);
	}
	while (!worklist.empty()) {
		const State target{worklist.front()};
		worklist.pop_front();
		for (const size_t arc_index : graph.arcs_to(target)) {
			const Transition& arc{graph.arcs[arc_index]};
			const State source{arc.source};
			if (paths.targets[source] != Limits::max_state) { continue; }
			paths.targets[source] = target;
			paths.symbols[source] = arc.symbol;
			paths.order.push_back(source);
			worklist.push_back(source);
		}
	}
	return paths;
}

/// One finite accepting path per state, used as the initial upper bound on every common prefix. The prefixes point to
/// @p nodes.
std::vector<Prefix> initial_prefixes(const Nft& nft, const WitnessPaths& paths, const Level tape, TokenNodes& nodes) {
	std::vector<Prefix> prefixes(nft.num_of_states());
	for (const State state : paths.order) {
		if (nft.final[state]) { continue; }
		MATA_ASSERT(paths.targets[state] != Limits::max_state);
		const Prefix& suffix{prefixes[paths.targets[state]]};
		prefixes[state] = nft.levels[state] == tape && paths.symbols[state] != EPSILON
							  ? append_token(nodes, paths.symbols[state], suffix)
							  : suffix;
	}
	return prefixes;
}

std::vector<Prefix> common_prefixes(
	const Nft& nft, const Graph& graph, const WitnessPaths& paths, const Level tape, TokenNodes& nodes
) {
	std::vector<Prefix> prefixes{initial_prefixes(nft, paths, tape, nodes)};
	std::deque<State> worklist{};
	BoolVector queued(nft.num_of_states(), false);
	// A zero length cannot shrink; only states that can still lose tokens need refinement.
	for (State state{0}; state < nft.num_of_states(); ++state) {
		if (!nft.final[state] && prefixes[state].length != 0) {
			worklist.push_back(state);
			queued[state] = true;
		}
	}
	while (!worklist.empty()) {
		const State source{worklist.front()};
		worklist.pop_front();
		queued[source] = false;
		Prefix& current{prefixes[source]};
		size_t refined{current.length};
		for (const SymbolPost& post : nft.delta[source]) {
			const bool has_token{nft.levels[source] == tape && post.symbol != EPSILON};
			for (const State target : post.targets) {
				refined = std::min(refined, lcp_with_arc(current, has_token, post.symbol, prefixes[target]));
				if (refined == 0) { break; }
			}
			if (refined == 0) { break; }
		}
		if (refined == current.length) { continue; }
		current.length = refined;
		for (const size_t arc_index : graph.arcs_to(source)) {
			const State predecessor{graph.arcs[arc_index].source};
			if (!nft.final[predecessor] && prefixes[predecessor].length != 0 && !queued[predecessor]) {
				queued[predecessor] = true;
				worklist.push_back(predecessor);
			}
		}
	}
	return prefixes;
}

/// Maximize every shift subject to 0 <= |arc| + shift[target] - shift[source] <= slot_capacity.
std::vector<size_t>
	maximal_shifts(const Nft& nft, const Graph& graph, const Level tape, const std::vector<Prefix>& prefixes) {
	std::vector<size_t> shifts(nft.num_of_states());
	std::deque<State> worklist{};
	BoolVector queued(nft.num_of_states(), false);
	for (State state{0}; state < nft.num_of_states(); ++state) {
		shifts[state] = nft.initial[state] || nft.final[state] ? 0 : prefixes[state].length;
		if (shifts[state] != 0) {
			worklist.push_back(state);
			queued[state] = true;
		}
	}
	const auto relax = [&](const State state, std::vector<size_t>& values) {
		if (nft.initial[state] || nft.final[state]) { return false; }
		size_t bound{prefixes[state].length};
		for (const SymbolPost& post : nft.delta[state]) {
			const size_t token{nft.levels[state] == tape && post.symbol != EPSILON ? size_t{1} : size_t{0}};
			for (const State target : post.targets) {
				bound = std::min(bound, values[target] + token);
				if (bound == 0) { break; }
			}
			if (bound == 0) { break; }
		}
		for (const size_t arc_index : graph.arcs_to(state)) {
			const Transition& arc{graph.arcs[arc_index]};
			const size_t token{nft.levels[arc.source] == tape && arc.symbol != EPSILON ? size_t{1} : size_t{0}};
			const size_t slack{nft.levels[arc.source] == tape ? 1 - token : 0};
			bound = std::min(bound, values[arc.source] + slack);
			if (bound == 0) { break; }
		}
		if (bound >= values[state]) { return false; }
		values[state] = bound;
		return true;
	};
	while (!worklist.empty()) {
		const State state{worklist.front()};
		worklist.pop_front();
		queued[state] = false;
		if (!relax(state, shifts)) { continue; }
		for (const size_t arc_index : graph.arcs_to(state)) {
			const State predecessor{graph.arcs[arc_index].source};
			if (shifts[predecessor] != 0 && !queued[predecessor]) {
				queued[predecessor] = true;
				worklist.push_back(predecessor);
			}
		}
		for (const SymbolPost& post : nft.delta[state]) {
			for (const State target : post.targets) {
				if (shifts[target] != 0 && !queued[target]) {
					queued[target] = true;
					worklist.push_back(target);
				}
			}
		}
	}
	return shifts;
}

Symbol rewritten_symbol(
	const Symbol original, const Prefix& target_prefix, const size_t source_shift, const size_t target_shift
) {
	const size_t token{original == EPSILON ? size_t{0} : size_t{1}};
	MATA_ASSERT(token + target_shift >= source_shift);
	const size_t residual{token + target_shift - source_shift};
	MATA_ASSERT(residual <= 1);
	if (residual == 0) { return EPSILON; }
	if (token == 1 && source_shift == 0) { return original; }
	MATA_ASSERT(source_shift >= token);
	return symbol_at(target_prefix, source_shift - token);
}

void rebuild_post(Nft& nft, const State source, std::vector<Transition>& moves) {
	std::ranges::sort(moves, [](const Transition& lhs, const Transition& rhs) {
		return std::tie(lhs.symbol, lhs.target) < std::tie(rhs.symbol, rhs.target);
	});
	moves.erase(
		std::ranges::unique(
			moves, [](const Transition& lhs,
					  const Transition& rhs) { return lhs.symbol == rhs.symbol && lhs.target == rhs.target; }
		).begin(),
		moves.end()
	);
	StatePost post{};
	for (const Transition& move : moves) {
		if (post.empty() || post.back().symbol != move.symbol) {
			post.push_back(SymbolPost{move.symbol, move.target});
		} else {
			post.back().push_back(move.target);
		}
	}
	nft.delta.mutable_state_post(source) = std::move(post);
}

void push_tape(Nft& result, const Nft& original, const Graph& graph, const WitnessPaths& paths, const Level tape) {
	TokenNodes nodes{};
	const std::vector<Prefix> prefixes{common_prefixes(original, graph, paths, tape, nodes)};
	if (std::ranges::all_of(prefixes, [](const Prefix& prefix) { return prefix.length == 0; })) {
		// Every shift is zero, so every symbol already has its rewritten value.
		return;
	}
	const std::vector<size_t> shifts{maximal_shifts(original, graph, tape, prefixes)};
	if (std::ranges::all_of(shifts, [](const size_t shift) { return shift == 0; })) { return; }
	std::vector<Transition> moves{};
	for (State source{0}; source < result.delta.num_of_states(); ++source) {
		if (result.levels[source] != tape) { continue; }
		const StatePost& source_post{result.delta[source]};
		if (source_post.empty()) { continue; }
		// StatePost is sorted by symbol and each target set is sorted and duplicate-free. The first arc whose symbol
		// changes is therefore also where the canonical output can diverge; arcs before it remain a prefix.
		const auto first_changed{std::ranges::find_if(source_post, [&](const SymbolPost& post) {
			return std::ranges::any_of(post.targets, [&](const State target) {
				return rewritten_symbol(post.symbol, prefixes[target], shifts[source], shifts[target]) != post.symbol;
			});
		})};
		if (first_changed == source_post.end()) { continue; }
		moves.clear();
		for (const SymbolPost& post : source_post) {
			for (const State target : post.targets) {
				moves.emplace_back(
					source, rewritten_symbol(post.symbol, prefixes[target], shifts[source], shifts[target]), target
				);
			}
		}
		rebuild_post(result, source, moves);
	}
}

using ArcKey = std::tuple<State, Symbol, State>;

/// Sort marker blocks in acyclic corridors. A branch or a cycle is a fence: sorting there would require a pending-count
/// construction, and repeatedly swapping markers around a cycle need not terminate.
void sort_marker_corridors(Nft& result, const utils::OrdVector<Symbol>& markers) {
	if (markers.empty()) { return; }
	std::vector<size_t> in_degree(result.num_of_states(), 0);
	std::vector<size_t> out_degree(result.num_of_states(), 0);
	std::vector<Transition> arcs{};
	arcs.reserve(result.delta.num_of_transitions());
	for (const Transition& arc : result.delta.transitions()) {
		arcs.push_back(arc);
		++in_degree[arc.target];
		++out_degree[arc.source];
	}
	const auto corridor_state = [&](const State state) {
		return !result.initial[state] && !result.final[state] && in_degree[state] == 1 && out_degree[state] == 1;
	};
	const auto only_arc_from = [&](const State state) {
		for (const SymbolPost& post : result.delta[state]) {
			for (const State target : post.targets) { return Transition{state, post.symbol, target}; }
		}
		MATA_ASSERT(false);
		return Transition{};
	};

	std::map<ArcKey, size_t> arc_indices{};
	for (size_t i{0}; i < arcs.size(); ++i) {
		arc_indices.emplace(ArcKey{arcs[i].source, arcs[i].symbol, arcs[i].target}, i);
	}
	BoolVector visited(arcs.size(), false);
	std::map<ArcKey, Symbol> replacements{};
	for (size_t first{0}; first < arcs.size(); ++first) {
		if (visited[first] || corridor_state(arcs[first].source)) { continue; }
		std::vector<size_t> corridor{};
		size_t index{first};
		while (!visited[index]) {
			visited[index] = true;
			corridor.push_back(index);
			const Transition& arc{arcs[index]};
			if (!corridor_state(arc.target)) {
				// A cycle through a fence has no first marker, so it stays as it is.
				if (arc.target == arcs[first].source) { corridor.clear(); }
				break;
			}
			const Transition next{only_arc_from(arc.target)};
			index = arc_indices.at({next.source, next.symbol, next.target});
		}

		for (Level tape{0}; tape < result.levels.num_of_levels; ++tape) {
			std::vector<size_t> marker_positions{};
			std::vector<Symbol> block{};
			const auto flush = [&]() {
				std::vector<Symbol> sorted{block};
				std::ranges::sort(sorted, [&](const Symbol lhs, const Symbol rhs) {
					return markers.find(lhs) < markers.find(rhs);
				});
				for (size_t i{0}; i < marker_positions.size(); ++i) {
					const Transition& original{arcs[corridor[marker_positions[i]]]};
					replacements[{original.source, original.symbol, original.target}] = sorted[i];
				}
				marker_positions.clear();
				block.clear();
			};
			for (size_t position{0}; position < corridor.size(); ++position) {
				const Transition& current{arcs[corridor[position]]};
				if (result.levels[current.source] != tape) { continue; }
				if (markers.contains(current.symbol)) {
					marker_positions.push_back(position);
					block.push_back(current.symbol);
				} else if (current.symbol != EPSILON) {
					flush();
				}
			}
			flush();
		}
	}
	if (replacements.empty()) { return; }
	std::vector<Transition> moves{};
	for (State source{0}; source < result.delta.num_of_states(); ++source) {
		moves.clear();
		for (const SymbolPost& post : result.delta[source]) {
			for (const State target : post.targets) {
				Symbol symbol{post.symbol};
				if (const auto it{replacements.find({source, symbol, target})}; it != replacements.end()) {
					symbol = it->second;
				}
				moves.emplace_back(source, symbol, target);
			}
		}
		rebuild_post(result, source, moves);
	}
}

} // namespace

Nft mata::nft::normalize_prefixes(
	const Nft& aut, const JumpMode jump_mode, const utils::OrdVector<Symbol>& epsilon_markers
) {
	if (epsilon_markers.contains(EPSILON) || epsilon_markers.contains(DONT_CARE)) {
		throw std::invalid_argument("normalize_prefixes: EPSILON and DONT_CARE cannot be retained epsilon markers");
	}
	Nft original{aut};
	internal::validate_nft_levels(original, "normalize_prefixes");
	original.unwind_jumps_inplace({DONT_CARE}, jump_mode);
	original.trim();
	Nft result{original};
	const Graph graph{make_graph(original)};
	const WitnessPaths paths{witness_paths(original, graph)};
	for (Level tape{0}; tape < original.levels.num_of_levels; ++tape) {
		push_tape(result, original, graph, paths, tape);
	}
	sort_marker_corridors(result, epsilon_markers);
	result.remove_epsilon();
	result.trim();
	return result;
}
