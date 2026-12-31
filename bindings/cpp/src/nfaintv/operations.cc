/** @file
 * @brief Operations on interval NFAs. Those without a version for intervals run on @c mata::nfa::Nfa through an
 *  @c AlphabetPartition.
 */

#include "../combine.hh"
#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/ops.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nfaintv/nfaintv.hh"

#include <stdexcept>
#include <string>
#include <utility>

using mata::nfa::Nfa;

namespace mata::nfaintv {
namespace {

/**
 * @brief The symbols a @c first_epsilon argument makes one-sided moves, as the interval to cut the partition at.
 *
 * With the cut, every symbol from @p first_epsilon up gets a number from @c number(first_epsilon) up, so the numbered
 *  automata treat the same transitions as epsilon moves.
 */
std::span<const Interval> one_sided_epsilons(const Symbol first_epsilon, Interval& storage) {
	if (first_epsilon >= EPSILON) { return {}; }
	storage = {first_epsilon, EPSILON - 1};
	return {&storage, 1};
}

/// Runs @p quotient on the numbered automata. An @p aut that is not constant is cleared as soon as it is numbered.
template <typename Automaton>
NfaIntv quotient(
	Nfa (*const quotient)(Nfa&&, const Nfa&, Symbol), Automaton& aut, const NfaIntv& other, const Symbol first_epsilon
) {
	Interval cut{};
	const AlphabetPartition partition{{aut, other}, one_sided_epsilons(first_epsilon, cut)};
	Nfa numbered{partition.to_nfa(aut)};
	const Nfa numbered_other{partition.to_nfa(other)};
	if constexpr (!std::is_const_v<Automaton>) { aut.clear(); }
	return partition.from_nfa(quotient(std::move(numbered), numbered_other, partition.number(first_epsilon)));
}

/// The body of the overloads for lists of automata.
NfaIntv collapse_by(const NfaIntv& aut, const std::span<const NfaIntv> predicates, const ParameterMap& params) {
	std::vector<const NfaIntv*> pointers{};
	pointers.reserve(predicates.size());
	for (const NfaIntv& predicate : predicates) { pointers.push_back(&predicate); }
	return collapse_by_predicates(aut, std::span<const NfaIntv* const>{pointers}, params);
}

} // namespace
} // namespace mata::nfaintv

using namespace mata::nfaintv;

NfaIntv mata::nfaintv::union_nondet(const NfaIntv& lhs, const NfaIntv& rhs) {
	return mata::internal::union_nondet(lhs, rhs);
}

NfaIntv mata::nfaintv::union_nondet(NfaIntv&& lhs, const NfaIntv& rhs) {
	return mata::internal::union_nondet(std::move(lhs), rhs);
}

NfaIntv mata::nfaintv::union_nondet(NfaIntv&& lhs, NfaIntv&& rhs) {
	return mata::internal::union_nondet(std::move(lhs), std::move(rhs));
}

NfaIntv mata::nfaintv::union_det_complete(const NfaIntv& lhs, const NfaIntv& rhs) {
	return mata::internal::union_det_complete(lhs, rhs);
}

NfaIntv mata::nfaintv::product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const ProductFinalStateCondition final_condition,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* const prod_map
) {
	// The same shortcut as in mata::nfa::product().
	if (final_condition == ProductFinalStateCondition::Or) {
		if (lhs.initial.empty() || lhs.final.empty()) { return rhs; }
		if (rhs.initial.empty() || rhs.final.empty()) { return lhs; }
		return algorithms::product(
			lhs, rhs,
			[&](const State lhs_state, const State rhs_state) {
				return lhs.final.contains(lhs_state) || rhs.final.contains(rhs_state);
			},
			first_epsilon, prod_map
		);
	}
	if (final_condition == ProductFinalStateCondition::And) { return intersection(lhs, rhs, first_epsilon, prod_map); }
	throw std::runtime_error(std::string{__func__} + " received an unknown value of the \"final_condition\"");
}

NfaIntv mata::nfaintv::lang_difference(
	const NfaIntv& nfa_included,
	const NfaIntv& nfa_excluded,
	std::optional<
		std::function<bool(const NfaIntv&, const NfaIntv&, const StateSet&, const StateSet&, State, const NfaIntv&)>>
		macrostate_discover
) {
	const AlphabetPartition partition{{nfa_included, nfa_excluded}};
	std::optional<std::function<bool(const Nfa&, const Nfa&, const StateSet&, const StateSet&, State, const Nfa&)>>
		numbered_discover{};
	if (macrostate_discover.has_value()) {
		// The numbered operands keep the states of the interval ones, so the callback gets the interval operands.
		numbered_discover = [&](const Nfa&, const Nfa&, const StateSet& included_states,
								const StateSet& excluded_states, const State macrostate, const Nfa& difference) {
			return (*macrostate_discover)(
				nfa_included, nfa_excluded, included_states, excluded_states, macrostate, partition.from_nfa(difference)
			);
		};
	}
	return partition.from_nfa(
		nfa::lang_difference(
			partition.to_nfa(nfa_included), partition.to_nfa(nfa_excluded), std::move(numbered_discover)
		)
	);
}

NfaIntv mata::nfaintv::left_quotient(const NfaIntv& aut, const NfaIntv& prefixes, const Symbol first_epsilon) {
	return quotient(nfa::left_quotient, aut, prefixes, first_epsilon);
}

NfaIntv mata::nfaintv::left_quotient(NfaIntv&& aut, const NfaIntv& prefixes, const Symbol first_epsilon) {
	return quotient(nfa::left_quotient, aut, prefixes, first_epsilon);
}

NfaIntv mata::nfaintv::right_quotient(const NfaIntv& aut, const NfaIntv& suffixes, const Symbol first_epsilon) {
	return quotient(nfa::right_quotient, aut, suffixes, first_epsilon);
}

NfaIntv mata::nfaintv::right_quotient(NfaIntv&& aut, const NfaIntv& suffixes, const Symbol first_epsilon) {
	return quotient(nfa::right_quotient, aut, suffixes, first_epsilon);
}

NfaIntv mata::nfaintv::collapse_by_length(const NfaIntv& aut, const size_t length, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::collapse_by_length(partition.to_nfa(aut), length, params));
}

NfaIntv mata::nfaintv::collapse_by_predicates(
	const NfaIntv& aut, const std::initializer_list<NfaIntv> predicates, const ParameterMap& params
) {
	return collapse_by(aut, {predicates.begin(), predicates.size()}, params);
}

NfaIntv mata::nfaintv::collapse_by_predicates(
	const NfaIntv& aut, const std::vector<NfaIntv>& predicates, const ParameterMap& params
) {
	return collapse_by(aut, predicates, params);
}

NfaIntv mata::nfaintv::collapse_by_predicates(
	const NfaIntv& aut, const std::span<const NfaIntv* const> predicates, const ParameterMap& params
) {
	std::vector<const NfaIntv*> operands{&aut};
	operands.reserve(predicates.size() + 1);
	for (const NfaIntv* predicate : predicates) {
		// Checked here because the partition reads every predicate before mata::nfa could reject a null one.
		if (predicate == nullptr) { throw std::invalid_argument(std::string{__func__} + ": null predicate"); }
		operands.push_back(predicate);
	}
	const AlphabetPartition partition{std::span<const NfaIntv* const>{operands}};
	std::vector<Nfa> numbered_predicates{};
	numbered_predicates.reserve(predicates.size());
	for (const NfaIntv* predicate : predicates) { numbered_predicates.push_back(partition.to_nfa(*predicate)); }
	return partition.from_nfa(nfa::collapse_by_predicates(partition.to_nfa(aut), numbered_predicates, params));
}

NfaIntv mata::nfaintv::reduce(const NfaIntv& aut, StateRenaming* const state_renaming, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::reduce(partition.to_nfa(aut), state_renaming, params));
}

NfaIntv mata::nfaintv::revert(const NfaIntv& aut) {
	NfaIntv result{};
	result.delta = aut.delta.reverted(aut.num_of_states());
	result.initial = aut.final;
	result.final = aut.initial;
	return result;
}

NfaIntv mata::nfaintv::remove_epsilon(const NfaIntv& aut, const Symbol epsilon) {
	NfaIntv result{aut};
	result.remove_epsilon(epsilon);
	return result;
}

NfaIntv mata::nfaintv::order_adjacent_markers(const NfaIntv& aut, const std::vector<Symbol>& markers) {
	MATA_ASSERT([&] {
		std::vector<Symbol> sorted{markers};
		std::ranges::sort(sorted);
		return std::ranges::adjacent_find(sorted) == sorted.end();
	}());
	NfaIntv result{};
	ffi::check(ffi::order_adjacent_markers(aut, markers, result));
	return result;
}

std::optional<mata::Word>
	mata::nfaintv::get_word_from_lang_difference(const NfaIntv& nfa_included, const NfaIntv& nfa_excluded) {
	const AlphabetPartition partition{{nfa_included, nfa_excluded}};
	const std::optional<Word> word{
		nfa::get_word_from_lang_difference(partition.to_nfa(nfa_included), partition.to_nfa(nfa_excluded))
	};
	if (!word.has_value()) { return std::nullopt; }
	return partition.to_word(*word);
}

NfaIntv mata::nfaintv::trim(
	const NfaIntv& aut,
	StateRenaming* const state_renaming,
	const std::optional<std::reference_wrapper<const utils::SparseSet<State>>> initial_states,
	const std::optional<std::reference_wrapper<const utils::SparseSet<State>>> final_states
) {
	NfaIntv result{};
	std::vector<State> old_states{};
	ffi::check(
		ffi::trimmed(aut, initial_states.value_or(aut.initial), final_states.value_or(aut.final), result, old_states)
	);
	if (state_renaming != nullptr) { mata::internal::rename_from(old_states, *state_renaming); }
	return result;
}

std::ostream& mata::nfaintv::operator<<(std::ostream& os, const NfaIntv& nfa) {
	print_to_mata(nfa, os);
	return os;
}

namespace mata::nfaintv {

NfaIntv concatenate(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(lhs, rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

NfaIntv concatenate(
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

NfaIntv concatenate(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), std::move(rhs), EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

NfaIntv algorithms::concatenate_eps(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		lhs, rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

NfaIntv algorithms::concatenate_eps(
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		std::move(lhs), rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

NfaIntv algorithms::concatenate_eps(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		std::move(lhs), std::move(rhs), epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

NfaIntv& NfaIntv::concatenate(const NfaIntv& aut) & {
	check_num_of_states(num_of_states() + aut.num_of_states());
	return concatenate(mata::internal::parts_of(aut));
}

NfaIntv& NfaIntv::concatenate(NfaIntv&& aut) & {
	// Self-concatenation: one controlled snapshot of the operand; `this` keeps its own content.
	if (this == &aut) { return concatenate(mata::internal::parts_of(aut)); }
	mata::internal::concatenate(*this, aut);
	return *this;
}

NfaIntv concatenate_nth_power(NfaIntv nfa_to_concatenate, const unsigned power) {
	return mata::internal::concatenate_nth_power(nfa_to_concatenate, power);
}

} // namespace mata::nfaintv
