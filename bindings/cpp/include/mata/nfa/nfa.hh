/** @file
 * @brief Nondeterministic Finite Automata including structures, transitions and algorithms.
 *
 * In particular, this includes:
 *   1. Structures (Automaton, Transitions, Results, Delta),
 *   2. Algorithms (operations, checks, tests),
 *   3. Constructions.
 *
 * Other algorithms are included in @c mata::nfa::plumbing (simplified API for, e.g., bindings) and
 *  @c mata::nfa::algorithms (concrete implementations of algorithms, such as for complement).
 */

/**
 * @page nfa Nondeterministic Finite Automata (NFAs)
 *
 * @section nfa_design The design of NFAs in Mata
 *
 * NFAs in Mata are represented using the @c mata::nfa::Nfa class. The transition relation is represented using
 *  the @c mata::nfa::Delta class, which provides an efficient way to store and manipulate transitions.
 * The states of the NFA are represented as integers, starting from 0 up to the number of states minus one.
 * The initial and final states are represented using the @c mata::utils::SparseSet class, which allows for efficient
 *  storage and manipulation of sets of states.
 *
 * @c mata::nfa::Delta is a key component of the NFA representation. It stores transitions as a
 *  *chain of posts*: a vector indexed by source state, then one ordered map per key, ending in the
 *  set of targets that key path leads to. An NFA has one key — the symbol — so its chain is
 *
 *  1. @c mata::nfa::Delta, a vector indexed by source state, each entry a @c mata::nfa::StatePost;
 *  2. @c mata::nfa::StatePost, an ordered map from a symbol to the targets under it, iterated as
 *     @c mata::nfa::SymbolPost entries;
 *  3. @c mata::nfa::StateSet, the ordered set of target states reachable over that symbol.
 *
 *  The number of *keys* between a source state and a target is @c mata::nfa::Delta::key_arity, and
 *  it is one for every NFA and NFT in the library. It is not fixed at one by the data structure:
 *  the relation is templated on its post chain, so one may key transitions by more than one thing (a
 *  two-tape relation, say) and the chain simply has one more post in it. Counting *posts* instead
 *  makes the depth depend on where you start counting and collides with an NFT's tape
 *  @c mata::Level, which is unrelated. Count keys.
 *  @see @ref arity in @c mata/core/delta.hh.
 *
 *  The symbol *type* is fixed: @c mata::Alphabet's virtual interface is stated in @c mata::Symbol,
 *  so a relation keyed by anything else needs its own alphabet class, declaring its own @c Symbol,
 *  and cannot use the operations here that take an @c Alphabet.
 *
 *  The main idea behind @c mata::nfa::Nfa is that the members (@c mata::nfa::Nfa::delta, @c mata::nfa::Nfa::initial,
 *   @c mata::nfa::Nfa::alphabet, ...) do not depend on each other.
 *  This allows for some well-optimized implementations as well as easy replacement of individual members, or extensions
 *   to the NFA structure (e.g., adding levels for NFT), if needed.
 *  However, this also poses a risk of inconsistency between the members (e.g., having initial states that do not exist
 *   in the delta).
 *  The high-level functions in @c mata::nfa namespace and @c mata::nfa::Nfa class are designed to maintain the
 *   consistency of the NFA structure, but the individual members can be modified directly by the user, which may lead
 * to inconsistencies, yet there are often useful when implementing highly-optimized algorithms.
 *
 *  The main operation on NFAs is BFS/DFS through @c mata::nfa::Delta structure, which is used in most algorithms.
 *  The data structure is designed such that direct access to a specific transition is less efficient, but iterating
 *   through all transitions from a given source state, for all source states is efficient (e.g.,
 *   @c mata::utils::SynchronizedIterator).
 *  When designing algorithms for Mata, be sure utilize iteration through @c mata::nfa::Delta structure as much as
 *   possible.
 *
 *  @section nfa_usage Working with NFAs
 *
 *  The library provides various functions to create, manipulate, and analyze NFAs.
 *  The core operations on NFAs, such as union, intersection, complement, determinization, and minimization, are
 *   implemented in @c mata::nfa namespace and as methods of the @c mata::nfa::Nfa class.
 *  More advanced algorithms and utilities are available in the @c mata::nfa::algorithms and @c mata::nfa::plumbing
 *   namespaces.
 *  Users can create NFAs manually by adding states and transitions using the methods provided in the @c mata::nfa::Nfa
 *   and @c mata::nfa::Delta classes, or they can use higher-level functions to construct NFAs from regular expressions,
 *   words, or other NFAs using the functions in the @c mata::nfa::builder and @c mata::parser namespaces.
 *
 *  @note The algorithms provided in Mata for NFAs are designed to perform only the core operations on NFAs, such as
 *   union, intersection, complement, determinization, minimization, etc., but do not by default optimize the NFAs
 *   during these operations. Users can apply optimization algorithms separately after performing the core operations,
 *   such as using the @c mata::nfa::reduce() function to reduce the resulting NFA, @c mata::nfa::minimize() to minimize
 *   the resulting NFA, or @c mata::nfa::trim() to remove unreachable and non-terminating states.
 */

#ifndef MATA_NFA_HH_
#define MATA_NFA_HH_

// Static data structures, such as search stack, in algorithms. Might have some effect on some algorithms (like trim).
// #define _STATIC_STRUCTURES_

#include <cassert>
#include <functional>
#include <initializer_list>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <unordered_map>
#include <utility>
#include <vector>

#include "delta.hh"
#include "mata/alphabet.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/subset-map.hh"
#include "mata/utils/generator-support.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/sparse-set.hh"
#include "mata/utils/utils.hh"
#include "types.hh"

#if MATA_HAS_GENERATOR_SUPPORT
	#include <generator>
	#include <limits>
#endif

namespace mata::nfa {

/**
 * A class representing an NFA.
 */
class Nfa : public Automaton {
  public:
	using Run = nfa::Run; ///< Through the module seam, like every shared type.
	// Under their own names, rather than as members of the generic automaton.
	using State = mata::State;
	using StateSet = mata::StateSet;

	std::shared_ptr<Alphabet> alphabet = nullptr; ///< The alphabet which can be shared between multiple automata.
	/// Key value store for additional attributes for the NFA. Keys are attribute names as strings and the value types
	///  are up to the user.
	/// For example, we can set up attributes such as "state_dict" for state dictionary attribute mapping states to
	/// their
	///  respective names, or "transition_dict" for transition dictionary adding a human-readable meaning to each
	///  transition.
	// TODO: When there is a need for state dictionary, consider creating default library implementation of state
	//  dictionary in the attributes.
	// TODO: Deletion candidate. This is a @c void* map with no in-tree use.
	// Removing it needs a downstream check (Z3-Noodler) first.
	std::unordered_map<std::string, void*> attributes{};

  public:
	explicit Nfa(
		Delta delta = {},
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {},
		std::shared_ptr<Alphabet> alphabet = nullptr
	)
		: Automaton(std::move(delta), std::move(initial_states), std::move(final_states)),
		  alphabet(std::move(alphabet)) {}

	/**
	 * @brief Construct a new explicit NFA with num_of_states states and optionally set initial and final states.
	 *
	 * @param[in] num_of_states Number of states for which to preallocate Delta.
	 * @param[in] initial_states Initial states of the NFA.
	 * @param[in] final_states Final states of the NFA.
	 * @param[in] alphabet Pointer to the alphabet used by the NFA.
	 */
	explicit Nfa(
		const size_t num_of_states,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {},
		std::shared_ptr<Alphabet> alphabet = nullptr
	)
		: Automaton(num_of_states, std::move(initial_states), std::move(final_states)),
		  alphabet(std::move(alphabet)) {}

	/**
	 * @brief Construct a new explicit NFA from other NFA.
	 */
	Nfa(const Nfa& other) = default;

	// Only the 'Automaton' base of 'other' is moved from before its own members are.
	// NOLINTBEGIN(bugprone-use-after-move)
	Nfa(Nfa&& other) noexcept
		: Automaton{std::move(other)},
		  alphabet{std::move(other.alphabet)},
		  attributes{std::move(other.attributes)} {}
	// NOLINTEND(bugprone-use-after-move)

	Nfa& operator=(const Nfa& other) = default;
	Nfa& operator=(Nfa&& other) noexcept;

	~Nfa() = default;

	/**
	 * Add a new (fresh) state to the automaton.
	 * @return The newly created state.
	 */
	State add_state() { return Automaton::add_state(); }

	/**
	 * Add state @p state to @c delta if @p state is not in @c delta yet.
	 * @return The requested @p state.
	 */
	State add_state(const State state) { return Automaton::add_state(state); }

	/**
	 * @brief Clear the underlying NFA to a blank NFA.
	 *
	 * The whole NFA is cleared, each member is set to its zero value.
	 */
	void clear() { Automaton::clear(); }

	/**
	 * @brief Add a new transition from @p source to @p target labeled by the symbol named @p symbol_name.
	 *
	 * Convenience wrapper around @c delta.add(), translating @p symbol_name to a @c Symbol via the resolved
	 *  alphabet instead of requiring the caller to call @c alphabet->translate_symb() themselves, i.e.,
	 *  @c aut.add_transition(source, "my_symbol", target) instead of
	 *  @c aut.delta.add(source, aut.alphabet->translate_symb("my_symbol"), target).
	 *
	 * @param[in] source Source state of the new transition.
	 * @param[in] symbol_name Name of the symbol labeling the new transition, translated via the resolved alphabet.
	 * @param[in] target Target state of the new transition.
	 * @param[in] alphabet Alphabet to translate @p symbol_name with, taking precedence over @c this->alphabet when
	 *  non-null.
	 * @throws std::runtime_error If neither @p alphabet nor @c this->alphabet is set.
	 */
	void add_transition(State source, const std::string& symbol_name, State target, Alphabet* alphabet = nullptr);

	/**
	 * Inserts a @p word into the NFA from a source state @p source to a target state @p target.
	 * Creates new states along the path of the @p word.
	 *
	 * @param source The source state where the word begins. It must already be a part of the automaton.
	 * @param word The nonempty word to be inserted into the NFA.
	 * @param target The target state where the word ends.
	 * @return The state @p target where the inserted @p word ends.
	 * @throws std::invalid_argument If @p word is empty, in release builds.
	 */
	State insert_word(State source, const Word& word, State target);

	/**
	 * Inserts a @p word into the NFA from a source state @p source to a new target state.
	 * Creates new states along the path of the @p word.
	 *
	 * @param source The source state where the word begins. It must already be a part of the automaton.
	 * @param word The nonempty word to be inserted into the NFA.
	 * @return The newly created target state where the inserted @p word ends.
	 * @throws std::invalid_argument If @p word is empty, in release builds.
	 */
	State insert_word(State source, const Word& word);

	/**
	 * @brief Unify initial states into a single new initial state.
	 *
	 * @param[in] force_new_state Whether to force creating a new state even when initial states are already unified.
	 * @return @c this after unification.
	 */
	Nfa& unify_initial(bool force_new_state = false) &;
	/**
	 * @brief Unify initial states in place on an rvalue and return the unified automaton by value.
	 *
	 * Unlike the lvalue overload, the result is moved out of @c this, so initializing or returning it does not
	 *  copy the automaton.
	 * @param[in] force_new_state Whether to force creating a new state even when initial states are already unified.
	 * @return @c this after unification, as a value.
	 */
	Nfa unify_initial(bool force_new_state = false) && {
		unify_initial(force_new_state);
		return std::move(*this);
	}

	/**
	 * @brief Unify final states into a single new final state.
	 *
	 * @param[in] force_new_state Whether to force creating a new state even when final states are already unified.
	 * @return @c this after unification.
	 */
	Nfa& unify_final(bool force_new_state = false) &;
	/**
	 * @brief Unify final states in place on an rvalue and return the unified automaton by value.
	 *
	 * Unlike the lvalue overload, the result is moved out of @c this, so initializing or returning it does not
	 *  copy the automaton.
	 * @param[in] force_new_state Whether to force creating a new state even when final states are already unified.
	 * @return @c this after unification, as a value.
	 */
	Nfa unify_final(bool force_new_state = false) && {
		unify_final(force_new_state);
		return std::move(*this);
	}

	/**
	 * Swap final and non-final states in-place.
	 * @return @c this with swapped final states.
	 */
	Nfa& swap_final_nonfinal() & {
		final.complement(num_of_states());
		return *this;
	}
	/**
	 * Swap final and non-final states in place on an rvalue and return the automaton by value.
	 * @return @c this with swapped final states, as a value.
	 */
	Nfa swap_final_nonfinal() && {
		swap_final_nonfinal();
		return std::move(*this);
	}

	/**
	 * @brief Check if @c this is exactly identical to @p aut.
	 *
	 * This is exact equality of automata, including state numbering (so even stronger than isomorphism),
	 *  essentially only useful for testing purposes.
	 * @return True if automata are exactly identical, false otherwise.
	 */
	bool is_identical(const Nfa& aut) const { return Automaton::is_identical(aut); }

	/**
	 * @brief Remove inaccessible (unreachable) and not co-accessible (non-terminating) states in-place.
	 *
	 * Remove states which are not accessible (unreachable; state is accessible when the state is the endpoint of a path
	 * starting from an initial state) or not co-accessible (non-terminating; state is co-accessible when the state is
	 * the starting point of a path ending in a final state).
	 *
	 * @note The states are renumbered after trimming.
	 *
	 * @param[out] state_renaming Mapping of trimmed states to new states.
	 * @return @c this after trimming.
	 */
	Nfa& trim(StateRenaming* state_renaming = nullptr) & { return Automaton::trim(state_renaming); }
	/**
	 * @brief Trim an rvalue automaton in place and return the trimmed automaton by value.
	 *
	 * Unlike the lvalue overload, the result is moved out of @c this, so `Nfa t{f().trim()}` or `return f().trim()`
	 *  does not copy the automaton.
	 * @param[out] state_renaming Mapping of trimmed states to new states.
	 * @return @c this after trimming, as a value.
	 */
	Nfa trim(StateRenaming* state_renaming = nullptr) && {
		trim(state_renaming);
		return std::move(*this);
	}

	/**
	 * @brief Decodes automaton from UTF-8 encoding. Method removes unreachable states from delta.
	 *
	 * Transitions over @c EPSILON stay. Sequences that are longer than their code point needs, and those of numbers
	 *  above 0x10FFFF, are left out.
	 *
	 * @return Decoded automaton.
	 * @throws std::invalid_argument If a reachable symbol cannot be at its place in a UTF-8 sequence.
	 */

	Nfa decode_utf8() const;

	/**
	 * @brief Get the epsilon closure of the given set of states.
	 *
	 * @param source_states Set of source states.
	 * @param epsilons Set of symbols to consider as epsilons when computing the closure.
	 * @return Epsilon closure of the given set of states.
	 */
	StateSet mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons = {EPSILON}) const;
	/// The same as the overload without a workspace, which keeps its buffers for the next call too. @p workspace is
	///  not used.
	StateSet mk_epsilon_closure(
		const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
	) const;

	/**
	 * @brief Get some shortest accepting run from state @p state.
	 *
	 * @param state State from which the accepting run starts.
	 * @param distances_to_final Vector of the lengths of the shortest runs from states (can be computed using
	 * distances_to_final())
	 * @throws std::invalid_argument If no final state can be reached from @p state.
	 */
	Run get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const;

	/**
	 * @brief Remove epsilon transitions from the automaton, in place.
	 * @return @c this without the epsilon transitions.
	 */
	Nfa& remove_epsilon(Symbol epsilon = EPSILON) &;
	/**
	 * @brief Remove epsilon transitions from an rvalue automaton in place and return it by value.
	 *
	 * Unlike the lvalue overload, the result is moved out of @c this, so `Nfa t{f().remove_epsilon()}` or
	 *  `return f().remove_epsilon()` does not copy the automaton.
	 * @return @c this without the epsilon transitions, as a value.
	 */
	Nfa remove_epsilon(Symbol epsilon = EPSILON) && {
		remove_epsilon(epsilon);
		return std::move(*this);
	}

	/**
	 * @brief In-place concatenation.
	 * @return @c this after concatenation.
	 */
	Nfa& concatenate(const Nfa& aut) &;
	/**
	 * @brief In-place concatenation on an rvalue, returning the concatenated automaton by value.
	 * @return @c this after concatenation, as a value.
	 */
	Nfa concatenate(const Nfa& aut) && {
		concatenate(aut);
		return std::move(*this);
	}
	/**
	 * @brief In-place concatenation, consuming @p aut.
	 *
	 * The state posts of @p aut are moved into @c this. If @c this and @p aut are aliased,
	 * a controlled snapshot is taken and the operation falls back to the lvalue path.
	 * @p aut is left valid but empty after the operation.
	 * @return @c this after concatenation.
	 */
	Nfa& concatenate(Nfa&& aut) &;
	/**
	 * @brief In-place concatenation on an rvalue, consuming @p aut and returning the result by value.
	 * @return @c this after concatenation, as a value.
	 */
	Nfa concatenate(Nfa&& aut) && {
		concatenate(std::move(aut));
		return std::move(*this);
	}

	/**
	 * @brief In-place nondeterministic union of @c this with @p nfa.
	 *
	 * Does not add epsilon transitions, just unites initial and final states.
	 * @return @c this after uniting with @p nfa.
	 */
	Nfa& unite_nondet_with(const Nfa& nfa) &;
	/**
	 * @brief In-place nondeterministic union on an rvalue, returning the result by value.
	 * @return @c this after uniting with @p nfa, as a value.
	 */
	Nfa unite_nondet_with(const Nfa& nfa) && {
		unite_nondet_with(nfa);
		return std::move(*this);
	}
	/**
	 * @brief In-place nondeterministic union of @c this with @p nfa, consuming @p nfa.
	 *
	 * Does not add epsilon transitions, just unites initial and final states.
	 * The state posts of @p nfa are moved into @c this, so no deep copy of the operand occurs.
	 * If @c this and @p nfa are aliased (which should not normally happen with rvalues),
	 * a controlled snapshot is taken and the operation falls back to the lvalue path.
	 * @p nfa is left valid but empty after the operation.
	 * @return @c this after uniting with @p nfa.
	 */
	Nfa& unite_nondet_with(Nfa&& nfa) &;
	/**
	 * @brief In-place nondeterministic union on an rvalue, consuming @p nfa and returning the result by value.
	 * @return @c this after uniting with @p nfa, as a value.
	 */
	Nfa unite_nondet_with(Nfa&& nfa) && {
		unite_nondet_with(std::move(nfa));
		return std::move(*this);
	}

	/**
	 * Unify transitions to create a directed graph with at most a single transition between two states.
	 * @param[in] abstract_symbol Abstract symbol to use for transitions in digraph.
	 * @return An automaton representing a directed graph.
	 */
	Nfa get_one_letter_aut(Symbol abstract_symbol = 'x') const;

	/**
	 * Check whether @p symbol is epsilon symbol or not.
	 * @param symbol Symbol to check.
	 * @return True if the passed @p symbol is epsilon, false otherwise.
	 */
	static bool is_epsilon(const Symbol symbol) {
		// TODO: When multiple epsilon symbols specification inside the alphabets is implemented, update this check to
		//  reflect the new changes:
		//  Check for alphabet in the NFA, check for specified epsilon symbol and compare. Otherwise, compare with the
		//  default epsilon symbol EPSILON.
		return symbol == EPSILON;
	}

	/**
	 * Unify transitions to create a directed graph with at most a single transition between two states.
	 *
	 * @param[out] result An automaton representing a directed graph.
	 */
	void get_one_letter_aut(Nfa& result) const;

	/**
	 * @brief Prints the automaton in DOT format
	 *
	 * @param[in] decode_ascii_chars Whether to use ASCII characters for the output.
	 * @param[in] use_intervals Whether to use intervals (e.g. [1-3] instead of 1,2,3) for labels.
	 * @param[in] max_label_length Maximum label length for the output (-1 means no limit, 0 means no labels).
	 * If the label is longer than @p max_label_length, it will be truncated, with full label displayed on hover.
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet.
	 * @return automaton in DOT format
	 * @throws std::runtime_error If the alphabet has no name for a symbol.
	 */
	std::string print_to_dot(
		bool decode_ascii_chars = false,
		bool use_intervals = false,
		int max_label_length = -1,
		const Alphabet* alphabet = nullptr
	) const;
	/**
	 * @brief Prints the automaton to the output stream in DOT format
	 *
	 * @param[out] output Output stream to print the automaton to.
	 * @param[in] decode_ascii_chars Whether to use ASCII characters for the output.
	 * @param[in] use_intervals Whether to use intervals (e.g. [1-3] instead of 1,2,3) for labels.
	 * @param[in] max_label_length Maximum label length for the output (-1 means no limit, 0 means no labels).
	 * If the label is longer than @p max_label_length, it will be truncated, with full label displayed on hover.
	 * @param alphabet[in] If specified, translates the symbols to their symbol names in the @p alphabet.
	 * @throws std::runtime_error If the alphabet has no name for a symbol.
	 */
	void print_to_dot(
		std::ostream& output,
		bool decode_ascii_chars = false,
		bool use_intervals = false,
		int max_label_length = -1,
		const Alphabet* alphabet = nullptr
	) const;
	/**
	 * @brief Prints the automaton to the file in DOT format
	 * @param filename Name of the file to print the automaton to
	 * @param[in] decode_ascii_chars Whether to use ASCII characters for the output.
	 * @param[in] use_intervals Whether to use intervals (e.g. [1-3] instead of 1,2,3) for labels.
	 * @param[in] max_label_length Maximum label length for the output (-1 means no limit, 0 means no labels).
	 * If the label is longer than @p max_label_length, it will be truncated, with full label displayed on hover.
	 * @param alphabet[in] If specified, translates the symbols to their symbol names in the @p alphabet.
	 */
	void print_to_dot(
		const std::string& filename,
		bool decode_ascii_chars = false,
		bool use_intervals = false,
		int max_label_length = -1,
		const Alphabet* alphabet = nullptr
	) const;

	/**
	 * @brief Prints the automaton in mata format
	 *
	 * If you need to parse the automaton again, use IntAlphabet in construct()
	 *
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet.
	 * @return automaton in mata format
	 * @throws std::runtime_error If the alphabet has no name for a symbol.
	 */
	std::string print_to_mata(const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Prints the automaton to the output stream in mata format
	 *
	 * If you need to parse the automaton again, use IntAlphabet in construct()
	 *
	 * The whole automaton is written with '\n' line endings and @p output is flushed once before returning, so the
	 *  automaton is on the stream when this returns. The numbers are plain decimals whatever the format flags of
	 *  @p output.
	 *
	 * @param[out] output Output stream to print the automaton to.
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet.
	 * @throws std::runtime_error If the alphabet has no name for a symbol.
	 */
	void print_to_mata(std::ostream& output, const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Prints the automaton to the file in mata format
	 *
	 * If you need to parse the automaton again, use IntAlphabet in construct()
	 *
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet.
	 * @param filename Name of the file to print the automaton to
	 */
	void print_to_mata(const std::string& filename, const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Prints the language of the automaton as a regular expression
	 *
	 * The automaton is converted by state elimination, see src/nfa/regex-writer.cc. @p mode chooses what the
	 *  conversion optimizes for:
	 *  - @c RegexPrintMode::Fast converts as fast as possible, for a regex read by a program.
	 *  - @c RegexPrintMode::Readable looks for a short, legible regex, for a regex read by a human: it converts
	 *    several automata of the same language (the reduced one, the minimal deterministic one, and the minimal one
	 *    deterministic backwards) in several elimination orders, simplifies the regexes algebraically, and prints
	 *    the shortest one, which is never longer than the regex of @c RegexPrintMode::Fast. Running these additional
	 *    conversions takes considerably longer than @c RegexPrintMode::Fast.
	 *
	 * The length of the regex is exponential in the number of states in the worst case, in both modes.
	 * Construction limits edge pairs and regex construction requests to two million combined per phase.
	 * If readable search exhausts its budget, the fast candidate is used. Neither budget bounds wall-clock
	 * time or process memory.
	 *
	 * The regex is written in the syntax mata::nfa::builder::create_from_regex() reads (RE2), restricted to
	 *  characters, escapes ('\\n', '\\x41', '\\x{17F}'), character classes ('[a-c]'), groups, '|', '*', '+', '?',
	 *  and counted repetitions ('{2}', '{2,}', '{2,5}'). The empty word alone is '()', and the empty language is the
	 *  empty character class '[^\\s\\S]'.
	 *
	 * A symbol is the Unicode scalar value of its value, so it has to be at most 0x10FFFF and must not be in the
	 *  surrogate range 0xD800 to 0xDFFF. With symbols up to 0xFF, reading the regex back gives the same language; with
	 *  larger ones, reading it back with @c Encoding::Utf8 gives the language encoded in UTF-8. With an alphabet,
	 *  a symbol is the character its name consists of instead. @c EPSILON is the empty word.
	 *
	 * @param[in] mode What to optimize the conversion for.
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet. Otherwise,
	 *  the alphabet of the automaton is used, if it has one.
	 * @return The regular expression.
	 * @throws std::invalid_argument If a symbol is larger than 0x10FFFF or a surrogate, or its name in the alphabet is
	 *  not a single character encoded in UTF-8.
	 * @throws std::length_error If fast construction exhausts its budget or the output exceeds 64 MiB.
	 */
	std::string print_to_regex(RegexPrintMode mode = RegexPrintMode::Fast, const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Prints the language as an SMT-LIB 2.7 UnicodeStrings regular expression term.
	 *
	 * Symbol and alphabet interpretation is the same as for print_to_regex(), except that characters above
	 *  U+2FFFF cannot be represented by SMT-LIB 2.7 and are rejected. Surrogates are also rejected.
	 *  Readable selects using RE2 length estimates, not the length of the resulting SMT-LIB term.
	 * @throws std::invalid_argument If a used symbol or name cannot be represented.
	 * @throws std::length_error If fast construction exhausts its budget or the output exceeds 64 MiB.
	 * @see print_to_regex(RegexPrintMode, const Alphabet*) const
	 */
	std::string
		print_to_smtlib_regex(RegexPrintMode mode = RegexPrintMode::Fast, const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Prints the language of the automaton to the output stream as a regular expression
	 *
	 * The regex is written in blocks as it is printed, without a line ending, and @p output is flushed before
	 *  returning.
	 *
	 * @see print_to_regex(RegexPrintMode, const Alphabet*) const for the conversion, the syntax and the symbols.
	 *
	 * @param[out] output Output stream to print the regular expression to.
	 * @param[in] mode What to optimize the conversion for.
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet.
	 */
	void print_to_regex(
		std::ostream& output, RegexPrintMode mode = RegexPrintMode::Fast, const Alphabet* alphabet = nullptr
	) const;

	/**
	 * @brief Prints the language of the automaton to the file as a regular expression
	 *
	 * @see print_to_regex(RegexPrintMode, const Alphabet*) const for the conversion, the syntax and the symbols.
	 * @throws std::ios_base::failure If the file cannot be opened or output to it fails.
	 *
	 * @param filename Name of the file to print the regular expression to
	 * @param[in] mode What to optimize the conversion for.
	 * @param[in] alphabet If specified, translates the symbols to their symbol names in the @p alphabet.
	 */
	void print_to_regex(
		const std::string& filename, RegexPrintMode mode = RegexPrintMode::Fast, const Alphabet* alphabet = nullptr
	) const;

	/**
	 * @brief Get the set of states reachable from the given set of states over the given symbol.
	 * TODO: Relict from VATA. What to do with inclusion/ universality/ this post function? Revise all of them.
	 *
	 * @param states Set of states to compute the post set from.
	 * @param symbol Symbol to compute the post set for.
	 * @param epsilon_closure_opt Epsilon closure option. Perform epsilon closure before and/or after the post
	 * operation.
	 * @return Set of states reachable from the given set of states over the given symbol.
	 */
	StateSet post(
		const StateSet& states, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt = EpsilonClosureOpt::None
	) const;

	/// The same as the overload without a workspace, which keeps its buffers for the next call too. @p workspace is
	///  not used.
	StateSet post(
		const StateSet& states, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
	) const;

	/**
	 * @brief Get the set of states reachable from the given state over the given symbol.
	 *
	 * @param state A state to compute the post set from.
	 * @param symbol Symbol to compute the post set for.
	 * @param epsilon_closure_opt Epsilon closure option. Perform epsilon closure before and/or after the post
	 * operation.
	 * @return Set of states reachable from the given state over the given symbol.
	 */
	StateSet post(const State state, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
		return post(StateSet{state}, symbol, epsilon_closure_opt);
	}

	/**
	 * @brief Returns a reference to targets (states) reachable from the given state over the given symbol.
	 *
	 * This is an optimized shortcut for post(state, symbol, EpsilonClosureOpt::NONE).
	 *
	 * @param state A state to compute the post set from.
	 * @param symbol Symbol to compute the post set for.
	 * @return Set of states reachable from the given state over the given symbol.
	 */
	const SmallStateSet& post(const State state, const Symbol symbol) const {
		return delta.get_successors(state, symbol);
	}

	/**
	 * Check whether the language of NFA is empty.
	 *
	 * Without @p cex this is a reachability search that stops at the first reachable final state; with @p cex it is
	 *  a BFS, so the witness is shortest in the number of transitions.
	 *
	 * @param[out] cex Counter-example path for a case the language is not empty.
	 * @return True if the language is empty, false otherwise.
	 */
	bool is_lang_empty(Run* cex = nullptr) const { return Automaton::is_lang_empty(cex); }

	/**
	 * @brief Check if the language is empty.
	 *
	 * @deprecated Kept for source compatibility; the emptiness check no longer uses Tarjan's SCC discovery. Call
	 *  @c is_lang_empty() instead.
	 * @return Language empty <-> True
	 */
	bool is_lang_empty_scc() const { return has_no_accepting_path(); }

	/**
	 * @brief Test whether an automaton is deterministic.
	 *
	 * I.e., whether it has exactly one initial state and every state has at most one outgoing transition over every
	 *  symbol.
	 * Checks the whole automaton, not only the reachable part
	 */
	bool is_deterministic() const;

	/**
	 * @brief Test whether the automaton is a minimal deterministic automaton of its language.
	 *
	 * Minimal in the sense of the result of 'minimize()': deterministic, trimmed (every state reachable and
	 *  co-reachable, so the transition function may be partial and a sink state counts as redundant), and with no
	 *  two equivalent states. The empty language is minimal only as a single non-final initial state without
	 *  transitions. Runs in O(a*n*log(n)) by Hopcroft partition refinement.
	 */
	bool is_minimal() const;

	/**
	 * @brief Test for automaton completeness with regard to an alphabet.
	 *
	 * An automaton is complete if every reachable state has at least one outgoing transition over every symbol.
	 * @throws std::runtime_error If a reachable transition reads a symbol outside of the alphabet.
	 */
	bool is_complete(const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Test for automaton completeness with regard to an alphabet.
	 *
	 * An automaton is complete if every reachable state has at least one outgoing transition over every symbol.
	 * @throws std::runtime_error If a reachable transition reads a symbol outside of @p symbols.
	 */
	bool is_complete(const utils::OrdVector<Symbol>& symbols) const;

	/**
	 * @brief Is the automaton flat?
	 *
	 * Flat automaton is an NFA whose every SCC is a simple loop. Basically each state in an
	 * SCC has at most one successor within this SCC.
	 *
	 * @return true <-> Automaton graph is flat.
	 */
	bool is_flat() const;

	/**
	 * Fill @p alphabet_to_fill with symbols from @p nfa; @c EPSILON is skipped.
	 * @param[out] alphabet_to_fill Alphabet to be filled with symbols from @p nfa.
	 */
	void fill_alphabet(mata::OnTheFlyAlphabet& alphabet_to_fill) const;

	/**
	 * @brief Resolve which alphabet to use for the current operation.
	 *
	 * Priority order:
	 *  -# @p alphabet, when non-null;
	 *  -# @c this->alphabet, when non-null;
	 *  -# an alphabet built on the fly from the symbols used on the NFA's transitions (see @c Delta::get_used_symbols).
	 *
	 * @param[in] alphabet Explicit alphabet to use, taking precedence over @c this->alphabet when non-null.
	 * @return The resolved alphabet.
	 */
	std::shared_ptr<const Alphabet> resolve_alphabet(const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Get the set of symbols to work with for the current operation.
	 *
	 * @param[in] alphabet Explicit alphabet to use, taking precedence over @c this->alphabet when non-null.
	 * @return Symbols of the alphabet resolved via @c resolve_alphabet(alphabet).
	 */
	utils::OrdVector<Symbol> get_symbols_to_work_with(const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Check whether the language of the automaton is universal.
	 *
	 * @param alphabet Alphabet to use for checking the universality.
	 * @param cex Counterexample word rejected by the automaton when the language is not universal. Its path is left
	 *  empty.
	 * @param params Optional parameters to control the universality check algorithm:
	 * - "algorithm":
	 *      - "antichains": The algorithm uses antichains to check the universality.
	 *      - "naive": The algorithm uses the naive approach to check the universality.
	 *
	 * Epsilon transitions are removed from a copy of the automaton first. @c EPSILON is not a letter here: it is
	 *  ignored if @p alphabet contains it. A non-null @p cex has its word and path cleared before the check.
	 *
	 * @return True if the language of the automaton is universal, false otherwise.
	 */
	bool is_universal(
		const Alphabet& alphabet, Run* cex = nullptr, const ParameterMap& params = {{"algorithm", "antichains"}}
	) const;

	/**
	 * @brief Check whether the language of the automaton is universal.
	 *
	 * @param alphabet Alphabet to use for checking the universality.
	 * @param params Optional parameters to control the universality check algorithm:
	 * - "algorithm":
	 *     - "antichains": The algorithm uses antichains to check the universality.
	 *     - "naive": The algorithm uses the naive approach to check the universality.
	 *
	 * Epsilon transitions are removed from a copy of the automaton before the check, and @c EPSILON in @p alphabet is
	 *  ignored.
	 *
	 * @return True if the language of the automaton is universal, false otherwise.
	 */
	bool is_universal(const Alphabet& alphabet, const ParameterMap& params) const;

	/**
	 * @brief Check whether a run over the word (or its prefix) is in the language of an automaton.
	 *
	 * @param run The run to check.
	 * @param use_epsilon Whether the automaton uses epsilon transitions.
	 * @param match_prefix Whether to also match the prefix of the word.
	 *
	 * @return True if the run (or its prefix) is in the language of the automaton, false otherwise.
	 */
	bool is_in_lang(const Run& run, bool use_epsilon = false, bool match_prefix = false) const;

	/**
	 * @brief Check whether a word (or its prefix) is in the language of an automaton.
	 *
	 * @param word The word to check.
	 * @param use_epsilon Whether the automaton uses epsilon transitions.
	 * @param match_prefix Whether to also match the prefix of the word.
	 *
	 * @return True if the word (or its prefix) is in the language of the automaton, false otherwise.
	 */
	bool is_in_lang(const Word& word, bool use_epsilon = false, bool match_prefix = false) const;

	/**
	 * @brief Read a word and return the set of states the automaton ends up in.
	 *
	 * @param run The word to read.
	 * @param use_epsilon Whether the automaton uses epsilon transitions.
	 *
	 * @return Set of all reachable states after reading the word. Note: This returns
	 *         all reachable states, not just final states. Use is_in_lang() if you need to check
	 *         language membership, or intersect the result with final states manually if needed.
	 *         Note: The returned set is empty if the word cannot be read.
	 */
	StateSet read_word(const Run& run, bool use_epsilon = false) const;

	/**
	 * @brief Read a word and return the set of states the automaton ends up in.
	 *
	 * @param word The word to read.
	 * @param use_epsilon Whether the automaton uses epsilon transitions.
	 *
	 * @return Set of all reachable states after reading the word. Note: This returns
	 *         all reachable states, not just final states. Use is_in_lang() if you need to check
	 *         language membership, or intersect the result with final states manually if needed.
	 *         Note: The returned set is empty if the word cannot be read.
	 */
	StateSet read_word(const Word& word, const bool use_epsilon = false) const {
		return read_word(Run{.word = word, .path = {}}, use_epsilon);
	}

	/**
	 * @brief Read a word and return the state the deterministic automaton ends up in.
	 *
	 * If the automaton is nondeterministic, the result is undefined.
	 *
	 * @param run The run whose word is read.
	 *
	 * @return The reachable state after reading the word or std::nullopt if the word cannot be read.
	 */
	std::optional<State> read_word_det(const Run& run) const;

	/**
	 * @brief Read a word and return the state the deterministic automaton ends up in.
	 *
	 * If the automaton is nondeterministic, the result is undefined.
	 *
	 * @param word The word to read.
	 *
	 * @return The reachable state after reading the word or std::nullopt if the word cannot be read.
	 */
	std::optional<State> read_word_det(const Word& word) const { return read_word_det(Run{.word = word, .path = {}}); }

	/**
	 * @brief Check whether a prefix of a run is in the language of an automaton.
	 *
	 * @param run The run to check.
	 * @param use_epsilon Whether the automaton uses epsilon transitions.
	 *
	 * @return True if the prefix of the run is in the language of the automaton, false otherwise.
	 */
	bool is_in_lang_prefix(const Run& run, const bool use_epsilon = false) const {
		return is_in_lang(run, use_epsilon, true);
	}

	/**
	 * @brief Check whether a prefix of a word is in the language of an automaton.
	 *
	 * @param word The word to check.
	 * @param use_epsilon Whether the automaton uses epsilon transitions.
	 *
	 * @return True if the prefix of the word is in the language of the automaton, false otherwise.
	 */
	bool is_in_lang_prefix(const Word& word, const bool use_epsilon = false) const {
		return is_in_lang(word, use_epsilon, true);
	}

	std::pair<Run, bool> get_word_for_path(const Run& run) const;

	/**
	 * @brief Get the set of all words in the language of the automaton whose length is <= @p max_length
	 *
	 * If you have an automaton with finite language (can be checked using @c is_acyclic()),
	 * you can get all words by calling
	 *      get_words(aut.num_of_states())
	 *
	 * The search goes over words, not over paths: the states reachable by a word are kept together as one
	 * macrostate, so the work is bounded by the number of distinct words of length <= @p max_length that have a
	 * run in the automaton, no matter how many accepting paths each of them has.
	 */
	std::set<Word> get_words(size_t max_length) const;

#if MATA_HAS_GENERATOR_SUPPORT
	/**
	 * @brief Lazily enumerate the words in the language of the automaton whose length is <= @p max_length.
	 *
	 * Equivalent to @ref get_words(), but yields each word as soon as it is found instead of computing the whole set
	 * up front. Prefer this over @ref get_words() when the caller may stop after finding the first few words, or when
	 * the language might be large (a big @p max_length on a highly branching automaton can make @ref get_words()
	 * materialize a very large set before returning anything, whereas this can be iterated and stopped at will).
	 *
	 * Words are not deduplicated after the fact: the search goes over words rather than over paths, so each word
	 * is reached exactly once even when several accepting paths spell it.
	 *
	 * Words are yielded in shortlex order: by increasing length, and words of the same length lexicographically.
	 * Each length is searched in its own depth-first pass, which keeps only the current descent in memory and skips
	 * the branches that cannot reach an accepted word of that length. Every word of an infinite language is thus
	 * eventually yielded, and the generator finishes once no longer accepted word is possible, also for a finite
	 * language with the default unbounded @p max_length. Searching each length anew repeats the shorter prefixes.
	 *
	 * The automaton has to outlive the generator and must not change while words are taken from it. A temporary
	 * automaton moves into the generator.
	 *
	 * Only available when @c MATA_HAS_GENERATOR_SUPPORT is set (i.e. the standard library actually implements
	 * @c std::generator — some, like Apple's system libc++, do not, even under `-std=c++23`).
	 *
	 * @param max_length Maximum length of words to be returned. Default: "no limit"; will keep yielding forever if the
	 * language is infinite.
	 * @return Generator lazily yielding each word in the language of the automaton whose length is <= @p max_length.
	 */
	std::generator<Word> get_words_lazy(std::optional<size_t> max_length = std::nullopt) const&;
	std::generator<Word> get_words_lazy(std::optional<size_t> max_length = std::nullopt) &&;
#endif // MATA_HAS_GENERATOR_SUPPORT

	/**
	 * @brief Get any arbitrary accepted word in the language of the automaton.
	 *
	 * The automaton is searched using DFS, returning a word for the first reached final state.
	 *
	 * @param first_epsilon If defined, all symbols >=first_epsilon are assumed to be epsilon and therefore are not in
	 * the returned word.
	 * @return std::optional<Word> Some word from the language. If the language is empty, returns std::nullopt.
	 */
	std::optional<Word> get_word(std::optional<Symbol> first_epsilon = EPSILON) const;

	/**
	 * @brief Get any accepted shortest word in the language of the automaton.
	 *
	 * The automaton is searched using 0-1 BFS. Transitions at or above @p first_epsilon cost zero; all other
	 * transitions cost one, so the returned word has the fewest non-epsilon symbols.
	 *
	 * @param first_epsilon If defined, all symbols >=first_epsilon are assumed to be epsilon and therefore are not in
	 * the returned word.
	 * @return std::optional<Word> Some shortest word from the language. If the language is empty, returns std::nullopt.
	 */
	std::optional<mata::Word> get_shortest_word(std::optional<Symbol> first_epsilon = EPSILON) const;

	/**
	 * @brief Get any arbitrary accepted word in the language of the complement of the automaton.
	 *
	 * The automaton is lazily determinized and made complete. The algorithm returns an arbitrary word from the
	 *  complemented NFA constructed until the first macrostate without any final states in the original automaton is
	 *  encountered.
	 *
	 * @param[in] alphabet Alphabet to use for computing the complement. If @c nullptr, uses @c this->alphabet when
	 *  defined, otherwise uses @c this->delta.get_used_symbols().
	 *
	 * Transitions over symbols outside of the chosen alphabet are ignored; the automaton is complemented only
	 *  with respect to the symbols of @p alphabet and the returned word never contains any other symbol.
	 *
	 * @pre The automaton does not contain any epsilon transitions.
	 * TODO: Support lazy epsilon closure?
	 * @return An arbitrary word from the complemented automaton, or @c std::nullopt if the automaton is universal on
	 *  the chosen set of symbols for the complement.
	 */
	std::optional<Word> get_word_from_complement(const Alphabet* alphabet = nullptr) const;

	/**
	 * @brief Make NFA complete in place.
	 *
	 * For each state 0,...,this->num_of_states()-1, add transitions with "missing" symbols from @p alphabet
	 *  (symbols that do not occur on transitions from given state) to @p sink_state. If @p sink_state does not belong
	 *  to the NFA, it is added to it, but only in the case that some transition to @p sink_state was added.
	 * In the case that NFA does not contain any states, this function does nothing.
	 *
	 * @param[in] alphabet Alphabet to use for computing "missing" symbols. If @c nullptr, use @c this->alphabet when
	 *  defined, otherwise use @c this->delta.get_used_symbols().
	 * @param[in] sink_state The state into which new transitions are added. If @c std::nullopt, add a new sink state.
	 * @return @c true if a new transition was added to the NFA.
	 */
	bool make_complete(const Alphabet* alphabet = nullptr, std::optional<State> sink_state = std::nullopt);

	/**
	 * @brief Make NFA complete in place.
	 *
	 * For each state 0,...,this->num_of_states()-1, add transitions with "missing" symbols from @p alphabet
	 *  (symbols that do not occur on transitions from given state) to @p sink_state. If @p sink_state does not belong
	 *  to the NFA, it is added to it, but only in the case that some transition to @p sink_state was added.
	 * In the case that NFA does not contain any states, this function does nothing.
	 *
	 * This overloaded version is a more efficient version which does not need to compute the set of symbols to
	 *  complete to from the alphabet. Prefer this version when you already have the set of symbols precomputed or plan
	 *  to complete multiple automata over the same set of symbols.
	 *
	 * @param[in] symbols Symbols to compute "missing" symbols from.
	 * @param[in] sink_state The state into which new transitions are added. If @c std::nullopt, add a new sink state.
	 * @return @c true if a new transition was added to the NFA.
	 */
	bool make_complete(const utils::OrdVector<Symbol>& symbols, std::optional<State> sink_state = std::nullopt);

	/**
	 * Complement deterministic automaton in-place by adding a sink state and swapping final and non-final states.
	 * @param[in] symbols Symbols needed to make the automaton complete.
	 * @param[in] sink_state State to be used as a sink state. Adds a new sink state when not specified.
	 * @return DFA complemented in-place.
	 * @pre @c this is a deterministic automaton.
	 */
	Nfa& complement_deterministic(
		const mata::utils::OrdVector<Symbol>& symbols, std::optional<State> sink_state = std::nullopt
	) &;
	/**
	 * Complement a deterministic rvalue automaton in place and return the result by value.
	 *
	 * Unlike the lvalue overload, the result is moved out of @c this, so initializing or returning it does not
	 *  copy the automaton.
	 * @param[in] symbols Symbols needed to make the automaton complete.
	 * @param[in] sink_state State to be used as a sink state. Adds a new sink state when not specified.
	 * @return DFA complemented in-place, as a value.
	 * @pre @c this is a deterministic automaton.
	 */
	Nfa complement_deterministic(
		const mata::utils::OrdVector<Symbol>& symbols, std::optional<State> sink_state = std::nullopt
	) && {
		complement_deterministic(symbols, sink_state);
		return std::move(*this);
	}
}; // class Nfa.

// Allow variadic number of arguments of the same type.
//
// Using parameter pack and variadic arguments.
// Adapted from: https://www.fluentcpp.com/2019/01/25/variadic-number-function-parameters-type/.
/// Pack of bools for reasoning about a sequence of parameters.
template <bool...> struct bool_pack {};
/// Check that for all values in a pack @p Ts are 'true'.
template <typename... Ts>
using conjunction = std::is_same<bool_pack<true, Ts::value...>, bool_pack<Ts::value..., true>>;
/// Check that all types in a sequence of parameters @p Ts are of type @p T.
template <typename T, typename... Ts> using AreAllOfType = conjunction<std::is_same<Ts, T>...>::type;

/**
 * Create alphabet from variadic number of NFAs given as arguments.
 * @tparam[in] Nfas Type Nfa.
 * @param[in] nfas NFAs to create alphabet from.
 * @return Created alphabet.
 */
template <typename... Nfas, typename = AreAllOfType<const Nfa&, Nfas...>>
OnTheFlyAlphabet create_alphabet(const Nfas&... nfas) {
	mata::OnTheFlyAlphabet alphabet{};
	auto f = [&alphabet](const Nfa& aut) { aut.fill_alphabet(alphabet); };
	(f(nfas), ...);
	return alphabet;
}

/**
 * Create alphabet from a vector of NFAs.
 * @param[in] nfas Vector of NFAs to create alphabet from.
 * @return Created alphabet.
 */
OnTheFlyAlphabet create_alphabet(const std::vector<std::reference_wrapper<const Nfa>>& nfas);

/**
 * Create alphabet from a vector of NFAs.
 * @param[in] nfas Vector of NFAs to create alphabet from.
 * @return Created alphabet.
 */
OnTheFlyAlphabet create_alphabet(const std::vector<std::reference_wrapper<Nfa>>& nfas);

/**
 * Create alphabet from a vector of NFAs.
 * @param[in] nfas Vector of pointers to NFAs to create alphabet from.
 * @return Created alphabet.
 */
OnTheFlyAlphabet create_alphabet(const std::vector<Nfa*>& nfas);

/**
 * Create alphabet from a vector of NFAs.
 * @param[in] nfas Vector of pointers to NFAs to create alphabet from.
 * @return Created alphabet.
 */
OnTheFlyAlphabet create_alphabet(const std::vector<const Nfa*>& nfas);

/**
 * @brief Compute non-deterministic union.
 *
 * Does not add epsilon transitions, just unites initial and final states.
 * @return Non-deterministic union of @p lhs and @p rhs.
 */
Nfa union_nondet(const Nfa& lhs, const Nfa& rhs);

/**
 * @brief Compute nondeterministic union of two NFAs, consuming @p lhs.
 *
 * The left operand's state posts are moved into the result, so no deep copy of @p lhs occurs.
 * The right operand is copied normally. If @p lhs and @p rhs are aliased, a snapshot of @p rhs
 * is taken before @p lhs is consumed, so the result holds both copies.
 * @p lhs is left valid but empty after the operation.
 * @return Non-deterministic union of @p lhs and @p rhs.
 */
Nfa union_nondet(Nfa&& lhs, const Nfa& rhs);

/**
 * @brief Compute nondeterministic union of two NFAs, consuming both operands.
 *
 * Both operands' state posts are moved into the result. If @p lhs and @p rhs are aliased,
 * a snapshot of @p rhs is taken before @p lhs is consumed, so the result holds both copies.
 * Both @p lhs and @p rhs are left valid but empty after the operation.
 * @return Non-deterministic union of @p lhs and @p rhs.
 */
Nfa union_nondet(Nfa&& lhs, Nfa&& rhs);

/**
 * @brief Compute union of two complete deterministic NFAs. Preserves determinism.
 *
 * The union is computed by product construction with OR condition on the final states.
 * @param lhs First deterministic automaton, complete over the symbols of both automata.
 * @param rhs Second deterministic automaton, complete over the symbols of both automata.
 * @throw std::invalid_argument when an input is not deterministic or not complete; previously only asserted in
 *  Debug builds, so a Release build silently miscomputed.
 */
Nfa union_det_complete(const Nfa& lhs, const Nfa& rhs);

/**
 * @brief Compute product of two NFAs with OR condition on the final states.
 *
 * Automata must share alphabets. //TODO: this is not implemented yet.
 * @param lhs First NFA.
 * @param rhs Second NFA.
 * @param final_condition Condition for a product state to be final.
 *  - AND: both original states have to be final.
 *  - OR: at least one of the original states has to be final.
 * @param first_epsilon Smallest epsilon symbol. //TODO: this should eventually be taken from the alphabet as anything
 * larger than the largest symbol?
 * @param prod_map Mapping of pairs of the original states (lhs_state, rhs_state) to new product states (not used
 * internally, allocated only when !=nullptr, expensive).
 */
Nfa product(
	const Nfa& lhs,
	const Nfa& rhs,
	ProductFinalStateCondition final_condition = ProductFinalStateCondition::And,
	Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* prod_map = nullptr
);

/**
 * @brief Compute a language difference as @p nfa_included \ @p nfa_excluded.
 *
 * Computed as a lazy intersection of @p nfa_included and a complement of @p nfa_excluded. The NFAs are lazily
 *  determinized and the complement is constructed lazily as well, guided by @p nfa_included.
 *
 * @param[in] nfa_included NFA to include in the difference.
 * @param[in] nfa_excluded NFA to exclude from the difference.
 * @param[in] macrostate_discover Callback event handler for discovering a new macrostate in the language difference
 *  automaton for the first time. Return @c true if the computation should continue, and @c false if the computation
 *  should stop and return only the NFA for the language difference constructed so far.
 *  The parameters are:
		const Nfa& nfa_included,
		const Nfa& nfa_excluded,
		const StateSet& macrostate_included_state_set,
		const StateSet& macrostate_excluded_state_set,
		const State macrostate,
		const Nfa& nfa_lang_difference.
 * @todo: TODO: Add support for specifying first epsilon symbol and compute epsilon closure during determinization.
 */
Nfa lang_difference(
	const Nfa& nfa_included,
	const Nfa& nfa_excluded,
	std::optional<std::function<bool(const Nfa&, const Nfa&, const StateSet&, const StateSet&, State, const Nfa&)>>
		macrostate_discover = std::nullopt
);

/**
 * @brief Compute intersection of two NFAs.
 *
 * Both automata can contain ε-transitions. The product preserves the ε-transitions, i.e.,
 * for each each product state `(s, t)` with`s -ε-> p`, `(s, t) -ε-> (p, t)` is created, and vice versa.
 *
 * Automata must share alphabets. //TODO: this is not implemented yet.
 *
 * @param[in] lhs First NFA to compute intersection for.
 * @param[in] rhs Second NFA to compute intersection for.
 * @param[in] first_epsilon smallest epsilon. //TODO: this should eventually be taken from the alphabet as anything
 * larger than the largest symbol?
 * @param[out] prod_map Mapping of pairs of the original states (lhs_state, rhs_state) to new product states, which
 * replaces the contents of the map (not used internally, allocated only when !=nullptr, expensive).
 * @return NFA as a product of NFAs @p lhs and @p rhs with ε-transitions preserved.
 */
Nfa intersection(
	const Nfa& lhs,
	const Nfa& rhs,
	Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* prod_map = nullptr
);

/**
 * @brief Check whether the language intersection of two NFAs is empty, without materializing the product.
 *
 * Explores reachable pairs `(state_of_lhs, state_of_rhs)` directly and stops at the first pair that is final in
 *  both automata. The traversal moves on shared symbols in both automata at once and lets a symbol at or above
 *  @p first_epsilon move one side only -- the same semantics that `intersection(lhs, rhs, first_epsilon)`
 *  materializes, but only up to the first witness.
 *
 * @param[in] lhs First NFA.
 * @param[in] rhs Second NFA.
 * @param[out] witness When not null and the intersection is nonempty, receives a word accepted by both
 *  automata (some valid word, not necessarily the shortest). One-sided epsilon moves (symbols at or above
 *  @p first_epsilon) are stripped. With the default @p first_epsilon, the word replays in both automata with
 *  `Nfa::is_in_lang(witness, use_epsilon = true)`; that replay follows only `EPSILON` transitions, so with a
 *  custom @p first_epsilon, relabel the symbols at or above it to `EPSILON` before replaying.
 * @param[in] first_epsilon Smallest symbol treated as a one-sided (epsilon) move.
 * @return True iff there is no word accepted by both @p lhs and @p rhs.
 */
bool is_intersection_empty(const Nfa& lhs, const Nfa& rhs, Run* witness = nullptr, Symbol first_epsilon = EPSILON);

/**
 * @brief Compute the left quotient of the language of @p nfa by the language of @p prefixes.
 *
 * The left quotient (derivative by a language) is `{ w | there is u in L(prefixes) with u.w in L(nfa) }`: the words
 *  of @p nfa with a prefix from @p prefixes removed. With @p prefixes accepting a single word `u`, this is the
 *  Brzozowski derivative of @p nfa by `u`.
 *
 * The result is @p nfa with its initial states replaced by the states of @p nfa reachable by reading a word of
 *  @p prefixes. These are found by exploring the reachable pairs `(state_of_prefixes, state_of_nfa)` directly,
 *  without materializing the product, and pairs with a useless state of @p prefixes are never explored. The
 *  result is not trimmed: call `Nfa::trim()` to remove the states no longer reachable.
 *
 * Symbols at or above @p first_epsilon move one side only, as in `intersection(lhs, rhs, first_epsilon)`, so
 *  epsilon transitions of both automata are supported. The epsilon transitions of @p nfa are kept in the result.
 *
 * @param[in] nfa NFA whose language is quotiented.
 * @param[in] prefixes NFA accepting the prefixes to remove.
 * @param[in] first_epsilon Smallest symbol treated as a one-sided (epsilon) move.
 * @return NFA for the left quotient of @p nfa by @p prefixes.
 */
Nfa left_quotient(const Nfa& nfa, const Nfa& prefixes, Symbol first_epsilon = EPSILON);

/**
 * @brief Compute the left quotient of the language of @p nfa by the language of @p prefixes, consuming @p nfa.
 *
 * The transitions of @p nfa are moved into the result instead of copied. @p nfa and @p prefixes may be the same
 *  automaton. @p nfa is moved from.
 * @see left_quotient(const Nfa&, const Nfa&, Symbol)
 */
Nfa left_quotient(Nfa&& nfa, const Nfa& prefixes, Symbol first_epsilon = EPSILON);

/**
 * @brief Compute the right quotient of the language of @p nfa by the language of @p suffixes.
 *
 * The right quotient is `{ u | there is w in L(suffixes) with u.w in L(nfa) }`: the words of @p nfa with a suffix
 *  from @p suffixes removed.
 *
 * The result is @p nfa with its final states replaced by the states of @p nfa from which @p nfa accepts a word of
 *  @p suffixes. These are found as in `left_quotient()`, but backward: pairs of a state of the reverted @p suffixes
 *  and a state of @p nfa are explored from the final states of both, moving @p nfa against its transitions over an
 *  index of predecessors, without reverting @p nfa or materializing the product. The result is not trimmed: call
 *  `Nfa::trim()` to remove the states that no longer reach a final state.
 *
 * Symbols at or above @p first_epsilon move one side only, as in `intersection(lhs, rhs, first_epsilon)`, so
 *  epsilon transitions of both automata are supported. The epsilon transitions of @p nfa are kept in the result.
 *
 * @param[in] nfa NFA whose language is quotiented.
 * @param[in] suffixes NFA accepting the suffixes to remove.
 * @param[in] first_epsilon Smallest symbol treated as a one-sided (epsilon) move.
 * @return NFA for the right quotient of @p nfa by @p suffixes.
 */
Nfa right_quotient(const Nfa& nfa, const Nfa& suffixes, Symbol first_epsilon = EPSILON);

/**
 * @brief Compute the right quotient of the language of @p nfa by the language of @p suffixes, consuming @p nfa.
 *
 * The transitions of @p nfa are moved into the result instead of copied. @p nfa and @p suffixes may be the same
 *  automaton. @p nfa is moved from.
 * @see right_quotient(const Nfa&, const Nfa&, Symbol)
 */
Nfa right_quotient(Nfa&& nfa, const Nfa& suffixes, Symbol first_epsilon = EPSILON);

/**
 * @brief Concatenate two NFAs.
 *
 * Supports epsilon symbols when @p use_epsilon is set to true.
 * @param[in] lhs First automaton to concatenate.
 * @param[in] rhs Second automaton to concatenate.
 * @param[in] use_epsilon Whether to concatenate over epsilon symbol.
 * @param[out] lhs_state_renaming Map mapping lhs states to result states. Filled only when requested. A state
 *  that the result does not have is left out, unless the result is empty: the map then describes the shift of the
 *  full concatenation.
 * @param[out] rhs_state_renaming Map mapping rhs states to result states. Filled only when requested. A state
 *  that the result does not have is left out, unless the result is empty: the map then describes the shift of the
 *  full concatenation.
 * @return Concatenated automaton.
 */
// TODO: check how fast is using just concatenate over epsilon and then call remove_epsilon().
Nfa concatenate(
	const Nfa& lhs,
	const Nfa& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/**
 * @brief Concatenate two NFAs, consuming the left operand.
 *
 * The left operand's state posts are moved into the result. The right operand is copied normally.
 * If @p lhs and @p rhs are aliased, a controlled snapshot of @p rhs is taken and the operation
 * falls back to the lvalue path.
 * @p lhs is left valid but empty after the operation.
 */
Nfa concatenate(
	Nfa&& lhs,
	const Nfa& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/**
 * @brief Concatenate two NFAs, consuming both operands.
 *
 * The state posts of both operands are moved into the result. If @p lhs and @p rhs are aliased, a controlled
 * snapshot of @p rhs is taken before @p lhs is consumed, so the result holds both copies.
 * Both @p lhs and @p rhs are left valid but empty after the operation.
 */
Nfa concatenate(
	Nfa&& lhs,
	Nfa&& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/**
 * @brief Compute NFA by concatenating @p nfa_to_concatenate with itself @p power times.
 *
 * Uses exponentiation by squaring for efficiency. The result accepts the language L^power,
 * where L is the language of the input automaton.
 *
 * @param[in] nfa_to_concatenate NFA to concatenate with itself.
 * @param[in] power The nth power (number of times to concatenate).
 * @return NFA accepting the nth power of the input language.
 */
Nfa concatenate_nth_power(Nfa nfa_to_concatenate, unsigned power);

/**
 * @brief Compute automaton accepting complement of @p aut.
 *
 * The complement is a language over @p alphabet only: transitions over symbols outside of @p alphabet are dropped
 *  and the words of the result therefore never contain any other symbol.
 *
 * @param[in] aut Automaton whose complement to compute.
 * @param[in] alphabet Alphabet used for complementation.
 * @param[in] params Optional parameters to control the complementation algorithm:
 * - "algorithm":
 *      - "classical": The classical algorithm determinizes the automaton, makes it complete, and swaps final and
 *                      non-final states. An already deterministic automaton is complemented directly, without
 *                      determinizing it first.
 *      - "brzozowski": The Brzozowski algorithm determinizes the automaton using Brzozowski minimization, makes it
 *                       complete, and swaps final and non-final states.
 * @return Complemented automaton.
 */
Nfa complement(const Nfa& aut, const Alphabet& alphabet, const ParameterMap& params = {{"algorithm", "classical"}});

/**
 * @brief Compute automaton accepting complement of @p aut.
 *
 * This overloaded version complements over an already created ordered set of @p symbols instead of an alphabet.
 * This is a more efficient solution in case you already have @p symbols precomputed or want to complement multiple
 *  automata over the same set of @c symbols: the function does not need to compute the ordered set of symbols from
 *  the alphabet again (and for each automaton).
 *
 * @param[in] aut Automaton whose complement to compute.
 * @param[in] symbols Symbols to complement over. Transitions over any other symbol are dropped, the complement is a
 *  language over @p symbols only.
 * @param[in] params Optional parameters to control the complementation algorithm:
 * - "algorithm":
 *      - "classical": The classical algorithm determinizes the automaton, makes it complete, and swaps final and
 *                      non-final states. An already deterministic automaton is complemented directly, without
 *                      determinizing it first.
 *      - "brzozowski": The Brzozowski algorithm determinizes the automaton using Brzozowski minimization, makes it
 *                       complete, and swaps final and non-final states.
 * @return Complemented automaton.
 */
Nfa complement(
	const Nfa& aut, const utils::OrdVector<Symbol>& symbols, const ParameterMap& params = {{"algorithm", "classical"}}
);

/**
 * @brief Compute automaton accepting complement of @p aut.
 *
 * This overloaded version accepts an rvalue reference and complements in place when the input is deterministic and
 *  the "classical" algorithm is requested, avoiding an unnecessary copy of a temporary automaton.
 *
 * @param[in] aut Automaton (rvalue) whose complement to compute.
 * @param[in] symbols Symbols to complement over. Transitions over any other symbol are dropped, the complement is a
 *  language over @p symbols only.
 * @param[in] params Optional parameters to control the complementation algorithm. See @c complement(const Nfa&,
 *  const utils::OrdVector<Symbol>&, const ParameterMap&).
 * @return Complemented automaton.
 */
Nfa complement(
	Nfa&& aut, const utils::OrdVector<Symbol>& symbols, const ParameterMap& params = {{"algorithm", "classical"}}
);

/**
 * @brief Compute minimal deterministic automaton.
 *
 * @param[in] aut Automaton whose minimal version to compute.
 * @param[in] params Optional parameters to control the minimization algorithm:
 * - "algorithm":
 *   - "auto" (default): determinize the automaton if it is not deterministic, trim it, and run Hopcroft
 *     minimization. An automaton with an empty language is returned as a single non-final initial state.
 *   - "hopcroft": run @c algorithms::minimize_hopcroft() directly on a trimmed deterministic automaton. Throws
 *     @c std::invalid_argument for a nondeterministic input (except a transition-free automaton without initial
 *     states). Trimming is not checked, but is required to guarantee a minimal result.
 *   - "hopcroft_nondet": run @c algorithms::minimize_hopcroft_nondet(), which performs the same normalization as
 *     "auto" before Hopcroft minimization and accepts any automaton.
 *   - "brzozowski": revert, determinize, revert, determinize. Accepts any automaton, but determinizes twice and
 *     can therefore blow up exponentially, even on an input that already is a trimmed deterministic automaton.
 * @return Minimal deterministic automaton.
 */
Nfa minimize(const Nfa& aut, const ParameterMap& params = {{"algorithm", "auto"}});

/**
 * @brief Finite-length abstraction α_n of abstract regular model checking (Bouajjani, Habermehl, Vojnar, CAV 2004).
 *
 * Merges the states whose languages of words of length at most @p length are equal. The input is trimmed and
 *  determinized first, so the states compared are those of a DFA, where @p length rounds of Moore partition
 *  refinement decide this equivalence exactly. The quotient accepts a superset of the language of @p aut and may be
 *  nondeterministic; once @p length is large enough that refinement stabilises, it is the minimal DFA (trimmed).
 *
 * @param[in] aut Automaton to abstract. EPSILON is an ordinary symbol.
 * @param[in] length The bound n on the length of the compared words.
 * @param[in] params Optional parameters:
 * - "languages": "words" (default) compares the accepted words of length at most n; "traces" compares all words of
 *    length at most n readable from a state, as if every state were final.
 * - "direction": "forward" (default) compares the languages of suffixes; "backward" those of prefixes.
 * @return The abstraction; an automaton with an empty language becomes a single non-final initial state.
 */
Nfa collapse_by_length(
	const Nfa& aut, size_t length, const ParameterMap& params = {{"languages", "words"}, {"direction", "forward"}}
);

/**
 * @brief Compute the predicate-state abstraction of abstract regular model checking.
 *
 * The input is trimmed and determinized. States then receive fingerprints containing the predicate states whose
 * residual languages intersect their own residual language, and states with equal fingerprints are merged. The
 *  quotient accepts a superset of the language of @p aut and may be nondeterministic. With "states" granularity,
 *  adding a bad language as a predicate preserves emptiness of its intersection with @p aut.
 *
 * @param[in] aut Automaton to abstract. EPSILON is an ordinary symbol.
 * @param[in] predicates Automata whose state residuals define the fingerprints. Their states need not be trim or
 *  deterministic.
 * @param[in] params Optional parameters:
 * - "granularity": "states" (default) records every intersecting predicate state; "languages" records only initial
 *    predicate states, thereby comparing whole predicate languages instead of individual state residuals.
 * - "direction": "forward" (default) compares suffix languages; "backward" compares prefix languages by reversing
 *    the subject and predicates and reversing the quotient back.
 * @return The abstraction; an automaton with an empty language becomes a single non-final initial state, keeping the
 *  alphabet of @p aut.
 *
 * @note Complexity: Determinization can exponentially increase the number of subject states. For a resulting DFA with Q
 * states and a predicate with P states, synchronized backward reachability visits at most QP pairs and examines each
 * shared-symbol predecessor edge pair once, using O(QP) pair storage. Fingerprint sorting and interning additionally
 * take O(L log L + L log Q) time and O(L) space for L total label entries across all subject states. Each predicate
 * is reversed once and no product NFA is materialized.
 */
Nfa collapse_by_predicates(
	const Nfa& aut,
	std::initializer_list<Nfa> predicates,
	const ParameterMap& params = {{"granularity", "states"}, {"direction", "forward"}}
);

Nfa collapse_by_predicates(
	const Nfa& aut,
	const std::vector<Nfa>& predicates,
	const ParameterMap& params = {{"granularity", "states"}, {"direction", "forward"}}
);

/**
 * @overload
 * @param[in] predicates Non-owning pointers to the predicate automata. Every pointer must be non-null and remain valid
 * for the duration of the call; the pointed-to automata are not copied.
 */
Nfa collapse_by_predicates(
	const Nfa& aut,
	std::span<const Nfa* const> predicates,
	const ParameterMap& params = {{"granularity", "states"}, {"direction", "forward"}}
);

/**
 * @brief Determinize automaton.
 *
 * @param[in] aut Automaton to determinize.
 * @param[out] subset_map Map that maps sets of states of input automaton to states of determinized automaton.
 * @param[in] macrostate_discover Callback event handler for discovering a new macrostate for the first time. The
 *  parameters are the determinized NFA constructed so far, the current macrostate, and the set of the original states
 *  corresponding to the macrostate. Return @c true if the determinization should continue, and @c false if the
 *  determinization should stop and return only the determinized NFA constructed so far.
 * @param[in] restrict_to_symbols When not @c nullptr, determinize over these symbols only. Transitions over any other
 *  symbol are ignored, so the macrostates reachable only over such a transition are never constructed. The caller
 *  gets the determinization of @p aut with its transitions restricted to @p restrict_to_symbols.
 * @param[in] params Optional parameters to control the determinization algorithm:
 * - "algorithm" (required in @p params, which is {"algorithm": "four_russians"} by default):
 *      - "four_russians": The "Four Russians" subset construction, see @c algorithms::determinize_four_russians().
 *      - "classical": The classical subset construction, see @c algorithms::determinize_classical().
 * - "reduction":
 *      - "none" (default): No reduction.
 *      - "bisimulation", "simulation", "adaptive": A smaller DFA for the same language, not always minimal, see
 *        @c algorithms::DeterminizationReduction. It is no longer the subset construction, so in @p subset_map, merged
 *        states appear as one of them, and @p macrostate_discover is not allowed.
 *
 * @return Determinized automaton.
 * @note With the same reduction, both give the same DFA, but they may number its states differently.
 * @todo: TODO: Add support for specifying first epsilon symbol and compute epsilon closure during determinization.
 */
Nfa determinize(
	const Nfa& aut,
	SubsetMap* subset_map = nullptr,
	std::optional<std::function<bool(const Nfa&, State, const StateSet&)>> macrostate_discover = std::nullopt,
	const utils::OrdVector<Symbol>* restrict_to_symbols = nullptr,
	const ParameterMap& params = {{"algorithm", "four_russians"}}
);

/**
 * @brief Determinize automaton by the algorithm of @p params.
 *
 * See @c determinize(const Nfa&, SubsetMap*, std::optional<std::function<bool(const Nfa&,
 *  State, const StateSet&)>>, const utils::OrdVector<Symbol>*, const ParameterMap&).
 */
inline Nfa determinize(const Nfa& aut, const ParameterMap& params) {
	return determinize(aut, nullptr, std::nullopt, nullptr, params);
}

/**
 * @brief Return a deterministic version of @p aut, avoiding the determinization machinery when possible.
 *
 * For language-only callers (complement, minimization, marker construction) that need a deterministic
 *  automaton but do not care about the state numbering. Determinizing an already deterministic automaton is
 *  needlessly expensive; `as_dfa` returns a copy (or moves the rvalue) unchanged in that case.
 *
 * @param[in] aut Automaton to obtain a deterministic copy of.
 * @return @p aut itself (copied or moved) when @p aut is deterministic, otherwise `determinize(aut)`.
 */
Nfa as_dfa(const Nfa& aut);
Nfa as_dfa(Nfa&& aut);

/**
 * @brief Reduce the size of the automaton.
 *
 * @param[in] aut Automaton to reduce.
 * @param[out] state_renaming Mapping of original states to reduced states. Left empty by "sat", "qbf", and
 *  "residual"; for "residual", state_renaming must be nullptr. Call reduce() without requesting a state_renaming,
 *  or use algorithm="simulation" instead.
 * @param[in] params Optional parameters to control the reduction algorithm:
 * - "algorithm": "simulation", "residual", "sat", "qbf".
 * - "type": "after", "with",
 * - "direction": "forward", "backward" (default "forward"): the simulation of simulation reduction, or the direction
 *    of the residual construction.
 *   "sat" and "qbf" compute an automaton with the minimum number of states using an external SAT or QBF solver; see
 *    @c algorithms::reduce_sat() and @c algorithms::reduce_qbf(). They are experimental and practical only for small
 *    automata. Their options are:
 * - "type": "nfa" (default), "dfa" (only for "sat"): the kind of the resulting automaton,
 * - "solver": the command running the solver (default: found automatically).
 * - "epsilon": "letter" (default) treats EPSILON as an ordinary transition symbol, as in simulation and residual
 *    reduction. "empty" runs remove_epsilon() on the input before minimizing with SAT/QBF. This affects only "sat"
 *    and "qbf".
 * @throw std::runtime_error if algorithm="residual" and state_renaming is not nullptr.
 * @return Reduced automaton.
 */
Nfa reduce(
	const Nfa& aut,
	StateRenaming* state_renaming = nullptr,
	const ParameterMap& params = {{"algorithm", "simulation"}, {"type", "after"}, {"direction", "forward"}}
);

/// Algorithm of @c reduce(const Nfa&, StateRenaming*, ReductionAlgorithm, ReductionDirection).
enum class ReductionAlgorithm : std::uint8_t {
	Simulation, ///< Quotient by simulation equivalence, see @c algorithms::reduce_simulation().
	ResidualAfter, ///< Residual construction removing the covering states after the last determinization.
	ResidualWith, ///< Residual construction removing the covering states during the last determinization.
};

/// Direction of @c reduce(const Nfa&, StateRenaming*, ReductionAlgorithm, ReductionDirection).
enum class ReductionDirection : std::uint8_t {
	Forward, ///< Forward simulation, or forward canonical residual automaton.
	Backward, ///< Backward simulation, or backward canonical residual automaton.
};

/**
 * @brief Reduce the size of the automaton by @p algorithm.
 *
 * The same reductions as the "simulation" and "residual" algorithms of
 *  @c reduce(const Nfa&, StateRenaming*, const ParameterMap&), selected without string parameters.
 *
 * @param[in] aut Automaton to reduce.
 * @param[out] state_renaming Mapping of original states to reduced states; must be nullptr for the residual
 *  algorithms.
 * @param[in] algorithm Reduction algorithm.
 * @param[in] direction Direction of the simulation or of the residual construction.
 * @throw std::runtime_error if @p algorithm is a residual one and @p state_renaming is not nullptr.
 * @return Reduced automaton.
 */
Nfa reduce(
	const Nfa& aut,
	StateRenaming* state_renaming,
	ReductionAlgorithm algorithm,
	ReductionDirection direction = ReductionDirection::Forward
);

/**
 * @brief Checks inclusion of languages of two NFAs: @p smaller and @p bigger (smaller <= bigger).
 *
 * @param[in] smaller Automaton whose language should be included in the language of @p bigger.
 * @param[in] bigger Automaton whose language should include the language of @p smaller.
 * @param[out] cex Counterexample for the inclusion.
 * @param[in] alphabet Alphabet of both NFAs to compute with. The algorithm "naive" compares only words over it.
 * @param[in] params Optional parameters to control the inclusion check algorithm:
 * - "algorithm": "naive", "antichains", "hkc" (bisimulation up to congruence, @c algorithms::is_included_hkc())
 *   (Default: "antichains")
 * @return True if @p smaller is included in @p bigger, false otherwise.
 *
 * Epsilon transitions are removed from copies of the operands that have them, and @c EPSILON in @p alphabet is
 *  ignored. Thus @p cex refers to the states of those epsilon-free copies. Use @c algorithms::is_included_naive()
 *  or @c algorithms::is_included_antichains() directly to read @c EPSILON as an ordinary symbol.
 */
bool is_included(
	const Nfa& smaller,
	const Nfa& bigger,
	Run* cex,
	const Alphabet* alphabet = nullptr,
	const ParameterMap& params = {{"algorithm", "antichains"}}
);

/**
 * @brief Checks inclusion of languages of two NFAs: @p smaller and @p bigger (smaller <= bigger).
 *
 * @param[in] smaller Automaton whose language should be included in the language of @p bigger.
 * @param[in] bigger Automaton whose language should include the language of @p smaller.
 * @param[in] alphabet Alphabet of both NFAs to compute with. The algorithm "naive" compares only words over it.
 * @param[in] params Optional parameters to control the inclusion check algorithm:
 * - "algorithm": "naive", "antichains", "hkc" (bisimulation up to congruence, @c algorithms::is_included_hkc())
 *   (Default: "antichains")
 * @return True if @p smaller is included in @p bigger, false otherwise.
 *
 * Epsilon transitions are removed from copies of the operands that have them, and @c EPSILON in @p alphabet is
 *  ignored.
 */
inline bool is_included(
	const Nfa& smaller,
	const Nfa& bigger,
	const Alphabet* const alphabet = nullptr,
	const ParameterMap& params = {{"algorithm", "antichains"}}
) {
	return is_included(smaller, bigger, nullptr, alphabet, params);
}

/**
 * @brief Perform equivalence check of two NFAs: @p lhs and @p rhs.
 *
 * @param[in] lhs First automaton to compare.
 * @param[in] rhs Second automaton to compare.
 * @param[in] alphabet Alphabet of both NFAs to compute with. The algorithm "naive" compares only words over it.
 * @param[in] params Optional parameters to control the equivalence check algorithm:
 * - "algorithm": "naive", "antichains", "hkc" (the inclusion algorithm run in each direction) (Default: "antichains")
 * @param[out] cex If not null and @p lhs and @p rhs are not equivalent, filled with a witness word: a word in the
 *  language of one of @p lhs/@p rhs but not the other (as also produced by @c is_included() for whichever direction
 *  of inclusion fails first). Cleared (empty word and path) if @p lhs and @p rhs are equivalent.
 * @return True if @p lhs and @p rhs are equivalent, false otherwise.
 *
 * Epsilon transitions are removed from copies of the operands that have them, and @c EPSILON in @p alphabet is
 *  ignored. Thus @p cex refers to the states of those epsilon-free copies. Use
 *  @c algorithms::are_equivalent_epsilon_as_symbol() to read @c EPSILON as a symbol.
 */
bool are_equivalent(
	const Nfa& lhs,
	const Nfa& rhs,
	const Alphabet* alphabet,
	const ParameterMap& params = {{"algorithm", "antichains"}},
	Run* cex = nullptr
);

/**
 * @brief Perform equivalence check of two NFAs: @p lhs and @p rhs.
 *
 * Without an alphabet, all words are compared. Only the algorithm "naive" needs one, and collects the symbols that the
 *  two automata use.
 *
 * @param[in] lhs First automaton to compare.
 * @param[in] rhs Second automaton to compare.
 * @param[in] params Optional parameters to control the equivalence check algorithm:
 * - "algorithm": "naive", "antichains", "hkc" (the inclusion algorithm run in each direction) (Default: "antichains")
 * @param[out] cex If not null and @p lhs and @p rhs are not equivalent, filled with a witness word: a word in the
 *  language of one of @p lhs/@p rhs but not the other. Cleared (empty word and path) if @p lhs and @p rhs are
 *  equivalent.
 * @return True if @p lhs and @p rhs are equivalent, false otherwise.
 *
 * Epsilon transitions are removed from copies of the operands that have them.
 */
bool are_equivalent(
	const Nfa& lhs, const Nfa& rhs, const ParameterMap& params = {{"algorithm", "antichains"}}, Run* cex = nullptr
);

/// Reverting the automaton by a counting sort (see @c Delta::reverted()).
Nfa revert(const Nfa& aut);

/// @deprecated Kept for source compatibility; forwards to @c revert(). Call @c revert() instead.
Nfa fragile_revert(const Nfa& aut);

/// @deprecated Kept for source compatibility; forwards to @c revert(). Call @c revert() instead.
Nfa simple_revert(const Nfa& aut);

/// @deprecated Kept for source compatibility; forwards to @c revert(). Call @c revert() instead.
Nfa somewhat_simple_revert(const Nfa& aut);

/// Removing epsilon transitions
Nfa remove_epsilon(const Nfa& aut, Symbol epsilon = EPSILON);

/**
 * @brief Keep one order of every block of adjacent markers: the words of @p aut in which each maximal block of
 *  consecutive @p markers lists them in the order of @p markers (a marker may repeat).
 *
 * Meant for markers that commute with each other but not with the other symbols, such as the delimiters of the two
 *  sides of an equation in its noodlification product, which has every interleaving of the delimiters met at one
 *  position. If the language of @p aut is closed under swapping adjacent markers, the result has the same language up
 *  to these swaps, with one word for each; otherwise it only drops the words with an unordered block.
 * A state is copied only where it may refuse a marker, i.e. where it is reached by a marker and has a lower one, so the
 *  result grows only at such states. The result is trimmed.
 * @param markers Distinct marker symbols, in the order kept.
 */
Nfa order_adjacent_markers(const Nfa& aut, const std::vector<Symbol>& markers);

/** Encodes a vector of strings (each corresponding to one symbol) into a
 *  @c Word instance
 */
// TODO: rename to something, but no idea to what.
// Maybe we need some terminology - Symbols and Words are made of numbers.
// What are the symbol names and their sequences?
Run encode_word(const Alphabet* alphabet, const std::vector<std::string>& input);

/**
 * Get the set of symbols to work with during operations.
 *
 * Resolves the alphabet to use via @c Nfa::resolve_alphabet(shared_alphabet) and returns its symbols. Prefer calling
 *  @c nfa.get_symbols_to_work_with(shared_alphabet) directly when a reference to @p nfa is already at hand.
 *
 * @param nfa NFA to get symbols from.
 * @param[in] shared_alphabet Optional alphabet shared between NFAs passed as an argument to a function.
 */
utils::OrdVector<Symbol> get_symbols_to_work_with(const nfa::Nfa& nfa, const Alphabet* shared_alphabet = nullptr);

/**
 * @brief Get any arbitrary accepted word in the language difference of @p nfa_included without @p nfa_excluded.
 *
 * The language difference automaton is lazily constructed without computing the whole determinized automata and the
 *  complememt of @p nfa_excluded. The algorithm returns an arbitrary word from the language difference constructed
 *  until the first macrostate with a final state in the original states in @p nfa_included and without any
 *  corresponding final states in @p nfa_excluded is encountered.
 *
 * @pre The automaton does not contain any epsilon transitions.
 * @param[in] nfa_included NFA to include in the language difference.
 * @param[in] nfa_excluded NFA to exclude in the language difference.
 * TODO: Support lazy epsilon closure?
 * @return An arbitrary word from the language difference, or @c std::nullopt if the language difference automaton
 *  is universal on the set of symbols from transitions of @p nfa_included.
 */
std::optional<Word> get_word_from_lang_difference(const Nfa& nfa_included, const Nfa& nfa_excluded);

/**
 * @brief Creates a new NFA with inaccessible (unreachable) and not co-accessible (non-terminating) states removed from
 *  the input NFA @p nfa.
 *
 * Remove states which are not accessible (unreachable; state is accessible when the state is the endpoint of a path
 * starting from an initial state) or not co-accessible (non-terminating; state is co-accessible when the state is
 * the starting point of a path ending in a final state).
 *
 * The out-of-place trimming constructs the trimmed NFA directly from the useful states, so it does not copy the
 *  transitions of the useless states only to discard them. When many states are useless, this is faster than copying
 *  the NFA and trimming the copy in place. The alphabet and the attributes of @p nfa are carried over to the result.
 *
 * @note The states in the returned NFA are renumbered.
 *
 * @param nfa NFA to trim.
 * @param[out] state_renaming Mapping of trimmed states to new states.
 * @param initial_states Optional set of initial states to consider instead of nfa.initial_states. If @c std::nullopt,
 *  uses initial states of @p nfa.
 * @param final_states Optional set of final states to consider instead of nfa.final_states. If @c std::nullopt, uses
 *  final states of @p nfa.
 * @return A new NFA from @p nfa after trimming.
 */
Nfa trim(
	const Nfa& nfa,
	StateRenaming* state_renaming = nullptr,
	std::optional<std::reference_wrapper<const utils::SparseSet<State>>> initial_states = std::nullopt,
	std::optional<std::reference_wrapper<const utils::SparseSet<State>>> final_states = std::nullopt
);
} // namespace mata::nfa

// A Transition's std::hash, std::formatter and operator<< come from mata/core/delta.hh, for every
//  instantiation of the shipped shapes at once.
namespace mata::nfa {
std::ostream& operator<<(std::ostream& os, const Nfa& nfa);
} // namespace mata::nfa.

#endif /* MATA_NFA_HH_ */
