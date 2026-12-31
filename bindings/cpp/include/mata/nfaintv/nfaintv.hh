/** @file
 * @brief NFAs whose transitions are labelled by symbol intervals.
 *
 * @c NfaIntv stores one transition per maximal interval of symbols with equal targets, where @c mata::nfa::Nfa stores
 *  one per symbol. Operations that treat symbols as opaque labels run on @c mata::nfa::Nfa through an
 *  @c AlphabetPartition: the intervals of the operands are cut at their common boundaries, the resulting elementary
 *  intervals are numbered densely, the existing algorithm runs on the numbered automata, and its result is mapped
 *  back.
 */

#ifndef MATA_NFAINTV_NFAINTV_HH
#define MATA_NFAINTV_NFAINTV_HH

#include "mata/core/automaton.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/delta.hh"
#include "mata/nfaintv/types.hh"

#include <functional>
#include <initializer_list>
#include <optional>
#include <ostream>
#include <span>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mata::nfaintv {

/// An NFA whose transitions are labelled by symbol intervals.
class NfaIntv : public AutomatonBase<Delta> {
  public:
	using Base = AutomatonBase<Delta>;
	using Base::Base;
	using Run = nfaintv::Run;

	/// Adds a state with no transitions and returns it.
	State add_state() { return Base::add_state(); }
	/// Makes @p state a state of the automaton, with every state below it, and returns it.
	State add_state(const State state) { return Base::add_state(state); }
	using Base::clear;

	void add_transition(const State source, const Interval interval, const State target) {
		delta.add(source, interval, target);
	}
	void add_transition(const State source, const Symbol symbol, const State target) {
		delta.add(source, Interval{symbol}, target);
	}

	/// Converts @p nfa, merging runs of consecutive symbols with equal targets into one interval.
	static NfaIntv from_nfa(const nfa::Nfa& nfa);
	/**
	 * @brief The same automaton with one transition per symbol.
	 * @warning Expands every interval symbol by symbol: an interval over the whole symbol space gives four billion
	 *  transitions. Operations go through an @c AlphabetPartition instead.
	 */
	nfa::Nfa to_nfa() const;

	/// Is @p symbol a key of the epsilon interval?
	static bool is_epsilon(const Symbol symbol) { return symbol == EPSILON; }

	/**
	 * @brief Inserts @p word from @p source to @p target, creating the states inside the path.
	 * @param word The nonempty word; each symbol becomes a one-symbol interval.
	 * @return @p target.
	 * @throws std::invalid_argument If @p word is empty, in release builds.
	 */
	State insert_word(State source, const Word& word, State target);
	/// Inserts @p word from @p source to a new state, which is returned.
	/// @throws std::invalid_argument If @p word is empty, in release builds.
	State insert_word(State source, const Word& word);

	/// Unifies the initial states into a single new initial state, as @c mata::nfa::Nfa::unify_initial().
	NfaIntv& unify_initial(bool force_new_state = false) &;
	/// @copydoc unify_initial(bool) &
	NfaIntv unify_initial(bool force_new_state = false) && {
		unify_initial(force_new_state);
		return std::move(*this);
	}
	/// Unifies the final states into a single new final state, as @c mata::nfa::Nfa::unify_final().
	NfaIntv& unify_final(bool force_new_state = false) &;
	/// @copydoc unify_final(bool) &
	NfaIntv unify_final(bool force_new_state = false) && {
		unify_final(force_new_state);
		return std::move(*this);
	}

	/// Swaps final and non-final states in place.
	NfaIntv& swap_final_nonfinal() & {
		final.complement(num_of_states());
		return *this;
	}
	/// @copydoc swap_final_nonfinal() &
	NfaIntv swap_final_nonfinal() && {
		swap_final_nonfinal();
		return std::move(*this);
	}

	/**
	 * @brief Decodes the automaton from UTF-8, as @c mata::nfa::Nfa::decode_utf8().
	 * @throws std::invalid_argument If an ordinary (non-epsilon) symbol is above 255, so it is no byte.
	 */
	NfaIntv decode_utf8() const;

	/// The states reachable from @p source_states over transitions containing any of @p epsilons.
	StateSet mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons = {EPSILON}) const;
	/// @copydoc mk_epsilon_closure(const StateSet&, const std::vector<Symbol>&) const
	StateSet mk_epsilon_closure(
		const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
	) const;

	/**
	 * @brief Some shortest accepting run from @p state, as @c mata::nfa::Nfa::get_shortest_accepting_run_from_state().
	 *
	 * Each step reads the lowest symbol of the first interval leading closer to a final state.
	 * @throws std::invalid_argument If no final state can be reached from @p state.
	 */
	Run get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const;

	/// Removes the transitions over @p epsilon, as @c mata::nfa::Nfa::remove_epsilon(), and returns @c this.
	NfaIntv& remove_epsilon(Symbol epsilon = EPSILON) &;
	/// @copydoc remove_epsilon(Symbol) &
	NfaIntv remove_epsilon(Symbol epsilon = EPSILON) && {
		remove_epsilon(epsilon);
		return std::move(*this);
	}

	/// In-place concatenation with @p aut.
	NfaIntv& concatenate(const NfaIntv& aut) &;
	/// @copydoc concatenate(const NfaIntv&) &
	NfaIntv concatenate(const NfaIntv& aut) && {
		concatenate(aut);
		return std::move(*this);
	}
	/// In-place concatenation with @p aut, which is left empty.
	NfaIntv& concatenate(NfaIntv&& aut) &;
	/// @copydoc concatenate(NfaIntv&&) &
	NfaIntv concatenate(NfaIntv&& aut) && {
		concatenate(std::move(aut));
		return std::move(*this);
	}

	/// In-place nondeterministic union with @p nfa, without epsilon transitions: the states of @p nfa are appended.
	NfaIntv& unite_nondet_with(const NfaIntv& nfa) &;
	/// @copydoc unite_nondet_with(const NfaIntv&) &
	NfaIntv unite_nondet_with(const NfaIntv& nfa) && {
		unite_nondet_with(nfa);
		return std::move(*this);
	}
	/// In-place nondeterministic union with @p nfa, which is left empty.
	NfaIntv& unite_nondet_with(NfaIntv&& nfa) &;
	/// @copydoc unite_nondet_with(NfaIntv&&) &
	NfaIntv unite_nondet_with(NfaIntv&& nfa) && {
		unite_nondet_with(std::move(nfa));
		return std::move(*this);
	}

	/// The directed graph of the automaton: one transition over @p abstract_symbol from a state to each successor.
	NfaIntv get_one_letter_aut(Symbol abstract_symbol = 'x') const;
	/// The directed graph of the automaton: one transition over @p abstract_interval from a state to each successor.
	NfaIntv get_one_letter_aut(Interval abstract_interval) const;
	/// @copydoc get_one_letter_aut(Symbol) const
	void get_one_letter_aut(NfaIntv& result) const;

	/**
	 * @brief Prints the automaton in DOT format.
	 *
	 * An edge is labelled by the maximal intervals of symbols leading to its target. With @p use_intervals, they are
	 *  written as @c mata::nfa::Nfa::print_to_dot() writes intervals: @c a, @c a,b or @c [a-c]. Without it, every
	 *  interval of two or more symbols is written @c [a-b], so symbols are never enumerated.
	 * @param[in] decode_ascii_chars Whether to print printable ASCII symbols as characters.
	 * @param[in] use_intervals Whether to write two-symbol intervals as @c a,b, as @c mata::nfa::Nfa does.
	 * @param[in] max_label_length Maximum label length (-1 means no limit, 0 means no labels).
	 */
	std::string
		print_to_dot(bool decode_ascii_chars = false, bool use_intervals = false, int max_label_length = -1) const;
	/// @copydoc print_to_dot(bool, bool, int) const
	void print_to_dot(
		std::ostream& output, bool decode_ascii_chars = false, bool use_intervals = false, int max_label_length = -1
	) const;
	/// @copydoc print_to_dot(bool, bool, int) const
	void print_to_dot(
		const std::string& filename,
		bool decode_ascii_chars = false,
		bool use_intervals = false,
		int max_label_length = -1
	) const;

	/**
	 * @brief Prints the language as a regular expression, as @c mata::nfa::Nfa::print_to_regex() does.
	 *
	 * An interval is written as a character class @c [lo-hi]. A symbol is a Unicode scalar value.
	 * @throws std::invalid_argument If a symbol is larger than 0x10FFFF or a surrogate.
	 */
	std::string print_to_regex(nfa::RegexPrintMode mode = nfa::RegexPrintMode::Fast) const;
	/// @copydoc print_to_regex(nfa::RegexPrintMode) const
	void print_to_regex(std::ostream& output, nfa::RegexPrintMode mode = nfa::RegexPrintMode::Fast) const;
	/// @copydoc print_to_regex(nfa::RegexPrintMode) const
	void print_to_regex(const std::string& filename, nfa::RegexPrintMode mode = nfa::RegexPrintMode::Fast) const;

	/// The states reachable from @p states over @p symbol, with the epsilon closures of @p epsilon_closure_opt.
	StateSet post(
		const StateSet& states, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt = EpsilonClosureOpt::None
	) const;
	/// @copydoc post(const StateSet&, Symbol, EpsilonClosureOpt) const
	StateSet post(
		const StateSet& states, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
	) const;
	/// @copydoc post(const StateSet&, Symbol, EpsilonClosureOpt) const
	StateSet post(const State state, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
		return post(StateSet{state}, symbol, epsilon_closure_opt);
	}
	/// The targets of @p state over @p symbol, without epsilon closure.
	const Targets& post(State state, Symbol symbol) const;

	/// Is the language empty? A counter-example @p cex reads the lowest symbol of each interval on its path.
	bool is_lang_empty(Run* cex = nullptr) const { return Base::is_lang_empty(cex); }

	/// Has the automaton one initial state and one target per interval?
	bool is_deterministic() const;
	/// Is the automaton a minimal deterministic automaton of its language, as @c mata::nfa::Nfa::is_minimal()?
	bool is_minimal() const;
	/**
	 * @brief Has every reachable state a transition over every symbol of @p alphabet?
	 * @param[in] alphabet The symbols; empty means @c get_used_intervals().
	 * @throws std::runtime_error If a reachable transition reads a symbol outside @p alphabet.
	 */
	bool is_complete(std::span<const Interval> alphabet = {}) const;
	/// Is every SCC a simple loop? Every symbol of an interval counts as one transition, as in @c mata::nfa::Nfa.
	bool is_flat() const;

	/**
	 * @brief The symbols on the transitions as maximal sorted intervals.
	 *
	 * @c [EPSILON, EPSILON] is the last one when an epsilon transition exists; it is never joined with ordinary
	 *  symbols. Replaces @c mata::nfa::Nfa::fill_alphabet(), @c resolve_alphabet() and @c get_symbols_to_work_with().
	 */
	std::vector<Interval> get_used_intervals() const;

	/**
	 * @brief Is the language universal over @p alphabet (empty means @c get_used_intervals())?
	 *
	 * As @c mata::nfa::Nfa::is_universal(); @p cex gets a rejected word, each symbol the lowest of its interval.
	 */
	bool is_universal(
		std::span<const Interval> alphabet,
		Run* cex = nullptr,
		const ParameterMap& params = {{"algorithm", "antichains"}}
	) const;
	/// @copydoc is_universal(std::span<const Interval>, Run*, const ParameterMap&) const
	bool is_universal(std::span<const Interval> alphabet, const ParameterMap& params) const;

	/// Is the word of @p run (or, with @p match_prefix, a prefix of it) accepted?
	bool is_in_lang(const Run& run, bool use_epsilon = false, bool match_prefix = false) const;
	/// @copydoc is_in_lang(const Run&, bool, bool) const
	bool is_in_lang(const Word& word, const bool use_epsilon = false, const bool match_prefix = false) const {
		return is_in_lang(Run{.word = word, .path = {}}, use_epsilon, match_prefix);
	}
	/// The states reached by reading the word of @p run; empty when the word cannot be read.
	StateSet read_word(const Run& run, bool use_epsilon = false) const;
	/// @copydoc read_word(const Run&, bool) const
	StateSet read_word(const Word& word, const bool use_epsilon = false) const {
		return read_word(Run{.word = word, .path = {}}, use_epsilon);
	}
	/// The state a deterministic automaton reaches by reading the word of @p run, if it can be read.
	std::optional<State> read_word_det(const Run& run) const;
	/// @copydoc read_word_det(const Run&) const
	std::optional<State> read_word_det(const Word& word) const { return read_word_det(Run{.word = word, .path = {}}); }
	/// Is a prefix of the word of @p run accepted?
	bool is_in_lang_prefix(const Run& run, const bool use_epsilon = false) const {
		return is_in_lang(run, use_epsilon, true);
	}
	/// @copydoc is_in_lang_prefix(const Run&, bool) const
	bool is_in_lang_prefix(const Word& word, const bool use_epsilon = false) const {
		return is_in_lang_prefix(Run{.word = word, .path = {}}, use_epsilon);
	}

	/// A word along the path of @p run, each symbol the lowest one leading to the next state; false if none exists.
	std::pair<Run, bool> get_word_for_path(const Run& run) const;

	/**
	 * @brief The accepted words of length at most @p max_length, as words of intervals.
	 *
	 * The intervals are the elementary intervals of the automaton's own @c AlphabetPartition, so a word of intervals
	 *  stands for every word of symbols picking one symbol from each interval, and each accepted word of symbols
	 *  belongs to exactly one word of intervals. Symbols are never enumerated.
	 */
	std::set<std::vector<Interval>> get_words(size_t max_length) const;
#if MATA_HAS_GENERATOR_SUPPORT
	/// The words of @c get_words(), lazily in shortlex order, as @c mata::nfa::Nfa::get_words_lazy().
	///  The generator owns what it needs, so the automaton may change or go before the last word.
	std::generator<std::vector<Interval>> get_words_lazy(std::optional<size_t> max_length = std::nullopt) const;
#endif

	/// Some accepted word, without the symbols at or above @p first_epsilon, as @c mata::nfa::Nfa::get_word().
	std::optional<Word> get_word(std::optional<Symbol> first_epsilon = EPSILON) const;
	/// Some accepted word with the fewest symbols below @p first_epsilon, as @c mata::nfa::Nfa::get_shortest_word().
	std::optional<Word> get_shortest_word(std::optional<Symbol> first_epsilon = EPSILON) const;
	/**
	 * @brief Some word over @p alphabet (empty means @c get_used_intervals()) that is not accepted.
	 * @pre The automaton has no epsilon transitions.
	 */
	std::optional<Word> get_word_from_complement(std::span<const Interval> alphabet = {}) const;

	/**
	 * @brief Adds a transition to @p sink_state over every symbol of @p alphabet a state has no transition over.
	 *
	 * As @c mata::nfa::Nfa::make_complete(): the sink (a new state by default) gets loops over @p alphabet when
	 *  some transition to it was added.
	 * @param[in] alphabet The symbols; empty means @c get_used_intervals().
	 * @return Whether a transition was added.
	 */
	bool make_complete(std::span<const Interval> alphabet = {}, std::optional<State> sink_state = std::nullopt);

	/**
	 * @brief Complements a deterministic automaton in place: completes it over @p alphabet and swaps final states.
	 * @param[in] alphabet The symbols; empty means @c get_used_intervals().
	 * @pre The automaton is deterministic.
	 */
	NfaIntv& complement_deterministic(
		std::span<const Interval> alphabet = {}, std::optional<State> sink_state = std::nullopt
	) &;
	/// @copydoc complement_deterministic(std::span<const Interval>, std::optional<State>) &
	NfaIntv complement_deterministic(
		std::span<const Interval> alphabet = {}, std::optional<State> sink_state = std::nullopt
	) && {
		complement_deterministic(alphabet, sink_state);
		return std::move(*this);
	}
};

/**
 * @brief The coarsest partition of the symbol space that respects a set of intervals: every interval is a union of
 *  its elementary intervals. Elementary intervals are numbered in order, so the numbering keeps the order of symbols.
 *
 * The epsilon interval @c [EPSILON, EPSILON] is always elementary and is numbered @c EPSILON, so the epsilon handling
 *  of @c mata::nfa algorithms carries over. Every other elementary interval gets a number below the number of
 *  elementary intervals.
 */
class AlphabetPartition {
  public:
	AlphabetPartition() = default;
	/**
	 * @brief The partition respecting the intervals of @p automata and @p intervals.
	 * @throws std::invalid_argument For an interval with @c lo > @c hi or one joining ordinary symbols and @c EPSILON.
	 */
	explicit AlphabetPartition(
		std::initializer_list<std::reference_wrapper<const NfaIntv>> automata, std::span<const Interval> intervals = {}
	);
	explicit AlphabetPartition(std::span<const NfaIntv* const> automata, std::span<const Interval> intervals = {});

	/// The number of elementary intervals, including the epsilon one.
	size_t size() const { return starts_.size(); }
	/// The numbers of the first and last elementary interval inside @p interval.
	/// @throws std::invalid_argument If @p interval joins ordinary symbols and @c EPSILON.
	std::pair<Symbol, Symbol> numbers(Interval interval) const;
	/// The number of the elementary interval holding @p symbol.
	Symbol number(Symbol symbol) const;
	/// The elementary interval numbered @p number.
	/// @throws std::out_of_range If there is none.
	Interval interval(Symbol number) const;
	/// A symbol of the elementary interval numbered @p number: its lowest one.
	Symbol representative(const Symbol number) const { return interval(number).lo; }

	/// @p aut with every interval replaced by the numbers of its elementary intervals.
	nfa::Nfa to_nfa(const NfaIntv& aut) const;
	/// @p nfa over numbers, with every number replaced by its elementary interval and touching intervals merged.
	/// @throws std::out_of_range If there is no elementary interval for a number.
	NfaIntv from_nfa(const nfa::Nfa& nfa) const;
	/// @p intervals as the ordered set of the numbers of their elementary intervals.
	utils::OrdVector<Symbol> to_symbols(std::span<const Interval> intervals) const;
	/// @p word over numbers as a word over symbols, each number replaced by its representative.
	Word to_word(const Word& word) const;

  private:
	/// Makes this the partition respecting the intervals of @p automata and @p intervals.
	void respect(std::span<const AutomatonBase<Delta>* const> automata, std::span<const Interval> intervals);

	/// The lowest symbol of each elementary interval, ascending; the last is EPSILON.
	std::vector<Symbol> starts_{0, EPSILON};
};

/**
 * @name Operations
 * The operations of @c mata::nfa on interval automata. The products (@c product(), @c intersection(),
 *  @c is_intersection_empty()), antichain inclusion and equivalence, symbol-blind operations, classical
 *  determinization and universality run on the intervals. The other operations build one @c AlphabetPartition of
 *  their operands and symbol arguments, run the @c mata::nfa operation of the same name on the numbered automata, and
 *  map the result back. An
 *  empty alphabet span stands for the intervals used by the operands. Output words hold the lowest symbol of each
 *  elementary interval, or overlap, they read.
 */
///@{

/// Nondeterministic union: unites the initial and the final states. See @c mata::nfa::union_nondet().
NfaIntv union_nondet(const NfaIntv& lhs, const NfaIntv& rhs);
/// Nondeterministic union consuming @p lhs, which is left empty. See @c mata::nfa::union_nondet().
NfaIntv union_nondet(NfaIntv&& lhs, const NfaIntv& rhs);
/// Nondeterministic union consuming both operands, which are left empty. See @c mata::nfa::union_nondet().
NfaIntv union_nondet(NfaIntv&& lhs, NfaIntv&& rhs);

/**
 * @brief Union of two complete deterministic automata by a product with OR condition on the final states.
 * @throw std::invalid_argument when an operand is not deterministic or not complete over its used intervals, or when
 *  both have final states and their transitions read different symbols.
 */
NfaIntv union_det_complete(const NfaIntv& lhs, const NfaIntv& rhs);

/**
 * @brief Product of @p lhs and @p rhs with @p final_condition on the final states. See @c mata::nfa::product().
 * @param first_epsilon Symbols from @p first_epsilon up move one side only.
 * @param[out] prod_map Pairs of original states mapped to product states, when not null.
 */
NfaIntv product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	ProductFinalStateCondition final_condition = ProductFinalStateCondition::And,
	Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* prod_map = nullptr
);

/**
 * @brief Lazily constructed automaton of the language @p nfa_included minus @p nfa_excluded.
 *  See @c mata::nfa::lang_difference().
 *
 * @p macrostate_discover receives the operands, the two state sets of a new macrostate, the macrostate and the
 *  difference automaton built so far; returning @c false stops the construction. The partial automaton is mapped
 *  back to intervals on every call.
 */
NfaIntv lang_difference(
	const NfaIntv& nfa_included,
	const NfaIntv& nfa_excluded,
	std::optional<
		std::function<bool(const NfaIntv&, const NfaIntv&, const StateSet&, const StateSet&, State, const NfaIntv&)>>
		macrostate_discover = std::nullopt
);

/// Intersection preserving one-sided epsilon moves over symbols from @p first_epsilon up. See @c product().
NfaIntv intersection(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* prod_map = nullptr
);

/**
 * @brief Is the intersection of the languages of @p lhs and @p rhs empty? See @c mata::nfa::is_intersection_empty().
 * @param[out] witness When not null and the intersection is nonempty, a run accepted by both.
 */
bool is_intersection_empty(
	const NfaIntv& lhs, const NfaIntv& rhs, Run* witness = nullptr, Symbol first_epsilon = EPSILON
);

/// Left quotient of the language of @p nfa by the language of @p prefixes. See @c mata::nfa::left_quotient().
NfaIntv left_quotient(const NfaIntv& nfa, const NfaIntv& prefixes, Symbol first_epsilon = EPSILON);
/// Left quotient consuming @p nfa, which is left empty.
NfaIntv left_quotient(NfaIntv&& nfa, const NfaIntv& prefixes, Symbol first_epsilon = EPSILON);
/// Right quotient of the language of @p nfa by the language of @p suffixes. See @c mata::nfa::right_quotient().
NfaIntv right_quotient(const NfaIntv& nfa, const NfaIntv& suffixes, Symbol first_epsilon = EPSILON);
/// Right quotient consuming @p nfa, which is left empty.
NfaIntv right_quotient(NfaIntv&& nfa, const NfaIntv& suffixes, Symbol first_epsilon = EPSILON);

/**
 * @brief Concatenation of @p lhs and @p rhs, over an epsilon transition when @p use_epsilon.
 *  See @c mata::nfa::concatenate().
 * @param[out] lhs_state_renaming Map of @p lhs states to result states, filled when not null.
 * @param[out] rhs_state_renaming Map of @p rhs states to result states, filled when not null.
 */
NfaIntv concatenate(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);
/// Concatenation consuming @p lhs, which is left empty.
NfaIntv concatenate(
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);
/// Concatenation consuming both operands, which are left empty.
NfaIntv concatenate(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// The automaton of L^@p power for the language L of @p nfa_to_concatenate.
NfaIntv concatenate_nth_power(NfaIntv nfa_to_concatenate, unsigned power);

/**
 * @brief Complement of @p aut over the symbols of @p alphabet. See @c mata::nfa::complement().
 *
 * Transitions outside of @p alphabet are dropped. An empty @p alphabet stands for the ordinary (non-epsilon)
 *  intervals used by @p aut.
 */
NfaIntv complement(
	const NfaIntv& aut, std::span<const Interval> alphabet, const ParameterMap& params = {{"algorithm", "classical"}}
);
/// Complement consuming @p aut, which is left empty.
NfaIntv complement(
	NfaIntv&& aut, std::span<const Interval> alphabet, const ParameterMap& params = {{"algorithm", "classical"}}
);

/// Minimal deterministic automaton of the language of @p aut. See @c mata::nfa::minimize().
NfaIntv minimize(const NfaIntv& aut, const ParameterMap& params = {{"algorithm", "auto"}});

/// Over-approximation merging states with equal languages up to @p length. See @c mata::nfa::collapse_by_length().
NfaIntv collapse_by_length(
	const NfaIntv& aut, size_t length, const ParameterMap& params = {{"languages", "words"}, {"direction", "forward"}}
);

/// Over-approximation by the states of @p predicates. See @c mata::nfa::collapse_by_predicates().
NfaIntv collapse_by_predicates(
	const NfaIntv& aut,
	std::initializer_list<NfaIntv> predicates,
	const ParameterMap& params = {{"granularity", "states"}, {"direction", "forward"}}
);
/// Over-approximation by the states of @p predicates. See @c mata::nfa::collapse_by_predicates().
NfaIntv collapse_by_predicates(
	const NfaIntv& aut,
	const std::vector<NfaIntv>& predicates,
	const ParameterMap& params = {{"granularity", "states"}, {"direction", "forward"}}
);
/**
 * @brief Over-approximation by the states of @p predicates. See @c mata::nfa::collapse_by_predicates().
 * @throw std::invalid_argument when a predicate is null.
 */
NfaIntv collapse_by_predicates(
	const NfaIntv& aut,
	std::span<const NfaIntv* const> predicates,
	const ParameterMap& params = {{"granularity", "states"}, {"direction", "forward"}}
);

/**
 * @brief Subset construction. See @c mata::nfa::determinize().
 * @param[out] subset_map Macrostates of @p aut mapped to result states, when not null.
 * @param macrostate_discover Called with the result built so far, a new result state and its macrostate; returning
 *  @c false stops the construction. The classical construction runs then.
 * @param restrict_to_symbols When not null, only transitions over these intervals are kept.
 */
NfaIntv determinize(
	const NfaIntv& aut,
	SubsetMap* subset_map = nullptr,
	std::optional<std::function<bool(const NfaIntv&, State, const StateSet&)>> macrostate_discover = std::nullopt,
	const std::vector<Interval>* restrict_to_symbols = nullptr,
	const ParameterMap& params = {{"algorithm", "four_russians"}}
);

/// Subset construction selected by @p params.
inline NfaIntv determinize(const NfaIntv& aut, const ParameterMap& params) {
	return determinize(aut, nullptr, std::nullopt, nullptr, params);
}

/// @p aut if it is deterministic, its determinization otherwise.
NfaIntv as_dfa(const NfaIntv& aut);
/// @p aut if it is deterministic, its determinization otherwise; consumes @p aut.
NfaIntv as_dfa(NfaIntv&& aut);

/**
 * @brief Reduces the number of states of @p aut, keeping its language. See @c mata::nfa::reduce().
 * @param[out] state_renaming Original states mapped to result states, when not null.
 */
NfaIntv reduce(
	const NfaIntv& aut,
	StateRenaming* state_renaming = nullptr,
	const ParameterMap& params = {{"algorithm", "simulation"}, {"type", "after"}, {"direction", "forward"}}
);

/**
 * @brief Is the language of @p smaller included in the language of @p bigger? See @c mata::nfa::is_included().
 * @param[out] cex When not null and the inclusion fails, a run of @p smaller rejected by @p bigger.
 */
bool is_included(
	const NfaIntv& smaller,
	const NfaIntv& bigger,
	Run* cex,
	std::span<const Interval> alphabet = {},
	const ParameterMap& params = {{"algorithm", "antichains"}}
);

/// Is the language of @p smaller included in the language of @p bigger?
inline bool is_included(
	const NfaIntv& smaller,
	const NfaIntv& bigger,
	const std::span<const Interval> alphabet = {},
	const ParameterMap& params = {{"algorithm", "antichains"}}
) {
	return is_included(smaller, bigger, nullptr, alphabet, params);
}

/**
 * @brief Are the languages of @p lhs and @p rhs equal? See @c mata::nfa::are_equivalent().
 * @param[out] cex When not null and the languages differ, a run in exactly one of them.
 */
bool are_equivalent(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	std::span<const Interval> alphabet,
	const ParameterMap& params = {{"algorithm", "antichains"}},
	Run* cex = nullptr
);
/// Are the languages of @p lhs and @p rhs equal, over the intervals they use?
bool are_equivalent(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const ParameterMap& params = {{"algorithm", "antichains"}},
	Run* cex = nullptr
);

/// The automaton with every transition reversed and the initial and final states swapped.
NfaIntv revert(const NfaIntv& aut);

/// @p aut without the transitions over @p epsilon, which are replaced by their closure.
NfaIntv remove_epsilon(const NfaIntv& aut, Symbol epsilon = EPSILON);

/// @p aut with one order of every block of adjacent markers kept, as @c mata::nfa::order_adjacent_markers(); a marker
///  may also lie inside an interval.
NfaIntv order_adjacent_markers(const NfaIntv& aut, const std::vector<Symbol>& markers);

/// A word of @p nfa_included not in @p nfa_excluded, if any.
std::optional<Word> get_word_from_lang_difference(const NfaIntv& nfa_included, const NfaIntv& nfa_excluded);

/**
 * @brief Copy of @p nfa without the states that are not reachable from @p initial_states or cannot reach
 *  @p final_states (by default those of @p nfa). See @c mata::nfa::trim().
 * @param[out] state_renaming Kept states mapped to result states, when not null.
 */
NfaIntv trim(
	const NfaIntv& nfa,
	StateRenaming* state_renaming = nullptr,
	std::optional<std::reference_wrapper<const utils::SparseSet<State>>> initial_states = std::nullopt,
	std::optional<std::reference_wrapper<const utils::SparseSet<State>>> final_states = std::nullopt
);

/// Prints @p nfa in the .mata format, as @c print_to_mata() does.
std::ostream& operator<<(std::ostream& os, const NfaIntv& nfa);

///@}

} // namespace mata::nfaintv

#endif // MATA_NFAINTV_NFAINTV_HH
