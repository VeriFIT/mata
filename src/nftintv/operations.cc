/** @file
 * @brief Interval NFT operations. Symbol-blind and query-related ones work on interval posts; other symbol-aware
 *  ones run @c mata::nft on numbered automata or widen exactly.
 */

#include "mata/nftintv/operations.hh"

#include "mata/nftintv/partition.hh"

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/builder.hh"
#include "nftintv-internal.hh"

#include <algorithm>
#include <limits>
#include <numeric>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>

namespace mata::nftintv {

// Defined with the interval NFT reader and writer.
void print_to_mata(const NftIntv& aut, std::ostream& output);

namespace {

/// The numbered form of @p alphabet; an empty one stands for no alphabet.
std::optional<EnumAlphabet>
	numbered_alphabet(const AlphabetPartition& partition, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return std::nullopt; }
	return EnumAlphabet{partition.to_numbers(alphabet)};
}

const Alphabet* alphabet_pointer(const std::optional<EnumAlphabet>& alphabet) {
	return alphabet.has_value() ? &*alphabet : nullptr;
}

/// The alphabet of @c complement(): @p alphabet, or the ordinary intervals @p aut uses.
std::vector<Interval> complement_alphabet(const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return {alphabet.begin(), alphabet.end()}; }
	std::vector<Interval> ordinary{};
	for (const Interval interval : get_used_intervals(aut)) {
		if (interval.lo < DONT_CARE) {
			ordinary.push_back({interval.lo, std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1))});
		}
	}
	return ordinary;
}

/// Builds canonical interval posts without enumerating their symbols. Sources are bucketed in linear time, as in
///  mata::Delta::add(vector<Transition>&&); only the transitions within each source need sorting.
Delta delta_of(const size_t num_of_states, std::vector<IntervalTransition> transitions) {
	Delta result{num_of_states};
	if (transitions.empty()) { return result; }
	std::vector<size_t> bucket_ends(num_of_states + 1, 0);
	for (const IntervalTransition& transition : transitions) { ++bucket_ends[size_t{transition.source} + 1]; }
	std::partial_sum(bucket_ends.begin(), bucket_ends.end(), bucket_ends.begin());
	std::vector<IntervalTransition> by_source(transitions.size(), IntervalTransition{0, {0, 0}, 0});
	for (const IntervalTransition& transition : transitions) {
		by_source[bucket_ends[transition.source]++] = transition;
	}
	transitions.clear();
	transitions.shrink_to_fit();

	internal::PostBuffers buffers{};
	std::vector<internal::LabelledTarget> post_transitions{};
	size_t begin{0};
	for (State source{0}; source < num_of_states; ++source) {
		const size_t end{bucket_ends[source]};
		if (begin == end) { continue; }
		const auto first{by_source.begin() + static_cast<std::ptrdiff_t>(begin)};
		const auto last{by_source.begin() + static_cast<std::ptrdiff_t>(end)};
		std::ranges::sort(first, last, [](const IntervalTransition& lhs, const IntervalTransition& rhs) {
			return std::tie(lhs.interval.lo, lhs.interval.hi, lhs.target) <
				   std::tie(rhs.interval.lo, rhs.interval.hi, rhs.target);
		});
		const bool all_singletons{std::ranges::all_of(first, last, [](const IntervalTransition& transition) {
			return transition.interval.lo == transition.interval.hi;
		})};
		IntervalPost post{};
		if (all_singletons) {
			post.reserve(end - begin);
			Targets targets{};
			for (size_t index{begin}; index < end;) {
				const Symbol symbol{by_source[index].interval.lo};
				targets.clear();
				for (; index < end && by_source[index].interval.lo == symbol; ++index) {
					if (targets.empty() || targets.back() != by_source[index].target) {
						targets.push_back(by_source[index].target);
					}
				}
				post.append(Interval{symbol}, targets);
			}
		} else {
			post_transitions.clear();
			post_transitions.reserve(end - begin);
			for (size_t index{begin}; index < end; ++index) {
				const IntervalTransition& transition{by_source[index]};
				post_transitions.push_back({transition.interval.lo, transition.interval.hi, transition.target});
			}
			post = internal::post_of(post_transitions, buffers);
		}
		result.mutable_post(source) = std::move(post);
		begin = end;
	}
	return result;
}

struct InvertedAuxKey {
	State source;
	State target;
	Level level;
	bool operator==(const InvertedAuxKey&) const = default;
};

struct InvertedAuxKeyHash {
	size_t operator()(const InvertedAuxKey& key) const {
		return utils::hash_combine(
			utils::hash_combine(utils::hash_combine(utils::HASH_SEED, key.source), key.target), key.level
		);
	}
};

} // namespace

// Symbol-blind: the relations are only shifted and appended, so no widening is needed.
NftIntv union_nondet(const NftIntv& lhs, const NftIntv& rhs) {
	NftIntv result{lhs};
	result.unite_nondet_with(rhs);
	return result;
}

NftIntv union_nondet(NftIntv&& lhs, const NftIntv& rhs) {
	// Aliased operands: copy `rhs` before `lhs` is consumed.
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), NftIntv{rhs}); }
	NftIntv result{std::move(lhs)};
	lhs.clear();
	result.unite_nondet_with(rhs);
	return result;
}

NftIntv union_nondet(NftIntv&& lhs, NftIntv&& rhs) {
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), NftIntv{rhs}); }
	NftIntv result{std::move(lhs)};
	lhs.clear();
	result.unite_nondet_with(std::move(rhs));
	rhs.clear();
	return result;
}

NftIntv concatenate(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(lhs, rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

NftIntv concatenate(
	NftIntv&& lhs,
	const NftIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

NftIntv concatenate(
	NftIntv&& lhs,
	NftIntv&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), std::move(rhs), EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

NftIntv concatenate_nth_power(NftIntv nft_to_concatenate, const unsigned power) {
	NftIntv result{builder::create_empty_string_nft(nft_to_concatenate.levels.num_of_levels)};
	NftIntv base{std::move(nft_to_concatenate)};
	// Exponentiation by squaring, least significant bit first.
	unsigned remaining{power};
	while (remaining > 0) {
		if (remaining & 1U) { result.concatenate(base); }
		remaining >>= 1;
		if (remaining) { base.concatenate(base); }
	}
	return result;
}

NftIntv complement(const NftIntv& aut, const std::span<const Interval> alphabet, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}, alphabet};
	return partition.from_nft(
		nft::complement(partition.to_nft(aut), partition.to_numbers(complement_alphabet(aut, alphabet)), params)
	);
}

NftIntv determinize(const NftIntv& aut, std::unordered_map<StateSet, State>* const subset_map) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nft(nft::determinize(partition.to_nft(aut), subset_map));
}

// Simulation and its quotient read numbers as opaque labels and keep every jump whole, so jump labels need no
//  singleton classes: a numbered jump keeps standing for the union of the jumps of the symbols of its class.
NftIntv reduce(const NftIntv& aut, StateRenaming* const state_renaming, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}, {}, JumpClasses::Labels};
	return partition.from_nft(nft::reduce(partition.to_nft(aut), state_renaming, params));
}

bool is_included(
	const NftIntv& smaller,
	const NftIntv& bigger,
	Run* const cex,
	const std::span<const Interval> alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const AlphabetPartition partition{{smaller, bigger}, alphabet};
	const std::optional<EnumAlphabet> numbered{numbered_alphabet(partition, alphabet)};
	const bool included{nft::is_included(
		partition.to_nft(smaller), partition.to_nft(bigger), cex, alphabet_pointer(numbered), jump_mode, params
	)};
	if (!included && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return included;
}

bool are_equivalent(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::span<const Interval> alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const AlphabetPartition partition{{lhs, rhs}, alphabet};
	const std::optional<EnumAlphabet> numbered{numbered_alphabet(partition, alphabet)};
	return nft::are_equivalent(
		partition.to_nft(lhs), partition.to_nft(rhs), alphabet_pointer(numbered), jump_mode, params
	);
}

bool are_equivalent(const NftIntv& lhs, const NftIntv& rhs, const JumpMode jump_mode, const ParameterMap& params) {
	const AlphabetPartition partition{{lhs, rhs}};
	return nft::are_equivalent(partition.to_nft(lhs), partition.to_nft(rhs), jump_mode, params);
}

NftIntv revert(const NftIntv& aut) {
	const size_t num_of_states{aut.num_of_states()};
	// Group the reversed transitions by their new source (the target they came from), scattered by counting.
	std::vector<size_t> offsets(num_of_states + 1, 0);
	size_t num_of_transitions{0};
	// Count the incoming transitions of each state in the offset of the following state. mata::Delta::reverted
	//  allocates the reversed relation up to the largest target as well.
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source]) {
			for (const State target : entry.targets) {
				++offsets[static_cast<size_t>(target) + 1];
				++num_of_transitions;
			}
		}
	}
	std::partial_sum(offsets.begin(), offsets.end(), offsets.begin());
	std::vector<internal::LabelledTarget> reversed(num_of_transitions);
	std::vector<size_t> fill_cursors{offsets.begin(), std::prev(offsets.end())};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source]) {
			for (const State target : entry.targets) {
				reversed[fill_cursors[target]++] = {entry.lo, entry.hi, source};
			}
		}
	}
	NftIntv result{NftIntv::with_levels(aut.levels.num_of_levels, num_of_states)};
	internal::PostBuffers buffers{};
	for (State target{0}; target < num_of_states; ++target) {
		const auto group{std::span{
			reversed.begin() + static_cast<std::ptrdiff_t>(offsets[target]),
			reversed.begin() + static_cast<std::ptrdiff_t>(offsets[target + 1])
		}};
		if (group.empty()) { continue; }
		// Sorted intervals without overlap usually need no sweep; the sweep handles the overlapping sources.
		std::sort(
			group.begin(), group.end(), [](const internal::LabelledTarget lhs, const internal::LabelledTarget rhs) {
				return lhs.lo < rhs.lo ||
					   (lhs.lo == rhs.lo && (lhs.hi < rhs.hi || (lhs.hi == rhs.hi && lhs.target < rhs.target)));
			}
		);
		const bool all_singletons{std::ranges::all_of(group, [](const internal::LabelledTarget& transition) {
			return transition.lo == transition.hi;
		})};
		result.delta.mutable_post(target) =
			all_singletons ? internal::singleton_post_of(group, buffers) : internal::post_of(group, buffers);
	}
	result.initial = aut.final;
	result.final = aut.initial;
	// Reversing every transition also reverses the order of the tapes: level l maps to (N - l) mod N.
	const size_t num_of_levels{aut.levels.num_of_levels};
	if (num_of_levels > 0) {
		for (State state{0}; state < aut.levels.size() && state < num_of_states; ++state) {
			result.levels.set(state, static_cast<Level>((num_of_levels - aut.levels[state]) % num_of_levels));
		}
	}
	return result;
}

NftIntv invert_levels(const NftIntv& aut, const JumpMode jump_mode) {
	const size_t num_of_states{aut.num_of_states()};
	const size_t num_of_levels{aut.levels.num_of_levels};
	if (aut.levels.size() < num_of_states) {
		throw std::invalid_argument(
			"invert_levels: the level vector has " + std::to_string(aut.levels.size()) + " entries for " +
			std::to_string(num_of_states) + " states"
		);
	}
	for (State source{0}; source < num_of_states; ++source) {
		const Level source_level{aut.levels[source]};
		if (source_level >= num_of_levels) {
			throw std::invalid_argument(
				"invert_levels: state " + std::to_string(source) + " has level " + std::to_string(source_level) +
				" outside [0, " + std::to_string(num_of_levels) + ")"
			);
		}
		if (source_level == 0) { continue; }
		for (const auto& entry : aut.delta[source]) {
			for (const State target : entry.targets) {
				if (aut.levels[target] != 0 && aut.levels[target] <= source_level) {
					throw std::invalid_argument(
						"invert_levels: the transition " + std::to_string(source) + " -> " + std::to_string(target) +
						" leads from level " + std::to_string(source_level) + " to level " +
						std::to_string(aut.levels[target]) +
						"; a transition out of an inner state must reach a strictly higher level or level 0"
					);
				}
			}
		}
	}

	// Level-zero states are segment boundaries and retain their relative numbering.
	std::vector<State> zero_renaming(num_of_states, Limits::max_state);
	size_t num_of_zero_states{0};
	for (State state{0}; state < num_of_states; ++state) {
		if (aut.levels[state] == 0) { zero_renaming[state] = static_cast<State>(num_of_zero_states++); }
	}
	utils::SparseSet<State> result_initial{};
	for (const State state : aut.initial) { result_initial.insert(zero_renaming[state]); }
	utils::SparseSet<State> result_final{};
	for (const State state : aut.final) { result_final.insert(zero_renaming[state]); }

	std::vector<Level> result_levels(num_of_zero_states, 0);
	result_levels.reserve(num_of_states);
	std::vector<IntervalTransition> transitions{};
	transitions.reserve(aut.delta.num_of_transitions());
	auto add_inverted_state = [&](const Level level) {
		result_levels.push_back(level);
		return static_cast<State>(result_levels.size() - 1);
	};

	// Reversing an AppendDontCares jump moves its wildcards before the original symbol.
	std::unordered_map<InvertedAuxKey, State, InvertedAuxKeyHash> auxiliary_states{};
	auto add_inverted_transition = [&](const State source, const Interval interval, const State target,
									   const bool original_jump_is_long) {
		if (interval.is_epsilon() || jump_mode != JumpMode::AppendDontCares || !original_jump_is_long) {
			transitions.emplace_back(source, interval, target);
			return;
		}
		const Level aux_level{static_cast<Level>((result_levels[target] + num_of_levels - 1) % num_of_levels)};
		const auto [entry, is_new]{auxiliary_states.try_emplace(InvertedAuxKey{source, target, aux_level})};
		if (is_new) {
			entry->second = add_inverted_state(aux_level);
			transitions.emplace_back(source, Interval{DONT_CARE}, entry->second);
		}
		transitions.emplace_back(entry->second, interval, target);
	};

	std::vector<std::vector<State>> inner_predecessors(num_of_states);
	for (State state{0}; state < num_of_states; ++state) {
		if (aut.levels[state] == 0) { continue; }
		for (const auto& entry : aut.delta[state]) {
			for (const State target : entry.targets) {
				if (aut.levels[target] != 0) { inner_predecessors[target].push_back(state); }
			}
		}
	}

	std::vector<size_t> forward_stamp(num_of_states, 0);
	std::vector<size_t> context_stamp(num_of_states, 0);
	std::vector<State> context_state(num_of_states, Limits::max_state);
	size_t forward_mark{0};
	size_t context_mark{0};
	std::vector<State> worklist{};
	std::vector<State> context_inner{};
	std::vector<std::pair<State, State>> tail_entries{};

	for (State head{0}; head < num_of_states; ++head) {
		if (aut.levels[head] != 0) { continue; }
		for (const auto& entry : aut.delta[head]) {
			for (const State target : entry.targets) {
				if (aut.levels[target] == 0) {
					add_inverted_transition(
						zero_renaming[head], entry.interval(), zero_renaming[target], num_of_levels > 1
					);
				}
			}
		}

		++forward_mark;
		tail_entries.clear();
		worklist.clear();
		for (const auto& entry : aut.delta[head]) {
			for (const State target : entry.targets) {
				if (aut.levels[target] != 0 && forward_stamp[target] != forward_mark) {
					forward_stamp[target] = forward_mark;
					worklist.push_back(target);
				}
			}
		}
		while (!worklist.empty()) {
			const State state{worklist.back()};
			worklist.pop_back();
			for (const auto& entry : aut.delta[state]) {
				for (const State target : entry.targets) {
					if (aut.levels[target] == 0) {
						tail_entries.emplace_back(target, state);
					} else if (forward_stamp[target] != forward_mark) {
						forward_stamp[target] = forward_mark;
						worklist.push_back(target);
					}
				}
			}
		}
		std::ranges::sort(tail_entries);
		tail_entries.erase(std::ranges::unique(tail_entries).begin(), tail_entries.end());

		// Each (head, tail) context needs its own inverted inner states to avoid joining unrelated paths.
		for (size_t entry_index{0}; entry_index < tail_entries.size();) {
			const State tail{tail_entries[entry_index].first};
			++context_mark;
			context_inner.clear();
			worklist.clear();
			for (; entry_index < tail_entries.size() && tail_entries[entry_index].first == tail; ++entry_index) {
				const State state{tail_entries[entry_index].second};
				context_stamp[state] = context_mark;
				context_inner.push_back(state);
				worklist.push_back(state);
			}
			while (!worklist.empty()) {
				const State state{worklist.back()};
				worklist.pop_back();
				for (const State predecessor : inner_predecessors[state]) {
					if (forward_stamp[predecessor] == forward_mark && context_stamp[predecessor] != context_mark) {
						context_stamp[predecessor] = context_mark;
						context_inner.push_back(predecessor);
						worklist.push_back(predecessor);
					}
				}
			}

			for (const State state : context_inner) {
				context_state[state] = add_inverted_state(static_cast<Level>(num_of_levels - aut.levels[state]));
			}
			for (const State state : context_inner) {
				for (const auto& entry : aut.delta[state]) {
					for (const State target : entry.targets) {
						if (aut.levels[target] == 0) {
							if (target != tail) { continue; }
							add_inverted_transition(
								zero_renaming[head], entry.interval(), context_state[state],
								num_of_levels - aut.levels[state] > 1
							);
						} else if (context_stamp[target] == context_mark) {
							add_inverted_transition(
								context_state[target], entry.interval(), context_state[state],
								aut.levels[target] - aut.levels[state] > 1
							);
						}
					}
				}
			}
			for (const auto& entry : aut.delta[head]) {
				for (const State target : entry.targets) {
					if (aut.levels[target] != 0 && context_stamp[target] == context_mark) {
						add_inverted_transition(
							context_state[target], entry.interval(), zero_renaming[tail], aut.levels[target] > 1
						);
					}
				}
			}
		}
	}

	Delta result_delta{delta_of(result_levels.size(), std::move(transitions))};
	return NftIntv::with_levels(
		Levels{num_of_levels, std::move(result_levels)}, std::move(result_delta), std::move(result_initial),
		std::move(result_final)
	);
}

// EPSILON removal copies whole transitions, jumps included, from the closure to its sources: see reduce().
NftIntv remove_epsilon(const NftIntv& aut, const Symbol epsilon) {
	const Interval epsilon_class{epsilon};
	const AlphabetPartition partition{{aut}, {&epsilon_class, 1}, JumpClasses::Labels};
	nft::Nft partitioned{partition.to_nft(aut)};
	partitioned.remove_epsilon(partition.number(epsilon));
	return partition.from_nft(partitioned);
}

NftIntv project_out(const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	MATA_ASSERT(!levels_to_project.empty());
	MATA_ASSERT(*std::ranges::max_element(levels_to_project) < aut.levels.num_of_levels);

	BoolVector is_level_projected(aut.levels.num_of_levels, false);
	for (const Level level : levels_to_project) { is_level_projected[level] = true; }
	auto is_projected_out = [&](const State state) { return is_level_projected[aut.levels[state]] != 0; };

	const Level num_of_levels{static_cast<Level>(aut.levels.num_of_levels)};
	std::vector<Level> next_unprojected(aut.levels.num_of_levels + 1, num_of_levels);
	for (Level level{num_of_levels}; level != 0;) {
		--level;
		next_unprojected[level] = is_level_projected[level] ? next_unprojected[level + 1] : level;
	}
	auto is_projected_along_path = [&](const State source, const State target) {
		const Level stop_level{
			aut.levels[target] == 0 ? static_cast<Level>(aut.levels.num_of_levels) : aut.levels[target]
		};
		return next_unprojected[aut.levels[source]] >= stop_level;
	};
	auto get_transition_length = [&](const State source, const State target) {
		return aut.levels[source] == 0 ? aut.levels.num_of_levels - aut.levels[source]
									   : aut.levels[target] - aut.levels[source];
	};

	if (aut.levels.num_of_levels == levels_to_project.size()) {
		throw std::invalid_argument("Cannot project out all levels of the NFT.");
	}
	const BoolVector original_useful_states{aut.get_useful_states()};
	auto is_original_useful = [&](const State state) {
		return state < original_useful_states.size() && original_useful_states[state];
	};

	size_t seq_start_idx{aut.levels.num_of_levels};
	const std::vector<Level>& levels_to_project_vector{levels_to_project.to_vector()};
	for (auto it = levels_to_project_vector.rbegin(); it != levels_to_project_vector.rend() && *it == seq_start_idx - 1;
		 ++it, --seq_start_idx) {}
	auto can_be_final = [&](const State state) { return seq_start_idx <= aut.levels[state]; };

	std::vector<Level> new_levels(aut.levels.num_of_levels, 0);
	Level level_subtraction{0};
	for (Level old_level{0}; old_level < seq_start_idx; ++old_level) {
		new_levels[old_level] = old_level - level_subtraction;
		if (levels_to_project.contains(old_level)) { ++level_subtraction; }
	}

	// Each reachable source is planned once, so reuse one closure buffer instead of keeping a per-state cache.
	const size_t num_of_states_in_delta{aut.delta.num_of_states()};
	constexpr size_t NO_INDEX{std::numeric_limits<size_t>::max()};
	std::vector<State> closure_states{};
	std::vector<size_t> visited_in(num_of_states_in_delta, 0);
	std::vector<State> closure_stack{};
	size_t closure_mark{0};
	auto get_projected_closure = [&](const State source) -> std::span<const State> {
		closure_states.clear();
		const size_t mark{++closure_mark};
		visited_in[source] = mark;
		closure_states.push_back(source);
		closure_stack.push_back(source);
		while (!closure_stack.empty()) {
			const State state{closure_stack.back()};
			closure_stack.pop_back();
			if (!is_projected_out(state)) { continue; }
			for (const auto& entry : aut.delta[state]) {
				for (const State target : entry.targets) {
					if (visited_in[target] != mark && is_original_useful(target) &&
						is_projected_along_path(state, target)) {
						visited_in[target] = mark;
						closure_states.push_back(target);
						closure_stack.push_back(target);
					}
				}
			}
		}
		return closure_states;
	};

	const size_t num_of_old_states{aut.num_of_states()};
	std::vector<State> copied_from(num_of_old_states, Limits::max_state);
	// A projected state merged into the one retained state of its closure, which has the same moves and finality.
	std::vector<State> merged_into(num_of_old_states, Limits::max_state);
	bool any_merged{false};
	// Once a state is merged: how many states are merged into each state, and the states reached only by merges.
	std::vector<size_t> num_of_merged_into{};
	BoolVector reached_only_by_merges{};
	std::vector<size_t> moves_begin(num_of_old_states, NO_INDEX);
	std::vector<size_t> moves_end(num_of_old_states, NO_INDEX);
	std::vector<internal::LabelledTarget> stored_moves{};
	BoolVector source_final(num_of_old_states, false);
	BoolVector reachable(num_of_old_states, false);
	std::vector<State> worklist{};
	auto mark_reachable = [&](const State state) {
		if (state < num_of_old_states && is_original_useful(state)) {
			if (!reachable[state]) {
				reachable[state] = true;
				worklist.push_back(state);
			} else if (any_merged) {
				reached_only_by_merges[state] = false;
			}
		}
	};
	for (const State initial : aut.initial) { mark_reachable(initial); }

	const bool projected_moves_are_discarded{seq_start_idx == 1};
	for (size_t worklist_index{0}; worklist_index < worklist.size(); ++worklist_index) {
		const State source{worklist[worklist_index]};
		source_final[source] = aut.final[source];
		if (source >= num_of_states_in_delta) {
			moves_begin[source] = stored_moves.size();
			moves_end[source] = stored_moves.size();
			continue;
		}

		const Level source_level{aut.levels[source]};
		if (!is_projected_out(source) && std::ranges::none_of(aut.delta[source], [&](const auto& entry) {
				return std::ranges::any_of(entry.targets, [&](const State target) {
					return aut.levels[target] != 0 && aut.levels[target] <= source_level;
				});
			})) {
			copied_from[source] = source;
			for (const auto& entry : aut.delta[source]) {
				for (const State target : entry.targets) { mark_reachable(target); }
			}
			continue;
		}

		const std::span<const State> closure_of_source{
			is_projected_out(source) ? get_projected_closure(source) : std::span<const State>{&source, 1}
		};
		if (projected_moves_are_discarded && is_projected_out(source)) {
			State retained_state{};
			size_t retained_states{0};
			for (const State closure_state : closure_of_source) {
				if (!is_projected_out(closure_state)) {
					retained_state = closure_state;
					if (++retained_states > 1) { break; }
				}
			}
			if (retained_states == 1) {
				for (const State closure_state : closure_of_source) {
					if (aut.final[closure_state] && can_be_final(source)) { source_final[source] = true; }
				}
				// As in nft::project_out(): merging instead of copying keeps the output linear, where a state with
				//  n moves to projected states that all lead back to it would get n copies of its n moves.
				if (source_final[source] == aut.final[retained_state] && !aut.delta[retained_state].empty()) {
					if (!any_merged) {
						any_merged = true;
						num_of_merged_into.assign(num_of_old_states, 0);
						reached_only_by_merges = BoolVector(num_of_old_states, false);
					}
					merged_into[source] = retained_state;
					++num_of_merged_into[retained_state];
					if (!reachable[retained_state]) {
						reachable[retained_state] = true;
						reached_only_by_merges[retained_state] = true;
						worklist.push_back(retained_state);
					}
					continue;
				}
				copied_from[source] = retained_state;
				for (const auto& entry : aut.delta[retained_state]) {
					for (const State target : entry.targets) { mark_reachable(target); }
				}
				continue;
			}
		}

		const size_t moves_start{stored_moves.size()};
		for (const State closure_state : closure_of_source) {
			const bool closure_projected{is_projected_out(closure_state)};
			if (aut.final[closure_state] && can_be_final(source)) { source_final[source] = true; }
			for (const auto& entry : aut.delta[closure_state]) {
				for (const State target : entry.targets) {
					const bool is_loop_on_target{closure_state == target};
					if (is_projected_along_path(closure_state, target)) { continue; }
					if (closure_projected && get_transition_length(closure_state, target) == 1 && !is_loop_on_target) {
						continue;
					}
					const Interval interval{
						closure_projected && jump_mode == JumpMode::AppendDontCares && !entry.interval().is_epsilon()
							? Interval{DONT_CARE}
							: entry.interval()
					};
					stored_moves.push_back({interval.lo, interval.hi, target});
				}
			}
		}
		const auto moves_start_it{stored_moves.begin() + static_cast<std::ptrdiff_t>(moves_start)};
		std::ranges::sort(moves_start_it, stored_moves.end(), [](const auto& lhs, const auto& rhs) {
			return std::tie(lhs.lo, lhs.hi, lhs.target) < std::tie(rhs.lo, rhs.hi, rhs.target);
		});
		const auto [duplicates_begin, duplicates_end]{
			std::ranges::unique(moves_start_it, stored_moves.end(), [](const auto& lhs, const auto& rhs) {
				return std::tie(lhs.lo, lhs.hi, lhs.target) == std::tie(rhs.lo, rhs.hi, rhs.target);
			})
		};
		stored_moves.erase(duplicates_begin, duplicates_end);
		moves_begin[source] = moves_start;
		moves_end[source] = stored_moves.size();
		for (size_t move_index{moves_start}; move_index < stored_moves.size(); ++move_index) {
			mark_reachable(stored_moves[move_index].target);
		}
	}

	if (any_merged) {
		// A state merged into a state that nothing else reaches or merges into is a copy of it: merging it would
		//  save no state and no move.
		any_merged = false;
		for (State state{0}; state < num_of_old_states; ++state) {
			const State retained_state{merged_into[state]};
			if (retained_state == Limits::max_state) { continue; }
			if (num_of_merged_into[retained_state] == 1 && reached_only_by_merges[retained_state]) {
				merged_into[state] = Limits::max_state;
				copied_from[state] = retained_state;
				reachable[retained_state] = false;
			} else {
				reachable[state] = false;
				any_merged = true;
			}
		}
	}

	std::vector<State> old_to_new(num_of_old_states, Limits::max_state);
	size_t num_of_new_states{0};
	for (State state{0}; state < num_of_old_states; ++state) {
		if (reachable[state]) { old_to_new[state] = static_cast<State>(num_of_new_states++); }
	}
	// A merged state is numbered as the state it is merged into, so every move to it moves there instead.
	if (any_merged) {
		for (State state{0}; state < num_of_old_states; ++state) {
			if (merged_into[state] != Limits::max_state) { old_to_new[state] = old_to_new[merged_into[state]]; }
		}
	}
	Levels result_levels{aut.levels.num_of_levels, num_of_new_states};
	utils::SparseSet<State> result_initial{};
	utils::SparseSet<State> result_final{};
	for (State state{0}; state < num_of_old_states; ++state) {
		if (!reachable[state]) {
			if (merged_into[state] != Limits::max_state && aut.initial.contains(state)) {
				result_initial.insert(old_to_new[state]);
			}
			continue;
		}
		const State new_state{old_to_new[state]};
		result_levels[new_state] = new_levels[aut.levels[state]];
		if (aut.initial.contains(state)) { result_initial.insert(new_state); }
		if (source_final[state]) { result_final.insert(new_state); }
	}

	NftIntv result{NftIntv::with_levels(
		std::move(result_levels), Delta{num_of_new_states}, std::move(result_initial), std::move(result_final)
	)};
	internal::PostBuffers buffers{};
	std::vector<internal::LabelledTarget> output_moves{};
	for (State source{0}; source < num_of_old_states; ++source) {
		if (!reachable[source]) { continue; }
		const State new_source{old_to_new[source]};
		const State copied{copied_from[source]};
		// Targets renumbered onto merged states may repeat or reorder, so such a post is built from its moves.
		if (copied != Limits::max_state &&
			(!any_merged || std::ranges::none_of(aut.delta[copied], [&](const auto& entry) {
				return std::ranges::any_of(entry.targets, [&](const State target) {
					return merged_into[target] != Limits::max_state;
				});
			}))) {
			IntervalPost& post{result.delta.mutable_post(new_source)};
			Targets targets{};
			for (const auto& entry : aut.delta[copied]) {
				targets.clear();
				for (const State target : entry.targets) {
					if (old_to_new[target] != Limits::max_state) { targets.push_back(old_to_new[target]); }
				}
				if (!targets.empty()) { post.append(entry.interval(), targets); }
			}
			continue;
		}
		output_moves.clear();
		if (copied != Limits::max_state) {
			for (const auto& entry : aut.delta[copied]) {
				for (const State target : entry.targets) {
					const State new_target{old_to_new[target]};
					if (new_target != Limits::max_state) {
						output_moves.push_back({entry.interval().lo, entry.interval().hi, new_target});
					}
				}
			}
			result.delta.mutable_post(new_source) = internal::post_of(output_moves, buffers);
			continue;
		}
		for (size_t move_index{moves_begin[source]}; move_index < moves_end[source]; ++move_index) {
			const auto& move{stored_moves[move_index]};
			const State new_target{old_to_new[move.target]};
			if (new_target != Limits::max_state) { output_moves.push_back({move.lo, move.hi, new_target}); }
		}
		result.delta.mutable_post(new_source) = internal::post_of(output_moves, buffers);
	}
	result.trim();
	result.levels.num_of_levels = static_cast<Level>(result.levels.num_of_levels - levels_to_project.size());
	return result;
}

NftIntv project_out(const NftIntv& aut, const Level level_to_project, const JumpMode jump_mode) {
	return project_out(aut, utils::OrdVector<Level>{level_to_project}, jump_mode);
}

NftIntv project_to(const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	utils::OrdVector<Level> all_levels{utils::OrdVector<Level>::with_reserved(aut.levels.num_of_levels)};
	for (Level level{0}; level < aut.levels.num_of_levels; ++level) { all_levels.push_back(level); }
	utils::OrdVector<Level> levels_to_project_out{utils::OrdVector<Level>::with_reserved(aut.levels.num_of_levels)};
	std::ranges::set_difference(all_levels, levels_to_project, std::back_inserter(levels_to_project_out));
	// Keeping every level projects nothing out, which project_out() does not accept.
	if (levels_to_project_out.empty()) { return aut; }
	return project_out(aut, levels_to_project_out, jump_mode);
}

NftIntv project_to(const NftIntv& aut, const Level level_to_project, const JumpMode jump_mode) {
	return project_to(aut, utils::OrdVector<Level>{level_to_project}, jump_mode);
}

NftIntv insert_levels(
	const NftIntv& aut,
	const BoolVector& new_levels_mask,
	const std::span<const std::vector<Interval>> new_level_alphabets,
	const JumpMode jump_mode
) {
	MATA_ASSERT(0 < aut.levels.num_of_levels);
	MATA_ASSERT(aut.levels.num_of_levels <= new_levels_mask.size());
	MATA_ASSERT(std::cmp_equal(std::ranges::count(new_levels_mask, false), aut.levels.num_of_levels));
	if (const size_t num_of_new_levels{static_cast<size_t>(std::ranges::count(new_levels_mask, true))};
		!new_level_alphabets.empty() && new_level_alphabets.size() != num_of_new_levels) {
		throw std::invalid_argument(
			"insert_levels(): new_level_alphabets must either be empty or have exactly one alphabet per "
			"newly-inserted level (expected " +
			std::to_string(num_of_new_levels) + ", got " + std::to_string(new_level_alphabets.size()) + ")"
		);
	}
	if (aut.levels.num_of_levels == new_levels_mask.size()) { return {aut}; }

	std::vector<Level> updated_levels(aut.levels.num_of_levels, 0);
	Level old_level{0};
	Level new_level{0};
	auto mask_it{std::ranges::find(new_levels_mask, false)};
	if (new_levels_mask[0]) {
		old_level = 1;
		new_level = static_cast<Level>(std::distance(new_levels_mask.begin(), mask_it) + 1);
		++mask_it;
	}
	for (; mask_it != new_levels_mask.end(); ++mask_it, ++new_level) {
		if (!*mask_it) { updated_levels[old_level++] = new_level; }
	}
	std::vector<Level> new_state_levels(aut.levels.size());
	for (State state{0}; state < aut.levels.size(); ++state) {
		new_state_levels[state] = updated_levels[aut.levels[state]];
	}

	// RepeatSymbol and NoJump retain the next original level; AppendDontCares skips to the next round.
	const size_t mask_size{new_levels_mask.size()};
	std::vector<Level> next_inner_levels(mask_size);
	auto next_level{static_cast<Level>(mask_size)};
	size_t index{mask_size - 1};
	for (auto it{new_levels_mask.rbegin()}; it != new_levels_mask.rend(); ++it, --index) {
		next_inner_levels[index] = next_level;
		if (!*it) {
			if (jump_mode != JumpMode::AppendDontCares) { next_inner_levels[index] = static_cast<Level>(index + 1); }
			next_level = static_cast<Level>(index);
		}
	}

	NftIntv result{
		NftIntv::with_levels(Levels{mask_size, new_state_levels}, aut.num_of_states(), aut.initial, aut.final)
	};
	std::vector<IntervalTransition> transitions{};
	transitions.reserve(aut.delta.num_of_transitions());
	auto create_transition = [&](const State source, const Interval interval, const State target,
								 const bool is_inserted_level, const bool is_old_level_processed) {
		const Interval label{
			!is_inserted_level &&
					(interval.is_epsilon() || jump_mode != JumpMode::AppendDontCares || !is_old_level_processed)
				? interval
				: Interval{DONT_CARE}
		};
		transitions.emplace_back(source, label, target);
	};

	// Inserted states before the first original level are shared by all intervals leaving that original state.
	std::vector<std::vector<State>> state_level_matrix(aut.num_of_states());
	auto get_inner_state = [&](const State source, const Level inner_level, const bool is_inserted_level,
							   const bool is_old_level_processed) {
		if (!is_old_level_processed && is_inserted_level) {
			const size_t inner_state_index{inner_level - result.levels[source] - 1};
			if (state_level_matrix[source].size() <= inner_state_index) {
				state_level_matrix[source].resize((inner_state_index + 1) * 2, Limits::max_state);
			}
			if (state_level_matrix[source][inner_state_index] != Limits::max_state) {
				return state_level_matrix[source][inner_state_index];
			}
			const State inner_state{result.add_state_with_level(inner_level)};
			state_level_matrix[source][inner_state_index] = inner_state;
			return inner_state;
		}
		return result.add_state_with_level(inner_level);
	};

	auto append_transition_path = [&](const State original_source, const State original_target,
									  const Interval interval) {
		State source{original_source};
		Level source_level{result.levels[original_source]};
		const Level stop_level{
			static_cast<Level>(result.levels[original_target] == 0 ? mask_size - 1 : result.levels[original_target] - 1)
		};
		bool is_old_level_processed{false};
		const bool split_epsilon{interval.is_epsilon() && jump_mode == JumpMode::AppendDontCares};
		while (source_level < stop_level) {
			// A single EPSILON jump would also consume EPSILON on the inserted wildcard levels.
			const Level next{
				split_epsilon && !new_levels_mask[source_level] ? static_cast<Level>(source_level + 1)
																: next_inner_levels[source_level]
			};
			if (next > stop_level) { break; }
			const State inner{
				get_inner_state(original_source, next, new_levels_mask[source_level], is_old_level_processed)
			};
			create_transition(source, interval, inner, new_levels_mask[source_level], is_old_level_processed);
			if (!new_levels_mask[source_level]) { is_old_level_processed = true; }
			source = inner;
			source_level = next;
		}
		create_transition(source, interval, original_target, new_levels_mask[source_level], is_old_level_processed);
	};
	auto needs_concrete_path = [&](const State original_source, const State original_target, const Interval interval) {
		if (interval.lo == interval.hi || jump_mode == JumpMode::AppendDontCares) { return false; }
		Level source_level{result.levels[original_source]};
		const Level stop_level{
			static_cast<Level>(result.levels[original_target] == 0 ? mask_size - 1 : result.levels[original_target] - 1)
		};
		size_t original_labels{0};
		while (next_inner_levels[source_level] < next_inner_levels[stop_level]) {
			original_labels += !new_levels_mask[source_level];
			source_level = next_inner_levels[source_level];
		}
		original_labels += !new_levels_mask[source_level];
		return original_labels > 1;
	};

	for (State original_source{0}; original_source < aut.delta.num_of_states(); ++original_source) {
		for (const auto& entry : aut.delta[original_source]) {
			for (const State original_target : entry.targets) {
				const Interval interval{entry.interval()};
				if (needs_concrete_path(original_source, original_target, interval)) {
					// The symbol recurs after an inserted state. Only concrete paths can retain that copy: independent
					// interval choices on the two path segments would wrongly admit different symbols there.
					for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
						append_transition_path(original_source, original_target, Interval{static_cast<Symbol>(symbol)});
					}
				} else {
					append_transition_path(original_source, original_target, interval);
				}
			}
		}
	}
	result.delta = delta_of(result.num_of_states(), std::move(transitions));
	return result;
}

NftIntv insert_level(
	const NftIntv& aut,
	const Level new_level,
	const std::span<const Interval> new_level_alphabet,
	const JumpMode jump_mode
) {
	BoolVector new_levels_mask(aut.levels.num_of_levels + 1, false);
	if (new_level < new_levels_mask.size()) {
		new_levels_mask[new_level] = true;
		if (new_level_alphabet.empty()) { return insert_levels(aut, new_levels_mask, {}, jump_mode); }
		const std::vector<std::vector<Interval>> alphabets{
			std::vector<Interval>{new_level_alphabet.begin(), new_level_alphabet.end()}
		};
		return insert_levels(aut, new_levels_mask, alphabets, jump_mode);
	}
	new_levels_mask[aut.levels.num_of_levels] = true;
	new_levels_mask.resize(new_level + 1, true);
	std::vector<std::vector<Interval>> alphabets(static_cast<size_t>(std::ranges::count(new_levels_mask, true)));
	if (!new_level_alphabet.empty()) {
		alphabets.back().assign(new_level_alphabet.begin(), new_level_alphabet.end());
	} else {
		alphabets.clear();
	}
	return insert_levels(aut, new_levels_mask, alphabets, jump_mode);
}

std::vector<Interval> get_used_intervals(const NftIntv& aut, const std::optional<Level> level) {
	std::vector<Interval> intervals{};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		const Level source_level{source < aut.levels.size() ? aut.levels[source] : DEFAULT_LEVEL};
		if (level.has_value() && source_level != *level) { continue; }
		for (const auto& entry : aut.delta[source]) { intervals.push_back(entry.interval()); }
	}
	if (intervals.empty()) { return intervals; }
	std::ranges::sort(intervals);
	size_t last{0};
	for (size_t i{1}; i < intervals.size(); ++i) {
		const bool overlaps{intervals[i].lo <= intervals[last].hi};
		const bool ordinary_touch{
			!overlaps && uint64_t{intervals[i].lo} <= uint64_t{intervals[last].hi} + 1 &&
			intervals[last].hi < DONT_CARE && intervals[i].lo < DONT_CARE
		};
		if (overlaps || ordinary_touch) {
			intervals[last].hi = std::max(intervals[last].hi, intervals[i].hi);
		} else {
			intervals[++last] = intervals[i];
		}
	}
	intervals.resize(last + 1);
	return intervals;
}

bool has_epsilon_cycle(const NftIntv& aut) {
	const size_t num_states{aut.num_of_states()};
	std::vector<size_t> indegree(num_states, 0);
	for (State source{0}; source < num_states; ++source) {
		const Targets* const targets{aut.delta[source].find(EPSILON)};
		if (targets == nullptr) { continue; }
		for (const State target : *targets) { ++indegree[target]; }
	}
	std::vector<State> peelable{};
	for (State state{0}; state < num_states; ++state) {
		if (indegree[state] == 0) { peelable.push_back(state); }
	}
	size_t peeled{0};
	while (!peelable.empty()) {
		const State source{peelable.back()};
		peelable.pop_back();
		++peeled;
		const Targets* const targets{aut.delta[source].find(EPSILON)};
		if (targets == nullptr) { continue; }
		for (const State target : *targets) {
			if (--indegree[target] == 0) { peelable.push_back(target); }
		}
	}
	return peeled != num_states;
}

std::ostream& operator<<(std::ostream& os, const NftIntv& aut) {
	print_to_mata(aut, os);
	return os;
}

} // namespace mata::nftintv
