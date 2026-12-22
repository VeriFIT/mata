// Per-file timing of compose_chain(..., Auto) plus the emptiness check of its result.
// usage: chain-timing <list>   (one .mata file per line; every section of a file is one chain operand)
// Per file: batches of at least 5 ms, minimum per-call time over 3 rounds (one round if a batch takes over 2 s).
// Prints: path<TAB>seconds<TAB>states<TAB>transitions<TAB>empty<TAB>checksum
// The checksum (FNV-1a over the state count, the initial states, the final bit of each state and the ordered symbol
//  posts with their targets) compares result structures exactly across builds.
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <string>
#include <vector>

#include "mata/nft/builder.hh"
#include "mata/nft/chain.hh"
#include "mata/parser/parser.hh"

using namespace mata;
using namespace mata::nft;
using Clock = std::chrono::steady_clock;

namespace {
uint64_t fnv(uint64_t hash, const uint64_t value) {
	for (int byte = 0; byte < 8; ++byte) {
		hash ^= (value >> (8 * byte)) & 0xff;
		hash *= 0x1'00'00'00'01'b3ULL;
	}
	return hash;
}

uint64_t checksum(const Nft& nft) {
	uint64_t hash{0xcb'f2'9c'e4'84'22'23'25ULL};
	hash = fnv(hash, nft.num_of_states());
	for (const State state : nft.initial) { hash = fnv(hash, state); }
	for (State state{0}; state < nft.num_of_states(); ++state) {
		hash = fnv(hash, nft.final.contains(state));
		for (const auto& post : nft.delta[state]) {
			hash = fnv(hash, post.symbol);
			for (const State target : post.targets) { hash = fnv(hash, target); }
		}
	}
	return hash;
}
} // namespace

int main(int argc, char** argv) {
	if (argc != 2) {
		std::fprintf(stderr, "usage: %s <list>\n", argv[0]);
		return 2;
	}
	std::ifstream list{argv[1]};
	std::string path;
	while (std::getline(list, path)) {
		IntAlphabet alphabet{};
		std::vector<Nft> nfts;
		std::ifstream input{path};
		for (const auto& section : parser::parse_mf(input, true)) {
			nfts.push_back(builder::construct(section, &alphabet));
		}
		double best{1e30};
		Nft result;
		bool empty{false};
		for (int round = 0; round < 3; ++round) {
			size_t calls{0};
			const auto start{Clock::now()};
			double elapsed{0};
			do {
				result = compose_chain(nfts, ChainMinimization::Auto);
				empty = result.is_lang_empty();
				++calls;
				elapsed = std::chrono::duration<double>(Clock::now() - start).count();
			} while (elapsed < 0.005);
			best = std::min(best, elapsed / static_cast<double>(calls));
			if (elapsed > 2) { break; }
		}
		std::printf(
			"%s\t%.9f\t%zu\t%zu\t%d\t%016llx\n", path.c_str(), best, result.num_of_states(),
			result.delta.num_of_transitions(), empty ? 1 : 0, static_cast<unsigned long long>(checksum(result))
		);
		std::fflush(stdout);
	}
}
