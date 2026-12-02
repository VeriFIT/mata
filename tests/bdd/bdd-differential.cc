/* bdd-differential.cc -- Seeded randomized differential tests of the algorithms for BDD-style automata.
 *
 * Every operation is compared with a reference built from the NFA operations on the automata read bit by bit (the
 *  unpacked automata without levels). The automata come from raw std::mt19937 output, so a seed gives the same
 *  automaton under every standard library.
 */

#include <random>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/bdd/bdd.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/ord-vector.hh"

using namespace mata::bdd;
using mata::EPSILON;
using mata::Symbol;
using mata::nfa::Nfa;
using mata::utils::OrdVector;

namespace {

constexpr unsigned NUM_OF_SEEDS{300};

const OrdVector<Symbol> BITS{ZERO, ONE};

size_t draw(std::mt19937& rng, const size_t bound) { return static_cast<size_t>(rng()) % bound; }

/// A random BDD-style automaton with @p num_of_levels levels and @p num_of_states_per_level states on each level.
///  Each (state, bit) gets no target or one target (or two, unless @p deterministic) on the next level or, with
///  @p with_jumps, on any later level or level 0.
Bdd random_bdd(
	std::mt19937& rng,
	const size_t num_of_levels,
	const size_t num_of_states_per_level,
	const bool deterministic,
	const bool with_jumps
) {
	Bdd bdd{num_of_levels};
	std::vector<std::vector<State>> states_by_level(num_of_levels);
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (size_t index{0}; index < num_of_states_per_level; ++index) {
			states_by_level[level].push_back(bdd.add_state_with_level(static_cast<Level>(level)));
		}
	}
	bdd.initial.insert(states_by_level[0][0]);
	if (!deterministic && num_of_states_per_level > 1 && draw(rng, 2) == 0) {
		bdd.initial.insert(states_by_level[0][1]);
	}
	for (const State state : states_by_level[0]) {
		if (draw(rng, 2) == 0) { bdd.final.insert(state); }
	}
	for (size_t level{0}; level < num_of_levels; ++level) {
		for (const State source : states_by_level[level]) {
			for (const Symbol symbol : BITS) {
				const size_t choice{draw(rng, 4)};
				if (choice == 0) { continue; }
				const size_t num_of_targets{!deterministic && choice == 3 ? 2U : 1U};
				for (size_t index{0}; index < num_of_targets; ++index) {
					// Positions after the level: num_of_levels is the end of the letter, that is, level 0.
					size_t position{level + 1};
					if (with_jumps) { position += draw(rng, num_of_levels - level); }
					const Level target_level{static_cast<Level>(position == num_of_levels ? 0 : position)};
					const std::vector<State>& targets{states_by_level[target_level]};
					bdd.delta.add(source, symbol, targets[draw(rng, targets.size())]);
				}
			}
		}
	}
	return bdd;
}

/// The automaton reading the bits of the letters one by one: the unpacked automaton without levels.
Nfa bits_of(const Bdd& bdd) {
	Bdd unpacked{bdd};
	unpacked.unpack();
	return Nfa{unpacked.delta, unpacked.initial, unpacked.final};
}

/// The automaton accepting all words of letters of @p num_of_levels bits, read bit by bit.
Nfa all_words(const size_t num_of_levels) {
	Nfa nfa{num_of_levels, {0}, {0}};
	for (State state{0}; state < num_of_levels; ++state) {
		const State next{static_cast<State>((state + 1) % num_of_levels)};
		nfa.delta.add(state, ZERO, next);
		nfa.delta.add(state, ONE, next);
	}
	return nfa;
}

bool same_language(const Nfa& lhs, const Nfa& rhs) {
	const mata::EnumAlphabet alphabet{BITS};
	return mata::nfa::are_equivalent(lhs, rhs, &alphabet);
}

/// A random automaton for a seed: 1 to 4 levels, 1 to 3 states per level, with jumps half of the time.
Bdd random_bdd_for(std::mt19937& rng, const size_t num_of_levels, const bool deterministic) {
	return random_bdd(rng, num_of_levels, 1 + draw(rng, 3), deterministic, draw(rng, 2) == 0);
}

} // namespace

TEST_CASE("mata::bdd differential: unpack() and pack() keep the language", "[differential]") {
	for (unsigned seed{0}; seed < NUM_OF_SEEDS; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + draw(rng, 4)};
		const bool deterministic{draw(rng, 2) == 0};
		const Bdd bdd{random_bdd_for(rng, num_of_levels, deterministic)};
		CAPTURE(seed, bdd.print_to_dot());
		REQUIRE(bdd.is_valid());

		Bdd unpacked{bdd};
		unpacked.unpack();
		CHECK(unpacked.is_valid());
		CHECK(!unpacked.contains_jump_transitions());
		CHECK(unpacked.is_deterministic() == bdd.is_deterministic());

		Bdd packed{bdd};
		packed.pack();
		CHECK(packed.is_valid());
		CHECK(packed.is_packed());
		if (bdd.is_deterministic()) { CHECK(packed.is_deterministic()); }
		CHECK(same_language(bits_of(packed), bits_of(bdd)));
	}
}

TEST_CASE("mata::bdd differential: packed deterministic automata are canonical", "[differential]") {
	// Checks the sizes of the automata packed from equivalent automata built in different ways. Larger automata than in
	//  the other tests, so that equivalences depending on cycles through redundant states occur.
	auto same_size = [](const Bdd& lhs, const Bdd& rhs) {
		return lhs.num_of_states() == rhs.num_of_states() &&
			   lhs.delta.num_of_transitions() == rhs.delta.num_of_transitions() && lhs.final.size() == rhs.final.size();
	};
	for (unsigned seed{0}; seed < NUM_OF_SEEDS; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + draw(rng, 5)};
		const Bdd bdd{random_bdd(rng, num_of_levels, 1 + draw(rng, 4), true, draw(rng, 2) == 0)};
		CAPTURE(seed, bdd.print_to_dot());

		Bdd packed{bdd};
		packed.pack();
		CHECK(packed.is_packed());

		// Unpacked, doubled by a nondeterministic union with itself, and determinized.
		Bdd unpacked{bdd};
		unpacked.unpack();
		Bdd doubled{determinize(union_nondet(unpacked, bdd))};
		doubled.pack();
		CHECK(same_size(doubled, packed));

		// The minimal DFA over bits, with the levels given by the distances from the initial state.
		const Nfa minimal_bits{mata::nfa::minimize(bits_of(bdd))};
		Bdd from_minimal_bits{num_of_levels};
		std::vector<Level> levels(minimal_bits.num_of_states(), 0);
		std::vector<State> worklist{minimal_bits.initial.begin(), minimal_bits.initial.end()};
		std::vector<bool> seen(minimal_bits.num_of_states(), false);
		for (const State state : worklist) { seen[state] = true; }
		while (!worklist.empty()) {
			const State state{worklist.back()};
			worklist.pop_back();
			for (const mata::SymbolPost& symbol_post : minimal_bits.delta[state]) {
				for (const State target : symbol_post.targets) {
					if (seen[target]) { continue; }
					seen[target] = true;
					levels[target] = static_cast<Level>((levels[state] + 1) % num_of_levels);
					worklist.push_back(target);
				}
			}
		}
		for (const Level level : levels) { from_minimal_bits.add_state_with_level(level); }
		for (const mata::Transition& transition : minimal_bits.delta.transitions()) {
			from_minimal_bits.delta.add(transition.source, transition.symbol, transition.target);
		}
		for (const State state : minimal_bits.initial) { from_minimal_bits.initial.insert(state); }
		for (const State state : minimal_bits.final) { from_minimal_bits.final.insert(state); }
		REQUIRE(from_minimal_bits.is_valid());
		from_minimal_bits.pack();
		CHECK(same_size(from_minimal_bits, packed));

		// Complements of packed automata are canonical as well.
		const Bdd complemented{complement(packed)};
		CHECK(complemented.is_packed());
		Bdd complemented_and_packed{complement(bdd)};
		complemented_and_packed.pack();
		CHECK(same_size(complemented, complemented_and_packed));
	}
}

TEST_CASE("mata::bdd differential: intersection() and union_det() are the products", "[differential]") {
	for (unsigned seed{0}; seed < NUM_OF_SEEDS; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + draw(rng, 4)};
		const bool deterministic{draw(rng, 2) == 0};
		const Bdd lhs{random_bdd_for(rng, num_of_levels, deterministic)};
		const Bdd rhs{random_bdd_for(rng, num_of_levels, deterministic)};
		CAPTURE(seed, lhs.print_to_dot(), rhs.print_to_dot());

		const Bdd conjunction{intersection(lhs, rhs)};
		CHECK(conjunction.is_valid());
		if (deterministic) { CHECK(conjunction.is_deterministic()); }
		CHECK(same_language(bits_of(conjunction), mata::nfa::intersection(bits_of(lhs), bits_of(rhs))));

		const Bdd disjunction{union_det(lhs, rhs)};
		CHECK(disjunction.is_valid());
		if (deterministic) { CHECK(disjunction.is_deterministic()); }
		CHECK(same_language(bits_of(disjunction), mata::nfa::union_nondet(bits_of(lhs), bits_of(rhs))));

		const Bdd nondeterministic_union{union_nondet(lhs, rhs)};
		CHECK(nondeterministic_union.is_valid());
		CHECK(same_language(bits_of(nondeterministic_union), bits_of(disjunction)));
	}
}

TEST_CASE("mata::bdd differential: complement() accepts exactly the rejected words", "[differential]") {
	for (unsigned seed{0}; seed < NUM_OF_SEEDS; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + draw(rng, 4)};
		const Bdd bdd{random_bdd_for(rng, num_of_levels, draw(rng, 2) == 0)};
		CAPTURE(seed, bdd.print_to_dot());

		const Bdd result{complement(bdd)};
		CHECK(result.is_valid());
		CHECK(result.is_deterministic());
		const Nfa expected{
			mata::nfa::intersection(mata::nfa::complement(bits_of(bdd), BITS), all_words(num_of_levels))
		};
		CHECK(same_language(bits_of(result), expected));

		// Complements of packed deterministic automata are packed.
		Bdd packed{determinize(bdd)};
		packed.pack();
		CHECK(complement(packed).is_packed());
	}
}

TEST_CASE("mata::bdd differential: determinize() and project_out() leave out the projected bits", "[differential]") {
	for (unsigned seed{0}; seed < NUM_OF_SEEDS; ++seed) {
		std::mt19937 rng{seed};
		const size_t num_of_levels{1 + draw(rng, 4)};
		const Bdd bdd{random_bdd_for(rng, num_of_levels, draw(rng, 2) == 0)};
		CAPTURE(seed, bdd.print_to_dot());

		const Bdd deterministic{determinize(bdd)};
		CHECK(deterministic.is_valid());
		CHECK(deterministic.is_deterministic());
		CHECK(same_language(bits_of(deterministic), bits_of(bdd)));

		if (num_of_levels == 1) { continue; }
		// A random proper subset of the levels.
		std::vector<Level> levels{};
		for (size_t level{0}; level < num_of_levels; ++level) {
			if (draw(rng, 2) == 0) { levels.push_back(static_cast<Level>(level)); }
		}
		if (levels.size() == num_of_levels) { levels.pop_back(); }
		const OrdVector<Level> levels_to_project{levels};
		CAPTURE(levels);

		const Bdd result{project_out(bdd, levels_to_project)};
		CHECK(result.is_valid());
		CHECK(result.is_deterministic());
		CHECK(result.num_of_levels() == num_of_levels - levels_to_project.size());
		// Reference: the bits on the projected levels are read as epsilons.
		Bdd unpacked{bdd};
		unpacked.unpack();
		Nfa expected{unpacked.delta, unpacked.initial, unpacked.final};
		Nfa relabelled{expected.num_of_states(), expected.initial, expected.final};
		for (const mata::Transition& transition : expected.delta.transitions()) {
			const bool on_projected_level{levels_to_project.contains(unpacked.levels[transition.source])};
			relabelled.delta.add(
				transition.source, on_projected_level ? EPSILON : transition.symbol, transition.target
			);
		}
		relabelled.remove_epsilon();
		CHECK(same_language(bits_of(result), relabelled));
	}
}
