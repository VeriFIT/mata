/** @file
 * @brief BDD-style automata: automata over bit vectors whose transitions skip don't-care bits like the edges of BDDs.
 *
 * In particular, this includes:
 *   1. Structures (BDD-style automaton, transitions, Delta),
 *   2. Algorithms (product, union, complement, projection with determinization, minimization),
 *   3. Conversions from and to NFTs.
 */

/**
 * @page bdd BDD-style automata
 *
 * @warning Mata provides an experimental (unstable) support for BDD-style automata. The provided interface may change.
 *
 * @section bdd_design The design of BDD-style automata in Mata
 *
 * A BDD-style automaton (@c mata::bdd::Bdd) with @c n levels reads words over the alphabet of bit vectors {0,1}^n. A
 *  letter is read as @c n consecutive bits, the bit on level @c i being the @c i-th component of the vector. Like an
 *  NFT (@c mata::nft::Nft), it uses the transition relation of NFAs and gives each state a level: states with level 0
 *  are the states of the automaton over bit vectors, the states with the other levels are the inner nodes of the BDDs
 *  that represent its transitions.
 *
 * A transition `p -a-> q` reads the bit @c a on the level of @c p. If @c q has a level @c j greater than the level
 *  @c i of @c p plus one, the transition is a jump: it reads @c a on level @c i and any bits on the levels @c i+1, ...,
 *  @c j-1, exactly like an edge of a BDD skips the variables the function does not depend on (the jump mode
 *  @c mata::nft::JumpMode::AppendDontCares of NFTs, but with no @c DONT_CARE symbol). A transition to a state with
 *  level 0 ends the letter: it reads @c a on level @c i and any bits on the levels @c i+1, ..., @c n-1. Hence:
 *  - the only symbols are @c mata::bdd::ZERO and @c mata::bdd::ONE,
 *  - within a letter, the levels strictly increase: a transition from level @c i goes to a level greater than @c i
 *    or to level 0,
 *  - level 0 is never skipped, the initial and final states have level 0 (finality is decided between letters).
 *
 * A BDD-style automaton may be nondeterministic. Two forms are distinguished:
 *  - unpacked (@c mata::bdd::Bdd::unpack()): no jumps, every transition goes to the next level (the automaton is a
 *    level-strict NFT over {0,1}),
 *  - packed (@c mata::bdd::Bdd::pack()): no redundant state, that is, no state on a level other than 0 whose
 *    transitions over 0 and over 1 lead to the same set of states (the reduction rule of BDDs). A packed deterministic
 *    automaton is moreover minimal, and then it is canonical: equivalent packed deterministic automata are isomorphic.
 *
 * The operations work on both forms and on anything in between; their results are trimmed, but not packed. A result
 *  with the empty language keeps a single initial state (the canonical automaton for the empty language), so results
 *  of operations on deterministic automata are deterministic.
 *
 * @see `mata/nft/nft.hh` for NFTs, whose transition relation and levels the BDD-style automata share.
 */

#ifndef MATA_BDD_HH_
#define MATA_BDD_HH_

#include <ostream>
#include <string>
#include <utility>

#include "mata/bdd/delta.hh"
#include "mata/bdd/types.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::bdd {

/**
 * @brief A class representing a BDD-style automaton.
 */
class Bdd : public Automaton {
  private:
	using super = Automaton;

  public:
	// Under their own names, rather than as members of the generic automaton.
	using State = mata::State;
	using StateSet = mata::StateSet;

	/**
	 * @brief Vector of levels giving each state a level in range from 0 to @c levels.num_of_levels - 1.
	 *
	 * For state `q`, `levels[q]` gives the state `q` a level. Also holds the number of levels (the length of the bit
	 *  vectors read as letters) in @c levels.num_of_levels.
	 */
	Levels levels{};

	/**
	 * @brief Create an automaton with @p num_of_levels levels and no states.
	 */
	explicit Bdd(const size_t num_of_levels = 1) : levels(num_of_levels) {}

	/**
	 * @brief Create an automaton from its transition relation, initial and final states, and levels.
	 *
	 * @param[in] state_levels Levels of the states; @c state_levels.num_of_levels is the number of levels of the
	 *  automaton. States without a level get level 0.
	 */
	Bdd(Delta delta, utils::SparseSet<State> initial_states, utils::SparseSet<State> final_states, Levels state_levels)
		: Automaton{std::move(delta), std::move(initial_states), std::move(final_states)},
		  levels{std::move(state_levels)} {
		if (levels.size() < num_of_states()) { levels.resize(num_of_states(), Level{0}); }
	}

	/**
	 * @brief Create a BDD-style automaton from an NFT over {0,1} whose jumps are read with
	 *  @c mata::nft::JumpMode::AppendDontCares.
	 *
	 * @pre @p nft satisfies the conditions of a BDD-style automaton (@c is_valid() of the result).
	 */
	explicit Bdd(const nft::Nft& nft) : Bdd{nft.delta, nft.initial, nft.final, nft.levels} {}
	explicit Bdd(nft::Nft&& nft)
		: Bdd{std::move(nft.delta), std::move(nft.initial), std::move(nft.final), std::move(nft.levels)} {}

	Bdd(const Bdd& other) = default;
	Bdd(Bdd&& other) noexcept = default;
	Bdd& operator=(const Bdd& other) = default;
	Bdd& operator=(Bdd&& other) noexcept = default;

	/**
	 * @brief The NFT with the same transitions and levels, whose jumps are read with
	 *  @c mata::nft::JumpMode::AppendDontCares.
	 */
	nft::Nft to_nft() const&;
	nft::Nft to_nft() &&;

	/// The number of levels, that is, the length of the bit vectors read as letters.
	size_t num_of_levels() const { return levels.num_of_levels; }

	/**
	 * @brief Add a new state with level 0.
	 * @return The newly created state.
	 */
	State add_state();

	/**
	 * @brief Add a new state with level @p level.
	 * @return The newly created state.
	 */
	State add_state_with_level(Level level);

	/**
	 * @brief Add the state @p state with level @p level (and all the states before it, with level 0).
	 * @return @p state.
	 */
	State add_state_with_level(State state, Level level);

	/**
	 * @brief Check the conditions of a BDD-style automaton.
	 *
	 * The only symbols are @c ZERO and @c ONE, every level is smaller than @c num_of_levels(), every transition from
	 *  level @c i goes to a level greater than @c i or to level 0, and the initial and final states have level 0.
	 */
	bool is_valid() const;

	/**
	 * @brief Whether the automaton has a single initial state and every state has at most one transition over each
	 *  symbol.
	 */
	bool is_deterministic() const;

	/**
	 * @brief Whether some transition skips a level, that is, does not go to the next level.
	 */
	bool contains_jump_transitions() const;

	/**
	 * @brief Whether no state on a level other than 0 has transitions over 0 and over 1 to the same set of states.
	 */
	bool is_packed() const;

	/**
	 * @brief Remove states that are not reachable or from which no final state is reachable.
	 *
	 * @param[out] state_renaming Mapping of trimmed states to new states.
	 * @return @c this after trimming.
	 */
	Bdd& trim(StateRenaming* state_renaming = nullptr) &;
	Bdd trim(StateRenaming* state_renaming = nullptr) && {
		trim(state_renaming);
		return std::move(*this);
	}

	/**
	 * @brief Unwind the jumps: replace every jump by a chain of states that read any bit on each skipped level.
	 *
	 * The chains are shared, so a state gets a single chain per level from which it is reached by jumps. Keeps the
	 *  language and determinism.
	 * @return @c this, with no jumps.
	 */
	Bdd& unpack() &;
	Bdd unpack() && {
		unpack();
		return std::move(*this);
	}

	/**
	 * @brief Reduce the automaton to a packed one: minimize a deterministic automaton (@c minimize()), remove the
	 *  redundant states of a nondeterministic one (redirecting the transitions to them to their targets, which turns
	 *  them into jumps).
	 *
	 * Keeps the language and determinism. A deterministic automaton becomes canonical: equivalent deterministic
	 *  automata are packed into isomorphic ones.
	 * @return @c this, packed and trimmed.
	 */
	Bdd& pack() &;
	Bdd pack() && {
		pack();
		return std::move(*this);
	}

	/**
	 * @brief Print the automaton in DOT format.
	 */
	std::string print_to_dot() const;
	void print_to_dot(std::ostream& output) const;

	/**
	 * @brief Clear the automaton: remove all states, transitions, and levels; keep the number of levels.
	 */
	void clear();

  private:
	/**
	 * @brief Remove the redundant states.
	 * @return Whether some state was removed.
	 */
	bool remove_redundant_states_();
}; // class Bdd.

/**
 * @brief Product of two BDD-style automata with the same number of levels.
 *
 * The product states are pairs of states. On every level, the components on that level read the bit together, while
 *  a component whose state has a higher level (it is in a jump) waits.
 *  - @c ProductFinalStateCondition::And: the intersection; a pair moves when both components move.
 *  - @c ProductFinalStateCondition::Or: the union; a pair moves when one component moves, the other one is then
 *    missing (no run of it reads the word) for the rest of the word.
 *
 * Products of deterministic automata are deterministic.
 */
Bdd product(const Bdd& lhs, const Bdd& rhs, ProductFinalStateCondition final_condition);

/**
 * @brief Intersection of two BDD-style automata: @c product() with @c ProductFinalStateCondition::And.
 */
Bdd intersection(const Bdd& lhs, const Bdd& rhs);

/**
 * @brief Union of two BDD-style automata by a product, which keeps determinism: @c product() with
 *  @c ProductFinalStateCondition::Or.
 */
Bdd union_det(const Bdd& lhs, const Bdd& rhs);

/**
 * @brief Nondeterministic union of two BDD-style automata with the same number of levels: their disjoint union.
 */
Bdd union_nondet(const Bdd& lhs, const Bdd& rhs);

/**
 * @brief Complement of a BDD-style automaton with respect to all words of bit vectors (including the empty word).
 *
 * A nondeterministic automaton is determinized first. The missing transitions are directed to a new state with
 *  level 0 that reads any letter, then the finality of the states with level 0 is swapped. Complements of packed
 *  deterministic automata are packed.
 */
Bdd complement(const Bdd& aut);

/**
 * @brief Determinize a BDD-style automaton by the subset construction.
 *
 * The macrostates are sets of states on (possibly) different levels: on every level, the states on that level read
 *  the bit, the states in jumps wait.
 */
Bdd determinize(const Bdd& aut);

/**
 * @brief Project out the levels @p levels_to_project (quantify the corresponding bits existentially) and determinize
 *  the result on the fly.
 *
 * In the subset construction, every state on a projected level is replaced by its targets over both bits right away,
 *  so the result is built directly as a deterministic automaton with @c num_of_levels() minus the number of the
 *  projected levels. The remaining levels keep their order.
 * @pre At least one level is not projected out.
 */
Bdd project_out(const Bdd& aut, const utils::OrdVector<Level>& levels_to_project);

/**
 * @brief Project out the level @p level_to_project and determinize the result on the fly.
 */
Bdd project_out(const Bdd& aut, Level level_to_project);

/**
 * @brief Minimize a deterministic BDD-style automaton into the canonical packed automaton.
 *
 * Moore's refinement of the states with level 0, as in MONA: in every round, the transitions are rebuilt with the
 *  targets with level 0 replaced by their blocks, applying the reduction rule and sharing equal nodes on the way, and
 *  the states with level 0 with the same finality and rebuilt transitions stay in the same block. Applying the
 *  reduction rule modulo the partition merges also states whose equivalence depends on a state becoming redundant. The
 *  result is minimal with no redundant state, which is canonical.
 * @pre @p aut is deterministic.
 */
Bdd minimize(const Bdd& aut);

} // namespace mata::bdd.

#endif // MATA_BDD_HH_
