// Times nft::reduce() of the first NFT section of a .mata file and fingerprints the result.
// Linked once against the base libmata.a and once with the patched src/nft/operations.cc object in front of it.
// usage: reduce-probe <file.mata>
// Prints: path <TAB> seconds per call <TAB> states <TAB> transitions <TAB> checksum
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <fstream>

#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/parser/parser.hh"

using namespace mata;
using Clock = std::chrono::steady_clock;

namespace {
/// Best of three rounds; each round repeats the call for at least 5 ms, a call longer than 1 s is measured once.
template <class Run> double best_time(const Run& run) {
	double best{1e30};
	for (int round{0}; round < 3; ++round) {
		size_t calls{0};
		const auto start{Clock::now()};
		double elapsed{0};
		do {
			run();
			++calls;
			elapsed = std::chrono::duration<double>(Clock::now() - start).count();
		} while (elapsed < 0.005);
		best = std::min(best, elapsed / static_cast<double>(calls));
		if (elapsed > 1) { break; }
	}
	return best;
}

/// FNV-1a over the numbers of states and levels, initial states, and per state its level, finality and ordered posts.
/// Every collection is preceded by its size, so different groupings of the same values differ.
uint64_t checksum(const nft::Nft& aut) {
	uint64_t hash{0xcb'f2'9c'e4'84'22'23'25ULL};
	const auto mix = [&](const uint64_t value) { hash = (hash ^ value) * 0x1'00'00'00'01'b3ULL; };
	mix(aut.num_of_states());
	mix(aut.levels.num_of_levels);
	mix(aut.initial.size());
	for (const State q : aut.initial) { mix(q); }
	for (State q{0}; q < aut.num_of_states(); ++q) {
		mix(aut.levels[q]);
		mix(aut.final.contains(q) ? 1 : 0);
		mix(aut.delta[q].size());
		for (const auto& post : aut.delta[q]) {
			mix(post.symbol);
			mix(post.targets.size());
			for (const State target : post.targets) { mix(target); }
		}
	}
	return hash;
}
} // namespace

int main(int argc, char** argv) {
	if (argc != 2) {
		std::fprintf(stderr, "usage: %s <file.mata>\n", argv[0]);
		return 2;
	}
	std::ifstream input{argv[1]};
	const parser::Parsed parsed{parser::parse_mf(input, true)};
	if (parsed.empty()) { return 1; }
	IntAlphabet alphabet{};
	const nft::Nft aut{nft::builder::construct(parsed.front(), &alphabet)};
	nft::Nft result;
	const double seconds{best_time([&] { result = nft::reduce(aut); })};
	std::printf(
		"%s\t%.9f\t%zu\t%zu\t%016llx\n", argv[1], seconds, result.num_of_states(), result.delta.num_of_transitions(),
		static_cast<unsigned long long>(checksum(result))
	);
}
