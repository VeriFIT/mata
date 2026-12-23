/** @file
 * @brief Operations on NFAs/NFTs used for string constraint solving.
 */

#ifndef MATA_STRING_SOLVING_HH_
#define MATA_STRING_SOLVING_HH_

#include <limits>
#include <mutex>
#include <span>

#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/utils/generator-support.hh"
#include "mata/utils/lazy-generator.hh"

#if MATA_HAS_GENERATOR_SUPPORT
	#include <generator>
#endif

#include <cstdint>

/**
 * Operations on NFAs/NFTs used for string constraint solving.
 */
namespace mata::applications::strings {

using Nfa = nfa::Nfa;
using State = nfa::State;
using StateSet = nfa::StateSet;
using Transition = nfa::Transition;
using ParameterMap = nfa::ParameterMap;
using SymbolPost = nfa::SymbolPost;

using Nft = nft::Nft;

/**
 * Class mapping states to the shortest words accepted by languages of the states.
 */
class ShortestWordsMap {
  public:
	/**
	 * Prepares shortest words for every state of @p aut.
	 * @param aut Automaton to compute shortest words for.
	 */
	explicit ShortestWordsMap(const Nfa& aut) : aut_{aut}, distances_{aut_.distances_to_final()} {}

	/**
	 * Gets shortest words for the given @p states.
	 * @param[in] states States to map shortest words for.
	 * @return Set of shortest words.
	 */
	std::set<Word> get_shortest_words_from(const StateSet& states) const;

	/**
	 * Gets shortest words for the given @p state.
	 * @param[in] state State to map shortest words for.
	 * @return Set of shortest words.
	 */
	std::set<Word> get_shortest_words_from(State state) const;

  private:
	Nfa aut_;
	/// Shortest accepting path length from every state, or @c Limits::max_state if no final state is reachable.
	std::vector<State> distances_{};
}; // Class ShortestWordsMap.

/**
 * Get shortest words (regarding their length) of the automaton using BFS.
 * @return Set of shortest words.
 */
std::set<Word> get_shortest_words(const Nfa& nfa);

/**
 * @brief Get the longest words (regarding their length) of the automaton.
 *
 * The language has longest words iff it is finite, i.e., iff no cycle passes through a useful state (a state reachable
 *  from an initial state that reaches a final state). Cycles through useless states are allowed. Every symbol,
 *  epsilon included, counts as one letter, as in @c get_shortest_words().
 *
 * Costs O(|Q| + |delta|) to compute the length of the longest words from every state, and then a depth-first search
 *  over macrostates that follows only the transitions on some longest accepting path, so every branch of the search
 *  ends in a word to report and every word is reported once, however many accepting paths spell it.
 *
 * @return Set of the longest words (empty if the language is empty), or @c std::nullopt if the language is infinite.
 */
std::optional<std::set<Word>> get_longest_words(const Nfa& nfa);

#if MATA_HAS_GENERATOR_SUPPORT
/**
 * @brief Lazy variant of @c get_longest_words(): yields the longest words one by one, in lexicographic order.
 *
 * Laziness is sound because only the enumeration is lazy: the finiteness of the language and the length of the
 *  longest words are decided by this call before the first word is yielded, in O(|Q| + |delta|), so a word once
 *  yielded is known to be longest. The delay between two words is O(length * |delta|) at worst.
 *
 * @note The generator refers to @p nfa, which therefore has to outlive it.
 * @return Generator of the longest words (yielding nothing if the language is empty), or @c std::nullopt if the
 *  language is infinite.
 */
std::optional<std::generator<Word>> get_longest_words_lazy(const Nfa& nfa);
#endif

/**
 * @brief Get the accepting words for each tape of @p nft with specific lengths
 *
 * This function finds such an accepting word of @p nft that for each tape i,
 * the word on this tape (on the ith index of resulting vector) has the length lengths[i].
 *
 * The search runs over configurations (state, number of symbols written on each tape), so it terminates on
 * epsilon cycles and costs O(|delta| * prod(lengths[i] + 1)) instead of being exponential in the lengths.
 *
 * @param nft Transducer whose accepting words we are looking for
 * @param lengths The lengths of the words of each tape (size of lengths == the levels of @p nft)
 * @return std::optional<std::vector<Word>> Either the resulting words of tapes, or std::nullopt if such words of
 * specific lengths do not exist
 * @throws std::invalid_argument When @p lengths does not have one entry per level of @p nft, when @p nft has jump
 * transitions, or when @p lengths spans more configurations than can be indexed.
 */
std::optional<std::vector<Word>> get_words_of_lengths(const Nft& nft, const std::vector<unsigned>& lengths);

/**
 * @brief Get all the one symbol words accepted by @p nfa.
 */
std::set<Symbol> get_accepted_symbols(const Nfa& nfa);
/// All concrete symbols on transitions from an initial to a final state of an interval NFA.
/// @note This enumerates the returned symbols; interval processing is not used for the output set.
std::set<Symbol> get_accepted_symbols(const nfaintv::NfaIntv& nfa);

/**
 * @brief Get the lengths of all words in the automaton @p aut. The function returns a set of pairs <u,v> where for each
 * such a pair there is a word with length u+k*v for all ks. The disjunction of such formulae of all pairs hence
 * precisely describe lengths of all words in the automaton.
 *
 * @param aut Input automaton
 * @return Set of pairs describing lengths
 */
std::set<std::pair<int, int>> get_word_lengths(const Nfa& aut);
/// Interval-automaton variant. It abstract labels before invoking the concrete helper, without expanding intervals.
std::set<std::pair<int, int>> get_word_lengths(const nfaintv::NfaIntv& aut);

/**
 * @brief Checks if the automaton @p nfa accepts only a single word \eps.
 *
 * @param nfa Input automaton
 * @return true iff L(nfa) = {\eps}
 */
bool is_lang_eps(const Nfa& nfa);
/// Interval-automaton variant of @c is_lang_eps().
bool is_lang_eps(const nfaintv::NfaIntv& nfa);

/**
 * Segment Automata including structs and algorithms.
 *
 * These are automata whose state space can be split into several segments connected by ε-transitions in a chain.
 * No other ε-transitions are allowed. As a consequence, no ε-transitions can appear in a cycle.
 * Segment automaton can have initial states only in the first segment and final states only in the last segment.
 */
namespace seg_nfa {

using SegNfa = Nfa;
using VisitedEpsMap = std::map<State, std::map<Symbol, unsigned>>;

/// Number of visited epsilons.
using VisitedEpsilonsCounterMap = std::map<Symbol, unsigned>;
/// Projection of VisitedEpsilonsNumberMap to sorted keys (in descending order).
using VisitedEpsilonsCounterVector = std::vector<unsigned>;

/**
 * Class executing segmentation operations for a given segment automaton. Works only with segment automata.
 */
class Segmentation {
  public:
	using EpsilonDepth = size_t; ///< Depth of ε-transitions.
	/// Dictionary of lists of ε-transitions grouped by their depth.
	/// For each depth 'i' we have 'depths[i]' which contains a list of ε-transitions of depth 'i'.
	using EpsilonDepthTransitions = std::unordered_map<EpsilonDepth, std::vector<Transition>>;
	using EpsilonDepthTransitionMap =
		std::unordered_map<EpsilonDepth, std::unordered_map<State, std::vector<Transition>>>;

	/**
	 * Prepare automaton @p aut for segmentation.
	 * @param[in] aut Segment automaton to make segments for.
	 * @param[in] epsilon Symbol to execute segmentation for.
	 */
	explicit Segmentation(const SegNfa& aut, const std::set<Symbol>& epsilons) : epsilons_(epsilons), automaton_(aut) {
		compute_epsilon_depths(); // Map depths to epsilon transitions.
	}

	/**
	 * Get the ε-transitions grouped by their depth.
	 * @return Vector indexed by depth; element @c i lists the ε-transitions of depth @c i.
	 */
	const std::vector<std::vector<Transition>>& get_epsilon_transitions_by_depth() const {
		return epsilon_transitions_by_depth_;
	}

	/**
	 * Get the ε-transitions leaving @p state.
	 *
	 * All ε-transitions of one state lie consecutively at a single depth, so they are a view into
	 *  @c get_epsilon_transitions_by_depth().
	 * @return The ε-transitions leaving @p state; empty if there are none.
	 */
	std::span<const Transition> get_epsilon_transitions(State state) const;

	/**
	 * Get segmentation depths for ε-transitions.
	 *
	 * Built from @c get_epsilon_transitions_by_depth() on the first call.
	 * @return Map of depths to lists of ε-transitions.
	 */
	const EpsilonDepthTransitions& get_epsilon_depths() const;

	/**
	 * Get the epsilon depth trans map object (mapping of depths and states to eps-successors)
	 *
	 * Built from @c get_epsilon_transitions_by_depth() on the first call.
	 * @return Map of depths to a map of states to transitions
	 */
	[[deprecated("Use get_epsilon_transitions(state), which needs no copy of the ε-transitions.")]]
	const EpsilonDepthTransitionMap& get_epsilon_depth_trans_map() const;

	/**
	 * Get segment automata.
	 * @return A vector of segments for the segment automaton in the order from the left (initial state in segment
	 * automaton) to the right (final states of segment automaton).
	 */
	const std::vector<Nfa>& get_segments();

	/**
	 * Get raw segment automata.
	 * @return A vector of segments for the segment automaton in the order from the left (initial state in segment
	 * automaton) to the right (final states of segment automaton) without trimming (the states are same as in the
	 * original automaton). A segment holds only the transitions reachable from its initial states; the posts of the
	 * other states are empty.
	 */
	const std::vector<Nfa>& get_untrimmed_segments();

	/// Legacy map view of the ε-counters, built on first use.
	const VisitedEpsMap& get_visited_eps() const;

  private:
	friend class NoodleEnumerator;
	VisitedEpsilonsCounterVector visited_eps_vector(State state) const;

	std::set<Symbol> epsilons_; ///< Symbol for which to execute segmentation.
	/// Automaton to execute segmentation for. Must be a segment automaton (can be split into @p segments).
	// A one-shot, stack-allocated algorithm helper which only borrows the input automaton for its lifetime; it is
	//  never copied nor assigned.
	const SegNfa& automaton_;
	/// ε-transitions indexed by their depth; each ε-transition is stored once.
	std::vector<std::vector<Transition>> epsilon_transitions_by_depth_{};
	/// Position of the ε-transitions of a state in @c epsilon_transitions_by_depth_, indexed by the state.
	struct EpsilonTransitionSpan {
		EpsilonDepth depth{};
		size_t begin{};
		size_t end{};
	};
	std::vector<EpsilonTransitionSpan> epsilon_transitions_of_state_{};
	/// Value built on the first call of @c get(), safely for concurrent @c const calls. A copied or moved-from
	///  @c Segmentation copies the ε-transition index, so the copy starts unbuilt and builds its own view on demand.
	template <typename T> class LazyView {
	  public:
		LazyView() = default;
		LazyView(const LazyView& /*other*/) {}
		LazyView(LazyView&& /*other*/) noexcept {}
		LazyView& operator=(const LazyView&) = delete;
		LazyView& operator=(LazyView&&) = delete;
		~LazyView() = default;

		template <typename Build> const T& get(Build&& build) const {
			std::call_once(built_, [&] { std::forward<Build>(build)(value_); });
			return value_;
		}

	  private:
		mutable std::once_flag built_{};
		mutable T value_{};
	};
	LazyView<EpsilonDepthTransitions> epsilon_depth_transitions_{}; ///< View for @c get_epsilon_depths().
	LazyView<EpsilonDepthTransitionMap> eps_depth_trans_map_{}; ///< View for @c get_epsilon_depth_trans_map().
	std::vector<SegNfa> segments_{}; ///< Segments for @p automaton.
	std::vector<SegNfa> segments_raw_{}; ///< Raw segments for @p automaton.
	LazyView<VisitedEpsMap> visited_eps_{};

	/// One epsilon-counter vector per ε-head, indexed by @c epsilon_ranks_; every target of the head shares it.
	std::vector<std::vector<unsigned>> epsilon_counts_{};
	std::map<Symbol, size_t>
		epsilon_ranks_{}; ///< Position of each symbol of @c epsilons_ in an epsilon-counter vector.
	/// Index into @c epsilon_counts_ last written to each state, or @c no_eps_count when the state was never a target.
	std::vector<size_t> last_eps_count_index_{};
	static constexpr size_t no_eps_count{std::numeric_limits<size_t>::max()};

	/**
	 * Pair of state and its depth.
	 */
	struct StateDepthTuple {
		State state; ///< State with a depth.
		EpsilonDepth depth; ///< Depth of a state.
		size_t eps_index{}; ///< Index of the visited-epsilon counters in @c epsilon_counts_.
	};

	/**
	 * Compute epsilon depths with their transitions.
	 */
	void compute_epsilon_depths();

	/**
	 * Split segment @c automaton into @c segments.
	 */
	void split_aut_into_segments();

	/**
	 * Breadth-first queue of state and depth pairs; each state is queued at most once.
	 *
	 * The first time a state is queued is the time it is processed: a FIFO queue pops the first copy of a state before
	 *  any later one, so skipping the later copies at push keeps the order and the depths of the processed states.
	 */
	struct Worklist {
		std::deque<StateDepthTuple> queue{};
		BoolVector queued{};

		void push(const StateDepthTuple& state_depth_pair) {
			if (queued[state_depth_pair.state]) { return; }
			queued[state_depth_pair.state] = true;
			queue.push_back(state_depth_pair);
		}
	};

	/**
	 * Initialize worklist of states with depths to process.
	 * @return Worklist with the initial states at depth 0.
	 */
	Worklist initialize_worklist() const;

	/**
	 * Process pair of state and its depth.
	 * @param[in] state_depth_pair Current state depth pair.
	 * @param[out] worklist Worklist of state and depth pairs to process.
	 */
	void process_state_depth_pair(const StateDepthTuple& state_depth_pair, Worklist& worklist);

	/**
	 * Add states with non-epsilon transitions to the @p worklist.
	 * @param move[in] Move from current state.
	 * @param depth[in] Current depth.
	 * @param worklist[out] Worklist of state and depth pairs to process.
	 */
	void add_transitions_to_worklist(
		const StateDepthTuple& state_depth_pair, const SymbolPost& move, Worklist& worklist
	);

	/**
	 * Process epsilon transitions for the current state.
	 * @param[in] state_depth_pair Current state depth pair.
	 * @param[in] move Move from current state.
	 * @param[out] worklist Worklist of state and depth pairs to process.
	 */
	void
		handle_epsilon_transitions(const StateDepthTuple& state_depth_pair, const SymbolPost& move, Worklist& worklist);
}; // Class Segmentation.

/**
 * @brief A segment of a noodle: the part of a segment automaton between one of its initial states and one of its final
 *  states.
 *
 * @c automaton is the reduced part of the segment automaton that reaches the final state, shared by all segments that
 *  end in that final state; the segment is the language of @c initial in it. The initial states of @c automaton itself
 *  are hence not those of the segment. The parts of one final state overlap almost completely, so sharing them keeps
 *  one automaton per final state instead of one per pair of an initial and a final state.
 */
struct NoodleSegment {
	std::shared_ptr<const Nfa> automaton;
	State initial;

	/// The segment as an automaton of its own: @c automaton trimmed to the states reachable from @c initial.
	Nfa to_nfa() const;
	/// Whether the language of the segment is {ε}.
	bool is_epsilon_only() const;

	bool operator==(const NoodleSegment&) const = default;
};

/// A noodle is represented as a sequence of segments created as if there was exactly one ε-transition between each two
///  consecutive segments.
using Noodle = std::vector<NoodleSegment>;
/// Segment with a counter of visited epsilons.
using SegmentWithEpsilonsCounter = std::pair<NoodleSegment, VisitedEpsilonsCounterVector>;
/// Noodles as segments enriched with EpsCntMap
using NoodleWithEpsilonsCounter = std::vector<SegmentWithEpsilonsCounter>;

/**
 * @brief segs_one_initial_final
 *
 * segments_one_initial_final[init, final] is the segment of one of the segments such that init and final are one of
 *  the initial and final states of the segment, i.e. the language from init to final in the segment; also
 *  segments_one_initial_final[unused_state, final] is used for the first segment (where we always want all initial
 *  states, only final state changes) and segments_one_initial_final[init, unused_state] is similarly for the last
 *  segment. All pairs of one final state share one automaton (see NoodleSegment); the first segment, whose pairs
 *  differ in the final state only, gets a single initial state by unifying its initial states.
 * The map is ordered so that all pairs of one initial state are contiguous: noodlify_mult_eps() visits them with one
 *  range scan instead of probing every final state.
 */
void segs_one_initial_final(
	const std::vector<Nfa>& segments,
	bool include_empty,
	const State& unused_state,
	std::map<std::pair<State, State>, NoodleSegment>& out
);

/**
 * @brief Create noodles from segment automaton @p aut.
 *
 * Segment automaton is a chain of finite automata (segments) connected via ε-transitions.
 * A noodle is a vector of pointers to copy of the segments automata created as if there was exactly one ε-transition
 *  between each two consecutive segments.
 *
 * @param[in] automaton Segment automaton to noodlify.
 * @param[in] epsilon Epsilon symbol to noodlify for.
 * @param[in] include_empty Whether to also include empty noodles.
 * @return A list of all (non-empty) noodles.
 */
std::vector<Noodle> noodlify(const SegNfa& aut, Symbol epsilon, bool include_empty = false);

/**
 * @brief Create noodles from segment automaton @p aut.
 *
 * Segment automaton is a chain of finite automata (segments) connected via ε-transitions.
 * A noodle is a vector of pointers to copy of the segments automata created as if there was exactly one ε-transition
 *  between each two consecutive segments.
 *
 * @param[in] automaton Segment automaton to noodlify.
 * @param[in] epsilons Epsilon symbols to noodlify for.
 * @param[in] include_empty Whether to also include empty noodles.
 * @return A list of all (non-empty) noodles.
 */
std::vector<NoodleWithEpsilonsCounter>
	noodlify_mult_eps(const SegNfa& aut, const std::set<Symbol>& epsilons, bool include_empty = false);

/**
 * @brief Create noodles for left and right side of equation.
 *
 * Segment automaton is a chain of finite automata (segments) connected via ε-transitions.
 * A noodle is a copy of the segment automaton with exactly one ε-transition between each two consecutive segments.
 *
 * Mata cannot work with equations, queries etc. Hence, we compute the noodles for the equation, but represent
 *  the equation in a way that libMata understands. The left side automata represent the left side of the equation
 *  and the right automaton represents the right side of the equation. To create noodles, we need a segment automaton
 *  representing the intersection. That can be achieved by computing a product of both sides. First, the left side
 *  has to be concatenated over an epsilon transitions into a single automaton to compute the intersection on, though.
 *
 * @param[in,out] lhs_automata Sequence of segment automata for left side of an equation to noodlify. Their initial and
 *  final states are unified in place (unify_initial(), unify_final()).
 * @param[in] rhs_automaton Segment automaton for right side of an equation to noodlify.
 * @param[in] include_empty Whether to also include empty noodles.
 * @param[in] params Additional parameters for the noodlification:
 *     - "reduce": "false", "forward", "backward", "bidirectional"; Execute forward, backward or bidirectional
 * simulation minimization before noodlification.
 * @return A list of all (non-empty) noodles.
 * @note Modifies @p lhs_automata, see above; @p rhs_automaton is left as it is.
 */
std::vector<Noodle> noodlify_for_equation(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}}
);

/**
 * @brief Create noodles for left and right side of equation.
 *
 * Segment automaton is a chain of finite automata (segments) connected via ε-transitions.
 * A noodle is a copy of the segment automaton with exactly one ε-transition between each two consecutive segments.
 *
 * Mata cannot work with equations, queries etc. Hence, we compute the noodles for the equation, but represent
 *  the equation in a way that libMata understands. The left side automata represent the left side of the equation
 *  and the right automaton represents the right side of the equation. To create noodles, we need a segment automaton
 *  representing the intersection. That can be achieved by computing a product of both sides. First, the left side
 *  has to be concatenated over an epsilon transitions into a single automaton to compute the intersection on, though.
 *
 * @param[in,out] lhs_automata Sequence of pointers to segment automata for left side of an equation to noodlify. Their
 *  initial and final states are unified in place (unify_initial(), unify_final()), but only when "reduce" is set to
 *  "forward", "backward" or "bidirectional".
 * @param[in] rhs_automaton Segment automaton for right side of an equation to noodlify.
 * @param[in] include_empty Whether to also include empty noodles.
 * @param[in] params Additional parameters for the noodlification:
 *     - "reduce": "false", "forward", "backward", "bidirectional"; Execute forward, backward or bidirectional
 * simulation minimization before noodlification.
 * @return A list of all (non-empty) noodles.
 * @note Unlike the std::reference_wrapper overload, which always unifies the left side automata, this overload unifies
 *  them only when reducing. Under the default "reduce": "false" the product may then have more initial and final
 *  states, so the noodles (and their number) can differ from those of the std::reference_wrapper overload on the
 *  same automata. @p rhs_automaton is left as it is.
 */
std::vector<Noodle> noodlify_for_equation(
	const std::vector<Nfa*>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}}
);

/**
 * @brief Create noodles for left and right side of equation (both sides are given as a sequence of automata).
 *
 * @param[in,out] lhs_automata Sequence of pointers to segment automata for left side of an equation to noodlify.
 * @param[in,out] rhs_automata Sequence of pointers to segment automata for right side of an equation to noodlify.
 * @param[in] include_empty Whether to also include empty noodles.
 * @param[in] params Additional parameters for the noodlification:
 *     - "reduce": "false", "forward", "backward", "bidirectional"; Execute forward, backward or bidirectional
 * simulation minimization before noodlification.
 *     - "order_delimiters": "true" keeps one order of the delimiters of the two sides met at one position
 *       (order_adjacent_markers()) before the minimization, the left side's first or the right side's first, or both
 *       orders, whichever leaves the fewest noodles; the solutions are the same.
 *     - "merge_noodles": "true" drops the noodles subsumed by another one that differs in one segment only
 *       (merge_noodles()).
 * @return A list of all (non-empty) noodles together with the positions reached from the beginning of left/right side.
 * @note Modifies the automata of both sides: their initial and final states are unified in place (unify_initial(),
 *  unify_final()), each automaton once even if it occurs several times.
 */
std::vector<NoodleWithEpsilonsCounter> noodlify_for_equation(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}}
);

/**
 * @brief Drop the noodles subsumed by another noodle with equal counters that shares every segment but one, in which
 *  the language of the dropped noodle is included.
 *
 * The kept noodles admit all tuples of segment words of the given ones, so they keep the solutions of the equation, and
 *  no segment gets a new language. Segments are compared as objects (automaton and initial state), which
 *  noodlification shares between noodles; only the segments at the differing position are compared by language.
 * @return The kept noodles, grouped by their counters in the order of their first noodles.
 */
std::vector<NoodleWithEpsilonsCounter> merge_noodles(std::vector<NoodleWithEpsilonsCounter> noodles);

struct TransducerNoodleElement {
	std::shared_ptr<Nft> transducer;
	std::shared_ptr<Nfa> input_aut;
	unsigned input_index;
	std::shared_ptr<Nfa> output_aut;
	unsigned output_index;

	TransducerNoodleElement(
		const std::shared_ptr<Nft>& transducer,
		const std::shared_ptr<Nfa>& input_aut,
		const unsigned input_index,
		const std::shared_ptr<Nfa>& output_aut,
		const unsigned output_index
	)
		: transducer(transducer),
		  input_aut(input_aut),
		  input_index(input_index),
		  output_aut(output_aut),
		  output_index(output_index) {}
};

using TransducerNoodle = std::vector<TransducerNoodleElement>;

/**
 * @brief Create noodles for transducer @p nft with the concatenation of @p input_automata on its input track and the
 *  concatenation of @p output_automata on its output track.
 *
 * @param[in] nft Transducer relating the input and the output track.
 * @param[in,out] input_automata Automata of the input track.
 * @param[in,out] output_automata Automata of the output track.
 * @param[in] reduce_intersection Whether to reduce the composition before noodlification.
 * @param[in] use_homomorphic_heuristic Whether to compose each input automaton with @p nft separately when @p nft is
 *  homomorphic.
 * @return A list of all (non-empty) noodles.
 * @note Modifies @p input_automata and @p output_automata: their initial and final states are unified in place
 *  (unify_initial(), unify_final()), each automaton once even if it occurs several times.
 */
std::vector<TransducerNoodle> noodlify_for_transducer(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection = true,
	bool use_homomorphic_heuristic = true
);

/**
 * @brief The order in which the noodlify_*_lazy() functions emit the noodles.
 *
 * The search is depth-first over the segments; at every node it orders the candidates for the next segment (the pairs
 *  of an initial and a final state of it). The order is greedy: a candidate ranked first leads to the next noodle, not
 *  necessarily to the best noodle overall.
 */
struct NoodleOrder {
	enum class Kind : std::uint8_t {
		Forward, ///< The order of the functions returning a vector.
		Reverse, ///< The reverse of that order.
		/// The candidate whose segment has the fewest states reachable from its initial state first (segments with the
		///  language {ε} hence first), ties in the forward order. Builds the shared automata of all candidates of a
		///  node when the search reaches the node.
		SmallestFirst,
		/// The candidate whose segment has the most states first, ties in the forward order; see SmallestFirst.
		LargestFirst,
		/// The candidates of every node shuffled by a generator seeded with @c seed.
		Random,
	};
	Kind kind{Kind::Forward};
	/// The seed of Kind::Random.
	uint64_t seed{0};

	bool operator==(const NoodleOrder&) const = default;
};

#if MATA_HAS_GENERATOR_SUPPORT
/**
 * @brief Emit the noodles of noodlify_mult_eps() one at a time.
 *
 * The search over the segments runs only as far as the consumer takes noodles, keeping one noodle and the search
 *  stack in memory instead of all noodles, and the shared automaton of a final state (see NoodleSegment) is built
 *  when the search first reaches the final state. A consumer that stops early skips the rest of the work.
 *
 * Suppressing repeated noodles (possible when ε-only segments are omitted) keeps the key of every distinct result
 *  until enumeration ends, so memory also grows with the number of results; MultEps and the transducer lazy paths
 *  have this output-dependent cost.
 *
 * With NoodleOrder::Kind::Reverse, the noodles come in the reverse order of NoodleOrder::Kind::Forward. A noodle that
 *  the search finishes more than once (possible only when segments with the language {ε} are left out) is emitted
 *  where it is finished first in the given order, so another order may place such a noodle elsewhere.
 *
 * The generator owns @p aut. Without the C++23 <generator> header, this function and the other noodlify_*_lazy()
 *  functions are not declared.
 */
std::generator<NoodleWithEpsilonsCounter>
	noodlify_mult_eps_lazy(SegNfa aut, std::set<Symbol> epsilons, bool include_empty = false, NoodleOrder order = {});
/**
 * @brief Emit the noodles of noodlify() one at a time.
 *
 * Unlike noodlify_mult_eps_lazy(), every noodle has one segment per segment of @p aut, including the segments with
 *  the language {ε}; otherwise as noodlify_mult_eps_lazy(). The generator owns @p aut.
 */
std::generator<Noodle> noodlify_lazy(SegNfa aut, Symbol epsilon, bool include_empty = false, NoodleOrder order = {});

/**
 * @brief Emit the noodles of noodlify_for_equation() for both sides given as sequences of automata one at a time.
 *
 * The product of the sides is computed (and the automata of the sides unified) in the call, the noodles when they
 *  are taken from the generator; see noodlify_mult_eps_lazy(). Of the parameters, "order_delimiters" applies here too,
 *  "merge_noodles", which needs all noodles, does not.
 */
std::generator<NoodleWithEpsilonsCounter> noodlify_for_equation_lazy(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}},
	NoodleOrder order = {}
);
/**
 * @brief Emit the noodles of noodlify_for_equation() for a sequence of left side automata and one right side automaton
 *  one at a time.
 *
 * The product of the sides is computed (and the left side automata unified, as noodlify_for_equation() does) in the
 *  call, the noodles when they are taken from the generator; see noodlify_lazy().
 */
std::generator<Noodle> noodlify_for_equation_lazy(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}},
	NoodleOrder order = {}
);

/**
 * @brief Emit the noodles of noodlify_for_equation() for a sequence of pointers to left side automata and one right
 *  side automaton one at a time.
 *
 * The product of the sides is computed in the call, the noodles when they are taken from the generator; see
 *  noodlify_lazy().
 * @note As noodlify_for_equation() with std::vector<Nfa*>, it unifies the initial and final states of the left side
 *  automata in place only when "reduce" is set to "forward", "backward" or "bidirectional", so under the default its
 *  noodles can differ from those of the std::reference_wrapper overload.
 */
std::generator<Noodle> noodlify_for_equation_lazy(
	const std::vector<Nfa*>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}},
	NoodleOrder order = {}
);

/**
 * @brief Emit the noodles of noodlify_for_transducer() one at a time.
 *
 * The composition with the transducer is computed (and the input and output automata unified) in the call, the
 *  noodles when they are taken from the generator; see noodlify_mult_eps_lazy(). The transducer and the projections
 *  of a segment are built once while the consumer holds any of them, and again when it is reached after they were
 *  all released.
 */
std::generator<TransducerNoodle> noodlify_for_transducer_lazy(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection = true,
	bool use_homomorphic_heuristic = true,
	NoodleOrder order = {}
);
#endif

/**
 * @name Bindings-facing lazy noodlification
 * The noodlify_*_lazy() functions, returning a heap-allocated pull adaptor that the caller owns and must delete instead
 *  of a std::generator, for callers that cannot drive a C++23 coroutine (the Python bindings, generated by Cython).
 *  They are declared everywhere and throw std::runtime_error without std::generator support.
 *
 * Unlike the lazy noodlification functions themselves, which keep referencing their arguments until the noodles are
 *  taken, the entry points below keep their arguments alive until the adaptor is deleted: the automata are held
 *  through @c std::shared_ptr and copied into the frame of a coroutine that owns them, so the caller may release its
 *  references right after the call.
 */
///@{
utils::LazyGenerator<Noodle>*
	noodlify_lazy_ptr(const SegNfa& aut, Symbol epsilon, bool include_empty, NoodleOrder order);
utils::LazyGenerator<NoodleWithEpsilonsCounter>* noodlify_mult_eps_lazy_ptr(
	const SegNfa& aut, const std::set<Symbol>& epsilons, bool include_empty, NoodleOrder order
);
utils::LazyGenerator<Noodle>* noodlify_for_equation_lazy_ptr(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::shared_ptr<Nfa>& rhs_automaton,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
);
utils::LazyGenerator<NoodleWithEpsilonsCounter>* noodlify_for_equation_lazy_ptr(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
);
utils::LazyGenerator<TransducerNoodle>* noodlify_for_transducer_lazy_ptr(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection,
	bool use_homomorphic_heuristic,
	NoodleOrder order
);
///@}

/**
 * @brief Process epsilon map to a sequence of values (sorted according to key desc)
 *
 * @param eps_cnt Epsilon count
 * @return Vector of keys (count of epsilons)
 */
VisitedEpsilonsCounterVector process_eps_map(const VisitedEpsilonsCounterMap& eps_cnt);

} // namespace seg_nfa

// Stuff related with replace operation in string solving
namespace replace {

/**
 * @brief Modify @p nfa in-place to remove outgoing transitions from final states.
 *
 * If @p nfa accepts empty string, returned NFA will accept only the empty string.
 * @param nfa NFA to modify.
 * @return The reluctant version of @p nfa.
 */
Nfa reluctant_nfa(Nfa nfa);

constexpr Symbol BEGIN_MARKER{mata::nft::EPSILON - 100}; ///< Marker marking the beginning of the regex to be replaced.
constexpr Symbol END_MARKER{mata::nft::EPSILON - 99}; ///< Marker marking the end of the regex to be replaced.

/**
 * How many occurrences of the regex to replace, in order from left to right?
 */
enum class ReplaceMode : std::uint8_t {
	Single, ///< Replace only the first occurrence of the regex.
	All, ///< Replace all occurrences of the regex.
};

/**
 * Create identity transducer over the @p alphabet with @p num_of_levels levels.
 */
Nft create_identity(const Alphabet* alphabet, size_t num_of_levels = 2);

/**
 * Create identity input/output transducer with 2 levels over the @p alphabet with single symbol @p from_symbol
 *  replaced with @p replacement.
 * @throw std::runtime_error If @p alphabet does not contain @p from_symbol.
 */
Nft create_identity_with_single_symbol_replace(
	const Alphabet* alphabet, Symbol from_symbol, Symbol replacement, ReplaceMode replace_mode = ReplaceMode::All
);

/**
 * Create identity input/output transducer with 2 levels over the @p alphabet with single symbol @p from_symbol
 *  replaced with word @p replacement.
 * @throw std::runtime_error If @p alphabet does not contain @p from_symbol.
 */
Nft create_identity_with_single_symbol_replace(
	const Alphabet* alphabet, Symbol from_symbol, const Word& replacement, ReplaceMode replace_mode = ReplaceMode::All
);

/**
 * @brief Create NFT modelling a reluctant leftmost replace of regex @p regex to @p replacement.
 *
 * The most general replace operation, handling any regex as the part to be replaced.
 * @param regex A string containing regex to be replaced.
 * @param replacement Literal to be replaced with.
 * @param alphabet Alphabet over which to create the NFT.
 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p regex.
 * @param begin_marker Symbol to be used internally as a begin marker of replaced @p regex.
 * @return The reluctant leftmost replace NFT.
 */
Nft replace_reluctant_regex(
	const std::string& regex,
	const Word& replacement,
	const Alphabet* alphabet,
	ReplaceMode replace_mode = ReplaceMode::All,
	Symbol begin_marker = BEGIN_MARKER
);

/**
 * @brief Create NFT modelling a reluctant leftmost replace of regex represented by deterministic automaton @p aut to @p
 * replacement.
 *
 * The most general replace operation, handling any regex as the part to be replaced.
 * @param aut deterministic automaton representing regex to be replaced.
 * @param replacement Literal to replace with.
 * @param alphabet Alphabet over which to create the NFT.
 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p regex.
 * @param begin_marker Symbol to be used internally as a begin marker of replaced @p regex.
 * @return The reluctant leftmost replace NFT.
 */
Nft replace_reluctant_regex(
	nfa::Nfa aut,
	const Word& replacement,
	const Alphabet* alphabet,
	ReplaceMode replace_mode = ReplaceMode::All,
	Symbol begin_marker = BEGIN_MARKER
);

/**
 * Create NFT modelling a reluctant leftmost replace of literal @p literal to @p replacement.
 * @param literal Literal to replace.
 * @param replacement Literal to replace with.
 * @param alphabet Alphabet over which to create the NFT.
 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p literal.
 * @param end_marker Symbol to be used internally as an end marker marking the end of the replaced literal.
 * @return The reluctant leftmost replace NFT.
 */
Nft replace_reluctant_literal(
	const Word& literal,
	const Word& replacement,
	const Alphabet* alphabet,
	ReplaceMode replace_mode = ReplaceMode::All,
	Symbol end_marker = END_MARKER
);

/**
 * Create NFT modelling a reluctant leftmost replace of symbol @p from_symbol to @p replacement.
 * @param from_symbol Symbol to replace.
 * @param replacement Symbol to replace with.
 * @param alphabet Alphabet over which to create the NFT.
 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p from_symbol.
 * @return The reluctant leftmost replace NFT.
 * @throw std::runtime_error If @p alphabet does not contain @p from_symbol.
 */
Nft replace_reluctant_single_symbol(
	Symbol from_symbol, Symbol replacement, const Alphabet* alphabet, ReplaceMode replace_mode = ReplaceMode::All
);

/**
 * Create NFT modelling a reluctant leftmost replace of symbol @p from_symbol to @p replacement.
 * @param from_symbol Symbol to replace.
 * @param replacement Literal to replace with.
 * @param alphabet Alphabet over which to create the NFT.
 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p from_symbol.
 * @return The reluctant leftmost replace NFT.
 * @throw std::runtime_error If @p alphabet does not contain @p from_symbol.
 */
Nft replace_reluctant_single_symbol(
	Symbol from_symbol, const Word& replacement, const Alphabet* alphabet, ReplaceMode replace_mode = ReplaceMode::All
);

/**
 * @brief Implementation of all reluctant replace versions.
 */
class ReluctantReplace {
  public:
	/**
	 * @brief Create NFT modelling a reluctant leftmost replace of regex represented by deterministic automaton @p aut
	 * to @p replacement.
	 *
	 * The most general replace operation, handling any regex as the part to be replaced.
	 * @param aut Deterministic automaton representing regex to be replaced.
	 * @param replacement Literal to replace with.
	 * @param alphabet Alphabet over which to create the NFT.
	 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p regex.
	 * @param begin_marker Symbol to be used internally as a begin marker of replaced @p regex.
	 * @return The reluctant leftmost replace NFT.
	 */
	static Nft replace_regex(
		nfa::Nfa aut,
		const Word& replacement,
		const Alphabet* alphabet,
		ReplaceMode replace_mode = ReplaceMode::All,
		Symbol begin_marker = BEGIN_MARKER
	);
	/**
	 * Create NFT modelling a reluctant leftmost replace of literal @p literal to @p replacement.
	 * @param literal Literal to replace.
	 * @param replacement Literal to replace with.
	 * @param alphabet Alphabet over which to create the NFT.
	 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p literal.
	 * @param end_marker Symbol to be used internally as an end marker marking the end of the replaced literal.
	 * @return The reluctant leftmost replace NFT.
	 */
	static Nft replace_literal(
		const Word& literal,
		const Word& replacement,
		const Alphabet* alphabet,
		ReplaceMode replace_mode = ReplaceMode::All,
		Symbol end_marker = END_MARKER
	);
	/**
	 * Create NFT modelling a reluctant leftmost replace of symbol @p from_symbol to @p replacement.
	 * @param from_symbol Symbol to replace.
	 * @param replacement Symbol to replace with.
	 * @param alphabet Alphabet over which to create the NFT.
	 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p from_symbol.
	 * @return The reluctant leftmost replace NFT.
	 * @throw std::runtime_error If @p alphabet does not contain @p from_symbol.
	 */
	static Nft replace_symbol(
		Symbol from_symbol, Symbol replacement, const Alphabet* alphabet, ReplaceMode replace_mode = ReplaceMode::All
	);
	/**
	 * Create NFT modelling a reluctant leftmost replace of symbol @p from_symbol to @p replacement.
	 * @param from_symbol Symbol to replace.
	 * @param replacement Literal to replace with.
	 * @param alphabet Alphabet over which to create the NFT.
	 * @param replace_mode Whether to replace all or just the single (the leftmost) occurrence of @p from_symbol.
	 * @return The reluctant leftmost replace NFT.
	 * @throw std::runtime_error If @p alphabet does not contain @p from_symbol.
	 */
	static Nft replace_symbol(
		Symbol from_symbol,
		const Word& replacement,
		const Alphabet* alphabet,
		ReplaceMode replace_mode = ReplaceMode::All
	);

  protected:
	static nfa::Nfa end_marker_dfa(nfa::Nfa regex);

	static Nft marker_nft(const nfa::Nfa& marker_dfa, Symbol marker);

	static nfa::Nfa generic_marker_dfa(const std::string& regex, const Alphabet* alphabet);

	static nfa::Nfa generic_marker_dfa(nfa::Nfa regex, const Alphabet* alphabet);

	static nfa::Nfa begin_marker_nfa(const std::string& regex, const Alphabet* alphabet);

	static nfa::Nfa begin_marker_nfa(nfa::Nfa regex, const Alphabet* alphabet);

	static Nft begin_marker_nft(const nfa::Nfa& marker_nfa, Symbol begin_marker);

	static Nft end_marker_dft(const nfa::Nfa& end_marker_dfa, Symbol end_marker);

	static nfa::Nfa reluctant_nfa_with_marker(const nfa::Nfa& nfa, Symbol marker, const Alphabet* alphabet);

	static Nft reluctant_leftmost_nft(
		const std::string& regex,
		const Alphabet* alphabet,
		Symbol begin_marker,
		const Word& replacement,
		ReplaceMode replace_mode
	);

	static Nft reluctant_leftmost_nft(
		nfa::Nfa nfa, const Alphabet* alphabet, Symbol begin_marker, const Word& replacement, ReplaceMode replace_mode
	);

	static Nft replace_literal_nft(
		const Word& literal,
		const Word& replacement,
		const Alphabet* alphabet,
		Symbol end_marker,
		ReplaceMode replace_mode = ReplaceMode::All
	);
};

/**
 * @name Replace transducers over interval alphabets
 *
 * Interval counterparts of the transducers above. @p alphabet holds sorted disjoint intervals without @c EPSILON
 *  and @c DONT_CARE; it may be wide, as no interval is enumerated. A result relates the same words as the
 *  transducer above over an @c EnumAlphabet of every symbol of @p alphabet, without markers.
 *
 * Shape of a result (2 levels): an identity over a symbol range is one @c JumpMode::RepeatSymbol jump between
 *  level-zero states. Every other edge reads an interval or @c EPSILON on level zero into a level-one state that
 *  writes one concrete symbol or @c EPSILON; such an interval is an independent choice, as nothing copies it.
 * @throws std::invalid_argument When @p alphabet is not as described above.
 * @{
 */

/// Identity over @p alphabet with @p num_of_levels levels: one state with one jump per interval.
nftintv::NftIntv create_identity(std::span<const nfaintv::Interval> alphabet, size_t num_of_levels = 2);

/// Identity over @p alphabet with @p from_symbol replaced with @p replacement.
nftintv::NftIntv create_identity_with_single_symbol_replace(
	std::span<const nfaintv::Interval> alphabet,
	Symbol from_symbol,
	Symbol replacement,
	ReplaceMode replace_mode = ReplaceMode::All
);

/// Identity over @p alphabet with @p from_symbol replaced with @p replacement.
/// @throws std::runtime_error When @p alphabet does not contain @p from_symbol.
nftintv::NftIntv create_identity_with_single_symbol_replace(
	std::span<const nfaintv::Interval> alphabet,
	Symbol from_symbol,
	const Word& replacement,
	ReplaceMode replace_mode = ReplaceMode::All
);

/// Reluctant leftmost replace of the regex @p aut, which is determinized when it is not deterministic.
nftintv::NftIntv replace_reluctant_regex(
	nfaintv::NfaIntv aut,
	const Word& replacement,
	std::span<const nfaintv::Interval> alphabet,
	ReplaceMode replace_mode = ReplaceMode::All
);

/// Leftmost replace of @p literal, by a KMP automaton: for a literal of length n with d distinct symbols, a
///  replacement of length m and k intervals in @p alphabet, O(n^2 d + n k + m) transitions.
nftintv::NftIntv replace_reluctant_literal(
	const Word& literal,
	const Word& replacement,
	std::span<const nfaintv::Interval> alphabet,
	ReplaceMode replace_mode = ReplaceMode::All
);

/// Replace of @p from_symbol with @p replacement.
nftintv::NftIntv replace_reluctant_single_symbol(
	Symbol from_symbol,
	Symbol replacement,
	std::span<const nfaintv::Interval> alphabet,
	ReplaceMode replace_mode = ReplaceMode::All
);

/// Replace of @p from_symbol with @p replacement.
nftintv::NftIntv replace_reluctant_single_symbol(
	Symbol from_symbol,
	const Word& replacement,
	std::span<const nfaintv::Interval> alphabet,
	ReplaceMode replace_mode = ReplaceMode::All
);

/// @}

} // namespace replace

/**
 * Noodlification of interval automata: @c seg_nfa for @c nfaintv::NfaIntv and @c nftintv::NftIntv, on symbol
 *  intervals instead of single symbols. The noodles are those of @c seg_nfa on the widened automata, up to the
 *  languages of their segments.
 */
namespace seg_nfaintv {

using NfaIntv = nfaintv::NfaIntv;
using NftIntv = nftintv::NftIntv;

/// @c seg_nfa::NoodleSegment over interval automata.
struct NoodleSegment {
	std::shared_ptr<const NfaIntv> automaton;
	State initial;

	/// The segment as an automaton of its own: @c automaton trimmed to the states reachable from @c initial.
	NfaIntv to_nfa() const;
	/// Whether the language of the segment is {ε}.
	bool is_epsilon_only() const;

	bool operator==(const NoodleSegment&) const = default;
};

using Noodle = std::vector<NoodleSegment>;
using SegmentWithEpsilonsCounter = std::pair<NoodleSegment, seg_nfa::VisitedEpsilonsCounterVector>;
using NoodleWithEpsilonsCounter = std::vector<SegmentWithEpsilonsCounter>;

/// @c seg_nfa::merge_noodles() for noodles over interval automata.
std::vector<NoodleWithEpsilonsCounter> merge_noodles(std::vector<NoodleWithEpsilonsCounter> noodles);

/**
 * @brief @c seg_nfa::noodlify_for_equation() for a sequence of left side automata and one right side automaton.
 * @note Modifies @p lhs_automata: their initial and final states are unified in place.
 */
std::vector<Noodle> noodlify_for_equation(
	const std::vector<std::reference_wrapper<NfaIntv>>& lhs_automata,
	const NfaIntv& rhs_automaton,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}}
);

/**
 * @brief @c seg_nfa::noodlify_for_equation() for both sides given as sequences of automata, with the same parameters.
 * @note Modifies the automata of both sides: their initial and final states are unified in place, each automaton
 *  once even if it occurs several times.
 */
std::vector<NoodleWithEpsilonsCounter> noodlify_for_equation(
	const std::vector<std::shared_ptr<NfaIntv>>& lhs_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& rhs_automata,
	bool include_empty = false,
	const ParameterMap& params = {{"reduce", "false"}}
);

/// @c seg_nfa::TransducerNoodleElement over interval automata.
struct TransducerNoodleElement {
	std::shared_ptr<NftIntv> transducer;
	std::shared_ptr<NfaIntv> input_aut;
	unsigned input_index;
	std::shared_ptr<NfaIntv> output_aut;
	unsigned output_index;
};

using TransducerNoodle = std::vector<TransducerNoodleElement>;

/**
 * @brief @c seg_nfa::noodlify_for_transducer() for an interval transducer.
 *
 * @p nft has two levels; besides edges between the levels it may contain @c JumpMode::RepeatSymbol identity jumps
 *  `[a,b]` from level 0 to level 0. They stay jumps throughout, so no interval is enumerated: the compositions run in
 *  @c JumpMode::RepeatSymbol mode, and the noodle transducers keep the levels of the product, so a jump stays a jump
 *  and projects to an edge `[a,b]` on either side. With jumps, @p reduce_intersection also removes the rounds
 *  (EPSILON, EPSILON) that the native composition builds; a noodle transducer may then differ from the one of
 *  @c seg_nfa on the unwound transducer in such rounds only, which relate no symbols.
 * @note Modifies @p input_automata and @p output_automata: their initial and final states are unified in place, each
 *  automaton once even if it occurs several times.
 */
std::vector<TransducerNoodle> noodlify_for_transducer(
	const std::shared_ptr<NftIntv>& nft,
	const std::vector<std::shared_ptr<NfaIntv>>& input_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& output_automata,
	bool reduce_intersection = true,
	bool use_homomorphic_heuristic = true
);

/**
 * @brief Whether the two-level transducer @p nft is for sure homomorphic: T(u.v) = T(u).T(v) for all words u, v.
 *
 * A heuristic, as in @c seg_nfa: it holds when @p nft has one state that is both its only initial and only final
 *  state, and every transition leaving another level-0 state reads EPSILON on the first level.
 */
bool is_nft_homomorphic(const NftIntv& nft);

} // namespace seg_nfaintv

} // namespace mata::applications::strings.

#endif // MATA_STRING_SOLVING_HH_.
