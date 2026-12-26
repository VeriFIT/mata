#include <algorithm>
#include <vector>

#include "glue.hh"
#include "mata/nfa/algorithms.hh"

namespace {

/// The public determinization with libmata's parameters, as a user passes them.
Nfa* determinize_with_params(const Nfa* aut, const mata::nfa::ParameterMap& params) {
	return boxed([&] { return mata::nfa::determinize(*aut, nullptr, std::nullopt, nullptr, params); });
}

const mata::nfa::ParameterMap CLASSICAL_BISIMULATION{{"algorithm", "classical"}, {"reduction", "bisimulation"}};
const mata::nfa::ParameterMap CLASSICAL_SIMULATION{{"algorithm", "classical"}, {"reduction", "simulation"}};
const mata::nfa::ParameterMap CLASSICAL_ADAPTIVE{{"algorithm", "classical"}, {"reduction", "adaptive"}};
const mata::nfa::ParameterMap FOUR_RUSSIANS_BISIMULATION{{"algorithm", "four_russians"}, {"reduction", "bisimulation"}};
const mata::nfa::ParameterMap FOUR_RUSSIANS_SIMULATION{{"algorithm", "four_russians"}, {"reduction", "simulation"}};
const mata::nfa::ParameterMap FOUR_RUSSIANS_ADAPTIVE{{"algorithm", "four_russians"}, {"reduction", "adaptive"}};
const mata::nfa::ParameterMap CLASSICAL{{"algorithm", "classical"}};
const mata::nfa::ParameterMap FOUR_RUSSIANS{{"algorithm", "four_russians"}};

/// Every other used symbol, so that restricted determinization keeps a nontrivial subset of the input alphabet.
mata::utils::OrdVector<mata::Symbol> restricted_symbols(const Nfa& aut) {
	const auto used = aut.delta.get_used_symbols_vec();
	std::vector<mata::Symbol> symbols;
	for (auto it = used.begin(); it != used.end();) {
		symbols.push_back(*it++);
		if (it != used.end()) { ++it; }
	}
	return {mata::utils::sorted_unique, std::move(symbols)};
}

Nfa* determinize_restricted(const Nfa* aut, const mata::nfa::ParameterMap& params) {
	return boxed([&] {
		const auto symbols = restricted_symbols(*aut);
		return mata::nfa::determinize(*aut, nullptr, std::nullopt, &symbols, params);
	});
}

using SubsetMap = mata::SubsetMap;

uint32_t* flatten_subsets(const SubsetMap& subset_map, size_t num_states, size_t* len) {
	std::vector<const mata::StateSet*> subsets(num_states);
	for (const auto& [states, state] : subset_map) { subsets[state] = &states; }
	std::vector<uint32_t> words{static_cast<uint32_t>(subsets.size())};
	for (const auto* states : subsets) {
		words.push_back(states == nullptr ? 0U : static_cast<uint32_t>(states->size()));
		if (states != nullptr) { words.insert(words.end(), states->begin(), states->end()); }
	}
	*len = words.size();
	auto* out = new uint32_t[words.size()];
	std::ranges::copy(words, out);
	return out;
}

uint32_t* restricted_callback_map(const Nfa* aut, size_t* len, const mata::nfa::ParameterMap& params) {
	return guarded(
		[&] {
			const auto symbols = restricted_symbols(*aut);
			SubsetMap map;
			const Nfa result = mata::nfa::determinize(
				*aut, &map, [](const Nfa&, mata::State state, const mata::StateSet&) { return state < 1'023; },
				&symbols, params
			);
			return flatten_subsets(map, result.num_of_states(), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* determinize_map(const Nfa* aut, size_t* len, const mata::nfa::ParameterMap& params) {
	return guarded(
		[&] {
			SubsetMap map;
			const Nfa result = mata::nfa::determinize(*aut, &map, std::nullopt, nullptr, params);
			return flatten_subsets(map, result.num_of_states(), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // namespace

extern "C" {

Nfa* mcb_determinize_classical(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::determinize_classical(*aut); });
}

uint32_t* mcb_determinize_classical_subset_map(const Nfa* aut, size_t* len) {
	return guarded(
		[&] {
			SubsetMap subset_map;
			const Nfa result = mata::nfa::algorithms::determinize_classical(*aut, &subset_map);
			return flatten_subsets(subset_map, result.num_of_states(), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

Nfa* mcb_determinize_classical_callback(const Nfa* aut) {
	return boxed([&] {
		size_t discoveries = 0;
		return mata::nfa::algorithms::determinize_classical(
			*aut, nullptr, [&](const Nfa&, mata::State, const mata::StateSet&) { return ++discoveries < 8; }, nullptr
		);
	});
}

Nfa* mcb_determinize_restricted_classical(const Nfa* aut) { return determinize_restricted(aut, CLASSICAL); }

Nfa* mcb_determinize_restricted_four_russians(const Nfa* aut) { return determinize_restricted(aut, FOUR_RUSSIANS); }

uint32_t* mcb_determinize_observed_classical(const Nfa* aut, size_t* len) {
	return restricted_callback_map(aut, len, CLASSICAL);
}

uint32_t* mcb_determinize_observed_four_russians(const Nfa* aut, size_t* len) {
	return restricted_callback_map(aut, len, FOUR_RUSSIANS);
}

Nfa* mcb_determinize_classical_bisim(const Nfa* aut) { return determinize_with_params(aut, CLASSICAL_BISIMULATION); }

Nfa* mcb_determinize_classical_sim(const Nfa* aut) { return determinize_with_params(aut, CLASSICAL_SIMULATION); }

Nfa* mcb_determinize_classical_adaptive(const Nfa* aut) { return determinize_with_params(aut, CLASSICAL_ADAPTIVE); }

Nfa* mcb_determinize_bisim(const Nfa* aut) { return determinize_with_params(aut, FOUR_RUSSIANS_BISIMULATION); }

Nfa* mcb_determinize_sim(const Nfa* aut) { return determinize_with_params(aut, FOUR_RUSSIANS_SIMULATION); }

Nfa* mcb_determinize_adaptive(const Nfa* aut) { return determinize_with_params(aut, FOUR_RUSSIANS_ADAPTIVE); }

uint32_t* mcb_determinize_classical_bisim_map(const Nfa* aut, size_t* len) {
	return determinize_map(aut, len, CLASSICAL_BISIMULATION);
}

uint32_t* mcb_determinize_classical_sim_map(const Nfa* aut, size_t* len) {
	return determinize_map(aut, len, CLASSICAL_SIMULATION);
}

uint32_t* mcb_determinize_classical_adaptive_map(const Nfa* aut, size_t* len) {
	return determinize_map(aut, len, CLASSICAL_ADAPTIVE);
}

uint32_t* mcb_determinize_bisim_map(const Nfa* aut, size_t* len) {
	return determinize_map(aut, len, FOUR_RUSSIANS_BISIMULATION);
}

uint32_t* mcb_determinize_sim_map(const Nfa* aut, size_t* len) {
	return determinize_map(aut, len, FOUR_RUSSIANS_SIMULATION);
}

uint32_t* mcb_determinize_adaptive_map(const Nfa* aut, size_t* len) {
	return determinize_map(aut, len, FOUR_RUSSIANS_ADAPTIVE);
}

} // extern "C"
