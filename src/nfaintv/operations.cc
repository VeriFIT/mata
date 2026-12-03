/** @file
 * @brief Operations on interval NFAs. Products and antichain inclusion run on the intervals; the other operations run
 *  on @c mata::nfa::Nfa through an @c AlphabetPartition.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nfaintv/nfaintv.hh"

#include <stdexcept>
#include <string>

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

/// Writes @p numbered, a run over numbers, to @p run over symbols.
void write_run(const AlphabetPartition& partition, Run numbered, Run& run) {
	run.word = partition.to_word(numbered.word);
	run.path = std::move(numbered.path);
}

/// The numbers of @p alphabet, or of the ordinary symbols @p numbered uses when @p alphabet is empty.
utils::OrdVector<Symbol> complement_symbols(
	const AlphabetPartition& partition, const std::span<const Interval> alphabet, const Nfa& numbered
) {
	if (!alphabet.empty()) { return partition.to_symbols(alphabet); }
	utils::OrdVector<Symbol> used{numbered.delta.get_used_symbols()};
	used.erase(EPSILON);
	return used;
}

/// The numbers of @p alphabet as an alphabet, if it is not empty: @c nullptr stands for the used symbols.
std::optional<EnumAlphabet>
	numbered_alphabet(const AlphabetPartition& partition, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return std::nullopt; }
	return EnumAlphabet{partition.to_symbols(alphabet)};
}

const Alphabet* get_pointer(const std::optional<EnumAlphabet>& alphabet) {
	return alphabet.has_value() ? &*alphabet : nullptr;
}

/// Does @p params select the antichain inclusion, which runs on the intervals?
bool uses_antichains(const ParameterMap& params) {
	return utils::haskey(params, "algorithm") && params.at("algorithm") == "antichains";
}

/// An epsilon-free view of @p aut, stored in @p storage only when @p aut has epsilon transitions.
const NfaIntv& epsilon_free(const NfaIntv& aut, NfaIntv& storage) {
	// EPSILON is the largest symbol and never shares an entry, so it can only be the last entry of a post.
	for (State state{0}; state < aut.delta.num_of_states(); ++state) {
		const std::span<const IntervalPost::Entry> entries{aut.delta[state].entries()};
		if (!entries.empty() && entries.back().lo == EPSILON) {
			storage = remove_epsilon(aut);
			return storage;
		}
	}
	return aut;
}
} // namespace
} // namespace mata::nfaintv

using namespace mata::nfaintv;

NfaIntv mata::nfaintv::union_nondet(const NfaIntv& lhs, const NfaIntv& rhs) {
	const AlphabetPartition partition{{lhs, rhs}};
	return partition.from_nfa(nfa::union_nondet(partition.to_nfa(lhs), partition.to_nfa(rhs)));
}

NfaIntv mata::nfaintv::union_nondet(NfaIntv&& lhs, const NfaIntv& rhs) {
	const AlphabetPartition partition{{lhs, rhs}};
	Nfa numbered_lhs{partition.to_nfa(lhs)};
	const Nfa numbered_rhs{partition.to_nfa(rhs)};
	// Both operands are numbered before, so an aliased rhs is not lost.
	lhs.clear();
	return partition.from_nfa(nfa::union_nondet(std::move(numbered_lhs), numbered_rhs));
}

NfaIntv mata::nfaintv::union_nondet(NfaIntv&& lhs, NfaIntv&& rhs) {
	const AlphabetPartition partition{{lhs, rhs}};
	Nfa numbered_lhs{partition.to_nfa(lhs)};
	Nfa numbered_rhs{partition.to_nfa(rhs)};
	lhs.clear();
	rhs.clear();
	return partition.from_nfa(nfa::union_nondet(std::move(numbered_lhs), std::move(numbered_rhs)));
}

NfaIntv mata::nfaintv::union_det_complete(const NfaIntv& lhs, const NfaIntv& rhs) {
	const AlphabetPartition partition{{lhs, rhs}};
	return partition.from_nfa(nfa::union_det_complete(partition.to_nfa(lhs), partition.to_nfa(rhs)));
}

NfaIntv mata::nfaintv::product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const ProductFinalStateCondition final_condition,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* const prod_map
) {
	// The same shortcuts and final states as mata::nfa::product().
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
	if (final_condition == ProductFinalStateCondition::And) {
		if (lhs.initial.empty() || lhs.final.empty() || rhs.initial.empty() || rhs.final.empty()) { return NfaIntv{}; }
		return algorithms::product(
			lhs, rhs,
			[&](const State lhs_state, const State rhs_state) {
				return lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state);
			},
			first_epsilon, prod_map
		);
	}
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

NfaIntv mata::nfaintv::intersection(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* const prod_map
) {
	return product(lhs, rhs, ProductFinalStateCondition::And, first_epsilon, prod_map);
}

NfaIntv mata::nfaintv::left_quotient(const NfaIntv& aut, const NfaIntv& prefixes, const Symbol first_epsilon) {
	Interval cut{};
	const AlphabetPartition partition{{aut, prefixes}, one_sided_epsilons(first_epsilon, cut)};
	return partition.from_nfa(
		nfa::left_quotient(partition.to_nfa(aut), partition.to_nfa(prefixes), partition.number(first_epsilon))
	);
}

NfaIntv mata::nfaintv::left_quotient(NfaIntv&& aut, const NfaIntv& prefixes, const Symbol first_epsilon) {
	Interval cut{};
	const AlphabetPartition partition{{aut, prefixes}, one_sided_epsilons(first_epsilon, cut)};
	Nfa numbered{partition.to_nfa(aut)};
	const Nfa numbered_prefixes{partition.to_nfa(prefixes)};
	aut.clear();
	return partition.from_nfa(
		nfa::left_quotient(std::move(numbered), numbered_prefixes, partition.number(first_epsilon))
	);
}

NfaIntv mata::nfaintv::right_quotient(const NfaIntv& aut, const NfaIntv& suffixes, const Symbol first_epsilon) {
	Interval cut{};
	const AlphabetPartition partition{{aut, suffixes}, one_sided_epsilons(first_epsilon, cut)};
	return partition.from_nfa(
		nfa::right_quotient(partition.to_nfa(aut), partition.to_nfa(suffixes), partition.number(first_epsilon))
	);
}

NfaIntv mata::nfaintv::right_quotient(NfaIntv&& aut, const NfaIntv& suffixes, const Symbol first_epsilon) {
	Interval cut{};
	const AlphabetPartition partition{{aut, suffixes}, one_sided_epsilons(first_epsilon, cut)};
	Nfa numbered{partition.to_nfa(aut)};
	const Nfa numbered_suffixes{partition.to_nfa(suffixes)};
	aut.clear();
	return partition.from_nfa(
		nfa::right_quotient(std::move(numbered), numbered_suffixes, partition.number(first_epsilon))
	);
}

NfaIntv mata::nfaintv::concatenate(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	const AlphabetPartition partition{{lhs, rhs}};
	return partition.from_nfa(
		nfa::concatenate(
			partition.to_nfa(lhs), partition.to_nfa(rhs), use_epsilon, lhs_state_renaming, rhs_state_renaming
		)
	);
}

NfaIntv mata::nfaintv::concatenate(
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	const AlphabetPartition partition{{lhs, rhs}};
	Nfa numbered_lhs{partition.to_nfa(lhs)};
	const Nfa numbered_rhs{partition.to_nfa(rhs)};
	lhs.clear();
	return partition.from_nfa(
		nfa::concatenate(std::move(numbered_lhs), numbered_rhs, use_epsilon, lhs_state_renaming, rhs_state_renaming)
	);
}

NfaIntv mata::nfaintv::concatenate(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	const AlphabetPartition partition{{lhs, rhs}};
	Nfa numbered_lhs{partition.to_nfa(lhs)};
	Nfa numbered_rhs{partition.to_nfa(rhs)};
	lhs.clear();
	rhs.clear();
	return partition.from_nfa(
		nfa::concatenate(
			std::move(numbered_lhs), std::move(numbered_rhs), use_epsilon, lhs_state_renaming, rhs_state_renaming
		)
	);
}

NfaIntv mata::nfaintv::concatenate_nth_power(NfaIntv nfa_to_concatenate, const unsigned power) {
	const AlphabetPartition partition{{nfa_to_concatenate}};
	Nfa numbered{partition.to_nfa(nfa_to_concatenate)};
	nfa_to_concatenate.clear();
	return partition.from_nfa(nfa::concatenate_nth_power(std::move(numbered), power));
}

NfaIntv mata::nfaintv::complement(
	const NfaIntv& aut, const std::span<const Interval> alphabet, const ParameterMap& params
) {
	const AlphabetPartition partition{{aut}, alphabet};
	const Nfa numbered{partition.to_nfa(aut)};
	return partition.from_nfa(nfa::complement(numbered, complement_symbols(partition, alphabet, numbered), params));
}

NfaIntv mata::nfaintv::complement(NfaIntv&& aut, const std::span<const Interval> alphabet, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}, alphabet};
	Nfa numbered{partition.to_nfa(aut)};
	aut.clear();
	const utils::OrdVector<Symbol> symbols{complement_symbols(partition, alphabet, numbered)};
	return partition.from_nfa(nfa::complement(std::move(numbered), symbols, params));
}

NfaIntv mata::nfaintv::minimize(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::minimize(partition.to_nfa(aut), params));
}

NfaIntv mata::nfaintv::collapse_by_length(const NfaIntv& aut, const size_t length, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::collapse_by_length(partition.to_nfa(aut), length, params));
}

NfaIntv mata::nfaintv::collapse_by_predicates(
	const NfaIntv& aut, const std::initializer_list<NfaIntv> predicates, const ParameterMap& params
) {
	std::vector<const NfaIntv*> view{};
	view.reserve(predicates.size());
	for (const NfaIntv& predicate : predicates) { view.push_back(&predicate); }
	return collapse_by_predicates(aut, std::span<const NfaIntv* const>{view}, params);
}

NfaIntv mata::nfaintv::collapse_by_predicates(
	const NfaIntv& aut, const std::vector<NfaIntv>& predicates, const ParameterMap& params
) {
	std::vector<const NfaIntv*> view{};
	view.reserve(predicates.size());
	for (const NfaIntv& predicate : predicates) { view.push_back(&predicate); }
	return collapse_by_predicates(aut, std::span<const NfaIntv* const>{view}, params);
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
	std::vector<const Nfa*> view{};
	view.reserve(numbered_predicates.size());
	for (const Nfa& predicate : numbered_predicates) { view.push_back(&predicate); }
	return partition.from_nfa(
		nfa::collapse_by_predicates(partition.to_nfa(aut), std::span<const Nfa* const>{view}, params)
	);
}

NfaIntv mata::nfaintv::determinize(
	const NfaIntv& aut,
	std::unordered_map<StateSet, State>* const subset_map,
	std::optional<std::function<bool(const NfaIntv&, State, const StateSet&)>> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols,
	const ParameterMap& params
) {
	const AlphabetPartition partition{
		{aut},
		restrict_to_symbols != nullptr ? std::span<const Interval>{*restrict_to_symbols} : std::span<const Interval>{}
	};
	std::optional<utils::OrdVector<Symbol>> numbered_restriction{};
	if (restrict_to_symbols != nullptr) { numbered_restriction = partition.to_symbols(*restrict_to_symbols); }
	std::optional<std::function<bool(const Nfa&, State, const StateSet&)>> numbered_discover{};
	if (macrostate_discover.has_value()) {
		numbered_discover = [&](const Nfa& partial, const State state, const StateSet& macrostate) {
			return (*macrostate_discover)(partition.from_nfa(partial), state, macrostate);
		};
	}
	return partition.from_nfa(
		nfa::determinize(
			partition.to_nfa(aut), subset_map, std::move(numbered_discover),
			numbered_restriction.has_value() ? &*numbered_restriction : nullptr, params
		)
	);
}

NfaIntv mata::nfaintv::as_dfa(const NfaIntv& aut) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::as_dfa(partition.to_nfa(aut)));
}

NfaIntv mata::nfaintv::as_dfa(NfaIntv&& aut) {
	const AlphabetPartition partition{{aut}};
	Nfa numbered{partition.to_nfa(aut)};
	aut.clear();
	return partition.from_nfa(nfa::as_dfa(std::move(numbered)));
}

NfaIntv mata::nfaintv::reduce(const NfaIntv& aut, StateRenaming* const state_renaming, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::reduce(partition.to_nfa(aut), state_renaming, params));
}

bool mata::nfaintv::is_included(
	const NfaIntv& smaller,
	const NfaIntv& bigger,
	Run* const cex,
	const std::span<const Interval> alphabet,
	const ParameterMap& params
) {
	if (uses_antichains(params)) {
		// As mata::nfa::is_included(): epsilon is removed first; the alphabet does not matter.
		NfaIntv smaller_storage{};
		NfaIntv bigger_storage{};
		return algorithms::is_included_antichains(
			epsilon_free(smaller, smaller_storage), epsilon_free(bigger, bigger_storage), {}, cex
		);
	}
	const AlphabetPartition partition{{smaller, bigger}, alphabet};
	const std::optional<EnumAlphabet> numbers{numbered_alphabet(partition, alphabet)};
	Run numbered_cex{};
	const bool included{nfa::is_included(
		partition.to_nfa(smaller), partition.to_nfa(bigger), cex != nullptr ? &numbered_cex : nullptr,
		get_pointer(numbers), params
	)};
	if (!included && cex != nullptr) { write_run(partition, std::move(numbered_cex), *cex); }
	return included;
}

bool mata::nfaintv::are_equivalent(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::span<const Interval> alphabet,
	const ParameterMap& params,
	Run* const cex
) {
	if (uses_antichains(params)) {
		NfaIntv lhs_storage{};
		NfaIntv rhs_storage{};
		return algorithms::are_equivalent_epsilon_as_symbol(
			epsilon_free(lhs, lhs_storage), epsilon_free(rhs, rhs_storage), {}, params, cex
		);
	}
	const AlphabetPartition partition{{lhs, rhs}, alphabet};
	const std::optional<EnumAlphabet> numbers{numbered_alphabet(partition, alphabet)};
	Run numbered_cex{};
	const bool equivalent{nfa::are_equivalent(
		partition.to_nfa(lhs), partition.to_nfa(rhs), get_pointer(numbers), params,
		cex != nullptr ? &numbered_cex : nullptr
	)};
	if (!equivalent && cex != nullptr) { write_run(partition, std::move(numbered_cex), *cex); }
	return equivalent;
}

bool mata::nfaintv::are_equivalent(const NfaIntv& lhs, const NfaIntv& rhs, const ParameterMap& params, Run* const cex) {
	return are_equivalent(lhs, rhs, std::span<const Interval>{}, params, cex);
}

NfaIntv mata::nfaintv::revert(const NfaIntv& aut) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::revert(partition.to_nfa(aut)));
}

NfaIntv mata::nfaintv::remove_epsilon(const NfaIntv& aut, const Symbol epsilon) {
	const Interval epsilon_interval{epsilon};
	const AlphabetPartition partition{{aut}, std::span<const Interval>{&epsilon_interval, 1}};
	return partition.from_nfa(nfa::remove_epsilon(partition.to_nfa(aut), partition.number(epsilon)));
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
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::trim(partition.to_nfa(aut), state_renaming, initial_states, final_states));
}

std::ostream& mata::nfaintv::operator<<(std::ostream& os, const NfaIntv& nfa) {
	print_to_mata(nfa, os);
	return os;
}
