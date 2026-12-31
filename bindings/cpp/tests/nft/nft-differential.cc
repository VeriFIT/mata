/* nft-differential.cc -- Seeded randomized differential tests of the NFT algorithms.
 *
 * The automata come from raw std::mt19937 output, so a seed gives the same transducer under every
 *  standard library, and failing inputs are printed in full.
 */

#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <array>
#include <memory>
#include <optional>
#include <random>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/ord-vector.hh"

using namespace mata::nft;
using mata::EnumAlphabet;
using mata::Symbol;
using mata::Word;
using mata::utils::OrdVector;

namespace {

size_t draw(std::mt19937& rng, const size_t bound) { return static_cast<size_t>(rng()) % bound; }

/// A random level-respecting NFT over {0, ..., num_of_symbols - 1}: every transition goes from a
///  state on level l to a state on level (l + 1) mod num_of_levels. Each (state, symbol) gets zero,
///  one or two targets, so a word can reach several states at once whenever the level holds more
///  than one state. @p with_dont_care and @p with_epsilon add DONT_CARE and EPSILON transitions,
///  which the algorithms have to treat like the ordinary ones. @p with_jumps adds jump transitions, from a
///  level l to a level after l + 1 or to level 0 skipping a level, over any of these symbols.
Nft random_nft(
	std::mt19937& rng,
	const size_t num_of_states_per_level,
	const size_t num_of_symbols,
	const size_t num_of_levels,
	const bool with_dont_care = false,
	const bool with_epsilon = false,
	const bool with_jumps = false
) {
	Nft nft{Nft::with_levels(num_of_levels)};
	std::vector<std::vector<State>> states_by_level(num_of_levels);
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (size_t index{0}; index < num_of_states_per_level; ++index) {
			states_by_level[level].push_back(nft.add_state_with_level(static_cast<Level>(level)));
		}
	}
	nft.initial.insert(states_by_level[0][draw(rng, num_of_states_per_level)]);
	for (const State state : states_by_level[0]) {
		if (draw(rng, 3) == 0) { nft.final.insert(state); }
	}
	for (size_t level{0}; level < num_of_levels; ++level) {
		const size_t next_level{(level + 1) % num_of_levels};
		for (const State source : states_by_level[level]) {
			for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) {
				for (size_t transition{0}, transitions{draw(rng, 3)}; transition < transitions; ++transition) {
					nft.delta.add(source, symbol, states_by_level[next_level][draw(rng, num_of_states_per_level)]);
				}
			}
			if (with_dont_care && draw(rng, 4) == 0) {
				nft.delta.add(source, DONT_CARE, states_by_level[next_level][draw(rng, num_of_states_per_level)]);
			}
			if (with_epsilon && draw(rng, 5) == 0) {
				nft.delta.add(source, EPSILON, states_by_level[next_level][draw(rng, num_of_states_per_level)]);
			}
			// Up to two jumps, each ending on a level in [level + 2, num_of_levels], where num_of_levels stands for
			//  level 0.
			for (size_t jump{0},
				 jumps{with_jumps && level + 2 <= num_of_levels && draw(rng, 4) == 0 ? 1 + draw(rng, 2) : 0};
				 jump < jumps; ++jump) {
				const size_t end{level + 2 + draw(rng, num_of_levels - level - 1)};
				std::vector<Symbol> symbols{};
				for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) { symbols.push_back(symbol); }
				if (with_dont_care) { symbols.push_back(DONT_CARE); }
				if (with_epsilon) { symbols.push_back(EPSILON); }
				nft.delta.add(
					source, symbols[draw(rng, symbols.size())],
					states_by_level[end % num_of_levels][draw(rng, num_of_states_per_level)]
				);
			}
		}
	}
	return nft;
}

std::shared_ptr<EnumAlphabet> alphabet_of(const size_t num_of_symbols) {
	auto alphabet{std::make_shared<EnumAlphabet>()};
	for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) { alphabet->add_new_symbol(std::to_string(symbol)); }
	return alphabet;
}

/// Every word over {0, ..., num_of_symbols - 1} whose length is at most @p max_length and divisible
///  by @p num_of_levels, so that it can be read by a level-respecting NFT.
std::vector<Word> all_level_words(const size_t num_of_symbols, const size_t max_length, const size_t num_of_levels) {
	std::vector<Word> words{Word{}};
	std::vector<Word> result{Word{}};
	for (size_t length{1}; length <= max_length; ++length) {
		std::vector<Word> next{};
		for (const Word& word : words) {
			for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) {
				Word extended{word};
				extended.push_back(symbol);
				next.push_back(std::move(extended));
			}
		}
		words = std::move(next);
		if (length % num_of_levels == 0) { result.insert(result.end(), words.begin(), words.end()); }
	}
	return result;
}

std::string describe(const unsigned seed, const Nft& nft) {
	std::string description{"seed " + std::to_string(seed) + "\nlevels:"};
	for (const Level level : nft.levels) { description += " " + std::to_string(level); }
	description += "\ninitial:";
	for (const State state : nft.initial) { description += " " + std::to_string(state); }
	description += "\nfinal:";
	for (const State state : nft.final) { description += " " + std::to_string(state); }
	description += "\ntransitions:\n";
	for (const Transition& transition : nft.delta.transitions()) {
		description += std::to_string(transition.source) + " " + std::to_string(transition.symbol) + " " +
					   std::to_string(transition.target) + "\n";
	}
	return description;
}

/// The tuples of words, one word per level, of @p nft with no word longer than @p max_length: a search over the
///  paths that drops EPSILON, spells DONT_CARE out as each of the symbols {0, ..., num_of_symbols - 1}, and repeats
///  the symbol of a jump on every level it covers. Exact up to the bound, since a path never shortens a word.
/// The words of @p dropped_levels are left out of the tuples and not bounded, which gives the projection of the
///  relation, again exact up to the bound.
std::set<std::vector<Word>> bounded_tuples(
	const Nft& nft, const size_t num_of_symbols, const size_t max_length, const OrdVector<Level>& dropped_levels = {}
) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	using Configuration = std::pair<State, std::vector<Word>>;
	std::set<Configuration> visited{};
	std::vector<Configuration> worklist{};
	for (const State state : nft.initial) {
		Configuration initial{state, std::vector<Word>(num_of_levels)};
		if (visited.insert(initial).second) { worklist.push_back(std::move(initial)); }
	}
	std::set<std::vector<Word>> tuples{};
	while (!worklist.empty()) {
		const Configuration configuration{std::move(worklist.back())};
		worklist.pop_back();
		const auto& [source, words] = configuration;
		if (nft.final.contains(source)) {
			std::vector<Word> tuple{};
			for (size_t level{0}; level < num_of_levels; ++level) {
				if (!dropped_levels.contains(static_cast<Level>(level))) { tuple.push_back(words[level]); }
			}
			tuples.insert(std::move(tuple));
		}
		for (const auto& symbol_post : nft.delta[source]) {
			std::vector<Symbol> symbols{};
			if (symbol_post.symbol == DONT_CARE) {
				for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) { symbols.push_back(symbol); }
			} else {
				symbols.push_back(symbol_post.symbol);
			}
			for (const State target : symbol_post.targets) {
				const size_t end_level{nft.levels[target] == 0 ? num_of_levels : nft.levels[target]};
				for (const Symbol symbol : symbols) {
					Configuration next{target, words};
					bool is_within_bound{true};
					for (size_t level{nft.levels[source]}; symbol != EPSILON && level < end_level; ++level) {
						if (dropped_levels.contains(static_cast<Level>(level))) { continue; }
						next.second[level].push_back(symbol);
						is_within_bound = is_within_bound && next.second[level].size() <= max_length;
					}
					if (is_within_bound && visited.insert(next).second) { worklist.push_back(std::move(next)); }
				}
			}
		}
	}
	return tuples;
}

/// Whether @p nft has a transition over EPSILON.
bool has_epsilon_transition(const Nft& nft) {
	for (const Transition& transition : nft.delta.transitions()) {
		if (transition.symbol == EPSILON) { return true; }
	}
	return false;
}

} // Anonymous namespace.

TEST_CASE("mata::nft differential: complement accepts exactly the rejected words", "[differential]") {
	size_t nondeterministic_inputs{0};
	for (unsigned seed{0}; seed < 100; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t num_of_levels{2};
		const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(num_of_symbols)};
		const Nft nft{random_nft(rng, 1 + seed % 3, num_of_symbols, num_of_levels)};
		INFO(describe(seed, nft));
		if (!nft.is_deterministic()) { ++nondeterministic_inputs; }

		const Nft complemented{complement(nft, *alphabet)};
		for (const Word& word : all_level_words(num_of_symbols, 4, num_of_levels)) {
			// Exactly one of the transducer and its complement accepts each word of the alphabet.
			const bool accepted{nft.is_in_lang(word)};
			const bool accepted_by_complement{complemented.is_in_lang(word)};
			CHECK(accepted != accepted_by_complement);
		}
	}
	// Complementing goes through determinization, which is trivial on a deterministic input, so the
	//  corpus has to contain transducers where a word reaches several states at once.
	CHECK(nondeterministic_inputs > 0);
}

TEST_CASE("mata::nft differential: the inclusion algorithms agree", "[differential]") {
	size_t nondeterministic_inputs{0};
	for (unsigned seed{0}; seed < 100; ++seed) {
		std::mt19937 rng{seed};
		std::mt19937 other_rng{seed + 500};
		const size_t num_of_symbols{1 + seed % 2};
		const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(num_of_symbols)};
		const Nft lhs{random_nft(rng, 1 + seed % 3, num_of_symbols, 2)};
		const Nft rhs{random_nft(other_rng, 1 + seed % 3, num_of_symbols, 2)};
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed + 500, rhs));
		if (!lhs.is_deterministic() || !rhs.is_deterministic()) { ++nondeterministic_inputs; }

		const bool naive{is_included(lhs, rhs, alphabet.get(), JumpMode::RepeatSymbol, {{"algorithm", "naive"}})};
		const bool antichains{
			is_included(lhs, rhs, alphabet.get(), JumpMode::RepeatSymbol, {{"algorithm", "antichains"}})
		};
		CHECK(naive == antichains);

		if (naive) {
			// Every bounded word of the included transducer is accepted by the including one.
			for (const Word& word : all_level_words(num_of_symbols, 4, 2)) {
				if (lhs.is_in_lang(word)) { CHECK(rhs.is_in_lang(word)); }
			}
		}
	}
	// The two algorithms can only differ on a transducer where a word reaches several states.
	CHECK(nondeterministic_inputs > 0);
}

TEST_CASE("mata::nft differential: bisimulation reduction keeps the relation and the levels", "[differential]") {
	size_t num_of_merging_inputs{0};
	for (unsigned seed{0}; seed < 200; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t num_of_levels{1 + (seed / 2) % 3};
		const Nft nft{random_nft(
			rng, 1 + (seed / 6) % 4, num_of_symbols, num_of_levels, seed % 5 == 0, seed % 3 == 0, seed % 4 == 0
		)};
		INFO(describe(seed, nft));

		StateRenaming renaming{};
		const Nft reduced{reduce(nft, &renaming, {{"algorithm", "bisimulation"}})};
		CHECK(bounded_tuples(reduced, num_of_symbols, 4) == bounded_tuples(nft, num_of_symbols, 4));
		CHECK(are_equivalent(reduced, nft));
		CHECK(reduced.levels.num_of_levels == nft.levels.num_of_levels);
		REQUIRE(renaming.size() == nft.num_of_states());
		for (State state{0}; state < nft.num_of_states(); ++state) {
			CHECK(reduced.levels[renaming.at(state)] == nft.levels[state]);
			if (nft.initial.contains(state)) { CHECK(reduced.initial.contains(renaming.at(state))); }
			if (nft.final.contains(state)) { CHECK(reduced.final.contains(renaming.at(state))); }
		}
		if (reduced.num_of_states() < nft.num_of_states()) { ++num_of_merging_inputs; }
	}
	// The corpus has to merge states, or it checks nothing but the identity.
	CHECK(num_of_merging_inputs > 50);
}

namespace {

/// The reversal of @p nft built one reversed transition at a time, over the same state domain. Reversing the
///  transitions also reverses the order of the tapes, so a state on level l moves to level (L - l) mod L.
Nft reference_revert(const Nft& nft) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	std::vector<Level> levels(nft.num_of_states(), DEFAULT_LEVEL);
	for (State state{0}; state < nft.levels.size(); ++state) {
		levels[state] = static_cast<Level>((num_of_levels - nft.levels[state]) % num_of_levels);
	}
	Nft reverted{Nft::with_levels(Levels{num_of_levels, std::move(levels)}, nft.num_of_states())};
	reverted.initial = nft.final;
	reverted.final = nft.initial;
	for (const Transition& transition : nft.delta.transitions()) {
		reverted.delta.add(transition.target, transition.symbol, transition.source);
	}
	return reverted;
}

} // namespace

TEST_CASE("mata::nft differential: revert is the per-transition reversal", "[differential]") {
	for (unsigned seed{0}; seed < 200; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 3};
		const size_t num_of_levels{1 + seed % 3};
		// DONT_CARE is EPSILON - 1, so the symbols near EPSILON mix with the ordinary ones in one state post.
		const Nft nft{random_nft(
			rng, 1 + seed % 4, num_of_symbols, num_of_levels, (seed & 1U) != 0, (seed & 2U) != 0, (seed & 4U) != 0
		)};
		INFO(describe(seed, nft));

		const Nft reverted{revert(nft)};
		CHECK(reverted.is_identical(reference_revert(nft)));
		CHECK(reverted.num_of_states() == nft.num_of_states());
		CHECK(revert(reverted).is_identical(nft));
	}
}

TEST_CASE("mata::nft differential: remove_epsilon() keeps the relation", "[differential]") {
	size_t shared_epsilon_successors{0};
	for (unsigned seed{0}; seed < 1'000; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t num_of_levels{1 + seed % 3};
		const size_t num_of_states_per_level{2 + seed % 2};
		// random_nft() gives the inner states transitions over every symbol, which no ε-run passes. Here
		//  every transition is EPSILON with probability 1/2, so states reached only by ε from several
		//  predecessors, the shape remove_epsilon() used to cut (#728), are common.
		Nft nft{Nft::with_levels(num_of_levels)};
		for (size_t level{0}; level < num_of_levels; ++level) {
			for (size_t index{0}; index < num_of_states_per_level; ++index) {
				nft.add_state_with_level(static_cast<Level>(level));
			}
		}
		nft.initial.insert(static_cast<State>(draw(rng, num_of_states_per_level)));
		for (State state{0}; state < num_of_states_per_level; ++state) {
			if (draw(rng, 2) == 0) { nft.final.insert(state); }
		}
		for (State source{0}; source < nft.num_of_states(); ++source) {
			const size_t next_level{(nft.levels[source] + 1) % num_of_levels};
			for (size_t transition{0}, transitions{1 + draw(rng, 2)}; transition < transitions; ++transition) {
				const Symbol symbol{draw(rng, 2) == 0 ? EPSILON : static_cast<Symbol>(draw(rng, num_of_symbols))};
				nft.delta.add(
					source, symbol,
					static_cast<State>(next_level * num_of_states_per_level + draw(rng, num_of_states_per_level))
				);
			}
		}
		std::vector<size_t> in_degree(nft.num_of_states(), 0);
		std::vector<bool> only_epsilon_in(nft.num_of_states(), true);
		for (const Transition& transition : nft.delta.transitions()) {
			++in_degree[transition.target];
			if (transition.symbol != EPSILON) { only_epsilon_in[transition.target] = false; }
		}
		for (State state{0}; state < nft.num_of_states(); ++state) {
			if (in_degree[state] > 1 && only_epsilon_in[state]) {
				++shared_epsilon_successors;
				break;
			}
		}
		INFO(describe(seed, nft));

		const Nft result{remove_epsilon(nft)};
		Nft in_place{nft};
		in_place.remove_epsilon();
		CHECK(in_place.is_identical(result));
		CHECK(result.levels.num_of_levels == num_of_levels);
		// Every tuple of words up to length 2, one word per level, is accepted by both or by neither.
		const std::vector<Word> words{all_level_words(num_of_symbols, 2, 1)};
		std::vector<Word> tuple(num_of_levels);
		std::vector<size_t> indices(num_of_levels, 0);
		while (true) {
			for (size_t level{0}; level < num_of_levels; ++level) { tuple[level] = words[indices[level]]; }
			CHECK(nft.is_in_lang_by_levels(tuple) == result.is_in_lang_by_levels(tuple));
			size_t level{0};
			while (level < num_of_levels && ++indices[level] == words.size()) { indices[level++] = 0; }
			if (level == num_of_levels) { break; }
		}
	}
	CHECK(shared_epsilon_successors > 0);
}

// The level and final markers of the simulation must not collide with EPSILON or DONT_CARE (#727).
TEST_CASE("mata::nft differential: reduce() keeps the relation - issue #727", "[differential]") {
	size_t num_of_reduced{0};
	size_t num_of_reduced_with_special_symbols{0};
	for (unsigned seed{0}; seed < 1'000; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t num_of_levels{1 + seed % 3};
		const bool with_dont_care{seed / 6 % 2 == 0};
		const bool with_epsilon{seed / 12 % 2 == 0};
		const bool with_jumps{seed / 24 % 2 == 0};
		const Nft nft{random_nft(rng, 3, num_of_symbols, num_of_levels, with_dont_care, with_epsilon, with_jumps)};
		INFO(describe(seed, nft));

		const Nft trimmed{Nft{nft}.trim()};
		const Nft reduced{reduce(nft)};
		CHECK(reduced.levels.num_of_levels == num_of_levels);
		CHECK(bounded_tuples(reduced, num_of_symbols, 2) == bounded_tuples(nft, num_of_symbols, 2));
		CHECK(are_equivalent(nft, reduced));
		if (reduced.num_of_states() < trimmed.num_of_states()) {
			++num_of_reduced;
			if (with_dont_care && with_epsilon) { ++num_of_reduced_with_special_symbols; }
		}
	}
	CHECK(num_of_reduced > 0);
	CHECK(num_of_reduced_with_special_symbols > 0);
}

// project_out() keeps the relation of its input with the words of the projected levels left out, for every proper
//  subset of the levels, including those that wrap around through level 0, such as {0, 2} of three levels. The
//  jumps are read in the jump mode given to project_out() on both sides. On a trimmed input, the result is trimmed.
TEST_CASE("mata::nft differential: project_out() leaves out the words of the projected levels", "[differential]") {
	size_t num_of_nonempty{0};
	size_t num_of_nonempty_wrapped{0};
	size_t num_of_nonempty_with_jumps{0};
	size_t num_of_nonempty_with_epsilon{0};
	size_t num_of_nonempty_with_dont_care{0};
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		for (unsigned seed{0}; seed < 300; ++seed) {
			std::mt19937 rng{seed};
			const size_t num_of_symbols{1 + seed % 2};
			const size_t num_of_levels{2 + seed % 3};
			const bool with_dont_care{seed % 3 == 1};
			const bool with_epsilon{seed % 4 == 2};
			const bool with_jumps{seed % 5 < 3};
			const Nft nft{random_nft(
				rng, 1 + draw(rng, 3), num_of_symbols, num_of_levels, with_dont_care, with_epsilon, with_jumps
			)};
			INFO(describe(seed, nft) << "jump mode " << static_cast<int>(jump_mode));
			const Nft unwound{nft.unwind_jumps(OrdVector<Symbol>{DONT_CARE}, jump_mode)};
			Nft trimmed{nft};
			trimmed.trim();
			const size_t max_length{num_of_levels == 2 ? 3U : 2U};
			for (size_t mask{1}; mask + 1 < (size_t{1} << num_of_levels); ++mask) {
				OrdVector<Level> projected{};
				for (Level level{0}; level < num_of_levels; ++level) {
					if ((mask >> level) & 1U) { projected.push_back(level); }
				}
				INFO("projected levels " << mask);
				const Nft result{project_out(nft, projected, jump_mode)};
				REQUIRE(result.levels.num_of_levels == num_of_levels - projected.size());
				const std::set<std::vector<Word>> tuples{bounded_tuples(
					result.unwind_jumps(OrdVector<Symbol>{DONT_CARE}, jump_mode), num_of_symbols, max_length
				)};
				CHECK(tuples == bounded_tuples(unwound, num_of_symbols, max_length, projected));

				const Nft from_trimmed{project_out(trimmed, projected, jump_mode)};
				Nft retrimmed{from_trimmed};
				retrimmed.trim();
				CHECK(retrimmed.num_of_states() == from_trimmed.num_of_states());
				CHECK(retrimmed.delta.num_of_transitions() == from_trimmed.delta.num_of_transitions());

				if (tuples.empty()) { continue; }
				++num_of_nonempty;
				if (projected.contains(0) && projected.contains(static_cast<Level>(num_of_levels - 1))) {
					++num_of_nonempty_wrapped;
				}
				if (with_jumps && nft.contains_jump_transitions()) { ++num_of_nonempty_with_jumps; }
				if (has_epsilon_transition(nft)) { ++num_of_nonempty_with_epsilon; }
				if (with_dont_care) { ++num_of_nonempty_with_dont_care; }
			}
		}
	}
	CHECK(num_of_nonempty > 0);
	CHECK(num_of_nonempty_wrapped > 0);
	CHECK(num_of_nonempty_with_jumps > 0);
	CHECK(num_of_nonempty_with_epsilon > 0);
	CHECK(num_of_nonempty_with_dont_care > 0);
}

// An operand carries DONT_CARE or EPSILON, never both: General matches DONT_CARE with EPSILON (#763, item 7). For the
//  same reason, General accepts tuples of words of different lengths that DONT_CARE operands do not, so with
//  DONT_CARE only the tuples of words of the same length, read without any EPSILON, are compared.
// The default compose() reads its operands with JumpMode::RepeatSymbol and takes the fast composition when they have
//  no jump transition, EPSILON or DONT_CARE. Its result must then be the general composition, EPSILON placement
//  included, which are_equivalent() reads as a letter, for every pair of single synchronization levels. A one-level
//  left operand is the layout of Nft::apply(). Two one-level operands composed without projection are the exception:
//  General synchronizes their EPSILON self-loops into an EPSILON self-loop of the result, which on one level is the
//  empty word, so these results are compared without EPSILON.
TEST_CASE(
	"mata::nft differential: the default composition of jump-free transducers is the general one", "[differential]"
) {
	size_t num_of_nonempty{0};
	for (unsigned seed{0}; seed < 200; ++seed) {
		std::mt19937 lhs_rng{seed};
		std::mt19937 rhs_rng{seed + 5'300};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t lhs_num_of_levels{1 + seed % 3};
		const size_t rhs_num_of_levels{1 + (seed / 2) % 3};
		// The number of states varies apart from the number of levels, so one-level operands have several states.
		const Nft lhs{random_nft(lhs_rng, 1 + (seed / 3) % 4, num_of_symbols, lhs_num_of_levels)};
		const Nft rhs{random_nft(rhs_rng, 1 + seed % 3, num_of_symbols, rhs_num_of_levels)};
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed + 5'300, rhs));
		for (Level lhs_sync_level{0}; lhs_sync_level < lhs_num_of_levels; ++lhs_sync_level) {
			for (Level rhs_sync_level{0}; rhs_sync_level < rhs_num_of_levels; ++rhs_sync_level) {
				for (const bool project_out : {true, false}) {
					if (project_out && lhs_num_of_levels + rhs_num_of_levels == 2) { continue; }
					INFO("sync " << lhs_sync_level << "," << rhs_sync_level << " project_out " << project_out);
					const Nft by_default{compose(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out)};
					const Nft general{compose(
						lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, JumpMode::RepeatSymbol,
						CompositionMode::General
					)};
					REQUIRE(by_default.levels.num_of_levels == general.levels.num_of_levels);
					if (lhs_num_of_levels + rhs_num_of_levels == 2) {
						CHECK(are_equivalent(remove_epsilon(by_default), remove_epsilon(general)));
					} else {
						CHECK(are_equivalent(by_default, general));
					}
					if (!general.is_lang_empty()) { ++num_of_nonempty; }
				}
			}
		}
	}
	CHECK(num_of_nonempty > 0);
}

TEST_CASE("mata::nft differential: the composition modes agree on jump-free transducers", "[differential]") {
	size_t nondeterministic_inputs{0};
	size_t composed_with_epsilon{0};
	for (unsigned seed{0}; seed < 400; ++seed) {
		for (const auto& [with_dont_care, with_epsilon] :
			 {std::pair{false, false}, std::pair{true, false}, std::pair{false, true}}) {
			std::mt19937 lhs_rng{seed};
			std::mt19937 rhs_rng{seed + 700};
			const size_t num_of_symbols{1 + seed % 2};
			const Nft lhs{random_nft(lhs_rng, 1 + seed % 2, num_of_symbols, 2, with_dont_care, with_epsilon)};
			const Nft rhs{random_nft(rhs_rng, 1 + seed % 2, num_of_symbols, 2, with_dont_care, with_epsilon)};
			INFO(describe(seed, lhs) + "\n---\n" + describe(seed + 700, rhs));
			if (!lhs.is_deterministic() || !rhs.is_deterministic()) { ++nondeterministic_inputs; }

			const Nft general{compose(lhs, rhs, 1, 0, true, JumpMode::NoJump, CompositionMode::General)};
			const Nft fast{compose(lhs, rhs, 1, 0, true, JumpMode::NoJump, CompositionMode::FastNoJump)};
			CHECK(general.levels.num_of_levels == fast.levels.num_of_levels);
			if (with_dont_care) {
				for (const Word& word : all_level_words(num_of_symbols, 4, 2)) {
					CHECK(general.is_in_lang(word) == fast.is_in_lang(word));
				}
				continue;
			}
			// The modes may place EPSILON differently, so the relations are compared as their EPSILON-erased tuples up
			//  to a bound instead of with are_equivalent().
			const std::set<std::vector<Word>> tuples{bounded_tuples(general, num_of_symbols, 3)};
			CHECK(tuples == bounded_tuples(fast, num_of_symbols, 3));
			if ((has_epsilon_transition(lhs) || has_epsilon_transition(rhs)) && !tuples.empty()) {
				++composed_with_epsilon;
			}
		}
	}
	// The two modes build the product differently only when a word reaches several states.
	CHECK(nondeterministic_inputs > 0);
	CHECK(composed_with_epsilon > 0);
}

namespace {
/// @p count of the levels {0, ..., @p num_of_levels - 1}, drawn at random, in increasing order.
OrdVector<Level> random_levels(std::mt19937& rng, const size_t num_of_levels, const size_t count) {
	std::vector<Level> levels(num_of_levels);
	for (size_t level{0}; level < num_of_levels; ++level) { levels[level] = static_cast<Level>(level); }
	std::ranges::shuffle(levels, rng);
	levels.resize(count);
	return OrdVector<Level>{levels};
}

// The direct general composition has to accept the relation of the pipeline it replaces, EPSILON placement included
//  (are_equivalent() reads EPSILON as a letter), under every jump mode, also with DONT_CARE, which the pipeline
//  matches with EPSILON too (#561), and with jump transitions. The EPSILON-erased tuples, which the comparison of the
//  composition modes above uses, are compared as well, with the jumps unwound in the jump mode.
void check_direct_general_composition(const unsigned first_seed, const unsigned end_seed) {
	size_t num_of_nonempty{0};
	size_t num_of_nonempty_with_epsilon{0};
	size_t num_of_nonempty_with_dont_care{0};
	size_t num_of_nonempty_with_jumps{0};
	// With jumps kept by the pipeline in an operand reading every aligned level, which product() has to continue.
	size_t num_of_nonempty_with_kept_jumps{0};
	size_t num_of_nonempty_multi_sync{0};
	for (unsigned seed{first_seed}; seed < end_seed; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t lhs_num_of_levels{1 + draw(rng, 4)};
		const size_t rhs_num_of_levels{1 + draw(rng, 4)};
		const size_t num_of_sync_levels{1 + draw(rng, std::min({size_t{3}, lhs_num_of_levels, rhs_num_of_levels}))};
		if (lhs_num_of_levels + rhs_num_of_levels - num_of_sync_levels == 1) { continue; }
		const bool with_epsilon{seed % 4 != 0};
		const bool with_dont_care{seed % 3 == 1};
		const bool with_jumps{seed % 5 >= 3};
		const size_t lhs_num_of_states_per_level{1 + draw(rng, 3)};
		const size_t rhs_num_of_states_per_level{1 + draw(rng, 3)};
		Nft lhs{random_nft(
			rng, lhs_num_of_states_per_level, num_of_symbols, lhs_num_of_levels, with_dont_care, with_epsilon,
			with_jumps
		)};
		Nft rhs{random_nft(
			rng, rhs_num_of_states_per_level, num_of_symbols, rhs_num_of_levels, with_dont_care, with_epsilon,
			with_jumps
		)};
		const bool has_jumps{lhs.contains_jump_transitions() || rhs.contains_jump_transitions()};
		// random_nft() numbers the zero-level states first.
		lhs.initial.insert(static_cast<State>(draw(rng, lhs_num_of_states_per_level)));
		rhs.initial.insert(static_cast<State>(draw(rng, rhs_num_of_states_per_level)));
		const OrdVector<Level> lhs_sync_levels{random_levels(rng, lhs_num_of_levels, num_of_sync_levels)};
		const OrdVector<Level> rhs_sync_levels{random_levels(rng, rhs_num_of_levels, num_of_sync_levels)};
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed, rhs));
		for (const bool project_out : {false, true}) {
			if (project_out && lhs_num_of_levels + rhs_num_of_levels == 2 * num_of_sync_levels) { continue; }
			for (const JumpMode jump_mode : {JumpMode::NoJump, JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
				INFO(
					"sync " << lhs_sync_levels << " / " << rhs_sync_levels << " project_out " << project_out
							<< " jump mode " << static_cast<int>(jump_mode)
				);
				const std::optional<Nft> direct{algorithms::compose_general_direct(
					lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out, jump_mode
				)};
				REQUIRE(direct.has_value());
				// compose_general() dispatches to the direct composition here.
				CHECK(
					algorithms::compose_general(lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out, jump_mode)
						.is_identical(*direct)
				);
				const Nft pipeline{algorithms::compose_general_reference(
					lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out, jump_mode
				)};
				REQUIRE(direct->levels.num_of_levels == pipeline.levels.num_of_levels);
				// Under AppendDontCares, an EPSILON jump reads EPSILON on every level. The two algorithms can also
				//  spell silent waiting rounds differently, so compare their tuples rather than a flattened EPSILON
				//  reading.
				const OrdVector<Symbol> keep_dont_care{DONT_CARE};
				const std::set<std::vector<Word>> tuples{
					bounded_tuples(pipeline.unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 2)
				};
				CHECK(bounded_tuples(direct->unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 2) == tuples);
				// The relation of the operands with their jumps spelled out: a jump reads one symbol on every level it
				//  covers, so composing it may not combine it with another transition of its source state.
				if (has_jumps) {
					const Nft unwound{algorithms::compose_general_reference(
						lhs.unwind_jumps(keep_dont_care, jump_mode), rhs.unwind_jumps(keep_dont_care, jump_mode),
						lhs_sync_levels, rhs_sync_levels, project_out, jump_mode
					)};
					CHECK(bounded_tuples(unwound.unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 2) == tuples);
				}
				if (!tuples.empty()) {
					++num_of_nonempty;
					if (with_epsilon) { ++num_of_nonempty_with_epsilon; }
					if (with_dont_care) { ++num_of_nonempty_with_dont_care; }
					if (has_jumps) { ++num_of_nonempty_with_jumps; }
					if (has_jumps && jump_mode != JumpMode::AppendDontCares &&
						(lhs_num_of_levels == num_of_sync_levels || rhs_num_of_levels == num_of_sync_levels)) {
						++num_of_nonempty_with_kept_jumps;
					}
					if (num_of_sync_levels > 1) { ++num_of_nonempty_multi_sync; }
				}
			}
		}
	}
	CHECK(num_of_nonempty > 0);
	CHECK(num_of_nonempty_with_epsilon > 0);
	CHECK(num_of_nonempty_with_dont_care > 0);
	CHECK(num_of_nonempty_with_jumps > 0);
	CHECK(num_of_nonempty_with_kept_jumps > 0);
	CHECK(num_of_nonempty_multi_sync > 0);
}
} // namespace

// Several test cases, as CTest runs only whole test cases in parallel and these take minutes with sanitizers.
TEST_CASE(
	"mata::nft differential: the direct general composition is the pipeline one, seeds from 0", "[differential]"
) {
	check_direct_general_composition(0, 250);
}

TEST_CASE(
	"mata::nft differential: the direct general composition is the pipeline one, seeds from 250", "[differential]"
) {
	check_direct_general_composition(250, 500);
}

// The direct general composition steps over the levels where the operands stay inside their jumps, and turns such a
//  run into a result jump transition under JumpMode::RepeatSymbol and JumpMode::AppendDontCares, once a jump spans
//  enough aligned levels. With more levels, jumps of mixed lengths and whole-round jumps (identities under
//  JumpMode::RepeatSymbol), it keeps the relation of the pipeline.
TEST_CASE("mata::nft differential: the direct general composition reads long jumps as the pipeline", "[differential]") {
	size_t num_of_nonempty{0};
	size_t num_of_results_with_jumps{0};
	for (unsigned seed{0}; seed < 300; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t lhs_num_of_levels{6 + draw(rng, 6)};
		const size_t rhs_num_of_levels{6 + draw(rng, 6)};
		const size_t num_of_sync_levels{1 + draw(rng, std::min({size_t{3}, lhs_num_of_levels, rhs_num_of_levels}))};
		const bool with_epsilon{seed % 3 != 0};
		const bool with_dont_care{seed % 4 == 1};
		const auto random_operand{[&](const size_t num_of_levels) {
			const size_t num_of_states_per_level{1 + draw(rng, 2)};
			Nft nft{random_nft(
				rng, num_of_states_per_level, num_of_symbols, num_of_levels, with_dont_care, with_epsilon, true
			)};
			// random_nft() numbers the zero-level states first.
			for (State state{0}; state < num_of_states_per_level; ++state) {
				if (draw(rng, 2) == 0) { nft.delta.add(state, static_cast<Symbol>(draw(rng, num_of_symbols)), state); }
			}
			return nft;
		}};
		const Nft lhs{random_operand(lhs_num_of_levels)};
		const Nft rhs{random_operand(rhs_num_of_levels)};
		const OrdVector<Level> lhs_sync_levels{random_levels(rng, lhs_num_of_levels, num_of_sync_levels)};
		const OrdVector<Level> rhs_sync_levels{random_levels(rng, rhs_num_of_levels, num_of_sync_levels)};
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed, rhs));
		for (const bool project_out : {false, true}) {
			if (project_out && lhs_num_of_levels + rhs_num_of_levels == 2 * num_of_sync_levels) { continue; }
			for (const JumpMode jump_mode : {JumpMode::NoJump, JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
				INFO(
					"sync " << lhs_sync_levels << " / " << rhs_sync_levels << " project_out " << project_out
							<< " jump mode " << static_cast<int>(jump_mode)
				);
				const std::optional<Nft> direct{algorithms::compose_general_direct(
					lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out, jump_mode
				)};
				REQUIRE(direct.has_value());
				const Nft pipeline{algorithms::compose_general_reference(
					lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out, jump_mode
				)};
				REQUIRE(direct->levels.num_of_levels == pipeline.levels.num_of_levels);
				CHECK(are_equivalent(*direct, pipeline, jump_mode));
				// The tuples of a round are compared where they are few enough.
				if (pipeline.levels.num_of_levels <= 12) {
					const OrdVector<Symbol> keep_dont_care{DONT_CARE};
					const std::set<std::vector<Word>> tuples{
						bounded_tuples(pipeline.unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 1)
					};
					CHECK(bounded_tuples(direct->unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 1) == tuples);
					if (!tuples.empty()) { ++num_of_nonempty; }
				}
				if (jump_mode == JumpMode::NoJump) { CHECK(!direct->contains_jump_transitions()); }
				if (jump_mode != JumpMode::NoJump && direct->contains_jump_transitions()) {
					++num_of_results_with_jumps;
				}
			}
		}
	}
	CHECK(num_of_nonempty > 0);
	CHECK(num_of_results_with_jumps > 0);
}

namespace {
/// Whether a transition of @p nft reads @p level after its first level, i.e., it is a jump over @p level.
bool jumps_over(const Nft& nft, const Level level) {
	for (const Transition& transition : nft.delta.transitions()) {
		const size_t source_level{nft.levels[transition.source]};
		const size_t end{nft.levels[transition.target] == 0 ? nft.levels.num_of_levels : nft.levels[transition.target]};
		if (source_level < level && level < end) { return true; }
	}
	return false;
}

/// Whether @p nft has a transition over DONT_CARE.
bool has_dont_care_transition(const Nft& nft) {
	for (const Transition& transition : nft.delta.transitions()) {
		if (transition.symbol == DONT_CARE) { return true; }
	}
	return false;
}

/// @p nft with its jumps unwound in @p jump_mode, DONT_CARE kept, but for the EPSILON transitions between two
/// zero-level
///  states under JumpMode::RepeatSymbol, which compose_fast_no_jump() reads as whole rounds of EPSILON already, and
///  places their EPSILON otherwise than the unwound chains.
Nft unwind_jumps_but_fast_epsilon(const Nft& nft, const JumpMode jump_mode) {
	std::vector<Transition> fast_epsilon_transitions{};
	Nft without_fast_epsilon{nft};
	// Fast EPSILON also reads EPSILON on every level under AppendDontCares, so unwind it too.
	if (nft.levels.num_of_levels > 1) {
		for (const Transition& transition : nft.delta.transitions()) {
			if (transition.symbol == EPSILON && nft.levels[transition.source] == 0 &&
				nft.levels[transition.target] == 0) {
				fast_epsilon_transitions.push_back(transition);
			}
		}
		for (const Transition& transition : fast_epsilon_transitions) { without_fast_epsilon.delta.remove(transition); }
	}
	Nft unwound{without_fast_epsilon.unwind_jumps(OrdVector<Symbol>{DONT_CARE}, jump_mode)};
	for (const Transition& transition : fast_epsilon_transitions) { unwound.delta.add(transition); }
	return unwound;
}
} // namespace

// compose_fast() reads a jump transition without unwinding it, and its result reads its jumps in the jump mode. With
//  them unwound, it accepts the relation of compose_fast_no_jump() on the operands with their jumps unwound in the
//  jump mode (also its fast EPSILON moves, which read EPSILON on every level), EPSILON placement included:
//  are_equivalent() reads EPSILON as a letter. Wherever the general composition reads the operands alike, which
//  compose_fast() documents, it accepts the general relation too, as EPSILON-erased bounded tuples, and as a whole
//  without EPSILON.
TEST_CASE("mata::nft differential: the fast composition reads jump transitions", "[differential]") {
	size_t num_of_nonempty_with_jumps{0};
	size_t num_of_nonempty_with_epsilon{0};
	size_t num_of_nonempty_with_dont_care{0};
	size_t num_of_nonempty_projected{0};
	size_t num_of_nonempty_alike_with_jumps{0};
	size_t num_of_nonempty_equivalent_with_jumps{0};
	size_t num_of_differing_dont_care_on_sync{0};
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		size_t num_of_nonempty_in_mode{0};
		for (unsigned seed{0}; seed < 600; ++seed) {
			std::mt19937 rng{seed};
			const size_t num_of_symbols{1 + seed % 2};
			const size_t lhs_num_of_levels{1 + draw(rng, 4)};
			const size_t rhs_num_of_levels{1 + draw(rng, 4)};
			if (lhs_num_of_levels + rhs_num_of_levels == 2) { continue; }
			const bool with_epsilon{seed % 3 == 1};
			const bool with_dont_care{seed % 4 == 2};
			const size_t lhs_num_of_states_per_level{1 + draw(rng, 3)};
			const size_t rhs_num_of_states_per_level{1 + draw(rng, 3)};
			Nft lhs{random_nft(
				rng, lhs_num_of_states_per_level, num_of_symbols, lhs_num_of_levels, with_dont_care, with_epsilon, true
			)};
			Nft rhs{random_nft(
				rng, rhs_num_of_states_per_level, num_of_symbols, rhs_num_of_levels, with_dont_care, with_epsilon, true
			)};
			// random_nft() numbers the zero-level states first.
			lhs.initial.insert(static_cast<State>(draw(rng, lhs_num_of_states_per_level)));
			rhs.initial.insert(static_cast<State>(draw(rng, rhs_num_of_states_per_level)));
			const auto lhs_sync_level{static_cast<Level>(draw(rng, lhs_num_of_levels))};
			const auto rhs_sync_level{static_cast<Level>(draw(rng, rhs_num_of_levels))};
			const bool has_jumps{lhs.contains_jump_transitions() || rhs.contains_jump_transitions()};
			const bool has_epsilon{has_epsilon_transition(lhs) || has_epsilon_transition(rhs)};
			const bool has_dont_care{has_dont_care_transition(lhs) || has_dont_care_transition(rhs)};
			// What the general composition reads otherwise: DONT_CARE, which it matches with EPSILON (#561).
			const bool reads_dont_care_on_sync{
				has_dont_care || (jump_mode == JumpMode::AppendDontCares &&
								  (jumps_over(lhs, lhs_sync_level) || jumps_over(rhs, rhs_sync_level)))
			};
			const bool alike{!reads_dont_care_on_sync};
			INFO(describe(seed, lhs) + "\n---\n" + describe(seed, rhs));
			for (const bool project_out : {false, true}) {
				INFO(
					"sync " << lhs_sync_level << " / " << rhs_sync_level << " project_out " << project_out
							<< " jump mode " << static_cast<int>(jump_mode)
				);
				const Nft fast{
					algorithms::compose_fast(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, jump_mode)
				};
				const OrdVector<Symbol> keep_dont_care{DONT_CARE};
				const Nft fast_unwound{fast.unwind_jumps(keep_dont_care, jump_mode)};
				const Nft unwound{algorithms::compose_fast_no_jump(
					unwind_jumps_but_fast_epsilon(lhs, jump_mode), unwind_jumps_but_fast_epsilon(rhs, jump_mode),
					lhs_sync_level, rhs_sync_level, project_out
				)};
				REQUIRE(fast.levels.num_of_levels == unwound.levels.num_of_levels);
				CHECK(are_equivalent(fast_unwound, unwound));
				const std::set<std::vector<Word>> tuples{bounded_tuples(fast_unwound, num_of_symbols, 2)};
				CHECK(bounded_tuples(unwound, num_of_symbols, 2) == tuples);
				// The other normalizations keep the relation, though not the placement of EPSILON.
				for (const CompositionNormalization normalization :
					 {CompositionNormalization::GeneratedOnly, CompositionNormalization::Full}) {
					const Nft normalized{algorithms::compose_fast(
						lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, jump_mode, normalization
					)};
					INFO("normalization " << static_cast<int>(normalization));
					CHECK(
						bounded_tuples(normalized.unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 2) == tuples
					);
				}

				const Nft general{
					algorithms::compose_general(lhs, rhs, {lhs_sync_level}, {rhs_sync_level}, project_out, jump_mode)
				};
				if (alike) {
					CHECK(bounded_tuples(general.unwind_jumps(keep_dont_care, jump_mode), num_of_symbols, 2) == tuples);
				}
				if (alike && !has_epsilon) {
					CHECK(are_equivalent(fast, general, jump_mode));
				} else if (!has_epsilon && !has_dont_care && !are_equivalent(fast, general, jump_mode)) {
					// The relations the general composition reads otherwise do differ.
					++num_of_differing_dont_care_on_sync;
				}
				if (tuples.empty()) { continue; }
				++num_of_nonempty_in_mode;
				if (has_jumps) { ++num_of_nonempty_with_jumps; }
				if (has_epsilon) { ++num_of_nonempty_with_epsilon; }
				if (has_dont_care) { ++num_of_nonempty_with_dont_care; }
				if (project_out) { ++num_of_nonempty_projected; }
				if (alike && has_jumps) { ++num_of_nonempty_alike_with_jumps; }
				if (alike && !has_epsilon && has_jumps) { ++num_of_nonempty_equivalent_with_jumps; }
			}
		}
		CHECK(num_of_nonempty_in_mode > 0);
	}
	CHECK(num_of_nonempty_with_jumps > 0);
	CHECK(num_of_nonempty_with_epsilon > 0);
	CHECK(num_of_nonempty_with_dont_care > 0);
	CHECK(num_of_nonempty_projected > 0);
	CHECK(num_of_nonempty_alike_with_jumps > 0);
	CHECK(num_of_nonempty_equivalent_with_jumps > 0);
	CHECK(num_of_differing_dont_care_on_sync > 0);
}

TEST_CASE("mata::nft differential: composing with an empty operand keeps the level count", "[differential]") {
	for (unsigned seed{0}; seed < 20; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		const Nft nft{random_nft(rng, 1 + seed % 3, num_of_symbols, 2)};
		const Nft empty{Nft::with_levels(2)};
		INFO(describe(seed, nft));

		// An empty operand empties the language but must not lose the levels of the result.
		for (const auto& [lhs, rhs] :
			 {std::pair{std::cref(nft), std::cref(empty)}, std::pair{std::cref(empty), std::cref(nft)},
			  std::pair{std::cref(empty), std::cref(empty)}}) {
			const Nft general{compose(lhs.get(), rhs.get(), 1, 0, true, JumpMode::NoJump, CompositionMode::General)};
			const Nft fast{compose(lhs.get(), rhs.get(), 1, 0, true, JumpMode::NoJump, CompositionMode::FastNoJump)};
			CHECK(general.levels.num_of_levels == 2);
			CHECK(fast.levels.num_of_levels == 2);
			CHECK(general.is_lang_empty());
			CHECK(fast.is_lang_empty());
		}
	}
}

// The normalization of the composition result rewrites EPSILON runs and duplicate states only. EPSILON transitions
//  inside the rounds, fast EPSILON moves (zero-level to zero-level) and one-level operands with EPSILON make the
//  composer generate them.
TEST_CASE("mata::nft differential: compose() normalization keeps the relation and never grows", "[differential]") {
	size_t num_of_shrunk{0};
	for (unsigned seed{0}; seed < 120; ++seed) {
		std::mt19937 lhs_rng{seed};
		std::mt19937 rhs_rng{seed + 2'100};
		const size_t num_of_symbols{1 + seed % 2};
		const size_t num_of_states_per_level{1 + seed % 3};
		Nft lhs{random_nft(lhs_rng, num_of_states_per_level, num_of_symbols, 2, false, true)};
		const size_t rhs_num_of_levels{1 + (seed / 2) % 2};
		Nft rhs{random_nft(rhs_rng, num_of_states_per_level, num_of_symbols, rhs_num_of_levels, false, true)};
		// Fast EPSILON moves between the zero-level states, cycles included.
		for (Nft* const nft : {&lhs, &rhs}) {
			std::mt19937& rng{nft == &lhs ? lhs_rng : rhs_rng};
			for (State source{0}; source < nft->num_of_states(); ++source) {
				if (nft->levels[source] != 0 || draw(rng, 2) != 0) { continue; }
				State target{static_cast<State>(draw(rng, nft->num_of_states()))};
				while (nft->levels[target] != 0) { target = static_cast<State>(draw(rng, nft->num_of_states())); }
				if (target != source) { nft->delta.add(source, EPSILON, target); }
			}
		}
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed + 2'100, rhs));

		for (const bool project_out : {true, false}) {
			const Nft raw{compose(
				lhs, rhs, 1, 0, project_out, JumpMode::NoJump, CompositionMode::FastNoJump,
				CompositionNormalization::None
			)};
			const Nft normalized{compose(
				lhs, rhs, 1, 0, project_out, JumpMode::NoJump, CompositionMode::FastNoJump,
				CompositionNormalization::GeneratedOnly
			)};
			INFO("project_out " << project_out);
			REQUIRE(raw.levels.num_of_levels == normalized.levels.num_of_levels);
			CHECK(normalized.num_of_states() <= raw.num_of_states());
			CHECK(normalized.delta.num_of_transitions() <= raw.delta.num_of_transitions());
			if (normalized.num_of_states() < raw.num_of_states()) { ++num_of_shrunk; }
			for (const State state : normalized.initial) { CHECK(normalized.levels[state] == 0); }
			for (const State state : normalized.final) { CHECK(normalized.levels[state] == 0); }

			// Every tuple of words up to length 2, one word per level, is accepted by both or by neither.
			const size_t num_of_levels{raw.levels.num_of_levels};
			const std::vector<Word> words{all_level_words(num_of_symbols, 2, 1)};
			std::vector<Word> tuple(num_of_levels);
			std::vector<size_t> indices(num_of_levels, 0);
			while (true) {
				for (size_t level{0}; level < num_of_levels; ++level) { tuple[level] = words[indices[level]]; }
				CHECK(raw.is_in_lang_by_levels(tuple) == normalized.is_in_lang_by_levels(tuple));
				size_t level{0};
				while (level < num_of_levels && ++indices[level] == words.size()) { indices[level++] = 0; }
				if (level == num_of_levels) { break; }
			}
		}
	}
	CHECK(num_of_shrunk > 0);
}

// CompositionNormalization::Trim may build the composition of the reverted operands and revert it: reverting an NFT
//  of n levels moves level l to n - 1 - l, so the reverted RHS composed with the reverted LHS on the mirrored
//  synchronization levels has to be the reverted composition, with the levels of the result in the same order.
TEST_CASE("mata::nft differential: composing the reverted operands gives the reverted composition", "[differential]") {
	size_t num_of_nonempty{0};
	for (unsigned seed{0}; seed < 150; ++seed) {
		std::mt19937 lhs_rng{seed};
		std::mt19937 rhs_rng{seed + 3'100};
		const size_t num_of_symbols{1 + seed % 3};
		const size_t num_of_states_per_level{1 + seed % 3};
		const bool with_epsilon{seed % 2 == 0};
		Nft lhs{random_nft(lhs_rng, num_of_states_per_level, num_of_symbols, 2, false, with_epsilon)};
		const size_t rhs_num_of_levels{1 + (seed / 2) % 3};
		Nft rhs{random_nft(rhs_rng, num_of_states_per_level, num_of_symbols, rhs_num_of_levels, false, with_epsilon)};
		// Fast EPSILON moves between the zero-level states.
		for (Nft* const nft : {&lhs, &rhs}) {
			std::mt19937& rng{nft == &lhs ? lhs_rng : rhs_rng};
			for (State source{0}; source < nft->num_of_states(); ++source) {
				if (!with_epsilon || nft->levels[source] != 0 || draw(rng, 2) != 0) { continue; }
				State target{static_cast<State>(draw(rng, nft->num_of_states()))};
				while (nft->levels[target] != 0) { target = static_cast<State>(draw(rng, nft->num_of_states())); }
				if (target != source) { nft->delta.add(source, EPSILON, target); }
			}
		}
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed + 3'100, rhs));

		for (const Level lhs_sync_level : {Level{0}, Level{1}}) {
			for (Level rhs_sync_level{0}; rhs_sync_level < rhs_num_of_levels; ++rhs_sync_level) {
				for (const bool project_out : {true, false}) {
					if (project_out && rhs_num_of_levels == 1) { continue; } // would leave the LHS's other level only
					INFO("sync " << lhs_sync_level << "," << rhs_sync_level << " project_out " << project_out);
					Nft forward{compose(
						lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, JumpMode::NoJump,
						CompositionMode::FastNoJump, CompositionNormalization::None
					)};
					forward.trim();
					Nft reverted{revert(compose(
						revert(rhs), revert(lhs), static_cast<Level>(rhs_num_of_levels - 1 - rhs_sync_level),
						static_cast<Level>(1 - lhs_sync_level), project_out, JumpMode::NoJump,
						CompositionMode::FastNoJump, CompositionNormalization::None
					))};
					reverted.trim();
					const Nft trimmed{compose(
						lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, JumpMode::NoJump,
						CompositionMode::FastNoJump, CompositionNormalization::Trim
					)};
					REQUIRE(reverted.levels.num_of_levels == forward.levels.num_of_levels);
					REQUIRE(trimmed.levels.num_of_levels == forward.levels.num_of_levels);
					const std::set<std::vector<Word>> tuples{bounded_tuples(forward, num_of_symbols, 2)};
					CHECK(bounded_tuples(reverted, num_of_symbols, 2) == tuples);
					CHECK(bounded_tuples(trimmed, num_of_symbols, 2) == tuples);
					CHECK(trimmed.num_of_states() == forward.num_of_states());
					if (!tuples.empty()) { ++num_of_nonempty; }
				}
			}
		}
	}
	CHECK(num_of_nonempty > 0);
}

// A cycle of the LHS, entered from its initial state and never left, that the RHS follows forever: the forward
//  composition builds more states than CompositionNormalization::Trim lets it before it composes the reverted
//  operands, which start from the final states and never enter the cycle.
TEST_CASE(
	"mata::nft differential: Trim composes from the final states when the forward composition is dead", "[differential]"
) {
	constexpr Symbol a{0};
	constexpr Symbol x{1};
	constexpr Symbol y{2};
	constexpr Symbol z{3};
	constexpr State cycle_length{40'000};
	// lhs: a/a from state 0 into the cycle of its zero-level states 1, ..., cycle_length, and x/y from state 0 to the
	//  final state.
	Nft lhs{Nft::with_levels(2)};
	for (State state{0}; state <= cycle_length; ++state) { lhs.add_state_with_level(0); }
	for (State state{0}; state <= cycle_length; ++state) {
		const State inner{lhs.add_state_with_level(1)};
		lhs.delta.add(state, a, inner);
		lhs.delta.add(inner, a, state % cycle_length + 1);
	}
	const State lhs_inner{lhs.add_state_with_level(1)};
	const State lhs_final{lhs.add_state_with_level(0)};
	lhs.delta.add(0, x, lhs_inner);
	lhs.delta.add(lhs_inner, y, lhs_final);
	lhs.initial.insert(0);
	lhs.final.insert(lhs_final);
	// rhs: a/a forever, or y/z to the final state.
	Nft rhs{Nft::with_levels(2)};
	const State rhs_initial{rhs.add_state_with_level(0)};
	const State rhs_loop{rhs.add_state_with_level(1)};
	const State rhs_inner{rhs.add_state_with_level(1)};
	const State rhs_final{rhs.add_state_with_level(0)};
	rhs.delta.add(rhs_initial, a, rhs_loop);
	rhs.delta.add(rhs_loop, a, rhs_initial);
	rhs.delta.add(rhs_initial, y, rhs_inner);
	rhs.delta.add(rhs_inner, z, rhs_final);
	rhs.initial.insert(rhs_initial);
	rhs.final.insert(rhs_final);

	const Nft projected{
		compose(lhs, rhs, 1, 0, true, JumpMode::NoJump, CompositionMode::FastNoJump, CompositionNormalization::Trim)
	};
	CHECK(projected.levels.num_of_levels == 2);
	CHECK(projected.num_of_states() == 3);
	CHECK(bounded_tuples(projected, 4, 2) == std::set<std::vector<Word>>{{Word{x}, Word{z}}});

	const Nft kept{
		compose(lhs, rhs, 1, 0, false, JumpMode::NoJump, CompositionMode::FastNoJump, CompositionNormalization::Trim)
	};
	CHECK(kept.levels.num_of_levels == 3);
	CHECK(kept.num_of_states() == 4);
	CHECK(bounded_tuples(kept, 4, 2) == std::set<std::vector<Word>>{{Word{x}, Word{y}, Word{z}}});
}

// Both directions build more states than the first turn of CompositionNormalization::Trim allows, so each is
//  continued in later turns: nothing built in an earlier turn may be lost or built twice, whichever direction
//  finishes.
TEST_CASE("mata::nft differential: Trim continues both directions over several turns", "[differential]") {
	constexpr Symbol a{0};
	constexpr State chain_length{50'000};
	// lhs: a chain of a/a steps from the initial to the final state.
	const auto make_lhs = [&]() {
		Nft lhs{Nft::with_levels(2)};
		for (State state{0}; state <= chain_length; ++state) { lhs.add_state_with_level(0); }
		for (State state{0}; state < chain_length; ++state) {
			const State inner{lhs.add_state_with_level(1)};
			lhs.delta.add(state, a, inner);
			lhs.delta.add(inner, a, state + 1);
		}
		lhs.initial.insert(0);
		lhs.final.insert(chain_length);
		return lhs;
	};
	// rhs: a/a forever.
	Nft rhs{Nft::with_levels(2)};
	const State rhs_root{rhs.add_state_with_level(0)};
	const State rhs_inner{rhs.add_state_with_level(1)};
	rhs.delta.add(rhs_root, a, rhs_inner);
	rhs.delta.add(rhs_inner, a, rhs_root);
	rhs.initial.insert(rhs_root);
	rhs.final.insert(rhs_root);

	const auto check = [&](const Nft& lhs) {
		Nft expected{compose(
			lhs, rhs, 1, 0, false, JumpMode::NoJump, CompositionMode::FastNoJump, CompositionNormalization::None
		)};
		expected.trim();
		const Nft trimmed{compose(
			lhs, rhs, 1, 0, false, JumpMode::NoJump, CompositionMode::FastNoJump, CompositionNormalization::Trim
		)};
		// The relation is the single chain, one state per level of each step.
		REQUIRE(expected.num_of_states() == 3 * chain_length + 1);
		CHECK(trimmed.num_of_states() == expected.num_of_states());
		CHECK(trimmed.delta.num_of_transitions() == expected.delta.num_of_transitions());
		CHECK(trimmed.initial.size() == 1);
		CHECK(trimmed.final.size() == 1);
		CHECK(trimmed.levels.num_of_levels == 3);
	};

	SECTION("The forward composition finishes in a later turn") { check(make_lhs()); }

	SECTION("The composition of the reverted operands finishes in a later turn") {
		// A dead cycle entered from the initial state, which only the forward composition builds.
		constexpr State cycle_length{150'000};
		Nft lhs{make_lhs()};
		const State cycle_start{static_cast<State>(lhs.num_of_states())};
		for (State state{0}; state < cycle_length; ++state) { lhs.add_state_with_level(0); }
		for (State state{0}; state < cycle_length; ++state) {
			const State inner{lhs.add_state_with_level(1)};
			lhs.delta.add(state == 0 ? State{0} : cycle_start + state, a, inner);
			lhs.delta.add(inner, a, cycle_start + (state + 1) % cycle_length);
		}
		check(lhs);
	}
}

// is_universal() demands a final state only after whole rounds of the levels: a transducer with n levels can only be
//  final after a multiple of n symbols. The complement is the independent reference ("naive" throws "is_universal
//  naive algorithm is not implemented for NFTs"), and the complete transducer below accepts every word.
TEST_CASE(
	"mata::nft differential: universality agrees with the complement on multi-level transducers", "[differential]"
) {
	for (unsigned seed{0}; seed < 100; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 2};
		// Genuine multi-level transducers: two and three levels, each holding its own states.
		const size_t num_of_levels{2 + seed % 2};
		const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(num_of_symbols)};
		const Nft nft{random_nft(rng, 1 + seed % 3, num_of_symbols, num_of_levels)};
		INFO(describe(seed, nft));

		const bool universal{nft.is_universal(*alphabet, {{"algorithm", "antichains"}})};
		CHECK(universal == complement(nft, *alphabet).is_lang_empty());

		// A universal transducer accepts every word over the alphabet, so a rejected bounded word
		//  refutes universality.
		for (const Word& word : all_level_words(num_of_symbols, 2 * num_of_levels, num_of_levels)) {
			if (!nft.is_in_lang(word)) {
				CHECK(!universal);
				break;
			}
		}
	}

	// A complete two-level transducer whose level-0 state is final accepts every word of the
	//  alphabet; the bounded check confirms it, is_universal() does not.
	const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(2)};
	Nft universal{Nft::with_levels(2, 2)};
	universal.levels[1] = 1;
	universal.initial.insert(0);
	universal.final.insert(0);
	for (Symbol symbol{0}; symbol < 2; ++symbol) {
		universal.delta.add(0, symbol, 1);
		universal.delta.add(1, symbol, 0);
	}
	for (const Word& word : all_level_words(2, 4, 2)) { CHECK(universal.is_in_lang(word)); }
	CHECK(complement(universal, *alphabet).is_lang_empty());
	CHECK(universal.is_universal(*alphabet, {{"algorithm", "antichains"}}));
}

// The complement of a transducer without an initial state, whose language is empty, accepts every word, not only the
//  empty one.
TEST_CASE("mata::nft differential: complement of a transducer without initial states is universal", "[differential]") {
	const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(2)};
	const Nft empty{Nft::with_levels(2)};
	const Nft complemented{complement(empty, *alphabet)};
	for (const Word& word : all_level_words(2, 4, 2)) {
		CHECK(!empty.is_in_lang(word));
		CHECK(complemented.is_in_lang(word));
	}
}

// complement() expands jump transitions: the complement of the transducer below rejects exactly the words it accepts,
//  as the complement of the two-state-per-level transducer of the same language does.
TEST_CASE("mata::nft differential: complement of a transducer with a jump transition", "[differential]") {
	const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(2)};
	// Both states stay on level 0, so 0 -0-> 1 is one transition over both levels, read as the pair
	//  (0, 0) under RepeatSymbol.
	Nft jumping{Nft::with_levels(2, 2)};
	jumping.initial.insert(0);
	jumping.final.insert(1);
	jumping.delta.add(0, 0, 1);
	const Nft complemented{complement(jumping, *alphabet)};
	for (const Word& word : all_level_words(2, 4, 2)) {
		CHECK(jumping.is_in_lang(word) != complemented.is_in_lang(word));
	}
}

// complement() expands DONT_CARE to every symbol of the alphabet: the complement of the transducer below rejects
//  exactly the words it accepts, as the complement of the same language written with concrete symbols does.
TEST_CASE("mata::nft differential: complement of a transducer with DONT_CARE", "[differential]") {
	const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(2)};
	// 0 -DONT_CARE-> 1 -0-> 0 with 0 final: the transducer accepts (x, 0) for every symbol x.
	Nft dont_care{Nft::with_levels(2, 2)};
	dont_care.levels[1] = 1;
	dont_care.initial.insert(0);
	dont_care.final.insert(0);
	dont_care.delta.add(0, DONT_CARE, 1);
	dont_care.delta.add(1, 0, 0);
	const Nft complemented{complement(dont_care, *alphabet)};
	for (const Word& word : all_level_words(2, 4, 2)) {
		CHECK(dont_care.is_in_lang(word) != complemented.is_in_lang(word));
	}
}

// A hidden sweep over larger transducers and longer words; the default run stays fast.
TEST_CASE("mata::nft differential: larger sweep", "[.differential-sweep]") {
	for (unsigned seed{0}; seed < 300; ++seed) {
		const size_t num_of_symbols{1 + seed % 3};
		const size_t num_of_levels{2 + seed % 2};
		const std::shared_ptr<EnumAlphabet> alphabet{alphabet_of(num_of_symbols)};
		std::mt19937 lhs_rng{seed};
		std::mt19937 rhs_rng{seed + 900};
		const Nft lhs{random_nft(lhs_rng, 1 + seed % 4, num_of_symbols, num_of_levels)};
		const Nft rhs{random_nft(rhs_rng, 1 + seed % 4, num_of_symbols, num_of_levels)};
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed + 900, rhs));

		const Nft complemented{complement(lhs, *alphabet)};
		for (const Word& word : all_level_words(num_of_symbols, 3 * num_of_levels, num_of_levels)) {
			CHECK(lhs.is_in_lang(word) != complemented.is_in_lang(word));
		}
		CHECK(
			is_included(lhs, rhs, alphabet.get(), JumpMode::RepeatSymbol, {{"algorithm", "naive"}}) ==
			is_included(lhs, rhs, alphabet.get(), JumpMode::RepeatSymbol, {{"algorithm", "antichains"}})
		);
		CHECK(lhs.is_universal(*alphabet, {{"algorithm", "antichains"}}) == complemented.is_lang_empty());

		// The composition modes, on two-level operands that carry DONT_CARE or EPSILON, compared as in the
		//  [differential] test case above.
		for (const bool with_epsilon : {false, true}) {
			std::mt19937 composed_lhs_rng{seed + 1'300};
			std::mt19937 composed_rhs_rng{seed + 1'700};
			const Nft composed_lhs{
				random_nft(composed_lhs_rng, 1 + seed % 3, num_of_symbols, 2, !with_epsilon, with_epsilon)
			};
			const Nft composed_rhs{
				random_nft(composed_rhs_rng, 1 + seed % 3, num_of_symbols, 2, !with_epsilon, with_epsilon)
			};
			INFO(describe(seed + 1'300, composed_lhs) + "\n---\n" + describe(seed + 1'700, composed_rhs));
			const Nft general{
				compose(composed_lhs, composed_rhs, 1, 0, true, JumpMode::NoJump, CompositionMode::General)
			};
			const Nft fast{
				compose(composed_lhs, composed_rhs, 1, 0, true, JumpMode::NoJump, CompositionMode::FastNoJump)
			};
			CHECK(general.levels.num_of_levels == fast.levels.num_of_levels);
			if (with_epsilon) {
				CHECK(bounded_tuples(general, num_of_symbols, 3) == bounded_tuples(fast, num_of_symbols, 3));
			} else {
				for (const Word& word : all_level_words(num_of_symbols, 6, 2)) {
					CHECK(general.is_in_lang(word) == fast.is_in_lang(word));
				}
			}
		}
	}
}

namespace {

/// A random NFT over {0, ..., num_of_symbols - 1} with jumps: a transition from level l goes to any of the levels
///  l + 1, ..., num_of_levels (level 0 standing for num_of_levels), so it spans one level or jumps over several.
///  @p with_dont_care and @p with_epsilon add DONT_CARE and EPSILON transitions; @p with_extra_finals makes more
///  level-0 states final.
Nft random_nft_with_jumps(
	std::mt19937& rng,
	const size_t num_of_states_per_level,
	const size_t num_of_symbols,
	const size_t num_of_levels,
	const bool with_dont_care,
	const bool with_epsilon,
	const bool with_extra_finals
) {
	Nft nft{Nft::with_levels(num_of_levels)};
	std::vector<std::vector<State>> states_by_level(num_of_levels);
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (size_t index{0}; index < num_of_states_per_level; ++index) {
			states_by_level[level].push_back(nft.add_state_with_level(static_cast<Level>(level)));
		}
	}
	for (size_t initial{0}, initials{1 + draw(rng, 2)}; initial < initials; ++initial) {
		nft.initial.insert(states_by_level[0][draw(rng, num_of_states_per_level)]);
	}
	for (const State state : states_by_level[0]) {
		if (draw(rng, 3) == 0) { nft.final.insert(state); }
	}
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (const State source : states_by_level[level]) {
			// Only level-0 states may be final; the draw stays so that the seeds keep their transducers.
			if (with_extra_finals && draw(rng, 10) == 0 && level == 0) { nft.final.insert(source); }
			for (size_t transition{0}, transitions{draw(rng, 4)}; transition < transitions; ++transition) {
				Symbol symbol{static_cast<Symbol>(draw(rng, num_of_symbols))};
				if (const size_t kind{draw(rng, 6)}; with_dont_care && kind == 0) {
					symbol = DONT_CARE;
				} else if (with_epsilon && kind == 1) {
					symbol = EPSILON;
				}
				size_t target_level{(level + 1 + draw(rng, num_of_levels - level)) % num_of_levels};
				nft.delta.add(source, symbol, states_by_level[target_level][draw(rng, num_of_states_per_level)]);
			}
		}
	}
	return nft;
}

/// Statistics of the lazy-against-unwound inclusion checks, so that the corpus provably covers both answers.
struct LazyInclusionStats {
	size_t included{0};
	size_t not_included{0};
	size_t with_jumps{0};
	/// Pairs with jumps and no DONT_CARE transition, read lazily also under RepeatSymbol and NoJump.
	size_t jumps_without_dont_care{0};
};

/// Checks the antichain inclusion of the transducers of @p seed, with up to @p max_states_per_level states per level
///  and up to @p max_levels levels, both ways, and their equivalence, against the inclusion of the unwound
///  transducers, under every jump mode, and replays each counterexample on the unwound ones.
void check_lazy_inclusion(
	const unsigned seed, const size_t max_states_per_level, const size_t max_levels, LazyInclusionStats& stats
) {
	std::mt19937 rng{seed};
	const size_t num_of_symbols{1 + seed % 3};
	const size_t num_of_levels{1 + (seed / 3) % max_levels};
	const size_t num_of_states_per_level{1 + (seed / 2) % max_states_per_level};
	const bool with_dont_care{seed % 2 == 0};
	const bool with_epsilon{seed % 3 == 0};
	const bool with_extra_finals{seed % 5 == 0};
	const Nft lhs{random_nft_with_jumps(
		rng, num_of_states_per_level, num_of_symbols, num_of_levels, with_dont_care, with_epsilon, with_extra_finals
	)};
	Nft rhs{random_nft_with_jumps(
		rng, num_of_states_per_level, num_of_symbols, num_of_levels, with_dont_care, with_epsilon, with_extra_finals
	)};
	if (seed % 3 == 1) {
		// rhs grows lhs by a few transitions, so lhs is included in it. Each goes to level 0 or a higher level, as
		//  inclusion requires.
		rhs = lhs;
		const size_t num_of_states{rhs.num_of_states()};
		for (size_t transition{0}, transitions{draw(rng, 4)}; transition < transitions; ++transition) {
			const Symbol symbol{draw(rng, 4) == 0 ? DONT_CARE : static_cast<Symbol>(draw(rng, num_of_symbols))};
			const auto source{static_cast<State>(draw(rng, num_of_states))};
			std::vector<State> targets{};
			for (State target{0}; target < num_of_states; ++target) {
				if (rhs.levels[target] == 0 || rhs.levels[target] > rhs.levels[source]) { targets.push_back(target); }
			}
			rhs.delta.add(source, symbol, targets[draw(rng, targets.size())]);
		}
	}
	if (lhs.contains_jump_transitions() || rhs.contains_jump_transitions()) {
		++stats.with_jumps;
		const auto has_dont_care = [](const Nft& nft) {
			return std::ranges::any_of(nft.delta, [](const StatePost& state_post) {
				return state_post.find(DONT_CARE) != state_post.end();
			});
		};
		if (!has_dont_care(lhs) && !has_dont_care(rhs)) { ++stats.jumps_without_dont_care; }
	}

	// The symbols that replace DONT_CARE: those of both transducers, a full or a partial alphabet, one with EPSILON,
	//  none, DONT_CARE alone (kept as a letter, also when the transducers use no other symbol), and DONT_CARE among
	//  others.
	std::shared_ptr<EnumAlphabet> alphabet{};
	switch (seed % 7) {
		case 0:
			break;
		case 1:
			alphabet = alphabet_of(num_of_symbols);
			break;
		case 2:
			alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0});
			break;
		case 3:
			alphabet = alphabet_of(num_of_symbols);
			alphabet->add_new_symbol(EPSILON);
			break;
		case 4:
			alphabet = std::make_shared<EnumAlphabet>();
			break;
		case 5:
			alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{DONT_CARE});
			break;
		default:
			alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0, DONT_CARE});
			break;
	}
	mata::utils::OrdVector<Symbol> symbols{};
	if (alphabet != nullptr) {
		symbols = alphabet->get_alphabet_symbols();
	} else {
		// Mirror unwinding_symbols(): without a concrete symbol, keep DONT_CARE as the marker that every input
		//  letter behaves alike, so that the replay reads the same words as the inclusion did.
		symbols = OrdVector<Symbol>::set_union(lhs.delta.get_used_symbols(), rhs.delta.get_used_symbols());
		while (!symbols.empty() && symbols.back() >= DONT_CARE) { symbols.pop_back(); }
		if (symbols.empty() && (has_dont_care_transition(lhs) || has_dont_care_transition(rhs))) {
			symbols.insert(DONT_CARE);
		}
	}
	INFO(describe(seed, lhs) + "\n---\n" + describe(seed, rhs) + "\nalphabet variant " + std::to_string(seed % 7));

	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		INFO("jump mode " << static_cast<int>(jump_mode));
		std::array<bool, 2> eager_answers{};
		for (const bool forward : {true, false}) {
			const Nft& smaller{forward ? lhs : rhs};
			const Nft& bigger{forward ? rhs : lhs};
			INFO(std::string{forward ? "lhs <= rhs" : "rhs <= lhs"});
			Run cex{};
			const bool lazy{algorithms::is_included_antichains(smaller, bigger, alphabet.get(), &cex, jump_mode)};
			const bool eager{
				algorithms::is_included_antichains_unwound(smaller, bigger, alphabet.get(), nullptr, jump_mode)
			};
			REQUIRE(lazy == eager);
			eager_answers[forward ? 0 : 1] = eager;
			if (lazy) {
				++stats.included;
				continue;
			}
			++stats.not_included;
			// The counterexample is a word of the unwound smaller transducer and not of the unwound bigger one, read
			//  along a path from an initial to a final state of the smaller transducer.
			CHECK(smaller.to_nfa_update_copy(symbols, jump_mode).is_in_lang(cex.word));
			CHECK(!bigger.to_nfa_update_copy(symbols, jump_mode).is_in_lang(cex.word));
			REQUIRE(cex.path.size() == cex.word.size() + 1);
			CHECK(smaller.initial.contains(cex.path.front()));
			CHECK(smaller.final.contains(cex.path.back()));
		}
		CHECK(
			are_equivalent(lhs, rhs, alphabet.get(), jump_mode, {{"algorithm", "antichains"}}) ==
			(eager_answers[0] && eager_answers[1])
		);
	}
}

} // namespace

TEST_CASE("mata::nft differential: the inclusion algorithms agree for all symbols and alphabets", "[differential]") {
	size_t num_of_included{0};
	size_t num_of_not_included{0};
	for (unsigned seed{0}; seed < 600; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_symbols{1 + seed % 3};
		const size_t num_of_levels{1 + (seed / 3) % 3};
		const auto random = [&]() {
			return random_nft_with_jumps(
				rng, 1 + (seed / 2) % 3, num_of_symbols, num_of_levels, seed % 2 == 0, seed % 4 < 2, seed % 5 == 0
			);
		};
		const Nft lhs{random()};
		const Nft rhs{seed % 3 == 0 ? union_nondet(lhs, random()) : random()};
		INFO(describe(seed, lhs) + "\n---\n" + describe(seed, rhs));

		// No alphabet, one with all letters or with only one of them.
		const EnumAlphabet one_letter{0};
		const std::shared_ptr<EnumAlphabet> all_letters{alphabet_of(num_of_symbols)};
		const std::array<const mata::Alphabet*, 3> alphabets{nullptr, all_letters.get(), &one_letter};
		for (const mata::Alphabet* const alphabet : alphabets) {
			for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
				INFO("jump mode " << static_cast<int>(jump_mode));
				const ParameterMap naive{{"algorithm", "naive"}};
				const bool included{is_included(lhs, rhs, alphabet, jump_mode)};
				Run cex{};
				CHECK(is_included(lhs, rhs, alphabet, jump_mode, naive) == included);
				CHECK(is_included(lhs, rhs, &cex, alphabet, jump_mode, naive) == included);
				CHECK(
					are_equivalent(lhs, rhs, alphabet, jump_mode, naive) ==
					are_equivalent(lhs, rhs, alphabet, jump_mode)
				);
				if (included) {
					++num_of_included;
					continue;
				}
				++num_of_not_included;

				// The path has the states of the smaller transducer where a transition starts or ends.
				REQUIRE(cex.path.size() == cex.word.size() + 1);
				CHECK(lhs.initial.contains(cex.path.front()));
				CHECK(lhs.final.contains(cex.path.back()));
				for (size_t position{0}; position < cex.path.size(); ++position) {
					const State state{cex.path[position]};
					if (state != Limits::max_state) { CHECK(lhs.levels[state] == position % num_of_levels); }
				}
			}
		}
	}
	CHECK(num_of_included > 1'000);
	CHECK(num_of_not_included > 1'000);
}

TEST_CASE(
	"mata::nft differential: inclusion and equivalence explore jumps lazily as unwinding reads them", "[differential]"
) {
	LazyInclusionStats stats{};
	for (unsigned seed{0}; seed < 2'000; ++seed) { check_lazy_inclusion(seed, 5, 4, stats); }
	// The corpus has both answers and jumps, also without DONT_CARE.
	CHECK(stats.included > 1'000);
	CHECK(stats.not_included > 1'000);
	CHECK(stats.with_jumps > 1'000);
	CHECK(stats.jumps_without_dont_care > 500);
}

TEST_CASE("mata::nft differential: lazy jump exploration over long jumps", "[differential]") {
	// Up to 16 levels, so jumps of up to 16 links, of different lengths into the same target.
	LazyInclusionStats stats{};
	for (unsigned seed{0}; seed < 600; ++seed) { check_lazy_inclusion(seed, 3, 16, stats); }
	CHECK(stats.included > 1'500);
	CHECK(stats.not_included > 700);
	CHECK(stats.with_jumps > 400);
	CHECK(stats.jumps_without_dont_care > 200);
}

// Seed 3790 of the larger sweep has a state whose jumps lead to cursors numbered out of the order of their targets:
//  the moves of a state must then be sorted, which no seed of the default cases needs.
TEST_CASE("mata::nft differential: lazy jump exploration with cursors numbered out of order", "[differential]") {
	LazyInclusionStats stats{};
	check_lazy_inclusion(3'790, 8, 16, stats);
}

TEST_CASE("mata::nft differential: wind_jumps() keeps the relation and undoes unwind_jumps()", "[differential]") {
	size_t num_with_jumps{0};
	for (unsigned seed{0}; seed < 600; ++seed) {
		std::mt19937 rng{seed};
		// At least two levels, so that there are jumps to unwind and chains to collapse.
		const size_t num_of_levels{2 + seed % 7};
		const Nft nft{
			random_nft_with_jumps(rng, 1 + seed % 3, 1 + seed % 3, num_of_levels, seed % 2 == 0, seed % 3 == 0, false)
		};
		Nft trimmed{nft};
		trimmed.trim();
		if (trimmed.contains_jump_transitions()) { ++num_with_jumps; }
		// An EPSILON jump cannot stand for a following DONT_CARE either, so EPSILON can make the unwound form
		//  need more states instead of collapsing into a single jump back. Equivalence is still checked.
		const bool has_epsilon{std::ranges::any_of(trimmed.delta, [](const StatePost& state_post) {
			return state_post.find(EPSILON) != state_post.end();
		})};
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
			INFO("seed " << seed << ", jump mode " << static_cast<int>(jump_mode));
			CHECK(are_equivalent(nft.wind_jumps(jump_mode), nft, jump_mode));
			Nft rewound{nft.unwind_jumps({DONT_CARE}, jump_mode).wind_jumps(jump_mode)};
			CHECK(are_equivalent(rewound, nft, jump_mode));
			if (jump_mode == JumpMode::AppendDontCares && has_epsilon) { continue; }
			// Each chain unwinding adds is collapsed again, so no added state stays useful.
			rewound.trim();
			CHECK(rewound.num_of_states() <= trimmed.num_of_states());
		}
	}
	// The corpus has jumps to unwind and collapse again.
	CHECK(num_with_jumps > 100);
}

TEST_CASE("mata::nft differential: minimize() keeps the relation and is minimal", "[differential],[minimize]") {
	size_t num_with_jumps{0};
	size_t num_smaller{0};
	for (unsigned seed{0}; seed < 300; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + seed % 3};
		const size_t num_of_symbols{1 + seed % 2};
		const Nft nft{
			random_nft(rng, 1 + seed % 3, num_of_symbols, num_of_levels, false, seed % 2 == 0, seed % 3 != 0)
		};
		INFO(describe(seed, nft));
		if (nft.contains_jump_transitions()) { ++num_with_jumps; }
		const Nft minimized{minimize(nft)};
		CHECK(are_equivalent(minimized, nft));
		CHECK(bounded_tuples(minimized, num_of_symbols, 3) == bounded_tuples(nft, num_of_symbols, 3));
		CHECK(minimized.is_deterministic());
		CHECK_FALSE(minimized.contains_jump_transitions());
		// A minimal automaton is its own minimization.
		CHECK(minimize(minimized).num_of_states() == minimized.num_of_states());
		Nft trimmed{nft};
		if (minimized.num_of_states() < trimmed.trim().num_of_states()) { ++num_smaller; }
	}
	CHECK(num_with_jumps > 50);
	CHECK(num_smaller > 10);
}

// A hidden sweep over more seeds; the default run stays fast.
TEST_CASE("mata::nft differential: lazy jump exploration in a larger sweep", "[.differential-sweep]") {
	LazyInclusionStats stats{};
	for (unsigned seed{2'000}; seed < 30'000; ++seed) { check_lazy_inclusion(seed, 8, 16, stats); }
}

namespace {

/// The complement as complement() built it over the unwound copy before it read jumps lazily: unwind, determinize,
///  complete over @p symbols, and make exactly the level-0 states that were not final final.
Nft unwound_complement(const Nft& nft, const OrdVector<Symbol>& symbols) {
	Nft result{determinize(nft.unwind_jumps(symbols, JumpMode::RepeatSymbol))};
	result.make_complete(symbols);
	mata::utils::SparseSet<State> final_states{};
	for (State state{0}; state < result.num_of_states(); ++state) {
		if (result.levels[state] == 0 && !result.final.contains(state)) { final_states.insert(state); }
	}
	result.final = final_states;
	return result;
}

/// Whether the deterministic, jump-free @p dfa accepts @p word, each symbol, also EPSILON, read as a letter.
bool dfa_accepts(const Nft& dfa, const Word& word) {
	State state{*dfa.initial.begin()};
	for (const Symbol symbol : word) {
		const auto symbol_post{dfa.delta[state].find(symbol)};
		if (symbol_post == dfa.delta[state].end()) { return false; }
		state = *symbol_post->targets.begin();
	}
	return dfa.final.contains(state);
}

/// Words of one or two rounds of @p num_of_levels levels over {0, ..., num_of_symbols - 1}, made of runs of one symbol,
///  which follow jumps over many levels.
std::vector<Word>
	run_words(std::mt19937& rng, const size_t num_of_symbols, const size_t num_of_levels, const size_t num_of_words) {
	std::vector<Word> words{};
	for (size_t index{0}; index < num_of_words; ++index) {
		const size_t length{num_of_levels * (1 + draw(rng, 2))};
		Word word{};
		while (word.size() < length) {
			const auto symbol{static_cast<Symbol>(draw(rng, num_of_symbols))};
			word.insert(word.end(), std::min(1 + draw(rng, num_of_levels), length - word.size()), symbol);
		}
		words.push_back(std::move(word));
	}
	return words;
}

/// Statistics of the complement and universality checks, so that the corpus provably covers both answers.
struct JumpComplementStats {
	size_t universal{0};
	size_t not_universal{0};
	size_t with_jumps{0};
	/// Transducers whose complement was compared with their own membership.
	size_t membership_checked{0};
};

/// Checks the complement and the universality of the transducer of @p seed, with up to @p max_states_per_level states
///  per level and up to @p max_levels levels, against the complement built over its unwound copy, and replays each
///  counterexample of universality on that complement.
void check_jump_complement(
	const unsigned seed, const size_t max_states_per_level, const size_t max_levels, JumpComplementStats& stats
) {
	std::mt19937 rng{seed};
	const size_t num_of_symbols{1 + seed % 3};
	const size_t num_of_levels{1 + (seed / 3) % max_levels};
	const size_t num_of_states_per_level{1 + (seed / 2) % max_states_per_level};
	const bool with_dont_care{seed % 2 == 0};
	const bool with_epsilon{seed % 3 == 0};
	const Nft nft{random_nft_with_jumps(
		rng, num_of_states_per_level, num_of_symbols, num_of_levels, with_dont_care, with_epsilon, false
	)};
	if (nft.contains_jump_transitions()) { ++stats.with_jumps; }

	// The symbols to complement over: all of them, all of them and a DONT_CARE among them (no letter then), a part,
	//  with EPSILON, none, and DONT_CARE alone (a letter then).
	OrdVector<Symbol> symbols{};
	const size_t variant{seed % 6};
	for (Symbol symbol{0}; symbol < (variant == 2 ? 1 : num_of_symbols); ++symbol) { symbols.insert(symbol); }
	const OrdVector<Symbol> letters{symbols};
	if (variant == 1) { symbols.insert(DONT_CARE); }
	if (variant == 3) { symbols.insert(EPSILON); }
	if (variant == 4) { symbols.clear(); }
	if (variant == 5) { symbols = {DONT_CARE}; }
	const EnumAlphabet alphabet{symbols};
	INFO(describe(seed, nft) + "\nsymbols variant " + std::to_string(variant));

	const Nft complemented{complement(nft, symbols)};
	const Nft reference{unwound_complement(nft, variant == 1 ? letters : symbols)};
	CHECK(complemented.num_of_states() <= reference.num_of_states());
	CHECK(are_equivalent(complemented, reference, &alphabet, JumpMode::RepeatSymbol));
	// Membership reads EPSILON as no symbol, unlike the unwinding, so only the transducers without it are compared with
	//  their own membership, over the words of the symbols.
	if (!with_epsilon && variant <= 2) {
		++stats.membership_checked;
		const std::vector<Word> words{
			num_of_levels <= 3 ? all_level_words(letters.size(), 2 * num_of_levels, num_of_levels)
							   : run_words(rng, letters.size(), num_of_levels, 64)
		};
		for (const Word& word : words) { CHECK(nft.is_in_lang(word) != complemented.is_in_lang(word)); }
	}

	// Universality reads the alphabet {DONT_CARE} as any symbol, while the complement reads it as a letter.
	if (variant == 5) { return; }
	Run cex{};
	const bool universal{nft.is_universal(alphabet, &cex, {{"algorithm", "antichains"}})};
	// Universal exactly when no word of the symbols reaches a final state of the complement.
	Nft over_symbols{reference};
	over_symbols.delta.clear();
	for (const Transition& transition : reference.delta.transitions()) {
		if (symbols.contains(transition.symbol)) { over_symbols.delta.add(transition); }
	}
	CHECK(universal == over_symbols.is_lang_empty());
	if (universal) {
		++stats.universal;
	} else {
		++stats.not_universal;
		// The counterexample is a word of whole rounds over the symbols, which the complement accepts.
		CHECK(cex.word.size() % num_of_levels == 0);
		CHECK(std::ranges::all_of(cex.word, [&](const Symbol symbol) { return symbols.contains(symbol); }));
		CHECK(dfa_accepts(reference, cex.word));
	}
}

} // namespace

TEST_CASE("mata::nft differential: dense universality antichains preserve subset decisions", "[differential]") {
	for (const State shift : {State{0}, State{512}}) {
		for (const bool rejected : {false, true}) {
			constexpr Symbol choices{24};
			const State stop{shift + 257};
			const State start{stop + 1};
			Nft nft{Nft::with_levels(1, start + 1)};
			nft.initial.insert(start);
			for (State state{0}; state <= start; ++state) { nft.final.insert(state); }
			EnumAlphabet alphabet{};
			for (Symbol symbol{0}; symbol < choices + 2; ++symbol) {
				alphabet.add_new_symbol(symbol);
				nft.delta.add(stop, symbol, stop);
			}
			auto add_macrostate = [&](const Symbol symbol, const unsigned id, const unsigned extra,
									  const bool missing) {
				auto add_state = [&](const State state, const bool anchor = false) {
					nft.delta.add(start, symbol, shift + state);
					if (anchor) {
						for (Symbol letter{0}; letter < choices + 2; ++letter) {
							if (!missing || letter != 0) { nft.delta.add(shift + state, letter, stop); }
						}
					}
				};
				for (State state{0}; state < 64; ++state) { add_state(state); }
				add_state(255);
				add_state(missing ? 160 : 64 + id % 16, true);
				add_state(80 + id / 16);
				for (unsigned i{0}; i < extra; ++i) { add_state(128 + i); }
			};
			for (Symbol id{0}; id < choices; ++id) {
				add_macrostate(id, rejected && id == choices - 1 ? 95 : id, id % 3 + 1, rejected && id == choices - 1);
			}
			add_macrostate(choices, 7, 5, false); // Strict superset: exercise pruning.
			add_macrostate(choices + 1, 5, 0, false); // Strict subset: subsumes earlier macrostates.
			Run cex{};
			CHECK(nft.is_universal(alphabet, &cex, {{"algorithm", "antichains"}}) == !rejected);
			if (rejected) {
				CHECK(cex.word == Word{choices - 1, 0});
				CHECK(!nft.is_in_lang(cex.word));
			}
		}
	}
}

TEST_CASE("mata::nft differential: complement and universality read jumps as unwinding does", "[differential]") {
	JumpComplementStats stats{};
	for (unsigned seed{0}; seed < 1'500; ++seed) { check_jump_complement(seed, 4, 4, stats); }
	// The corpus has both answers and jumps.
	CHECK(stats.universal > 50);
	CHECK(stats.not_universal > 500);
	CHECK(stats.with_jumps > 500);
	CHECK(stats.membership_checked > 100);
}

TEST_CASE("mata::nft differential: complement and universality over long jumps", "[differential]") {
	// Up to 40 levels, so jumps of up to 40 levels, of different lengths into the same target.
	JumpComplementStats stats{};
	for (unsigned seed{0}; seed < 600; ++seed) { check_jump_complement(seed, 3, 40, stats); }
	CHECK(stats.not_universal > 300);
	CHECK(stats.with_jumps > 300);
	CHECK(stats.membership_checked > 50);
}

TEST_CASE("mata::nft differential: complement and universality of dense overlapping jumps", "[differential]") {
	// Many places read each label, so the successors group and deduplicate their moves by counting and bitmaps, also
	//  over wildcards, cursors numbered past the states, and states numbered far apart.
	size_t universal_count{0};
	size_t not_universal_count{0};
	for (unsigned seed{0}; seed < 16; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{2 + seed % 3};
		const size_t num_of_symbols{1 + seed % 3};
		const size_t num_of_states_per_level{40 + 8 * (seed % 4)};
		const size_t spread{seed % 4 == 1 ? 200U : 0U};
		const bool level_0_jumps_only{seed % 4 == 3};
		Nft nft{Nft::with_levels(num_of_levels)};
		for (size_t unused{0}; unused < (seed % 2 == 0 ? 0U : 300U); ++unused) { nft.add_state_with_level(0); }
		std::vector<std::vector<State>> states_by_level(num_of_levels);
		for (size_t level{0}; level < num_of_levels; ++level) {
			for (size_t index{0}; index < num_of_states_per_level; ++index) {
				states_by_level[level].push_back(nft.add_state_with_level(static_cast<Level>(level)));
				for (size_t unused{0}; unused < spread; ++unused) { nft.add_state_with_level(0); }
			}
		}
		for (size_t initial{0}; initial < 3; ++initial) {
			nft.initial.insert(states_by_level[0][draw(rng, num_of_states_per_level)]);
		}
		for (const State state : states_by_level[0]) {
			if (draw(rng, seed % 3 == 0 ? 40 : 2) == 0) { nft.final.insert(state); }
		}
		for (size_t level{0}; level < num_of_levels; ++level) {
			for (const State source : states_by_level[level]) {
				for (size_t transition{0}; transition < 24; ++transition) {
					const Symbol symbol{draw(rng, 4) == 0 ? DONT_CARE : static_cast<Symbol>(draw(rng, num_of_symbols))};
					const size_t target_level{
						level == 0 && level_0_jumps_only
							? (2 + draw(rng, num_of_levels - 1)) % num_of_levels
							: (level + 1 + draw(rng, num_of_levels - level)) % num_of_levels
					};
					nft.delta.add(source, symbol, states_by_level[target_level][draw(rng, num_of_states_per_level)]);
				}
			}
		}
		OrdVector<Symbol> symbols{};
		for (Symbol symbol{0}; symbol < num_of_symbols; ++symbol) { symbols.insert(symbol); }
		const EnumAlphabet alphabet{symbols};
		INFO("seed " << seed);

		const Nft complemented{complement(nft, symbols)};
		const Nft reference{unwound_complement(nft, symbols)};
		CHECK(complemented.num_of_states() <= reference.num_of_states());
		CHECK(are_equivalent(complemented, reference, &alphabet, JumpMode::RepeatSymbol));
		for (const Word& word : run_words(rng, num_of_symbols, num_of_levels, 64)) {
			CHECK(nft.is_in_lang(word) != complemented.is_in_lang(word));
		}

		Run cex{};
		const bool universal{nft.is_universal(alphabet, &cex, {{"algorithm", "antichains"}})};
		// The reference reads the symbols only, so it is empty exactly when the transducer is universal.
		CHECK(universal == reference.is_lang_empty());
		if (universal) {
			++universal_count;
		} else {
			++not_universal_count;
			CHECK(cex.word.size() % num_of_levels == 0);
			CHECK(dfa_accepts(reference, cex.word));
		}
	}
	CHECK(universal_count > 0);
	CHECK(not_universal_count > 0);
}

// A hidden sweep over more seeds; the default run stays fast.
TEST_CASE("mata::nft differential: complement and universality of jumps in a larger sweep", "[.differential-sweep]") {
	JumpComplementStats stats{};
	for (unsigned seed{1'500}; seed < 15'000; ++seed) { check_jump_complement(seed, 6, 24, stats); }
}

namespace {

/// Statistics of the fast compositions of operands with long jumps, so that the corpus provably covers them.
struct LongJumpCompositionStats {
	size_t nonempty{0};
	size_t nonempty_with_long_jumps{0}; ///< Nonempty compositions of an operand with a jump over four levels or more.
	size_t nonempty_with_result_jumps{0};
	size_t compared_with_reference{0};
};

/// The number of levels the longest transition of @p nft covers.
size_t longest_transition(const Nft& nft) {
	size_t longest{0};
	for (const Transition& transition : nft.delta.transitions()) {
		const size_t end{nft.levels[transition.target] == 0 ? nft.levels.num_of_levels : nft.levels[transition.target]};
		longest = std::max(longest, end - nft.levels[transition.source]);
	}
	return longest;
}

/// Composes the transducers of @p seed, of up to @p max_levels levels with transitions of every length, by
///  compose_fast() in both jump modes and every normalization. The result read in the jump mode is the composition
///  of the operands with their jumps unwound, EPSILON placement included where the normalization keeps it, and the
///  general reference composition wherever the general composition reads the operands alike.
void check_fast_composition_of_long_jumps(
	const unsigned seed, const size_t max_levels, LongJumpCompositionStats& stats
) {
	std::mt19937 rng{seed};
	const size_t num_of_symbols{1 + seed % 2};
	const size_t lhs_num_of_levels{1 + draw(rng, max_levels)};
	const size_t rhs_num_of_levels{1 + draw(rng, max_levels)};
	if (lhs_num_of_levels + rhs_num_of_levels < 3) { return; }
	const bool with_epsilon{seed % 3 == 1};
	const bool with_dont_care{seed % 4 == 2};
	const Nft lhs{random_nft_with_jumps(
		rng, 1 + draw(rng, 2), num_of_symbols, lhs_num_of_levels, with_dont_care, with_epsilon, false
	)};
	const Nft rhs{random_nft_with_jumps(
		rng, 1 + draw(rng, 2), num_of_symbols, rhs_num_of_levels, with_dont_care, with_epsilon, false
	)};
	const auto lhs_sync_level{static_cast<Level>(draw(rng, lhs_num_of_levels))};
	const auto rhs_sync_level{static_cast<Level>(draw(rng, rhs_num_of_levels))};
	const bool has_epsilon{has_epsilon_transition(lhs) || has_epsilon_transition(rhs)};
	const bool has_dont_care{has_dont_care_transition(lhs) || has_dont_care_transition(rhs)};
	const bool has_long_jumps{std::max(longest_transition(lhs), longest_transition(rhs)) >= 4};
	INFO(describe(seed, lhs) + "\n---\n" + describe(seed, rhs));
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		// As in the test case of the fast composition reading jump transitions above.
		const bool alike{
			!has_epsilon && !has_dont_care &&
			!(jump_mode == JumpMode::AppendDontCares &&
			  (jumps_over(lhs, lhs_sync_level) || jumps_over(rhs, rhs_sync_level))) &&
			!(jump_mode == JumpMode::RepeatSymbol && ((lhs_num_of_levels == 1 && rhs.contains_jump_transitions()) ||
													  (rhs_num_of_levels == 1 && lhs.contains_jump_transitions())))
		};
		for (const bool project_out : {false, true}) {
			INFO(
				"sync " << lhs_sync_level << " / " << rhs_sync_level << " project_out " << project_out << " jump mode "
						<< static_cast<int>(jump_mode)
			);
			const Nft unwound{algorithms::compose_fast_no_jump(
				unwind_jumps_but_fast_epsilon(lhs, jump_mode), unwind_jumps_but_fast_epsilon(rhs, jump_mode),
				lhs_sync_level, rhs_sync_level, project_out
			)};
			const Nft fast{algorithms::compose_fast(
				lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, jump_mode, CompositionNormalization::None
			)};
			REQUIRE(fast.levels.num_of_levels == unwound.levels.num_of_levels);
			CHECK(are_equivalent(fast, unwound, jump_mode));
			// Trim keeps the placement of EPSILON, and a result without EPSILON keeps it under every normalization.
			for (const CompositionNormalization normalization :
				 {CompositionNormalization::Trim, CompositionNormalization::GeneratedOnly,
				  CompositionNormalization::Full}) {
				if (has_epsilon && normalization != CompositionNormalization::Trim) { continue; }
				INFO("normalization " << static_cast<int>(normalization));
				CHECK(are_equivalent(
					algorithms::compose_fast(
						lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, jump_mode, normalization
					),
					unwound, jump_mode
				));
			}
			if (alike) {
				CHECK(are_equivalent(
					fast,
					algorithms::compose_general_reference(
						lhs, rhs, {lhs_sync_level}, {rhs_sync_level}, project_out, jump_mode
					),
					jump_mode
				));
				++stats.compared_with_reference;
			}
			if (fast.is_lang_empty()) { continue; }
			++stats.nonempty;
			if (has_long_jumps) { ++stats.nonempty_with_long_jumps; }
			if (fast.contains_jump_transitions()) { ++stats.nonempty_with_result_jumps; }
		}
	}
}

} // namespace

// compose_fast() reads a jump in one step wherever it does not synchronize inside it, and copies it into one jump
// of
//  the result: operands of up to 12 levels, with jumps of up to 12 levels and of different lengths into one target.
TEST_CASE("mata::nft differential: the fast composition over long jumps", "[differential]") {
	LongJumpCompositionStats stats{};
	for (unsigned seed{0}; seed < 400; ++seed) { check_fast_composition_of_long_jumps(seed, 12, stats); }
	CHECK(stats.nonempty > 200);
	CHECK(stats.nonempty_with_long_jumps > 100);
	CHECK(stats.nonempty_with_result_jumps > 100);
	CHECK(stats.compared_with_reference > 50);
}

// A hidden sweep over more seeds and levels; the default run stays fast.
TEST_CASE("mata::nft differential: the fast composition over long jumps in a larger sweep", "[.differential-sweep]") {
	LongJumpCompositionStats stats{};
	for (unsigned seed{400}; seed < 4'000; ++seed) { check_fast_composition_of_long_jumps(seed, 24, stats); }
	CHECK(stats.nonempty_with_result_jumps > 1'000);
}
