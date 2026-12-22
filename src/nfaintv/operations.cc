/** @file
 * @brief Operations on interval NFAs. Products, antichain inclusion, symbol-blind operations, determinization and
 *  complement run on the intervals; the other operations run on @c mata::nfa::Nfa through an @c AlphabetPartition.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nfaintv/nfaintv.hh"

#include "subset-construction.hh"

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

/// The alphabet of a complement: @p alphabet, or the ordinary intervals used by @p aut when it is empty.
std::vector<Interval> complement_alphabet(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return internal::normalized({alphabet.begin(), alphabet.end()}); }
	std::vector<Interval> used{aut.get_used_intervals()};
	if (!used.empty() && used.back().is_epsilon()) { used.pop_back(); }
	return used;
}

/// Is the classical complement selected by @p params rather than Brzozowski's? Throws as mata for other values.
bool is_classical_complement(const ParameterMap& params) {
	if (!utils::haskey(params, "algorithm")) {
		throw std::runtime_error(
			"complement requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			utils::to_string(params)
		);
	}
	const std::string& algorithm{params.at("algorithm")};
	if (algorithm == "classical") { return true; }
	if (algorithm == "brzozowski") { return false; }
	throw std::runtime_error("complement received an unknown value of the \"algorithm\" key: " + algorithm);
}

/// Do @p params select a determinization without reduction, which runs on the intervals?
bool is_native_determinization(const NfaIntv& aut, const ParameterMap& params) {
	if (utils::haskey(params, "reduction") && params.at("reduction") != "none") { return false; }
	if (aut.is_deterministic()) { return true; }
	return utils::haskey(params, "algorithm") && params.at("algorithm") == "classical";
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
	NfaIntv result{lhs};
	result.unite_nondet_with(rhs);
	return result;
}

NfaIntv mata::nfaintv::union_nondet(NfaIntv&& lhs, const NfaIntv& rhs) {
	// Aliased operands: snapshot `rhs` before `lhs` is consumed.
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), NfaIntv{rhs}); }
	NfaIntv result{std::move(lhs)};
	result.unite_nondet_with(rhs);
	return result;
}

NfaIntv mata::nfaintv::union_nondet(NfaIntv&& lhs, NfaIntv&& rhs) {
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), NfaIntv{rhs}); }
	NfaIntv result{std::move(lhs)};
	result.unite_nondet_with(std::move(rhs));
	return result;
}

NfaIntv mata::nfaintv::union_det_complete(const NfaIntv& lhs, const NfaIntv& rhs) {
	if (!lhs.is_deterministic() || !rhs.is_deterministic()) {
		throw std::invalid_argument{"union_det_complete requires deterministic automata."};
	}
	if (!lhs.is_complete() || !rhs.is_complete()) {
		throw std::invalid_argument{"union_det_complete requires complete automata."};
	}
	return product(lhs, rhs, ProductFinalStateCondition::Or, EPSILON);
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
	return algorithms::concatenate_eps(lhs, rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

NfaIntv mata::nfaintv::concatenate(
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

NfaIntv mata::nfaintv::concatenate(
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

NfaIntv mata::nfaintv::concatenate_nth_power(NfaIntv nfa_to_concatenate, unsigned power) {
	if (power == 0) { return builder::create_empty_string_nfa(); }
	// Exponentiation by squaring, as mata::nfa::concatenate_nth_power().
	NfaIntv result{builder::create_empty_string_nfa()};
	NfaIntv base{std::move(nfa_to_concatenate)};
	while (power > 0) {
		if ((power & 1U) != 0) { result.concatenate(base); }
		power >>= 1;
		if (power != 0) { base.concatenate(base); }
	}
	return result;
}

NfaIntv mata::nfaintv::complement(
	const NfaIntv& aut, const std::span<const Interval> alphabet, const ParameterMap& params
) {
	const std::vector<Interval> symbols{complement_alphabet(aut, alphabet)};
	if (is_classical_complement(params)) { return internal::complement_classical(aut, symbols); }
	return internal::complement_brzozowski(aut, symbols);
}

NfaIntv mata::nfaintv::complement(NfaIntv&& aut, const std::span<const Interval> alphabet, const ParameterMap& params) {
	const std::vector<Interval> symbols{complement_alphabet(aut, alphabet)};
	NfaIntv result{
		is_classical_complement(params) ? internal::complement_classical(std::move(aut), symbols)
										: internal::complement_brzozowski(aut, symbols)
	};
	aut.clear();
	return result;
}

NfaIntv mata::nfaintv::minimize(const NfaIntv& aut, const ParameterMap& params) {
	if (!utils::haskey(params, "algorithm")) {
		throw std::runtime_error(
			"minimize requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			utils::to_string(params)
		);
	}
	const std::string& algorithm{params.at("algorithm")};
	if (algorithm == "auto" || algorithm == "hopcroft_nondet") { return algorithms::minimize_hopcroft_nondet(aut); }
	if (algorithm == "brzozowski") { return algorithms::minimize_brzozowski(aut); }
	if (algorithm == "hopcroft") { return algorithms::minimize_hopcroft(aut); }
	throw std::runtime_error("minimize received an unknown value of the \"algorithm\" key: " + algorithm);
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
	SubsetMap* const subset_map,
	std::optional<std::function<bool(const NfaIntv&, State, const StateSet&)>> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols,
	const ParameterMap& params
) {
	// The classical construction gives four russians' DFA up to the numbering of the states.
	if (is_native_determinization(aut, params)) {
		return internal::determinize(aut, subset_map, macrostate_discover, restrict_to_symbols);
	}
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

NfaIntv mata::nfaintv::as_dfa(const NfaIntv& aut) { return aut.is_deterministic() ? aut : determinize(aut); }

NfaIntv mata::nfaintv::as_dfa(NfaIntv&& aut) {
	if (aut.is_deterministic()) { return std::move(aut); }
	return determinize(aut);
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
	// As mata::nfa::order_adjacent_markers(), with a marker possibly inside an interval of an entry: an entry splits
	//  into its markers and the intervals of the other symbols between them.
	const size_t none{markers.size()};
	const size_t num_of_ranks{markers.size() + 1};
	std::vector<std::pair<Symbol, size_t>> by_symbol{};
	for (size_t rank{0}; rank < markers.size(); ++rank) { by_symbol.emplace_back(markers[rank], rank); }
	std::ranges::sort(by_symbol);
	// Calls @p piece(interval, rank) for the pieces of @p entry in increasing order.
	const auto for_each_piece = [&](const IntervalPost::Entry& entry, auto&& piece) {
		uint64_t next{entry.lo};
		for (auto marker{std::ranges::lower_bound(by_symbol, entry.lo, {}, &std::pair<Symbol, size_t>::first)};
			 marker != by_symbol.end() && marker->first <= entry.hi; ++marker) {
			if (next < marker->first) { piece(Interval{static_cast<Symbol>(next), marker->first - 1}, none); }
			piece(Interval{marker->first}, marker->second);
			next = uint64_t{marker->first} + 1;
		}
		if (next <= entry.hi) { piece(Interval{static_cast<Symbol>(next), entry.hi}, none); }
	};
	const size_t num_of_states{aut.num_of_states()};
	std::vector<size_t> lowest_rank(num_of_states, none);
	for (State state{0}; state < num_of_states; ++state) {
		for (const IntervalPost::Entry& entry : aut.delta[state]) {
			for_each_piece(entry, [&](Interval, const size_t rank) {
				lowest_rank[state] = std::min(lowest_rank[state], rank);
			});
		}
	}

	NfaIntv result{};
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
	IntervalPostBuilder builder{};
	while (!worklist.empty()) {
		const auto [state, last_rank]{worklist.back()};
		worklist.pop_back();
		const State source{copy_of[state * num_of_ranks + last_rank]};
		for (const IntervalPost::Entry& entry : aut.delta[state]) {
			for_each_piece(entry, [&](const Interval interval, const size_t rank) {
				if (rank != none && last_rank != none && rank < last_rank) { return; }
				for (const State target : entry.targets) {
					builder.add(interval, copy(target, lowest_rank[target] < rank ? rank : none));
				}
			});
		}
		if (!builder.empty()) { result.delta.mutable_post(source) = builder.build(); }
	}
	result.trim();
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
	const utils::SparseSet<State>& used_initial{initial_states.has_value() ? initial_states->get() : aut.initial};
	const utils::SparseSet<State>& used_final{final_states.has_value() ? final_states->get() : aut.final};
	const BoolVector useful_states{aut.get_useful_states(used_initial, used_final)};
	std::vector<State> renaming(useful_states.size());
	for (State new_state{0}, orig_state{0}; orig_state < useful_states.size(); ++orig_state) {
		if (useful_states[orig_state]) { renaming[orig_state] = new_state++; }
	}

	// Built from the useful states, as mata::nfa::trim(): copying and trimming in place copies every transition.
	NfaIntv result{};
	result.delta = aut.delta.defragmented(useful_states, renaming);
	result.initial = used_initial;
	result.final = used_final;
	const auto is_state_useful{[&](const State state) { return state < useful_states.size() && useful_states[state]; }};
	const auto rename_state{[&](const State state) { return renaming[state]; }};
	for (utils::SparseSet<State>* const states : {&result.initial, &result.final}) {
		states->filter(is_state_useful);
		states->rename(rename_state);
		states->truncate();
	}
	if (state_renaming != nullptr) {
		state_renaming->clear();
		state_renaming->reserve(useful_states.size());
		for (State state{0}; state < useful_states.size(); ++state) {
			if (useful_states[state]) { (*state_renaming)[state] = renaming[state]; }
		}
	}
	return result;
}

std::ostream& mata::nfaintv::operator<<(std::ostream& os, const NfaIntv& nfa) {
	print_to_mata(nfa, os);
	return os;
}
