// Full reduce vs bisimulation-only reduce of explicit projections; per call: n, m, level, reduce time/states, bisim
// time/states.
#include "bisimulation-internal.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include <chrono>
#include <cstdio>
#include <fstream>
#include <string>
using namespace mata;
using namespace mata::nfa;
static Nfa merge(const Nfa& aut, const std::vector<State>& class_of, size_t k) {
	Nfa merged{k};
	std::vector<bool> built(k, false);
	for (State q{0}; q < aut.num_of_states(); ++q) {
		const State c{class_of[q]};
		if (aut.initial[q]) { merged.initial.insert(c); }
		if (built[c]) { continue; }
		built[c] = true;
		if (aut.final[q]) { merged.final.insert(c); }
		StatePost& post{merged.delta.mutable_state_post(c)};
		for (const SymbolPost& sp : aut.delta[q]) {
			std::vector<State> t;
			for (State s : sp.targets) { t.push_back(class_of[s]); }
			std::ranges::sort(t);
			t.erase(std::ranges::unique(t).begin(), t.end());
			post.push_back(SymbolPost{sp.symbol, std::span<const State>{t}});
		}
	}
	return merged;
}
static Nfa bisim_reduce(const Nfa& p) {
	const std::vector<State> ident{algorithms::identical_successor_classes(p, p.num_of_states())};
	const size_t k{p.num_of_states() == 0 ? 0 : size_t{std::ranges::max(ident)} + 1};
	const Nfa a{k == p.num_of_states() ? p : merge(p, ident, k)};
	const nfa::internal::Blocks b{nfa::internal::bisimulation(a)};
	if (b.block_of.empty() || b.first_state.size() == a.num_of_states()) { return a; }
	return merge(a, b.block_of, b.first_state.size());
}
int main(int, char** argv) {
	std::ifstream list{argv[1]};
	std::string file;
	while (std::getline(list, file)) {
		nft::Nft t;
		try {
			t = nft::builder::parse_from_mata(std::filesystem::path{file});
		} catch (...) { continue; }
		for (nft::Level l{0}; l < 2; ++l) {
			const Nfa p{nft::project_to(t, l).to_nfa_move()};
			auto s{std::chrono::steady_clock::now()};
			const Nfa r{reduce(p)};
			const double tr{std::chrono::duration<double>(std::chrono::steady_clock::now() - s).count()};
			s = std::chrono::steady_clock::now();
			const Nfa b{bisim_reduce(p)};
			const double tb{std::chrono::duration<double>(std::chrono::steady_clock::now() - s).count()};
			std::printf(
				"%s\t%d\t%zu\t%zu\t%.3e\t%zu\t%zu\t%.3e\t%zu\t%zu\n", file.c_str(), l, p.num_of_states(),
				p.delta.num_of_transitions(), tr, r.num_of_states(), r.delta.num_of_transitions(), tb,
				b.num_of_states(), b.delta.num_of_transitions()
			);
		}
	}
}
