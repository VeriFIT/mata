/** @file
 * @brief Nondeterministic finite transducers whose per-level transitions are labelled by symbol intervals.
 */

#ifndef MATA_NFTINTV_NFTINTV_HH
#define MATA_NFTINTV_NFTINTV_HH

#include "mata/core/automaton.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/delta.hh"
#include "mata/nftintv/types.hh"

#include <cstddef>
#include <utility>

namespace mata::nftintv {

/// An NFT with interval labels and @c JumpMode::RepeatSymbol jumps.
class NftIntv : public AutomatonBase<nfaintv::Delta> {
  public:
	using Base = AutomatonBase<Delta>;
	using Run = nftintv::Run;

	/** Vector of levels giving each state a level in `0 .. levels.num_of_levels - 1`. */
	Levels levels{};

	explicit NftIntv(
		Delta delta = {},
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {},
		Levels levels = {}
	);
	explicit NftIntv(
		size_t num_of_states,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {},
		Levels levels = {}
	);

	static NftIntv with_levels(
		Levels levels,
		size_t num_of_states = 0,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return NftIntv{num_of_states, std::move(initial_states), std::move(final_states), std::move(levels)};
	}
	static NftIntv with_levels(
		Levels levels,
		Delta delta,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return NftIntv{std::move(delta), std::move(initial_states), std::move(final_states), std::move(levels)};
	}
	static NftIntv with_levels(
		size_t num_of_levels,
		size_t num_of_states = 0,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return with_levels(Levels{num_of_levels}, num_of_states, std::move(initial_states), std::move(final_states));
	}
	static NftIntv with_levels(
		size_t num_of_levels,
		Delta delta,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return with_levels(Levels{num_of_levels}, std::move(delta), std::move(initial_states), std::move(final_states));
	}

	/// Builds an interval NFT from @p aut by attaching @p levels to its states.
	static NftIntv from_nfa(const nfa::Nfa& aut, Levels levels);
	/// Builds an interval NFT with every state at @p default_level.
	static NftIntv from_nfa(const nfa::Nfa& aut, size_t num_of_levels = 1, Level default_level = DEFAULT_LEVEL);

	/// Adds a fresh state at the default level and returns it.
	State add_state();
	/// Adds @p state if absent, preserving the level of an existing state, and returns it.
	State add_state(State state);
	/// Adds a fresh state at @p level and returns it.
	State add_state_with_level(Level level);
	/// Adds @p state at @p level and returns it.
	State add_state_with_level(State state, Level level);
	size_t num_of_states_with_level(Level level) const { return levels.count(level); }

	/**
	 * @brief Adds `source -[lo,hi]-> target`, allocating the states when necessary.
	 *
	 * As in @c nft::Nft, the target level must be zero or above the source level. In particular, an edge between two
	 * level-zero states is a @c JumpMode::RepeatSymbol jump, not an independent product of per-level intervals.
	 */
	void add_transition(State source, Interval interval, State target);
	void add_transition(State source, Symbol symbol, State target) { add_transition(source, Interval{symbol}, target); }

	/// Converts @p nft, merging touching symbols with equal source and targets into maximal intervals.
	static NftIntv from_nft(const nft::Nft& nft);
	/**
	 * @brief Converts to an ordinary NFT with exactly the same states, levels and initial and final states.
	 *
	 * Every interval is widened one symbol at a time, and every resulting edge remains a jump. Consequently a jump
	 * `[a,b]` repeats each selected symbol on all its levels; it does not create independent per-level choices.
	 * This conversion is intended for operations that introduce intermediate states between levels and for tests on
	 * small symbol sets. Widening a large interval can take enormous time and space.
	 */
	nft::Nft to_nft() const;

	/// The targets of @p state over @p symbol, treating the edge as an NFA edge and ignoring levels.
	const Targets& post(State state, Symbol symbol) const;

	/// Inserts @p word from @p source to @p target, creating inner states and assigning their levels as @c nft::Nft
	/// does.
	State insert_word(State source, const Word& word, State target);
	/// Inserts @p word from @p source to a new state at the source level.
	State insert_word(State source, const Word& word);

	/// Adds one concrete symbol per level from @p source to @p target.
	State add_transition_by_levels(State source, const std::vector<Symbol>& symbols, State target);
	/// Adds one concrete symbol per level from @p source to a new target.
	State add_transition_by_levels(State source, const std::vector<Symbol>& symbols);
	/// Adds one interval per level. Choices on separate single-level edges are independent.
	State add_transition_by_levels(State source, std::span<const Interval> intervals, State target);
	/// @copydoc add_transition_by_levels(State, std::span<const Interval>, State)
	State add_transition_by_levels(State source, std::span<const Interval> intervals);
	/**
	 * @brief Concrete per-level replacement for @c nft::Nft::add_transition() with a symbol name and alphabet.
	 *
	 * String-name transitions belong to the ordinary-alphabet layer, which interval labels replace. Each element labels
	 * one level directly, without name translation; separate edges do not copy a symbol.
	 */
	void add_transition(State source, std::span<const Interval> intervals, State target) {
		add_transition_by_levels(source, intervals, target);
	}

	/// Adds a transition spanning @p length levels. RepeatSymbol keeps one jump and its copies correlated.
	State add_transition_with_length(
		State source, Interval interval, size_t length, JumpMode jump_mode = JumpMode::RepeatSymbol
	);
	State add_transition_with_length(
		State source, Symbol symbol, size_t length, JumpMode jump_mode = JumpMode::RepeatSymbol
	) {
		return add_transition_with_length(source, Interval{symbol}, length, jump_mode);
	}
	/// Adds a transition to @p target, retaining correlation when RepeatSymbol represents it by one jump.
	void add_transition_with_target(
		State source, Interval interval, State target, JumpMode jump_mode = JumpMode::RepeatSymbol
	) {
		add_transition_with_same_level_targets(source, interval, StateSet{target}, jump_mode);
	}
	void add_transition_with_target(
		State source, Symbol symbol, State target, JumpMode jump_mode = JumpMode::RepeatSymbol
	) {
		add_transition_with_target(source, Interval{symbol}, target, jump_mode);
	}
	/// Adds a transition to same-level @p targets. RepeatSymbol retains the interval jump and its correlated copies.
	void add_transition_with_same_level_targets(
		State source, Interval interval, const StateSet& targets, JumpMode jump_mode = JumpMode::RepeatSymbol
	);
	void add_transition_with_same_level_targets(
		State source, Symbol symbol, const StateSet& targets, JumpMode jump_mode = JumpMode::RepeatSymbol
	) {
		add_transition_with_same_level_targets(source, Interval{symbol}, targets, jump_mode);
	}

	/// Inserts interleaved, EPSILON-padded concrete words, one per level, as @c nft::Nft does.
	State insert_word_by_levels(State source, const std::vector<Word>& word_parts_on_levels, State target);
	/// @copydoc insert_word_by_levels(State, const std::vector<Word>&, State)
	State insert_word_by_levels(State source, const std::vector<Word>& word_parts_on_levels);

	/**
	 * @brief Inserts identity over @p interval.
	 *
	 * A RepeatSymbol jump at level zero represents `(x,x,...,x)` for one shared `x` in the interval, not independent
	 * per-level choices. Other modes use an explicit path, whose separate interval choices are independent.
	 */
	NftIntv& insert_identity(State state, Interval interval, JumpMode jump_mode = JumpMode::RepeatSymbol);
	NftIntv& insert_identity(State state, Symbol symbol, JumpMode jump_mode = JumpMode::RepeatSymbol) {
		return insert_identity(state, Interval{symbol}, jump_mode);
	}
	/// Inserts identity for each interval; an empty span means the intervals used at the state's level.
	NftIntv& insert_identity(
		State state, std::span<const Interval> intervals = {}, JumpMode jump_mode = JumpMode::RepeatSymbol
	);

	bool contains_jump_transitions() const;

	/// Unifies initial states into one new state on level 0, merging their interval posts.
	NftIntv& unify_initial(bool force_new_state = false) &;
	NftIntv unify_initial(bool force_new_state = false) && {
		unify_initial(force_new_state);
		return std::move(*this);
	}
	/// Unifies final states into one new state on level 0, redirecting their incoming interval transitions.
	NftIntv& unify_final(bool force_new_state = false) &;
	NftIntv unify_final(bool force_new_state = false) && {
		unify_final(force_new_state);
		return std::move(*this);
	}

	/// A shortest counterexample uses the lowest symbol of each selected edge interval and repeats it across jumps.
	bool is_lang_empty(Run* cex = nullptr) const { return Base::is_lang_empty(cex); }
	/// Checks determinism on the interval entries directly, including DONT_CARE overlap.
	bool is_deterministic() const;
	/**
	 * @brief Checks completeness over @p alphabet; empty means the union of all used intervals.
	 *
	 * The interval entries must cover every symbol in @p symbols; DONT_CARE covers non-epsilon input and EPSILON only
	 *  matches itself. Ordinary transitions outside the alphabet cause @c std::runtime_error.
	 */
	bool is_complete(std::span<const Interval> alphabet = {}) const;
	static bool is_epsilon(Symbol symbol) { return symbol == EPSILON; }

	/// Uses exact widening; a counterexample contains the concrete symbols chosen by @c nft::Nft::is_universal().
	bool is_universal(
		std::span<const Interval> alphabet,
		Run* cex = nullptr,
		const ParameterMap& params = {{"algorithm", "antichains"}}
	) const;
	bool is_universal(std::span<const Interval> alphabet, const ParameterMap& params) const {
		return is_universal(alphabet, nullptr, params);
	}

	/// The native interval-post epsilon closure. An empty @p epsilons selects no epsilon symbols.
	StateSet mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons = {EPSILON}) const;
	StateSet mk_epsilon_closure(
		const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
	) const;

	/// Removes safe epsilon runs by the native interval-post analog of @c nft::Nft::remove_epsilon(), returning @c
	/// this.
	NftIntv& remove_epsilon(Symbol epsilon = EPSILON) &;
	/// @copydoc remove_epsilon(Symbol) &
	NftIntv remove_epsilon(Symbol epsilon = EPSILON) && {
		remove_epsilon(epsilon);
		return std::move(*this);
	}

	/// Concatenates interval posts directly. Both operands must have the same number of levels.
	NftIntv& concatenate(const NftIntv& aut) &;
	NftIntv concatenate(const NftIntv& aut) && {
		concatenate(aut);
		return std::move(*this);
	}
	/// Converts both operands first, then leaves @p aut valid and empty with its number of levels.
	NftIntv& concatenate(NftIntv&& aut) &;
	NftIntv concatenate(NftIntv&& aut) && {
		concatenate(std::move(aut));
		return std::move(*this);
	}

	/// Structural nondeterministic union; no symbol expansion is needed.
	NftIntv& unite_nondet_with(const NftIntv& aut) &;
	NftIntv unite_nondet_with(const NftIntv& aut) && {
		unite_nondet_with(aut);
		return std::move(*this);
	}
	NftIntv& unite_nondet_with(NftIntv&& aut) &;
	NftIntv unite_nondet_with(NftIntv&& aut) && {
		unite_nondet_with(std::move(aut));
		return std::move(*this);
	}

	/// Keeps levels and all edges from @p levels_to_keep, replacing other non-epsilon labels by @p abstract_symbol.
	NftIntv get_one_letter_aut(const std::set<Level>& levels_to_keep = {}, Symbol abstract_symbol = 'x') const;
	/// Keeps levels and all edges from @p levels_to_keep, replacing other non-epsilon labels by @p abstract_interval.
	NftIntv get_one_letter_aut(const std::set<Level>& levels_to_keep, Interval abstract_interval) const;
	void get_one_letter_aut(NftIntv& result) const { result = get_one_letter_aut(); }

	/**
	 * @brief Unwinds jumps by exact symbol-wise widening.
	 *
	 * This operation, unlike elementary-interval queries, intentionally iterates every symbol of every label because
	 * it creates per-level chains and must preserve the correlated-copy semantics of the existing NFT algorithm.
	 */
	void unwind_jumps_inplace(
		const utils::OrdVector<Symbol>& dont_care_symbol_replacements = {DONT_CARE},
		JumpMode jump_mode = JumpMode::RepeatSymbol
	);
	NftIntv unwind_jumps(
		const utils::OrdVector<Symbol>& dont_care_symbol_replacements = {DONT_CARE},
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;
	void unwind_jumps(
		NftIntv& result,
		const utils::OrdVector<Symbol>& dont_care_symbol_replacements = {DONT_CARE},
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;

	/// Prints native interval labels and state levels, without widening.
	std::string
		print_to_dot(bool decode_ascii_chars = false, bool use_intervals = false, int max_label_length = -1) const;
	void print_to_dot(
		std::ostream& output, bool decode_ascii_chars = false, bool use_intervals = false, int max_label_length = -1
	) const;
	void print_to_dot(
		const std::string& filename,
		bool decode_ascii_chars = false,
		bool use_intervals = false,
		int max_label_length = -1
	) const;

	/// NFA-style post over one concrete symbol, found by interval lookups, with level-blind epsilon closures.
	StateSet post(
		const StateSet& states, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt = EpsilonClosureOpt::None
	) const;
	StateSet post(
		const StateSet& states, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
	) const;
	StateSet post(State state, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt) const {
		return post(StateSet{state}, symbol, epsilon_closure_opt);
	}
	StateSet post(State state, Symbol symbol, EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace) const {
		return post(StateSet{state}, symbol, epsilon_closure_opt, workspace);
	}

	/// Reads @p symbol only at @p symbol_level, following interval jumps by @p jump_mode. Returns zero-level states.
	StateSet post(
		const StateSet& states,
		Symbol symbol,
		Level symbol_level,
		EpsilonClosureOpt epsilon_closure_opt = EpsilonClosureOpt::None,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;
	StateSet post(
		State state,
		Symbol symbol,
		Level symbol_level,
		EpsilonClosureOpt epsilon_closure_opt = EpsilonClosureOpt::None,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const {
		return post(StateSet{state}, symbol, symbol_level, epsilon_closure_opt, jump_mode);
	}

	/// General multiword post; callbacks and visited zero-level states pass through unchanged.
	StateSet post(
		const StateSet& states,
		const std::vector<Word>& level_words,
		const BoolVector& use_level,
		StateSet* visited_zero_level_states = nullptr,
		bool epsilon_closure_after = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol,
		const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config = {}
	) const;
	StateSet post(
		const StateSet& states,
		const std::vector<Word>& level_words,
		StateSet* visited_zero_level_states = nullptr,
		bool epsilon_closure_after = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol,
		const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config = {}
	) const {
		return post(
			states, level_words, BoolVector(level_words.size(), true), visited_zero_level_states, epsilon_closure_after,
			jump_mode, is_early_exit_config
		);
	}
	StateSet post(
		State state,
		const std::vector<Word>& level_words,
		StateSet* visited_zero_level_states = nullptr,
		bool epsilon_closure_after = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const {
		return post(
			StateSet{state}, level_words, BoolVector(level_words.size(), true), visited_zero_level_states,
			epsilon_closure_after, jump_mode
		);
	}
	StateSet post(
		const StateSet& states,
		const std::vector<Word>& level_words,
		const std::vector<Level>& word_levels,
		StateSet* visited_zero_level_states = nullptr,
		bool epsilon_closure_after = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;
	StateSet post(
		State state,
		const std::vector<Word>& level_words,
		const std::vector<Level>& word_levels,
		StateSet* visited_zero_level_states = nullptr,
		bool epsilon_closure_after = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const {
		return post(
			StateSet{state}, level_words, word_levels, visited_zero_level_states, epsilon_closure_after, jump_mode
		);
	}

	/// Membership and prefix membership through native interval posts; the inherited epsilon-cycle warning applies.
	bool is_in_lang(
		const Run& run,
		bool match_prefix = false,
		JumpMode jump_mode = JumpMode::RepeatSymbol,
		bool has_epsilon_cycles = true
	) const;
	bool is_in_lang(
		const Word& word,
		bool match_prefix = false,
		JumpMode jump_mode = JumpMode::RepeatSymbol,
		bool has_epsilon_cycles = true
	) const {
		return is_in_lang(Run{word, {}}, match_prefix, jump_mode, has_epsilon_cycles);
	}
	bool is_in_lang_prefix(
		const Run& run, JumpMode jump_mode = JumpMode::RepeatSymbol, bool has_epsilon_cycles = true
	) const {
		return is_in_lang(run, true, jump_mode, has_epsilon_cycles);
	}
	bool is_in_lang_prefix(
		const Word& word, JumpMode jump_mode = JumpMode::RepeatSymbol, bool has_epsilon_cycles = true
	) const {
		return is_in_lang_prefix(Run{word, {}}, jump_mode, has_epsilon_cycles);
	}
	bool is_in_lang_by_levels(
		const std::vector<Word>& level_words,
		bool match_prefix = false,
		JumpMode jump_mode = JumpMode::RepeatSymbol,
		bool has_epsilon_cycles = true
	) const;
	bool is_in_lang_prefix_by_levels(
		const std::vector<Word>& level_words,
		JumpMode jump_mode = JumpMode::RepeatSymbol,
		bool has_epsilon_cycles = true
	) const {
		return is_in_lang_by_levels(level_words, true, jump_mode, has_epsilon_cycles);
	}

	/// Uses the lowest symbol of each selected edge and repeats it for every level crossed by a jump.
	std::pair<Run, bool> get_word_for_path(const Run& run) const;
	StateSet read_word(const Run& run, JumpMode jump_mode = JumpMode::RepeatSymbol) const;
	StateSet read_word(const Word& word, JumpMode jump_mode = JumpMode::RepeatSymbol) const {
		return read_word(Run{word, {}}, jump_mode);
	}
	StateSet
		read_word_by_levels(const std::vector<Word>& level_words, JumpMode jump_mode = JumpMode::RepeatSymbol) const;

	/// Splits an interleaved concrete word into one word per level, without symbol conversion.
	std::vector<Word> mk_level_word_from_word(const Word& word) const;
	/// Concatenates level words exactly as @c nft::Nft::mk_word_from_level_word() does.
	Word mk_word_from_level_word(const std::vector<Word>& level_words) const;

	/**
	 * @brief Accepted words as flat interleaved words of elementary intervals, in @c nft::Nft::get_words() order.
	 *
	 * Symbols are never enumerated: elementary intervals label a numbered copy of the NFT, with EPSILON and DONT_CARE
	 * kept special. A result word denotes all flat words choosing one symbol from each position's interval; jumps keep
	 * their copies correlated, so the repeated positions of one jump must choose the same symbol. As in
	 * @c nft::Nft::get_words(), @p max_length bounds the number of transitions, not flat-word symbols.
	 */
	std::set<std::vector<Interval>>
		get_words(std::optional<size_t> max_length = std::nullopt, JumpMode jump_mode = JumpMode::RepeatSymbol) const;
#if MATA_HAS_GENERATOR_SUPPORT
	/// Lazy shortlex form of @c get_words(), also returning elementary intervals without symbol enumeration.
	std::generator<std::vector<Interval>> get_words_lazy(
		std::optional<size_t> max_length = std::nullopt, JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;
#endif

	/// Applies an interval NFA as @c nft::Nft::apply() does. With @c JumpMode::RepeatSymbol and two-level identity
	///  jumps, natively through @c algorithms::compose_identity_jumps(); otherwise through the alphabet partition.
	///  Explicitly instantiated for nfaintv::NfaIntv.
	template <typename NfaIntv>
	NftIntv apply(
		const NfaIntv& nfa,
		Level level_to_apply_on = 0,
		bool project_out_applied_level = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;
	NftIntv apply(
		const Word& word,
		Level level_to_apply_on = 0,
		bool project_out_applied_level = true,
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;

	/**
	 * @brief Semantic NFA flattening through exact widening and @c nft::Nft::to_nfa_update_copy().
	 *
	 * There is deliberately no raw interval-to-NFA delta cast: handing jumps over without their levels would lose
	 * tuple semantics. These conversions unwind jumps first and therefore are the semantic replacements for raw
	 * @c to_nfa_copy()/@c to_nfa_move().
	 */
	nfa::Nfa to_nfa_update_copy(
		const utils::OrdVector<Symbol>& dont_care_symbol_replacements = {DONT_CARE},
		JumpMode jump_mode = JumpMode::RepeatSymbol
	) const;
	nfa::Nfa to_nfa_update_move(
		const utils::OrdVector<Symbol>& dont_care_symbol_replacements = {DONT_CARE},
		JumpMode jump_mode = JumpMode::RepeatSymbol
	);

	/// Completes over @p alphabet (empty means all used intervals), with one optional sink per level.
	bool make_complete(
		std::span<const Interval> alphabet = {}, const std::optional<std::vector<State>>& sink_states = std::nullopt
	);

	/// Maximal used intervals for each level, indexed by level; special DONT_CARE and EPSILON labels stay singleton.
	std::vector<std::vector<Interval>> get_used_intervals() const;
	/// Maximal used intervals on transitions whose source is at @p level.
	std::vector<Interval> get_used_intervals(Level level) const;

	/// Clears the relation, initial and final states and the state levels.
	void clear();
	/// Exact equality, including state numbering and all level information.
	bool is_identical(const NftIntv& other) const;

	/// Removes unreachable and non-terminating states, renumbering the rest and their levels densely.
	NftIntv& trim(StateRenaming* state_renaming = nullptr) &;
	/// @copydoc trim(StateRenaming*) &
	NftIntv trim(StateRenaming* state_renaming = nullptr) && {
		trim(state_renaming);
		return std::move(*this);
	}

  private:
	State insert_interval_word_(State source, std::span<const Interval> intervals, State target);
};

} // namespace mata::nftintv

namespace mata {
extern template class AutomatonBase<nfaintv::Delta>;
} // namespace mata

#endif // MATA_NFTINTV_NFTINTV_HH
