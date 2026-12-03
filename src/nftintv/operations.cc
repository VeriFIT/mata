/** @file
 * @brief Interval NFT operations implemented by exact widening to @c mata::nft::Nft.
 */

#include "mata/nftintv/operations.hh"

#include <algorithm>
#include <memory>
#include <string>
#include <utility>

namespace mata::nftintv {

// Defined with the interval NFT reader and writer.
void print_to_mata(const NftIntv& aut, std::ostream& output);

namespace {

utils::OrdVector<Symbol> expand_symbols(const std::span<const Interval> intervals) {
	utils::OrdVector<Symbol> symbols{};
	for (const Interval interval : intervals) {
		for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			symbols.insert(static_cast<Symbol>(symbol));
		}
	}
	return symbols;
}

utils::OrdVector<Symbol> complement_symbols(const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return expand_symbols(alphabet); }
	std::vector<Interval> ordinary{};
	for (const Interval interval : get_used_intervals(aut)) {
		if (interval.lo < DONT_CARE) {
			ordinary.push_back({interval.lo, std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1))});
		}
	}
	return expand_symbols(ordinary);
}

std::optional<EnumAlphabet> enumerated_alphabet(const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return std::nullopt; }
	return EnumAlphabet{expand_symbols(alphabet)};
}

const Alphabet* alphabet_pointer(const std::optional<EnumAlphabet>& alphabet) {
	return alphabet.has_value() ? &*alphabet : nullptr;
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

NftIntv intersection(
	const NftIntv& lhs,
	const NftIntv& rhs,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* const prod_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	return NftIntv::from_nft(
		nft::intersection(lhs.to_nft(), rhs.to_nft(), prod_map, jump_mode, lhs_first_aux_state, rhs_first_aux_state)
	);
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
	return NftIntv::from_nft(
		nft::concatenate(lhs.to_nft(), rhs.to_nft(), use_epsilon, lhs_state_renaming, rhs_state_renaming)
	);
}

NftIntv concatenate(
	NftIntv&& lhs,
	const NftIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	nft::Nft widened_lhs{lhs.to_nft()};
	const nft::Nft widened_rhs{rhs.to_nft()};
	lhs.clear();
	return NftIntv::from_nft(
		nft::concatenate(std::move(widened_lhs), widened_rhs, use_epsilon, lhs_state_renaming, rhs_state_renaming)
	);
}

NftIntv concatenate(
	NftIntv&& lhs,
	NftIntv&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	nft::Nft widened_lhs{lhs.to_nft()};
	nft::Nft widened_rhs{rhs.to_nft()};
	lhs.clear();
	rhs.clear();
	return NftIntv::from_nft(
		nft::concatenate(
			std::move(widened_lhs), std::move(widened_rhs), use_epsilon, lhs_state_renaming, rhs_state_renaming
		)
	);
}

NftIntv concatenate_nth_power(NftIntv nft_to_concatenate, const unsigned power) {
	nft::Nft widened{nft_to_concatenate.to_nft()};
	nft_to_concatenate.clear();
	return NftIntv::from_nft(nft::concatenate_nth_power(std::move(widened), power));
}

NftIntv complement(const NftIntv& aut, const std::span<const Interval> alphabet, const ParameterMap& params) {
	const nft::Nft widened{aut.to_nft()};
	return NftIntv::from_nft(nft::complement(widened, complement_symbols(aut, alphabet), params));
}

NftIntv determinize(const NftIntv& aut, std::unordered_map<StateSet, State>* const subset_map) {
	return NftIntv::from_nft(nft::determinize(aut.to_nft(), subset_map));
}

NftIntv reduce(const NftIntv& aut, StateRenaming* const state_renaming, const ParameterMap& params) {
	return NftIntv::from_nft(nft::reduce(aut.to_nft(), state_renaming, params));
}

bool is_included(
	const NftIntv& smaller,
	const NftIntv& bigger,
	Run* const cex,
	const std::span<const Interval> alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const std::optional<EnumAlphabet> expanded_alphabet{enumerated_alphabet(alphabet)};
	return nft::is_included(
		smaller.to_nft(), bigger.to_nft(), cex, alphabet_pointer(expanded_alphabet), jump_mode, params
	);
}

bool are_equivalent(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::span<const Interval> alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const std::optional<EnumAlphabet> expanded_alphabet{enumerated_alphabet(alphabet)};
	return nft::are_equivalent(lhs.to_nft(), rhs.to_nft(), alphabet_pointer(expanded_alphabet), jump_mode, params);
}

bool are_equivalent(const NftIntv& lhs, const NftIntv& rhs, const JumpMode jump_mode, const ParameterMap& params) {
	return nft::are_equivalent(lhs.to_nft(), rhs.to_nft(), jump_mode, params);
}

NftIntv revert(const NftIntv& aut) { return NftIntv::from_nft(nft::revert(aut.to_nft())); }

NftIntv invert_levels(const NftIntv& aut, const JumpMode jump_mode) {
	return NftIntv::from_nft(nft::invert_levels(aut.to_nft(), jump_mode));
}

NftIntv remove_epsilon(const NftIntv& aut, const Symbol epsilon) {
	return NftIntv::from_nft(nft::remove_epsilon(aut.to_nft(), epsilon));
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
