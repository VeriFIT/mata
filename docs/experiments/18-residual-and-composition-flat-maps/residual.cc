// Times reduce_residual_after() or reduce_residual_with() on one input.
// usage: residual <after|with> <budget_s> <input>
// Prints: RESULT <states> <transitions> <identical_to_input> <checksum> <median_s> <runs>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <filesystem>
#include <iostream>
#include <mata/nfa/algorithms.hh>
#include <mata/nfa/builder.hh>
#include <mata/nfa/nfa.hh>
#include <string>
#include <vector>

using mata::nfa::Nfa;
using mata::nfa::State;
using Clock = std::chrono::steady_clock;

namespace {

/// FNV-1a over the states, initial and final states and the ordered transitions.
uint64_t checksum(const Nfa& aut) {
	uint64_t h{1'469'598'103'934'665'603ULL};
	const auto mix{[&](const uint64_t x) { h = (h ^ x) * 1'099'511'628'211ULL; }};
	mix(aut.num_of_states());
	for (const State q : aut.initial) { mix(q); }
	for (State q = 0; q < aut.num_of_states(); ++q) {
		mix(aut.final.contains(q) ? 1 : 0);
		if (q >= aut.delta.num_of_states()) { continue; }
		for (const auto& post : aut.delta[q]) {
			mix(post.symbol);
			for (const State target : post.targets) { mix(target); }
		}
	}
	return h;
}

} // namespace

int main(int argc, char** argv) {
	if (argc != 4) { return 2; }
	const std::string mode{argv[1]};
	const double budget{std::stod(argv[2])};
	const Nfa aut{mata::nfa::builder::parse_from_mata(std::filesystem::path{argv[3]})};
	const auto run{[&] {
		return mode == "after" ? mata::nfa::algorithms::reduce_residual_after(aut)
							   : mata::nfa::algorithms::reduce_residual_with(aut);
	}};
	const Nfa expected{run()};
	const Nfa check{run()};
	if (!expected.is_identical(check) || !mata::nfa::are_equivalent(aut, expected)) {
		std::cerr << "wrong result\n";
		return 3;
	}
	std::vector<double> times;
	const auto begin{Clock::now()};
	while (times.empty() || std::chrono::duration<double>{Clock::now() - begin}.count() < budget) {
		const auto start{Clock::now()};
		const Nfa result{run()};
		times.push_back(std::chrono::duration<double>{Clock::now() - start}.count());
		if (!result.is_identical(expected)) {
			std::cerr << "changed result\n";
			return 4;
		}
		if (times.size() >= 100) { break; }
	}
	std::ranges::sort(times);
	std::cout << "RESULT " << expected.num_of_states() << ' ' << expected.delta.num_of_transitions() << ' '
			  << (expected.is_identical(aut) ? 1 : 0) << ' ' << std::hex << checksum(expected) << std::dec << ' '
			  << times[times.size() / 2] << ' ' << times.size() << '\n';
}
