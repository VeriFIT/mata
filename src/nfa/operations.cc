/** @file
 * @brief Operations on NFAs.
 */

#include <algorithm>
#include <bit>
#include <cstdint>
#include <deque>
#include <iterator>
#include <limits>
#include <list>
#include <map>
#include <memory>
#include <numeric>
#include <optional>
#include <queue>
#include <type_traits>
#include <typeinfo>
#include <unordered_set>
#include <utility>

// MATA headers
#include <ranges>
#include <span>
#include <variant>

#include "../epsilon-components.hh"
#include "../intern-table.hh"
#include "../simulation-bit-row.hh"
#include "../simulation-quotient.hh"
#include "bisimulation-internal.hh"
#include "epsilon-internal.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/detail/bitmap.hh"
#include "mata/utils/sparse-set.hh"
#include "residual-bits.hh"
#include <mata/simlib/explicit_lts.hh>
#include <mata/utils/assert.hh>

using namespace mata::utils;
using namespace mata::nfa;
using mata::Symbol;

using StateBoolArray = std::vector<bool>; ///< Bool array for states in the automaton.

namespace {
/**
 * @brief Forward direct simulation: @c get(p, q) is true iff @c q simulates @c p.
 *
 * A final state may only be simulated by a final state. That used to be encoded by a self-loop over a
 *  symbol the automaton does not use, which needed a search for such a symbol and threw when the whole
 *  @c Symbol range was taken. The same constraint is the initial partition `{non-final, final}` with the
 *  block relation `final(B) -> final(B')`, which the engine accepts directly and does not have to refine
 *  the single block `{Q}` down to.
 *
 * @tparam Relation @c Simlib::Util::BinaryRelation, or @c Simlib::Util::PartitionRelation, which keeps the
 *  partition-relation pair of the engine instead of expanding it to a bit for every pair of states.
 */
template <class Relation> Relation compute_fw_direct_simulation(const Nfa& aut) {
	const size_t state_num{aut.num_of_states()};
	Simlib::ExplicitLTS lts_for_simulation(state_num);

	for (const Transition& transition : aut.delta.transitions()) {
		lts_for_simulation.add_transition(transition.source, transition.symbol, transition.target);
	}
	lts_for_simulation.init();

	std::vector<size_t> non_final_states{};
	std::vector<size_t> final_states{};
	for (State state{0}; state < state_num; ++state) {
		(aut.final[state] ? final_states : non_final_states).push_back(state);
	}

	// The engine rejects empty blocks, so a block only enters the partition when it has a state.
	std::vector<std::vector<size_t>> partition{};
	size_t non_final_block{0};
	size_t final_block{0};
	if (!non_final_states.empty()) {
		non_final_block = partition.size();
		partition.push_back(std::move(non_final_states));
	}
	if (!final_states.empty()) {
		final_block = partition.size();
		partition.push_back(std::move(final_states));
	}

	Simlib::Util::BinaryRelation relation{partition.size(), false};
	for (size_t block{0}; block < partition.size(); ++block) { relation.set(block, block, true); }
	if (partition.size() == 2) { relation.set(non_final_block, final_block, true); }

	if constexpr (std::is_same_v<Relation, Simlib::Util::PartitionRelation>) {
		return lts_for_simulation.compute_block_simulation(partition, relation, state_num);
	} else {
		return lts_for_simulation.compute_simulation(partition, relation, state_num);
	}
}

/// The symbols of @p alphabet: an @c OnTheFlyAlphabet lends its cached ones, the others are copied into @p storage.
const OrdVector<Symbol>& borrow_symbols(const mata::Alphabet& alphabet, OrdVector<Symbol>& storage) {
	if (typeid(alphabet) == typeid(mata::OnTheFlyAlphabet)) {
		return static_cast<const mata::OnTheFlyAlphabet&>(alphabet).get_alphabet_symbols_ref();
	}
	storage = alphabet.get_alphabet_symbols();
	return storage;
}

/// The least number of targets of a symbol post whose classes are deduplicated in a bitmap of @p num_of_classes bits:
///  posts of at least 32 targets and no fewer targets than bitmap words, while the bitmap takes at most 8 KiB.
size_t min_class_bitmap_targets(const size_t num_of_classes) {
	constexpr size_t max_bitmap_words{1'024};
	const size_t num_bitmap_words{(num_of_classes + 63) / 64};
	if (num_bitmap_words > max_bitmap_words) { return std::numeric_limits<size_t>::max(); }
	return std::max(size_t{32}, num_bitmap_words);
}

/// Deduplicate the classes of the targets of @p symbol_post in class order into @p targets, using @p class_bitmap of
///  @p num_of_classes bits, which is zero-filled (or empty) on entry and exit. Kept out of line, so that it does not
///  change the code of the ordinary sorting path around it.
[[gnu::noinline]] void map_targets_with_class_bitmap(
	const SymbolPost& symbol_post,
	const std::vector<State>& class_of,
	const size_t num_of_classes,
	std::vector<uint64_t>& class_bitmap,
	std::vector<State>& targets
) {
	const size_t num_bitmap_words{detail::bitmap_words(num_of_classes)};
	if (class_bitmap.empty()) { class_bitmap.assign(num_bitmap_words, 0); }
	const detail::BitSpan class_bits{class_bitmap};
	for (const State target : symbol_post.targets) { class_bits.set(class_of[target]); }
	class_bits.drain([&](const size_t target_class) { targets.push_back(static_cast<State>(target_class)); });
}

} // namespace

std::vector<State> mata::nfa::algorithms::identical_successor_classes(
	const Automaton& aut, const size_t num_of_states, const std::span<const Level> levels
) {
	const auto level_of = [&](const State q) -> size_t { return q < levels.size() ? levels[q] : 0; };
	std::vector<State> class_of(num_of_states);
	std::vector<State> next_class_of(num_of_states);
	// Numbers the classes of the states equal by `equal` in the order of their smallest states into next_class_of.
	const auto merge_round = [&](const auto& hash, const auto& equal) {
		std::unordered_set<State, std::decay_t<decltype(hash)>, std::decay_t<decltype(equal)>> first_of_class{
			num_of_states, hash, equal
		};
		size_t num_of_classes{0};
		for (State q{0}; q < num_of_states; ++q) {
			if (const auto [first, inserted]{first_of_class.insert(q)}; inserted) {
				next_class_of[q] = static_cast<State>(num_of_classes++);
			} else {
				next_class_of[q] = next_class_of[*first];
			}
		}
		return num_of_classes;
	};

	// A whole signature is hashed by one multiply per value and mixed once: the per-value finalizer of
	//  `hash_combine()` made the hashing most of the cost of this function.
	const auto hash_step = [](const size_t accum, const size_t value) {
		constexpr size_t multiplier{
			sizeof(size_t) == 8 ? static_cast<size_t>(0x9e'37'79'b9'7f'4a'7c'15ULL)
								: static_cast<size_t>(0x9e'37'79'b9UL)
		};
		return (accum ^ value) * multiplier;
	};

	// In the first round every state is its own class, so the state posts themselves are compared. Most automata
	//  merge nothing and are done after this round, without copying their transitions.
	const size_t num_of_classes{merge_round(
		[&](const State q) {
			size_t accum{hash_step(hash_step(HASH_SEED, aut.final[q]), level_of(q))};
			for (const SymbolPost& symbol_post : aut.delta[q]) {
				accum = hash_step(accum, symbol_post.symbol);
				for (const State target : symbol_post.targets) { accum = hash_step(accum, target); }
			}
			return hash_mix(accum);
		},
		[&](const State lhs, const State rhs) {
			return aut.final[lhs] == aut.final[rhs] && level_of(lhs) == level_of(rhs) &&
				   aut.delta[lhs] == aut.delta[rhs];
		}
	)};
	class_of.swap(next_class_of);
	if (num_of_classes == num_of_states) { return class_of; }

	// Later merges come from a worklist: rescanning every state until nothing merges takes a round per level of
	//  two copies of a chain. A class is absorbed into the larger one, so a state changes its class O(log n) times.
	std::vector<size_t> pred_begin(num_of_states + 1, 0);
	for (State q{0}; q < num_of_states; ++q) {
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			for (const State target : symbol_post.targets) { ++pred_begin[target + 1]; }
		}
	}
	std::partial_sum(pred_begin.begin(), pred_begin.end(), pred_begin.begin());
	std::vector<State> preds(pred_begin[num_of_states]);
	{
		std::vector<size_t> pred_end(pred_begin.begin(), pred_begin.end() - 1);
		for (State q{0}; q < num_of_states; ++q) {
			for (const SymbolPost& symbol_post : aut.delta[q]) {
				for (const State target : symbol_post.targets) { preds[pred_end[target]++] = q; }
			}
		}
	}

	// The states of each class are linked through next_member.
	constexpr State no_state{std::numeric_limits<State>::max()};
	std::vector<State> next_member(num_of_states, no_state);
	std::vector<State> first_member(num_of_classes, no_state);
	std::vector<State> last_member(num_of_classes);
	std::vector<size_t> class_size(num_of_classes, 0);
	for (State q{0}; q < num_of_states; ++q) {
		const State cls{class_of[q]};
		if (first_member[cls] == no_state) {
			first_member[cls] = q;
		} else {
			next_member[last_member[cls]] = q;
		}
		last_member[cls] = q;
		++class_size[cls];
	}

	// The signature of a class, shared by all its states: the finality, then for each symbol post the symbol, the
	//  number of target classes and the sorted target classes. A stored signature is stale only while its class is
	//  in the worklist; it then names an absorbed class, so it never equals a fresh one.
	std::vector<std::vector<State>> signature(num_of_classes);
	std::vector<State> targets;
	const size_t min_bitmap_targets{min_class_bitmap_targets(num_of_classes)};
	std::vector<uint64_t> class_bitmap;
	const auto compute_signature = [&](const State cls) {
		std::vector<State>& sig{signature[cls]};
		sig.clear();
		const State q{first_member[cls]};
		sig.push_back(aut.final[q] ? 1 : 0);
		sig.push_back(static_cast<State>(level_of(q)));
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			sig.push_back(symbol_post.symbol);
			// Most posts have a single target, whose class needs no deduplication.
			if (symbol_post.targets.size() == 1) {
				sig.push_back(1);
				sig.push_back(class_of[symbol_post.targets.front()]);
				continue;
			}
			targets.clear();
			// Dense class IDs are deduplicated in a bounded bitmap instead of sorted; sparse posts keep the old path.
			if (symbol_post.targets.size() >= min_bitmap_targets) {
				map_targets_with_class_bitmap(symbol_post, class_of, num_of_classes, class_bitmap, targets);
			} else {
				for (const State target : symbol_post.targets) { targets.push_back(class_of[target]); }
				std::ranges::sort(targets);
				targets.erase(std::ranges::unique(targets).begin(), targets.end());
			}
			sig.push_back(static_cast<State>(targets.size()));
			sig.insert(sig.end(), targets.begin(), targets.end());
		}
	};
	const auto signature_hash = [&](const State cls) {
		size_t accum{HASH_SEED};
		for (const State value : signature[cls]) { accum = hash_step(accum, value); }
		return hash_mix(accum);
	};
	const auto signature_equal = [&](const State lhs, const State rhs) { return signature[lhs] == signature[rhs]; };
	std::unordered_set<State, decltype(signature_hash), decltype(signature_equal)> class_of_signature{
		num_of_classes, signature_hash, signature_equal
	};

	std::vector<bool> is_hashed(num_of_classes, false);
	std::vector<bool> is_queued(num_of_classes, true);
	std::vector<State> worklist(num_of_classes);
	// 'std::ranges::iota' would read better, but it is unavailable in older libc++ releases, while CMake still
	// supports Clang 18.
	// NOLINTNEXTLINE(modernize-use-ranges)
	std::iota(worklist.begin(), worklist.end(), State{0});
	while (!worklist.empty()) {
		const State cls{worklist.back()};
		worklist.pop_back();
		is_queued[cls] = false;
		if (class_size[cls] == 0) { continue; } // Absorbed.
		if (is_hashed[cls]) { class_of_signature.erase(cls); }
		compute_signature(cls);
		const auto [same_signature, inserted]{class_of_signature.insert(cls)};
		if (inserted) {
			is_hashed[cls] = true;
			continue;
		}

		State kept{*same_signature};
		State absorbed{cls};
		if (class_size[absorbed] > class_size[kept]) {
			std::swap(kept, absorbed);
			class_of_signature.erase(same_signature);
			class_of_signature.insert(kept);
		}
		is_hashed[kept] = true;
		is_hashed[absorbed] = false;
		signature[absorbed] = {};
		for (State q{first_member[absorbed]}; q != no_state; q = next_member[q]) { class_of[q] = kept; }
		// Relabel first, so that a predecessor inside the absorbed class queues the kept one.
		for (State q{first_member[absorbed]}; q != no_state; q = next_member[q]) {
			for (size_t pred{pred_begin[q]}; pred < pred_begin[q + 1]; ++pred) {
				if (const State pred_class{class_of[preds[pred]]}; !is_queued[pred_class]) {
					is_queued[pred_class] = true;
					worklist.push_back(pred_class);
				}
			}
		}
		next_member[last_member[kept]] = first_member[absorbed];
		last_member[kept] = last_member[absorbed];
		class_size[kept] += class_size[absorbed];
		class_size[absorbed] = 0;
	}

	// Renumber the classes in the order of their smallest states.
	std::ranges::fill(next_class_of, no_state);
	State next_number{0};
	for (State q{0}; q < num_of_states; ++q) {
		State& number{next_class_of[class_of[q]]};
		if (number == no_state) { number = next_number++; }
		class_of[q] = number;
	}
	return class_of;
}

namespace {

/// Incoming transitions `(source, symbol)` of each state of the result of residual reduction "with", recorded when
///  a transition is added. A removed transition leaves its entry behind, so users check the delta.
class Predecessors {
  public:
	void add(Nfa& nfa, const State source, const Symbol symbol, const State target) {
		nfa.delta.add(source, symbol, target);
		record(source, symbol, target);
	}

	void record(const State source, const Symbol symbol, const State target) {
		if (target >= predecessors_.size()) { predecessors_.resize(target + 1); }
		predecessors_[target].emplace_back(source, symbol);
	}

	/// The transitions to @p target present in @p nfa, each once; forgets the recorded entries.
	std::vector<std::pair<State, Symbol>> take_transitions_to(const Nfa& nfa, const State target) {
		if (target >= predecessors_.size()) { return {}; }
		std::vector<std::pair<State, Symbol>> transitions{std::move(predecessors_[target])};
		predecessors_[target].clear();
		std::ranges::sort(transitions);
		const auto [first, last]{std::ranges::unique(transitions)};
		transitions.erase(first, last);
		std::erase_if(transitions, [&](const std::pair<State, Symbol>& transition) {
			const StatePost& state_post{nfa.delta[transition.first]};
			const auto symbol_post{state_post.find(transition.second)};
			return symbol_post == state_post.end() || !symbol_post->targets.contains(target);
		});
		return transitions;
	}

  private:
	std::vector<std::vector<std::pair<State, Symbol>>> predecessors_{};
};

void remove_covered_state(const StateSet& covering_set, const State remove, Nfa& nfa, Predecessors& predecessors) {
	// Remove all transitions from the covered state.
	nfa.delta.mutable_state_post(remove).clear();

	// Redirect transitions to the covered state to the covering set instead.
	for (const auto& [source, symbol] : predecessors.take_transitions_to(nfa, remove)) {
		// transfer transitions from covered state to covering set
		for (const State switch_target : covering_set) { predecessors.add(nfa, source, symbol, switch_target); }
		nfa.delta.remove(source, symbol, remove);
	}

	// check final and initial states
	nfa.final.erase(remove);
	if (nfa.initial.contains(remove)) {
		nfa.initial.erase(remove);
		for (const State new_init : covering_set) { nfa.initial.insert(new_init); }
	}
}

using mata::nfa::internal::ResidualBits;

struct ResidualCover {
	explicit ResidualCover(const StateSet& states) : bits{states} {
		if (!bits.empty()) { united.emplace<ResidualBits>(); }
	}

	void add_subset(const StateSet& subset, const ResidualBits& subset_bits) {
		if (bits.empty()) {
			std::get<StateSet>(united).insert(subset);
		} else {
			std::get<ResidualBits>(united).add_subset(bits, subset, subset_bits);
		}
	}

	bool is_covered(const StateSet& macrostate) const {
		return bits.empty() ? std::get<StateSet>(united) == macrostate : std::get<ResidualBits>(united) == bits;
	}

	bool contains(const StateSet& own, const StateSet& subset, const ResidualBits& subset_bits) const {
		return bits.empty() ? subset.is_subset_of(own) : bits.contains(subset, subset_bits);
	}

	ResidualBits bits;
	std::variant<StateSet, ResidualBits> united{};
};

void check_covered_and_covering(
	std::vector<ResidualCover>& covering_states,
	std::vector<StateSet>& covering_indexes, // indexes of covering states
	std::unordered_map<StateSet, State>& covered, // map of covered states
	std::unordered_map<StateSet, State>& subset_map, // map of non-covered states
	const State target_res,
	const StateSet& targets,
	Nfa& result,
	Predecessors& predecessors
) {
	ResidualCover& target_cover{covering_states[target_res]};
	covering_indexes.emplace_back();
	auto it = subset_map.begin();
	const size_t num_targets{targets.size()};
	while (it != subset_map.end()) {
		const StateSet& macrostate{it->first};
		// Macrostates in the map are distinct from targets, so equally sized sets cannot cover one another.
		const size_t num_states{macrostate.size()};
		if (num_states == num_targets) {
			++it;
			continue;
		}
		ResidualCover& cover{covering_states[it->second]};
		if (num_states < num_targets) {
			if (target_cover.contains(targets, macrostate, cover.bits)) {
				target_cover.add_subset(macrostate, cover.bits);
				covering_indexes[target_res].insert(it->second);
			}
		} else if (cover.contains(macrostate, targets, target_cover.bits)) {
			cover.add_subset(targets, target_cover.bits);
			covering_indexes[it->second].insert(target_res);
			if (cover.is_covered(macrostate)) {
				// if any covered state is in the covering set of newly turned covered state,
				// then it has to be replaced by its covering set
				//
				// same applies for any covered state, if it contains newly turned state in theirs
				// covering set, then it has to be updated
				const State erase_state = it->second; // covered state to remove
				for (const auto& state : covered | std::views::values) {
					if (covering_indexes[state].contains(erase_state)) {
						covering_indexes[state].erase(erase_state);
						covering_indexes[state].insert(covering_indexes[erase_state]);
					}
					if (covering_indexes[erase_state].contains(state)) {
						covering_indexes[erase_state].erase(state);
						covering_indexes[erase_state].insert(covering_indexes[state]);
					}
				}

				// remove covered state from the automaton, replace with covering set
				remove_covered_state(covering_indexes[erase_state], erase_state, result, predecessors);

				auto temp = it++;
				// move state from subset_map to covered
				auto transfer = subset_map.extract(temp);
				covered.insert(std::move(transfer));
				continue; // skip increasing map pointer
			}
		}
		++it;
	}
}

/// Covered states of residual reduction "after" in removal order, with their covering states.
struct CoveredStates {
	std::vector<State> order{};
	std::vector<StateSet> covering_sets{};
};

/**
 * Redirect all transitions and initial states from the covered states to their covering states and drop the covered
 *  states' outgoing transitions and finality, as if remove_covered_state() was called for each in order.
 *
 * A covering set holds only states not covered at removal time, so states covered later are resolved first.
 */
void redirect_covered_states(const CoveredStates& covered_states, Nfa& nfa) {
	const size_t num_of_covered{covered_states.order.size()};
	if (num_of_covered == 0) { return; }
	constexpr size_t not_covered{std::numeric_limits<size_t>::max()};
	std::vector<size_t> covered_index(nfa.num_of_states(), not_covered);
	for (size_t i{0}; i < num_of_covered; ++i) { covered_index[covered_states.order[i]] = i; }

	std::vector<StateSet> resolved(num_of_covered);
	for (size_t i{num_of_covered}; i-- > 0;) {
		for (const State covering : covered_states.covering_sets[i]) {
			const size_t covering_index{covered_index[covering]};
			if (covering_index == not_covered) {
				resolved[i].insert(covering);
			} else {
				resolved[i].insert(resolved[covering_index]);
			}
		}
	}

	const auto is_covered{[&](const State state) { return covered_index[state] != not_covered; }};
	for (State source{0}; source < nfa.delta.num_of_states(); ++source) {
		if (is_covered(source)) {
			nfa.delta.mutable_state_post(source).clear();
			continue;
		}
		const StatePost& state_post{nfa.delta[source]};
		if (std::ranges::none_of(state_post, [&](const SymbolPost& symbol_post) {
				return std::ranges::any_of(symbol_post.targets, is_covered);
			})) {
			continue;
		}
		for (SymbolPost& symbol_post : nfa.delta.mutable_state_post(source)) {
			if (std::ranges::none_of(symbol_post.targets, is_covered)) { continue; }
			SmallStateSet targets{};
			for (const State target : symbol_post.targets) {
				if (!is_covered(target)) { targets.push_back(target); }
			}
			for (const State target : symbol_post.targets) {
				if (is_covered(target)) { targets.insert(resolved[covered_index[target]]); }
			}
			symbol_post.targets = std::move(targets);
		}
	}

	for (size_t i{0}; i < num_of_covered; ++i) {
		const State state{covered_states.order[i]};
		nfa.final.erase(state);
		if (nfa.initial.contains(state)) {
			nfa.initial.erase(state);
			for (const State covering : covered_states.covering_sets[i]) { nfa.initial.insert(covering); }
		}
	}
}

/**
 * Coverage analysis of residual reduction "after" over the macrostates ordered from the largest.
 *
 * A macrostate is covered when it is the union of the uncovered smaller macrostates it contains.
 * Dense macrostates use bitwise subset and union operations; sparse ones use stamped membership.
 */
class ResidualCoverage {
  public:
	/// @p macrostates: pairs (macrostate, result state) ordered by size from the largest.
	ResidualCoverage(const std::vector<std::pair<const StateSet*, State>>& macrostates, const size_t num_states)
		: macrostates_{macrostates},
		  num_states_{num_states},
		  covered_(macrostates.size(), false),
		  visited_(macrostates.size(), false) {
		if (macrostates.empty() || macrostates.front().first->size() < ResidualBits::MIN_SIZE) { return; }
		bits_.reserve(macrostates.size());
		for (const auto& macrostate : macrostates) { bits_.emplace_back(*macrostate.first); }
	}

	CoveredStates run() {
		for (size_t i{0}; i + 1 < macrostates_.size(); ++i) {
			if (macrostates_[i].first->size() == 1) { break; } // Singletons are never covered.
			if (visited_[i]) { continue; }
			visited_[i] = true;
			try_cover(i, std::views::iota(i + 1, macrostates_.size()));
		}
		return std::move(covered_states_);
	}

  private:
	const std::vector<std::pair<const StateSet*, State>>& macrostates_;
	size_t num_states_;
	std::vector<ResidualBits> bits_{};
	std::vector<bool> covered_;
	std::vector<bool> visited_;
	ResidualBits united_{};
	std::vector<size_t> member_stamp_{};
	std::vector<size_t> union_stamp_{};
	size_t stamp_{0};
	CoveredStates covered_states_{};

	/// Cover macrostate @p index by its uncovered subsets among @p candidates (ascending indexes after @p index),
	///  first trying to cover each of them by its successors in that list.
	template <class Candidates> void try_cover(const size_t index, const Candidates& candidates) {
		std::vector<size_t> covering_indexes{};
		if (!find_covering(index, candidates, covering_indexes)) { return; }
		for (size_t k{0}; k + 1 < covering_indexes.size(); ++k) {
			const size_t candidate{covering_indexes[k]};
			if (macrostates_[candidate].first->size() == 1) { break; }
			if (visited_[candidate]) { continue; }
			visited_[candidate] = true;
			try_cover(candidate, std::span<const size_t>{covering_indexes}.subspan(k + 1));
		}

		StateSet covering_set{};
		for (const size_t covering_index : covering_indexes) {
			if (!covered_[covering_index]) { covering_set.insert(macrostates_[covering_index].second); }
		}
		covered_states_.order.push_back(macrostates_[index].second);
		covered_states_.covering_sets.push_back(std::move(covering_set));
		covered_[index] = true;
	}

	/// Collect the uncovered @p candidates which are subsets of macrostate @p index into @p covering_indexes and
	///  return whether their union is the macrostate.
	template <class Candidates>
	bool find_covering(const size_t index, const Candidates& candidates, std::vector<size_t>& covering_indexes) {
		if (bits_.empty()) { return find_sparse_covering(index, candidates, covering_indexes); }
		const ResidualBits& macrostate{bits_[index]};
		if (macrostate.empty()) { return find_sparse_covering(index, candidates, covering_indexes); }
		united_.clear();
		const size_t size{macrostates_[index].first->size()};
		for (const size_t candidate : candidates) {
			if (covered_[candidate]) { continue; }
			const StateSet& states{*macrostates_[candidate].first};
			const ResidualBits& bits{bits_[candidate]};
			if (states.size() == size || !macrostate.contains(states, bits)) { continue; }
			covering_indexes.push_back(candidate);
			united_.add_subset(macrostate, states, bits);
		}
		return united_ == macrostate;
	}

	template <class Candidates>
	bool find_sparse_covering(const size_t index, const Candidates& candidates, std::vector<size_t>& covering_indexes) {
		if (stamp_ == 0) {
			member_stamp_.resize(num_states_);
			union_stamp_.resize(num_states_);
		}
		++stamp_;
		const StateSet& macrostate{*macrostates_[index].first};
		const size_t size{macrostate.size()};
		for (const State state : macrostate) { member_stamp_[state] = stamp_; }
		size_t num_united{0};
		for (const size_t candidate : candidates) {
			if (covered_[candidate]) { continue; }
			const StateSet& states{*macrostates_[candidate].first};
			if (states.size() == size ||
				!std::ranges::all_of(states, [&](const State state) { return member_stamp_[state] == stamp_; })) {
				continue;
			}
			covering_indexes.push_back(candidate);
			for (const State state : states) {
				if (union_stamp_[state] != stamp_) {
					union_stamp_[state] = stamp_;
					++num_united;
				}
			}
		}
		return num_united == macrostate.size();
	}
};
} // namespace

bool mata::nfa::Nfa::make_complete(const Alphabet* const alphabet, const std::optional<State> sink_state) {
	OrdVector<Symbol> copied_symbols{};
	return make_complete(borrow_symbols(*resolve_alphabet(alphabet), copied_symbols), sink_state);
}

bool mata::nfa::Nfa::make_complete(const OrdVector<Symbol>& symbols, const std::optional<State> sink_state) {
	if (symbols.empty()) { return false; }

	bool transition_added{false};
	const size_t num_of_states{this->num_of_states()};
	const State sink_state_val{sink_state.value_or(num_of_states)};
	const auto symbols_begin{symbols.begin()};
	const auto symbols_end{symbols.end()};

	// Scratch buffer for merging an incomplete state post. The swap below hands its storage over to the state and
	//  takes the storage of the state in exchange, so a later, larger state post can still reallocate. The win is
	//  appending the merged state post instead of inserting every missing symbol into the middle of the old one.
	StatePost completed_post{};
	for (State state{0}; state < num_of_states; ++state) {
		// Probed through the constant accessor: 'mutable_state_post()' allocates the posts of all states up to
		//  'state' (the delta may be shorter than the automaton), so a state that turns out to be complete must
		//  not reach it.
		const StatePost& post{delta[state]};

		// Both the state post and @p symbols are sorted by symbol, so a single merge decides whether the post
		//  contains all of @p symbols. Comparing sizes would not decide it: a post may hold symbols outside
		//  @p symbols (e.g., EPSILON), which complete nothing and are only skipped over here.
		auto symbols_it{symbols_begin};
		auto post_it{post.begin()};
		const auto post_end{post.end()};
		while (symbols_it != symbols_end) {
			while (post_it != post_end && post_it->symbol < *symbols_it) { ++post_it; }
			if (post_it == post_end || post_it->symbol != *symbols_it) { break; } // '*symbols_it' is missing.
			++post_it;
			++symbols_it;
		}
		if (symbols_it == symbols_end) { continue; } // The state is already complete.
		transition_added = true;
		// Upper bound on the missing symbols: everything from the first missing one on. 'post' dangles from here,
		//  'mutable_state_post()' may reallocate the state posts.
		const size_t num_of_missing_at_most{static_cast<size_t>(symbols_end - symbols_it)};

		// Rebuild the state post as the merge of the original symbol posts with the missing symbols. Both sequences
		//  are sorted, so the merged state post is created by appending only, with no sorted insert in the middle.
		StatePost& state_post{delta.mutable_state_post(state)};
		completed_post.clear();
		completed_post.reserve(state_post.size() + num_of_missing_at_most);
		symbols_it = symbols_begin;
		for (SymbolPost& symbol_post : state_post) {
			while (symbols_it != symbols_end && *symbols_it < symbol_post.symbol) {
				completed_post.emplace_back(*symbols_it, sink_state_val);
				++symbols_it;
			}
			if (symbols_it != symbols_end && *symbols_it == symbol_post.symbol) { ++symbols_it; }
			completed_post.emplace_back(std::move(symbol_post));
		}
		for (; symbols_it != symbols_end; ++symbols_it) { completed_post.emplace_back(*symbols_it, sink_state_val); }
		std::swap(state_post, completed_post);
	}

	if (transition_added && num_of_states <= sink_state_val) {
		// 'sink_state_val' is at least 'num_of_states', hence beyond every allocated state post: the sink post is
		//  empty and the self-loops over the sorted @p symbols are appended in order, without the search and the
		//  shifting that 'Delta::add()' pays per symbol.
		StatePost& sink_post{delta.mutable_state_post(sink_state_val)};
		MATA_ASSERT(sink_post.empty(), "Nfa::make_complete: the post of a fresh sink state must be empty.");
		sink_post.reserve(symbols.size());
		for (const Symbol symbol : symbols) { sink_post.emplace_back(symbol, sink_state_val); }
	}

	return transition_added;
}

namespace {

using PostRange = std::ranges::subrange<StatePost::const_iterator>;

/// Appends the symbol posts of @p range that have a target.
void append_nonempty(const PostRange range, StatePost& result) {
	result.reserve(range.size());
	for (const SymbolPost& symbol_post : range) {
		if (!symbol_post.empty()) { result.push_back(symbol_post); }
	}
}

/// Union of symbol-sorted ranges of symbol posts
class PostUnion {
  public:
	/// Union of @p ranges in symbol order, without symbol posts that have no target.
	StatePost unite(const std::span<const PostRange> ranges) {
		StatePost result;
		const PostRange* first = nullptr;
		const PostRange* second = nullptr;
		size_t num_of_nonempty = 0;

		for (const PostRange& range : ranges) {
			if (range.empty()) { continue; }
			++num_of_nonempty;

			if (first == nullptr) {
				first = &range;
			} else if (second == nullptr) {
				second = &range;
			}
		}

		if (num_of_nonempty == 1) {
			append_nonempty(*first, result);
		} else if (num_of_nonempty == 2) {
			merge_two(*first, *second, result);
		} else if (num_of_nonempty > 2) {
			// Synchronize the iterators over the ranges, so that the symbol posts of the same symbol are unified.
			sync_iterator_.reset();

			for (const PostRange& range : ranges) { sync_iterator_.push_back(range.begin(), range.end()); }

			while (sync_iterator_.advance()) {
				const StateSet targets = sync_iterator_.unify_targets();

				if (!targets.empty()) {
					result.emplace_back(sync_iterator_.get_current_minimum()->symbol, std::span<const State>{targets});
				}
			}
		}

		return result;
	}

  private:
	SynchronizedExistentialSymbolPostIterator sync_iterator_{};
	std::vector<State> targets_{};

	/// Buffer for at least @p size targets, so that a target set is built in one copy.
	State* target_buffer(const size_t size) {
		if (targets_.size() < size) { targets_.resize(size); }
		return targets_.data();
	}

	/// Appends the union of two symbol posts over the same symbol if it has a target.
	void push_union(const SymbolPost& lhs, const SymbolPost& rhs, StatePost& result) {
		if (lhs.empty() && rhs.empty()) { return; }
		State* const first = target_buffer(lhs.targets.size() + rhs.targets.size());
		State* const last = std::ranges::set_union(lhs.targets, rhs.targets, first).out;
		result.emplace_back(lhs.symbol, std::span<const State>{first, last});
	}

	void merge_two(const PostRange lhs, const PostRange rhs, StatePost& result) {
		result.reserve(lhs.size() + rhs.size());
		auto lhs_it = lhs.begin();
		auto rhs_it = rhs.begin();

		while (lhs_it != lhs.end() && rhs_it != rhs.end()) {
			if (lhs_it->symbol < rhs_it->symbol) {
				if (!lhs_it->empty()) { result.push_back(*lhs_it); }
				++lhs_it;
			} else if (rhs_it->symbol < lhs_it->symbol) {
				if (!rhs_it->empty()) { result.push_back(*rhs_it); }
				++rhs_it;
			} else {
				push_union(*lhs_it, *rhs_it, result);
				++lhs_it;
				++rhs_it;
			}
		}

		append_nonempty({lhs_it, lhs.end()}, result);
		append_nonempty({rhs_it, rhs.end()}, result);
	}
};

/// The targets of the @p epsilon symbol post of every state, @c nullptr for none; empty when no state has one.
std::vector<const SmallStateSet*> epsilon_successors(const Delta& delta, const Symbol epsilon) {
	const size_t num_of_states = delta.num_of_states();
	std::vector<const SmallStateSet*> successors;
	for (State state = 0; state < num_of_states; ++state) {
		const StatePost& post = delta[state];
		if (const auto it = Delta::epsilon_symbol_posts(post, epsilon); it != post.end()) {
			if (successors.empty()) { successors.resize(num_of_states, nullptr); }
			successors[state] = &it->targets;
		}
	}
	return successors;
}

} // namespace

void mata::nfa::internal::write_epsilon_closures(
	const Delta& source,
	Delta& result,
	SparseSet<State>& final,
	const std::span<const SmallStateSet* const> successors,
	const std::optional<Symbol> excluded
) {
	std::vector<PostRange> ranges;
	PostUnion post_union;
	mata::internal::unite_epsilon_closures(
		successors, final,
		[&](const State member) {
			const StatePost& post = source[member];
			const auto excluded_it = excluded.has_value() ? Delta::epsilon_symbol_posts(post, *excluded) : post.end();
			if (excluded_it == post.end()) {
				ranges.emplace_back(post.begin(), post.end());
				return;
			}
			ranges.emplace_back(post.begin(), excluded_it);
			ranges.emplace_back(std::next(excluded_it), post.end());
		},
		[&](const State state, const bool is_closure) {
			const StatePost& post = is_closure ? result[state] : source[state];
			ranges.emplace_back(post.begin(), post.end());
		},
		[&](const std::span<const State> members) {
			StatePost closure_post = post_union.unite(ranges);
			ranges.clear();
			// The last member takes the post, the others copy it.
			for (const State member : members.first(members.size() - 1)) {
				result.mutable_state_post(member) = closure_post;
			}
			result.mutable_state_post(members.back()) = std::move(closure_post);
		}
	);
}

namespace {

/// Drops the trailing state posts after the last source or target state.
void drop_unused_trailing_posts(Delta& delta) {
	const size_t num_of_states = delta.num_of_states();
	if (num_of_states == 0 || !delta[static_cast<State>(num_of_states - 1)].empty()) { return; }

	size_t used = 0;
	for (State state = 0; state < num_of_states; ++state) {
		const StatePost& post = delta[state];
		if (post.empty()) { continue; }
		used = std::max(used, size_t{state} + 1);

		for (const SymbolPost& symbol_post : post) { used = std::max(used, size_t{symbol_post.targets.back()} + 1); }
	}

	Delta shrunk;
	shrunk.reserve(used);

	for (State state = 0; state < used; ++state) { shrunk.emplace_back(std::move(delta.mutable_state_post(state))); }

	delta = std::move(shrunk);
}

} // namespace

void mata::nfa::internal::remove_epsilon_preserving_states(
	Delta& delta, SparseSet<State>& final, const Symbol epsilon
) {
	// As in the copying version, the symbol posts that have no target are dropped.
	const size_t num_of_states = delta.num_of_states();
	for (State state = 0; state < num_of_states; ++state) {
		if (std::ranges::any_of(delta[state], &SymbolPost::empty)) {
			delta.mutable_state_post(state).filter([](const SymbolPost& symbol_post) { return !symbol_post.empty(); });
		}
	}

	internal::write_epsilon_closures(delta, delta, final, epsilon_successors(delta, epsilon), epsilon);
}

Nfa& mata::nfa::Nfa::remove_epsilon(const Symbol epsilon) & {
	internal::remove_epsilon_preserving_states(delta, final, epsilon);
	drop_unused_trailing_posts(delta);
	return *this;
}

// Copying version
Nfa mata::nfa::remove_epsilon(const Nfa& aut, const Symbol epsilon) {
	// Copying the automaton without the epsilon posts, so that the result has no epsilon transitions.
	// The states without an epsilon post keep their posts without the symbol posts that have no target.
	Delta epsilon_free;
	epsilon_free.reserve(aut.delta.num_of_states());
	for (const StatePost& post : aut.delta) {
		StatePost& post_copy = epsilon_free.emplace_back();

		if (Delta::epsilon_symbol_posts(post, epsilon) != post.end()) { continue; }

		if (std::ranges::none_of(post, &SymbolPost::empty)) {
			post_copy = post;
		} else {
			append_nonempty({post.begin(), post.end()}, post_copy);
		}
	}

	Nfa result{std::move(epsilon_free), aut.initial, aut.final, aut.alphabet};

	internal::write_epsilon_closures(
		aut.delta, result.delta, result.final, epsilon_successors(aut.delta, epsilon), epsilon
	);
	drop_unused_trailing_posts(result.delta);

	return result;
}

Nfa mata::nfa::order_adjacent_markers(const Nfa& aut, const std::vector<Symbol>& markers) {
	MATA_ASSERT([&] {
		std::vector<Symbol> sorted{markers};
		std::ranges::sort(sorted);
		return std::ranges::adjacent_find(sorted) == sorted.end();
	}());
	// A state of the result is a state of @p aut with the rank of the last marker of the current block, the index of
	//  the marker in @p markers, or `none` outside a block.
	const size_t none{markers.size()};
	const size_t num_of_ranks{markers.size() + 1};
	const auto rank_of = [&](const Symbol symbol) {
		const auto marker{std::ranges::find(markers, symbol)};
		return marker == markers.end() ? none : static_cast<size_t>(marker - markers.begin());
	};
	// A state none of whose markers ranks below the last one read cannot refuse any, so it needs no copy per rank.
	const size_t num_of_states{aut.num_of_states()};
	std::vector<size_t> lowest_rank(num_of_states, none);
	for (State state{0}; state < num_of_states; ++state) {
		for (const SymbolPost& symbol_post : aut.delta[state]) {
			lowest_rank[state] = std::min(lowest_rank[state], rank_of(symbol_post.symbol));
		}
	}

	Nfa result{};
	result.alphabet = aut.alphabet;
	std::vector<State> copy_of(num_of_states * num_of_ranks, Limits::max_state);
	std::vector<std::pair<State, size_t>> worklist{};
	const auto copy = [&](const State state, const size_t rank) {
		State& copied{copy_of[state * num_of_ranks + rank]};
		if (copied == Limits::max_state) {
			copied = result.add_state();
			worklist.emplace_back(state, rank);
			if (aut.final.contains(state)) { result.final.insert(copied); }
		}
		return copied;
	};
	for (const State state : aut.initial) { result.initial.insert(copy(state, none)); }
	std::vector<State> targets{};
	while (!worklist.empty()) {
		const auto [state, last_rank]{worklist.back()};
		worklist.pop_back();
		const State source{copy_of[state * num_of_ranks + last_rank]};
		for (const SymbolPost& symbol_post : aut.delta[state]) {
			const size_t rank{rank_of(symbol_post.symbol)};
			if (rank != none && last_rank != none && rank < last_rank) { continue; }
			targets.clear();
			for (const State target : symbol_post.targets) {
				targets.push_back(copy(target, lowest_rank[target] < rank ? rank : none));
			}
			// Distinct targets have distinct copies; only their order needs restoring.
			std::ranges::sort(targets);
			result.delta.mutable_state_post(source).push_back(
				SymbolPost{symbol_post.symbol, std::span<const State>{targets}}
			);
		}
	}
	result.trim();
	return result;
}

Nfa mata::nfa::revert(const Nfa& aut) {
	Nfa result{};
	result.delta = aut.delta.reverted(aut.num_of_states());
	result.initial = aut.final;
	result.final = aut.initial;
	return result;
}

Nfa mata::nfa::fragile_revert(const Nfa& aut) { return revert(aut); }

Nfa mata::nfa::simple_revert(const Nfa& aut) { return revert(aut); }

Nfa mata::nfa::somewhat_simple_revert(const Nfa& aut) { return revert(aut); }

bool mata::nfa::Nfa::is_deterministic() const {
	if (initial.size() != 1) { return false; }
	// No delta.empty() short cut: a stored zero-target symbol post counts no transition, yet is not deterministic.
	return delta.has_unique_targets();
}

bool mata::nfa::Nfa::is_minimal() const {
	if (!is_deterministic()) { return false; }
	if (final.empty()) { return num_of_states() == 1 && delta.num_of_transitions() == 0; }
	if (get_useful_states().count() != num_of_states()) { return false; }
	// Hopcroft merges exactly the equivalent states of a trimmed DFA.
	return algorithms::minimize_hopcroft(*this).num_of_states() == num_of_states();
}

bool Nfa::is_complete(const Alphabet* const alphabet) const {
	OrdVector<Symbol> copied_symbols{};
	return is_complete(borrow_symbols(*resolve_alphabet(alphabet), copied_symbols));
}

bool mata::nfa::Nfa::is_complete(const OrdVector<Symbol>& symbols) const {
	// TODO: make a general function for traversal over reachable states that can be shared by other functions?
	// Breadth-first search over the reachable states, with a vector used as a FIFO queue and a byte array in place
	//  of a hash set of visited states. Both a state post and @p symbols are sorted by symbol, so a state is decided
	//  by a single two-pointer merge instead of one binary search per outgoing symbol.
	// No `delta.empty()` guard: `delta[state]` of an empty or unallocated state post already yields nothing.
	std::vector<State> worklist(initial.begin(), initial.end());
	std::vector<char> visited(num_of_states(), 0);
	const auto visit = [&visited](const State state) -> bool {
		if (state >= visited.size()) { visited.resize(state + 1, 0); }
		if (visited[state] != 0) { return false; }
		visited[state] = 1;
		return true;
	};
	for (const State state : initial) { visit(state); }

	const auto symbols_end{symbols.end()};
	for (size_t head{0}; head < worklist.size(); ++head) {
		const StatePost& state_post{delta[worklist[head]]};
		auto symbol_post_it{state_post.begin()};
		const auto symbol_post_end{state_post.end()};
		auto symbol_it{symbols.begin()};
		// A transition symbol outside @p symbols throws, and the throw takes precedence over a symbol of @p symbols
		//  missing in the same state. The whole state post is therefore scanned before `false` is returned.
		bool is_symbol_missing{false};
		while (symbol_post_it != symbol_post_end) {
			if (symbol_it == symbols_end || symbol_post_it->symbol < *symbol_it) {
				throw std::runtime_error(
					std::string{__func__} + ": encountered a symbol that is not in the provided alphabet"
				);
			}
			if (*symbol_it < symbol_post_it->symbol) { // The symbol has no transition from this state.
				is_symbol_missing = true;
				++symbol_it;
				continue;
			}
			for (const State target : symbol_post_it->targets) {
				if (visit(target)) { worklist.push_back(target); }
			}
			++symbol_post_it;
			++symbol_it;
		}
		if (is_symbol_missing || symbol_it != symbols_end) { return false; }
	}

	return true;
}

std::pair<Run, bool> mata::nfa::Nfa::get_word_for_path(const Run& run) const {
	if (run.path.empty()) { return {{}, true}; }

	Run word;
	State cur = run.path[0];
	for (size_t i = 1; i < run.path.size(); ++i) {
		const State new_st = run.path[i];
		bool found = false;
		// `delta[cur]` already yields nothing for an empty or unallocated state post, see `is_complete()`.
		for (const auto& symbol_map : this->delta[cur]) {
			for (const State st : symbol_map.targets) {
				if (st == new_st) {
					word.word.push_back(symbol_map.symbol);
					found = true;
					break;
				}
			}
			if (found) { break; }
		}
		if (!found) { return {{}, false}; }
		cur = new_st; // update current state
	}
	return {word, true};
}

// TODO: this is not efficient
StateSet mata::nfa::Nfa::read_word(const Run& run, const bool use_epsilon) const {
	StateSet current_post(this->initial);
	PostWorkspace workspace{};

	if (use_epsilon) {
		// Compute epsilon closure from the initial states.
		current_post = this->post(current_post, EPSILON, EpsilonClosureOpt::Before, workspace);
	}

	const EpsilonClosureOpt epsilon_closure_opt = use_epsilon ? EpsilonClosureOpt::After : EpsilonClosureOpt::None;
	for (const Symbol sym : run.word) {
		current_post = this->post(current_post, sym, epsilon_closure_opt, workspace);
		if (current_post.empty()) { return current_post; }
	}

	return current_post;
}

std::optional<State> mata::nfa::Nfa::read_word_det(const Run& run) const {
	if (initial.empty()) { return std::nullopt; }
	State current_post = *initial.begin();

	for (const Symbol sym : run.word) {
		const SmallStateSet& successors = delta.get_successors(current_post, sym);
		if (successors.empty()) { return std::nullopt; }
		current_post = *successors.begin();
	}

	return current_post;
}

namespace {
/// Membership of @p word from @p current_post by the subset walk. Outlined, so that the scalar walk of
///  @c is_word_in_lang() does not pay for the workspace in its frame.
[[gnu::noinline]] bool is_word_in_lang_from(
	const Nfa& aut,
	StateSet current_post,
	const std::span<const Symbol> word,
	const bool use_epsilon,
	const bool match_prefix
) {
	PostWorkspace workspace{};
	// Compute epsilon closure from the initial states.
	if (use_epsilon) { current_post = aut.post(current_post, EPSILON, EpsilonClosureOpt::Before, workspace); }
	const EpsilonClosureOpt epsilon_closure_opt{use_epsilon ? EpsilonClosureOpt::After : EpsilonClosureOpt::None};
	for (const Symbol symbol : word) {
		if (match_prefix && aut.final.intersects_with(current_post)) { return true; }
		StateSet next_post{aut.post(current_post, symbol, epsilon_closure_opt, workspace)};
		if (next_post.empty()) { return false; }
		// The step adopted the workspace buffer; hand it the previous set's buffer instead of allocating anew.
		workspace.gathered = std::move(current_post.to_vector_mut());
		current_post = std::move(next_post);
	}
	return aut.final.intersects_with(current_post);
}

/// Membership of @p word, read in place rather than copied into a @c Run.
bool is_word_in_lang(
	const Nfa& aut, const std::span<const Symbol> word, const bool use_epsilon, const bool match_prefix
) {
	if (use_epsilon || aut.initial.size() != 1) {
		return is_word_in_lang_from(aut, StateSet{aut.initial}, word, use_epsilon, match_prefix);
	}
	// Scalar walk: while every visited symbol post has at most one target, the run is unique. On the first
	//  nondeterministic post, the subset walk continues from the state reached, keeping the answer exact.
	State state{*aut.initial.begin()};
	for (size_t prefix_len{0}; prefix_len < word.size(); ++prefix_len) {
		if (match_prefix && aut.final.contains(state)) { return true; }
		// Through the inline post lookup; the delta's own wrapper is an out-of-line explicit instantiation.
		const SmallStateSet& successors{aut.delta.state_post(state).get_successors(word[prefix_len])};
		if (successors.empty()) { return false; }
		if (successors.size() > 1) {
			return is_word_in_lang_from(aut, StateSet{state}, word.subspan(prefix_len), false, match_prefix);
		}
		state = successors.front();
	}
	return aut.final.contains(state);
}
} // namespace

bool Nfa::is_in_lang(const Run& run, const bool use_epsilon, const bool match_prefix) const {
	return is_word_in_lang(*this, run.word, use_epsilon, match_prefix);
}

bool Nfa::is_in_lang(const Word& word, const bool use_epsilon, const bool match_prefix) const {
	return is_word_in_lang(*this, word, use_epsilon, match_prefix);
}

Nfa mata::nfa::algorithms::minimize_brzozowski(const Nfa& aut) {
	// compute the minimal deterministic automaton, Brzozovski algorithm
	return determinize(revert(determinize(revert(aut))));
}

Nfa mata::nfa::algorithms::minimize_hopcroft_nondet(const Nfa& aut) {
	// Brzozowski determinizes twice, so it can blow up exponentially even on an input that already is a trimmed
	//  DFA; Hopcroft is O(a*n*log(n)) on such an input and supports partial transition functions, so the
	//  determinization is only needed when the input is not deterministic.
	// Trim a nondeterministic input before the subset construction: states that cannot reach a final state would
	//  otherwise generate reachable subsets which the trim can never remove again (every reachable subset still holds
	//  some state reachable from the initial states, and only non-final ones). On a large non-accepting branch the
	//  determinization can then blow up before any minimization runs. Trimming changes no accepted word.
	Nfa deterministic{aut.is_deterministic() ? aut : determinize(trim(aut))};
	deterministic.trim();
	if (deterministic.num_of_states() == 0) {
		// Trimming an automaton with an empty language removes every state. Return the canonical automaton of the
		//  empty language instead, so that the result is a usable automaton with a single non-final initial state.
		Nfa empty_language{1};
		empty_language.initial.insert(0);
		// Keep the attached alphabet: make_complete() on the result needs the symbols of the input.
		empty_language.alphabet = deterministic.alphabet;
		return empty_language;
	}
	return minimize_hopcroft(deterministic);
}

Nfa mata::nfa::algorithms::minimize_auto(const Nfa& aut) { return minimize_hopcroft_nondet(aut); }

Nfa mata::nfa::minimize(const Nfa& aut, const ParameterMap& params) {
	// 'algo' is reassigned in the 'else if' below, which 'misc-const-correctness' does not see.
	// NOLINTNEXTLINE(misc-const-correctness)
	decltype(algorithms::minimize_auto)* algo = algorithms::minimize_auto;
	if (!haskey(params, "algorithm")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	if (const std::string& str_algo = params.at("algorithm"); "auto" == str_algo) { /* default */
	} else if ("brzozowski" == str_algo) {
		algo = algorithms::minimize_brzozowski;
	} else if ("hopcroft" == str_algo) {
		algo = algorithms::minimize_hopcroft;
	} else if ("hopcroft_nondet" == str_algo) {
		algo = algorithms::minimize_hopcroft_nondet;
	} else {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the \"algorithm\" key: " + str_algo
		);
	}

	return algo(aut);
}

namespace {

/// Numbers equal Moore signatures densely, in order of first occurrence.
/// The arena holds only unique signatures; a duplicate is rolled back before returning its existing id.
class RoundSignatureTable {
  public:
	explicit RoundSignatureTable(const size_t num_of_entries) { arena_.reserve(num_of_entries); }

	size_t size() const { return entries_.size(); }
	size_t arena_size() const { return arena_.size(); }
	void append(const Symbol symbol, const State block) { arena_.emplace_back(symbol, block); }

	State intern(const State previous_block, const size_t signature_begin) {
		using SignatureEntry = std::pair<Symbol, State>;
		const std::span<const SignatureEntry> signature{
			arena_.data() + signature_begin, arena_.size() - signature_begin
		};
		const auto hash_step = [](const size_t accum, const size_t value) {
			constexpr size_t multiplier{
				sizeof(size_t) == 8 ? static_cast<size_t>(0x9e'37'79'b9'7f'4a'7c'15ULL)
									: static_cast<size_t>(0x9e'37'79'b9UL)
			};
			return (accum ^ value) * multiplier;
		};
		size_t accum{hash_step(HASH_SEED, previous_block)};
		for (const auto& [symbol, block] : signature) {
			accum = hash_step(accum, symbol);
			accum = hash_step(accum, block);
		}
		const auto hash{static_cast<uint32_t>(hash_mix(accum))};
		if (table_.empty()) { table_.assign(INITIAL_SLOTS, EMPTY_SLOT); }
		const size_t slot_mask{table_.size() - 1};
		size_t slot{hash & slot_mask};
		for (; table_[slot].id != NO_ID; slot = (slot + 1) & slot_mask) {
			const Slot found{table_[slot]};
			const Entry& entry{entries_[found.id]};
			if (found.hash == hash && entry.previous_block == previous_block && entry.size == signature.size() &&
				std::equal(
					arena_.begin() + static_cast<std::ptrdiff_t>(entry.begin),
					arena_.begin() + static_cast<std::ptrdiff_t>(entry.begin + entry.size), signature.begin()
				)) {
				arena_.resize(signature_begin);
				return found.id;
			}
		}

		if (2 * entries_.size() >= table_.size()) {
			rehash(2 * table_.size());
			slot = hash & (table_.size() - 1);
			while (table_[slot].id != NO_ID) { slot = (slot + 1) & (table_.size() - 1); }
		}
		const State id{static_cast<State>(entries_.size())};
		entries_.push_back(Entry{previous_block, signature_begin, signature.size()});
		table_[slot] = Slot{id, hash};
		return id;
	}

  private:
	struct Entry {
		State previous_block;
		size_t begin;
		size_t size;
	};
	struct Slot {
		State id;
		uint32_t hash;
	};

	static constexpr State NO_ID{std::numeric_limits<State>::max()};
	static constexpr size_t INITIAL_SLOTS{16};
	static constexpr Slot EMPTY_SLOT{NO_ID, 0};

	std::vector<std::pair<Symbol, State>> arena_{};
	std::vector<Entry> entries_{};
	std::vector<Slot> table_{};

	void rehash(const size_t num_of_slots) {
		const std::vector<Slot> old_table{std::move(table_)};
		table_.assign(num_of_slots, EMPTY_SLOT);
		const size_t slot_mask{table_.size() - 1};
		for (const Slot& entry : old_table) {
			if (entry.id == NO_ID) { continue; }
			size_t slot{entry.hash & slot_mask};
			while (table_[slot].id != NO_ID) { slot = (slot + 1) & slot_mask; }
			table_[slot] = entry;
		}
	}
};

} // namespace

Nfa mata::nfa::collapse_by_length(const Nfa& aut, const size_t length, const ParameterMap& params) {
	const std::string languages{haskey(params, "languages") ? params.at("languages") : "words"};
	const std::string direction{haskey(params, "direction") ? params.at("direction") : "forward"};
	if (languages != "words" && languages != "traces") {
		throw std::invalid_argument(std::string(__func__) + ": unknown \"languages\": " + languages);
	}
	if (direction != "forward" && direction != "backward") {
		throw std::invalid_argument(std::string(__func__) + ": unknown \"direction\": " + direction);
	}
	const bool backward{direction == "backward"};

	Nfa input{trim(backward ? revert(aut) : aut)};
	if (languages == "traces") {
		// Every state of a trimmed automaton is final for traces; determinizing keeps every macrostate final.
		for (State state{0}; state < input.num_of_states(); ++state) { input.final.insert(state); }
	}
	Nfa dfa{input.is_deterministic() ? std::move(input) : determinize(input)};
	dfa.trim();
	if (dfa.num_of_states() == 0) {
		Nfa empty_language{1};
		empty_language.initial.insert(0);
		empty_language.alphabet = aut.alphabet;
		return empty_language;
	}
	// Moore's rounds compare bounded languages exactly only on a complete DFA: a missing transition and one into a
	//  state without short words read the same, but have different signatures. Blocks that cannot reach a final
	//  state, the sink among them, are trimmed away at the end.
	dfa.make_complete(dfa.delta.get_used_symbols());
	const size_t num_of_states{dfa.num_of_states()};

	// Moore refinement: after round k, two states share a block iff their languages up to length k are equal.
	std::vector<State> block(num_of_states, 0);
	const bool split_by_finality{!dfa.final.empty() && dfa.final.size() != num_of_states};
	if (split_by_finality) {
		for (const State state : dfa.final) { block[state] = 1; }
	}
	size_t num_of_blocks{split_by_finality ? 2U : 1U};
	for (size_t round{0}; round < length; ++round) {
		RoundSignatureTable renumbering{dfa.delta.num_of_transitions()};
		std::vector<State> refined(num_of_states);
		for (State state{0}; state < num_of_states; ++state) {
			const size_t signature_begin{renumbering.arena_size()};
			for (const SymbolPost& symbol_post : dfa.delta[state]) {
				renumbering.append(symbol_post.symbol, block[symbol_post.targets.front()]);
			}
			refined[state] = renumbering.intern(block[state], signature_begin);
		}
		block = std::move(refined);
		if (renumbering.size() == num_of_blocks) { break; } // Stable: more rounds split nothing.
		num_of_blocks = renumbering.size();
	}

	Nfa quotient{num_of_blocks};
	for (const State state : dfa.initial) { quotient.initial.insert(block[state]); }
	for (const State state : dfa.final) { quotient.final.insert(block[state]); }
	for (const Transition& transition : dfa.delta.transitions()) {
		quotient.delta.add(block[transition.source], transition.symbol, block[transition.target]);
	}
	Nfa result{backward ? revert(trim(quotient)) : trim(quotient)};
	result.alphabet = aut.alphabet; // revert() drops the alphabet.
	return result;
}

// Anonymous namespace for the Hopcroft minimization algorithm.
namespace {
template <typename T>
/**
 * A class for partitionable sets of elements. All elements are stored in a contiguous vector.
 * Elements from the same set are contiguous in the vector. The set and the location of an element, and the bounds of
 *  a set, are each stored together, since every operation reads them together.
 */
class RefinablePartition {
  public:
	static_assert(std::is_unsigned_v<T>, "T must be an unsigned type.");
	static const T no_more_elements = std::numeric_limits<T>::max();
	static constexpr size_t no_split = std::numeric_limits<size_t>::max();
	size_t num_of_sets; ///< The number of sets in the partition.

  private:
	/// Where an element is: the index of its set and its location in the elements vector.
	struct ElementInfo {
		size_t set;
		size_t location;
	};
	/// Indices into the elements vector: the first element of a set, the element after the first half of the set (the
	///  marked elements), and the element after the last element of the set.
	struct SetBounds {
		size_t first;
		size_t mid;
		size_t end;
	};
	std::vector<T> elems_; ///< Contains all elements in an order such that the elements of the same set are contiguous.
	std::vector<ElementInfo> info_; ///< The set and the location of each element.
	std::vector<SetBounds> bounds_; ///< The bounds of each set.

  public:
	/**
	 * @brief Construct a new Refinable Partition for equivalence classes of states.
	 *
	 * @param num_of_states The number of states.
	 */
	explicit RefinablePartition(const size_t num_of_states)
		: num_of_sets(1),
		  elems_(num_of_states),
		  info_(num_of_states),
		  bounds_(num_of_states) {
		// Initially, all states are in the same equivalence class.
		bounds_[0] = {.first = 0, .mid = 0, .end = num_of_states};
		for (State e = 0; e < num_of_states; ++e) {
			elems_[e] = e;
			info_[e] = {.set = 0, .location = e};
		}
	}

	/**
	 * @brief Construct a new Refinable Partition for sets of splitters (transitions incoming to
	 *  equivalence classes under a common symbol). Initially, the partition has n sets, where n is the alphabet size.
	 *
	 * @param delta The transition function.
	 */
	explicit RefinablePartition(const Delta& delta) : num_of_sets(0), elems_(), info_(), bounds_() {
		size_t num_of_transitions = 0;
		std::vector<size_t> counts;
		std::unordered_map<Symbol, size_t> symbol_map;

		// Transitions are grouped by symbols using counting sort in time O(m).
		// Count the number of elements and the number of sets.
		for (const auto& trans : delta.transitions()) {
			if (const Symbol a{trans.symbol}; !symbol_map.contains(a)) {
				symbol_map[a] = num_of_sets++;
				counts.push_back(1);
			} else {
				++counts[symbol_map[a]];
			}
			++num_of_transitions;
		}

		// Initialize data structures.
		elems_.resize(num_of_transitions);
		info_.resize(num_of_transitions);
		bounds_.resize(num_of_transitions);

		// Compute set indices.
		// Use (mid - 1) as an index for the insertion.
		bounds_[0] = {.first = 0, .mid = counts[0], .end = counts[0]};
		for (size_t i = 1; i < num_of_sets; ++i) {
			const size_t first{bounds_[i - 1].end};
			bounds_[i] = {.first = first, .mid = first + counts[i], .end = first + counts[i]};
		}

		// Fill the sets from the back.
		// Mid, decremented before use, is used as an index for the next element.
		size_t trans_idx = 0; // Index of the transition in the (flattened) delta.
		for (const auto& trans : delta.transitions()) {
			const size_t a_idx = symbol_map[trans.symbol];
			const size_t trans_loc = --bounds_[a_idx].mid;
			elems_[trans_loc] = trans_idx;
			info_[trans_idx] = {.set = a_idx, .location = trans_loc};
			++trans_idx;
		}
	}

	/**
	 * @brief Get the index of the set the element belongs to.
	 *
	 * @param e The element.
	 * @return The index of the set.
	 */
	size_t set_of(const T e) const { return info_[e].set; }

	/**
	 * @brief Get the number of elements across all sets.
	 *
	 * @return The number of elements.
	 */
	size_t size() const { return elems_.size(); }

	/**
	 * @brief Get the size of the set.
	 *
	 * @param s The set index.
	 * @return The size of the set.
	 */
	size_t size_of_set(const size_t s) const { return bounds_[s].end - bounds_[s].first; }

	/**
	 * @brief Get the first element of the set.
	 *
	 * @param s The set index.
	 * @return The first element of the set.
	 */
	T get_first(const size_t s) const { return elems_[bounds_[s].first]; }

	/**
	 * @brief Get the next element of the set.
	 *
	 * @param e The element.
	 * @return The next element of the set or NO_MORE_ELEMENTS if there is no next element.
	 */
	T get_next(const T e) const {
		const ElementInfo& e_info{info_[e]};
		if (e_info.location + 1 >= bounds_[e_info.set].end) { return no_more_elements; }
		return elems_[e_info.location + 1];
	}

	/**
	 * @brief Mark the element and move it to the first half of the set.
	 *
	 * @param e The element.
	 */
	void mark(const T e) {
		ElementInfo& e_info{info_[e]};
		size_t& e_set_mid{bounds_[e_info.set].mid};
		if (const size_t e_loc{e_info.location}; e_loc >= e_set_mid) {
			const T moved{elems_[e_set_mid]};
			elems_[e_loc] = moved;
			info_[moved].location = e_loc;
			elems_[e_set_mid] = e;
			e_info.location = e_set_mid;
			++e_set_mid;
		}
	}

	/**
	 * @brief Test if the set has no marked elements.
	 *
	 * @param s The set index.
	 * @return True if the set has no marked elements, false otherwise.
	 */
	bool has_no_marks(const size_t s) const { return bounds_[s].mid == bounds_[s].first; }

	/**
	 * @brief Split the set into two sets according to the marked elements (the mid).
	 * The first set name remains the same.
	 *
	 * @param s The set index.
	 * @return The new set index.
	 */
	size_t split(const size_t s) {
		SetBounds& s_bounds{bounds_[s]};
		if (s_bounds.mid == s_bounds.end) {
			// If no elements were marked, move the mid to the end (no split needed).
			s_bounds.mid = s_bounds.first;
		}
		if (s_bounds.mid == s_bounds.first) {
			// If all or no elements were marked, there is no need to split the set.
			return no_split;
		}
		// Split the set according to the mid.
		const SetBounds marked{.first = s_bounds.first, .mid = s_bounds.first, .end = s_bounds.mid};
		s_bounds.first = s_bounds.mid;
		bounds_[num_of_sets] = marked;
		for (size_t l = marked.first; l < marked.end; ++l) { info_[elems_[l]].set = num_of_sets; }
		return num_of_sets++;
	}
};

/**
 * @brief Coarsest partition of the states of @p aut that separates the final states from the others and in which the
 *  states of a block have, over every symbol, a transition to the same block or none.
 *
 * Hopcroft's algorithm with every splitter queued initially, which is correct on partial transition functions. On a
 *  deterministic @p aut, the partition is the bisimulation equivalence.
 * @pre Every symbol post of @p aut has at most one target, and @p aut has a transition.
 */
RefinablePartition<State> refine_by_hopcroft(const Nfa& aut) {
	// Initialize equivalence classes. The initial partition is {Q}.
	RefinablePartition<State> brp(aut.num_of_states());
	// Initialize splitters. A splitter is a set of transitions
	// over a common symbol incoming to an equivalence class. Initially,
	// the partition has m splitters, where m is the alphabet size.
	RefinablePartition<size_t> trp(aut.delta);

	// Initialize a CSR index of incoming transitions for each state. Transitions
	// are represented only by their indices in the (flattened) delta.
	std::vector<size_t> incoming_trans_offsets(brp.size() + 1, 0);
	for (const auto& trans : aut.delta.transitions()) { ++incoming_trans_offsets[trans.target + 1]; }
	std::partial_sum(incoming_trans_offsets.begin(), incoming_trans_offsets.end(), incoming_trans_offsets.begin());
	std::vector<size_t> incoming_trans_idxs(trp.size());
	// Initialize mapping from transition index to its source state.
	std::vector<State> trans_source_map(trp.size());
	{
		std::vector<size_t> fill_cursors{incoming_trans_offsets.begin(), std::prev(incoming_trans_offsets.end())};
		size_t trans_idx = 0;
		for (const auto& trans : aut.delta.transitions()) {
			trans_source_map[trans_idx] = trans.source;
			incoming_trans_idxs[fill_cursors[trans.target]++] = trans_idx;
			++trans_idx;
		}
	}

	// Worklists for the Hopcroft algorithm.
	std::stack<size_t> unready_splitters; // Splitters that will be used in the backpropagation.
	std::stack<size_t> touched_blocks; // Blocks (equivalence classes) touched during backpropagation.
	std::stack<size_t>
		touched_splitters; // Splitters touched (in the split_block function) as a result of backpropagation.

	/**
	 * @brief Split the block (equivalence class) according to the marked states.
	 *
	 * @param b The block index.
	 */
	auto split_block = [&](const size_t b) {
		// touched_splitters has been moved to a higher scope to avoid multiple constructions/destructions.
		MATA_ASSERT(touched_splitters.empty());
		size_t b_prime = brp.split(b); // One block will keep the old name 'b'.
		if (b_prime == RefinablePartition<size_t>::no_split) {
			// All or no states in the block were marked (touched) during the backpropagation.
			return;
		}
		// According to the Hopcroft's algorithm, it is sufficient to work only with the smaller block.
		if (brp.size_of_set(b) < brp.size_of_set(b_prime)) { b_prime = b; }
		// Split the transitions of the splitters according to the new partitioning.
		// Transitions in one splitter must have the same symbol and go to the same block.
		for (State q = brp.get_first(b_prime); q != RefinablePartition<State>::no_more_elements; q = brp.get_next(q)) {
			for (size_t i = incoming_trans_offsets[q]; i < incoming_trans_offsets[q + 1]; ++i) {
				const size_t trans_index = incoming_trans_idxs[i];
				if (const size_t splitter_idx = trp.set_of(trans_index); trp.has_no_marks(splitter_idx)) {
					touched_splitters.push(splitter_idx);
				}
				// Mark the transition in the splitter and move it to the first half of the set.
				trp.mark(trans_index);
			}
		}
		// Refine all splitters where some transitions were marked.
		while (!touched_splitters.empty()) {
			const size_t splitter_idx = touched_splitters.top();
			touched_splitters.pop();
			if (const size_t splitter_pime = trp.split(splitter_idx);
				splitter_pime != RefinablePartition<size_t>::no_split) {
				// Use the new splitter for further refinement of the equivalence classes.
				unready_splitters.push(splitter_pime);
			}
		}
	};

	// Use all splitters for the initial refinement.
	for (size_t splitter_idx = 0; splitter_idx < trp.num_of_sets; ++splitter_idx) {
		unready_splitters.push(splitter_idx);
	}

	// In the first refinement, we split the equivalence classes according to the final states.
	for (const State q : aut.final) { brp.mark(q); }
	split_block(0);

	// Main loop of the Hopcroft's algorithm.
	while (!unready_splitters.empty()) {
		const size_t splitter_idx = unready_splitters.top();
		unready_splitters.pop();
		// Backpropagation.
		// Fire back all transitions of the splitter. (Transitions over the same
		// symbol that go to the same block.) Mark the source states of these transitions.
		for (size_t trans_index = trp.get_first(splitter_idx);
			 trans_index != RefinablePartition<size_t>::no_more_elements; trans_index = trp.get_next(trans_index)) {
			const State q = trans_source_map[trans_index];
			if (const size_t b_prime = brp.set_of(q); brp.has_no_marks(b_prime)) { touched_blocks.push(b_prime); }
			brp.mark(q);
		}
		// Try to split the blocks touched during the backpropagation.
		// The block will be split only if some states (not all) were touched (marked).
		while (!touched_blocks.empty()) {
			const size_t b = touched_blocks.top();
			touched_blocks.pop();
			split_block(b);
		}
	}
	return brp;
}

} // namespace

namespace mata::simulation {
namespace {

/// Above this size, limit bit-row simulation to sparse inputs to bound its quadratic cost.
constexpr size_t BIT_ROW_SIMULATION_MAX_STATES{256};
/// Bound sparse simulation to 2 MiB of simulator rows instead of excluding large, low-degree automata by state count.
constexpr size_t BIT_ROW_SIMULATION_MAX_SPARSE_WORDS{size_t{1} << 18};
constexpr size_t BIT_ROW_SIMULATION_SPARSE_DEGREE{4};
/// bit_row_fw_direct_simulation() keeps a row of a-predecessors for every symbol and state when the rows take at most
///  this many words, or are at most BIT_ROW_SIMULATION_DENSE_ROWS_PER_TARGET times as many as the a-targets.
constexpr size_t BIT_ROW_SIMULATION_DENSE_WORDS{size_t{1} << 15};
/// See BIT_ROW_SIMULATION_DENSE_WORDS.
constexpr size_t BIT_ROW_SIMULATION_DENSE_ROWS_PER_TARGET{4};

/// The states in an order in which most states follow the targets of their transitions: the reverse finishing order of
///  a depth-first search over @p predecessors that starts from @p roots, which contain every state.
std::vector<State>
	order_targets_first(const std::vector<std::vector<State>>& predecessors, const std::vector<State>& roots) {
	std::vector<State> order(roots.size());
	auto first{order.end()};
	std::vector<bool> is_visited(roots.size(), false);
	std::vector<std::pair<State, size_t>> stack; // A state and the index of its next predecessor.
	for (const State root : roots) {
		if (is_visited[root]) { continue; }
		is_visited[root] = true;
		stack.emplace_back(root, 0);
		while (!stack.empty()) {
			auto& [state, next] = stack.back();
			if (next == predecessors[state].size()) {
				*--first = state;
				stack.pop_back();
				continue;
			}
			const State predecessor{predecessors[state][next++]};
			if (!is_visited[predecessor]) {
				is_visited[predecessor] = true;
				stack.emplace_back(predecessor, 0);
			}
		}
	}
	return order;
}

} // namespace

/**
 * @brief The forward direct simulation of @p aut, as compute_fw_direct_simulation() computes it.
 *
 * The greatest fixpoint on a row of bit words per state, refining the whole row of a state at once: q can match
 *  the transition p -a-> t only if q is an a-predecessor of a state that simulates t.
 *  For NFTs the initial relation also requires matching levels; refinement only removes pairs.
 */
BitRowRelation bit_row_fw_direct_simulation(const Automaton& aut, const std::span<const Level> levels) {
	const size_t num_of_states{aut.num_of_states()};
	const size_t num_of_words{(num_of_states + 63) / 64};
	// The row @p index of a bit matrix with num_of_words words per row.
	const auto row_of = [num_of_words](auto& matrix, const size_t index) {
		return std::span{matrix}.subspan(index * num_of_words, num_of_words);
	};
	const auto set_bit = [](const std::span<std::uint64_t> row, const size_t q) {
		row[q / 64] |= std::uint64_t{1} << (q % 64);
	};
	std::vector<Symbol> symbols;
	for (State q{0}; q < num_of_states; ++q) {
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			// A symbol post without targets is no transition: it neither needs a match nor matches one.
			if (!symbol_post.empty()) { symbols.push_back(symbol_post.symbol); }
		}
	}
	std::ranges::sort(symbols);
	symbols.erase(std::ranges::unique(symbols).begin(), symbols.end());
	const auto index_of = [&](const Symbol symbol) {
		return static_cast<size_t>(std::ranges::lower_bound(symbols, symbol) - symbols.begin());
	};
	// The states with a transition to each state.
	std::vector<std::vector<State>> predecessors(num_of_states);
	// The index of the symbol of each non-empty symbol post of each state.
	std::vector<std::vector<size_t>> symbol_indices(num_of_states);
	// The row index_of(a) holds the states with a transition over a.
	std::vector<std::uint64_t> with_symbol(symbols.size() * num_of_words, 0);
	// The row index_of(a) holds the states with a transition over a to them.
	std::vector<std::uint64_t> a_targets(symbols.size() * num_of_words, 0);
	for (State q{0}; q < num_of_states; ++q) {
		symbol_indices[q].reserve(aut.delta[q].size());
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			if (symbol_post.empty()) { continue; }
			const size_t symbol_index{index_of(symbol_post.symbol)};
			symbol_indices[q].push_back(symbol_index);
			set_bit(row_of(with_symbol, symbol_index), q);
			for (const State target : symbol_post.targets) {
				set_bit(row_of(a_targets, symbol_index), target);
				predecessors[target].push_back(q);
			}
		}
	}
	// The states by the length of their shortest accepted word. The states without an accepted word come last.
	constexpr State no_length{std::numeric_limits<State>::max()};
	std::vector<State> shortest_lengths(num_of_states, no_length);
	std::vector<State> by_length;
	by_length.reserve(num_of_states);
	for (const State q : aut.final) {
		shortest_lengths[q] = 0;
		by_length.push_back(q);
	}
	for (size_t next{0}; next < by_length.size(); ++next) {
		const State target{by_length[next]};
		for (const State source : predecessors[target]) {
			if (shortest_lengths[source] != no_length) { continue; }
			shortest_lengths[source] = shortest_lengths[target] + 1;
			by_length.push_back(source);
		}
	}
	for (State q{0}; q < num_of_states; ++q) {
		if (shortest_lengths[q] == no_length) { by_length.push_back(q); }
	}
	// The row p holds the states q that simulate p. It starts with the states that have a transition over every symbol
	//  p has one over and whose shortest accepted word is not longer than that of p, so they are final if p is. The
	//  refinement would remove the others anyway, at the cost of matching every target against all states.
	std::vector<std::uint64_t> simulators(num_of_states * num_of_words, 0);
	// A zero version marks a reflexive-only row: it never changes again.
	std::vector<std::uint32_t> simulators_version(num_of_states, 1);
	const auto has_other_simulator = [](const std::span<const std::uint64_t> row, const State p) {
		const size_t self_word{p / 64};
		const std::uint64_t self_bit{std::uint64_t{1} << (p % 64)};
		for (size_t w{0}; w < row.size(); ++w) {
			if (row[w] != (w == self_word ? self_bit : 0)) { return true; }
		}
		return false;
	};
	std::vector<size_t> level_rows;
	std::vector<std::uint64_t> level_states;
	if (!levels.empty()) {
		std::map<Level, size_t> indices;
		level_rows.reserve(num_of_states);
		for (const Level level : levels.first(num_of_states)) {
			level_rows.push_back(indices.try_emplace(level, indices.size()).first->second);
		}
		level_states.resize(indices.size() * num_of_words, 0);
		for (State q{0}; q < num_of_states; ++q) { set_bit(row_of(level_states, level_rows[q]), q); }
	}
	std::vector<std::uint64_t> not_longer(num_of_words, 0);
	auto next_longer{by_length.cbegin()};
	for (const State p : by_length) {
		for (; next_longer != by_length.cend() && shortest_lengths[*next_longer] <= shortest_lengths[p];
			 ++next_longer) {
			set_bit(not_longer, *next_longer);
		}
		const auto row{row_of(simulators, p)};
		std::ranges::copy(not_longer, row.begin());
		if (!level_rows.empty()) {
			const auto same_level{row_of(std::as_const(level_states), level_rows[p])};
			for (size_t word{0}; word < num_of_words; ++word) { row[word] &= same_level[word]; }
		}
		for (const size_t symbol_index : symbol_indices[p]) {
			const auto with_this_symbol{row_of(std::as_const(with_symbol), symbol_index)};
			for (size_t word{0}; word < num_of_words; ++word) { row[word] &= with_this_symbol[word]; }
		}
		if (!has_other_simulator(row, p)) { simulators_version[p] = 0; }
	}

	// Rows of a-predecessors for every symbol and state are indexed directly, but a large alphabet makes them huge.
	//  Unless they are few (see BIT_ROW_SIMULATION_DENSE_WORDS), only the a-targets get a row, at most one per
	//  transition.
	size_t num_of_target_rows{0};
	for (const std::uint64_t word : a_targets) { num_of_target_rows += static_cast<size_t>(std::popcount(word)); }
	// Fills the a-predecessor rows and refines the simulators to the greatest fixpoint. @p a_predecessors_row_index
	//  gives the row of the a-predecessors of the state at the bit `bit` of the word `word` of the row `symbol_row` of
	//  a_targets; it is a template parameter, so the dense rows do not pay for the sparse ones in the innermost loop.
	const auto refine = [&](const auto a_predecessors_row_index, const size_t num_of_rows) {
		std::vector<std::uint64_t> a_predecessors(num_of_rows * num_of_words, 0);
		for (State q{0}; q < num_of_states; ++q) {
			auto symbol_index{symbol_indices[q].begin()};
			for (const SymbolPost& symbol_post : aut.delta[q]) {
				if (symbol_post.empty()) { continue; }
				const size_t symbol_row{*symbol_index++};
				for (const State target : symbol_post.targets) {
					const size_t index{a_predecessors_row_index(symbol_row, target / 64, target % 64)};
					set_bit(row_of(a_predecessors, index), q);
				}
			}
		}
		// Index nonzero words of sparse predecessor rows. A full row uses the contiguous OR instead.
		std::vector<size_t> predecessor_word_begin(num_of_rows + 1, 0);
		std::vector<State> predecessor_words;
		if (num_of_words > 1) {
			predecessor_words.reserve(num_of_target_rows);
			for (size_t index{0}; index < num_of_rows; ++index) {
				const size_t begin{predecessor_words.size()};
				const auto predecessors_row{row_of(std::as_const(a_predecessors), index)};
				for (size_t w{0}; w < num_of_words; ++w) {
					if (predecessors_row[w] != 0) { predecessor_words.push_back(static_cast<State>(w)); }
				}
				if (predecessor_words.size() - begin == num_of_words) { predecessor_words.resize(begin); }
				predecessor_word_begin[index + 1] = predecessor_words.size();
			}
		}

		// Only the row of a state whose successor lost a simulator can lose a simulator, so only those are rechecked.
		//  Rows of targets settle before the rows that depend on them, which are then rechecked less often. The queue
		//  is a ring: it never holds a state twice.
		std::vector<State> to_check{order_targets_first(predecessors, by_length)};
		size_t first_to_check{0};
		size_t num_to_check{num_of_states};
		std::vector<bool> is_to_check(num_of_states, true);
		std::vector<std::uint64_t> row(num_of_words);
		// The row of an a-target t holds the a-predecessors of the simulators of t, computed when the simulators of t
		//  had the version in matching_version: states sharing an a-successor reuse it until t loses a simulator.
		std::vector<std::uint64_t> matching_rows(num_of_rows * num_of_words);
		std::vector<std::uint32_t> matching_version(num_of_rows, 0);
		while (num_to_check != 0) {
			const State p{to_check[first_to_check]};
			first_to_check = first_to_check + 1 == num_of_states ? 0 : first_to_check + 1;
			--num_to_check;
			is_to_check[p] = false;
			if (simulators_version[p] == 0) { continue; }
			const auto p_row{row_of(simulators, p)};
			std::ranges::copy(p_row, row.begin());
			auto symbol_index{symbol_indices[p].begin()};
			for (const SymbolPost& symbol_post : aut.delta[p]) {
				if (symbol_post.empty()) { continue; }
				const size_t symbol_row{*symbol_index++};
				const auto a_targets_row{row_of(std::as_const(a_targets), symbol_row)};
				for (const State target : symbol_post.targets) {
					const size_t target_index{a_predecessors_row_index(symbol_row, target / 64, target % 64)};
					const std::uint32_t target_version{simulators_version[target]};
					const auto matching{row_of(target_version == 0 ? a_predecessors : matching_rows, target_index)};
					if (target_version != 0 && matching_version[target_index] != target_version) {
						matching_version[target_index] = target_version;
						const auto target_row{row_of(std::as_const(simulators), target)};
						std::ranges::fill(matching, 0);
						for (size_t word{0}; word < num_of_words; ++word) {
							// Only the simulators of the target that are a-targets have a-predecessors.
							for (std::uint64_t bits{target_row[word] & a_targets_row[word]}; bits != 0;
								 bits &= bits - 1) {
								const size_t index{a_predecessors_row_index(
									symbol_row, word, static_cast<size_t>(std::countr_zero(bits))
								)};
								const auto a_predecessors_row{row_of(std::as_const(a_predecessors), index)};
								if (const size_t begin{predecessor_word_begin[index]},
									end{predecessor_word_begin[index + 1]};
									begin != end) {
									for (size_t i{begin}; i < end; ++i) {
										const State w{predecessor_words[i]};
										matching[w] |= a_predecessors_row[w];
									}
									continue;
								}
								for (size_t w{0}; w < num_of_words; ++w) { matching[w] |= a_predecessors_row[w]; }
							}
						}
					}
					for (size_t w{0}; w < num_of_words; ++w) { row[w] &= matching[w]; }
				}
			}
			if (!std::ranges::equal(row, p_row)) {
				std::ranges::copy(row, p_row.begin());
				simulators_version[p] = has_other_simulator(row, p) ? simulators_version[p] + 1 : 0;
				for (const State predecessor : predecessors[p]) {
					if (simulators_version[predecessor] != 0 && !is_to_check[predecessor]) {
						is_to_check[predecessor] = true;
						const size_t end{first_to_check + num_to_check++};
						to_check[end < num_of_states ? end : end - num_of_states] = predecessor;
					}
				}
			}
		}
	};
	if (const size_t num_of_dense_rows{symbols.size() * num_of_states};
		num_of_dense_rows * num_of_words <= BIT_ROW_SIMULATION_DENSE_WORDS ||
		num_of_dense_rows <= BIT_ROW_SIMULATION_DENSE_ROWS_PER_TARGET * num_of_target_rows) {
		refine(
			[num_of_states](const size_t symbol_row, const size_t word, const size_t bit) {
				return (symbol_row * num_of_states) + (word * 64) + bit;
			},
			num_of_dense_rows
		);
	} else {
		// The rows of the states in the word w of the row index_of(a) of a_targets start at
		//  first_row[index_of(a) * num_of_words + w], in the order of the states.
		std::vector<size_t> first_row(a_targets.size());
		// Only set bits are queried. Cache their ranks once instead of counting lower bits on every refinement.
		const auto ranks{std::make_unique_for_overwrite<std::uint8_t[]>(a_targets.size() * 64)};
		for (size_t word{0}, row{0}; word < a_targets.size(); ++word) {
			first_row[word] = row;
			for (std::uint64_t bits{a_targets[word]}; bits != 0; bits &= bits - 1) {
				ranks[word * 64 + static_cast<size_t>(std::countr_zero(bits))] =
					static_cast<std::uint8_t>(row++ - first_row[word]);
			}
		}
		refine(
			[&](const size_t symbol_row, const size_t word, const size_t bit) {
				const size_t symbol_word{(symbol_row * num_of_words) + word};
				return first_row[symbol_word] + ranks[symbol_word * 64 + bit];
			},
			num_of_target_rows
		);
	}

	return BitRowRelation{num_of_states, std::move(simulators)};
}

/// A small transition alphabet gives the rows few states to prune from. Above BIT_ROW_SIMULATION_MAX_SPARSE_WORDS, they
///  then lose to the simulation engine on some automata of z3-noodler with 4 symbols, up to 5x.
constexpr size_t BIT_ROW_SIMULATION_MIN_DENSE_SYMBOLS{12};
/// A wide transition alphabet costs one with_symbol AND per state and distinct symbol; measured winners top
///  out at 46k symbol words (german-protocol) and the measured losers have fewer than 12 symbols.
constexpr size_t BIT_ROW_SIMULATION_MAX_DENSE_SYMBOL_WORDS{size_t{1} << 16};
/// Word budgets of the dense dispatch, see BIT_ROW_SIMULATION_MAX_DENSE_SYMBOL_WORDS.
constexpr size_t BIT_ROW_SIMULATION_MAX_DENSE_WORDS{size_t{1} << 20};
constexpr size_t BIT_ROW_SIMULATION_MAX_DENSE_TRANSITION_WORDS{size_t{1} << 24};

/// Is bit_row_fw_direct_simulation() expected to be faster than the simulation engine on @p aut?
bool computes_bit_row_simulation(const Automaton& aut) {
	const size_t num_of_states{aut.num_of_states()};
	const size_t words_per_row{(num_of_states + 63) / 64};
	const size_t num_of_transitions{aut.delta.num_of_transitions()};
	if (num_of_states <= BIT_ROW_SIMULATION_MAX_STATES ||
		(num_of_states * words_per_row <= BIT_ROW_SIMULATION_MAX_SPARSE_WORDS &&
		 num_of_transitions <= BIT_ROW_SIMULATION_SPARSE_DEGREE * num_of_states)) {
		return true;
	}
	// Beyond the sparse budgets, the dense rows still win when their cost stays bounded: the with_symbol AND
	// of every state over every distinct symbol, and the match ANDs of every transition (str_replace_all205,
	// all_all); a small alphabet needs small rows as well (see BIT_ROW_SIMULATION_MIN_DENSE_SYMBOLS).
	const size_t num_of_symbols{aut.delta.get_used_symbols_vec().size()};
	if (num_of_symbols < BIT_ROW_SIMULATION_MIN_DENSE_SYMBOLS &&
		num_of_states * words_per_row > BIT_ROW_SIMULATION_MAX_SPARSE_WORDS) {
		return false;
	}
	return num_of_states * words_per_row <= BIT_ROW_SIMULATION_MAX_DENSE_WORDS &&
		   num_of_symbols * words_per_row <= BIT_ROW_SIMULATION_MAX_DENSE_SYMBOL_WORDS &&
		   num_of_transitions * words_per_row <= BIT_ROW_SIMULATION_MAX_DENSE_TRANSITION_WORDS;
}

} // namespace mata::simulation

namespace {

/// Every symbol post has exactly one target, and there is at least one transition.
bool has_one_target_posts(const Nfa& aut) {
	bool has_transition{false};
	for (State q{0}, num_of_states{static_cast<State>(aut.num_of_states())}; q < num_of_states; ++q) {
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			if (symbol_post.targets.size() != 1) { return false; }
			has_transition = true;
		}
	}
	return has_transition;
}

/**
 * @brief Quotient of @p aut by the bisimulation, with the classes numbered in the order of their smallest states.
 *
 * When every symbol post has one target, mutual forward simulation is bisimulation, and no target of a symbol post
 *  is subsumed by another, so this is exactly the result of the quotient by the simulation.
 * @pre has_one_target_posts(aut)
 */
Nfa quotient_by_bisimulation(const Nfa& aut, StateRenaming& state_renaming) {
	const RefinablePartition<State> brp{refine_by_hopcroft(aut)};
	const size_t num_of_states{aut.num_of_states()};
	std::vector<State> reduced_of_block(brp.num_of_sets, Limits::max_state);
	std::vector<State> reduced(num_of_states);
	Nfa result;
	for (State q{0}; q < num_of_states; ++q) {
		State& reduced_q{reduced_of_block[brp.set_of(q)]};
		if (reduced_q == Limits::max_state) { reduced_q = result.add_state(); }
		reduced[q] = reduced_q;
	}

	std::vector<bool> is_built(brp.num_of_sets, false);
	state_renaming.clear();
	state_renaming.reserve(num_of_states);
	for (State q{0}; q < num_of_states; ++q) {
		const State reduced_q{reduced[q]};
		state_renaming[q] = reduced_q;
		if (aut.initial[q]) { result.initial.insert(reduced_q); }
		if (is_built[reduced_q]) { continue; }
		is_built[reduced_q] = true;
		if (aut.final[q]) { result.final.insert(reduced_q); }
		const StatePost& q_post{aut.delta[q]};
		StatePost& reduced_post{result.delta.mutable_state_post(reduced_q)};
		reduced_post.reserve(q_post.size());
		for (const SymbolPost& symbol_post : q_post) {
			reduced_post.push_back(SymbolPost{symbol_post.symbol, reduced[*symbol_post.targets.begin()]});
		}
	}
	return result;
}

[[noreturn]] void throw_nondeterministic_hopcroft_input() {
	throw std::invalid_argument(
		"mata::nfa::algorithms::minimize_hopcroft() requires a deterministic automaton; the refinement keeps "
		"one target per symbol post, so a nondeterministic input yields a different language. Call "
		"minimize_hopcroft_nondet(), use minimize() with algorithm=\"auto\" or \"hopcroft_nondet\", or "
		"determinize() and trim() the automaton first."
	);
}
} // namespace

Nfa mata::nfa::algorithms::minimize_hopcroft(const Nfa& dfa_trimmed) {
	if (dfa_trimmed.delta.empty()) {
		// There is no symbol post to refine, so the language follows from the initial and final states only. A
		//  transition-free automaton without an initial state is still accepted as the empty language, but
		//  several initial states are nondeterministic and would be returned unminimized.
		if (dfa_trimmed.initial.size() > 1) { throw_nondeterministic_hopcroft_input(); }
		return Nfa{dfa_trimmed};
	}
	if (!dfa_trimmed.is_deterministic()) { throw_nondeterministic_hopcroft_input(); }
	// Only minimality, not the language, depends on the input being trimmed. Trim the automaton first for a
	//  minimal result; trimming is deliberately not checked, because it only costs minimality, not the language.

	const RefinablePartition<State> brp{refine_by_hopcroft(dfa_trimmed)};

	// Construct the minimized automaton using equivalence classes (BRP).
	MATA_ASSERT(dfa_trimmed.initial.size() == 1);
	Nfa result(brp.num_of_sets, {static_cast<State>(brp.set_of(*dfa_trimmed.initial.begin()))}, {});
	for (State block_idx = 0; block_idx < brp.num_of_sets; ++block_idx) {
		const State q = brp.get_first(block_idx);
		if (dfa_trimmed.final.contains(q)) { result.final.insert(block_idx); }
		StatePost& mut_state_post = result.delta.mutable_state_post(block_idx);
		for (const SymbolPost& symbol_post : dfa_trimmed.delta[q]) {
			MATA_ASSERT(symbol_post.targets.size() == 1);
			const auto target{static_cast<State>(brp.set_of(*symbol_post.targets.begin()))};
			mut_state_post.push_back(SymbolPost{symbol_post.symbol, target});
		}
	}

	return result;
}

Nfa mata::nfa::product(
	const Nfa& lhs,
	const Nfa& rhs,
	const ProductFinalStateCondition final_condition,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* prod_map
) {
	std::function<bool(const State, const State)> is_product_state_final_func;
	if (final_condition == ProductFinalStateCondition::Or) {
		if (lhs.initial.empty() || lhs.final.empty()) { return rhs; }
		if (rhs.initial.empty() || rhs.final.empty()) { return lhs; }
		is_product_state_final_func = [&](const State lhs_state, const State rhs_state) {
			return lhs.final.contains(lhs_state) || rhs.final.contains(rhs_state);
		};
	} else if (final_condition == ProductFinalStateCondition::And) {
		if (lhs.initial.empty() || lhs.final.empty()) { return Nfa{}; }
		if (rhs.initial.empty() || rhs.final.empty()) { return Nfa{}; }
		is_product_state_final_func = [&](const State lhs_state, const State rhs_state) {
			return lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state);
		};
	} else {
		throw std::runtime_error(std::string{__func__} + " received an unknown value of the \"final_condition\"");
	}

	return algorithms::product(lhs, rhs, is_product_state_final_func, first_epsilon, prod_map);
}

Nfa mata::nfa::intersection(
	const Nfa& lhs,
	const Nfa& rhs,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* prod_map
) {
	return product(lhs, rhs, ProductFinalStateCondition::And, first_epsilon, prod_map);
}

Nfa mata::nfa::union_nondet(const Nfa& lhs, const Nfa& rhs) {
	Nfa result{lhs};
	result.unite_nondet_with(rhs);
	return result;
}

Nfa mata::nfa::union_det_complete(const Nfa& lhs, const Nfa& rhs) {
	if (!lhs.is_deterministic() || !rhs.is_deterministic()) {
		throw std::invalid_argument{"union_det_complete requires deterministic automata."};
	}
	if (!lhs.is_complete() || !rhs.is_complete()) {
		throw std::invalid_argument{"union_det_complete requires complete automata."};
	}
	return product(lhs, rhs, ProductFinalStateCondition::Or, EPSILON);
}

Nfa mata::nfa::union_nondet(Nfa&& lhs, const Nfa& rhs) {
	// Aliased operands: snapshot `rhs` before `lhs` is consumed.
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), Nfa{rhs}); }
	Nfa result{std::move(lhs)};
	result.unite_nondet_with(rhs);
	return result;
}

Nfa mata::nfa::union_nondet(Nfa&& lhs, Nfa&& rhs) {
	// Aliased operands: snapshot `rhs` before `lhs` is consumed.
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), Nfa{rhs}); }
	Nfa result{std::move(lhs)};
	result.unite_nondet_with(std::move(rhs));
	return result;
}

namespace {
/// compute_relation() as @p Relation; @p caller names the function in the errors.
template <class Relation>
Relation compute_relation_as(const Nfa& aut, const ParameterMap& params, const std::string& caller) {
	if (!haskey(params, "relation")) {
		throw std::runtime_error(
			caller +
			" requires setting the \"relation\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}
	if (!haskey(params, "direction")) {
		throw std::runtime_error(
			caller +
			" requires setting the \"direction\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	const std::string& relation = params.at("relation");
	if (const std::string& direction = params.at("direction"); "simulation" == relation && direction == "forward") {
		return compute_fw_direct_simulation<Relation>(aut);
	}
	throw std::runtime_error(caller + " received an unknown value of the \"relation\" key: " + relation);
}
} // namespace

Simlib::Util::BinaryRelation mata::nfa::algorithms::compute_relation(const Nfa& aut, const ParameterMap& params) {
	return compute_relation_as<Simlib::Util::BinaryRelation>(aut, params, __func__);
}

Simlib::Util::PartitionRelation
	mata::nfa::algorithms::compute_partition_relation(const Nfa& aut, const ParameterMap& params) {
	return compute_relation_as<Simlib::Util::PartitionRelation>(aut, params, __func__);
}

Nfa mata::nfa::reduce(
	const Nfa& aut,
	StateRenaming* state_renaming,
	const ReductionAlgorithm algorithm,
	const ReductionDirection direction
) {
	Nfa result;
	StateRenaming reduced_state_map;
	switch (algorithm) {
		case ReductionAlgorithm::Simulation:
			result = algorithms::reduce_simulation(aut, reduced_state_map, direction);
			break;
		case ReductionAlgorithm::ResidualAfter:
		case ReductionAlgorithm::ResidualWith:
			// Throw early before any work if state_renaming is requested: residual reduces by prime residuals
			// (double-determinized macrostates), not by equivalence classes, so no original→reduced mapping exists.
			if (state_renaming != nullptr) {
				throw std::runtime_error(
					"mata::nfa::reduce() with residual reduction does not support state_renaming; "
					"the result states are prime residuals, not equivalence classes of input states. "
					"Call reduce() without requesting a state_renaming, or use simulation reduction instead."
				);
			}
			result = algorithms::reduce_residual(
				aut, reduced_state_map, algorithm == ReductionAlgorithm::ResidualAfter ? "after" : "with",
				direction == ReductionDirection::Forward ? "forward" : "backward"
			);
			break;
	}

	if (state_renaming) {
		state_renaming->clear();
		*state_renaming = std::move(reduced_state_map);
	}
	return result;
}

Nfa mata::nfa::reduce(const Nfa& aut, StateRenaming* state_renaming, const ParameterMap& params) {
	if (!haskey(params, "algorithm")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	const std::string& algorithm = params.at("algorithm");
	if ("simulation" == algorithm) {
		const std::string direction{haskey(params, "direction") ? params.at("direction") : "forward"};
		if (direction != "forward" && direction != "backward") {
			throw std::runtime_error(
				std::string{__func__} + " received an unknown value of the \"direction\" key: " + direction
			);
		}
		return reduce(
			aut, state_renaming, ReductionAlgorithm::Simulation,
			direction == "forward" ? ReductionDirection::Forward : ReductionDirection::Backward
		);
	}
	if ("residual" == algorithm) {
		// reduce type either 'after' or 'with' creation of residual automaton
		if (!haskey(params, "type")) {
			throw std::runtime_error(
				std::string{__func__} +
				" requires setting the \"type\" key in the \"params\" argument; "
				"received: " +
				mata::utils::to_string(params)
			);
		}
		// forward or backward canonical residual automaton
		if (!haskey(params, "direction")) {
			throw std::runtime_error(
				std::string{__func__} +
				" requires setting the \"direction\" key in the \"params\" argument; "
				"received: " +
				mata::utils::to_string(params)
			);
		}

		const std::string& residual_direction = params.at("direction");
		if (residual_direction != "forward" && residual_direction != "backward") {
			throw std::runtime_error(
				std::string{__func__} + " received an unknown value of the \"direction\" key: " + residual_direction
			);
		}
		const std::string& residual_type = params.at("type");
		if (residual_type != "after" && residual_type != "with") {
			throw std::runtime_error(
				std::string{__func__} + " received an unknown value of the \"type\" key: " + residual_type
			);
		}
		return reduce(
			aut, state_renaming,
			residual_type == "after" ? ReductionAlgorithm::ResidualAfter : ReductionAlgorithm::ResidualWith,
			residual_direction == "forward" ? ReductionDirection::Forward : ReductionDirection::Backward
		);
	}

	// The result of "sat" and "qbf" is constructed anew, its states do not correspond to the states of the original
	//  automaton.
	Nfa result;
	if ("sat" == algorithm) {
		result = algorithms::reduce_sat(
			aut, haskey(params, "type") ? params.at("type") : "nfa",
			haskey(params, "solver") ? params.at("solver") : "",
			haskey(params, "epsilon") ? params.at("epsilon") : std::string{"letter"}
		);
	} else if ("qbf" == algorithm) {
		if (const std::string type{haskey(params, "type") ? params.at("type") : "nfa"}; type != "nfa") {
			throw std::runtime_error(
				std::string{__func__} + " received an unknown type of automaton for the \"qbf\" algorithm: " + type
			);
		}
		result = algorithms::reduce_qbf(
			aut, haskey(params, "solver") ? params.at("solver") : "",
			haskey(params, "epsilon") ? params.at("epsilon") : std::string{"letter"}
		);
	} else {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the \"algorithm\" key: " + algorithm
		);
	}

	if (state_renaming) { state_renaming->clear(); }
	return result;
}

Nfa mata::nfa::as_dfa(const Nfa& aut) { return aut.is_deterministic() ? aut : determinize(aut); }

Nfa mata::nfa::as_dfa(Nfa&& aut) {
	if (aut.is_deterministic()) { return std::move(aut); }
	return determinize(aut);
}

std::ostream& mata::nfa::operator<<(std::ostream& os, const Nfa& nfa) {
	nfa.print_to_mata(os);
	return os;
}

void mata::nfa::Nfa::fill_alphabet(OnTheFlyAlphabet& alphabet_to_fill) const {
	this->delta.add_symbols_to(alphabet_to_fill);
}

std::shared_ptr<const mata::Alphabet> mata::nfa::Nfa::resolve_alphabet(const Alphabet* const alphabet) const {
	if (alphabet != nullptr) {
		// Non-owning: `alphabet` is borrowed from the caller (e.g., a stack-local object), so wrap it with a
		//  no-op deleter instead of an owning shared_ptr, which would erroneously delete it once this shared_ptr's
		//  refcount reaches zero.
		return {alphabet, [](const Alphabet*) {}};
	}
	if (this->alphabet != nullptr) { return this->alphabet; }
	return {std::make_shared<mata::EnumAlphabet>(EnumAlphabet{delta.get_used_symbols()})};
}

OrdVector<Symbol> mata::nfa::Nfa::get_symbols_to_work_with(const Alphabet* const alphabet) const {
	return mata::nfa::get_symbols_to_work_with(*this, alphabet);
}

mata::OnTheFlyAlphabet mata::nfa::create_alphabet(const std::vector<std::reference_wrapper<const Nfa>>& nfas) {
	mata::OnTheFlyAlphabet alphabet{};
	for (const auto& nfa : nfas) { nfa.get().fill_alphabet(alphabet); }
	return alphabet;
}

mata::OnTheFlyAlphabet mata::nfa::create_alphabet(const std::vector<std::reference_wrapper<Nfa>>& nfas) {
	mata::OnTheFlyAlphabet alphabet{};
	for (const auto& nfa : nfas) { nfa.get().fill_alphabet(alphabet); }
	return alphabet;
}

mata::OnTheFlyAlphabet mata::nfa::create_alphabet(const std::vector<const Nfa*>& nfas) {
	mata::OnTheFlyAlphabet alphabet{};
	for (const Nfa* const nfa : nfas) { nfa->fill_alphabet(alphabet); }
	return alphabet;
}

mata::OnTheFlyAlphabet mata::nfa::create_alphabet(const std::vector<Nfa*>& nfas) {
	mata::OnTheFlyAlphabet alphabet{};
	for (const Nfa* const nfa : nfas) { nfa->fill_alphabet(alphabet); }
	return alphabet;
}

Run mata::nfa::encode_word(const Alphabet* alphabet, const std::vector<std::string>& input) {
	return {.word = alphabet->translate_word(input)};
}

namespace {
/// Distance of a state from which no final state is reachable.
constexpr size_t NO_FINAL_REACHABLE{std::numeric_limits<size_t>::max()};

/// How far every state is from acceptance, which lets the word search skip branches that cannot be accepted.
struct FinalDistances {
	/// The length of a shortest word leading from each state to a final state, or @c NO_FINAL_REACHABLE.
	std::vector<size_t> distances;
	/// Whether each state has a transition to a state from which a final state is reachable.
	std::vector<bool> extendable;
};

FinalDistances get_final_distances(const mata::nfa::Nfa& nfa) {
	const size_t num_of_states{nfa.num_of_states()};
	const auto predecessors{mata::internal::build_predecessor_index(nfa.delta, num_of_states)};

	FinalDistances result{
		.distances = std::vector<size_t>(num_of_states, NO_FINAL_REACHABLE),
		.extendable = std::vector<bool>(num_of_states, false)
	};
	std::deque<mata::nfa::State> queue;
	for (const mata::nfa::State final_state : nfa.final) {
		result.distances[final_state] = 0;
		queue.push_back(final_state);
	}
	while (!queue.empty()) {
		const mata::nfa::State state{queue.front()};
		queue.pop_front();
		for (const mata::nfa::State predecessor : predecessors.predecessors(state)) {
			// Every state reaching a final state is dequeued once, so this marks every extendable state.
			result.extendable[predecessor] = true;
			if (result.distances[predecessor] != NO_FINAL_REACHABLE) { continue; }
			result.distances[predecessor] = result.distances[state] + 1;
			queue.push_back(predecessor);
		}
	}
	return result;
}

/// Collect the state posts of every state of @p macrostate into @p sync_iterator, which then yields the symbols
///  enabled in @p macrostate in an increasing order, each together with the states it leads to.
void sync_macrostate_posts(
	const mata::nfa::Nfa& nfa,
	const mata::nfa::StateSet& macrostate,
	mata::nfa::SynchronizedExistentialSymbolPostIterator& sync_iterator
) {
	sync_iterator.reset(macrostate.size());
	for (const mata::nfa::State state : macrostate) { mata::utils::push_back(sync_iterator, nfa.delta[state]); }
}

/// The search behind @c Nfa::get_words() and @c Nfa::get_words_lazy(). A search node is a macrostate (the set of
///  states reachable by the current word), determinized on the fly, so every word is visited once however many
///  accepting paths spell it, and states from which no final state is reachable are dropped from it. The search
///  is depth-first in lexicographic order over one shared word, with one synchronized iterator per depth.
/// With a @p length_bound, the search visits only the words that can still be completed to an accepted word of at
///  most that length and reports only the accepted words of exactly that length, recording whether it cut off any
///  longer word: a caller raising the bound one by one gets every word in shortlex order and knows when to stop.
class WordSearch {
  public:
	WordSearch(
		const mata::nfa::Nfa& nfa,
		const FinalDistances& final_distances,
		const size_t max_length,
		const std::optional<size_t> length_bound
	)
		: nfa_{nfa},
		  final_distances_{final_distances},
		  max_length_{max_length},
		  length_bound_{length_bound} {}

	/// The next accepted word, or @c nullptr once the search is exhausted. Valid until the next call.
	const mata::Word* next() {
		if (!started_) {
			started_ = true;
			if (keep_live_states(mata::nfa::StateSet(nfa_.initial), 0) && enter()) { return &word_; }
		}
		while (num_of_frames_ > 0) {
			mata::nfa::SynchronizedExistentialSymbolPostIterator& sync_iterator{sync_iterators_[num_of_frames_ - 1]};
			word_.resize(num_of_frames_ - 1);
			if (!sync_iterator.advance()) {
				--num_of_frames_;
				continue;
			}
			if (!keep_live_states(sync_iterator.unify_targets(), num_of_frames_)) { continue; }
			word_.push_back(sync_iterator.get_current_minimum()->symbol);
			if (enter()) { return &word_; }
		}
		return nullptr;
	}

	/// Whether a word longer than the length bound was cut off, so a larger bound can find more words.
	bool cut_off() const { return cut_off_; }

  private:
	/// Keep in @c macrostate_ the states of @p states that can still lead to an accepted word within the length
	///  bound after a word of @p length. Return whether any is left.
	bool keep_live_states(const mata::nfa::StateSet& states, const size_t length) {
		macrostate_.clear();
		for (const mata::nfa::State state : states) {
			const size_t distance{final_distances_.distances[state]};
			if (distance == NO_FINAL_REACHABLE) { continue; }
			if (length_bound_.has_value() && distance > length_bound_.value() - length) {
				cut_off_ = true;
				continue;
			}
			macrostate_.push_back(state);
		}
		return !macrostate_.empty();
	}

	/// Enter the search node of @c word_ and @c macrostate_. Return whether @c word_ is to be reported.
	bool enter() {
		const size_t length{word_.size()};
		if (length < max_length_) {
			if (length_bound_.has_value() && length == length_bound_.value()) {
				// Every successor is longer than the bound; just record whether there is one.
				for (const mata::nfa::State state : macrostate_) {
					if (final_distances_.extendable[state]) { cut_off_ = true; }
				}
			} else {
				// The deque keeps the references of the shallower frames valid while the deeper frames are appended.
				if (sync_iterators_.size() <= num_of_frames_) { sync_iterators_.emplace_back(); }
				sync_macrostate_posts(nfa_, macrostate_, sync_iterators_[num_of_frames_]);
				++num_of_frames_;
			}
		}
		return nfa_.final.intersects_with(macrostate_) &&
			   (!length_bound_.has_value() || length == length_bound_.value());
	}

	const mata::nfa::Nfa& nfa_;
	const FinalDistances& final_distances_;
	const size_t max_length_;
	const std::optional<size_t> length_bound_;
	/// The word of the current search node; one symbol per transition, so its length is the depth of the node.
	mata::Word word_{};
	/// The macrostate of the node being entered.
	mata::nfa::StateSet macrostate_{};
	/// One synchronized iterator per depth, reused across sibling branches; the first @c num_of_frames_ are active.
	std::deque<mata::nfa::SynchronizedExistentialSymbolPostIterator> sync_iterators_{};
	size_t num_of_frames_{0};
	bool started_{false};
	bool cut_off_{false};
};
} // namespace

std::set<mata::Word> mata::nfa::Nfa::get_words(const size_t max_length) const {
	std::set<mata::Word> result;
	const FinalDistances final_distances{get_final_distances(*this)};
	WordSearch search{*this, final_distances, max_length, std::nullopt};
	while (const Word* word{search.next()}) { result.insert(*word); }
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<mata::Word> mata::nfa::Nfa::get_words_lazy(const std::optional<size_t> max_length) const {
	// A plain depth-first search could descend into an infinite branch forever and never yield the words beside it,
	//  so the words are searched by increasing length (iterative deepening), each length in its own bounded search.
	const size_t length_max{max_length.value_or(std::numeric_limits<size_t>::max())};
	const FinalDistances final_distances{get_final_distances(*this)};
	for (size_t length{0};; ++length) {
		WordSearch search{*this, final_distances, length_max, length};
		while (const Word* word{search.next()}) { co_yield *word; }
		if (!search.cut_off() || length >= length_max) { co_return; }
	}
}
MATA_GENERATOR_COROUTINE_END
#endif // MATA_HAS_GENERATOR_SUPPORT

OrdVector<Symbol> mata::nfa::get_symbols_to_work_with(const Nfa& nfa, const mata::Alphabet* const shared_alphabet) {
	return nfa.resolve_alphabet(shared_alphabet)->get_alphabet_symbols();
}

std::optional<mata::Word> Nfa::get_word(const std::optional<Symbol> first_epsilon) const {
	if (initial.empty() || final.empty()) { return std::nullopt; }
	if (initial.intersects_with(final)) { return Word{}; }

	/// Current state state post iterator, its end iterator, and iterator in the current symbol post to target states.
	std::vector<std::tuple<StatePost::const_iterator, StatePost::const_iterator, SmallStateSet::const_iterator>>
		worklist{};
	std::vector<bool> searched(num_of_states(), false);
	bool final_found{};
	for (const State initial_state : initial) {
		if (searched[initial_state]) { continue; }
		searched[initial_state] = true;

		const StatePost& initial_state_post{delta[initial_state]};
		auto initial_symbol_post_it{initial_state_post.cbegin()};
		auto initial_symbol_post_end{initial_state_post.cend()};
		// Initialize the worklist for the given @p initial_state with the first valid transition.
		while (worklist.empty() && initial_symbol_post_it != initial_state_post.cend()) {
			const auto* initial_target_it{initial_symbol_post_it->targets.cbegin()};
			do {
				if (searched[*initial_target_it]) {
					initial_target_it = std::next(initial_target_it);
				} else {
					worklist.emplace_back(initial_symbol_post_it, initial_symbol_post_end, initial_target_it);
					break;
				}
			} while (initial_target_it != initial_symbol_post_it->targets.cend());
			if (initial_target_it == initial_symbol_post_it->targets.cend()) { ++initial_symbol_post_it; }
		}

		// Try to recursively walk through the NFA transitions from the current @p initial_state until a final state is
		//  encountered or all states reachable from @p initial_state are searched without finding any final state.
		while (!worklist.empty()) {
			// Using references to iterators to be able to increment the top-most element in the worklist in place.
			auto& [state_post_it, state_post_end, targets_it]{worklist.back()};
			if (state_post_it != state_post_end) {
				if (targets_it != state_post_it->targets.cend()) {
					if (searched[*targets_it]) {
						targets_it = std::next(targets_it);
						continue;
					}
					if (final.contains(*targets_it)) {
						final_found = true;
						break;
					}
					searched[*targets_it] = true;
					const StatePost& state_post{delta[*targets_it]};
					if (!state_post.empty()) {
						auto new_state_post_it{state_post.cbegin()};
						const auto* new_targets_it{new_state_post_it->cbegin()};
						worklist.emplace_back(new_state_post_it, state_post.cend(), new_targets_it);
					} else {
						targets_it = std::next(targets_it);
					}
				} else { // targets_it == state_post_it->targets.cend().
					++state_post_it;
					if (state_post_it != state_post_end) { targets_it = state_post_it->cbegin(); }
				}
			} else { // state_post_it == state_post_end.
				worklist.pop_back();
				if (!worklist.empty()) {
					auto& [_prev_state_post_it, _prev_state_post_end, prev_targets_it]{worklist.back()};
					prev_targets_it = std::next(prev_targets_it);
				}
			}
		}
		if (final_found) { break; }
	}

	if (!final_found) { return std::nullopt; }
	Word word;
	word.reserve(worklist.size());
	for (const auto& [symbol_post_it, symbol_post_end, _targets_it] : worklist) {
		if (!first_epsilon.has_value() || symbol_post_it->symbol < first_epsilon) {
			word.push_back(symbol_post_it->symbol);
		}
	}
	return word;
}

std::optional<mata::Word> Nfa::get_shortest_word(const std::optional<Symbol> first_epsilon) const {
	if (initial.empty() || final.empty()) { return std::nullopt; }

	// Predecessor state and the symbol used to reach the current state.
	struct Predecessor {
		mata::nfa::State prev;
		mata::Symbol sym;
	};

	// Resulting word
	const size_t num_of_states = this->num_of_states();

	std::deque<mata::nfa::State> worklist;
	std::vector<int> dist(num_of_states, -1);
	std::vector<bool> finalized(num_of_states, false);
	std::vector<Predecessor> pred(num_of_states);

	// Initialize 0-1 BFS from all initial states.
	for (const mata::nfa::State init_state : this->initial) {
		dist[init_state] = 0;
		pred[init_state] = {.prev = init_state, .sym = 0};
		worklist.push_back(init_state);

		if (this->final.contains(init_state)) {
			return mata::Word{}; // empty word accepted
		}
	}

	while (!worklist.empty()) {
		const mata::nfa::State curr_state = worklist.front();
		worklist.pop_front();
		if (finalized[curr_state]) { continue; }
		finalized[curr_state] = true;

		// Finalize rather than return on discovery: an epsilon path can still reach another final state for free.
		if (this->final.contains(curr_state)) {
			mata::Word res;
			for (mata::nfa::State backtrack_state = curr_state; pred[backtrack_state].prev != backtrack_state;
				 backtrack_state = pred[backtrack_state].prev) {
				const Symbol next_symbol = pred[backtrack_state].sym;
				if (!first_epsilon.has_value() || next_symbol < first_epsilon) { res.push_back(next_symbol); }
			}
			std::ranges::reverse(res);
			return res;
		}

		for (const auto& sym_post : this->delta[curr_state]) {
			const mata::Symbol transition_sym = sym_post.symbol;
			const bool is_epsilon{first_epsilon.has_value() && transition_sym >= *first_epsilon};
			const int next_dist{dist[curr_state] + (is_epsilon ? 0 : 1)};
			for (const mata::nfa::State target_state : sym_post.targets) {
				if (finalized[target_state] || (dist[target_state] != -1 && dist[target_state] <= next_dist)) {
					continue;
				}
				dist[target_state] = next_dist;
				pred[target_state] = {.prev = curr_state, .sym = transition_sym};
				if (is_epsilon) {
					worklist.push_front(target_state);
				} else {
					worklist.push_back(target_state);
				}
			}
		}
	}

	return std::nullopt; // language empty
}

std::optional<mata::Word> Nfa::get_word_from_complement(const Alphabet* alphabet) const {
	if (are_disjoint(initial, final)) { return Word{}; }

	// Macrostate i is state i + 1 of the complement; state 0 is the sink.
	utils::InternTable<StateSet> macrostates{};
	Nfa nfa_complete{};
	const State sink_state{nfa_complete.add_state()};
	nfa_complete.final.insert(sink_state);
	const State new_initial{nfa_complete.add_state()};
	nfa_complete.initial.insert(new_initial);
	macrostates.insert(StateSet{initial});
	std::vector<State> worklist{new_initial};

	using Iterator = StatePost::const_iterator;
	SynchronizedExistentialSymbolPostIterator synchronized_iterator{};

	const std::shared_ptr<const Alphabet> resolved_alphabet{resolve_alphabet(alphabet)};
	OrdVector<Symbol> copied_symbols{};
	const utils::OrdVector<Symbol>& symbols{borrow_symbols(*resolved_alphabet, copied_symbols)};
	const auto symbols_end{symbols.end()};
	bool continue_complementation{true};
	while (continue_complementation && !worklist.empty()) {
		const State macrostate{worklist.back()};
		worklist.pop_back();
		// Read before any insertion, which invalidates it.
		const StateSet& curr_state_set{macrostates[macrostate - 1]};

		synchronized_iterator.reset();
		for (const State orig_state : curr_state_set) {
			mata::utils::push_back(synchronized_iterator, delta[orig_state]);
		}
		bool sync_it_advanced{synchronized_iterator.advance()};
		auto symbols_it{symbols.begin()};
		while (sync_it_advanced || symbols_it != symbols_end) {
			if (!sync_it_advanced) {
				MATA_ASSERT(symbols_it != symbols_end);
				// There are no more transitions from the 'orig_states' but there is a symbol from the 'symbols'. Make
				//  the complemented NFA complete by adding a transition to a sink state. We can now return the access
				//  word for the sink state.
				nfa_complete.delta.add(macrostate, *symbols_it, sink_state);
				continue_complementation = false;
				break;
			}
			MATA_ASSERT(sync_it_advanced);
			const std::vector<Iterator>& orig_symbol_posts{synchronized_iterator.get_current()};
			const Symbol symbol_advanced_to{(*orig_symbol_posts.begin())->symbol};
			StateSet orig_targets{synchronized_iterator.unify_targets()};

			if (symbols_it != symbols_end && symbol_advanced_to == *symbols_it) {
				const auto [target, inserted]{macrostates.insert(std::move(orig_targets))};
				const State target_macrostate{target + 1};
				if (inserted) {
					[[maybe_unused]] const State added{nfa_complete.add_state()};
					MATA_ASSERT(added == target_macrostate);
					if (!final.intersects_with(macrostates[target])) {
						nfa_complete.final.insert(target_macrostate);
						continue_complementation = false;
					}
					worklist.push_back(target_macrostate);
				}
				nfa_complete.delta.add(macrostate, symbol_advanced_to, target_macrostate);
				if (!continue_complementation) { break; }
				++symbols_it;
			} else if (symbols_it == symbols_end || symbol_advanced_to < *symbols_it) {
				// The symbol on the transitions is not in the requested alphabet. The symbol does not belong to the
				//  complemented language over the alphabet either way; skip it.
			} else {
				MATA_ASSERT(symbol_advanced_to > *symbols_it);
				// There are more transitions from the 'orig_states', but there is a missing transition over
				//  '*symbols_it'. Make the complemented NFA complete by adding a transition to a sink state. We can now
				//  return the access word for the sink state.
				nfa_complete.delta.add(macrostate, *symbols_it, sink_state);
				continue_complementation = false;
				break;
			}

			sync_it_advanced = synchronized_iterator.advance();
		}
	}
	// Every edge reads a symbol of the requested alphabet; none of them is an epsilon to omit from the witness.
	return nfa_complete.get_word(std::nullopt);
}

namespace {

/**
 * @brief Language difference of two deterministic automata: a scalar kernel of mata::nfa::lang_difference().
 *
 * Every subset is a singleton and the excluded side's implicit sink of its completion is the missing successor, so
 *  no set is hashed: macrostates are keyed on pairs of scalar states. The traversal and the numbering of the
 *  macrostates reproduce lang_difference() exactly (stack worklist, macrostates numbered by the growing delta at
 *  discovery in symbol order), and @p macrostate_discover is called with singleton sets in the same sequence.
 */
Nfa lang_difference_dfa(
	const Nfa& nfa_included,
	const Nfa& nfa_excluded,
	const std::optional<
		std::function<bool(const Nfa&, const Nfa&, const StateSet&, const StateSet&, const State, const Nfa&)>>
		macrostate_discover
) {
	using MacrostateKey = std::pair<State, State>;
	// The implicit sink of the excluded side's completion: no excluded successor over the symbol.
	constexpr State excluded_sink{Limits::max_state};

	Nfa nfa_lang_difference{};
	std::unordered_map<MacrostateKey, State, mata::utils::PairHash<State, State>> macrostate_map{};
	struct Macrostate {
		State included;
		State excluded;
		State macrostate;
	};
	std::vector<Macrostate> worklist{};

	const State included_initial{*nfa_included.initial.begin()};
	const State excluded_initial{*nfa_excluded.initial.begin()};
	const State new_initial{nfa_lang_difference.add_state()};
	nfa_lang_difference.initial.insert(new_initial);
	if (nfa_included.final.contains(included_initial) && !nfa_excluded.final.contains(excluded_initial)) {
		nfa_lang_difference.final.insert(new_initial);
	}
	macrostate_map.emplace(std::make_pair(included_initial, excluded_initial), new_initial);
	worklist.push_back({included_initial, excluded_initial, new_initial});
	if (macrostate_discover.has_value() && !(*macrostate_discover)(
											   nfa_included, nfa_excluded, StateSet{included_initial},
											   StateSet{excluded_initial}, new_initial, nfa_lang_difference
										   )) {
		return nfa_lang_difference;
	}

	while (!worklist.empty()) {
		const auto [included_state, excluded_state, macrostate]{worklist.back()};
		worklist.pop_back();
		const StatePost& included_post{nfa_included.delta[included_state]};
		const StatePost& excluded_post{nfa_excluded.delta[excluded_state]};

		// Both posts are sorted by symbol: a two-pointer walk emits one move per included symbol, to the excluded
		//  successor or to the implicit sink when the excluded side has none.
		auto included_symbol_post{included_post.begin()};
		auto excluded_symbol_post{excluded_post.begin()};
		while (included_symbol_post != included_post.end()) {
			const Symbol symbol{included_symbol_post->symbol};
			while (excluded_symbol_post != excluded_post.end() && excluded_symbol_post->symbol < symbol) {
				++excluded_symbol_post;
			}
			const bool excluded_advances{
				excluded_symbol_post != excluded_post.end() && excluded_symbol_post->symbol == symbol
			};
			const State included_target{included_symbol_post->targets.front()};
			const State excluded_target{excluded_advances ? excluded_symbol_post->targets.front() : excluded_sink};
			const auto [target_macrostate_it, macrostate_inserted]{macrostate_map.emplace(
				std::make_pair(included_target, excluded_target), nfa_lang_difference.num_of_states()
			)};
			const State target_macrostate{target_macrostate_it->second};
			nfa_lang_difference.delta.add(macrostate, symbol, target_macrostate);
			if (macrostate_inserted) {
				if (nfa_included.final.contains(included_target) &&
					(excluded_target == excluded_sink || !nfa_excluded.final.contains(excluded_target))) {
					nfa_lang_difference.final.insert(target_macrostate);
				}
				if (macrostate_discover.has_value() && !(*macrostate_discover)(
														   nfa_included, nfa_excluded, StateSet{included_target},
														   excluded_advances ? StateSet{excluded_target} : StateSet{},
														   target_macrostate, nfa_lang_difference
													   )) {
					return nfa_lang_difference;
				}
				worklist.push_back({included_target, excluded_target, target_macrostate});
			}
			++included_symbol_post;
			if (excluded_advances) { ++excluded_symbol_post; }
		}
	}
	return nfa_lang_difference;
}
} // namespace

Nfa mata::nfa::lang_difference(
	const Nfa& nfa_included,
	const Nfa& nfa_excluded,
	std::optional<
		std::function<bool(const Nfa&, const Nfa&, const StateSet&, const StateSet&, const State, const Nfa&)>>
		macrostate_discover
) {
	if (nfa_included.is_deterministic() && nfa_excluded.is_deterministic()) {
		return lang_difference_dfa(nfa_included, nfa_excluded, macrostate_discover);
	}

	// The subsets of states of either automaton, and their pairs, numbered as the states of the difference.
	utils::InternTable<StateSet> subsets_included{};
	utils::InternTable<StateSet> subsets_excluded{};
	struct PairKeyHash {
		size_t operator()(const uint64_t key) const { return utils::hash_mix(key); }
	};
	utils::InternTable<uint64_t, PairKeyHash> macrostates{};
	const auto pair_key{[](const uint64_t included, const uint64_t excluded) { return (included << 32) | excluded; }};
	std::vector<State> worklist{};

	// '{}' represents a sink state that is always final in the complement.
	constexpr uint32_t excluded_sink{0};
	subsets_excluded.insert(StateSet{});

	Nfa nfa_lang_difference{};
	const State new_initial{nfa_lang_difference.add_state()};
	nfa_lang_difference.initial.insert(new_initial);
	if (nfa_included.final.intersects_with(nfa_included.initial) &&
		!nfa_excluded.final.intersects_with(nfa_excluded.initial)) {
		nfa_lang_difference.final.insert(new_initial);
	}
	const uint32_t initial_included{subsets_included.insert(StateSet{nfa_included.initial}).first};
	const uint32_t initial_excluded{subsets_excluded.insert(StateSet{nfa_excluded.initial}).first};
	macrostates.insert(pair_key(initial_included, initial_excluded));
	worklist.push_back(new_initial);
	if (macrostate_discover.has_value() && !(*macrostate_discover)(
											   nfa_included, nfa_excluded, subsets_included[initial_included],
											   subsets_excluded[initial_excluded], new_initial, nfa_lang_difference
										   )) {
		return nfa_lang_difference;
	}

	using Iterator = StatePost::const_iterator;
	SynchronizedExistentialSymbolPostIterator synchronized_iterator_included{};
	SynchronizedExistentialSymbolPostIterator synchronized_iterator_excluded{};

	while (!worklist.empty()) {
		const State macrostate{worklist.back()};
		worklist.pop_back();
		// Read before any insertion, which invalidates them.
		const StateSet& curr_state_set_included{subsets_included[macrostates[macrostate] >> 32]};
		const StateSet& curr_state_set_excluded{subsets_excluded[macrostates[macrostate] & 0xFF'FF'FF'FFU]};

		synchronized_iterator_included.reset();
		synchronized_iterator_excluded.reset();
		for (const State orig_state : curr_state_set_included) {
			mata::utils::push_back(synchronized_iterator_included, nfa_included.delta[orig_state]);
		}
		for (const State orig_state : curr_state_set_excluded) {
			mata::utils::push_back(synchronized_iterator_excluded, nfa_excluded.delta[orig_state]);
		}
		bool sync_it_included_advanced{synchronized_iterator_included.advance()};
		bool sync_it_excluded_advanced{false};
		while (sync_it_included_advanced) {
			const std::vector<Iterator>& orig_symbol_posts{synchronized_iterator_included.get_current()};
			const Symbol symbol_advanced_to{(*orig_symbol_posts.begin())->symbol};
			StateSet orig_targets_included{synchronized_iterator_included.unify_targets()};
			sync_it_excluded_advanced = synchronized_iterator_excluded.synchronize_with(symbol_advanced_to);
			StateSet orig_targets_excluded{
				sync_it_excluded_advanced ? synchronized_iterator_excluded.unify_targets() : StateSet{}
			};
			const bool final_included_intersects_targets{nfa_included.final.intersects_with(orig_targets_included)};
			const bool final_excluded_intersects_targets{nfa_excluded.final.intersects_with(orig_targets_excluded)};
			const uint32_t included{subsets_included.insert(std::move(orig_targets_included)).first};
			const uint32_t excluded{subsets_excluded.insert(std::move(orig_targets_excluded)).first};
			// A new pair gets the next state, which the transition to it creates.
			const auto [target_macrostate, macrostate_inserted]{macrostates.insert(pair_key(included, excluded))};
			nfa_lang_difference.delta.add(macrostate, symbol_advanced_to, target_macrostate);
			if (macrostate_inserted) {
				// 'sync_it_excluded_advanced' is true iff there is a transition in the excluded NFA over the symbol
				//  'symbol_advanced_to'. If sync_it_excluded_advanced == false, the complement of the excluded NFA will
				//  have a transition over 'symbol_advanced_to' to a "sink state" which is a final state in the
				//  complement, and therefore must always be final in the language difference.
				if (final_included_intersects_targets) {
					if (excluded == excluded_sink ||
						(sync_it_excluded_advanced && !final_excluded_intersects_targets)) {
						nfa_lang_difference.final.insert(target_macrostate);
					}
				}
				if (macrostate_discover.has_value() &&
					!(*macrostate_discover)(
						nfa_included, nfa_excluded, subsets_included[included], subsets_excluded[excluded],
						target_macrostate, nfa_lang_difference
					)) {
					return nfa_lang_difference;
				}

				worklist.push_back(target_macrostate);
			}
			sync_it_included_advanced = synchronized_iterator_included.advance();
		}
	}
	return nfa_lang_difference;
}

std::optional<mata::Word> mata::nfa::get_word_from_lang_difference(const Nfa& nfa_included, const Nfa& nfa_excluded) {
	return lang_difference(
			   nfa_included, nfa_excluded,
			   [](const Nfa& nfa_included, const Nfa& nfa_excluded, const StateSet& macrostate_included_state_set,
				  const StateSet& macrostate_excluded_state_set, const State macrostate,
				  const Nfa& nfa_lang_difference) {
				   (void) nfa_included, (void) nfa_excluded;
				   (void) macrostate_included_state_set, (void) macrostate_excluded_state_set;
				   (void) macrostate;
				   return nfa_lang_difference.final.empty();
			   }
	).get_word();
}

namespace {
template <class Relation>
Nfa quotient_by(
	const Nfa& aut,
	const Relation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const mata::BoolVector* states,
	StateRenaming* state_renaming
);

/// Automata whose simulation costs fewer state-transition pairs are reduced without bisimulation first.
constexpr size_t MIN_BISIMULATION_COST{size_t{1} << 20};
/// Bisimulation is skipped once one symbol post in this many has several targets: on the measured inputs, it merged
///  little beyond identical successors there, while it paid off on mostly deterministic ones.
constexpr size_t MIN_POSTS_PER_NONDETERMINISTIC_POST{20};
/// Transitions per transition and state that bisimulation may read before it gives up.
constexpr size_t BISIMULATION_WORK_FACTOR{8};

/// The quotient of @p aut by @p class_of, whose classes are numbered by their smallest states.
Nfa merge_classes(const Nfa& aut, const std::vector<State>& class_of, const size_t num_of_classes) {
	Nfa merged{num_of_classes};
	std::vector<bool> is_built(num_of_classes, false);
	std::vector<State> targets;
	const size_t min_bitmap_targets{min_class_bitmap_targets(num_of_classes)};
	std::vector<uint64_t> class_bitmap;
	for (State q{0}; q < aut.num_of_states(); ++q) {
		const State merged_q{class_of[q]};
		if (aut.initial[q]) { merged.initial.insert(merged_q); }
		if (is_built[merged_q]) { continue; }
		is_built[merged_q] = true;
		if (aut.final[q]) { merged.final.insert(merged_q); }
		StatePost& merged_post{merged.delta.mutable_state_post(merged_q)};
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			if (symbol_post.targets.size() == 1) {
				merged_post.push_back(SymbolPost{symbol_post.symbol, class_of[symbol_post.targets.front()]});
				continue;
			}
			targets.clear();
			// Dense class IDs are deduplicated in a bounded bitmap instead of sorted; sparse posts keep the old path.
			if (symbol_post.targets.size() >= min_bitmap_targets) {
				map_targets_with_class_bitmap(symbol_post, class_of, num_of_classes, class_bitmap, targets);
			} else {
				for (const State target : symbol_post.targets) { targets.push_back(class_of[target]); }
				std::ranges::sort(targets);
				targets.erase(std::ranges::unique(targets).begin(), targets.end());
			}
			merged_post.push_back(SymbolPost{symbol_post.symbol, std::span<const State>{targets}});
		}
	}
	return merged;
}

/// @p reduce of the quotient of @p aut by @p class_of, classes of simulation equivalent states numbered by their
///  smallest states: the quotient by the simulation of the merged automaton is the quotient of @p aut itself, with the
///  same numbering.
template <class Reduce>
Nfa reduce_merged(
	const Nfa& aut,
	const std::vector<State>& class_of,
	const size_t num_of_classes,
	StateRenaming& state_renaming,
	const Reduce& reduce
) {
	StateRenaming merged_renaming;
	Nfa result{reduce(merge_classes(aut, class_of, num_of_classes), merged_renaming)};
	state_renaming.clear();
	state_renaming.reserve(aut.num_of_states());
	for (State q{0}; q < aut.num_of_states(); ++q) { state_renaming[q] = merged_renaming.at(class_of[q]); }
	return result;
}
} // namespace

Nfa mata::nfa::algorithms::reduce_simulation(
	const Nfa& aut, StateRenaming& state_renaming, const ReductionDirection direction
) {
	// Backward simulation of `aut` is forward simulation of its reversal; both reversals keep the state numbers,
	//  so the renaming of the forward quotient maps the original states as well.
	if (direction == ReductionDirection::Backward) {
		return revert(reduce_simulation(revert(aut), state_renaming, ReductionDirection::Forward));
	}
	const auto simulate = [](const Nfa& nfa, StateRenaming& renaming) {
		std::vector<size_t> quot_proj;
		if (simulation::computes_bit_row_simulation(nfa)) {
			const auto sim_relation{simulation::bit_row_fw_direct_simulation(nfa)};
			sim_relation.get_symmetric_quotient_projection(quot_proj);
			return quotient_by(nfa, sim_relation, quot_proj, nullptr, &renaming);
		}
		if (const auto sim_relation{simulation::pair_fw_direct_simulation(nfa)}; sim_relation.has_value()) {
			sim_relation->get_symmetric_quotient_projection(quot_proj);
			return quotient_by(nfa, *sim_relation, quot_proj, nullptr, &renaming);
		}
		const auto sim_relation = algorithms::compute_partition_relation(
			nfa, ParameterMap{{"relation", "simulation"}, {"direction", "forward"}}
		);
		sim_relation.get_symmetric_quotient_projection(quot_proj);
		return quotient_by_simulation(nfa, sim_relation, quot_proj, nullptr, &renaming);
	};
	const auto reduce_by_simulation = [&](const Nfa& nfa, StateRenaming& renaming) {
		// The simulation engine costs the product of the numbers of states and transitions even when it finds no
		//  pair to merge; Hopcroft's refinement gives the same quotient in O(m log n) here.
		if (has_one_target_posts(nfa)) { return quotient_by_bisimulation(nfa, renaming); }
		// Bisimilar states are simulation equivalent, and the coarsest bisimulation also merges states whose
		//  successors differ up to bisimilar targets, in a few rounds on mostly deterministic automata, such as
		//  unions of regular expressions, whose simulation costs far more.
		const size_t num_of_states{nfa.num_of_states()};
		const size_t num_of_transitions{nfa.delta.num_of_transitions()};
		if (num_of_states * num_of_transitions >= MIN_BISIMULATION_COST) {
			size_t num_of_posts{0};
			size_t num_of_nondeterministic_posts{0};
			for (State q{0}; q < num_of_states; ++q) {
				for (const SymbolPost& symbol_post : nfa.delta[q]) {
					++num_of_posts;
					num_of_nondeterministic_posts += symbol_post.targets.size() > 1 ? size_t{1} : size_t{0};
				}
			}
			if (num_of_nondeterministic_posts * MIN_POSTS_PER_NONDETERMINISTIC_POST < num_of_posts) {
				const internal::Blocks blocks{
					internal::bisimulation(nfa, BISIMULATION_WORK_FACTOR * (num_of_transitions + num_of_states))
				};
				if (!blocks.block_of.empty() && blocks.first_state.size() < num_of_states) {
					return reduce_merged(nfa, blocks.block_of, blocks.first_state.size(), renaming, simulate);
				}
			}
		}
		return simulate(nfa, renaming);
	};

	// The simulation costs the product of the numbers of states and transitions, so the classes of states with
	//  identical successors, often half of an automaton built by a union or a loop, are merged first.
	const std::vector<State> class_of{identical_successor_classes(aut, aut.num_of_states())};
	const size_t num_of_states{aut.num_of_states()};
	const size_t num_of_classes{num_of_states == 0 ? 0 : static_cast<size_t>(std::ranges::max(class_of)) + 1};
	if (num_of_classes == num_of_states) { return reduce_by_simulation(aut, state_renaming); }
	return reduce_merged(aut, class_of, num_of_classes, state_renaming, reduce_by_simulation);
}

Nfa mata::nfa::internal::reduce_bisimulation(Nfa aut) {
	const size_t num_of_states{aut.num_of_states()};
	if (num_of_states == 0) { return aut; }
	const std::vector<State> class_of{algorithms::identical_successor_classes(aut, num_of_states)};
	if (const size_t num_of_classes{static_cast<size_t>(std::ranges::max(class_of)) + 1};
		num_of_classes < num_of_states) {
		aut = merge_classes(aut, class_of, num_of_classes);
	}
	const Blocks blocks{bisimulation(aut)};
	if (blocks.first_state.size() == aut.num_of_states()) { return aut; }
	return merge_classes(aut, blocks.block_of, blocks.first_state.size());
}

namespace {
template <class Relation>
Nfa quotient_by(
	const Nfa& aut,
	const Relation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const mata::BoolVector* states,
	StateRenaming* state_renaming
) {
	const size_t num_of_states = aut.num_of_states();
	const auto is_kept = [&](const State q) { return states == nullptr || (*states)[q]; };

	// Kept representative of each class, indexed by the class's smallest state quot_proj[q], which may itself be
	//  outside of the kept states.
	std::vector<State> representative(num_of_states, Limits::max_state);
	// The reduced state of each kept state.
	std::vector<State> reduced(num_of_states, Limits::max_state);

	Nfa result;
	// The representative of each class, by class.
	std::vector<State> representative_of_class{};
	// Number the classes in the order of their smallest kept states, as reduce_simulation() does on the part alone.
	for (State q = 0; q < num_of_states; ++q) {
		if (!is_kept(q)) { continue; }
		if (State& q_repr = representative[quot_proj[q]]; q_repr == Limits::max_state) {
			q_repr = q;
			reduced[q] = result.add_state();
			representative_of_class.push_back(q);
		} else {
			reduced[q] = reduced[q_repr];
		}
	}
	mata::simulation::UnsimulatedTargets<Relation> unsimulated_targets{
		aut, sim_relation, reduced, representative_of_class
	};
	for (State q = 0; q < num_of_states; ++q) {
		if (!is_kept(q)) { continue; }
		const State q_class_state = reduced[q];

		if (aut.initial[q]) { // if a symmetric class contains initial state, then the whole class should be initial
			result.initial.insert(q_class_state);
		}

		if (representative[quot_proj[q]] ==
			q) { // we process only transitions starting from the representative state, this is enough for simulation
			const StatePost& q_post{aut.delta.state_post(q)};
			// Sized exactly: every symbol post of q gives one symbol post of its class.
			StatePost& q_class_post{result.delta.mutable_state_post(q_class_state)};
			q_class_post.reserve(q_post.size());
			for (const auto& q_trans : q_post) {
				// q_trans.symbol is larger than the symbols added so far, as the state post of q is ordered.
				MATA_ASSERT(q_class_post.empty() || q_class_post.back().symbol < q_trans.symbol);
				q_class_post.push_back(SymbolPost(q_trans.symbol, unsimulated_targets(q_trans.targets)));
			}

			if (aut.final[q]) { // if q is final, then all states in its class are final => we make q_class_state final
				result.final.insert(q_class_state);
			}
		}
	}

	if (state_renaming != nullptr) {
		state_renaming->clear();
		state_renaming->reserve(num_of_states);
		for (State q = 0; q < num_of_states; ++q) {
			if (is_kept(q)) { (*state_renaming)[q] = reduced[q]; }
		}
	}
	return result;
}
} // namespace

Nfa mata::nfa::algorithms::quotient_by_simulation(
	const Nfa& nfa,
	const Simlib::Util::BinaryRelation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const BoolVector* states,
	StateRenaming* state_renaming
) {
	return quotient_by(nfa, sim_relation, quot_proj, states, state_renaming);
}

Nfa mata::nfa::algorithms::quotient_by_simulation(
	const Nfa& nfa,
	const Simlib::Util::PartitionRelation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const BoolVector* states,
	StateRenaming* state_renaming
) {
	return quotient_by(nfa, sim_relation, quot_proj, states, state_renaming);
}

Nfa mata::nfa::algorithms::reduce_residual(
	const Nfa& nfa,
	[[maybe_unused]] StateRenaming& state_renaming,
	const std::string& type,
	const std::string& direction
) {
	Nfa back_determinized = nfa;
	Nfa result;

	if (direction != "forward" && direction != "backward") {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the \"direction\" key: " + direction
		);
	}

	// forward canonical residual automaton is firstly backward determinized and
	// then the residual construction is done forward, for backward residual automaton
	// is it the opposite, so the automaton is reverted once more before and after
	// construction, however the first two reversion negate each other out
	if (direction == "forward") { back_determinized = revert(back_determinized); }
	back_determinized = revert(determinize(back_determinized)); // Backward determinization.

	// state_renaming is passed but not used: residual reduction is checked at the caller (reduce())
	// to reject any state_renaming request before performing any work.

	// two different implementations of the same algorithm, for type "after" the
	// residual automaton and removal of covering states is done after the final
	// determinization if finished, for type "with" this residual construction is
	// done during the last determinization, both types had similar results in
	// effectivity, their output is almost the same expect the transitions, those
	// may slightly differ, but number of states is the same for both types
	if (type == "with") {
		result = reduce_residual_with(back_determinized);
	} else if (type == "after") {
		result = reduce_residual_after(back_determinized);
	} else {
		throw std::runtime_error(std::string{__func__} + " received an unknown value of the \"type\" key: " + type);
	}

	if (direction == "backward") { result = revert(result); }

	result.trim();
	return result;
}

Nfa mata::nfa::algorithms::reduce_residual_with(const Nfa& nfa) {
	Nfa result;

	// assuming all sets targets are non-empty
	std::vector<std::pair<State, StateSet>> worklist;
	std::unordered_map<StateSet, State> subset_map;

	std::vector<ResidualCover> covering_states;
	std::vector<StateSet> covering_indexes; // indexes of covering macrostates
	std::unordered_map<StateSet, State> covered; // map of covered states for transferring new transitions
	Predecessors predecessors{};

	result.clear();
	const StateSet initials_orig = StateSet(nfa.initial);
	const State initial_res = result.add_state();
	result.initial.insert(initial_res);

	if (nfa.final.intersects_with(initials_orig)) { result.final.insert(initial_res); }
	worklist.emplace_back(initial_res, initials_orig);

	(subset_map)[mata::utils::OrdVector<State>(initials_orig)] = initial_res;
	covering_states.emplace_back(initials_orig);
	covering_indexes.emplace_back();

	if (nfa.delta.empty()) { return result; }

	using Iterator = StatePost::const_iterator;
	SynchronizedExistentialSymbolPostIterator synchronized_iterator;

	while (!worklist.empty()) {
		const auto [state_res, states_orig] = std::move(worklist.back());
		worklist.pop_back();
		if (states_orig.empty()) {
			// This should not happen assuming all sets targets are non-empty.
			break;
		}

		// add moves of S to the sync ex iterator
		synchronized_iterator.reset();
		for (const State q : states_orig) { mata::utils::push_back(synchronized_iterator, nfa.delta[q]); }

		while (synchronized_iterator.advance()) {
			bool add = false; // check whether to add transitions

			// extract post from the synchronized_iterator iterator
			const std::vector<Iterator>& moves = synchronized_iterator.get_current();
			const Symbol current_symbol = (*moves.begin())->symbol;
			const StateSet targets = synchronized_iterator.unify_targets(); // new state unify

			auto existing_target_res = subset_map.find(targets); // check if state was already discovered
			State target_res;
			if (existing_target_res != subset_map.end()) { // already visited state
				target_res = existing_target_res->second;
				add = true;
			} else if ((existing_target_res = covered.find(targets)) != covered.end()) {
				target_res = existing_target_res->second;
			} else { // add new state
				target_res = result.add_state();
				covering_states.emplace_back(targets);
				check_covered_and_covering(
					covering_states, covering_indexes, covered, subset_map, target_res, targets, result, predecessors
				);

				// new state is not covered, replace transitions
				if (!covering_states[target_res].is_covered(targets)) {
					subset_map[mata::utils::OrdVector<State>(targets)] = target_res; // add to map

					if (nfa.final.intersects_with(targets)) { // add to final
						result.final.insert(target_res);
					}

					worklist.emplace_back(target_res, targets);
					add = true;

				} else { // new state is covered
					covered[mata::utils::OrdVector<State>(targets)] = target_res;
				}
			}

			if (covered.contains(states_orig)) {
				continue; // skip generating any transitions as the source state was covered right now
			}

			if (add) {
				result.delta.mutable_state_post(state_res).insert(SymbolPost(current_symbol, target_res));
				predecessors.record(state_res, current_symbol, target_res);
			} else {
				for (const State switch_target : covering_indexes[target_res]) {
					predecessors.add(result, state_res, current_symbol, switch_target);
				}
			}
		}
	}

	return result;
}

Nfa mata::nfa::algorithms::reduce_residual_after(const Nfa& nfa) {
	SubsetMap subset_map{};
	Nfa result{determinize(nfa, &subset_map)};

	// Ordered by size from the largest; equal sizes keep the iteration order of the map.
	std::vector<std::pair<const StateSet*, State>> macrostates{};
	macrostates.reserve(subset_map.size());
	for (const auto& [state_set, state] : subset_map) { macrostates.emplace_back(&state_set, state); }
	std::ranges::stable_sort(macrostates, std::ranges::greater{}, [](const auto& macrostate) {
		return macrostate.first->size();
	});

	// Coverage depends only on the macrostates; redirect all transitions in one pass at the end.
	redirect_covered_states(ResidualCoverage{macrostates, nfa.num_of_states()}.run(), result);
	return result;
}
