/** @file
 * @brief nfa-noodlification.cc -- Noodlification of NFAs
 */

#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <ranges>
#include <set>
#include <span>
#include <stdexcept>
#include <string>
#include <unordered_set>
#include <utility>
#include <vector>

#include "mata/applications/strings.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/utils.hh"

#include "noodles.hh"

using namespace mata::applications::strings;
using namespace mata::applications::strings::internal;

Nfa seg_nfa::NoodleSegment::to_nfa() const {
	const utils::SparseSet<State> initial_states{initial};
	return trim(*automaton, nullptr, initial_states, std::nullopt);
}

bool seg_nfa::NoodleSegment::is_epsilon_only() const {
	// Every state of `automaton` reaches a final state, so a state without transitions accepts ε or nothing. `empty()`
	//  stops at the first non-empty symbol post; trim() and the simulation quotient create no symbol post without
	//  targets.
	return automaton->final.contains(initial) && automaton->delta[initial].empty();
}

void seg_nfa::segs_one_initial_final(
	const std::vector<Nfa>& segments,
	bool include_empty,
	const State& unused_state,
	std::map<std::pair<State, State>, NoodleSegment>& out
) {
	const auto or_unused = [&](const State state) { return state == nfa::Limits::max_state ? unused_state : state; };
	ffi::AutomatonStore automata{};
	const std::function<bool(State, State, size_t, State)> add{[&](const State start, const State end,
																   const size_t automaton, const State initial) {
		out.insert_or_assign(
			{or_unused(start), or_unused(end)}, NoodleSegment{.automaton = automata[automaton], .initial = initial}
		);
		return true;
	}};
	const ffi::SegmentPartObserver observer{add, false};
	observer.check(ffi::segment_parts(addresses<Nfa>(segments), include_empty, automata, observer));
}

namespace {
using Walk = NoodleWalk<seg_nfa::NoodleSegment>;

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
template <class T> std::generator<T> no_noodles() { co_return; }
MATA_GENERATOR_COROUTINE_END
#endif
} // namespace

std::vector<seg_nfa::Noodle> seg_nfa::noodlify(const SegNfa& aut, const Symbol epsilon, const bool include_empty) {
	return Walk{aut, epsilon, include_empty}.collect_segments();
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::Noodle>
	seg_nfa::noodlify_lazy(SegNfa aut, const Symbol epsilon, const bool include_empty, const NoodleOrder order) {
	Walk walk{aut, epsilon, include_empty, order};
	while (auto noodle{walk.next_segments()}) { co_yield std::move(*noodle); }
}
MATA_GENERATOR_COROUTINE_END
#endif

std::vector<seg_nfa::NoodleWithEpsilonsCounter>
	seg_nfa::noodlify_mult_eps(const SegNfa& aut, const std::set<Symbol>& epsilons, bool include_empty) {
	return Walk{aut, epsilons, include_empty}.collect();
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::NoodleWithEpsilonsCounter>
	seg_nfa::noodlify_mult_eps_lazy(SegNfa aut, std::set<Symbol> epsilons, bool include_empty, NoodleOrder order) {
	Walk walk{aut, epsilons, include_empty, order};
	while (auto noodle{walk.next()}) { co_yield std::move(*noodle); }
}
MATA_GENERATOR_COROUTINE_END
#endif

namespace {
/// The product of the left side, concatenated over EPSILON, and @p rhs_automaton whose noodles
///  noodlify_for_equation() computes; std::nullopt if empty. Unifies the left side automata first.
std::optional<Nfa> left_side_product(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	const mata::nfa::ParameterMap& params
) {
	for (Nfa& lhs_aut : lhs_automata) { unify_ends(lhs_aut); }
	return internal::left_side_product(lhs_automata, rhs_automaton, reduction_of(params));
}

/// The same, but the left side automata are unified only if @p params ask for a reduction.
std::optional<Nfa> left_side_product(
	const std::vector<Nfa*>& lhs_automata, const Nfa& rhs_automaton, const mata::nfa::ParameterMap& params
) {
	const mata::ffi::ProductReduction reduction{reduction_of(params)};
	if (reduction != mata::ffi::ProductReduction::None) {
		for (Nfa* const lhs_aut : lhs_automata) { unify_ends(*lhs_aut); }
	}
	return internal::left_side_product(lhs_automata, rhs_automaton, reduction);
}
} // namespace

std::vector<seg_nfa::Noodle> seg_nfa::noodlify_for_equation(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty,
	const ParameterMap& params
) {
	const std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return {}; }
	return noodlify(*product, mata::nfa::EPSILON, include_empty);
}

std::vector<seg_nfa::Noodle> seg_nfa::noodlify_for_equation(
	const std::vector<Nfa*>& lhs_automata, const Nfa& rhs_automaton, bool include_empty, const ParameterMap& params
) {
	const std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return {}; }
	return noodlify(*product, mata::nfa::EPSILON, include_empty);
}

std::vector<seg_nfa::NoodleWithEpsilonsCounter> seg_nfa::noodlify_for_equation(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty,
	const ParameterMap& params
) {
	const std::optional<Nfa> product{internal::equation_product(lhs_automata, rhs_automata, params)};
	if (!product) { return {}; }
	std::vector<NoodleWithEpsilonsCounter> noodles{
		noodlify_mult_eps(*product, {mata::nfa::EPSILON, mata::nfa::EPSILON - 1}, include_empty)
	};
	if (is_enabled(params, "merge_noodles")) { return merge_noodles(std::move(noodles)); }
	return noodles;
}

std::vector<seg_nfa::NoodleWithEpsilonsCounter> seg_nfa::merge_noodles(std::vector<NoodleWithEpsilonsCounter> noodles) {
	return internal::merge_noodles(std::move(noodles));
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::NoodleWithEpsilonsCounter> seg_nfa::noodlify_for_equation_lazy(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
) {
	std::optional<Nfa> product{internal::equation_product(lhs_automata, rhs_automata, params)};
	if (!product) { return no_noodles<NoodleWithEpsilonsCounter>(); }
	return noodlify_mult_eps_lazy(
		std::move(*product), {mata::nfa::EPSILON, mata::nfa::EPSILON - 1}, include_empty, order
	);
}

std::generator<seg_nfa::Noodle> seg_nfa::noodlify_for_equation_lazy(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
) {
	std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return no_noodles<Noodle>(); }
	return noodlify_lazy(std::move(*product), mata::nfa::EPSILON, include_empty, order);
}

std::generator<seg_nfa::Noodle> seg_nfa::noodlify_for_equation_lazy(
	const std::vector<Nfa*>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
) {
	std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return no_noodles<Noodle>(); }
	return noodlify_lazy(std::move(*product), mata::nfa::EPSILON, include_empty, order);
}
MATA_GENERATOR_COROUTINE_END
#endif

seg_nfa::VisitedEpsilonsCounterVector seg_nfa::process_eps_map(const VisitedEpsilonsCounterMap& eps_cnt) {
	VisitedEpsilonsCounterVector ret;
	for (auto count : std::ranges::reverse_view(eps_cnt) | std::views::values) { ret.push_back(count); }
	return ret;
}

namespace mata::applications::strings::seg_nfa {
namespace {
using TransducerElements = internal::TransducerElements<TransducerNoodleElement, NoodleSegment>;

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<TransducerNoodle> transducer_noodles(Nfa product, const NoodleOrder order) {
	Walk noodles{product, {INPUT_DELIMITER, OUTPUT_DELIMITER}, false, order};
	TransducerElements elements{};
	while (auto noodle{noodles.next()}) { co_yield elements.make(*noodle); }
}
MATA_GENERATOR_COROUTINE_END
#endif
} // namespace

std::vector<TransducerNoodle> noodlify_for_transducer(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection,
	bool use_homomorphic_heuristic
) {
	const std::optional<Nfa> product{transducer_product<Nfa>(
		nft, input_automata, output_automata,
		{.is_reduced = reduce_intersection, .splits_input = use_homomorphic_heuristic}
	)};
	if (!product) { return {}; }
	return TransducerElements{}.make_all(*product);
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<TransducerNoodle> noodlify_for_transducer_lazy(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection,
	bool use_homomorphic_heuristic,
	NoodleOrder order
) {
	std::optional<Nfa> product{transducer_product<Nfa>(
		nft, input_automata, output_automata,
		{.is_reduced = reduce_intersection, .splits_input = use_homomorphic_heuristic}
	)};
	if (!product) { return no_noodles<TransducerNoodle>(); }
	return transducer_noodles(std::move(*product), order);
}
MATA_GENERATOR_COROUTINE_END
#endif

namespace {
#if MATA_HAS_GENERATOR_SUPPORT
template <class T> utils::LazyGenerator<T>* heap_generator(std::generator<T>&& generator) {
	return new utils::LazyGenerator<T>{std::move(generator)};
}

// A coroutine copies its by-value parameters into its frame, but keeps its by-reference ones as references. The
//  bindings create a generator in one call and take the noodles from it in later ones, so every argument the
//  reference-based lazy noodlification functions read after their first suspension has to be owned by a frame that
//  outlives the call: these coroutines own their arguments and drive those functions from their own frame.
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<Noodle> owned_noodles(
	std::vector<std::shared_ptr<Nfa>> lhs_automata,
	std::shared_ptr<Nfa> rhs_automaton,
	ParameterMap params,
	const bool include_empty,
	const NoodleOrder order
) {
	std::vector<Nfa*> lhs_pointers;
	lhs_pointers.reserve(lhs_automata.size());
	for (const std::shared_ptr<Nfa>& lhs_aut : lhs_automata) { lhs_pointers.push_back(lhs_aut.get()); }
	for (Noodle noodle : noodlify_for_equation_lazy(lhs_pointers, *rhs_automaton, include_empty, params, order)) {
		co_yield std::move(noodle);
	}
}

std::generator<NoodleWithEpsilonsCounter> owned_noodles(
	std::vector<std::shared_ptr<Nfa>> lhs_automata,
	std::vector<std::shared_ptr<Nfa>> rhs_automata,
	ParameterMap params,
	const bool include_empty,
	const NoodleOrder order
) {
	for (NoodleWithEpsilonsCounter noodle :
		 noodlify_for_equation_lazy(lhs_automata, rhs_automata, include_empty, params, order)) {
		co_yield std::move(noodle);
	}
}

std::generator<TransducerNoodle> owned_noodles(
	std::shared_ptr<Nft> nft,
	std::vector<std::shared_ptr<Nfa>> input_automata,
	std::vector<std::shared_ptr<Nfa>> output_automata,
	const bool reduce_intersection,
	const bool use_homomorphic_heuristic,
	const NoodleOrder order
) {
	for (TransducerNoodle noodle : noodlify_for_transducer_lazy(
			 nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic, order
		 )) {
		co_yield std::move(noodle);
	}
}
MATA_GENERATOR_COROUTINE_END
#else
[[noreturn]] void no_generator_support(const std::string& function) {
	throw std::runtime_error("mata was built without std::generator support, " + function + "() is unavailable");
}
#endif
} // namespace

utils::LazyGenerator<Noodle>* noodlify_lazy_ptr(
	[[maybe_unused]] const SegNfa& aut,
	[[maybe_unused]] const Symbol epsilon,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(noodlify_lazy(aut, epsilon, include_empty, order));
#else
	no_generator_support("noodlify_lazy");
#endif
}

utils::LazyGenerator<NoodleWithEpsilonsCounter>* noodlify_mult_eps_lazy_ptr(
	[[maybe_unused]] const SegNfa& aut,
	[[maybe_unused]] const std::set<Symbol>& epsilons,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(noodlify_mult_eps_lazy(aut, epsilons, include_empty, order));
#else
	no_generator_support("noodlify_mult_eps_lazy");
#endif
}

utils::LazyGenerator<Noodle>* noodlify_for_equation_lazy_ptr(
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	[[maybe_unused]] const std::shared_ptr<Nfa>& rhs_automaton,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const ParameterMap& params,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(owned_noodles(lhs_automata, rhs_automaton, params, include_empty, order));
#else
	no_generator_support("noodlify_for_equation_lazy");
#endif
}

utils::LazyGenerator<NoodleWithEpsilonsCounter>* noodlify_for_equation_lazy_ptr(
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const ParameterMap& params,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(owned_noodles(lhs_automata, rhs_automata, params, include_empty, order));
#else
	no_generator_support("noodlify_for_equation_lazy");
#endif
}

utils::LazyGenerator<TransducerNoodle>* noodlify_for_transducer_lazy_ptr(
	[[maybe_unused]] const std::shared_ptr<Nft>& nft,
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& input_automata,
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& output_automata,
	[[maybe_unused]] const bool reduce_intersection,
	[[maybe_unused]] const bool use_homomorphic_heuristic,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(
		owned_noodles(nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic, order)
	);
#else
	no_generator_support("noodlify_for_transducer_lazy");
#endif
}
} // namespace mata::applications::strings::seg_nfa
