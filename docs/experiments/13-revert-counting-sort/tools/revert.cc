#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <random>
#include <string>
#include <vector>
using namespace mata;
using namespace mata::nfa;
using namespace std::chrono;

size_t digest(const Nfa& a) {
	size_t d{a.num_of_states() * 31 + a.delta.num_of_transitions()};
	for (const auto& t : a.delta.transitions()) { d = d * 1'000'003 + t.source * 7 + t.symbol * 13 + t.target; }
	return d;
}

int main(int argc, char* argv[]) {
	if (argc < 3) { return 1; }
	const std::string variant{argv[1]};
	for (int i{2}; i < argc; ++i) {
		const std::filesystem::path path{argv[i]};
		Nfa aut{};
		OnTheFlyAlphabet alphabet{};
		std::ifstream input{path};
		aut = builder::parse_from_mata(input, &alphabet);
		const int rounds{aut.num_of_states() > 100'000 ? 3 : 20};
		size_t d{0};
		const auto start{steady_clock::now()};
		for (int r{0}; r < rounds; ++r) {
			const Nfa reversed{revert(aut)};
			d += digest(reversed);
		}
		const auto ns{duration_cast<nanoseconds>(steady_clock::now() - start).count() / rounds};
		std::cout << variant << " " << path.stem().string() << " " << aut.num_of_states() << " "
				  << aut.delta.num_of_transitions() << " " << d << " " << ns << "\n";
	}
	// The #751 prototype case: a random NFA with 200k states and 1M transitions, at several alphabet widths.
	for (const Symbol num_symbols : {4, 20, 200}) {
		constexpr State num_states{200'000};
		constexpr size_t num_transitions{1'000'000};
		std::mt19937 rng{42};
		std::uniform_int_distribution<State> state{0, num_states - 1};
		std::uniform_int_distribution<Symbol> symbol{0, num_symbols - 1};
		Nfa aut{num_states, {0}, {num_states - 1}};
		for (size_t t{0}; t < num_transitions; ++t) { aut.delta.add(state(rng), symbol(rng), state(rng)); }
		size_t d{0};
		const auto start{steady_clock::now()};
		for (int r{0}; r < 3; ++r) {
			const Nfa reversed{revert(aut)};
			d += digest(reversed);
		}
		const auto ns{duration_cast<nanoseconds>(steady_clock::now() - start).count() / 3};
		std::cout << variant << " random-" << num_symbols << " " << aut.num_of_states() << " "
				  << aut.delta.num_of_transitions() << " " << d << " " << ns << "\n";
	}
}
