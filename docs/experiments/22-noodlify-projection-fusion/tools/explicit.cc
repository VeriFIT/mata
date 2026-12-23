// EXP-22: the explicit projections of noodlification.cc's TransducerElements, base formula vs fused construction.
// The candidate is a copy of explicit-fusion.patch's projections(); -DPRE_REDUCE selects
// explicit-fusion-pre-reduce.patch. Prints a language check on random transducers, then per case the mean time of
// base and candidate, interleaved over three rounds, and the result sizes.
#include <array>
#include <chrono>
#include <cstdio>
#include <random>
#include <utility>

#include "mata/nfa/nfa.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"

using namespace mata;
using namespace mata::nfa;
using mata::nft::Nft;

namespace {

std::pair<Nfa, Nfa> base_projections(const Nft& transducer) {
	return {
		nfa::reduce(nfa::remove_epsilon(nft::project_to(transducer, 0).to_nfa_move())),
		nfa::reduce(nfa::remove_epsilon(nft::project_to(transducer, 1).to_nfa_move())),
	};
}

std::pair<Nfa, Nfa> candidate_projections(const Nft& transducer) {
	std::array<Nfa, 2> projected{
		Nfa{transducer.num_of_states(), transducer.initial, transducer.final},
		Nfa{transducer.num_of_states(), transducer.initial, transducer.final},
	};
	std::array<bool, 2> has_epsilon{false, false};
	for (State source{0}, num_of_states{static_cast<State>(transducer.num_of_states())}; source < num_of_states;
		 ++source) {
		if (transducer.levels[source] != nft::DEFAULT_LEVEL) { continue; }
		std::array<StatePost, 2> posts{};
		for (const SymbolPost& first : transducer.delta[source]) {
			for (const State target : first.targets) {
				if (transducer.levels[target] == nft::DEFAULT_LEVEL) {
					for (size_t level{0}; level < 2; ++level) {
						has_epsilon[level] = has_epsilon[level] || first.symbol == EPSILON;
						if (auto found{posts[level].find(first.symbol)}; found != posts[level].end()) {
							found->insert(target);
						} else {
							posts[level].insert(SymbolPost{first.symbol, target});
						}
					}
					continue;
				}
				for (const SymbolPost& second : transducer.delta[target]) {
					for (size_t level{0}; level < 2; ++level) {
						const Symbol symbol{level == 0 ? first.symbol : second.symbol};
						has_epsilon[level] = has_epsilon[level] || symbol == EPSILON;
						if (auto found{posts[level].find(symbol)}; found != posts[level].end()) {
							found->insert(second.targets);
						} else {
							posts[level].insert(SymbolPost{symbol, second.targets});
						}
					}
				}
			}
		}
		for (size_t level{0}; level < 2; ++level) {
			projected[level].delta.mutable_state_post(source) = std::move(posts[level]);
		}
	}
	std::array<Nfa, 2> reduced{Nfa{}, Nfa{}};
	for (size_t level{0}; level < 2; ++level) {
		projected[level].trim();
#ifdef PRE_REDUCE
		if (has_epsilon[level]) { projected[level] = nfa::remove_epsilon(nfa::reduce(projected[level])); }
#else
		if (has_epsilon[level]) { projected[level] = nfa::remove_epsilon(projected[level]); }
#endif
		reduced[level] = nfa::reduce(projected[level]);
	}
	return {std::move(reduced[0]), std::move(reduced[1])};
}

// Level-0 states are even and level-1 states odd; every edge alternates parity, as segments of noodlification do.
Nft random_transducer(std::mt19937& rng, State pairs, size_t out_degree, Symbol alphabet, double eps) {
	Nfa nfa{2 * pairs};
	std::uniform_int_distribution<State> pick{0, pairs - 1};
	std::uniform_int_distribution<Symbol> sym{0, alphabet - 1};
	std::bernoulli_distribution is_eps{eps};
	for (State p{0}; p < pairs; ++p) {
		for (size_t k{0}; k < out_degree; ++k) {
			nfa.delta.add(2 * p, is_eps(rng) ? EPSILON : sym(rng), 2 * pick(rng) + 1);
			nfa.delta.add(2 * p + 1, is_eps(rng) ? EPSILON : sym(rng), 2 * pick(rng));
		}
		if (p % 7 == 0) { nfa.final.insert(2 * p); }
	}
	nfa.initial.insert(0);
	return nft::builder::from_nfa_with_levels_advancing(std::move(nfa), 2);
}

template <typename F> double mean_ms(F&& f, int reps) {
	const auto start{std::chrono::steady_clock::now()};
	for (int r{0}; r < reps; ++r) { f(); }
	return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count() / reps;
}

} // namespace

int main() {
	std::mt19937 rng{42};
	for (int i{0}; i < 300; ++i) {
		const Nft t{
			random_transducer(rng, 2 + static_cast<State>(i % 12), 1 + static_cast<size_t>(i % 3), 3, (i % 4) * 0.15)
		};
		const auto [a0, a1]{base_projections(t)};
		const auto [b0, b1]{candidate_projections(t)};
		if (!are_equivalent(a0, b0) || !are_equivalent(a1, b1)) {
			std::printf("language mismatch at %d\n", i);
			return 1;
		}
	}
	std::printf("languages: 300 equal\n");
	struct Case {
		State pairs;
		size_t degree;
		Symbol alphabet;
		double eps;
		int reps;
	};
	for (const Case c :
		 {Case{20, 2, 4, 0.0, 2'000}, Case{20, 2, 4, 0.2, 2'000}, Case{200, 2, 8, 0.0, 200}, Case{200, 2, 8, 0.2, 200},
		  Case{2'000, 2, 16, 0.0, 20}, Case{2'000, 3, 16, 0.1, 20}}) {
		std::mt19937 case_rng{7};
		const Nft t{random_transducer(case_rng, c.pairs, c.degree, c.alphabet, c.eps)};
		double base_ms{0}, candidate_ms{0};
		for (int round{0}; round < 3; ++round) {
			base_ms += mean_ms(
				[&] {
					volatile auto r{base_projections(t).first.num_of_states()};
					(void) r;
				},
				c.reps
			);
			candidate_ms += mean_ms(
				[&] {
					volatile auto r{candidate_projections(t).first.num_of_states()};
					(void) r;
				},
				c.reps
			);
		}
		const auto [a0, a1]{base_projections(t)};
		const auto [b0, b1]{candidate_projections(t)};
		std::printf(
			"pairs=%u deg=%zu eps=%.1f base=%.4fms candidate=%.4fms ratio=%.3f states base=%zu/%zu "
			"candidate=%zu/%zu\n",
			c.pairs, c.degree, c.eps, base_ms / 3, candidate_ms / 3, candidate_ms / base_ms, a0.num_of_states(),
			a1.num_of_states(), b0.num_of_states(), b1.num_of_states()
		);
	}
}
