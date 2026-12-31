/** @file
 * @brief Operations on NFAs.
 */

#include <algorithm>
#include <limits>
#include <memory>
#include <optional>
#include <type_traits>
#include <typeinfo>
#include <utility>
#include <vector>

#include <span>

#include "../combine.hh"
#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/determinize.hh"
#include "../ffi/bridge/ops.hh"
#include "../ffi/bridge/reduce.hh"
#include "../ffi/bridge/run.hh"
#include "../ffi/bridge/words.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../ffi/words.hh"
#include "../parameter.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"

#include <mata/utils/assert.hh>

using namespace mata::utils;
using namespace mata::nfa;
using mata::Symbol;
using mata::ffi::CoverRemoval;
using mata::ffi::WordWalk;

namespace {
/**
 * @brief Forward direct simulation: @c get(p, q) is true iff @c q simulates @c p.
 *
 * A final state may only be simulated by a final state.
 *
 * @tparam Relation @c Simlib::Util::BinaryRelation, or @c Simlib::Util::PartitionRelation, which takes less memory
 *  than a bit for every pair of states.
 */
template <class Relation> Relation compute_fw_direct_simulation(const Nfa& aut) {
	std::vector<size_t> block_of{};
	std::vector<size_t> first_related{};
	std::vector<size_t> related{};
	mata::ffi::check(mata::ffi::block_simulation(aut, block_of, first_related, related));
	const size_t num_of_blocks{first_related.size() - 1};
	const auto related_to = [&](const size_t block) {
		return std::span{related}.subspan(first_related[block], first_related[block + 1] - first_related[block]);
	};

	if constexpr (std::is_same_v<Relation, Simlib::Util::PartitionRelation>) {
		Relation relation{std::vector<size_t>(block_of.begin(), block_of.end())};
		for (size_t block{0}; block < num_of_blocks; ++block) {
			const auto row{related_to(block)};
			relation.add_row(row.begin(), row.end());
		}
		return relation;
	} else {
		std::vector<std::vector<State>> states_of(num_of_blocks);
		for (State q{0}; q < block_of.size(); ++q) { states_of[block_of[q]].push_back(q); }
		Relation relation{block_of.size()};
		for (State p{0}; p < block_of.size(); ++p) {
			for (const size_t block : related_to(block_of[p])) {
				for (const State q : states_of[block]) { relation.set(p, q, true); }
			}
		}
		return relation;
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

ReductionDirection parse_direction(const std::string& direction, const std::string_view function) {
	return mata::parameter::choose<ReductionDirection>(
		direction, "direction", function,
		{{"forward", ReductionDirection::Forward}, {"backward", ReductionDirection::Backward}}
	);
}

} // namespace

std::vector<State> mata::nfa::algorithms::identical_successor_classes(
	const Automaton& aut, const size_t num_of_states, const std::span<const Level> levels
) {
	std::vector<State> class_of{};
	ffi::check(ffi::identical_successor_classes(aut, num_of_states, levels, class_of));
	return class_of;
}

bool mata::nfa::Nfa::make_complete(const Alphabet* const alphabet, const std::optional<State> sink_state) {
	OrdVector<Symbol> copied_symbols{};
	return make_complete(borrow_symbols(*resolve_alphabet(alphabet), copied_symbols), sink_state);
}

bool mata::nfa::Nfa::make_complete(const OrdVector<Symbol>& symbols, const std::optional<State> sink_state) {
	if (sink_state) { num_of_states_for(*sink_state); }

	bool is_changed{false};
	ffi::check(ffi::make_complete(*this, symbols, sink_state, is_changed));
	return is_changed;
}

Nfa& mata::nfa::Nfa::remove_epsilon(const Symbol epsilon) & {
	ffi::check(ffi::remove_epsilon(*this, epsilon));
	return *this;
}

Nfa mata::nfa::remove_epsilon(const Nfa& aut, const Symbol epsilon) {
	return Nfa{aut.delta, aut.initial, aut.final, aut.alphabet}.remove_epsilon(epsilon);
}

Nfa mata::nfa::order_adjacent_markers(const Nfa& aut, const std::vector<Symbol>& markers) {
	MATA_ASSERT([&] {
		std::vector<Symbol> sorted{markers};
		std::ranges::sort(sorted);
		return std::ranges::adjacent_find(sorted) == sorted.end();
	}());
	Nfa result{};
	ffi::check(ffi::order_adjacent_markers(aut, markers, result));
	result.alphabet = aut.alphabet;
	return result;
}

Nfa mata::nfa::revert(const Nfa& aut) {
	Nfa result{};
	ffi::check(ffi::revert(aut, result));
	return result;
}

Nfa mata::nfa::fragile_revert(const Nfa& aut) { return revert(aut); }

Nfa mata::nfa::simple_revert(const Nfa& aut) { return revert(aut); }

Nfa mata::nfa::somewhat_simple_revert(const Nfa& aut) { return revert(aut); }

bool mata::nfa::Nfa::is_deterministic() const { return ffi::is_deterministic(*this); }

bool mata::nfa::Nfa::is_minimal() const {
	bool is_minimal{false};
	ffi::check(ffi::is_minimal(*this, is_minimal));
	return is_minimal;
}

bool Nfa::is_complete(const Alphabet* const alphabet) const {
	OrdVector<Symbol> copied_symbols{};
	return is_complete(borrow_symbols(*resolve_alphabet(alphabet), copied_symbols));
}

bool mata::nfa::Nfa::is_complete(const OrdVector<Symbol>& symbols) const {
	bool is_complete{false};
	ffi::check(ffi::is_complete(*this, symbols, is_complete));
	return is_complete;
}

std::pair<Run, bool> mata::nfa::Nfa::get_word_for_path(const Run& run) const {
	std::optional<Word> word{};
	ffi::check(ffi::word_for_path(*this, run.path, word));
	const bool is_found{word.has_value()};
	return {{.word = std::move(word).value_or(Word{})}, is_found};
}

StateSet mata::nfa::Nfa::read_word(const Run& run, const bool use_epsilon) const {
	std::vector<State> states{};
	ffi::check(ffi::read_word(*this, run.word, use_epsilon, states));
	return StateSet{sorted_unique, std::move(states)};
}

std::optional<State> mata::nfa::Nfa::read_word_det(const Run& run) const {
	State state{};
	bool is_found{false};
	ffi::check(ffi::read_word_deterministic(*this, run.word, state, is_found));
	return is_found ? std::optional{state} : std::nullopt;
}

bool Nfa::is_in_lang(const Run& run, const bool use_epsilon, const bool match_prefix) const {
	return is_in_lang(run.word, use_epsilon, match_prefix);
}

bool Nfa::is_in_lang(const Word& word, const bool use_epsilon, const bool match_prefix) const {
	bool is_accepted{false};
	ffi::check(ffi::accepts(*this, word, use_epsilon, match_prefix, is_accepted));
	return is_accepted;
}

Nfa mata::nfa::algorithms::minimize_brzozowski(const Nfa& aut) {
	Nfa result{};
	ffi::check(ffi::minimize_brzozowski(aut, result));
	return result;
}

Nfa mata::nfa::algorithms::minimize_hopcroft_nondet(const Nfa& aut) {
	Nfa result{};
	ffi::check(ffi::minimize(aut, result));
	// Without transitions, only the alphabet has the symbols that make_complete() on the result needs.
	if (result.delta.empty()) {
		result.alphabet = aut.alphabet;
		if (!result.final.empty()) { result.attributes = aut.attributes; }
	}
	return result;
}

Nfa mata::nfa::algorithms::minimize_auto(const Nfa& aut) { return minimize_hopcroft_nondet(aut); }

Nfa mata::nfa::minimize(const Nfa& aut, const ParameterMap& params) {
	const auto algorithm{parameter::choose<decltype(&algorithms::minimize_auto)>(
		params, "algorithm", __func__,
		{{"auto", algorithms::minimize_auto},
		 {"brzozowski", algorithms::minimize_brzozowski},
		 {"hopcroft", algorithms::minimize_hopcroft},
		 {"hopcroft_nondet", algorithms::minimize_hopcroft_nondet}}
	)};
	return algorithm(aut);
}

Nfa mata::nfa::algorithms::minimize_hopcroft(const Nfa& dfa_trimmed) {
	// Without transitions, there is nothing to refine. The copy keeps the alphabet.
	if (dfa_trimmed.delta.empty() && dfa_trimmed.initial.size() <= 1) { return Nfa{dfa_trimmed}; }
	Nfa result{};
	ffi::check(ffi::minimize_dfa(dfa_trimmed, result));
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

Nfa mata::nfa::union_nondet(const Nfa& lhs, const Nfa& rhs) { return mata::internal::union_nondet(lhs, rhs); }

Nfa mata::nfa::union_det_complete(const Nfa& lhs, const Nfa& rhs) {
	return mata::internal::union_det_complete(lhs, rhs);
}

Nfa mata::nfa::union_nondet(Nfa&& lhs, const Nfa& rhs) { return mata::internal::union_nondet(std::move(lhs), rhs); }

Nfa mata::nfa::union_nondet(Nfa&& lhs, Nfa&& rhs) {
	return mata::internal::union_nondet(std::move(lhs), std::move(rhs));
}

namespace {
/// compute_relation() as @p Relation; @p caller names the function in the errors.
template <class Relation>
Relation compute_relation_as(const Nfa& aut, const ParameterMap& params, const std::string& caller) {
	const std::string& relation{mata::parameter::required(params, "relation", caller)};
	const std::string& direction{mata::parameter::required(params, "direction", caller)};
	if (relation != "simulation" || direction != "forward") {
		mata::parameter::throw_unknown(relation, "relation", caller);
	}
	return compute_fw_direct_simulation<Relation>(aut);
}
} // namespace

Simlib::Util::BinaryRelation mata::nfa::algorithms::compute_relation(const Nfa& aut, const ParameterMap& params) {
	return compute_relation_as<Simlib::Util::BinaryRelation>(aut, params, __func__);
}

Simlib::Util::PartitionRelation
	mata::nfa::algorithms::compute_partition_relation(const Nfa& aut, const ParameterMap& params) {
	return compute_relation_as<Simlib::Util::PartitionRelation>(aut, params, __func__);
}

namespace {
Nfa residual_automaton(const Nfa& nfa, const ReductionDirection direction, const CoverRemoval removal) {
	Nfa residual{};
	mata::ffi::check(mata::ffi::residual_automaton(nfa, direction, removal, residual));
	return residual;
}
} // namespace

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
			result = residual_automaton(
				aut, direction,
				algorithm == ReductionAlgorithm::ResidualAfter ? CoverRemoval::After : CoverRemoval::During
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
	const std::string& algorithm{parameter::required(params, "algorithm", __func__)};
	if ("simulation" == algorithm) {
		return reduce(
			aut, state_renaming, ReductionAlgorithm::Simulation,
			parse_direction(parameter::value_or(params, "direction", "forward"), __func__)
		);
	}
	if ("residual" == algorithm) {
		// reduce type either 'after' or 'with' creation of residual automaton
		const std::string& type{parameter::required(params, "type", __func__)};
		// forward or backward canonical residual automaton
		const ReductionDirection direction{
			parse_direction(parameter::required(params, "direction", __func__), __func__)
		};
		const auto residual_algorithm{parameter::choose<ReductionAlgorithm>(
			type, "type", __func__,
			{{"after", ReductionAlgorithm::ResidualAfter}, {"with", ReductionAlgorithm::ResidualWith}}
		)};
		return reduce(aut, state_renaming, residual_algorithm, direction);
	}

	// The result of "sat" and "qbf" is constructed anew, its states do not correspond to the states of the original
	//  automaton.
	Nfa result;
	if ("sat" == algorithm) {
		result = algorithms::reduce_sat(
			aut, parameter::value_or(params, "type", "nfa"), parameter::value_or(params, "solver", ""),
			parameter::value_or(params, "epsilon", "letter")
		);
	} else if ("qbf" == algorithm) {
		if (const std::string type{parameter::value_or(params, "type", "nfa")}; type != "nfa") {
			throw std::runtime_error(
				std::string{__func__} + " received an unknown type of automaton for the \"qbf\" algorithm: " + type
			);
		}
		result = algorithms::reduce_qbf(
			aut, parameter::value_or(params, "solver", ""), parameter::value_or(params, "epsilon", "letter")
		);
	} else {
		parameter::throw_unknown(algorithm, "algorithm", __func__);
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

std::set<mata::Word> mata::nfa::Nfa::get_words(const size_t max_length) const {
	return WordWalk::over_all(*this, max_length, true).collect();
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
namespace {
/// @param Automaton Either a reference to an automaton that outlives the generator, or an automaton that it owns.
template <typename Automaton>
std::generator<mata::Word> generate_words(Automaton automaton, const std::optional<size_t> max_length) {
	WordWalk walk{WordWalk::over_all(automaton, max_length.value_or(std::numeric_limits<size_t>::max()), false)};
	while (const auto word{walk.next()}) { co_yield mata::Word{word->begin(), word->end()}; }
}
} // namespace

std::generator<mata::Word> mata::nfa::Nfa::get_words_lazy(const std::optional<size_t> max_length) const& {
	return generate_words<const Nfa&>(*this, max_length);
}

std::generator<mata::Word> mata::nfa::Nfa::get_words_lazy(const std::optional<size_t> max_length) && {
	return generate_words<Nfa>(std::move(*this), max_length);
}
MATA_GENERATOR_COROUTINE_END
#endif // MATA_HAS_GENERATOR_SUPPORT

OrdVector<Symbol> mata::nfa::get_symbols_to_work_with(const Nfa& nfa, const mata::Alphabet* const shared_alphabet) {
	return nfa.resolve_alphabet(shared_alphabet)->get_alphabet_symbols();
}

std::optional<mata::Word> Nfa::get_word(const std::optional<Symbol> first_epsilon) const {
	std::optional<Word> word{};
	ffi::check(ffi::find_word(*this, first_epsilon, word));
	return word;
}

std::optional<mata::Word> Nfa::get_shortest_word(const std::optional<Symbol> first_epsilon) const {
	std::optional<Word> word{};
	ffi::check(ffi::find_shortest_word(*this, first_epsilon, word));
	return word;
}

std::optional<mata::Word> Nfa::get_word_from_complement(const Alphabet* alphabet) const {
	if (are_disjoint(initial, final)) { return Word{}; }

	const std::shared_ptr<const Alphabet> resolved_alphabet{resolve_alphabet(alphabet)};
	OrdVector<Symbol> copied_symbols{};
	const OrdVector<Symbol>& symbols{borrow_symbols(*resolved_alphabet, copied_symbols)};
	std::optional<Word> word{};
	ffi::check(ffi::find_rejected_word(*this, symbols, word));
	return word;
}

Nfa mata::nfa::lang_difference(
	const Nfa& nfa_included,
	const Nfa& nfa_excluded,
	std::optional<
		std::function<bool(const Nfa&, const Nfa&, const StateSet&, const StateSet&, const State, const Nfa&)>>
		macrostate_discover
) {
	Nfa difference{};
	if (!macrostate_discover.has_value()) {
		ffi::check(ffi::difference(nfa_included, nfa_excluded, difference));
		return difference;
	}

	// The automaton under construction is a part of 'difference'.
	const std::function<bool(ffi::StateList, ffi::StateList, State, const AutomatonBase<Delta>&)> discover{
		[&](const ffi::StateList included, const ffi::StateList excluded, const State macrostate,
			const AutomatonBase<Delta>& built) {
			return (*macrostate_discover)(
				nfa_included, nfa_excluded, ffi::to_state_set(included), ffi::to_state_set(excluded), macrostate,
				static_cast<const Nfa&>(built)
			);
		}
	};
	const ffi::DifferenceObserver observer{discover, false};
	observer.check(ffi::build_difference(nfa_included, nfa_excluded, observer, difference));
	return difference;
}

std::optional<mata::Word> mata::nfa::get_word_from_lang_difference(const Nfa& nfa_included, const Nfa& nfa_excluded) {
	Nfa difference{};
	ffi::check(ffi::build_difference_until_final(nfa_included, nfa_excluded, difference));
	return difference.get_word();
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
	Nfa quotient{};
	std::vector<State> new_states{};
	const mata::BoolVector all{};
	mata::ffi::check(
		mata::ffi::quotient_by_simulation(
			aut, sim_relation, quot_proj, states == nullptr ? all : *states, quotient, new_states
		)
	);
	if (state_renaming != nullptr) { mata::internal::rename_to(new_states, *state_renaming); }
	return quotient;
}
} // namespace

Nfa mata::nfa::algorithms::reduce_simulation(
	const Nfa& aut, StateRenaming& state_renaming, const ReductionDirection direction
) {
	Nfa reduced{};
	std::vector<State> new_states{};
	ffi::check(ffi::reduce_by_simulation(aut, direction, reduced, new_states));
	mata::internal::rename_to(new_states, state_renaming);
	return reduced;
}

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
	const ReductionDirection reduction_direction{parse_direction(direction, __func__)};
	const auto removal{parameter::choose<CoverRemoval>(
		type, "type", __func__, {{"after", CoverRemoval::After}, {"with", CoverRemoval::During}}
	)};
	// state_renaming is not used: reduce() rejects any state_renaming request before performing any work.
	return residual_automaton(nfa, reduction_direction, removal);
}

Nfa mata::nfa::algorithms::reduce_residual_with(const Nfa& nfa) {
	Nfa result{};
	ffi::check(ffi::residual_subset_construction(nfa, CoverRemoval::During, result));
	return result;
}

Nfa mata::nfa::algorithms::reduce_residual_after(const Nfa& nfa) {
	Nfa result{};
	ffi::check(ffi::residual_subset_construction(nfa, CoverRemoval::After, result));
	return result;
}
