// Copying remove_epsilon(project_to(..).to_nfa_move()) vs in-place rvalue member; identical results, timing.
#include "mata/nfa/nfa.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include <chrono>
#include <cstdio>
#include <fstream>
#include <string>
using namespace mata;
static unsigned long long fnv(const nfa::Nfa& a) {
	unsigned long long h{1'469'598'103'934'665'603ULL};
	const auto mix = [&](unsigned long long x) { h = (h ^ x) * 1'099'511'628'211ULL; };
	mix(a.num_of_states());
	mix(a.delta.num_of_states());
	for (const auto s : a.initial) { mix(s); }
	mix(~0ULL);
	for (nfa::State s{0}; s < a.num_of_states(); ++s) { mix(a.final.contains(s)); }
	for (nfa::State s{0}; s < a.delta.num_of_states(); ++s) {
		for (const auto& sp : a.delta[s]) {
			mix(sp.symbol);
			for (auto t : sp.targets) { mix(t); }
			mix(~1ULL);
		}
		mix(~2ULL);
	}
	return h;
}
int main(int, char** argv) {
	std::ifstream list{argv[1]};
	std::string file;
	double base{0}, cand{0};
	size_t n{0}, diff{0};
	while (std::getline(list, file)) {
		nft::Nft t;
		try {
			t = nft::builder::parse_from_mata(std::filesystem::path{file});
		} catch (...) { continue; }
		for (nft::Level l{0}; l < 2; ++l) {
			for (int round{0}; round < 2; ++round) {
				auto s{std::chrono::steady_clock::now()};
				const nfa::Nfa a{nfa::remove_epsilon(nft::project_to(t, l).to_nfa_move())};
				base += std::chrono::duration<double>(std::chrono::steady_clock::now() - s).count();
				s = std::chrono::steady_clock::now();
				const nfa::Nfa b{nft::project_to(t, l).to_nfa_move().remove_epsilon()};
				cand += std::chrono::duration<double>(std::chrono::steady_clock::now() - s).count();
				if (round == 0) {
					++n;
					diff += fnv(a) != fnv(b) || a.initial.domain_size() != b.initial.domain_size();
				}
			}
		}
	}
	std::printf("%zu\t%zu\t%.4f\t%.4f\n", n, diff, base / 2, cand / 2);
}
