// fuzz COUNT: compares the pruned composition with the trimmed forward one on random transducers with one to three
// levels, EPSILON and DONT_CARE symbols and fast EPSILON transitions. Exits with 1 if a relation differs.
#include <iostream>
#include <random>
#include <string>
#include <vector>

#include "mata/nft/nft.hh"

using namespace mata::nft;

namespace {
Nft random_nft(const size_t num_of_levels, std::mt19937& generator) {
	const auto random = [&](const unsigned bound) { return static_cast<size_t>(generator() % bound); };
	const auto random_symbol = [&]() -> mata::Symbol {
		const size_t kind{random(10)};
		return kind == 0 ? EPSILON : kind == 1 ? DONT_CARE : 'a' + random(3);
	};
	Nft nft{Nft::with_levels(num_of_levels)};
	std::vector<State> roots;
	for (size_t i{0}, count{2 + random(4)}; i < count; ++i) { roots.push_back(nft.add_state_with_level(0)); }
	const auto random_root = [&]() { return roots[random(static_cast<unsigned>(roots.size()))]; };
	nft.initial.insert(roots[0]);
	if (random(4) == 0) { nft.initial.insert(random_root()); }
	nft.final.insert(random_root());
	if (random(3) == 0) { nft.final.insert(random_root()); }
	for (size_t round{0}, count{2 + random(9)}; round < count; ++round) {
		State source{random_root()};
		for (size_t level{1}; level < num_of_levels; ++level) {
			const State target{nft.add_state_with_level(static_cast<Level>(level))};
			nft.delta.add(source, random_symbol(), target);
			if (random(3) == 0) { nft.delta.add(source, random_symbol(), target); }
			source = target;
		}
		nft.delta.add(source, random_symbol(), random_root());
		if (random(3) == 0) { nft.delta.add(source, random_symbol(), random_root()); }
	}
	if (num_of_levels > 1 && random(3) == 0) { nft.delta.add(random_root(), EPSILON, random_root()); }
	return nft;
}
} // namespace

int main(const int argc, char** argv) {
	if (argc != 2) {
		std::cerr << "usage: fuzz COUNT\n";
		return 2;
	}
	const unsigned long count{std::stoul(argv[1])};
	size_t identical{0}, equivalent{0}, different{0}, nonempty{0};
	for (unsigned long seed{0}; seed < count; ++seed) {
		std::mt19937 generator{static_cast<std::mt19937::result_type>(seed)};
		const size_t lhs_levels{1 + generator() % 3}, rhs_levels{1 + generator() % 3};
		const Nft lhs{random_nft(lhs_levels, generator)}, rhs{random_nft(rhs_levels, generator)};
		const Level lhs_sync{static_cast<Level>(generator() % lhs_levels)};
		const Level rhs_sync{static_cast<Level>(generator() % rhs_levels)};
		const bool project_out{lhs_levels + rhs_levels > 2 && generator() % 2 == 0};
		const Nft pruned{compose(
			lhs, rhs, lhs_sync, rhs_sync, project_out, JumpMode::NoJump, CompositionMode::FastNoJumpPruned,
			CompositionNormalization::Trim
		)};
		Nft reference{compose(
			lhs, rhs, lhs_sync, rhs_sync, project_out, JumpMode::NoJump, CompositionMode::Auto,
			CompositionNormalization::None
		)};
		reference.trim();
		nonempty += !reference.final.empty();
		if (pruned.is_identical(reference)) {
			++identical;
		} else if (are_equivalent(pruned, reference, nullptr, JumpMode::NoJump)) {
			++equivalent;
		} else {
			++different;
			std::cout << "seed " << seed << " differs\n";
		}
	}
	std::cout << "identical " << identical << ", equivalent " << equivalent << ", different " << different
			  << ", nonempty " << nonempty << '\n';
	return different == 0 ? 0 : 1;
}
