/* nfa-segmentation.cc -- Segmentation of NFAs
 */

#include "mata/applications/strings.hh"

#include "../../ffi/bridge/noodles.hh"
#include "../../ffi/check.hh"

using namespace mata::nfa;
using namespace mata::applications::strings;

namespace {
std::shared_ptr<const mata::ffi::Segmentation> find_cuts(const Nfa& aut, const std::set<mata::Symbol>& epsilons) {
	const std::vector<mata::Symbol> delimiters(epsilons.begin(), epsilons.end());
	mata::ffi::SegmentationOwner cuts{};
	mata::ffi::check(mata::ffi::find_segments(aut, delimiters, cuts));
	return cuts;
}

std::span<const Transition> to_span(const mata::ffi::TransitionBlock transitions) {
	return {transitions.start, transitions.size};
}
} // namespace

seg_nfa::Segmentation::Segmentation(const SegNfa& aut, const std::set<Symbol>& epsilons)
	: epsilons_{epsilons},
	  automaton_{aut},
	  cuts_{find_cuts(aut, epsilons)} {}

const std::vector<Nfa>& seg_nfa::Segmentation::get_segments() {
	if (segments_.empty()) {
		get_untrimmed_segments();
		segments_.reserve(segments_raw_.size());
		for (const auto& seg_aut : segments_raw_) { segments_.push_back(nfa::trim(seg_aut)); }
	}

	return segments_;
}

const std::vector<Nfa>& seg_nfa::Segmentation::get_untrimmed_segments() {
	if (!segments_raw_.empty()) { return segments_raw_; }

	const size_t num_of_segments{cuts_->num_segments()};
	std::vector<Nfa> segments(num_of_segments);
	for (size_t index{0}; index < num_of_segments; ++index) {
		ffi::check(cuts_->segment(automaton_, index, segments[index]));
		segments[index].alphabet = automaton_.alphabet;
		segments[index].attributes = automaton_.attributes;
	}
	segments_raw_ = std::move(segments);
	return segments_raw_;
}

const seg_nfa::VisitedEpsMap& seg_nfa::Segmentation::get_visited_eps() const {
	return visited_eps_.get([this](VisitedEpsMap& result) {
		const auto num_of_states{static_cast<State>(automaton_.num_of_states())};
		for (State state{0}; state < num_of_states; ++state) {
			const unsigned* counts{cuts_->delimiter_counts(state)};
			if (counts == nullptr) { continue; }
			VisitedEpsilonsCounterMap& counts_of_state{result[state]};
			for (const Symbol epsilon : epsilons_) { counts_of_state.emplace(epsilon, *counts++); }
		}
	});
}

std::span<const Transition> seg_nfa::Segmentation::get_epsilon_transitions(const State state) const {
	return to_span(cuts_->cuts_from(state));
}

const std::vector<std::vector<Transition>>& seg_nfa::Segmentation::get_epsilon_transitions_by_depth() const {
	return epsilon_transitions_by_depth_.get([this](std::vector<std::vector<Transition>>& depths) {
		// The last segment has no ε-transitions.
		depths.resize(cuts_->num_segments() - 1);
		for (EpsilonDepth depth{0}; depth < depths.size(); ++depth) {
			const std::span transitions{to_span(cuts_->cut(depth))};
			depths[depth].assign(transitions.begin(), transitions.end());
		}
	});
}

const seg_nfa::Segmentation::EpsilonDepthTransitions& seg_nfa::Segmentation::get_epsilon_depths() const {
	return epsilon_depth_transitions_.get([this](EpsilonDepthTransitions& depths) {
		const auto& transitions_by_depth{get_epsilon_transitions_by_depth()};
		for (EpsilonDepth depth{0}; depth < transitions_by_depth.size(); ++depth) {
			depths.emplace(depth, transitions_by_depth[depth]);
		}
	});
}

const seg_nfa::Segmentation::EpsilonDepthTransitionMap& seg_nfa::Segmentation::get_epsilon_depth_trans_map() const {
	return eps_depth_trans_map_.get([this](EpsilonDepthTransitionMap& map) {
		for (const auto& [depth, transitions] : get_epsilon_depths()) {
			for (const Transition& transition : transitions) { map[depth][transition.source].push_back(transition); }
		}
	});
}
