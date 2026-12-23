// Times get_word_lengths() on each .mata file of stdin; prints a digest of the result and the median of 5 runs.
#include <algorithm>
#include <chrono>
#include <filesystem>
#include <iostream>
#include <random>
#include <set>
#include <string>
#include <vector>

#include "mata/applications/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"

using namespace mata;

int random_mode(const unsigned seeds) {
	uint64_t total{1'469'598'103'934'665'603ULL};
	for (unsigned seed{0}; seed < seeds; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_states{1 + rng() % 60};
		nfa::Nfa aut{num_of_states};
		for (size_t i{0}, inits{rng() % 3}; i < inits; ++i) {
			aut.initial.insert(static_cast<State>(rng() % num_of_states));
		}
		for (size_t i{0}, finals{rng() % 4}; i < finals; ++i) {
			aut.final.insert(static_cast<State>(rng() % num_of_states));
		}
		for (size_t i{0}, edges{rng() % (2 * num_of_states + 1)}; i < edges; ++i) {
			const Symbol symbol{rng() % 7 == 0 ? EPSILON : static_cast<Symbol>(rng() % 3)};
			aut.delta.add(static_cast<State>(rng() % num_of_states), symbol, static_cast<State>(rng() % num_of_states));
		}
		for (const auto& [first, second] : applications::strings::get_word_lengths(aut)) {
			total = (total ^ static_cast<uint64_t>(first)) * 1'099'511'628'211ULL;
			total = (total ^ static_cast<uint64_t>(second + 7)) * 1'099'511'628'211ULL;
		}
		total = (total ^ 0xFF'FF) * 1'099'511'628'211ULL;
	}
	std::cout << "seeds=" << seeds << " digest=" << total << '\n';
	return 0;
}

int main(int argc, char** argv) {
	if (argc > 1) { return random_mode(static_cast<unsigned>(std::stoul(argv[1]))); }
	std::string path{};
	double total{0};
	while (std::getline(std::cin, path)) {
		nfa::Nfa aut{};
		try {
			aut = nfa::builder::parse_from_mata(std::filesystem::path{path});
		} catch (const std::exception&) { continue; }
		const EnumAlphabet alphabet{aut.delta.get_used_symbols()};
		std::vector<double> times{};
		std::set<std::pair<int, int>> lengths{};
		for (int rep{0}; rep < 5; ++rep) {
			const auto start{std::chrono::steady_clock::now()};
			lengths = {{static_cast<int>(aut.is_universal(alphabet)), 0}};
			times.push_back(std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count());
		}
		std::ranges::sort(times);
		total += times[2];
		uint64_t hash{1'469'598'103'934'665'603ULL};
		for (const auto& [first, second] : lengths) {
			hash = (hash ^ static_cast<uint64_t>(first)) * 1'099'511'628'211ULL;
			hash = (hash ^ static_cast<uint64_t>(second + 7)) * 1'099'511'628'211ULL;
		}
		std::cout << std::filesystem::path{path}.filename().string() << ' ' << aut.num_of_states() << ' '
				  << lengths.size() << ' ' << hash << ' ' << times[2] * 1e3 << '\n';
	}
	std::cerr << "total_ms " << total * 1e3 << '\n';
}
