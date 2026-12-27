#include <unordered_map>
#include <utility>

#include "glue.hh"
#include "mata/nfa/algorithms.hh"

extern "C" {

Nfa* mcb_intersection(const Nfa* lhs, const Nfa* rhs) {
	return boxed([&] { return mata::nfa::intersection(*lhs, *rhs); });
}

uint32_t* mcb_product_with_map(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return guarded(
		[&] {
			using Pair = std::pair<mata::State, mata::State>;
			std::unordered_map<Pair, mata::State, mata::utils::PairHash<mata::State, mata::State>> map;
			const Nfa result = mata::nfa::algorithms::product(
				*lhs, *rhs, [&](auto l, auto r) { return lhs->final.contains(l) && rhs->final.contains(r); },
				mata::EPSILON, &map
			);
			*len = 2 * result.num_of_states();
			auto* out = new uint32_t[*len]{};
			for (const auto& [pair, idx] : map) {
				const size_t offset = 2 * static_cast<size_t>(idx);
				out[offset] = pair.first;
				out[offset + 1] = pair.second;
			}
			return out;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_is_intersection_empty(const Nfa* lhs, const Nfa* rhs) {
	return guarded([&] { return mata::nfa::is_intersection_empty(*lhs, *rhs) ? 1 : 0; }, -1);
}

Nfa* mcb_product_or(const Nfa* lhs, const Nfa* rhs) {
	return boxed([&] { return mata::nfa::product(*lhs, *rhs, mata::nfa::ProductFinalStateCondition::Or); });
}

} // extern "C"
