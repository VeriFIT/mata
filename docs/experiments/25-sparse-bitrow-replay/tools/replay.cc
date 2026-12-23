#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"
#include "simulation-bit-row.hh"
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <set>
#include <string>
#include <utility>
#include <vector>

using namespace mata;
using namespace mata::nfa;
using Clock = std::chrono::steady_clock;

/// Mirrors the choice at the end of bit_row_fw_direct_simulation(): dense rows, or rows indexed by ranks.
bool uses_dense_rows(const Nfa& aut) {
	std::set<std::pair<Symbol, State>> target_rows;
	for (const Transition& transition : aut.delta.transitions()) {
		target_rows.emplace(transition.symbol, transition.target);
	}
	const size_t rows{aut.delta.get_used_symbols_vec().size() * aut.num_of_states()};
	return rows * ((aut.num_of_states() + 63) / 64) <= (size_t{1} << 15) || rows <= 4 * target_rows.size();
}

int main(int argc, char** argv) {
	if (argc < 2) {
		std::fprintf(stderr, "usage: replay LIST [REPEATS]\n");
		return 1;
	}
	int repeats{1};
	std::ifstream list{argv[1]};
	std::vector<Nfa> automata;
	std::vector<std::string> names;
	for (std::string name; std::getline(list, name);) {
		if (name.empty()) { continue; }
		automata.push_back(builder::parse_from_mata(std::filesystem::path{name}));
		names.push_back(std::move(name));
	}
	if (automata.empty()) {
		std::fprintf(stderr, "No inputs could be read from %s\n", argv[1]);
		return 1;
	}
	if (argc > 2) { repeats = std::stoi(argv[2]); }
	for (size_t i{0}; i < automata.size(); ++i) {
		const auto& aut{automata[i]};
		std::vector<size_t> projection;
		std::uint64_t checksum{0};
		for (int repeat{0}; repeat < repeats; ++repeat) {
			const auto relation{simulation::bit_row_fw_direct_simulation(aut)};
			relation.get_symmetric_quotient_projection(projection);
			for (const size_t q : projection) { checksum = (checksum * 33) ^ q; }
		}
		const auto start{Clock::now()};
		for (int repeat{0}; repeat < repeats; ++repeat) { (void) simulation::bit_row_fw_direct_simulation(aut); }
		const double seconds{std::chrono::duration<double>(Clock::now() - start).count() / repeats};
		std::printf(
			"%zu\t%zu\t%zu\t%zu\t%d\t%.9f\t%zu\t%llu\t%s\n", i, aut.num_of_states(), aut.delta.num_of_transitions(),
			aut.delta.get_used_symbols_vec().size(), simulation::computes_bit_row_simulation(aut), seconds,
			projection.size(), static_cast<unsigned long long>(checksum), uses_dense_rows(aut) ? "dense" : "rank"
		);
		std::fflush(stdout);
	}
}
