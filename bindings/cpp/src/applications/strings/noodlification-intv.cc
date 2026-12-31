/** @file
 * @brief Noodlification of automata and transducers over intervals.
 */

#include "mata/applications/strings.hh"
#include "mata/nfaintv/algorithms.hh"
#include "mata/nftintv/nftintv.hh"

#include "noodles.hh"

#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

namespace mata::applications::strings::seg_nfaintv {
using namespace mata::applications::strings::internal;

namespace {
using Walk = NoodleWalk<NoodleSegment>;

/// A segment of the product of a transducer, whose states keep their levels.
struct ProductSegment {
	std::shared_ptr<const NftIntv> automaton;
	State initial;
};

/// Each of @p nfas, or its minimal DFA if that is smaller.
std::vector<std::shared_ptr<NfaIntv>> minimal_if_smaller(const std::vector<std::shared_ptr<NfaIntv>>& nfas) {
	std::vector<std::shared_ptr<NfaIntv>> result{};
	result.reserve(nfas.size());
	for (const std::shared_ptr<NfaIntv>& nfa : nfas) {
		std::optional<NfaIntv> minimal{find_automaton<NfaIntv>([&](NfaIntv& found, bool& is_found) {
			return ffi::minimal_if_smaller(*nfa, found, is_found);
		})};
		result.push_back(minimal ? std::make_shared<NfaIntv>(std::move(*minimal)) : nfa);
	}
	return result;
}
} // namespace

NfaIntv NoodleSegment::to_nfa() const {
	const utils::SparseSet<State> initial_states{initial};
	return nfaintv::trim(*automaton, nullptr, initial_states, std::nullopt);
}

bool NoodleSegment::is_epsilon_only() const {
	// Every state of `automaton` reaches a final state, so a state without transitions accepts ε or nothing.
	return automaton->final.contains(initial) && automaton->delta[initial].empty();
}

std::vector<Noodle> noodlify_for_equation(
	const std::vector<std::reference_wrapper<NfaIntv>>& lhs_automata,
	const NfaIntv& rhs_automaton,
	const bool include_empty,
	const ParameterMap& params
) {
	for (NfaIntv& lhs_aut : lhs_automata) { unify_ends(lhs_aut); }
	const std::optional<NfaIntv> product{left_side_product(lhs_automata, rhs_automaton, reduction_of(params))};
	if (!product) { return {}; }
	return Walk{*product, EPSILON, include_empty}.collect_segments();
}

std::vector<NoodleWithEpsilonsCounter> noodlify_for_equation(
	const std::vector<std::shared_ptr<NfaIntv>>& lhs_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& rhs_automata,
	const bool include_empty,
	const ParameterMap& params
) {
	const std::optional<NfaIntv> product{
		equation_product(minimal_if_smaller(lhs_automata), minimal_if_smaller(rhs_automata), params)
	};
	if (!product) { return {}; }
	std::vector<NoodleWithEpsilonsCounter> noodles{Walk{*product, {EPSILON, EPSILON - 1}, include_empty}.collect()};
	if (is_enabled(params, "merge_noodles")) { return merge_noodles(std::move(noodles)); }
	return noodles;
}

std::vector<NoodleWithEpsilonsCounter> merge_noodles(std::vector<NoodleWithEpsilonsCounter> noodles) {
	return internal::merge_noodles(std::move(noodles));
}

std::vector<TransducerNoodle> noodlify_for_transducer(
	const std::shared_ptr<NftIntv>& nft,
	const std::vector<std::shared_ptr<NfaIntv>>& input_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& output_automata,
	const bool reduce_intersection,
	const bool use_homomorphic_heuristic
) {
	const std::optional<NftIntv> product{transducer_product<NftIntv>(
		nft, minimal_if_smaller(input_automata), minimal_if_smaller(output_automata),
		{.is_reduced = reduce_intersection, .splits_input = use_homomorphic_heuristic}
	)};
	if (!product) { return {}; }
	return TransducerElements<TransducerNoodleElement, ProductSegment>{}.make_all(*product);
}

bool is_nft_homomorphic(const NftIntv& nft) {
	bool result{false};
	ffi::check(ffi::reads_in_one_state(nft, result));
	return result;
}

} // namespace mata::applications::strings::seg_nfaintv
