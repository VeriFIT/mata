/** @file
 * @brief nfa-noodlification.cc -- Noodlification of NFAs
 */

#include <algorithm>
#include <map>
#include <memory>
#include <random>
#include <ranges>
#include <set>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <unordered_set>
#include <utility>

#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/utils.hh"

#include "../../nfa/bisimulation-internal.hh"
#include "delimiter-chains.hh"
#include "merge-noodles.hh"
#include "reachability.hh"
#include "segment-trim.hh"

using namespace mata::applications::strings;

namespace {
/**
 * @brief Unify (as best as possible) the initial states and the final states of NFAs in @p nfas
 *
 * The unification happens only if the given automaton is not already unified, i.e. it is in @p unified_nfas.
 * We also add the newly unified automata to @p unified_nfas.
 *
 * @param[in] nfas The automata to unify
 * @param[in,out] unified_nfas The set of already unified automata
 */
void unify_initial_and_final_states(
	const std::vector<std::shared_ptr<Nfa>>& nfas, std::unordered_set<std::shared_ptr<Nfa>>& unified_nfas
) {
	for (const auto& nfa : nfas) {
		if (!unified_nfas.contains(nfa)) {
			nfa->unify_initial();
			nfa->unify_final();
			unified_nfas.insert(nfa);
		}
	}
}

/// Whether @p aut contributes no states, initial states, or final states to a concatenation.
bool is_empty_concatenation_operand(const Nfa& aut) {
	return aut.num_of_states() == 0 || aut.initial.empty() || aut.final.empty();
}

/**
 * @brief Concatenate @p parts over @p delimiter in one pass, instead of left-folding copies of the accumulator.
 *
 * Equivalent to the left fold of @c mata::nfa::algorithms::concatenate_eps with @c use_epsilon set to true: the
 *  parts keep their order, state numbering, and the arcs between every pair of neighbouring parts. A single part is
 *  copied as is; multiple parts produce a fresh automaton with default alphabet and attributes, as the fold does.
 */
Nfa concatenate_eps_nary(const std::vector<const Nfa*>& parts, const mata::Symbol delimiter) {
	MATA_ASSERT(!parts.empty());
	if (parts.size() == 1) { return Nfa{*parts.front()}; }

	// Mirror the overflow and empty-result checks of the first fold step and of every following step.
	size_t num_of_states{parts.front()->num_of_states()};
	for (size_t part_index{1}; part_index < parts.size(); ++part_index) {
		const size_t next_num_of_states{parts[part_index]->num_of_states()};
		if (mata::nfa::Limits::max_num_of_states - num_of_states < next_num_of_states) {
			mata::nfa::throw_state_overflow();
		}
		num_of_states += next_num_of_states;
		if (is_empty_concatenation_operand(*parts[part_index - 1]) ||
			is_empty_concatenation_operand(*parts[part_index])) {
			return Nfa{};
		}
	}

	Nfa result{};
	result.delta.reserve(num_of_states);
	State offset{0};
	for (const Nfa* part : parts) {
		result.delta.append_shifted(part->delta, offset);
		offset = static_cast<State>(offset + part->num_of_states());
	}
	// States used only by the initial or final sets of a part have no state post yet.
	result.delta.allocate(num_of_states);
	result.initial = parts.front()->initial;

	const Nfa& last_part{*parts.back()};
	const State last_offset{static_cast<State>(num_of_states - last_part.num_of_states())};
	for (const State final_state : last_part.final) {
		result.final.insert(static_cast<State>(last_offset + final_state));
	}

	State lhs_offset{0};
	for (size_t part_index{1}; part_index < parts.size(); ++part_index) {
		const Nfa& lhs{*parts[part_index - 1]};
		const State rhs_offset{static_cast<State>(lhs_offset + lhs.num_of_states())};
		for (const State lhs_final : lhs.final) {
			for (const State rhs_initial : parts[part_index]->initial) {
				result.delta.add(
					static_cast<State>(lhs_offset + lhs_final), delimiter, static_cast<State>(rhs_offset + rhs_initial)
				);
			}
		}
		lhs_offset = rhs_offset;
	}
	return result;
}

Nfa concatenate_with(const std::vector<std::shared_ptr<Nfa>>& nfas, const mata::Symbol delimiter) {
	std::vector<const Nfa*> parts{};
	parts.reserve(nfas.size());
	for (const std::shared_ptr<Nfa>& nfa : nfas) { parts.push_back(nfa.get()); }
	return concatenate_eps_nary(parts, delimiter);
}

/**
 * @brief Check if transducer @p nft T is for sure homomorphic, that is whether for each two words u,v, it holds T(u.v)
 * = T(u).T(v).
 *
 * @warning The check is only a heuristic, it can return false even if T is homomorphic.
 *
 * We check whether there is exactly one initial and final state (and they are the same), and every transition other
 * than those coming from the initial state have epsilon on the first tape.
 */
bool is_nft_homomorphic(const std::shared_ptr<Nft>& nft) {
	if (nft->levels.num_of_levels != 2) { return false; }

	// the only initial and the only final state must be the same state
	if (nft->final.size() != 1 || nft->initial.size() != 1 || *nft->final.begin() != *nft->initial.begin()) {
		return false;
	}

	const size_t num_of_states = nft->num_of_states();
	for (State q = 0; q < num_of_states; ++q) {
		if (nft->levels[q] == mata::nft::DEFAULT_LEVEL) {
			for (const SymbolPost& first_tape_transition : nft->delta[q]) {
				const bool first_tape_is_epsilon = (first_tape_transition.symbol == mata::nft::EPSILON);
				// there can be a concrete symbol on the first tape only on the transitions from the initial state
				if (const bool is_initial = (q == *nft->initial.begin()); !first_tape_is_epsilon && !is_initial) {
					return false;
				}
			}
		}
	}

	return true;
}

/// A segment with the empty language, for the pairs kept with `include_empty`: a single non-final state.
std::shared_ptr<const Nfa> make_empty_segment_automaton() {
	Nfa empty{};
	empty.initial.insert(empty.add_state());
	return std::make_shared<const Nfa>(std::move(empty));
}

/// The segment of all initial states of trimmed @p segment, which are unified into one; std::nullopt if @p segment
///  is empty and @p include_empty is false.
std::optional<seg_nfa::NoodleSegment> make_whole_segment(Nfa&& segment, const bool include_empty) {
	if (segment.initial.empty()) {
		if (!include_empty) { return std::nullopt; }
		return seg_nfa::NoodleSegment{.automaton = make_empty_segment_automaton(), .initial = 0};
	}
	segment.unify_initial();
	const State initial{*segment.initial.begin()};
	return seg_nfa::NoodleSegment{.automaton = std::make_shared<const Nfa>(std::move(segment)), .initial = initial};
}
} // namespace

Nfa seg_nfa::NoodleSegment::to_nfa() const {
	const utils::SparseSet<State> initial_states{initial};
	return trim(*automaton, nullptr, initial_states, std::nullopt);
}

bool seg_nfa::NoodleSegment::is_epsilon_only() const {
	// Every state of `automaton` reaches a final state, so a state without transitions accepts ε or nothing. `empty()`
	//  stops at the first non-empty symbol post; trim() and the simulation quotient create no symbol post without
	//  targets.
	return automaton->final.contains(initial) && automaton->delta[initial].empty();
}

namespace {
using FinalTrimmer = internal::FinalTrimmer<Nfa>;

/**
 * Calls @p emit with each initial state s of @p segment and the segment of s in reduce(@p useful), where @p useful is
 *  trim(segment, all initial states, final states) with the renaming @p to_useful, or std::nullopt if s is not useful.
 *
 * All segments share the one reduced automaton: trim(segment, {s}, final_states) is the part reachable from s of
 *  useful = trim(segment, all initial states, final_states), and the simulation quotient keeps the language of every
 *  state. Reducing the part of each s on its own, as done before, stores one automaton per pair although the parts of
 *  one final state overlap almost completely.
 */
template <class Emit>
void share_per_initial_state(
	const Nfa& segment,
	const Nfa& useful,
	const mata::nfa::StateRenaming& to_useful,
	const bool include_empty,
	Emit emit
) {
	mata::nfa::StateRenaming to_reduced;
	const auto reduced{std::make_shared<const Nfa>(mata::nfa::algorithms::reduce_simulation(useful, to_reduced))};
	// Trim already identified the connected states. Intersect on the smaller side unless missing pairs are needed.
	if (!include_empty && to_useful.size() < segment.initial.size()) {
		for (const auto& [state, renamed] : to_useful) {
			if (segment.initial.contains(state)) {
				emit(
					state,
					std::optional{seg_nfa::NoodleSegment{.automaton = reduced, .initial = to_reduced.at(renamed)}}
				);
			}
		}
		return;
	}
	for (const State init_state : segment.initial) {
		if (const auto useful_init{to_useful.find(init_state)}; useful_init != to_useful.end()) {
			emit(
				init_state, std::optional{seg_nfa::NoodleSegment{
								.automaton = reduced, .initial = to_reduced.at(useful_init->second)
							}}
			);
		} else {
			emit(init_state, std::optional<seg_nfa::NoodleSegment>{});
		}
	}
}

/// share_per_initial_state() for the final states @p final_states of @p segment, all of them if std::nullopt.
template <class Emit>
void share_per_initial_state(
	const Nfa& segment,
	const std::optional<std::reference_wrapper<const mata::utils::SparseSet<State>>> final_states,
	const bool include_empty,
	Emit emit
) {
	mata::nfa::StateRenaming to_useful;
	const Nfa useful{trim(segment, &to_useful, std::nullopt, final_states)};
	share_per_initial_state(segment, useful, to_useful, include_empty, std::move(emit));
}

/// share_per_initial_state() for the single final state @p final_state, trimmed by @p trimmer.
template <class Emit>
void share_per_initial_state(
	const Nfa& segment, FinalTrimmer& trimmer, const State final_state, const bool include_empty, Emit emit
) {
	mata::nfa::StateRenaming to_useful;
	const Nfa useful{trimmer.trim(final_state, &to_useful)};
	share_per_initial_state(segment, useful, to_useful, include_empty, std::move(emit));
}
} // namespace

void seg_nfa::segs_one_initial_final(
	const std::vector<Nfa>& segments,
	bool include_empty,
	const State& unused_state,
	std::map<std::pair<State, State>, NoodleSegment>& out
) {
	std::shared_ptr<const Nfa> empty_automaton{};
	const auto insert = [&](const State init_state, const State final_state, std::optional<NoodleSegment>&& segment) {
		if (segment) {
			out.insert_or_assign(std::make_pair(init_state, final_state), std::move(*segment));
		} else if (include_empty) {
			if (!empty_automaton) { empty_automaton = make_empty_segment_automaton(); }
			out.insert_or_assign(
				std::make_pair(init_state, final_state), NoodleSegment{.automaton = empty_automaton, .initial = 0}
			);
		}
	};

	for (auto iter = segments.begin(); iter != segments.end(); ++iter) {
		if (iter == segments.begin()) { // first segment will always have all initial states in noodles
			FinalTrimmer trimmer{*iter};
			for (const State final_state : iter->final) {
				insert(
					unused_state, final_state, make_whole_segment(reduce(trimmer.trim(final_state, nullptr)), false)
				);
			}
		} else if (iter + 1 == segments.end()) { // last segment will always have all final states in noodles
			share_per_initial_state(
				*iter, std::nullopt, include_empty, [&](const State init_state, std::optional<NoodleSegment>&& seg) {
					insert(init_state, unused_state, std::move(seg));
				}
			);
		} else { // the segments in-between
			FinalTrimmer trimmer{*iter};
			for (const State final_state : iter->final) {
				share_per_initial_state(
					*iter, trimmer, final_state, include_empty,
					[&](const State init_state, std::optional<NoodleSegment>&& seg) {
						insert(init_state, final_state, std::move(seg));
					}
				);
			}
		}
	}
}

namespace mata::applications::strings::seg_nfa {
using mata::Symbol;
using mata::nfa::Limits;

/**
 * Depth-first search for the noodles of a segment automaton, one noodle per call of next().
 *
 * A node of the search at depth k is a pair (initial, final) of segment k, its children the pairs of segment k + 1
 *  whose initial state is a target of an ε-transition from its final state. Leaves are noodles. Single-epsilon noodles
 *  in Forward and Reverse follow the original global ε-transition odometer, with the first depth changing fastest,
 *  but skip the choices that cannot complete a noodle. Other orders (seg_nfa::NoodleOrder) run a depth-first search
 *  with the children of every node reordered. The search holds one path, or the chosen ε-transitions, instead of a
 *  whole level of partial noodles.
 *
 * The shared automaton of a final state (see seg_nfa::NoodleSegment) is built when the search first reaches the
 *  final state, the final states that an initial state reaches when the search first reaches the initial state.
 *
 * A noodle is finished more than once by two ε-transitions with different symbols to the same target, and by two
 *  routes that differ only in left out segments with the language {ε}. Each target is visited once per final state,
 *  which removes the former; a noodle without a left out segment is then finished once, as its segments fix its
 *  route. Only the noodles with a left out segment are remembered, by the pairs of their segments, to remove the
 *  latter.
 */
class NoodleEnumerator {
  public:
	/// noodlify_mult_eps() leaves out the segments with the language {ε} and counts the ε-transitions of a segment;
	///  noodlify() keeps one segment per segment of the automaton and no counters.
	enum class Mode { MultEps, Single };

	NoodleEnumerator(
		const seg_nfa::SegNfa& aut,
		const std::set<Symbol>& epsilons,
		const bool include_empty,
		const seg_nfa::NoodleOrder order,
		const Mode mode
	)
		: segmentation_{aut, epsilons},
		  segments_{segmentation_.get_untrimmed_segments()},
		  include_empty_{include_empty},
		  order_{order},
		  mode_{mode},
		  rng_{order.seed},
		  unused_state_{static_cast<State>(aut.num_of_states())},
		  def_eps_vector_(epsilons.size(), 0) {
		if (segments_.size() == 1) {
			if (auto whole{make_whole_segment(trim(segments_[0]), include_empty_)}) {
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

		Frame first{.segment = 0};
		reach_from(segments_[0], segments_[0].initial);
		for (const State fin : segments_[0].final) {
			if (include_empty_ || reached_.contains(fin)) { first.children.emplace_back(unused_state_, fin); }
		}
		order_children(first);
		frames_.push_back(std::move(first));
		if (mode_ == Mode::Single && (order_.kind == seg_nfa::NoodleOrder::Kind::Forward ||
									  order_.kind == seg_nfa::NoodleOrder::Kind::Reverse)) {
			const auto& depths{segmentation_.get_epsilon_transitions_by_depth()};
			choice_cursors_.assign(depths.size(), 0);
			choices_exhausted_ =
				std::ranges::any_of(depths, [](const auto& transitions) { return transitions.empty(); });
		}
	}

	NoodleEnumerator(const NoodleEnumerator&) = delete;
	NoodleEnumerator(NoodleEnumerator&&) = delete;
	NoodleEnumerator& operator=(const NoodleEnumerator&) = delete;
	NoodleEnumerator& operator=(NoodleEnumerator&&) = delete;
	~NoodleEnumerator() = default;

	/// The next noodle, or std::nullopt if there is none left.
	std::optional<seg_nfa::NoodleWithEpsilonsCounter> next() {
		if (!advance()) { return std::nullopt; }
		return noodle_;
	}

	/// The segments of the next noodle, or std::nullopt if there is none left.
	std::optional<seg_nfa::Noodle> next_segments() {
		if (!advance()) { return std::nullopt; }
		seg_nfa::Noodle noodle{};
		noodle.reserve(noodle_.size());
		for (const auto& segment : noodle_ | std::views::keys) { noodle.push_back(segment); }
		return noodle;
	}

  private:
	/// Moves the search to the next noodle, which noodle_ holds until the next call; false if there is none left.
	bool advance() {
		if (segments_.size() == 1) { return std::exchange(single_pending_, false); }
		if (mode_ == Mode::Single && (order_.kind == seg_nfa::NoodleOrder::Kind::Forward ||
									  order_.kind == seg_nfa::NoodleOrder::Kind::Reverse)) {
			return advance_permutation();
		}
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

	/// Single-epsilon Forward and Reverse emit the noodles in the order of the original global ε-transition
	///  odometer, with the first depth changing fastest: by the ε-transition of the last depth first. The ε-transitions
	///  are chosen from the last depth down, each only if its segment to the choice of the next depth is nonempty.
	///  Segmentation reaches the source of every ε-transition of depth k from an initial state through ε-transitions
	///  of the lower depths, so a choice that fits always completes a noodle: the search visits no dead end, and the
	///  time to the next noodle stays polynomial even when only a few of the combinations form noodles.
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
			const Transition& transition{chosen_transition(depths, seg_id)};
			push_segment(seg_id, previous_target, transition.source);
			previous_target = transition.target;
		}
		push_segment(depths.size(), previous_target, unused_state_);
		return true;
	}

	/// The ε-transition chosen at @p depth, the choices of Reverse running backwards.
	const Transition& chosen_transition(const std::vector<std::vector<Transition>>& depths, const size_t depth) const {
		const size_t cursor{choice_cursors_[depth]};
		return depths[depth]
					 [order_.kind == seg_nfa::NoodleOrder::Kind::Reverse ? depths[depth].size() - 1 - cursor : cursor];
	}

	/// Whether the segments around the ε-transition chosen at @p depth are nonempty, given the deeper choices.
	bool choice_fits(const std::vector<std::vector<Transition>>& depths, const size_t depth) {
		if (include_empty_) { return true; }
		const Transition& transition{chosen_transition(depths, depth)};
		const State next_source{
			depth + 1 == depths.size() ? unused_state_ : chosen_transition(depths, depth + 1).source
		};
		if (segment(depth + 1, transition.target, next_source).automaton == empty_automaton_) { return false; }
		return depth != 0 || segment(0, unused_state_, transition.source).automaton != empty_automaton_;
	}

	using SegmentKey = std::pair<State, State>;

	/// The shared automaton of one final state and the state of every initial state of its segment in it.
	struct Part {
		std::shared_ptr<const Nfa> automaton{};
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
			size_t accum{mata::utils::hash_combine(mata::utils::HASH_SEED, keys.size())};
			for (const auto& [init, fin] : keys) {
				accum = mata::utils::hash_combine(accum, init);
				accum = mata::utils::hash_combine(accum, fin);
			}
			return accum;
		}
	};

	seg_nfa::Segmentation segmentation_;
	const std::vector<Nfa>& segments_;
	const bool include_empty_;
	const seg_nfa::NoodleOrder order_;
	const Mode mode_;
	std::mt19937_64 rng_;
	/// A state not in the automaton: the initial state of the pairs of the first segment, the final of the last.
	const State unused_state_;
	seg_nfa::VisitedEpsilonsCounterVector def_eps_vector_{};

	/// Whether noodle_ holds the noodle of a single segment not taken yet.
	bool single_pending_{false};
	/// Whether noodle_ holds a noodle the search finished.
	bool at_noodle_{false};

	std::vector<size_t> initial_position_{};
	/// Parts by their final state; the part of the last segment by unused_state_.
	std::unordered_map<State, Part> parts_{};
	/// The final states (unused_state_ in the last segment) reached from each initial state, in the order of the
	///  final states of its segment.
	std::unordered_map<State, std::vector<State>> reached_finals_{};
	std::shared_ptr<const Nfa> empty_automaton_{};
	std::vector<bool> is_target_{};

	std::vector<Frame> frames_{};
	/// The cursor of the ε-transition chosen at each depth.
	std::vector<size_t> choice_cursors_{};
	bool choices_started_{false};
	/// Whether no noodle is left in the single-epsilon Forward and Reverse orders.
	bool choices_exhausted_{false};
	/// The noodle on the path of the search, without the left out segments.
	seg_nfa::NoodleWithEpsilonsCounter noodle_{};
	/// The pairs of the segments of noodle_.
	std::vector<SegmentKey> keys_{};
	/// Whether the segment of each depth on the path is in noodle_.
	std::vector<bool> kept_{};
	size_t num_of_left_out_{0};
	std::unordered_set<std::vector<SegmentKey>, KeysHash> seen_{};
	/// The number of states of a shared automaton reachable from a state of it, for the orders by size.
	std::map<std::pair<const Nfa*, State>, size_t> segment_sizes_{};

	internal::Reachability reached_{};
	/// Per segment, built on the first part of the segment.
	std::vector<std::unique_ptr<FinalTrimmer>> trimmers_{};
	size_t num_of_reached_{0};

	void reach_from(const Nfa& segment, const State init) { num_of_reached_ = reached_.walk(segment, init); }

	void reach_from(const Nfa& segment, const mata::utils::SparseSet<State>& initial) {
		num_of_reached_ = reached_.walk(segment, initial);
	}

	const std::vector<State>& finals_reached_from(const size_t seg_id, const State init) {
		const auto [iter, inserted]{reached_finals_.try_emplace(init)};
		if (!inserted) { return iter->second; }
		const Nfa& segment{segments_[seg_id]};
		if (!include_empty_) { reach_from(segment, init); }
		const auto reached = [this](const State fin) { return include_empty_ || reached_.contains(fin); };
		if (seg_id + 1 == segments_.size()) {
			// One child per initial state: the pairs of the last segment reach a final state or, with include_empty,
			//  hold the empty last segment even when the segment has no final state at all.
			if (include_empty_ || std::ranges::any_of(segment.final, reached)) {
				iter->second.push_back(unused_state_);
			}
		} else {
			for (const State fin : segment.final) {
				if (reached(fin)) { iter->second.push_back(fin); }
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
		order_children(frame);
		return frame;
	}

	size_t segment_size(const seg_nfa::NoodleSegment& seg) {
		const auto [iter, inserted]{segment_sizes_.try_emplace({seg.automaton.get(), seg.initial})};
		if (inserted) {
			reach_from(*seg.automaton, seg.initial);
			iter->second = num_of_reached_;
		}
		return iter->second;
	}

	void order_children(Frame& frame) {
		using Kind = seg_nfa::NoodleOrder::Kind;
		std::vector<SegmentKey>& children{frame.children};
		switch (order_.kind) {
			case Kind::Forward:
				return;
			case Kind::Reverse:
				std::ranges::reverse(children);
				return;
			case Kind::Random:
				std::ranges::shuffle(children, rng_);
				return;
			case Kind::SmallestFirst:
			case Kind::LargestFirst: {
				std::vector<std::pair<size_t, SegmentKey>> sized{};
				sized.reserve(children.size());
				for (const auto& [init, fin] : children) {
					sized.emplace_back(segment_size(segment(frame.segment, init, fin)), SegmentKey{init, fin});
				}
				if (order_.kind == Kind::SmallestFirst) {
					std::ranges::stable_sort(sized, std::less{}, &std::pair<size_t, SegmentKey>::first);
				} else {
					std::ranges::stable_sort(sized, std::greater{}, &std::pair<size_t, SegmentKey>::first);
				}
				for (size_t i{0}; i < sized.size(); ++i) { children[i] = sized[i].second; }
				return;
			}
		}
	}

	const Part& part(const size_t seg_id, const State fin) {
		const auto [iter, inserted]{parts_.try_emplace(fin)};
		if (!inserted) { return iter->second; }
		Part& part{iter->second};
		const Nfa& segment{segments_[seg_id]};
		if (seg_id == 0) {
			if (auto whole{make_whole_segment(reduce(trimmer(seg_id).trim(fin, nullptr)), false)}) {
				part.automaton = whole->automaton;
				part.state_of_initial = {whole->initial};
			}
			return part;
		}
		// The renaming may emit connected initials out of order. Missing slots represent empty pairs.
		part.state_of_initial.assign(segment.initial.size(), Limits::max_state);
		const auto record = [&](State init, std::optional<seg_nfa::NoodleSegment>&& seg) {
			if (!seg) { return; }
			part.automaton = std::move(seg->automaton);
			part.state_of_initial[initial_position_[init]] = seg->initial;
		};
		if (seg_id + 1 < segments_.size()) {
			share_per_initial_state(segment, trimmer(seg_id), fin, false, record);
		} else {
			share_per_initial_state(segment, std::nullopt, false, record);
		}
		return part;
	}

	/// The trimmer of the segment @p seg_id, built on first use.
	FinalTrimmer& trimmer(const size_t seg_id) {
		if (trimmers_.size() < segments_.size()) { trimmers_.resize(segments_.size()); }
		if (!trimmers_[seg_id]) { trimmers_[seg_id] = std::make_unique<FinalTrimmer>(segments_[seg_id]); }
		return *trimmers_[seg_id];
	}

	seg_nfa::NoodleSegment segment(const size_t seg_id, const State init, const State fin) {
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
		seg_nfa::NoodleSegment seg{segment(seg_id, init, fin)};
		if (!include_empty_ && seg.automaton == empty_automaton_) { return false; }
		seg_nfa::VisitedEpsilonsCounterVector counters{};
		if (mode_ == Mode::MultEps) {
			if (seg.is_epsilon_only()) {
				kept_.push_back(false);
				++num_of_left_out_;
				return true;
			}
			counters = seg_id == 0 ? def_eps_vector_ : segmentation_.visited_eps_vector(init);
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
} // namespace mata::applications::strings::seg_nfa

namespace {

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
template <class T> std::generator<T> no_noodles() { co_return; }
MATA_GENERATOR_COROUTINE_END
#endif
} // namespace

std::vector<seg_nfa::Noodle> seg_nfa::noodlify(const SegNfa& aut, const Symbol epsilon, const bool include_empty) {
	NoodleEnumerator enumerator{aut, {epsilon}, include_empty, NoodleOrder{}, NoodleEnumerator::Mode::Single};
	std::vector<Noodle> noodles{};
	while (auto noodle{enumerator.next_segments()}) { noodles.push_back(std::move(*noodle)); }
	return noodles;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::Noodle>
	seg_nfa::noodlify_lazy(SegNfa aut, const Symbol epsilon, const bool include_empty, const NoodleOrder order) {
	NoodleEnumerator enumerator{aut, {epsilon}, include_empty, order, NoodleEnumerator::Mode::Single};
	while (auto noodle{enumerator.next_segments()}) { co_yield std::move(*noodle); }
}
MATA_GENERATOR_COROUTINE_END
#endif

std::vector<seg_nfa::NoodleWithEpsilonsCounter>
	seg_nfa::noodlify_mult_eps(const SegNfa& aut, const std::set<Symbol>& epsilons, bool include_empty) {
	NoodleEnumerator enumerator{aut, epsilons, include_empty, NoodleOrder{}, NoodleEnumerator::Mode::MultEps};
	std::vector<NoodleWithEpsilonsCounter> noodles{};
	while (auto noodle{enumerator.next()}) { noodles.push_back(std::move(*noodle)); }
	return noodles;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::NoodleWithEpsilonsCounter>
	seg_nfa::noodlify_mult_eps_lazy(SegNfa aut, std::set<Symbol> epsilons, bool include_empty, NoodleOrder order) {
	NoodleEnumerator enumerator{aut, epsilons, include_empty, order, NoodleEnumerator::Mode::MultEps};
	while (auto noodle{enumerator.next()}) { co_yield std::move(*noodle); }
}
MATA_GENERATOR_COROUTINE_END
#endif

namespace {
/// Reduces @p product as the parameter "reduce" of noodlify_for_equation() says.
void reduce_as_params_say(Nfa& product, const mata::nfa::ParameterMap& params) {
	if (!mata::utils::haskey(params, "reduce")) { return; }
	const std::string& reduce_value = params.at("reduce");
	if (reduce_value == "forward" || reduce_value == "bidirectional") { product = reduce(product); }
	if (reduce_value == "backward" || reduce_value == "bidirectional") {
		product = reduce(product, nullptr, {{"algorithm", "simulation"}, {"direction", "backward"}});
	}
}

/// Whether @p params sets @p key to "true".
bool is_enabled(const mata::nfa::ParameterMap& params, const std::string& key) {
	return mata::utils::haskey(params, key) && params.at(key) == "true";
}

void unify_left_side(const std::vector<std::reference_wrapper<Nfa>>& lhs_automata, const mata::nfa::ParameterMap&) {
	for (Nfa& lhs_aut : lhs_automata) {
		lhs_aut.unify_initial();
		lhs_aut.unify_final();
	}
}

void unify_left_side(const std::vector<Nfa*>& lhs_automata, const mata::nfa::ParameterMap& params) {
	if (!mata::utils::haskey(params, "reduce")) { return; }
	const std::string& reduce_value = params.at("reduce");
	if (reduce_value == "forward" || reduce_value == "backward" || reduce_value == "bidirectional") {
		for (Nfa* lhs_aut : lhs_automata) {
			lhs_aut->unify_initial();
			lhs_aut->unify_final();
		}
	}
}

/// The product of the left side, concatenated over EPSILON, and @p rhs_automaton whose noodles
///  noodlify_for_equation() computes; std::nullopt if empty. Unifies the left side automata first.
template <class LhsAutomaton>
std::optional<Nfa> left_side_product(
	const std::vector<LhsAutomaton>& lhs_automata, const Nfa& rhs_automaton, const mata::nfa::ParameterMap& params
) {
	unify_left_side(lhs_automata, params);
	if (lhs_automata.empty() || rhs_automaton.is_lang_empty()) { return std::nullopt; }

	const auto automaton = [](const LhsAutomaton& lhs_aut) -> const Nfa& {
		if constexpr (std::is_pointer_v<LhsAutomaton>) {
			return *lhs_aut;
		} else {
			return lhs_aut.get();
		}
	};
	// Automaton representing the left side concatenated over epsilon transitions.
	std::vector<const Nfa*> nfa_parts{};
	nfa_parts.reserve(lhs_automata.size());
	for (const LhsAutomaton& lhs_aut : lhs_automata) { nfa_parts.push_back(&automaton(lhs_aut)); }
	Nfa concatenated_lhs{concatenate_eps_nary(nfa_parts, mata::nfa::EPSILON)};

	Nfa product_pres_eps_trans{intersection(concatenated_lhs, rhs_automaton)};
	product_pres_eps_trans.trim();
	// After `trim()` every state lies on an accepting path, so the language is empty iff nothing is left.
	if (product_pres_eps_trans.initial.empty()) { return std::nullopt; }
	reduce_as_params_say(product_pres_eps_trans, params);
	return product_pres_eps_trans;
}
} // namespace

std::vector<seg_nfa::Noodle> seg_nfa::noodlify_for_equation(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty,
	const ParameterMap& params
) {
	const std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return {}; }
	return noodlify(*product, mata::nfa::EPSILON, include_empty);
}

std::vector<seg_nfa::Noodle> seg_nfa::noodlify_for_equation(
	const std::vector<Nfa*>& lhs_automata, const Nfa& rhs_automaton, bool include_empty, const ParameterMap& params
) {
	const std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return {}; }
	return noodlify(*product, mata::nfa::EPSILON, include_empty);
}

namespace {
/// Calls `visit(delimiter, target)` for every transition of @p state of @p aut: delimiter 0 for EPSILON, 1 for
///  EPSILON - 1, @c std::nullopt for a letter.
void for_each_transition(const Nfa& aut, const State state, const auto& visit) {
	for (const SymbolPost& symbol_post : aut.delta[state]) {
		std::optional<unsigned> delimiter{};
		if (symbol_post.symbol == mata::nfa::EPSILON) {
			delimiter = 0;
		} else if (symbol_post.symbol == mata::nfa::EPSILON - 1) {
			delimiter = 1;
		}
		for (const State target : symbol_post.targets) { visit(delimiter, target); }
	}
}

double count_delimiter_chains(const Nfa& aut) {
	return internal::count_delimiter_chains(
		aut.num_of_states(), aut.initial, [&](const State state) { return aut.final.contains(state); },
		[&](const State state, const auto& visit) { for_each_transition(aut, state, visit); }
	);
}

/**
 * The trimmed nonempty @p product reduced as @p params say, with the delimiters adjacent in a word in the order that
 *  leaves the fewest noodles: the left side's delimiter first, the right side's first, or both orders kept. Which one
 *  leaves the fewest depends on the equation, and the noodles can differ by orders of magnitude, so the delimiter
 *  transitions of each are chained and counted. Ties keep the left side's delimiter first, then the right side's.
 *  An order that empties the product (internal::fewest_delimiter_chains()) is never kept.
 */
Nfa order_delimiters(Nfa&& product, const mata::nfa::ParameterMap& params) {
	const auto ordered{[&](const std::vector<mata::Symbol>& markers) -> std::optional<Nfa> {
		Nfa result{order_adjacent_markers(product, markers)};
		if (result.is_lang_empty()) { return std::nullopt; }
		reduce_as_params_say(result, params);
		return result;
	}};
	std::optional<Nfa> lhs_first{ordered({mata::nfa::EPSILON, mata::nfa::EPSILON - 1})};
	// Without adjacent delimiters no order refuses a word, so lhs_first is nonempty.
	if (!internal::has_adjacent_delimiters(product.num_of_states(), [&](const State state, const auto& visit) {
			for_each_transition(product, state, visit);
		})) {
		return std::move(*lhs_first);
	}
	std::optional<Nfa> rhs_first{ordered({mata::nfa::EPSILON - 1, mata::nfa::EPSILON})};
	reduce_as_params_say(product, params);
	return internal::fewest_delimiter_chains(
		std::move(lhs_first), std::move(rhs_first), std::move(product),
		[](const Nfa& aut) { return count_delimiter_chains(aut); }
	);
}

/// The product of both sides of an equation whose noodles noodlify_for_equation() computes; std::nullopt if empty.
std::optional<Nfa> equation_product(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	const mata::nfa::ParameterMap& params
) {
	if (lhs_automata.empty() || rhs_automata.empty()) { return std::nullopt; }

	std::unordered_set<std::shared_ptr<Nfa>> unified_nfas; // Unify each automaton only once.
	unify_initial_and_final_states(lhs_automata, unified_nfas);
	unify_initial_and_final_states(rhs_automata, unified_nfas);

	// Automata representing the left/right side concatenated over different epsilon transitions.
	const Nfa concatenated_lhs = concatenate_with(lhs_automata, mata::nfa::EPSILON);
	const Nfa concatenated_rhs = concatenate_with(rhs_automata, mata::nfa::EPSILON - 1);

	Nfa product_pres_eps_trans{intersection(concatenated_lhs, concatenated_rhs, mata::nfa::EPSILON - 1)};
	product_pres_eps_trans.trim();

	// After `trim()` every state lies on an accepting path, so the language is empty iff nothing is left.
	if (product_pres_eps_trans.initial.empty()) { return std::nullopt; }
	if (is_enabled(params, "order_delimiters")) { return order_delimiters(std::move(product_pres_eps_trans), params); }
	reduce_as_params_say(product_pres_eps_trans, params);
	return product_pres_eps_trans;
}
} // namespace

std::vector<seg_nfa::NoodleWithEpsilonsCounter> seg_nfa::noodlify_for_equation(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty,
	const ParameterMap& params
) {
	const std::optional<Nfa> product{equation_product(lhs_automata, rhs_automata, params)};
	if (!product) { return {}; }
	std::vector<NoodleWithEpsilonsCounter> noodles{
		noodlify_mult_eps(*product, {mata::nfa::EPSILON, mata::nfa::EPSILON - 1}, include_empty)
	};
	if (is_enabled(params, "merge_noodles")) { return merge_noodles(std::move(noodles)); }
	return noodles;
}

std::vector<seg_nfa::NoodleWithEpsilonsCounter> seg_nfa::merge_noodles(std::vector<NoodleWithEpsilonsCounter> noodles) {
	return internal::merge_noodles(std::move(noodles), [](const NoodleSegment& lhs, const NoodleSegment& rhs) {
		return is_included(lhs.to_nfa(), rhs.to_nfa());
	});
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::NoodleWithEpsilonsCounter> seg_nfa::noodlify_for_equation_lazy(
	const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
) {
	std::optional<Nfa> product{equation_product(lhs_automata, rhs_automata, params)};
	if (!product) { return no_noodles<NoodleWithEpsilonsCounter>(); }
	return noodlify_mult_eps_lazy(
		std::move(*product), {mata::nfa::EPSILON, mata::nfa::EPSILON - 1}, include_empty, order
	);
}
MATA_GENERATOR_COROUTINE_END
#endif

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<seg_nfa::Noodle> seg_nfa::noodlify_for_equation_lazy(
	const std::vector<std::reference_wrapper<Nfa>>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
) {
	std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return no_noodles<Noodle>(); }
	return noodlify_lazy(std::move(*product), mata::nfa::EPSILON, include_empty, order);
}

std::generator<seg_nfa::Noodle> seg_nfa::noodlify_for_equation_lazy(
	const std::vector<Nfa*>& lhs_automata,
	const Nfa& rhs_automaton,
	bool include_empty,
	const ParameterMap& params,
	NoodleOrder order
) {
	std::optional<Nfa> product{left_side_product(lhs_automata, rhs_automaton, params)};
	if (!product) { return no_noodles<Noodle>(); }
	return noodlify_lazy(std::move(*product), mata::nfa::EPSILON, include_empty, order);
}
MATA_GENERATOR_COROUTINE_END
#endif

seg_nfa::VisitedEpsilonsCounterVector seg_nfa::process_eps_map(const VisitedEpsilonsCounterMap& eps_cnt) {
	VisitedEpsilonsCounterVector ret;
	for (auto count : std::ranges::reverse_view(eps_cnt) | std::views::values) { ret.push_back(count); }
	return ret;
}

namespace mata::applications::strings::seg_nfa {
namespace {
// delimiters, we cannot use mata::nfa::EPSILON, because that is normal mata::nfa::EPSILON which can be used in nft
// (non-preserving lengths nfts are allowed) and mata::nfa::EPSILON-1 is DONT_CARE
constexpr Symbol INPUT_DELIMITER{nfa::EPSILON - 2};
constexpr Symbol OUTPUT_DELIMITER{nfa::EPSILON - 3};

/// The segment automaton whose noodles noodlify_for_transducer() turns into transducer noodles; std::nullopt if its
///  language is empty.
std::optional<Nfa> transducer_product(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection,
	bool use_homomorphic_heuristic
) {
	if (input_automata.empty() || output_automata.empty()) { return {}; }

	// to have fewer noodles, we try to have one initial and one final state for each input/output automaton
	std::unordered_set<std::shared_ptr<Nfa>> unified_nfas;
	unify_initial_and_final_states(input_automata, unified_nfas);
	unify_initial_and_final_states(output_automata, unified_nfas);

	// concatenate input and output automata to one input/output automaton connected with
	// INPUT_DELIMITER/OUTPUT_DELIMITER
	Nfa concatenated_input = concatenate_with(input_automata, INPUT_DELIMITER);
	Nfa concatenated_output = concatenate_with(output_automata, OUTPUT_DELIMITER);

	// we will work with nfts, so we just transfer nfas to nfts
	const Nft concatenated_input_nft(std::move(concatenated_input));
	Nft concatenated_output_nft(std::move(concatenated_output));

	auto add_self_loop_for_every_default_state = [](Nft& nft, const Symbol symbol) {
		const Word sym_word(nft.levels.num_of_levels, symbol);

		const size_t original_num_of_states = nft.num_of_states();
		for (State s{0}; s < original_num_of_states; s++) {
			if (nft.levels[s] == 0) { nft.insert_word(s, sym_word, s); }
		}
	};

	// We will now construct a concatenation of nft with the input automaton on the input track
	// and then continue by intersecting with the output automaton on the output track.
	// We want to keep the delimiter in the concatenation in such a way, that if it is there,
	// then it is on both tracks of intersection together. We therefore add self loops with
	// INPUT_DELIMITER/INPUT_DELIMITER or OUTPUT_DELIMITER/OUTPUT_DELIMITER for each state
	// of the transducer, so that intersection works correctly (i.e. the delimiters behave
	// as epsilon transitions).

	Nft intersection;

	if (use_homomorphic_heuristic && is_nft_homomorphic(nft)) {
		// For the case that input nft T is homomorphic, i.e., for each two words u,v, we have T(u.v) = T(u).T(v),
		// we can do the following optimization. Let I1, ..., In be the input automata. Because T is homomorphic,
		// we can take the concatenation T(I1).T(I2)...T(In) connected with INPUT_DELIMITER instead of computing
		// the composition with concatenated_input_nft.
		mata::nft::Nft concatenation{
			mata::nft::compose(mata::nft::Nft(*input_automata[0]), *nft, 0, 0, false, mata::nft::JumpMode::NoJump)
		};
		for (size_t i = 1; i < input_automata.size(); ++i) {
			Nft composition =
				mata::nft::compose(mata::nft::Nft(*input_automata[i]), *nft, 0, 0, false, mata::nft::JumpMode::NoJump);
			concatenation = mata::nft::algorithms::concatenate_eps(
				std::move(concatenation), std::move(composition), INPUT_DELIMITER, true
			);
		}
		intersection = std::move(concatenation);
	} else {
		intersection = *nft;
		// we intersect input nfa with nft on the input track, but we need to add INPUT_DELIMITER as an "epsilon
		// transition" of nft
		add_self_loop_for_every_default_state(intersection, INPUT_DELIMITER);

		intersection = mata::nft::compose(
			concatenated_input_nft, intersection, 0, 0, false, mata::nft::JumpMode::NoJump,
			mata::nft::CompositionMode::Auto, mata::nft::CompositionNormalization::Trim
		);
	}
	intersection.trim();

	if (intersection.final.empty()) { return {}; }

	// We intersect output nfa with nft on the output track, but we need to add OUTPUT_DELIMITER as an
	//  "epsilon transition" of nft.
	// We also need to INPUT_DELIMITER as "epsilon transition" of the output nfa, so that we do not lose it.
	add_self_loop_for_every_default_state(concatenated_output_nft, INPUT_DELIMITER);
	add_self_loop_for_every_default_state(intersection, OUTPUT_DELIMITER);
	intersection = mata::nft::compose(
		concatenated_output_nft, intersection, 0, 1, false, mata::nft::JumpMode::NoJump,
		mata::nft::CompositionMode::Auto, mata::nft::CompositionNormalization::Trim
	);

	if (intersection.final.empty()) { return {}; }

	// we assume that the operations did not add jump transitions
	MATA_ASSERT(!intersection.contains_jump_transitions());

	if (reduce_intersection) {
		Nft without_epsilon{mata::nft::remove_epsilon(intersection)};
		without_epsilon.trim();
		intersection = mata::nft::reduce(without_epsilon);
		intersection.trim();
	}

	// Delimiters are always on both tracks together, but we want it to become
	// a jump transition, so that noodlify_mult_eps works correctly.
	// To be more precise, in the nfa representation of the transducer, we will
	// have transitions of the form
	//     source ---DELIMITER---> middle ---DELIMITER---> target
	// where source and target are level 0 states (input track) and middle
	// will be a level 1 state (output track).
	std::map<State, std::vector<Transition>> middle_state_to_delimiter_transition_as_target;
	// maps middle state to each "source ---DELIMITER---> middle" transition
	std::map<State, std::vector<Transition>> middle_state_to_delimiter_transition_as_source;
	// maps middle state to each "middle ---DELIMITER---> target" transition
	for (const Transition& trans : intersection.delta.transitions()) {
		if (trans.symbol == INPUT_DELIMITER || trans.symbol == OUTPUT_DELIMITER) {
			if (intersection.levels[trans.source] == nft::DEFAULT_LEVEL) {
				// source ---DELIMITER---> middle
				middle_state_to_delimiter_transition_as_target[trans.target].push_back(trans);
			} else {
				// middle ---DELIMITER---> target
				middle_state_to_delimiter_transition_as_source[trans.source].push_back(trans);
			}
		}
	}

	// we now take the nfa representation and remove all the transitions
	//     source ---DELIMITER---> middle
	//     middle ---DELIMITER---> target
	// and replace it with one transition
	//     source ---DELIMITER---> target
	Nfa intersection_nfa{intersection.to_nfa_move()};
	// add "source ---DELIMITER---> target" transitions
	for (const auto& [middle_state, first_transitions] : middle_state_to_delimiter_transition_as_target) {
		const std::vector<Transition>& second_transitions =
			middle_state_to_delimiter_transition_as_source.at(middle_state);
		for (const Transition& first_transition : first_transitions) {
			for (const Transition& second_transition : second_transitions) {
				MATA_ASSERT(first_transition.symbol == second_transition.symbol);
				intersection_nfa.delta.add(first_transition.source, first_transition.symbol, second_transition.target);
			}
		}
	}
	// remove "source ---DELIMITER---> middle" transitions
	for (const auto& first_transitions : middle_state_to_delimiter_transition_as_target | std::views::values) {
		for (const Transition& first_transition : first_transitions) {
			intersection_nfa.delta.remove(first_transition);
		}
	}
	// remove "middle ---DELIMITER---> target" transitions
	for (const auto& second_transitions : middle_state_to_delimiter_transition_as_source | std::views::values) {
		for (const Transition& second_transition : second_transitions) {
			intersection_nfa.delta.remove(second_transition);
		}
	}

	// intersection_nfa should now be an NFA that has NFT segments, where segments are divided by
	// delimiters. We would have something like
	//    NFT1  ----possibly multiple transitions with the same delimiter symbols---> NFT2 --->....
	// We can therefore use noodlify_mult_eps, to get noodles, where each NFTi is connected with the
	// next one by one selected delimiter transition. Furthermore, we have only the nfa representation
	// NFAi of NFTi, therefore, we need to add the levels. That is easy because we assume each NFTi
	// does not contain long jumps, therefore every other state of NFAi should have the same level.
	// That is, it should be either 0 or 1, starting with 0 for initials.
	return intersection_nfa;
}

/// Turns noodles of transducer_product() into transducer noodles. The transducer and the projections of a segment are
///  built once while any of them is held, so the noodles that are alive at once share them.
class TransducerElements {
  public:
	TransducerNoodle make(const NoodleWithEpsilonsCounter& noodle) {
		TransducerNoodle result;
		result.reserve(noodle.size());
		for (const auto& [segment, indices] : noodle) {
			// indices keep the index of the input/output automaton the segment is connected with
			std::weak_ptr<Element>& cached{elements_[{segment.automaton.get(), segment.initial}]};
			std::shared_ptr<Element> element{cached.lock()};
			if (element == nullptr) {
				// We need to create NFTi, therefore we add levels to NFAi by simple DFS which adds to each state
				// the level opposite of the level of the previous state.
				Nft transducer{nft::builder::from_nfa_with_levels_advancing(segment.to_nfa(), 2)};
				// The languages of the input/output automata are the projections to the input/output track. On
				//  Noodler's transducer benchmarks, simulation merged no state of a projection that bisimulation did
				//  not, at about three times the cost.
				Nfa input_aut{nfa::internal::reduce_bisimulation(
					nfa::remove_epsilon(nft::project_to(transducer, 0).to_nfa_move())
				)};
				Nfa output_aut{nfa::internal::reduce_bisimulation(
					nfa::remove_epsilon(nft::project_to(transducer, 1).to_nfa_move())
				)};
				element = std::make_shared<Element>(std::move(transducer), std::move(input_aut), std::move(output_aut));
				cached = element;
			}
			// The three share the lifetime of `element`, which `cached` observes.
			result.emplace_back(
				std::shared_ptr<Nft>{element, &element->transducer}, std::shared_ptr<Nfa>{element, &element->input_aut},
				indices[0], std::shared_ptr<Nfa>{element, &element->output_aut}, indices[1]
			);
		}
		return result;
	}

  private:
	struct Element {
		Nft transducer;
		Nfa input_aut;
		Nfa output_aut;
	};
	/// Segments of different pairs may share their automaton and state, and with them the element.
	std::map<std::pair<const Nfa*, State>, std::weak_ptr<Element>> elements_{};
};

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<TransducerNoodle> transducer_noodles(Nfa product, const NoodleOrder order) {
	NoodleEnumerator noodles{
		product, {INPUT_DELIMITER, OUTPUT_DELIMITER}, false, order, NoodleEnumerator::Mode::MultEps
	};
	TransducerElements elements{};
	while (auto noodle{noodles.next()}) { co_yield elements.make(*noodle); }
}
MATA_GENERATOR_COROUTINE_END
#endif
} // namespace

std::vector<TransducerNoodle> noodlify_for_transducer(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection,
	bool use_homomorphic_heuristic
) {
	const std::optional<Nfa> product{
		transducer_product(nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic)
	};
	if (!product) { return {}; }
	NoodleEnumerator noodles{
		*product, {INPUT_DELIMITER, OUTPUT_DELIMITER}, false, NoodleOrder{}, NoodleEnumerator::Mode::MultEps
	};
	TransducerElements elements{};
	std::vector<TransducerNoodle> result;
	while (auto noodle{noodles.next()}) { result.push_back(elements.make(*noodle)); }
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<TransducerNoodle> noodlify_for_transducer_lazy(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& input_automata,
	const std::vector<std::shared_ptr<Nfa>>& output_automata,
	bool reduce_intersection,
	bool use_homomorphic_heuristic,
	NoodleOrder order
) {
	std::optional<Nfa> product{
		transducer_product(nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic)
	};
	if (!product) { return no_noodles<TransducerNoodle>(); }
	return transducer_noodles(std::move(*product), order);
}
MATA_GENERATOR_COROUTINE_END
#endif

namespace {
#if MATA_HAS_GENERATOR_SUPPORT
template <class T> utils::LazyGenerator<T>* heap_generator(std::generator<T>&& generator) {
	return new utils::LazyGenerator<T>{std::move(generator)};
}

// A coroutine copies its by-value parameters into its frame, but keeps its by-reference ones as references. The
//  bindings create a generator in one call and take the noodles from it in later ones, so every argument the
//  reference-based lazy noodlification functions read after their first suspension has to be owned by a frame that
//  outlives the call: these coroutines own their arguments and drive those functions from their own frame.
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<Noodle> owned_noodles(
	std::vector<std::shared_ptr<Nfa>> lhs_automata,
	std::shared_ptr<Nfa> rhs_automaton,
	ParameterMap params,
	const bool include_empty,
	const NoodleOrder order
) {
	std::vector<Nfa*> lhs_pointers;
	lhs_pointers.reserve(lhs_automata.size());
	for (const std::shared_ptr<Nfa>& lhs_aut : lhs_automata) { lhs_pointers.push_back(lhs_aut.get()); }
	for (Noodle noodle : noodlify_for_equation_lazy(lhs_pointers, *rhs_automaton, include_empty, params, order)) {
		co_yield std::move(noodle);
	}
}

std::generator<NoodleWithEpsilonsCounter> owned_noodles(
	std::vector<std::shared_ptr<Nfa>> lhs_automata,
	std::vector<std::shared_ptr<Nfa>> rhs_automata,
	ParameterMap params,
	const bool include_empty,
	const NoodleOrder order
) {
	for (NoodleWithEpsilonsCounter noodle :
		 noodlify_for_equation_lazy(lhs_automata, rhs_automata, include_empty, params, order)) {
		co_yield std::move(noodle);
	}
}

std::generator<TransducerNoodle> owned_noodles(
	std::shared_ptr<Nft> nft,
	std::vector<std::shared_ptr<Nfa>> input_automata,
	std::vector<std::shared_ptr<Nfa>> output_automata,
	const bool reduce_intersection,
	const bool use_homomorphic_heuristic,
	const NoodleOrder order
) {
	for (TransducerNoodle noodle : noodlify_for_transducer_lazy(
			 nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic, order
		 )) {
		co_yield std::move(noodle);
	}
}
MATA_GENERATOR_COROUTINE_END
#else
[[noreturn]] void no_generator_support(const std::string& function) {
	throw std::runtime_error("mata was built without std::generator support, " + function + "() is unavailable");
}
#endif
} // namespace

utils::LazyGenerator<Noodle>* noodlify_lazy_ptr(
	[[maybe_unused]] const SegNfa& aut,
	[[maybe_unused]] const Symbol epsilon,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(noodlify_lazy(aut, epsilon, include_empty, order));
#else
	no_generator_support("noodlify_lazy");
#endif
}

utils::LazyGenerator<NoodleWithEpsilonsCounter>* noodlify_mult_eps_lazy_ptr(
	[[maybe_unused]] const SegNfa& aut,
	[[maybe_unused]] const std::set<Symbol>& epsilons,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(noodlify_mult_eps_lazy(aut, epsilons, include_empty, order));
#else
	no_generator_support("noodlify_mult_eps_lazy");
#endif
}

utils::LazyGenerator<Noodle>* noodlify_for_equation_lazy_ptr(
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	[[maybe_unused]] const std::shared_ptr<Nfa>& rhs_automaton,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const ParameterMap& params,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(owned_noodles(lhs_automata, rhs_automaton, params, include_empty, order));
#else
	no_generator_support("noodlify_for_equation_lazy");
#endif
}

utils::LazyGenerator<NoodleWithEpsilonsCounter>* noodlify_for_equation_lazy_ptr(
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& lhs_automata,
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& rhs_automata,
	[[maybe_unused]] const bool include_empty,
	[[maybe_unused]] const ParameterMap& params,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(owned_noodles(lhs_automata, rhs_automata, params, include_empty, order));
#else
	no_generator_support("noodlify_for_equation_lazy");
#endif
}

utils::LazyGenerator<TransducerNoodle>* noodlify_for_transducer_lazy_ptr(
	[[maybe_unused]] const std::shared_ptr<Nft>& nft,
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& input_automata,
	[[maybe_unused]] const std::vector<std::shared_ptr<Nfa>>& output_automata,
	[[maybe_unused]] const bool reduce_intersection,
	[[maybe_unused]] const bool use_homomorphic_heuristic,
	[[maybe_unused]] const NoodleOrder order
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return heap_generator(
		owned_noodles(nft, input_automata, output_automata, reduce_intersection, use_homomorphic_heuristic, order)
	);
#else
	no_generator_support("noodlify_for_transducer_lazy");
#endif
}
} // namespace mata::applications::strings::seg_nfa
