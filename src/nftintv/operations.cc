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
#include <memory>
#include <numeric>
#include <string>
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

/// @p intervals expanded to symbols, for the widening fallback.
utils::OrdVector<Symbol> expand_symbols(const std::span<const Interval> intervals) {
	std::vector<Symbol> symbols{};
	for (const Interval interval : intervals) {
		for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			symbols.push_back(static_cast<Symbol>(symbol));
		}
	}
	return utils::OrdVector<Symbol>{std::move(symbols)};
}

std::vector<std::shared_ptr<Alphabet>> expand_level_alphabets(const std::span<const std::vector<Interval>> alphabets) {
	std::vector<std::shared_ptr<Alphabet>> expanded{};
	expanded.reserve(alphabets.size());
	for (const std::vector<Interval>& alphabet : alphabets) {
		expanded.push_back(std::make_shared<EnumAlphabet>(expand_symbols(alphabet)));
	}
	return expanded;
}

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

NftIntv compose(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionMode composition_mode,
	const CompositionNormalization normalization
) {
	return NftIntv::from_nft(
		nft::compose(
			lhs.to_nft(), rhs.to_nft(), lhs_sync_levels, rhs_sync_levels, project_out_sync_levels, jump_mode,
			composition_mode, normalization
		)
	);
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

NftIntv reduce(const NftIntv& aut, StateRenaming* const state_renaming, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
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
	return NftIntv::from_nft(nft::invert_levels(aut.to_nft(), jump_mode));
}

NftIntv remove_epsilon(const NftIntv& aut, const Symbol epsilon) {
	const Interval epsilon_class{epsilon};
	const AlphabetPartition partition{{aut}, {&epsilon_class, 1}};
	return partition.from_nft(nft::remove_epsilon(partition.to_nft(aut), partition.number(epsilon)));
}

NftIntv project_out(const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	return NftIntv::from_nft(nft::project_out(aut.to_nft(), levels_to_project, jump_mode));
}

NftIntv project_out(const NftIntv& aut, const Level level_to_project, const JumpMode jump_mode) {
	return NftIntv::from_nft(nft::project_out(aut.to_nft(), level_to_project, jump_mode));
}

NftIntv project_to(const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	return NftIntv::from_nft(nft::project_to(aut.to_nft(), levels_to_project, jump_mode));
}

NftIntv project_to(const NftIntv& aut, const Level level_to_project, const JumpMode jump_mode) {
	return NftIntv::from_nft(nft::project_to(aut.to_nft(), level_to_project, jump_mode));
}

NftIntv insert_levels(
	const NftIntv& aut,
	const BoolVector& new_levels_mask,
	const std::span<const std::vector<Interval>> new_level_alphabets,
	const JumpMode jump_mode
) {
	const std::vector<std::shared_ptr<Alphabet>> expanded{expand_level_alphabets(new_level_alphabets)};
	return NftIntv::from_nft(nft::insert_levels(aut.to_nft(), new_levels_mask, expanded, jump_mode));
}

NftIntv insert_level(
	const NftIntv& aut,
	const Level new_level,
	const std::span<const Interval> new_level_alphabet,
	const JumpMode jump_mode
) {
	std::shared_ptr<Alphabet> expanded{};
	if (!new_level_alphabet.empty()) { expanded = std::make_shared<EnumAlphabet>(expand_symbols(new_level_alphabet)); }
	return NftIntv::from_nft(nft::insert_level(aut.to_nft(), new_level, std::move(expanded), jump_mode));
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
