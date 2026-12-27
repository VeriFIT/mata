/** @file
 * @brief Forward direct simulation of only the pairs of states that a quotient reads.
 */

#include "simulation-pairs.hh"

#include <algorithm>
#include <array>
#include <bit>
#include <functional>
#include <limits>
#include <ranges>
#include <unordered_map>
#include <utility>

#include "mata/utils/detail/bitmap.hh"

using mata::Level;
using mata::SmallStateSet;
using mata::State;
using mata::Symbol;
using mata::simulation::PairRelation;

namespace {

constexpr size_t NUM_OF_WORDS{8};
constexpr uint32_t NONE{std::numeric_limits<uint32_t>::max()};
/// The work is counted in tested pairs of states, targets and symbols, per state and transition. The pairs are faster
///  than the simulation engine up to about this work on the measured automata, most of which need fewer than 100 tests.
constexpr size_t MAX_WORK_PER_ELEMENT{200};
/// The limit of the pairs of states with equal fingerprints, per state and transition, above which the distances are
///  added to the fingerprints.
constexpr size_t MAX_GROUP_PAIRS_PER_ELEMENT{3};
/// The same limit with the distances. Above it, many states are similar and the engine is faster.
constexpr size_t MAX_DISTANCE_GROUP_PAIRS_PER_ELEMENT{2};
/// Bounds the memory: a new pair is charged as this many tests.
constexpr std::ptrdiff_t WORK_PER_NEW_PAIR{4};
/// Bound dense root construction before its memory and time reach the later expansion work limit.
constexpr size_t MAX_ROOT_CANDIDATES_PER_ELEMENT{2};
/// Smaller sets of targets are scanned, larger ones are indexed.
constexpr size_t MIN_INDEXED_TARGETS{64};
constexpr size_t MAX_INTERSECTED_ROWS{8};

using Fingerprint = std::array<uint64_t, NUM_OF_WORDS>;

/// The first distance leads to a final state, the others to a state that reads a rare symbol.
constexpr size_t NUM_OF_DISTANCES{5};
using Distances = std::array<uint64_t, NUM_OF_DISTANCES>;

/// A bijection which spreads the bits (the finalizer of SplitMix64).
uint64_t mix(uint64_t x) {
	x += 0x9e'37'79'b9'7f'4a'7c'15;
	x = (x ^ (x >> 30)) * 0xbf'58'47'6d'1c'e4'e5'b9;
	x = (x ^ (x >> 27)) * 0x94'd0'49'bb'13'31'11'eb;
	return x ^ (x >> 31);
}

/// Maps the fingerprint of the target of a transition to the bits that its source gets: every word is rotated, masked
///  and gets one more bit. A larger fingerprint gives a larger image.
struct SymbolMap {
	Fingerprint mask{};
	Fingerprint bit{};
	std::array<uint8_t, NUM_OF_WORDS> rotation{};

	explicit SymbolMap(const Symbol symbol) {
		for (size_t word{0}; word < NUM_OF_WORDS; ++word) {
			uint64_t random{mix((uint64_t{symbol} * NUM_OF_WORDS) + word)};
			bit[word] = uint64_t{1} << (random % 64);
			rotation[word] = static_cast<uint8_t>((random >> 6) % 64);
			// Later words have denser masks, so that they keep the bits of more distant states.
			for (size_t i{0}; i <= word / 2; ++i) {
				random = mix(random);
				mask[word] |= random;
			}
		}
	}
};

/// The transitions into every state.
struct IncomingTransitions {
	struct Transition {
		State source;
		uint32_t symbol; ///< Index of the symbol in @c symbols.
	};

	std::vector<Symbol> symbols{}; ///< Sorted.
	std::vector<size_t> num_of_posts{}; ///< Of every symbol.
	std::vector<Transition> transitions{};
	std::vector<size_t> begin; ///< The transitions into the state q are at begin[q] .. begin[q + 1].

	explicit IncomingTransitions(const mata::Automaton& aut) : begin(aut.num_of_states() + 1, 0) {
		const size_t num_of_states{aut.num_of_states()};
		for (State state{0}; state < num_of_states; ++state) {
			for (const auto& symbol_post : aut.delta[state]) {
				symbols.push_back(symbol_post.symbol);
				for (const State target : symbol_post.targets) { ++begin[target]; }
			}
		}
		std::ranges::sort(symbols);
		symbols.erase(std::ranges::unique(symbols).begin(), symbols.end());
		num_of_posts.assign(symbols.size(), 0);
		size_t num_of_transitions{0};
		for (size_t& position : begin) {
			num_of_transitions += position;
			position = num_of_transitions;
		}
		transitions.resize(num_of_transitions);
		for (State state{0}; state < num_of_states; ++state) {
			auto symbol{symbols.begin()};
			for (const auto& symbol_post : aut.delta[state]) {
				symbol = std::lower_bound(symbol, symbols.end(), symbol_post.symbol);
				const auto index{static_cast<uint32_t>(symbol - symbols.begin())};
				++num_of_posts[index];
				for (const State target : symbol_post.targets) { transitions[--begin[target]] = {state, index}; }
			}
		}
	}

	std::span<const Transition> into(const State state) const {
		return std::span{transitions}.subspan(begin[state], begin[state + 1] - begin[state]);
	}
};

/// The length of the shortest accepted word of every state, the maximum if there is none.
std::vector<State> compute_shortest_lengths(const mata::Automaton& aut, const IncomingTransitions& incoming) {
	constexpr State no_length{std::numeric_limits<State>::max()};
	std::vector<State> lengths(aut.num_of_states(), no_length);
	std::vector<State> queue;
	queue.reserve(lengths.size());
	for (const State state : aut.final) {
		lengths[state] = 0;
		queue.push_back(state);
	}
	for (size_t next{0}; next < queue.size(); ++next) {
		const State target{queue[next]};
		for (const auto& [source, _] : incoming.into(target)) {
			if (lengths[source] != no_length) { continue; }
			lengths[source] = lengths[target] + 1;
			queue.push_back(source);
		}
	}
	return lengths;
}

/// The least fingerprints closed under the maps of all transitions.
std::vector<Fingerprint> compute_fingerprints(
	const mata::Automaton& aut, const IncomingTransitions& incoming, const std::vector<State>& shortest_lengths
) {
	const size_t num_of_states{aut.num_of_states()};
	std::vector<SymbolMap> maps;
	maps.reserve(incoming.symbols.size());
	for (const Symbol symbol : incoming.symbols) { maps.emplace_back(symbol); }

	std::vector<Fingerprint> fingerprints(num_of_states, Fingerprint{});
	for (const State state : aut.final) {
		for (size_t word{0}; word < NUM_OF_WORDS; ++word) { fingerprints[state][word] = uint64_t{1} << (7 * word); }
	}
	std::vector<State> changed(num_of_states);
	for (State state{0}; state < num_of_states; ++state) { changed[state] = state; }
	// Targets mostly before sources, so that few states change again. States without an accepted word come first: only
	//  such states are their successors.
	std::ranges::stable_sort(changed, {}, [&](const State state) {
		return static_cast<State>(shortest_lengths[state] + 1);
	});
	std::vector<char> is_changed(num_of_states, 1);
	std::vector<State> changed_next;
	while (!changed.empty()) {
		changed_next.clear();
		for (const State target : changed) {
			is_changed[target] = 0;
			const Fingerprint fingerprint{fingerprints[target]};
			for (const auto& [source, symbol] : incoming.into(target)) {
				const SymbolMap& map{maps[symbol]};
				uint64_t added{0};
				for (size_t word{0}; word < NUM_OF_WORDS; ++word) {
					const uint64_t image{
						(std::rotl(fingerprint[word], map.rotation[word]) & map.mask[word]) | map.bit[word]
					};
					added |= image & ~fingerprints[source][word];
					fingerprints[source][word] |= image;
				}
				if (added != 0 && is_changed[source] == 0) {
					is_changed[source] = 1;
					changed_next.push_back(source);
				}
			}
		}
		std::swap(changed, changed_next);
	}
	return fingerprints;
}

/// For every state and several random weights of symbols, the least weight of a word that leads to a goal: to a final
///  state, or to a state that reads one of the rarest symbols. A state that simulates another one reads all its words
///  to a goal, so its weights are not greater. Unlike the bits, the weights also differ in large cycles.
std::vector<Distances> compute_distances(const mata::Automaton& aut, const IncomingTransitions& incoming) {
	const size_t num_of_states{aut.num_of_states()};
	std::vector<uint32_t> rarest(incoming.symbols.size());
	for (uint32_t symbol{0}; symbol < rarest.size(); ++symbol) { rarest[symbol] = symbol; }
	const size_t num_of_rarest{std::min(rarest.size(), NUM_OF_DISTANCES - 1)};
	std::ranges::partial_sort(
		rarest, rarest.begin() + static_cast<std::ptrdiff_t>(num_of_rarest), {},
		[&](const uint32_t symbol) { return std::pair{incoming.num_of_posts[symbol], symbol}; }
	);

	std::vector<Distances> distances(num_of_states);
	for (Distances& of_state : distances) { of_state.fill(std::numeric_limits<uint64_t>::max()); }
	std::vector<uint64_t> weights(incoming.symbols.size());
	using Item = std::pair<uint64_t, State>; // The distance and the state.
	std::vector<Item> queue;
	for (size_t i{0}; i < 1 + num_of_rarest; ++i) {
		for (size_t symbol{0}; symbol < weights.size(); ++symbol) {
			// Weights of the same order do not hide long words behind cheap symbols. The sums fit into 64 bits.
			const uint64_t random{mix((uint64_t{incoming.symbols[symbol]} * NUM_OF_DISTANCES) + i)};
			weights[symbol] = (uint64_t{1} << 20) + (random >> 44);
		}
		queue.clear();
		const auto add_goal{[&](const State state) {
			distances[state][i] = 0;
			queue.emplace_back(0, state);
		}};
		if (i == 0) {
			for (const State state : aut.final) { add_goal(state); }
		} else {
			const Symbol goal{incoming.symbols[rarest[i - 1]]};
			for (State state{0}; state < num_of_states; ++state) {
				const auto& state_post{aut.delta[state]};
				const auto symbol_post{state_post.find(goal)};
				if (symbol_post != state_post.end() && !symbol_post->targets.empty()) { add_goal(state); }
			}
		}
		// Dijkstra's algorithm. The queue is a heap from the start, as all its distances are zero.
		while (!queue.empty()) {
			std::ranges::pop_heap(queue, std::ranges::greater{}, &Item::first);
			const auto [distance, target]{queue.back()};
			queue.pop_back();
			if (distance != distances[target][i]) { continue; }
			for (const auto& [source, symbol] : incoming.into(target)) {
				const uint64_t through{distance + weights[symbol]};
				if (through < distances[source][i]) {
					distances[source][i] = through;
					queue.emplace_back(through, source);
					std::ranges::push_heap(queue, std::ranges::greater{}, &Item::first);
				}
			}
		}
	}
	return distances;
}

/// The greatest simulation on a set of pairs that grows by the pairs its members depend on.
class PairSimulation {
  public:
	PairSimulation(const mata::Automaton& aut, const std::span<const Level> levels)
		: aut_{aut},
		  levels_{levels},
		  num_of_elements_{aut.num_of_states() + aut.delta.num_of_transitions()},
		  // Every pair, requirement and dependent is charged, so the limit also keeps their indices within 32 bits.
		  work_left_{static_cast<std::ptrdiff_t>(std::min(MAX_WORK_PER_ELEMENT * num_of_elements_, size_t{1} << 31))},
		  incoming_{aut},
		  shortest_lengths_{compute_shortest_lengths(aut, incoming_)},
		  fingerprints_{compute_fingerprints(aut, incoming_, shortest_lengths_)} {}

	std::optional<PairRelation> compute() {
		size_t num_of_group_pairs{find_groups()};
		if (num_of_group_pairs > MAX_GROUP_PAIRS_PER_ELEMENT * num_of_elements_) {
			distances_ = compute_distances(aut_, incoming_);
			num_of_group_pairs = find_groups();
			if (num_of_group_pairs > MAX_DISTANCE_GROUP_PAIRS_PER_ELEMENT * num_of_elements_) { return std::nullopt; }
		}
		work_left_ -= static_cast<std::ptrdiff_t>(num_of_group_pairs);
		size_t num_of_root_candidates{0};
		const size_t max_root_candidates{MAX_ROOT_CANDIDATES_PER_ELEMENT * num_of_elements_};
		const auto root = [&](const State p, const State q) {
			++num_of_root_candidates;
			if (p != q && may_simulate(p, q)) { add_root(p, q); }
		};
		for (const auto group : groups_) {
			for (const State p : group) {
				for (const State q : group) { root(p, q); }
			}
		}
		for (State state{0}; state < aut_.num_of_states(); ++state) {
			for (const auto& symbol_post : aut_.delta[state]) {
				if (symbol_post.targets.size() == 1) { continue; }
				for (const State p : symbol_post.targets) {
					for_each_candidate(p, symbol_post.targets, [&](const State q) {
						++num_of_root_candidates;
						add_root(p, q);
					});
					if (num_of_root_candidates > max_root_candidates) { return std::nullopt; }
					if (work_left_ < 0) { return std::nullopt; }
				}
			}
		}
		// Depth first: most pairs are refuted by a few others, which makes the rest of the pairs they led to needless.
		while (!waiting_.empty()) {
			const uint32_t index{waiting_.back()};
			waiting_.pop_back();
			if (pairs_[index].is_refuted) { continue; }
			if (is_needed(index)) {
				expand(index);
			} else {
				pairs_[index].is_skipped = true;
			}
			if (work_left_ < 0) { return std::nullopt; }
		}
		return make_relation();
	}

  private:
	/// The state @c q simulates @c p iff every requirement of the pair has a choice that is not refuted.
	struct Pair {
		State p;
		State q;
		uint32_t first_dependent{NONE};
		bool is_refuted{false};
		bool is_root{false}; ///< The quotient reads the pair.
		bool is_skipped{false}; ///< Not decided, as every pair that depends on it is refuted.
	};
	/// A target of @c p, with the pairs of it and a target of @c q over the same symbol as the choices.
	struct Requirement {
		uint32_t pair;
		uint32_t num_of_choices;
	};
	/// An item of the list of requirements that a pair is a choice of.
	struct Dependent {
		uint32_t requirement;
		uint32_t next;
	};
	/// A large set of targets by the bits of their fingerprints.
	struct TargetIndex {
		std::vector<State> targets{};
		size_t num_of_words{0};
		std::vector<uint64_t> rows{}; ///< Row b: the targets with bit b in their fingerprints.
		std::vector<uint32_t> row_order{}; ///< The rows that rule out some target, the smallest first.
	};

	/// Whether the fingerprints admit that @p q simulates @p p.
	bool may_simulate(const State p, const State q) const {
		if (shortest_lengths_[q] > shortest_lengths_[p]) { return false; }
		const Fingerprint& simulated{fingerprints_[p]};
		const Fingerprint& simulating{fingerprints_[q]};
		for (size_t word{0}; word < NUM_OF_WORDS; ++word) {
			if ((simulated[word] & ~simulating[word]) != 0) { return false; }
		}
		if (!distances_.empty()) {
			for (size_t i{0}; i < NUM_OF_DISTANCES; ++i) {
				if (distances_[q][i] > distances_[p][i]) { return false; }
			}
		}
		return (levels_.empty() || levels_[p] == levels_[q]) && (!aut_.final[p] || aut_.final[q]);
	}

	/// Groups the states that may simulate each other: they have equal levels, finality and fingerprints.
	/// @return The number of pairs in the groups.
	size_t find_groups() {
		const size_t num_of_states{aut_.num_of_states()};
		std::vector<std::pair<uint64_t, State>> by_hash;
		by_hash.reserve(num_of_states);
		for (State state{0}; state < num_of_states; ++state) {
			uint64_t hash{(levels_.empty() ? 0 : uint64_t{levels_[state]} * 2) + (aut_.final[state] ? 1 : 0)};
			for (const uint64_t word : fingerprints_[state]) { hash = mix(hash ^ word); }
			if (!distances_.empty()) {
				for (const uint64_t distance : distances_[state]) { hash = mix(hash ^ distance); }
			}
			by_hash.emplace_back(hash, state);
		}
		std::ranges::sort(by_hash);
		by_hash_.clear();
		by_hash_.reserve(num_of_states);
		groups_.clear();
		size_t num_of_pairs{0};
		for (const auto& [_, state] : by_hash) { by_hash_.push_back(state); }
		for (size_t begin{0}, end{0}; begin < num_of_states; begin = end) {
			while (end < num_of_states && by_hash[end].first == by_hash[begin].first) { ++end; }
			if (end - begin > 1) {
				groups_.push_back(std::span<const State>{by_hash_}.subspan(begin, end - begin));
				num_of_pairs += (end - begin) * (end - begin);
			}
		}
		return num_of_pairs;
	}

	size_t slot_of(const State p, const State q) const {
		return static_cast<size_t>(mix((uint64_t{p} << 32) ^ q)) & (table_.size() - 1);
	}

	/// The slot of the table with the pair, or the empty one where it belongs.
	size_t find_slot(const State p, const State q) const {
		size_t slot{slot_of(p, q)};
		while (table_[slot] != NONE && (pairs_[table_[slot]].p != p || pairs_[table_[slot]].q != q)) {
			slot = (slot + 1) & (table_.size() - 1);
		}
		return slot;
	}

	/// The index of the pair in @c pairs_, where it is added if it is new.
	uint32_t add_pair(const State p, const State q) {
		if (pairs_.size() * 2 >= table_.size()) {
			table_.assign(std::max(size_t{1'024}, table_.size() * 2), NONE);
			for (uint32_t index{0}; index < pairs_.size(); ++index) {
				table_[find_slot(pairs_[index].p, pairs_[index].q)] = index;
			}
		}
		uint32_t& index{table_[find_slot(p, q)]};
		if (index == NONE) {
			index = static_cast<uint32_t>(pairs_.size());
			pairs_.push_back({p, q});
			waiting_.push_back(index);
			work_left_ -= WORK_PER_NEW_PAIR;
		}
		return index;
	}

	void add_root(const State p, const State q) { pairs_[add_pair(p, q)].is_root = true; }

	bool is_needed(const uint32_t index) {
		if (pairs_[index].is_root) { return true; }
		for (uint32_t i{pairs_[index].first_dependent}; i != NONE; i = dependents_[i].next) {
			--work_left_;
			if (!pairs_[requirements_[dependents_[i].requirement].pair].is_refuted) { return true; }
		}
		return false;
	}

	bool is_simulated(const State p, const State q) const {
		const uint32_t index{table_[find_slot(p, q)]};
		return index != NONE && !pairs_[index].is_refuted;
	}

	/// Refutes the pair, and every pair that loses the last choice of a requirement.
	void refute(const uint32_t index) {
		pairs_[index].is_refuted = true;
		refuted_.push_back(index);
		while (!refuted_.empty()) {
			uint32_t dependent{pairs_[refuted_.back()].first_dependent};
			refuted_.pop_back();
			for (; dependent != NONE; dependent = dependents_[dependent].next) {
				Requirement& requirement{requirements_[dependents_[dependent].requirement]};
				--requirement.num_of_choices;
				if (requirement.num_of_choices == 0 && !pairs_[requirement.pair].is_refuted) {
					pairs_[requirement.pair].is_refuted = true;
					refuted_.push_back(requirement.pair);
				}
			}
		}
	}

	/// Adds the requirements of the pair and their choices, or refutes the pair.
	void expand(const uint32_t index) {
		const State p{pairs_[index].p};
		const State q{pairs_[index].q};
		// Choices are added only after every requirement is known to have some.
		choices_.clear();
		choices_ends_.clear();
		auto simulating{aut_.delta[q].begin()};
		const auto simulating_end{aut_.delta[q].end()};
		for (const auto& simulated : aut_.delta[p]) {
			--work_left_;
			if (simulated.targets.empty()) { continue; }
			for (; simulating != simulating_end && simulating->symbol < simulated.symbol; ++simulating) {
				--work_left_;
			}
			if (simulating == simulating_end || simulating->symbol != simulated.symbol) { return refute(index); }
			for (const State target : simulated.targets) {
				if (--work_left_ < 0) { return; } // The caller gives up.
				if (simulating->targets.contains(target)) { continue; }
				const size_t num_of_choices{choices_.size()};
				for_each_candidate(target, simulating->targets, [&](const State candidate) {
					choices_.emplace_back(target, candidate);
				});
				if (choices_.size() == num_of_choices) { return refute(index); }
				choices_ends_.push_back(choices_.size());
			}
		}
		size_t choice{0};
		for (const size_t choices_end : choices_ends_) {
			const auto requirement{static_cast<uint32_t>(requirements_.size())};
			uint32_t num_of_choices{0};
			for (; choice < choices_end; ++choice) {
				const uint32_t chosen{add_pair(choices_[choice].first, choices_[choice].second)};
				if (pairs_[chosen].is_refuted) { continue; }
				if (pairs_[chosen].is_skipped) {
					pairs_[chosen].is_skipped = false;
					waiting_.push_back(chosen);
				}
				++num_of_choices;
				dependents_.push_back({requirement, pairs_[chosen].first_dependent});
				pairs_[chosen].first_dependent = static_cast<uint32_t>(dependents_.size() - 1);
			}
			requirements_.push_back({index, num_of_choices});
			if (num_of_choices == 0) { return refute(index); }
		}
	}

	const TargetIndex& index_of(const SmallStateSet& targets) {
		const auto [entry, is_new]{indices_.try_emplace(&targets)};
		TargetIndex& index{entry->second};
		if (!is_new) { return index; }
		index.targets.assign(targets.begin(), targets.end());
		index.num_of_words = mata::utils::detail::bitmap_words(targets.size());
		index.rows.assign(NUM_OF_WORDS * 64 * index.num_of_words, 0);
		std::array<size_t, NUM_OF_WORDS * 64> row_sizes{};
		for (size_t i{0}; i < index.targets.size(); ++i) {
			const Fingerprint& fingerprint{fingerprints_[index.targets[i]]};
			for (size_t word{0}; word < NUM_OF_WORDS; ++word) {
				for (uint64_t bits{fingerprint[word]}; bits != 0; bits &= bits - 1) {
					const size_t row{(word * 64) + static_cast<size_t>(std::countr_zero(bits))};
					index.rows[(row * index.num_of_words) + (i / 64)] |= uint64_t{1} << (i % 64);
					++row_sizes[row];
				}
			}
		}
		for (uint32_t row{0}; row < row_sizes.size(); ++row) {
			if (row_sizes[row] != 0 && row_sizes[row] != targets.size()) { index.row_order.push_back(row); }
		}
		std::ranges::stable_sort(index.row_order, {}, [&](const uint32_t row) { return row_sizes[row]; });
		return index;
	}

	/// Calls @p visit with the @p targets other than @p p that may simulate @p p.
	template <class Visit> void for_each_candidate(const State p, const SmallStateSet& targets, const Visit& visit) {
		if (targets.size() < MIN_INDEXED_TARGETS) {
			work_left_ -= static_cast<std::ptrdiff_t>(targets.size());
			for (const State q : targets) {
				if (p != q && may_simulate(p, q)) { visit(q); }
			}
			return;
		}
		// The targets that may simulate p are in all rows of the bits of p. A few rows leave few targets to test.
		const TargetIndex& index{index_of(targets)};
		candidates_.assign(index.num_of_words, ~uint64_t{0});
		if (targets.size() % 64 != 0) { candidates_.back() >>= 64 - (targets.size() % 64); }
		size_t num_of_rows{0};
		for (const uint32_t row : index.row_order) {
			if (((fingerprints_[p][row / 64] >> (row % 64)) & 1) == 0) { continue; }
			const uint64_t* const with_bit{index.rows.data() + (row * index.num_of_words)};
			for (size_t word{0}; word < index.num_of_words; ++word) { candidates_[word] &= with_bit[word]; }
			++num_of_rows;
			if (num_of_rows == MAX_INTERSECTED_ROWS) { break; }
		}
		work_left_ -= static_cast<std::ptrdiff_t>((num_of_rows + 1) * ((index.num_of_words / 8) + 1));
		for (size_t word{0}; word < index.num_of_words; ++word) {
			for (uint64_t bits{candidates_[word]}; bits != 0; bits &= bits - 1) {
				const State q{index.targets[(word * 64) + static_cast<size_t>(std::countr_zero(bits))]};
				--work_left_;
				if (p != q && may_simulate(p, q)) { visit(q); }
			}
		}
	}

	PairRelation make_relation() const {
		std::vector<size_t> representatives(aut_.num_of_states());
		for (size_t state{0}; state < representatives.size(); ++state) { representatives[state] = state; }
		std::vector<State> classes;
		if (!pairs_.empty()) {
			for (const auto group : groups_) {
				// The states of a group are sorted, so the first state of a class is its smallest one.
				classes.clear();
				for (const State state : group) {
					const auto found{std::ranges::find_if(classes, [&](const State other) {
						return is_simulated(state, other) && is_simulated(other, state);
					})};
					if (found != classes.end()) {
						representatives[state] = *found;
					} else {
						classes.push_back(state);
					}
				}
			}
		}
		std::vector<std::pair<State, State>> related;
		for (const Pair& pair : pairs_) {
			if (pair.is_refuted || pair.is_skipped) { continue; }
			const auto p{static_cast<State>(representatives[pair.p])};
			const auto q{static_cast<State>(representatives[pair.q])};
			if (p != q) { related.emplace_back(p, q); }
		}
		std::ranges::sort(related);
		related.erase(std::ranges::unique(related).begin(), related.end());
		return PairRelation{std::move(representatives), related};
	}

	const mata::Automaton& aut_;
	std::span<const Level> levels_;
	size_t num_of_elements_; ///< States and transitions.
	std::ptrdiff_t work_left_;
	IncomingTransitions incoming_;
	std::vector<State> shortest_lengths_;
	std::vector<Fingerprint> fingerprints_;
	std::vector<Distances> distances_{}; ///< Empty unless the fingerprints leave too many similar states.
	std::vector<State> by_hash_{}; ///< States sorted by the hashes of their fingerprints, then by their numbers.
	std::vector<std::span<const State>> groups_{}; ///< Groups of at least two states, in @c by_hash_.
	std::vector<Pair> pairs_{};
	std::vector<uint32_t> waiting_{}; ///< Stack of the pairs to expand.
	std::vector<uint32_t> table_{}; ///< Open-addressing hash table of the indices of the pairs.
	std::vector<Requirement> requirements_{};
	std::vector<Dependent> dependents_{};
	std::unordered_map<const SmallStateSet*, TargetIndex> indices_{};
	// Buffers of refute(), expand() and for_each_candidate().
	std::vector<uint32_t> refuted_{};
	std::vector<std::pair<State, State>> choices_{};
	std::vector<size_t> choices_ends_{};
	std::vector<uint64_t> candidates_{};
};

} // namespace

PairRelation::PairRelation(std::vector<size_t> representatives, const std::vector<std::pair<State, State>>& related)
	: representatives_{std::move(representatives)},
	  begin_(representatives_.size() + 1, 0) {
	simulating_.reserve(related.size());
	for (const auto& [simulated, simulating] : related) {
		++begin_[simulated + 1];
		simulating_.push_back(simulating);
	}
	for (size_t state{1}; state < begin_.size(); ++state) { begin_[state] += begin_[state - 1]; }
}

void PairRelation::keep_unsimulated(
	const SmallStateSet& targets, const std::vector<State>& class_of, std::vector<char>& is_target, SmallStateSet& kept
) const {
	for (const State target : targets) { is_target[representatives_[target]] = 1; }
	for (const State target : targets) {
		const size_t state{representatives_[target]};
		const auto simulating{std::span{simulating_}.subspan(begin_[state], begin_[state + 1] - begin_[state])};
		if (std::ranges::none_of(simulating, [&](const State other) { return is_target[other] != 0; })) {
			kept.insert(class_of[target]);
		}
	}
	for (const State target : targets) { is_target[representatives_[target]] = 0; }
}

std::optional<PairRelation>
	mata::simulation::pair_fw_direct_simulation(const Automaton& aut, const std::span<const Level> levels) {
	return PairSimulation{aut, levels}.compute();
}
