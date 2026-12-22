/** @file
 * @brief Strongly connected components of an epsilon graph and the closure posts built over them, shared by the
 *  epsilon removals of all automata kinds.
 */

#ifndef MATA_SRC_EPSILON_COMPONENTS_HH_
#define MATA_SRC_EPSILON_COMPONENTS_HH_

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <ranges>
#include <span>
#include <vector>

#include "mata/types.hh"
#include "mata/utils/sparse-set.hh"
#include "mata/utils/utils.hh"

namespace mata::internal {

/// Marks a state that is in no epsilon component.
constexpr uint32_t NO_COMPONENT{std::numeric_limits<uint32_t>::max()};

/// The strongly connected components of an epsilon graph over the states with an epsilon successor.
struct EpsilonComponents {
	std::vector<State> members{}; ///< States grouped by component.
	std::vector<size_t> ends{}; ///< End of each component in @c members.
	std::vector<uint32_t> component_of{}; ///< Component of each state with an epsilon successor, else NO_COMPONENT.

	size_t size() const { return ends.size(); }
	std::span<const State> members_of(const size_t component) const {
		const size_t begin{component == 0 ? 0 : ends[component - 1]};
		return {members.data() + begin, ends[component] - begin};
	}
};

/**
 * @brief The components of the epsilon graph @p successors by iterative Tarjan's algorithm: a component comes after
 *  every component it reaches.
 *
 * @p successors holds the epsilon successors of each state, @c nullptr for a state without an epsilon move. Those
 *  states are left out, as they are singleton components that need no work.
 */
template <typename Targets>
EpsilonComponents find_epsilon_components(const std::span<const Targets* const> successors) {
	constexpr uint32_t unvisited{std::numeric_limits<uint32_t>::max()};
	const size_t num_of_states{successors.size()};
	const auto has_successors{[&](const State state) { return state < num_of_states && successors[state] != nullptr; }};

	EpsilonComponents components;
	components.component_of.assign(num_of_states, NO_COMPONENT);
	std::vector<uint32_t> index(num_of_states, unvisited);
	std::vector<uint32_t> low(num_of_states, 0);
	std::vector<State> stack;
	struct Frame {
		State state;
		std::ptrdiff_t next_target;
	};
	std::vector<Frame> frames;
	uint32_t next_index{0};
	const auto visit{[&](const State state) {
		index[state] = next_index;
		low[state] = next_index;
		++next_index;
		stack.push_back(state);
		frames.push_back({.state = state, .next_target = 0});
	}};

	for (State root{0}; root < num_of_states; ++root) {
		if (!has_successors(root) || index[root] != unvisited) { continue; }
		visit(root);
		while (!frames.empty()) {
			Frame& frame{frames.back()};
			const Targets& targets{*successors[frame.state]};
			if (frame.next_target < std::ranges::ssize(targets)) {
				const State target{std::ranges::begin(targets)[frame.next_target]};
				++frame.next_target;
				if (!has_successors(target)) { continue; }
				if (index[target] == unvisited) {
					visit(target);
				} else if (components.component_of[target] == NO_COMPONENT) {
					low[frame.state] = std::min(low[frame.state], index[target]);
				}
				continue;
			}
			const State state{frame.state};
			frames.pop_back();
			if (!frames.empty()) { low[frames.back().state] = std::min(low[frames.back().state], low[state]); }
			if (low[state] != index[state]) { continue; }
			const auto component{static_cast<uint32_t>(components.size())};
			State member{};
			do {
				member = stack.back();
				stack.pop_back();
				components.component_of[member] = component;
				components.members.push_back(member);
			} while (member != state);
			components.ends.push_back(components.members.size());
		}
	}
	return components;
}

/**
 * @brief Builds the closure post of every component of the epsilon graph @p successors and adds the states whose
 *  closure holds a final state to @p final.
 *
 * All states of a component have the same closure. Its post unites the own posts of its members and the posts of the
 *  states their epsilon successors lead to, where a successor in a component stands for the closure post of that
 *  component, which Tarjan's order finishes first. So every closure post is merged once.
 *
 * @param add_own Called with a member: adds the transitions of its own post that the closure keeps.
 * @param add_post Called with a state and whether it is the first member of a finished component: adds the closure
 *  post of that component, or else the own post of the state, which has no epsilon successor.
 * @param write Called with the members of a component: writes the united post to each of them.
 */
template <typename Targets, typename AddOwn, typename AddPost, typename Write>
void unite_epsilon_closures(
	const std::span<const Targets* const> successors,
	utils::SparseSet<State>& final,
	AddOwn&& add_own,
	AddPost&& add_post,
	Write&& write
) {
	const EpsilonComponents components{find_epsilon_components(successors)};
	if (components.size() == 0) { return; }

	BoolVector is_final(components.size(), false);
	std::vector<uint32_t> merged_into(successors.size(), NO_COMPONENT);
	for (size_t component{0}; component < components.size(); ++component) {
		const auto marker{static_cast<uint32_t>(component)};
		const std::span<const State> members{components.members_of(component)};
		bool closure_is_final{false};
		for (const State member : members) {
			closure_is_final = closure_is_final || final.contains(member);
			add_own(member);
			for (const State target : *successors[member]) {
				if (target >= components.component_of.size()) {
					// The target has no post, but its finality is part of the closure.
					closure_is_final = closure_is_final || final.contains(target);
					continue;
				}
				const uint32_t target_component{components.component_of[target]};
				if (target_component == marker) { continue; }
				// A component is marked by its first member, which already holds the closure post.
				const bool in_component{target_component != NO_COMPONENT};
				const State marked{in_component ? components.members_of(target_component).front() : target};
				if (merged_into[marked] == marker) { continue; }
				merged_into[marked] = marker;
				add_post(marked, in_component);
				closure_is_final =
					closure_is_final || (in_component ? is_final[target_component] != 0 : final.contains(target));
			}
		}
		is_final[component] = closure_is_final;
		write(members);
	}

	// Final states are added in increasing order.
	for (State state{0}; state < components.component_of.size(); ++state) {
		if (const uint32_t component{components.component_of[state]};
			component != NO_COMPONENT && is_final[component] != 0) {
			final.insert(state);
		}
	}
}

} // namespace mata::internal

#endif // MATA_SRC_EPSILON_COMPONENTS_HH_
