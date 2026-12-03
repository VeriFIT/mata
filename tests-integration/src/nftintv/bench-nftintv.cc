/**
 * @file
 * @brief Times NftIntv operations against mata::nft::Nft on seeded transducers.
 *
 * Two workloads, each over random two-level NFTs:
 * - `random`: per-symbol transitions with random targets, so symbols seldom form runs (as in bench-nft-compose);
 * - `classes`: character-class transitions over contiguous ranges, plus identity jumps over ranges, as string
 *   transducers built from regular expressions have.
 * Every symbol-aware NftIntv operation widens to Nft and converts back, so its time is Nft's plus two conversions.
 * Each line is `<workload> <operation> <rep> <seconds>`; `OUTCOME` lines carry the result sizes compared across
 * representations. The optional argument is the number of states per level.
 */

#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/nftintv/operations.hh"

#include <chrono>
#include <cstdint>
#include <iostream>
#include <random>
#include <string>

using mata::Symbol;
using mata::nft::Nft;
using mata::nftintv::Interval;
using mata::nftintv::NftIntv;

namespace {

size_t draw(std::mt19937& rng, const size_t bound) { return static_cast<size_t>(rng()) % bound; }

/// A two-level NFT with @p per_level states per level; `classes` labels transitions with contiguous ranges.
Nft random_nft(std::mt19937& rng, const size_t per_level, const size_t num_of_symbols, const bool classes) {
	Nft nft{Nft::with_levels(2)};
	for (size_t level{0}; level < 2; ++level) {
		for (size_t index{0}; index < per_level; ++index) {
			nft.add_state_with_level(static_cast<mata::nft::Level>(level));
		}
	}
	const auto state_on{[&](const size_t level, const size_t index) {
		return static_cast<mata::State>(level * per_level + index);
	}};
	nft.initial.insert(state_on(0, 0));
	for (size_t index{0}; index < per_level; ++index) {
		if (draw(rng, 3) == 0) { nft.final.insert(state_on(0, index)); }
	}
	for (size_t level{0}; level < 2; ++level) {
		const size_t next_level{(level + 1) % 2};
		for (size_t index{0}; index < per_level; ++index) {
			const mata::State source{state_on(level, index)};
			if (!classes) {
				for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) {
					for (size_t t{0}, n{draw(rng, 3)}; t < n; ++t) {
						nft.delta.add(source, symbol, state_on(next_level, draw(rng, per_level)));
					}
				}
				continue;
			}
			// Two or three classes, each a contiguous range with one target.
			for (size_t t{0}, n{2 + draw(rng, 2)}; t < n; ++t) {
				const Symbol lo{static_cast<Symbol>(draw(rng, num_of_symbols))};
				const Symbol hi{static_cast<Symbol>(std::min(num_of_symbols - 1, lo + draw(rng, num_of_symbols / 4)))};
				const mata::State target{state_on(next_level, draw(rng, per_level))};
				for (Symbol symbol{lo}; symbol <= hi; ++symbol) { nft.delta.add(source, symbol, target); }
			}
			if (level == 0 && draw(rng, 4) == 0) {
				// An identity jump over a range, from level 0 to level 0.
				const Symbol lo{static_cast<Symbol>(draw(rng, num_of_symbols))};
				const Symbol hi{static_cast<Symbol>(std::min(num_of_symbols - 1, lo + num_of_symbols / 8))};
				const mata::State target{state_on(0, draw(rng, per_level))};
				for (Symbol symbol{lo}; symbol <= hi; ++symbol) { nft.delta.add(source, symbol, target); }
			}
		}
	}
	return nft;
}

template <typename F> auto timed(const char* workload, const char* operation, const char* rep, F&& f) {
	using Clock = std::chrono::steady_clock;
	auto start{Clock::now()};
	auto result{f()};
	std::chrono::duration<double> elapsed{Clock::now() - start};
	if (elapsed.count() < 0.01) {
		const int repeats{static_cast<int>(std::min(1000.0, 0.05 / std::max(elapsed.count(), 1e-7)))};
		start = Clock::now();
		for (int i{0}; i < repeats; ++i) { result = f(); }
		elapsed = (Clock::now() - start) / std::max(repeats, 1);
	}
	std::cout << workload << ' ' << operation << ' ' << rep << ' ' << elapsed.count() << '\n' << std::flush;
	return result;
}

size_t num_of_entries(const Nft& nft) {
	size_t n{0};
	for (mata::State s{0}; s < nft.num_of_states(); ++s) { n += nft.delta[s].size(); }
	return n;
}

size_t num_of_entries(const NftIntv& nft) {
	size_t n{0};
	for (mata::State s{0}; s < nft.delta.num_of_states(); ++s) { n += nft.delta[s].size(); }
	return n;
}

void run(const char* workload, const size_t per_level, const size_t num_of_symbols, const bool classes) {
	std::mt19937 rng{20'261'203};
	const Nft lhs{random_nft(rng, per_level, num_of_symbols, classes)};
	const Nft rhs{random_nft(rng, per_level, num_of_symbols, classes)};
	const NftIntv lhs_intv{NftIntv::from_nft(lhs)};
	const NftIntv rhs_intv{NftIntv::from_nft(rhs)};
	std::cout << workload << " entries nft " << num_of_entries(lhs) + num_of_entries(rhs) << '\n';
	std::cout << workload << " entries intv " << num_of_entries(lhs_intv) + num_of_entries(rhs_intv) << '\n';

	const Nft product{timed(workload, "intersection", "nft", [&] { return mata::nft::intersection(lhs, rhs); })};
	const NftIntv product_intv{timed(workload, "intersection", "intv", [&] {
		return mata::nftintv::intersection(lhs_intv, rhs_intv);
	})};
	const Nft composed{timed(workload, "compose", "nft", [&] { return mata::nft::compose(lhs, rhs, 1, 0); })};
	const NftIntv composed_intv{timed(workload, "compose", "intv", [&] {
		return mata::nftintv::compose(lhs_intv, rhs_intv, 1, 0);
	})};
	const Nft united{timed(workload, "union", "nft", [&] { return mata::nft::union_nondet(lhs, rhs); })};
	const NftIntv united_intv{timed(workload, "union", "intv", [&] {
		return mata::nftintv::union_nondet(lhs_intv, rhs_intv);
	})};
	timed(workload, "emptiness", "nft", [&] { return product.is_lang_empty(); });
	timed(workload, "emptiness", "intv", [&] { return product_intv.is_lang_empty(); });
	std::cout << workload << " OUTCOME nft " << product.num_of_states() << ' ' << composed.num_of_states() << ' '
			  << united.num_of_states() << '\n';
	std::cout << workload << " OUTCOME intv " << product_intv.num_of_states() << ' ' << composed_intv.num_of_states()
			  << ' ' << united_intv.num_of_states() << '\n';
	std::cout << workload << " SAME " << product_intv.to_nft().is_identical(product) << ' '
			  << composed_intv.to_nft().is_identical(composed) << ' ' << united_intv.to_nft().is_identical(united)
			  << '\n';
}

} // namespace

int main(const int argc, char* argv[]) {
	const size_t per_level{argc > 1 ? std::stoul(argv[1]) : 200};
	run("random", per_level, 16, false);
	run("classes", per_level, 256, true);
	return EXIT_SUCCESS;
}
