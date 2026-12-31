/** @file
 * @brief Abstractions of NFAs, which merge states with the same predicates or bounded languages.
 */

#include <algorithm>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>

#include "../ffi/bridge/reduce.hh"
#include "../ffi/check.hh"
#include "../parameter.hh"
#include "mata/nfa/nfa.hh"

using mata::nfa::Nfa;
using mata::nfa::ReductionDirection;

namespace {
/// The body of the overloads for lists of automata.
Nfa collapse_by(const Nfa& aut, const std::span<const Nfa> predicates, const mata::ParameterMap& params) {
	std::vector<const Nfa*> pointers{};
	pointers.reserve(predicates.size());
	for (const Nfa& predicate : predicates) { pointers.push_back(&predicate); }
	return collapse_by_predicates(aut, std::span<const Nfa* const>{pointers}, params);
}

/// Whether @p key is set to @p other in @p params and not to @p usual, the default.
bool is_set_to(
	const mata::ParameterMap& params,
	const char* const key,
	const std::string& usual,
	const std::string& other,
	const std::string& function
) {
	const std::string value{mata::parameter::value_or(params, key, usual)};
	if (value != usual && value != other) {
		throw std::invalid_argument(function + ": unknown \"" + key + "\": " + value);
	}
	return value == other;
}

ReductionDirection direction_of(const mata::ParameterMap& params, const std::string& function) {
	return is_set_to(params, "direction", "forward", "backward", function) ? ReductionDirection::Backward
																		   : ReductionDirection::Forward;
}
} // namespace

Nfa mata::nfa::collapse_by_length(const Nfa& aut, const size_t length, const ParameterMap& params) {
	const bool has_traces{is_set_to(params, "languages", "words", "traces", __func__)};
	const ReductionDirection direction{direction_of(params, __func__)};
	Nfa result{};
	ffi::check(
		ffi::collapse_by_length(
			aut, length, has_traces ? ffi::BoundedWords::Readable : ffi::BoundedWords::Accepted, direction, result
		)
	);
	result.alphabet = aut.alphabet;
	return result;
}

Nfa mata::nfa::collapse_by_predicates(
	const Nfa& aut, std::initializer_list<Nfa> predicates, const ParameterMap& params
) {
	return collapse_by(aut, {predicates.begin(), predicates.size()}, params);
}

Nfa mata::nfa::collapse_by_predicates(const Nfa& aut, const std::vector<Nfa>& predicates, const ParameterMap& params) {
	return collapse_by(aut, predicates, params);
}

Nfa mata::nfa::collapse_by_predicates(
	const Nfa& aut, std::span<const Nfa* const> predicates, const ParameterMap& params
) {
	const bool has_languages{is_set_to(params, "granularity", "states", "languages", __func__)};
	const ReductionDirection direction{direction_of(params, __func__)};
	if (std::ranges::any_of(predicates, [](const Nfa* predicate) { return predicate == nullptr; })) {
		throw std::invalid_argument(std::string(__func__) + ": null predicate");
	}
	const std::vector<const AutomatonBase<Delta>*> automata(predicates.begin(), predicates.end());
	Nfa result{};
	ffi::check(ffi::collapse_by_predicates(aut, automata, has_languages, direction, result));
	result.alphabet = aut.alphabet;
	return result;
}
