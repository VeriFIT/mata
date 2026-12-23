/** @file
 * @brief Noodlification of interval NFAs and NFTs: the algorithms of noodlification.cc and segmentation.cc on interval
 *  posts.
 *
 * The delimiters are the symbols EPSILON and EPSILON - 1 for equations, EPSILON - 2 and EPSILON - 3 for transducers.
 *  Interval posts never merge EPSILON or DONT_CARE (EPSILON - 1) into a neighbouring entry, but EPSILON - 2 and
 *  EPSILON - 3 may share an entry with each other or with ordinary symbols, so every reading of a delimiter splits the
 *  entry holding it.
 */

#include "mata/applications/strings.hh"
#include "mata/nfaintv/algorithms.hh"
#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"
#include "mata/utils/assert.hh"

#include "../../nfa/bisimulation-internal.hh"
#include "delimiter-chains.hh"
#include "merge-noodles.hh"
#include "reachability.hh"
#include "segment-trim.hh"

#include <algorithm>
#include <deque>
#include <limits>
#include <list>
#include <map>
#include <memory>
#include <optional>
#include <ranges>
#include <set>
#include <span>
#include <stdexcept>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace mata::applications::strings::seg_nfaintv {
namespace {

using nfaintv::Interval;
using nfaintv::IntervalPost;
using nfaintv::Limits;
using nfaintv::StateRenaming;
using nft::Level;
using seg_nfa::VisitedEpsilonsCounterVector;
using IntvDelta = nfaintv::Delta;

/**
 * Calls @p on_part with every maximal part of @p interval without a symbol of @p epsilons and @p on_epsilon with every
 *  symbol of @p epsilons in it, in ascending order of the symbols, as a symbol post of @c mata::nfa reads them.
 */
template <class OnPart, class OnEpsilon>
void split_by_epsilons(
	const Interval interval, const std::set<Symbol>& epsilons, OnPart&& on_part, OnEpsilon&& on_epsilon
) {
	uint64_t next{interval.lo};
	for (auto it{epsilons.lower_bound(interval.lo)}; it != epsilons.end() && *it <= interval.hi; ++it) {
		if (next < *it) { on_part(Interval{static_cast<Symbol>(next), *it - 1}); }
		on_epsilon(*it);
		next = uint64_t{*it} + 1;
	}
	if (next <= interval.hi) { on_part(Interval{static_cast<Symbol>(next), interval.hi}); }
}

/// @c seg_nfa::Segmentation of an interval segment automaton.
class Segmentation {
  public:
	Segmentation(const NfaIntv& aut, const std::set<Symbol>& epsilons) : epsilons_{epsilons}, automaton_{aut} {
		compute_epsilon_depths();
		split_aut_into_segments();
	}

	/// The ε-transitions grouped by their depth.
	const std::vector<std::vector<Transition>>& get_epsilon_transitions_by_depth() const {
		return epsilon_transitions_by_depth_;
	}

	/// The ε-transitions leaving @p state.
	std::span<const Transition> get_epsilon_transitions(const State state) const {
		if (state >= epsilon_transitions_of_state_.size()) { return {}; }
		const EpsilonTransitionSpan& span{epsilon_transitions_of_state_[state]};
		if (span.begin == span.end) { return {}; }
		return std::span{epsilon_transitions_by_depth_[span.depth]}.subspan(span.begin, span.end - span.begin);
	}

	/// The segments, untrimmed, over the states of the automaton.
	const std::vector<NfaIntv>& get_untrimmed_segments() const { return segments_raw_; }

	/// The ε-counters of @p state, as @c seg_nfa::process_eps_map() orders them; std::nullopt if it has none.
	std::optional<VisitedEpsilonsCounterVector> get_visited_eps(const State state) const {
		if (state >= last_eps_count_index_.size() || last_eps_count_index_[state] == no_eps_count) {
			return std::nullopt;
		}
		const auto counts{std::span{epsilon_counts_}.subspan(last_eps_count_index_[state], epsilons_.size())};
		return VisitedEpsilonsCounterVector{counts.rbegin(), counts.rend()};
	}

  private:
	struct StateDepthTuple {
		State state;
		size_t depth;
		size_t eps_index;
	};

	struct Worklist {
		std::deque<StateDepthTuple> queue;
		BoolVector queued;

		void push(const StateDepthTuple& tuple) {
			if (queued[tuple.state]) { return; }
			queued[tuple.state] = true;
			queue.push_back(tuple);
		}
	};

	struct EpsilonTransitionSpan {
		size_t depth{};
		size_t begin{};
		size_t end{};
	};

	static constexpr size_t no_eps_count{std::numeric_limits<size_t>::max()};

	const std::set<Symbol> epsilons_;
	const NfaIntv& automaton_;
	std::vector<std::vector<Transition>> epsilon_transitions_by_depth_{};
	std::vector<EpsilonTransitionSpan> epsilon_transitions_of_state_{};
	std::vector<NfaIntv> segments_raw_{};
	std::map<Symbol, size_t> epsilon_ranks_{};
	/// Counter rows packed by ε-head, starting with the all-zero row of the initial states.
	std::vector<unsigned> epsilon_counts_{};
	/// Offset of the row last written to each state, with the last write winning as in seg_nfa.
	std::vector<size_t> last_eps_count_index_{};

	void compute_epsilon_depths() {
		size_t rank{0};
		for (const Symbol epsilon : epsilons_) { epsilon_ranks_.emplace(epsilon, rank++); }
		epsilon_counts_.resize(epsilons_.size());
		const size_t num_of_states{automaton_.num_of_states()};
		last_eps_count_index_.assign(num_of_states, no_eps_count);
		epsilon_transitions_of_state_.resize(num_of_states);
		Worklist worklist{.queue = {}, .queued = BoolVector(num_of_states, false)};
		for (const State state : automaton_.initial) { worklist.push({.state = state, .depth = 0, .eps_index = 0}); }
		while (!worklist.queue.empty()) {
			const StateDepthTuple tuple{worklist.queue.front()};
			worklist.queue.pop_front();
			for (const IntervalPost::Entry& entry : automaton_.delta[tuple.state]) {
				split_by_epsilons(
					entry.interval(), epsilons_,
					[&](Interval) {
						for (const State target : entry.targets) {
							last_eps_count_index_[target] = tuple.eps_index;
							worklist.push({.state = target, .depth = tuple.depth, .eps_index = tuple.eps_index});
						}
					},
					[&](const Symbol epsilon) { handle_epsilon_transitions(tuple, epsilon, entry.targets, worklist); }
				);
			}
		}
	}

	void handle_epsilon_transitions(
		const StateDepthTuple& tuple, const Symbol epsilon, const nfaintv::Targets& targets, Worklist& worklist
	) {
		if (tuple.depth >= epsilon_transitions_by_depth_.size()) {
			epsilon_transitions_by_depth_.resize(tuple.depth + 1);
		}
		std::vector<Transition>& depth_transitions{epsilon_transitions_by_depth_[tuple.depth]};
		// Each state is expanded once and all its ε-moves are handled in a row, so its ε-transitions are contiguous.
		EpsilonTransitionSpan& span{epsilon_transitions_of_state_[tuple.state]};
		if (span.begin == span.end) {
			span = {.depth = tuple.depth, .begin = depth_transitions.size(), .end = depth_transitions.size()};
		}
		MATA_ASSERT(span.depth == tuple.depth);
		MATA_ASSERT(span.end == depth_transitions.size());

		const size_t eps_index{epsilon_counts_.size()};
		const size_t width{epsilons_.size()};
		epsilon_counts_.resize(eps_index + width);
		std::copy_n(epsilon_counts_.data() + tuple.eps_index, width, epsilon_counts_.data() + eps_index);
		++epsilon_counts_[eps_index + epsilon_ranks_.at(epsilon)];

		for (const State target : targets) {
			depth_transitions.emplace_back(tuple.state, epsilon, target);
			last_eps_count_index_[target] = eps_index;
			worklist.push({.state = target, .depth = tuple.depth + 1, .eps_index = eps_index});
		}
		span.end = depth_transitions.size();
	}

	void split_aut_into_segments() {
		const size_t num_of_segments{epsilon_transitions_by_depth_.size() + 1};
		segments_raw_.reserve(num_of_segments);
		BoolVector reached(automaton_.num_of_states(), false);
		std::vector<State> worklist{};
		for (size_t depth{0}; depth < num_of_segments; ++depth) {
			utils::SparseSet<State> initial{};
			if (depth == 0) {
				initial = automaton_.initial;
			} else {
				initial = utils::SparseSet<State>(static_cast<State>(automaton_.initial.domain_size()));
				for (const Transition& transition : epsilon_transitions_by_depth_[depth - 1]) {
					initial.insert(transition.target);
				}
			}
			utils::SparseSet<State> final{};
			if (depth + 1 == num_of_segments) {
				final = automaton_.final;
			} else {
				final = utils::SparseSet<State>(static_cast<State>(automaton_.final.domain_size()));
				for (const Transition& transition : epsilon_transitions_by_depth_[depth]) {
					final.insert(transition.source);
				}
			}

			// The part reachable from the initial states of the segment, without the ε-transitions of this depth. The
			//  other states keep empty posts, so the states are those of the automaton.
			IntvDelta delta(automaton_.delta.num_of_states());
			std::ranges::fill(reached, false);
			for (const State state : initial) {
				if (!reached[state]) {
					reached[state] = true;
					worklist.push_back(state);
				}
			}
			while (!worklist.empty()) {
				const State state{worklist.back()};
				worklist.pop_back();
				const IntervalPost& post{automaton_.delta[state]};
				if (post.empty()) { continue; }
				IntervalPost& segment_post{delta.mutable_post(state)};
				// All ε-transitions of a state have the same depth.
				if (!get_epsilon_transitions(state).empty() && epsilon_transitions_of_state_[state].depth == depth) {
					for (const IntervalPost::Entry& entry : post) {
						split_by_epsilons(
							entry.interval(), epsilons_,
							[&](const Interval part) { segment_post.append(part, entry.targets); }, [](Symbol) {}
						);
					}
				} else {
					segment_post = post;
				}
				for (const IntervalPost::Entry& entry : segment_post) {
					for (const State target : entry.targets) {
						if (!reached[target]) {
							reached[target] = true;
							worklist.push_back(target);
						}
					}
				}
			}
			segments_raw_.emplace_back(std::move(delta), std::move(initial), std::move(final));
		}
	}
};

/// A segment with the empty language, for the pairs kept with `include_empty`: a single non-final state.
std::shared_ptr<const NfaIntv> make_empty_segment_automaton() {
	NfaIntv empty{};
	empty.initial.insert(empty.add_state());
	return std::make_shared<const NfaIntv>(std::move(empty));
}

/// The segment of all initial states of trimmed @p segment, which are unified into one; std::nullopt if @p segment
///  is empty and @p include_empty is false. Non-empty @p levels, the NFT levels of the states, get the new state.
std::optional<NoodleSegment>
	make_whole_segment(NfaIntv&& segment, const bool include_empty, std::vector<Level>* const levels = nullptr) {
	if (segment.initial.empty()) {
		if (!include_empty) { return std::nullopt; }
		return NoodleSegment{.automaton = make_empty_segment_automaton(), .initial = 0};
	}
	segment.unify_initial();
	if (levels != nullptr && !levels->empty()) { levels->resize(segment.num_of_states(), nft::DEFAULT_LEVEL); }
	const State initial{*segment.initial.begin()};
	return NoodleSegment{.automaton = std::make_shared<const NfaIntv>(std::move(segment)), .initial = initial};
}

/// @p levels of the states kept through @p renaming, for @p num_of_states states.
std::vector<Level>
	renamed_levels(const std::span<const Level> levels, const StateRenaming& renaming, const size_t num_of_states) {
	std::vector<Level> result(num_of_states, nft::DEFAULT_LEVEL);
	for (const auto& [old_state, new_state] : renaming) { result[new_state] = levels[old_state]; }
	return result;
}

/// @p nft as an NFA over its per-level edges.
NfaIntv per_level_nfa(NftIntv&& nft) {
	return NfaIntv{std::move(nft.delta), std::move(nft.initial), std::move(nft.final)};
}

/// The two-level transducer whose NFA view over its per-level edges is @p aut, with @p levels.
NftIntv two_level_nft(const NfaIntv& aut, const std::span<const Level> levels) {
	std::vector<Level> all_levels(levels.begin(), levels.end());
	all_levels.resize(aut.num_of_states(), nft::DEFAULT_LEVEL);
	return NftIntv{aut.delta, aut.initial, aut.final, nft::Levels{2, std::move(all_levels)}};
}

/**
 * @brief Simulation reduction of a segment; @p levels are the NFT levels of its states, or empty for an NFA.
 *
 * The NFA view of a transducer cannot tell a level-0 jump from an edge to level 1 over the same interval, so its
 *  simulation could merge states of different levels. The NFT reduction only relates states of one level; it also
 *  gives the levels of the result in @p reduced_levels.
 */
NfaIntv reduce_segment(
	const NfaIntv& aut,
	const std::span<const Level> levels,
	StateRenaming& state_renaming,
	std::vector<Level>& reduced_levels
) {
	if (levels.empty()) { return nfaintv::algorithms::reduce_simulation(aut, state_renaming); }
	NftIntv reduced{nftintv::reduce(two_level_nft(aut, levels), &state_renaming)};
	reduced_levels.assign(reduced.levels.begin(), reduced.levels.end());
	reduced_levels.resize(reduced.num_of_states(), nft::DEFAULT_LEVEL);
	return per_level_nfa(std::move(reduced));
}

/// Calls @p emit with each initial state s of @p segment and the segment of s in one shared reduce(@p useful), where
///  @p useful is trim(segment, all initial states, final states) with the renaming @p to_useful, or std::nullopt if s
///  is not useful. See share_per_initial_state() of noodlification.cc. With the NFT @p levels of the states of
///  @p segment, returns the levels of the shared automaton.
template <class Emit>
std::vector<Level> share_per_initial_state(
	const NfaIntv& segment,
	const NfaIntv& useful,
	const StateRenaming& to_useful,
	const std::span<const Level> levels,
	Emit emit
) {
	std::vector<Level> useful_levels{};
	if (!levels.empty()) { useful_levels = renamed_levels(levels, to_useful, useful.num_of_states()); }
	StateRenaming to_reduced;
	std::vector<Level> reduced_levels{};
	const auto reduced{
		std::make_shared<const NfaIntv>(reduce_segment(useful, useful_levels, to_reduced, reduced_levels))
	};
	for (const State init_state : segment.initial) {
		if (const auto useful_init{to_useful.find(init_state)}; useful_init != to_useful.end()) {
			emit(
				init_state,
				std::optional{NoodleSegment{.automaton = reduced, .initial = to_reduced.at(useful_init->second)}}
			);
		} else {
			emit(init_state, std::optional<NoodleSegment>{});
		}
	}
	return reduced_levels;
}

/// share_per_initial_state() for the final states @p final_states of @p segment, all of them if std::nullopt.
template <class Emit>
std::vector<Level> share_per_initial_state(
	const NfaIntv& segment,
	const std::optional<std::reference_wrapper<const utils::SparseSet<State>>> final_states,
	const std::span<const Level> levels,
	Emit emit
) {
	StateRenaming to_useful;
	const NfaIntv useful{nfaintv::trim(segment, &to_useful, std::nullopt, final_states)};
	return share_per_initial_state(segment, useful, to_useful, levels, std::move(emit));
}

/**
 * @brief The NoodleEnumerator of noodlification.cc in the forward order (the one of the functions returning a
 *  vector), over interval segments.
 *
 * MultEps leaves out the segments with the language {ε} and counts the ε-transitions of a segment; Single keeps one
 *  segment per segment of the automaton and no counters, in the order of the global ε-transition odometer.
 */
class NoodleEnumerator {
  public:
	enum class Mode { MultEps, Single };

	NoodleEnumerator(
		const NfaIntv& aut,
		const std::set<Symbol>& epsilons,
		const bool include_empty,
		const Mode mode,
		const std::span<const Level> levels = {}
	)
		: segmentation_{aut, epsilons},
		  levels_(levels.begin(), levels.end()),
		  segments_{segmentation_.get_untrimmed_segments()},
		  include_empty_{include_empty},
		  mode_{mode},
		  unused_state_{static_cast<State>(aut.num_of_states())},
		  def_eps_vector_(epsilons.size(), 0) {
		if (segments_.size() == 1) {
			StateRenaming to_trimmed{};
			NfaIntv trimmed{nfaintv::trim(segments_[0], levels_.empty() ? nullptr : &to_trimmed)};
			std::vector<Level> trimmed_levels{};
			if (!levels_.empty()) { trimmed_levels = renamed_levels(levels_, to_trimmed, trimmed.num_of_states()); }
			if (auto whole{make_whole_segment(std::move(trimmed), include_empty_, &trimmed_levels)}) {
				record_levels(whole->automaton.get(), std::move(trimmed_levels));
				noodle_.emplace_back(std::move(*whole), def_eps_vector_);
				single_pending_ = true;
			}
			return;
		}

		initial_position_.assign(unused_state_, 0);
		for (size_t seg_id{1}; seg_id < segments_.size(); ++seg_id) {
			size_t position{0};
			for (const State init : segments_[seg_id].initial) { initial_position_[init] = position++; }
		}
		is_target_.assign(unused_state_, false);

		if (mode_ == Mode::Single) {
			const auto& depths{segmentation_.get_epsilon_transitions_by_depth()};
			choice_cursors_.assign(depths.size(), 0);
			choices_exhausted_ =
				std::ranges::any_of(depths, [](const auto& transitions) { return transitions.empty(); });
			return;
		}
		Frame first{.segment = 0};
		reached_.walk(segments_[0], segments_[0].initial);
		for (const State fin : segments_[0].final) {
			if (include_empty_ || reached_.contains(fin)) { first.children.emplace_back(unused_state_, fin); }
		}
		frames_.push_back(std::move(first));
	}

	NoodleEnumerator(const NoodleEnumerator&) = delete;
	NoodleEnumerator(NoodleEnumerator&&) = delete;
	NoodleEnumerator& operator=(const NoodleEnumerator&) = delete;
	NoodleEnumerator& operator=(NoodleEnumerator&&) = delete;
	~NoodleEnumerator() = default;

	/// The NFT levels of the states of a segment automaton of a noodle; empty without levels or for the empty segment.
	std::span<const Level> levels_of(const NfaIntv* const automaton) const {
		const auto found{automaton_levels_.find(automaton)};
		return found == automaton_levels_.end() ? std::span<const Level>{} : std::span<const Level>{found->second};
	}

	/// The next noodle, or std::nullopt if there is none left.
	std::optional<NoodleWithEpsilonsCounter> next() {
		if (!advance()) { return std::nullopt; }
		return noodle_;
	}

	/// The segments of the next noodle, or std::nullopt if there is none left.
	std::optional<Noodle> next_segments() {
		if (!advance()) { return std::nullopt; }
		Noodle noodle{};
		noodle.reserve(noodle_.size());
		for (const auto& segment : noodle_ | std::views::keys) { noodle.push_back(segment); }
		return noodle;
	}

  private:
	using SegmentKey = std::pair<State, State>;

	/// The shared automaton of one final state and the state of every initial state of its segment in it.
	struct Part {
		std::shared_ptr<const NfaIntv> automaton{};
		/// Indexed by the position of the initial state in its segment; Limits::max_state if it is not in the part.
		std::vector<State> state_of_initial{};
	};

	struct Frame {
		size_t segment{};
		/// The pairs (initial, final) of segment `segment` to visit.
		std::vector<SegmentKey> children{};
		/// The number of children visited so far.
		size_t next{};
	};

	struct KeysHash {
		size_t operator()(const std::vector<SegmentKey>& keys) const {
			size_t accum{utils::hash_combine(utils::HASH_SEED, keys.size())};
			for (const auto& [init, fin] : keys) {
				accum = utils::hash_combine(accum, init);
				accum = utils::hash_combine(accum, fin);
			}
			return accum;
		}
	};

	Segmentation segmentation_;
	/// The NFT levels behind the NFA view, for interval-segment reductions; empty in equation noodlification.
	const std::vector<Level> levels_;
	const std::vector<NfaIntv>& segments_;
	const bool include_empty_;
	const Mode mode_;
	/// A state not in the automaton: the initial state of the pairs of the first segment, the final of the last.
	const State unused_state_;
	const VisitedEpsilonsCounterVector def_eps_vector_;

	/// Whether noodle_ holds the noodle of a single segment not taken yet.
	bool single_pending_{false};
	/// Whether noodle_ holds a noodle the search finished.
	bool at_noodle_{false};

	std::vector<size_t> initial_position_{};
	/// Parts by their final state; the part of the last segment by unused_state_.
	std::unordered_map<State, Part> parts_{};
	/// The final states (unused_state_ in the last segment) reached from each initial state.
	std::unordered_map<State, std::vector<State>> reached_finals_{};
	std::shared_ptr<const NfaIntv> empty_automaton_{};
	/// The NFT levels of the states of each shared segment automaton, when the automaton is an NFT view.
	std::unordered_map<const NfaIntv*, std::vector<Level>> automaton_levels_{};

	void record_levels(const NfaIntv* const automaton, std::vector<Level>&& levels) {
		if (!levels_.empty() && automaton != nullptr) {
			automaton_levels_.insert_or_assign(automaton, std::move(levels));
		}
	}
	std::vector<bool> is_target_{};

	std::vector<Frame> frames_{};
	/// The cursor of the ε-transition chosen at each depth.
	std::vector<size_t> choice_cursors_{};
	bool choices_started_{false};
	/// Whether no noodle is left in the Single mode.
	bool choices_exhausted_{false};
	/// The noodle on the path of the search, without the left out segments.
	NoodleWithEpsilonsCounter noodle_{};
	/// The pairs of the segments of noodle_.
	std::vector<SegmentKey> keys_{};
	/// Whether the segment of each depth on the path is in noodle_.
	std::vector<bool> kept_{};
	size_t num_of_left_out_{0};
	std::unordered_set<std::vector<SegmentKey>, KeysHash> seen_{};

	/// Moves the search to the next noodle, which noodle_ holds until the next call; false if there is none left.
	bool advance() {
		if (segments_.size() == 1) { return std::exchange(single_pending_, false); }
		if (mode_ == Mode::Single) { return advance_permutation(); }
		if (at_noodle_) { // The last segment of the previous noodle.
			pop_segment();
			at_noodle_ = false;
		}

		while (!frames_.empty()) {
			Frame& frame{frames_.back()};
			if (frame.next == frame.children.size()) {
				frames_.pop_back();
				if (!frames_.empty()) { pop_segment(); } // The pair whose children the frame held.
				continue;
			}
			const size_t index{frame.next};
			++frame.next;
			const size_t seg_id{frame.segment};
			const auto [init, fin]{frame.children[index]};

			push_segment(seg_id, init, fin);
			if (seg_id + 1 == segments_.size()) {
				if (num_of_left_out_ == 0 || seen_.insert(keys_).second) {
					at_noodle_ = true;
					return true;
				}
				pop_segment();
				continue;
			}
			frames_.push_back(make_frame(seg_id + 1, fin));
		}
		return false;
	}

	/// The noodles in the order of the global ε-transition odometer, with the first depth changing fastest. See
	///  NoodleEnumerator::advance_permutation() of noodlification.cc.
	bool advance_permutation() {
		const auto& depths{segmentation_.get_epsilon_transitions_by_depth()};
		if (choices_exhausted_) { return false; }
		size_t depth{0};
		if (choices_started_) {
			++choice_cursors_[0];
		} else {
			choices_started_ = true;
			depth = depths.size() - 1;
		}
		while (true) {
			if (choice_cursors_[depth] == depths[depth].size()) {
				if (depth + 1 == depths.size()) {
					choices_exhausted_ = true;
					return false;
				}
				++depth;
				++choice_cursors_[depth];
			} else if (!choice_fits(depths, depth)) {
				++choice_cursors_[depth];
			} else if (depth == 0) {
				break;
			} else {
				--depth;
				choice_cursors_[depth] = 0;
			}
		}
		while (!kept_.empty()) { pop_segment(); }
		State previous_target{unused_state_};
		for (size_t seg_id{0}; seg_id < depths.size(); ++seg_id) {
			const Transition& transition{depths[seg_id][choice_cursors_[seg_id]]};
			push_segment(seg_id, previous_target, transition.source);
			previous_target = transition.target;
		}
		push_segment(depths.size(), previous_target, unused_state_);
		return true;
	}

	/// Whether the segments around the ε-transition chosen at @p depth are nonempty, given the deeper choices.
	bool choice_fits(const std::vector<std::vector<Transition>>& depths, const size_t depth) {
		if (include_empty_) { return true; }
		const Transition& transition{depths[depth][choice_cursors_[depth]]};
		const State next_source{
			depth + 1 == depths.size() ? unused_state_ : depths[depth + 1][choice_cursors_[depth + 1]].source
		};
		if (segment(depth + 1, transition.target, next_source).automaton == empty_automaton_) { return false; }
		return depth != 0 || segment(0, unused_state_, transition.source).automaton != empty_automaton_;
	}

	internal::Reachability reached_{};
	/// Per segment, built on the first part of the segment.
	std::vector<std::unique_ptr<internal::FinalTrimmer<NfaIntv>>> trimmers_{};

	const std::vector<State>& finals_reached_from(const size_t seg_id, const State init) {
		const auto [iter, inserted]{reached_finals_.try_emplace(init)};
		if (!inserted) { return iter->second; }
		const NfaIntv& segment{segments_[seg_id]};
		if (!include_empty_) { reached_.walk(segment, init); }
		const auto is_reached = [this](const State fin) { return include_empty_ || reached_.contains(fin); };
		if (seg_id + 1 == segments_.size()) {
			// One child per initial state: the pairs of the last segment reach a final state or, with include_empty,
			//  hold the empty last segment even when the segment has no final state at all.
			if (include_empty_ || std::ranges::any_of(segment.final, is_reached)) {
				iter->second.push_back(unused_state_);
			}
		} else {
			for (const State fin : segment.final) {
				if (is_reached(fin)) { iter->second.push_back(fin); }
			}
		}
		return iter->second;
	}

	Frame make_frame(const size_t seg_id, const State previous_final) {
		Frame frame{.segment = seg_id};
		std::vector<State> targets{};
		for (const Transition& transition : segmentation_.get_epsilon_transitions(previous_final)) {
			if (!is_target_[transition.target]) {
				is_target_[transition.target] = true;
				targets.push_back(transition.target);
			}
		}
		for (const State target : targets) {
			is_target_[target] = false;
			for (const State fin : finals_reached_from(seg_id, target)) { frame.children.emplace_back(target, fin); }
		}
		return frame;
	}

	const Part& part(const size_t seg_id, const State fin) {
		const auto [iter, inserted]{parts_.try_emplace(fin)};
		if (!inserted) { return iter->second; }
		Part& part{iter->second};
		const NfaIntv& segment{segments_[seg_id]};
		if (seg_id == 0) {
			StateRenaming to_trimmed{};
			const NfaIntv trimmed{trimmer(seg_id).trim(fin, &to_trimmed)};
			std::vector<Level> reduced_levels{};
			NfaIntv reduced{};
			if (levels_.empty()) {
				reduced = nfaintv::reduce(trimmed);
			} else {
				StateRenaming to_reduced{};
				reduced = reduce_segment(
					trimmed, renamed_levels(levels_, to_trimmed, trimmed.num_of_states()), to_reduced, reduced_levels
				);
			}
			if (auto whole{make_whole_segment(std::move(reduced), false, &reduced_levels)}) {
				record_levels(whole->automaton.get(), std::move(reduced_levels));
				part.automaton = whole->automaton;
				part.state_of_initial = {whole->initial};
			}
			return part;
		}
		const auto record = [&](State, std::optional<NoodleSegment>&& seg) {
			if (seg) {
				part.automaton = std::move(seg->automaton);
				part.state_of_initial.push_back(seg->initial);
			} else {
				part.state_of_initial.push_back(Limits::max_state);
			}
		};
		part.state_of_initial.reserve(segment.initial.size());
		std::vector<Level> part_levels{};
		if (seg_id + 1 < segments_.size()) {
			StateRenaming to_useful;
			const NfaIntv useful{trimmer(seg_id).trim(fin, &to_useful)};
			part_levels = share_per_initial_state(segment, useful, to_useful, levels_, record);
		} else {
			part_levels = share_per_initial_state(segment, std::nullopt, levels_, record);
		}
		record_levels(part.automaton.get(), std::move(part_levels));
		return part;
	}

	/// The trimmer of the segment @p seg_id, built on first use.
	internal::FinalTrimmer<NfaIntv>& trimmer(const size_t seg_id) {
		if (trimmers_.size() < segments_.size()) { trimmers_.resize(segments_.size()); }
		if (!trimmers_[seg_id]) {
			trimmers_[seg_id] = std::make_unique<internal::FinalTrimmer<NfaIntv>>(segments_[seg_id]);
		}
		return *trimmers_[seg_id];
	}

	NoodleSegment segment(const size_t seg_id, const State init, const State fin) {
		const Part& part_of_fin{part(seg_id, fin)};
		State state{Limits::max_state};
		if (part_of_fin.automaton != nullptr) {
			state = part_of_fin.state_of_initial[seg_id == 0 ? 0 : initial_position_[init]];
		}
		if (state != Limits::max_state) { return {.automaton = part_of_fin.automaton, .initial = state}; }
		// Only the pairs of `include_empty_` reach no final state.
		if (!empty_automaton_) { empty_automaton_ = make_empty_segment_automaton(); }
		return {.automaton = empty_automaton_, .initial = 0};
	}

	bool push_segment(const size_t seg_id, const State init, const State fin) {
		NoodleSegment seg{segment(seg_id, init, fin)};
		if (!include_empty_ && seg.automaton == empty_automaton_) { return false; }
		VisitedEpsilonsCounterVector counters{};
		if (mode_ == Mode::MultEps) {
			if (seg.is_epsilon_only()) {
				kept_.push_back(false);
				++num_of_left_out_;
				return true;
			}
			if (seg_id == 0) {
				counters = def_eps_vector_;
			} else if (auto visited{segmentation_.get_visited_eps(init)}) {
				counters = std::move(*visited);
			}
		}
		noodle_.emplace_back(std::move(seg), std::move(counters));
		keys_.emplace_back(init, fin);
		kept_.push_back(true);
		return true;
	}

	void pop_segment() {
		if (kept_.back()) {
			noodle_.pop_back();
			keys_.pop_back();
		} else {
			--num_of_left_out_;
		}
		kept_.pop_back();
	}
};

/// Unifies the initial and the final states of each of @p nfas not in @p unified_nfas, and adds it there.
void unify_initial_and_final_states(
	const std::vector<std::shared_ptr<NfaIntv>>& nfas, std::unordered_set<std::shared_ptr<NfaIntv>>& unified_nfas
) {
	for (const auto& nfa : nfas) {
		if (unified_nfas.insert(nfa).second) {
			nfa->unify_initial();
			nfa->unify_final();
		}
	}
}

/**
 * @brief The minimal DFA of @p aut when it has fewer states than @p aut, std::nullopt otherwise.
 *
 * The segments of a product follow the states of its operands, so equivalent states that simulation cannot merge
 *  multiply the noodles: Noodler's transducer inputs of hundreds of states have minimal DFAs of about ten. The subset
 *  construction stops once its macrostates hold more states than @c MINIMIZE_BUDGET times those of @p aut, which
 *  bounds it by a few passes over the transitions of @p aut. Automata below @c MINIMIZE_MIN_STATES are kept: their
 *  products stay small, and Noodler's length reasoning on the noodles is sensitive to their shape.
 */
std::optional<NfaIntv> minimal_if_smaller(const NfaIntv& aut) {
	constexpr size_t MINIMIZE_MIN_STATES{64};
	const size_t num_of_states{aut.num_of_states()};
	if (num_of_states < MINIMIZE_MIN_STATES) { return std::nullopt; }
	NfaIntv trimmed{aut};
	trimmed.trim();
	constexpr size_t MINIMIZE_BUDGET{8};
	size_t budget{MINIMIZE_BUDGET * num_of_states};
	bool completed{true};
	NfaIntv dfa{nfaintv::algorithms::determinize_classical(
		trimmed, nullptr, [&](const NfaIntv&, const State state, const StateSet& macrostate) {
			completed = state < num_of_states && macrostate.size() <= budget;
			budget -= completed ? macrostate.size() : 0;
			return completed;
		}
	)};
	if (!completed) { return std::nullopt; }
	dfa.trim();
	NfaIntv minimal{nfaintv::algorithms::minimize_hopcroft(dfa)};
	if (minimal.num_of_states() >= num_of_states) { return std::nullopt; }
	return minimal;
}

/// Each of @p nfas, or its minimal DFA when that is smaller: see minimal_if_smaller().
std::vector<std::shared_ptr<NfaIntv>> minimal_if_smaller(const std::vector<std::shared_ptr<NfaIntv>>& nfas) {
	std::vector<std::shared_ptr<NfaIntv>> result{};
	result.reserve(nfas.size());
	for (const auto& nfa : nfas) {
		std::optional<NfaIntv> minimal{minimal_if_smaller(*nfa)};
		result.push_back(minimal ? std::make_shared<NfaIntv>(std::move(*minimal)) : nfa);
	}
	return result;
}

/// Whether @p aut contributes no states, initial states, or final states to a concatenation.
bool is_empty_concatenation_operand(const NfaIntv& aut) {
	return aut.num_of_states() == 0 || aut.initial.empty() || aut.final.empty();
}

/// Concatenates @p parts over @p delimiter in one pass, as concatenate_eps_nary() of noodlification.cc.
NfaIntv concatenate_eps_nary(const std::vector<const NfaIntv*>& parts, const Symbol delimiter) {
	MATA_ASSERT(!parts.empty());
	if (parts.size() == 1) { return *parts.front(); }

	size_t num_of_states{parts.front()->num_of_states()};
	for (size_t part_index{1}; part_index < parts.size(); ++part_index) {
		const size_t next_num_of_states{parts[part_index]->num_of_states()};
		if (Limits::max_num_of_states - num_of_states < next_num_of_states) { nfa::throw_state_overflow(); }
		num_of_states += next_num_of_states;
		if (is_empty_concatenation_operand(*parts[part_index - 1]) ||
			is_empty_concatenation_operand(*parts[part_index])) {
			return NfaIntv{};
		}
	}

	NfaIntv result{};
	State offset{0};
	for (const NfaIntv* part : parts) {
		result.delta.append_shifted(part->delta, offset);
		offset = static_cast<State>(offset + part->num_of_states());
	}
	result.delta.allocate(num_of_states);
	result.initial = parts.front()->initial;
	const NfaIntv& last_part{*parts.back()};
	const State last_offset{static_cast<State>(num_of_states - last_part.num_of_states())};
	for (const State final_state : last_part.final) {
		result.final.insert(static_cast<State>(last_offset + final_state));
	}
	State lhs_offset{0};
	for (size_t part_index{1}; part_index < parts.size(); ++part_index) {
		const NfaIntv& lhs{*parts[part_index - 1]};
		const State rhs_offset{static_cast<State>(lhs_offset + lhs.num_of_states())};
		for (const State lhs_final : lhs.final) {
			for (const State rhs_initial : parts[part_index]->initial) {
				result.delta.add(
					static_cast<State>(lhs_offset + lhs_final), Interval{delimiter},
					static_cast<State>(rhs_offset + rhs_initial)
				);
			}
		}
		lhs_offset = rhs_offset;
	}
	return result;
}

NfaIntv concatenate_with(const std::vector<std::shared_ptr<NfaIntv>>& nfas, const Symbol delimiter) {
	std::vector<const NfaIntv*> parts{};
	parts.reserve(nfas.size());
	for (const auto& nfa : nfas) { parts.push_back(nfa.get()); }
	return concatenate_eps_nary(parts, delimiter);
}

/// Reduces @p product as the parameter "reduce" of noodlify_for_equation() says.
void reduce_as_params_say(NfaIntv& product, const ParameterMap& params) {
	if (!utils::haskey(params, "reduce")) { return; }
	const std::string& reduce_value{params.at("reduce")};
	if (reduce_value == "forward" || reduce_value == "bidirectional") { product = nfaintv::reduce(product); }
	if (reduce_value == "backward" || reduce_value == "bidirectional") {
		product = nfaintv::reduce(product, nullptr, {{"algorithm", "simulation"}, {"direction", "backward"}});
	}
}

/// @p product trimmed and reduced as @p params say; std::nullopt if its language is empty.
std::optional<NfaIntv> finish_product(NfaIntv&& product, const ParameterMap& params) {
	product.trim();
	// After `trim()` every state lies on an accepting path, so the language is empty iff nothing is left.
	if (product.initial.empty()) { return std::nullopt; }
	reduce_as_params_say(product, params);
	return std::move(product);
}

/// Calls `visit(delimiter, target)` for every transition of @p state of @p aut, as in noodlification.cc: delimiter 0
///  for EPSILON, 1 for EPSILON - 1, @c std::nullopt for a letter.
void for_each_transition(const NfaIntv& aut, const State state, const auto& visit) {
	static const std::set<Symbol> delimiters{EPSILON - 1, EPSILON};
	for (const IntervalPost::Entry& entry : aut.delta[state]) {
		split_by_epsilons(
			entry.interval(), delimiters,
			[&](Interval) {
				for (const State target : entry.targets) { visit(std::nullopt, target); }
			},
			[&](const Symbol delimiter) {
				const unsigned index{delimiter == EPSILON ? 0U : 1U};
				for (const State target : entry.targets) { visit(index, target); }
			}
		);
	}
}

double count_delimiter_chains(const NfaIntv& aut) {
	return internal::count_delimiter_chains(
		aut.num_of_states(), aut.initial, [&](const State state) { return aut.final.contains(state); },
		[&](const State state, const auto& visit) { for_each_transition(aut, state, visit); }
	);
}

/// As @c order_delimiters() of noodlification.cc: @p sides trimmed and reduced as @p params say, with the order of
///  adjacent delimiters that leaves the fewest noodles; std::nullopt if empty.
std::optional<NfaIntv> order_delimiters(NfaIntv&& sides, const ParameterMap& params) {
	sides.trim();
	if (sides.initial.empty()) { return std::nullopt; }
	std::optional<NfaIntv> lhs_first{
		finish_product(nfaintv::order_adjacent_markers(sides, {EPSILON, EPSILON - 1}), params)
	};
	// Without adjacent delimiters no order refuses a word, so lhs_first is nonempty.
	if (!internal::has_adjacent_delimiters(sides.num_of_states(), [&](const State state, const auto& visit) {
			for_each_transition(sides, state, visit);
		})) {
		return lhs_first;
	}
	std::optional<NfaIntv> rhs_first{
		finish_product(nfaintv::order_adjacent_markers(sides, {EPSILON - 1, EPSILON}), params)
	};
	reduce_as_params_say(sides, params);
	return internal::fewest_delimiter_chains(
		std::move(lhs_first), std::move(rhs_first), std::move(sides),
		[](const NfaIntv& aut) { return count_delimiter_chains(aut); }
	);
}

// The delimiters of transducer noodlification, as in noodlification.cc: EPSILON is the padding of transducers and
//  EPSILON - 1 their DONT_CARE.
constexpr Symbol INPUT_DELIMITER{EPSILON - 2};
constexpr Symbol OUTPUT_DELIMITER{EPSILON - 3};

/// @p nfa as a one-level transducer.
NftIntv one_level_nft(NfaIntv&& nfa) {
	return NftIntv{std::move(nfa.delta), std::move(nfa.initial), std::move(nfa.final), nft::Levels{1}};
}

/// Adds the transition (@p symbol, ..., @p symbol) as a self-loop to every state of level 0 of @p nft: as a jump when
///  @p as_jump, which is the identity on @p symbol, otherwise as a chain through new states.
void add_self_loop_for_every_default_state(NftIntv& nft, const Symbol symbol, const bool as_jump) {
	const Word word(nft.levels.num_of_levels, symbol);
	const size_t original_num_of_states{nft.num_of_states()};
	for (State state{0}; state < original_num_of_states; ++state) {
		if (nft.levels[state] != nft::DEFAULT_LEVEL) { continue; }
		if (as_jump) {
			nft.add_transition(state, symbol, state);
		} else {
			nft.insert_word(state, word, state);
		}
	}
}

/**
 * @brief Removes the rounds (EPSILON, EPSILON) between states of level 0 of the two-level @p nft, replacing them by
 *  their closure, as @c NfaIntv::remove_epsilon() does; the relation does not change.
 *
 * A round is a jump over EPSILON or an edge over EPSILON to a level-1 state followed by one over EPSILON. The native
 *  composition of identity jumps builds the former, and the latter may share its middle state with other rounds.
 *  @c nftintv::remove_epsilon(), as @c nft::remove_epsilon(), removes only two-edge rounds through a middle state of
 *  their own, so its result may still read (EPSILON, EPSILON) where the widened path does not.
 */
void remove_epsilon_rounds(NftIntv& nft) {
	const auto num_of_states{static_cast<State>(nft.num_of_states())};
	const auto is_default = [&](const State state) { return nft.levels[state] == nft::DEFAULT_LEVEL; };
	const auto epsilon_targets = [&](const State state) -> const nfaintv::Targets* {
		const IntervalPost& post{nft.delta[state]};
		if (post.empty() || !post.entries().back().interval().is_epsilon()) { return nullptr; }
		return &post.entries().back().targets;
	};
	// The targets of the rounds from @p state, a state of level 0.
	std::vector<State> round_targets{};
	const auto collect_round_targets = [&](const State state) {
		round_targets.clear();
		const nfaintv::Targets* const first{epsilon_targets(state)};
		if (first == nullptr) { return; }
		for (const State target : *first) {
			if (is_default(target)) {
				round_targets.push_back(target);
			} else if (const nfaintv::Targets* const second{epsilon_targets(target)}) {
				round_targets.insert(round_targets.end(), second->begin(), second->end());
			}
		}
	};
	bool has_round{false};
	for (State state{0}; state < num_of_states && !has_round; ++state) {
		if (!is_default(state)) { continue; }
		collect_round_targets(state);
		has_round = !round_targets.empty();
	}
	if (!has_round) { return; }

	// A middle state reached over EPSILON that also reads an ordinary symbol keeps those rounds in a copy without its
	//  EPSILON edge.
	std::vector<State> middle_copy(num_of_states, Limits::max_state);
	for (State state{0}; state < num_of_states; ++state) {
		if (is_default(state)) { continue; }
		const IntervalPost& post{nft.delta[state]};
		if (post.empty() || !post.entries().back().interval().is_epsilon() || post.size() == 1) { continue; }
		IntervalPost without_epsilon{};
		for (const IntervalPost::Entry& entry : post) {
			if (!entry.interval().is_epsilon()) { without_epsilon.append(entry.interval(), entry.targets); }
		}
		// Adding the state may move the posts.
		middle_copy[state] = nft.add_state_with_level(nft.levels[state]);
		nft.delta.mutable_post(middle_copy[state]) = std::move(without_epsilon);
	}

	nfaintv::Delta result(nft.num_of_states());
	nfaintv::IntervalPostBuilder builder{};
	BoolVector in_closure(nft.num_of_states(), false);
	std::vector<State> closure{};
	std::vector<State> worklist{};
	utils::SparseSet<State> final{nft.final};
	// The post of a state of level 0 without its rounds: EPSILON edges to middle states go to their copies.
	const auto add_without_rounds = [&](const State state) {
		for (const IntervalPost::Entry& entry : nft.delta[state]) {
			for (const State target : entry.targets) {
				if (!entry.interval().is_epsilon()) {
					builder.add(entry.interval(), target);
				} else if (is_default(target)) {
					continue; // An EPSILON jump: a round.
				} else if (target < num_of_states && middle_copy[target] != Limits::max_state) {
					builder.add(entry.interval(), middle_copy[target]);
				} else if (epsilon_targets(target) == nullptr) {
					builder.add(entry.interval(), target); // (EPSILON, x) rounds only.
				}
			}
		}
	};
	for (State state{0}; state < nft.num_of_states(); ++state) {
		if (!is_default(state)) {
			result.mutable_post(state) = nft.delta[state];
			continue;
		}
		closure.assign(1, state);
		worklist.assign(1, state);
		in_closure[state] = true;
		while (!worklist.empty()) {
			collect_round_targets(worklist.back());
			worklist.pop_back();
			for (const State target : round_targets) {
				if (!in_closure[target]) {
					in_closure[target] = true;
					closure.push_back(target);
					worklist.push_back(target);
				}
			}
		}
		for (const State member : closure) {
			in_closure[member] = false;
			if (nft.final.contains(member)) { final.insert(state); }
			add_without_rounds(member);
		}
		if (!builder.empty()) { result.mutable_post(state) = builder.build(); }
	}
	nft.delta = std::move(result);
	nft.final = std::move(final);
}

/// @c nftintv::compose() keeping the synchronization level. Identity jumps in an operand make it a
///  @c JumpMode::RepeatSymbol composition, which runs natively on such operands; without jumps it stays the
///  @c JumpMode::NoJump composition of noodlification.cc.
NftIntv compose_keeping(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const nft::CompositionNormalization normalization
) {
	const bool jumps{lhs.contains_jump_transitions() || rhs.contains_jump_transitions()};
	return nftintv::compose(
		lhs, rhs, lhs_sync_level, rhs_sync_level, false, jumps ? nft::JumpMode::RepeatSymbol : nft::JumpMode::NoJump,
		nft::CompositionMode::Auto, normalization
	);
}

/// The segment automaton of noodlify_for_transducer(): the per-level edges of the product, each delimiter one edge
///  between states of level 0, and the NFT level of every state.
struct TransducerProduct {
	NfaIntv nfa;
	std::vector<Level> levels;
};

/// The segment automaton whose noodles noodlify_for_transducer() turns into transducer noodles; std::nullopt if its
///  language is empty. See transducer_product() of noodlification.cc.
std::optional<TransducerProduct> transducer_product(
	const std::shared_ptr<NftIntv>& nft,
	const std::vector<std::shared_ptr<NfaIntv>>& given_input_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& given_output_automata,
	const bool reduce_intersection,
	const bool use_homomorphic_heuristic
) {
	if (given_input_automata.empty() || given_output_automata.empty()) { return std::nullopt; }
	const std::vector<std::shared_ptr<NfaIntv>> input_automata{minimal_if_smaller(given_input_automata)};
	const std::vector<std::shared_ptr<NfaIntv>> output_automata{minimal_if_smaller(given_output_automata)};

	std::unordered_set<std::shared_ptr<NfaIntv>> unified_nfas;
	unify_initial_and_final_states(input_automata, unified_nfas);
	unify_initial_and_final_states(output_automata, unified_nfas);

	// Concatenations of the inputs and the outputs over INPUT_DELIMITER and OUTPUT_DELIMITER. The transducer gets
	//  (delimiter, delimiter) self-loops, so that a delimiter is on both tracks together, as an ε-transition of the
	//  transducer would be. With identity jumps in the transducer, the loops are jumps too: the identity on the
	//  delimiter, which keeps the operand in the shape of the native composition.
	const NftIntv& transducer{*nft};
	NftIntv intersection;
	if (use_homomorphic_heuristic && is_nft_homomorphic(transducer)) {
		// T(I1).T(I2)...T(In) connected with INPUT_DELIMITER instead of the composition with the concatenation.
		intersection = compose_keeping(
			one_level_nft(NfaIntv{*input_automata[0]}), transducer, 0, 0, nft::CompositionNormalization::Auto
		);
		for (size_t i{1}; i < input_automata.size(); ++i) {
			NftIntv composition{compose_keeping(
				one_level_nft(NfaIntv{*input_automata[i]}), transducer, 0, 0, nft::CompositionNormalization::Auto
			)};
			intersection = nftintv::algorithms::concatenate_eps(
				std::move(intersection), std::move(composition), INPUT_DELIMITER, true
			);
		}
	} else {
		intersection = transducer;
		add_self_loop_for_every_default_state(intersection, INPUT_DELIMITER, intersection.contains_jump_transitions());
		intersection = compose_keeping(
			one_level_nft(concatenate_with(input_automata, INPUT_DELIMITER)), intersection, 0, 0,
			nft::CompositionNormalization::Trim
		);
	}
	intersection.trim();
	if (intersection.final.empty()) { return std::nullopt; }

	// INPUT_DELIMITER is an ε-transition of the output automaton too, so that it is not lost.
	NftIntv concatenated_output{one_level_nft(concatenate_with(output_automata, OUTPUT_DELIMITER))};
	for (State state{0}, num_of_states{static_cast<State>(concatenated_output.num_of_states())}; state < num_of_states;
		 ++state) {
		concatenated_output.add_transition(state, INPUT_DELIMITER, state);
	}
	add_self_loop_for_every_default_state(intersection, OUTPUT_DELIMITER, intersection.contains_jump_transitions());
	intersection = compose_keeping(concatenated_output, intersection, 0, 1, nft::CompositionNormalization::Trim);
	if (intersection.final.empty()) { return std::nullopt; }

	if (reduce_intersection) {
		// Without jumps, nftintv::remove_epsilon() leaves the rounds noodlification.cc leaves.
		if (intersection.contains_jump_transitions()) { remove_epsilon_rounds(intersection); }
		NftIntv without_epsilon{nftintv::remove_epsilon(intersection)};
		without_epsilon.trim();
		intersection = nftintv::reduce(without_epsilon);
		intersection.trim();
	}

	// A delimiter is a jump between states of level 0, or a path source -DELIMITER-> middle -DELIMITER-> target from
	//  level 0 through level 1 to level 0, which becomes one transition source -DELIMITER-> target of the NFA over the
	//  per-level edges. That NFA then is a chain of transducers connected by the delimiters.
	std::vector<Level> levels(intersection.levels.begin(), intersection.levels.end());
	levels.resize(intersection.num_of_states(), nft::DEFAULT_LEVEL);
	const std::set<Symbol> delimiters{OUTPUT_DELIMITER, INPUT_DELIMITER};
	std::map<State, std::vector<Transition>> delimiter_transitions_to_middle;
	std::map<State, std::vector<Transition>> delimiter_transitions_from_middle;
	for (State source{0}, num_of_states{static_cast<State>(intersection.num_of_states())}; source < num_of_states;
		 ++source) {
		for (const IntervalPost::Entry& entry : intersection.delta[source]) {
			split_by_epsilons(
				entry.interval(), delimiters, [](Interval) {},
				[&](const Symbol delimiter) {
					for (const State target : entry.targets) {
						if (levels[source] != nft::DEFAULT_LEVEL) {
							delimiter_transitions_from_middle[source].emplace_back(source, delimiter, target);
						} else if (levels[target] != nft::DEFAULT_LEVEL) {
							delimiter_transitions_to_middle[target].emplace_back(source, delimiter, target);
						}
					}
				}
			);
		}
	}

	NfaIntv intersection_nfa{per_level_nfa(std::move(intersection))};
	for (const auto& [middle_state, first_transitions] : delimiter_transitions_to_middle) {
		const std::vector<Transition>& second_transitions{delimiter_transitions_from_middle.at(middle_state)};
		for (const Transition& first_transition : first_transitions) {
			for (const Transition& second_transition : second_transitions) {
				MATA_ASSERT(first_transition.symbol == second_transition.symbol);
				intersection_nfa.delta.add(
					first_transition.source, Interval{first_transition.symbol}, second_transition.target
				);
			}
		}
	}
	for (const auto& transitions :
		 {std::views::values(delimiter_transitions_to_middle), std::views::values(delimiter_transitions_from_middle)}) {
		for (const std::vector<Transition>& delimiter_transitions : transitions) {
			for (const Transition& transition : delimiter_transitions) {
				intersection_nfa.delta.remove(transition.source, Interval{transition.symbol}, transition.target);
			}
		}
	}
	return TransducerProduct{.nfa = std::move(intersection_nfa), .levels = std::move(levels)};
}

NfaIntv reduce_bisimulation(NfaIntv aut) {
	const nfaintv::AlphabetPartition partition{{aut}};
	return partition.from_nfa(nfa::internal::reduce_bisimulation(partition.to_nfa(aut)));
}

/// Reduces the trimmed projection @p projected, which has EPSILON transitions only if @p has_epsilon; see projection().
NfaIntv reduced_projection(NfaIntv projected, const bool has_epsilon) {
	if (has_epsilon) { projected = nfaintv::remove_epsilon(reduce_bisimulation(std::move(projected))); }
	if (std::optional<NfaIntv> minimal{minimal_if_smaller(projected)}) { return std::move(*minimal); }
	return reduce_bisimulation(std::move(projected));
}

/**
 * @brief A least-recently-used cache of reduced_projection() keyed by its whole input, bounded by @c CAPACITY.
 *
 * Noodler noodlifies the same products again and again during its search, so equal projections recur, thousands of
 *  other projections apart. Their reduction dominates projection(); a key equal to another as a whole, not just by
 *  hash, has the same reduction.
 */
class ProjectionCache {
  public:
	using Key = std::vector<State>;

	/// The key of reduced_projection(@p projected, @p has_epsilon): everything its result can depend on.
	static Key key(const NfaIntv& projected, const bool has_epsilon) {
		Key key{};
		for (const size_t header :
			 {size_t{has_epsilon}, projected.num_of_states(), size_t{projected.delta.num_of_states()},
			  projected.initial.domain_size(), projected.final.domain_size(), projected.initial.size(),
			  projected.final.size()}) {
			key.push_back(static_cast<State>(header));
		}
		// Dense order, not sorted: the reduction may depend on it.
		key.insert(key.end(), projected.initial.begin(), projected.initial.end());
		key.insert(key.end(), projected.final.begin(), projected.final.end());
		for (State source{0}, num_of_states{static_cast<State>(projected.delta.num_of_states())};
			 source < num_of_states; ++source) {
			const IntervalPost& post{projected.delta[source]};
			key.push_back(static_cast<State>(post.size()));
			for (const IntervalPost::Entry& entry : post) {
				key.insert(key.end(), {entry.lo, entry.hi, static_cast<State>(entry.targets.size())});
				key.insert(key.end(), entry.targets.begin(), entry.targets.end());
			}
		}
		return key;
	}

	/// The cached reduction of @p key, or @c nullptr; a hit becomes the most recently used entry.
	const NfaIntv* find(const Key& key) {
		const auto it{entries_.find(key)};
		if (it == entries_.end()) { return nullptr; }
		recency_.splice(recency_.begin(), recency_, it->second.recency);
		return &it->second.reduced;
	}

	/// Caches @p reduced for @p key, which is not cached, evicting the least recently used entries beyond capacity.
	void insert(Key&& key, const NfaIntv& reduced) {
		const size_t size{key.size() + reduced.num_of_states() + 3 * reduced.delta.num_of_transitions()};
		if (size > CAPACITY) { return; }
		const auto it{entries_.emplace(std::move(key), Entry{reduced, size, {}}).first};
		recency_.push_front(&it->first);
		it->second.recency = recency_.begin();
		size_ += size;
		while (size_ > CAPACITY) {
			const auto evicted{entries_.find(*recency_.back())};
			size_ -= evicted->second.size;
			recency_.pop_back();
			entries_.erase(evicted);
		}
	}

  private:
	/// The bound of the summed sizes of the keys and the reductions, in states and interval bounds. On Noodler's
	///  transducer benchmarks, 2^23 serves 91 % of the reduction time a cache without a bound would.
	static constexpr size_t CAPACITY{size_t{1} << 23};

	struct Entry {
		NfaIntv reduced;
		size_t size;
		std::list<const Key*>::iterator recency;
	};
	std::unordered_map<Key, Entry, utils::VectorHash<State>> entries_{};
	/// The keys, the most recently used first.
	std::list<const Key*> recency_{};
	size_t size_{0};
};

/**
 * @brief The reduced projection of the two-level @p transducer to @p level, as an NFA without EPSILON.
 *
 * The language of nfa::reduce(nfa::remove_epsilon(nft::project_to(transducer, level))), as noodlification.cc builds
 *  it, built differently: every transition (x, y) becomes one edge over x or y between level-0 states, EPSILON
 *  included, and a jump [a,b] one edge over [a,b] on either side. The result is reduced before the removal of EPSILON
 *  too, which a language-preserving quotient allows as it keeps the language with EPSILON read as a letter. For
 *  Noodler's per-symbol transducers, project_to() and the EPSILON closure have tens of times more transitions than the
 *  transducer. A projection forgets the other track, so it is often far from minimal after its reductions; it is
 *  replaced by its minimal DFA when that is smaller, see minimal_if_smaller(). The reductions are
 *  cached per thread, see ProjectionCache.
 */
NfaIntv projection(const NftIntv& transducer, const Level level) {
	NfaIntv projected{transducer.num_of_states(), transducer.initial, transducer.final};
	nfaintv::IntervalPostBuilder builder{};
	bool has_epsilon{false};
	for (State source{0}, num_of_states{static_cast<State>(transducer.num_of_states())}; source < num_of_states;
		 ++source) {
		if (transducer.levels[source] != nft::DEFAULT_LEVEL) { continue; }
		for (const IntervalPost::Entry& first : transducer.delta[source]) {
			for (const State target : first.targets) {
				if (transducer.levels[target] == nft::DEFAULT_LEVEL) { // A jump: its symbol on both levels.
					has_epsilon = has_epsilon || first.interval().is_epsilon();
					builder.add(first.interval(), target);
					continue;
				}
				for (const IntervalPost::Entry& second : transducer.delta[target]) {
					const Interval label{level == 0 ? first.interval() : second.interval()};
					has_epsilon = has_epsilon || label.is_epsilon();
					builder.add(label, second.targets);
				}
			}
		}
		if (!builder.empty()) { projected.delta.mutable_post(source) = builder.build(); }
	}
	projected.trim();
	thread_local ProjectionCache cache{};
	ProjectionCache::Key key{ProjectionCache::key(projected, has_epsilon)};
	if (const NfaIntv* const cached{cache.find(key)}) { return *cached; }
	NfaIntv reduced{reduced_projection(std::move(projected), has_epsilon)};
	cache.insert(std::move(key), reduced);
	return reduced;
}

/// The transducer of @p segment, whose automaton has the NFT @p levels; empty @p levels are all level 0 (the empty
///  segment). The states keep their levels, so a jump stays a jump.
NftIntv segment_transducer(const NoodleSegment& segment, const std::span<const Level> levels) {
	StateRenaming renaming{};
	const utils::SparseSet<State> initial_states{segment.initial};
	NfaIntv trimmed{nfaintv::trim(*segment.automaton, &renaming, initial_states, std::nullopt)};
	std::vector<Level> trimmed_levels(trimmed.num_of_states(), nft::DEFAULT_LEVEL);
	if (!levels.empty()) { trimmed_levels = renamed_levels(levels, renaming, trimmed.num_of_states()); }
	return NftIntv{
		std::move(trimmed.delta), std::move(trimmed.initial), std::move(trimmed.final),
		nft::Levels{2, std::move(trimmed_levels)}
	};
}

/// Turns noodles of transducer_product() into transducer noodles; the transducer and the projections of a segment are
///  built once while any of them is held. See TransducerElements of noodlification.cc.
class TransducerElements {
  public:
	/// @p levels_of gives the NFT levels of the states of a segment automaton.
	template <class LevelsOf> TransducerNoodle make(const NoodleWithEpsilonsCounter& noodle, LevelsOf&& levels_of) {
		TransducerNoodle result;
		result.reserve(noodle.size());
		for (const auto& [segment, indices] : noodle) {
			// indices keep the index of the input/output automaton the segment is connected with
			std::weak_ptr<Element>& cached{elements_[{segment.automaton.get(), segment.initial}]};
			std::shared_ptr<Element> element{cached.lock()};
			if (element == nullptr) {
				NftIntv transducer{segment_transducer(segment, levels_of(segment.automaton.get()))};
				// The input and output automata are the projections to the input and output track.
				NfaIntv input_aut{projection(transducer, 0)};
				NfaIntv output_aut{projection(transducer, 1)};
				element = std::make_shared<Element>(std::move(transducer), std::move(input_aut), std::move(output_aut));
				cached = element;
			}
			result.push_back(
				TransducerNoodleElement{
					.transducer = std::shared_ptr<NftIntv>{element, &element->transducer},
					.input_aut = std::shared_ptr<NfaIntv>{element, &element->input_aut},
					.input_index = indices[0],
					.output_aut = std::shared_ptr<NfaIntv>{element, &element->output_aut},
					.output_index = indices[1],
				}
			);
		}
		return result;
	}

  private:
	struct Element {
		NftIntv transducer;
		NfaIntv input_aut;
		NfaIntv output_aut;
	};
	std::map<std::pair<const NfaIntv*, State>, std::weak_ptr<Element>> elements_{};
};

} // namespace

NfaIntv NoodleSegment::to_nfa() const {
	const utils::SparseSet<State> initial_states{initial};
	return nfaintv::trim(*automaton, nullptr, initial_states, std::nullopt);
}

bool NoodleSegment::is_epsilon_only() const {
	// Every state of `automaton` reaches a final state, so a state without transitions accepts ε or nothing.
	return automaton->final.contains(initial) && automaton->delta[initial].empty();
}

std::vector<Noodle> noodlify_for_equation(
	const std::vector<std::reference_wrapper<NfaIntv>>& lhs_automata,
	const NfaIntv& rhs_automaton,
	const bool include_empty,
	const ParameterMap& params
) {
	for (NfaIntv& lhs_aut : lhs_automata) {
		lhs_aut.unify_initial();
		lhs_aut.unify_final();
	}
	if (lhs_automata.empty() || rhs_automaton.is_lang_empty()) { return {}; }
	std::vector<const NfaIntv*> parts{};
	parts.reserve(lhs_automata.size());
	for (const NfaIntv& lhs_aut : lhs_automata) { parts.push_back(&lhs_aut); }
	std::optional<NfaIntv> product{
		finish_product(nfaintv::intersection(concatenate_eps_nary(parts, EPSILON), rhs_automaton), params)
	};
	if (!product) { return {}; }
	NoodleEnumerator enumerator{*product, {EPSILON}, include_empty, NoodleEnumerator::Mode::Single};
	std::vector<Noodle> noodles{};
	while (auto noodle{enumerator.next_segments()}) { noodles.push_back(std::move(*noodle)); }
	return noodles;
}

std::vector<NoodleWithEpsilonsCounter> noodlify_for_equation(
	const std::vector<std::shared_ptr<NfaIntv>>& given_lhs_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& given_rhs_automata,
	const bool include_empty,
	const ParameterMap& params
) {
	if (given_lhs_automata.empty() || given_rhs_automata.empty()) { return {}; }
	const std::vector<std::shared_ptr<NfaIntv>> lhs_automata{minimal_if_smaller(given_lhs_automata)};
	const std::vector<std::shared_ptr<NfaIntv>> rhs_automata{minimal_if_smaller(given_rhs_automata)};
	std::unordered_set<std::shared_ptr<NfaIntv>> unified_nfas;
	unify_initial_and_final_states(lhs_automata, unified_nfas);
	unify_initial_and_final_states(rhs_automata, unified_nfas);
	// The delimiters of the two sides: EPSILON and EPSILON - 1 move one side of the product only.
	NfaIntv sides{nfaintv::intersection(
		concatenate_with(lhs_automata, EPSILON), concatenate_with(rhs_automata, EPSILON - 1), EPSILON - 1
	)};
	const auto enabled{[&](const std::string& key) { return utils::haskey(params, key) && params.at(key) == "true"; }};
	std::optional<NfaIntv> product{
		enabled("order_delimiters") ? order_delimiters(std::move(sides), params)
									: finish_product(std::move(sides), params)
	};
	if (!product) { return {}; }
	NoodleEnumerator enumerator{*product, {EPSILON, EPSILON - 1}, include_empty, NoodleEnumerator::Mode::MultEps};
	std::vector<NoodleWithEpsilonsCounter> noodles{};
	while (auto noodle{enumerator.next()}) { noodles.push_back(std::move(*noodle)); }
	if (enabled("merge_noodles")) { return merge_noodles(std::move(noodles)); }
	return noodles;
}

std::vector<NoodleWithEpsilonsCounter> merge_noodles(std::vector<NoodleWithEpsilonsCounter> noodles) {
	return internal::merge_noodles(std::move(noodles), [](const NoodleSegment& lhs, const NoodleSegment& rhs) {
		return nfaintv::is_included(lhs.to_nfa(), rhs.to_nfa());
	});
}

std::vector<TransducerNoodle> noodlify_for_transducer(
	const std::shared_ptr<NftIntv>& nft,
	const std::vector<std::shared_ptr<NfaIntv>>& input_automata,
	const std::vector<std::shared_ptr<NfaIntv>>& output_automata,
	const bool reduce_intersection,
	const bool use_homomorphic_heuristic
) {
	const std::optional<TransducerProduct> product{
		transducer_product(nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic)
	};
	if (!product) { return {}; }
	NoodleEnumerator noodles{
		product->nfa, {OUTPUT_DELIMITER, INPUT_DELIMITER}, false, NoodleEnumerator::Mode::MultEps, product->levels
	};
	TransducerElements elements{};
	std::vector<TransducerNoodle> result;
	const auto levels_of = [&](const NfaIntv* const automaton) { return noodles.levels_of(automaton); };
	while (auto noodle{noodles.next()}) { result.push_back(elements.make(*noodle, levels_of)); }
	return result;
}

bool is_nft_homomorphic(const NftIntv& nft) {
	if (nft.levels.num_of_levels != 2) { return false; }
	// The only initial and the only final state must be the same state.
	if (nft.final.size() != 1 || nft.initial.size() != 1 || *nft.final.begin() != *nft.initial.begin()) {
		return false;
	}
	const State initial{*nft.initial.begin()};
	for (State state{0}, num_of_states{static_cast<State>(nft.num_of_states())}; state < num_of_states; ++state) {
		if (state == initial || nft.levels[state] != nft::DEFAULT_LEVEL) { continue; }
		// EPSILON is never merged into an ordinary entry, so any other entry reads a concrete symbol.
		for (const IntervalPost::Entry& entry : nft.delta[state]) {
			if (!entry.interval().is_epsilon()) { return false; }
		}
	}
	return true;
}

} // namespace mata::applications::strings::seg_nfaintv
