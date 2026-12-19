// Residual reductions with exact result comparison across libmata builds.
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <mata/nfa/algorithms.hh>
#include <mata/nfa/nfa.hh>
#include <mata/nft/builder.hh>
#include <string>
#include <vector>

using mata::nfa::Nfa;
using Clock = std::chrono::steady_clock;

int main(int argc, char** argv) {
	if (argc != 4) { return 2; }
	const std::string mode{argv[1]};
	const double budget{std::stod(argv[2])};
	const std::string input{argv[3]};
	std::ifstream stream{input};
	const Nfa aut{mata::nfa::builder::parse_from_mata(std::filesystem::path{input})};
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
			  << (expected.is_identical(aut) ? 1 : 0) << ' ' << times[times.size() / 2] << ' ' << times.size() << '\n';
}
