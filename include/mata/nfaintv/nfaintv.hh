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
#include <span>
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
	 */
	State insert_word(State source, const Word& word, State target);
	/// Inserts @p word from @p source to a new state, which is returned.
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
	 */
	Run get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const;

	/// Removes the transitions over @p epsilon, as @c mata::nfa::Nfa::remove_epsilon().
	void remove_epsilon(Symbol epsilon = EPSILON);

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
	AlphabetPartition() { finish(); }
	/// The partition respecting the intervals of @p automata and @p intervals.
	explicit AlphabetPartition(
		std::initializer_list<std::reference_wrapper<const NfaIntv>> automata, std::span<const Interval> intervals = {}
	);
	explicit AlphabetPartition(std::span<const NfaIntv* const> automata, std::span<const Interval> intervals = {});

	/// The number of elementary intervals, including the epsilon one.
	size_t size() const { return starts_.size(); }
	/// The numbers of the first and last elementary interval inside @p interval.
	std::pair<Symbol, Symbol> numbers(Interval interval) const;
	/// The number of the elementary interval holding @p symbol.
	Symbol number(Symbol symbol) const;
	/// The elementary interval numbered @p number.
	Interval interval(Symbol number) const;
	/// A symbol of the elementary interval numbered @p number: its lowest one.
	Symbol representative(const Symbol number) const { return interval(number).lo; }

	/// @p aut with every interval replaced by the numbers of its elementary intervals.
	nfa::Nfa to_nfa(const NfaIntv& aut) const;
	/// @p nfa over numbers, with every number replaced by its elementary interval and touching intervals merged.
	NfaIntv from_nfa(const nfa::Nfa& nfa) const;
	/// @p intervals as the ordered set of the numbers of their elementary intervals.
	utils::OrdVector<Symbol> to_symbols(std::span<const Interval> intervals) const;
	/// @p word over numbers as a word over symbols, each number replaced by its representative.
	Word to_word(const Word& word) const;

  private:
	void cut(Interval interval);
	void finish();

	std::vector<Symbol> starts_{}; ///< The lowest symbol of each elementary interval, ascending; the last is EPSILON.
};

} // namespace mata::nfaintv

namespace mata {
extern template class AutomatonBase<nfaintv::Delta>;
} // namespace mata

#endif // MATA_NFAINTV_NFAINTV_HH
