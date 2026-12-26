// compose FILE...: runs the compositions of transducer_product() written by capture.patch with the composition mode
// MODE, a macro. Prints for every file: seconds (best of three), states, transitions and a fingerprint of the result.
#include <chrono>
#include <cstdint>
#include <fstream>
#include <iostream>
#include <iterator>
#include <limits>
#include <string>
#include <vector>

#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"

using namespace mata::nft;

namespace {
std::vector<Nft> read_nfts(const std::string& path) {
	std::ifstream in{path};
	const std::string text{std::istreambuf_iterator<char>{in}, {}};
	std::vector<Nft> nfts;
	for (size_t begin{0}; begin < text.size();) {
		const size_t end{std::min(text.find("\n@", begin), text.size())};
		nfts.push_back(builder::parse_from_mata(text.substr(begin, end - begin + 1)));
		begin = end + 1;
	}
	return nfts;
}

// FNV-1a over levels, initial and final states and ordered posts, each list with its length.
uint64_t fingerprint(const Nft& nft) {
	uint64_t hash{0xcb'f2'9c'e4'84'22'23'25};
	const auto mix = [&](const uint64_t value) { hash = (hash ^ value) * 0x1'00'00'00'01'b3; };
	mix(nft.levels.num_of_levels);
	mix(nft.initial.size());
	for (const State state : nft.initial) { mix(state); }
	mix(nft.final.size());
	for (const State state : nft.final) { mix(state); }
	mix(nft.num_of_states());
	for (State state{0}; state < nft.num_of_states(); ++state) {
		mix(nft.levels[state]);
		mix(nft.delta[state].size());
		for (const auto& symbol_post : nft.delta[state]) {
			mix(symbol_post.symbol);
			mix(symbol_post.targets.size());
			for (const State target : symbol_post.targets) { mix(target); }
		}
	}
	return hash;
}
} // namespace

int main(const int argc, char** argv) {
	if (argc < 2) {
		std::cerr << "usage: compose FILE...\n";
		return 2;
	}
	for (int i{1}; i < argc; ++i) {
		const std::string path{argv[i]};
		const std::vector<Nft> operands{read_nfts(path)};
		if (operands.size() != 2) {
			std::cerr << path << ": expected two transducers, got " << operands.size() << '\n';
			return 1;
		}
		const Level rhs_level{path.ends_with("-output.mata") ? Level{1} : Level{0}};
		double seconds{std::numeric_limits<double>::infinity()};
		Nft result;
		for (int round{0}; round < 3; ++round) {
			const auto start = std::chrono::steady_clock::now();
			result = compose(
				operands[0], operands[1], 0, rhs_level, false, JumpMode::NoJump, CompositionMode::MODE,
				CompositionNormalization::Trim
			);
			const std::chrono::duration<double> elapsed{std::chrono::steady_clock::now() - start};
			seconds = std::min(seconds, elapsed.count());
		}
		std::cout << path << '\t' << seconds << '\t' << result.num_of_states() << '\t'
				  << result.delta.num_of_transitions() << '\t' << std::hex << fingerprint(result) << std::dec << '\n';
	}
}
