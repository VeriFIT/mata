/** @file
 * @brief Seeded small interval NFTs and differential checks against exact widening.
 */

#ifndef MATA_TESTS_NFTINTV_RANDOM_INTV_HH
#define MATA_TESTS_NFTINTV_RANDOM_INTV_HH

#include "mata/nftintv/nftintv.hh"
#include "mata/nftintv/operations.hh"

#include <catch2/catch_test_macros.hpp>

#include <array>
#include <cstddef>
#include <random>
#include <vector>

namespace mata::nftintv::testing {

inline size_t draw(std::mt19937& rng, const size_t bound) { return bound == 0 ? 0 : rng() % bound; }

/// A small denominator of concrete symbols, wide intervals, DONT_CARE and EPSILON.
inline Interval random_interval(std::mt19937& rng) {
	static constexpr std::array<Interval, 8> choices{Interval{0},		  Interval{1},		Interval{2},
													 Interval{0, 1},	  Interval{1, 2},	Interval{0, 3},
													 Interval{DONT_CARE}, Interval{EPSILON}};
	return choices[draw(rng, choices.size())];
}

inline NftIntv random_aut(std::mt19937& rng) {
	const size_t num_levels{1 + draw(rng, 3)};
	const size_t num_states{draw(rng, 9)};
	NftIntv aut{NftIntv::with_levels(num_levels, num_states)};
	for (State state{0}; state < num_states; ++state) {
		aut.levels.set(state, static_cast<Level>(draw(rng, num_levels)));
	}
	// Transitions can only advance within the level cycle. A zero-level exists in these small inputs.
	if (num_states > 0) { aut.levels.set(0, 0); }
	for (State state{0}; state < num_states; ++state) {
		if (aut.levels[state] == 0 && draw(rng, 3) == 0) { aut.initial.insert(state); }
		if (draw(rng, 4) == 0) { aut.final.insert(state); }
		for (size_t i{0}, n{draw(rng, 4)}; i < n; ++i) {
			const State target{static_cast<State>(draw(rng, num_states))};
			const Level source_level{aut.levels[state]};
			const Level target_level{aut.levels[target]};
			if (target_level == 0 || target_level > source_level) {
				aut.add_transition(state, random_interval(rng), target);
			}
		}
	}
	return aut;
}

inline Symbol random_symbol(std::mt19937& rng) {
	static constexpr std::array<Symbol, 8> choices{0, 1, 2, 3, 4, 0, 2, EPSILON};
	return choices[draw(rng, choices.size())];
}

inline std::vector<Word> random_level_words(std::mt19937& rng, const size_t num_levels) {
	std::vector<Word> words(num_levels);
	for (Word& word : words) {
		for (size_t i{0}, n{draw(rng, 4)}; i < n; ++i) { word.push_back(random_symbol(rng)); }
		// DONT_CARE in the input word exercises a different transition selection than every concrete symbol.
		if (!word.empty() && draw(rng, 8) == 0) { word[draw(rng, word.size())] = DONT_CARE; }
		word.push_back(random_symbol(rng));
	}
	return words;
}

inline bool same_structure(const NftIntv& actual, const nft::Nft& expected) {
	return actual.to_nft().is_identical(expected);
}

} // namespace mata::nftintv::testing

#endif // MATA_TESTS_NFTINTV_RANDOM_INTV_HH
