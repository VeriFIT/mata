/**
 * @file
 * @brief Times NftIntv operations against mata::nft::Nft on seeded transducers.
 *
 * Three workloads, each over random two-level NFTs:
 * - `random`: per-symbol transitions with random targets, so symbols seldom form runs (as in bench-nft-compose);
 * - `classes`: character-class transitions over contiguous ranges, as string transducers built from regular
 *   expressions have;
 * - `classes-jumps`: the same plus identity jumps over ranges.
 * Each line is `<workload> <operation> <rep> <seconds>`; `SAME` lines say whether the results agree, structurally
 * (`identical`) or by language (`equivalent`). The optional argument is the number of states per level.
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

/// How transitions are labelled: one symbol at a time, contiguous classes, or classes plus identity jumps.
enum class Shape : uint8_t { Symbols, Classes, ClassesAndJumps };

/// A two-level NFT with @p per_level states per level, labelled as @p shape says.
Nft random_nft(std::mt19937& rng, const size_t per_level, const size_t num_of_symbols, const Shape shape) {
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
			if (shape == Shape::Symbols) {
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
			if (shape == Shape::ClassesAndJumps && level == 0 && draw(rng, 4) == 0) {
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

/// Prints whether @p intv equals @p expected: `identical`, `equivalent` (checked on Nft, not timed) or `DIFFERENT`.
void report_same(const char* workload, const char* operation, const NftIntv& intv, const Nft& expected) {
	const Nft widened{intv.to_nft()};
	const char* verdict{
		widened.is_identical(expected)				   ? "identical"
		: mata::nft::are_equivalent(widened, expected) ? "equivalent"
													   : "DIFFERENT"
	};
	std::cout << workload << " SAME " << operation << ' ' << verdict << ' ' << intv.num_of_states() << ' '
			  << expected.num_of_states() << '\n';
}

/// Times @p nft_op and @p intv_op, which return automata, and reports whether their results agree.
template <typename NftOp, typename IntvOp>
void compare(const char* workload, const char* operation, NftOp&& nft_op, IntvOp&& intv_op) {
	const auto expected{timed(workload, operation, "nft", nft_op)};
	const auto actual{timed(workload, operation, "intv", intv_op)};
	if constexpr (std::is_arithmetic_v<std::decay_t<decltype(expected)>>) {
		std::cout << workload << " SAME " << operation << ' ' << (actual == expected ? "identical" : "DIFFERENT")
				  << '\n';
	} else {
		report_same(workload, operation, actual, expected);
	}
}

void run(const char* workload, const size_t per_level, const size_t num_of_symbols, const Shape shape) {
	std::mt19937 rng{20'261'203};
	const Nft lhs{random_nft(rng, per_level, num_of_symbols, shape)};
	const Nft rhs{random_nft(rng, per_level, num_of_symbols, shape)};
	const NftIntv lhs_intv{NftIntv::from_nft(lhs)};
	const NftIntv rhs_intv{NftIntv::from_nft(rhs)};
	// Determinization and simulation are superlinear: they run on a smaller instance.
	std::mt19937 small_rng{20'261'204};
	const Nft small{random_nft(small_rng, std::max<size_t>(per_level / 10, 2), num_of_symbols, shape)};
	const NftIntv small_intv{NftIntv::from_nft(small)};
	std::cout << workload << " entries nft " << num_of_entries(lhs) + num_of_entries(rhs) << '\n';
	std::cout << workload << " entries intv " << num_of_entries(lhs_intv) + num_of_entries(rhs_intv) << '\n';

	namespace intv = mata::nftintv;
	namespace nft = mata::nft;
	compare(
		workload, "intersection", [&] { return nft::intersection(lhs, rhs); },
		[&] { return intv::intersection(lhs_intv, rhs_intv); }
	);
	compare(
		workload, "compose", [&] { return nft::compose(lhs, rhs, 1, 0); },
		[&] { return intv::compose(lhs_intv, rhs_intv, 1, 0); }
	);
	compare(
		workload, "union", [&] { return nft::union_nondet(lhs, rhs); },
		[&] { return intv::union_nondet(lhs_intv, rhs_intv); }
	);
	compare(
		workload, "concatenate", [&] { return nft::concatenate(lhs, rhs); },
		[&] { return intv::concatenate(lhs_intv, rhs_intv); }
	);
	compare(workload, "revert", [&] { return nft::revert(lhs); }, [&] { return intv::revert(lhs_intv); });
	compare(
		workload, "project_out", [&] { return nft::project_out(lhs, 1); },
		[&] { return intv::project_out(lhs_intv, 1); }
	);
	compare(
		workload, "invert_levels", [&] { return nft::invert_levels(lhs); },
		[&] { return intv::invert_levels(lhs_intv); }
	);
	compare(
		workload, "insert_level", [&] { return nft::insert_level(lhs, 1); },
		[&] { return intv::insert_level(lhs_intv, 1); }
	);
	compare(workload, "emptiness", [&] { return lhs.is_lang_empty(); }, [&] { return lhs_intv.is_lang_empty(); });
	compare(workload, "reduce", [&] { return nft::reduce(small); }, [&] { return intv::reduce(small_intv); });
	compare(
		workload, "determinize", [&] { return nft::determinize(small); }, [&] { return intv::determinize(small_intv); }
	);
	const Nft small_union{nft::union_nondet(small, small)};
	const NftIntv small_union_intv{NftIntv::from_nft(small_union)};
	compare(
		workload, "inclusion", [&] { return nft::is_included(small, small_union, static_cast<mata::Run*>(nullptr)); },
		[&] { return intv::is_included(small_intv, small_union_intv); }
	);
	// Membership of random level words of length 1 to 4.
	std::vector<std::vector<mata::Word>> queries;
	for (size_t index{0}; index < 200; ++index) {
		std::vector<mata::Word> level_words(2);
		const size_t length{1 + draw(rng, 4)};
		for (auto& word : level_words) {
			for (size_t position{0}; position < length; ++position) {
				word.push_back(static_cast<Symbol>(draw(rng, num_of_symbols)));
			}
		}
		queries.push_back(std::move(level_words));
	}
	compare(
		workload, "membership",
		[&] {
			size_t accepted{0};
			for (const auto& query : queries) { accepted += lhs.is_in_lang_by_levels(query); }
			return accepted;
		},
		[&] {
			size_t accepted{0};
			for (const auto& query : queries) { accepted += lhs_intv.is_in_lang_by_levels(query); }
			return accepted;
		}
	);
}

} // namespace

int main(const int argc, char* argv[]) {
	const size_t per_level{argc > 1 ? std::stoul(argv[1]) : 200};
	run("random", per_level, 16, Shape::Symbols);
	run("classes", per_level, 256, Shape::Classes);
	run("classes-jumps", per_level, 256, Shape::ClassesAndJumps);
	return EXIT_SUCCESS;
}
