// One random NFA, one complement() call, one timing line. Usage: <probe> <states> <transitions> <symbols>
#include "mata/nfa/algorithms.hh"
#include <chrono>
#include <iostream>
#include <random>
using namespace mata::nfa;
using mata::Symbol;
int main(int argc, char** argv) {
	const auto arg = [argv](const int i) { return static_cast<unsigned>(std::stoul(argv[i])); };
	const unsigned states{arg(1)}, transitions{arg(2)}, alphabet_size{arg(3)};
	std::mt19937 rng{42};
	Nfa aut{states};
	aut.initial = {0};
	aut.final.insert(states - 1);
	for (unsigned i{0}; i < transitions; ++i) {
		aut.delta.add(
			std::uniform_int_distribution<State>{0, states - 1}(rng),
			std::uniform_int_distribution<Symbol>{0, alphabet_size - 1}(rng),
			std::uniform_int_distribution<State>{0, states - 1}(rng)
		);
	}
	mata::utils::OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};
	auto t0{std::chrono::steady_clock::now()};
	Nfa cmpl{complement(aut, symbols, {{"algorithm", "classical"}})};
	auto t1{std::chrono::steady_clock::now()};
	std::cout << "ok " << std::chrono::duration<double>(t1 - t0).count() << " " << states << " "
			  << (aut.is_deterministic() ? 1 : 0) << "\n";
	return 0;
}
