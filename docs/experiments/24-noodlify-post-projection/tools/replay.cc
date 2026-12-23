// Replays dumped Noodler inputs. Usage: replay proj|apply <list of files> ; prints one TSV row per file.
// proj  <p.mata>:          stage times of reduce(remove_epsilon(project_to(T, l))) for l = 0, 1
// apply <a-...-nft.mata>:  stage times of Noodler's apply(nfa,...).to_nfa_move() -> trim -> remove_eps -> reduce ->
// empty
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <string>

#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"

using namespace mata;
using Clock = std::chrono::steady_clock;

static int reps{3};
static unsigned long long fnv(const nfa::Nfa& a) {
	unsigned long long h{1'469'598'103'934'665'603ULL};
	const auto mix = [&](unsigned long long x) { h = (h ^ x) * 1'099'511'628'211ULL; };
	mix(a.num_of_states());
	for (const auto s : a.initial) { mix(s); }
	mix(~0ULL);
	for (nfa::State s{0}; s < a.num_of_states(); ++s) { mix(a.final.contains(s)); }
	for (nfa::State s{0}; s < a.delta.num_of_states(); ++s) {
		for (const auto& sp : a.delta[s]) {
			mix(sp.symbol);
			for (const auto t : sp.targets) { mix(t); }
			mix(~1ULL);
		}
		mix(~2ULL);
	}
	return h;
}

static size_t num_epsilon_transitions(const nfa::Nfa& a) {
	size_t count{};
	for (nfa::State s{0}; s < a.delta.num_of_states(); ++s) {
		for (const auto& sp : a.delta[s]) {
			if (sp.symbol == EPSILON) { count += sp.targets.size(); }
		}
	}
	return count;
}

template <typename F> static double best_of(F&& f, int r = reps) {
	double best{1e30};
	for (int i{0}; i < r; ++i) {
		const auto s{Clock::now()};
		f();
		best = std::min(best, std::chrono::duration<double>(Clock::now() - s).count());
	}
	return best;
}

int main(int, char** argv) {
	const std::string mode{argv[1]};
	if (const char* r{std::getenv("REPS")}) { reps = std::atoi(r); }
	std::ifstream list{argv[2]};
	std::string file;
	while (std::getline(list, file)) {
		if (mode == "proj") {
			nft::Nft t;
			try {
				t = nft::builder::parse_from_mata(std::filesystem::path{file});
			} catch (const std::exception&) { continue; }
			std::printf("%s\t%zu", file.c_str(), t.num_of_states());
			for (nft::Level l{0}; l < 2; ++l) {
				nfa::Nfa p, e, r;
				const double tp{best_of([&] { p = nft::project_to(t, l).to_nfa_move(); })};
				const double te{best_of([&] { e = nfa::remove_epsilon(p); })};
				const double tr{best_of([&] { r = nfa::reduce(e); })};
				std::printf(
					"\t%.3e\t%.3e\t%.3e\t%zu\t%zu\t%zu\t%016llx\t%zu", tp, te, tr, p.num_of_states(), e.num_of_states(),
					r.num_of_states(), fnv(p), num_epsilon_transitions(p)
				);
			}
			std::printf("\n");
		} else {
			const std::string nfa_file{file.substr(0, file.size() - 9) + "-nfa.mata"};
			const nft::Nft t{nft::builder::parse_from_mata(std::filesystem::path{file})};
			const nfa::Nfa a{nfa::builder::parse_from_mata(std::filesystem::path{nfa_file})};
			// "-l<level><p|k><jump>-nft.mata"
			const size_t at{file.rfind("-l")};
			const nft::Level level{static_cast<nft::Level>(file[at + 2] - '0')};
			nfa::Nfa img, trimmed, eps, red;
			const double ta{best_of([&] { img = t.apply(a, level, true, nft::JumpMode::NoJump).to_nfa_move(); })};
			const double tt{best_of([&] {
				trimmed = img;
				trimmed.trim();
			})};
			const double te{best_of([&] { eps = nfa::remove_epsilon(trimmed); })};
			const double tr{best_of([&] { red = nfa::reduce(eps); })};
			bool empty{};
			const double tm{best_of([&] { empty = red.is_lang_empty(); })};
			std::printf(
				"%s\t%zu\t%zu\t%.3e\t%.3e\t%.3e\t%.3e\t%.3e\t%zu\t%zu\t%d\n", file.c_str(), t.num_of_states(),
				a.num_of_states(), ta, tt, te, tr, tm, img.num_of_states(), red.num_of_states(), empty
			);
		}
	}
}
