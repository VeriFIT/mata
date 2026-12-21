/** @file
 * @brief Antichain language inclusion for ranked bottom-up tree automata.
 */

#include "mata/ta/inclusion.hh"

#include "mata/nfa/algorithms.hh"
#include "mata/utils/ord-vector.hh"

#include "../nfa/antichain-inclusion.hh"
#include "state-bitmap.hh"

#include <algorithm>
#include <bit>
#include <cstdint>
#include <functional>
#include <span>
#include <type_traits>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mata::ta {
namespace {

using nfa::internal::Node;
using nfa::internal::ProcessedAntichain;

struct Step {
	Symbol symbol;
	std::vector<size_t> children;
};

using Rule = const Transition*;

struct RuleIndex {
	std::vector<Rule> rules{};
	int selective_queries{0};
	bool sorted{false};
};

using RulesBySymbol = std::unordered_map<Symbol, RuleIndex>;
constexpr size_t indexed_rule_minimum{16};

RulesBySymbol index_rules_by_symbol(const Ta& aut) {
	RulesBySymbol result{};
	for (const auto& [target, transitions] : aut.delta) {
		for (const Transition& transition : transitions) { result[transition.symbol].rules.push_back(&transition); }
	}
	return result;
}

bool collect_indexed_targets(
	RuleIndex& index, const std::vector<Node>& nodes, const std::vector<size_t>& child_nodes, auto& targets
) {
	auto& rules{index.rules};
	// Dense tuple products are cheaper to match in one linear scan than through binary-search branches.
	size_t tuple_budget{rules.size() / 4};
	for (const size_t child : child_nodes) {
		tuple_budget /= nodes[child].bigger_set.size();
		if (tuple_budget == 0) { return false; }
	}

	if (!index.sorted) {
		// Defer ordering until enough selective queries recur to amortize the sort.
		if (++index.selective_queries < std::bit_width(rules.size())) { return false; }
		std::ranges::sort(rules, {}, &Transition::children);
		index.sorted = true;
	}

	const auto collect = [&](auto&& self, auto first, auto last, const size_t position) -> void {
		if (position == child_nodes.size()) {
			for (; first != last; ++first) { targets.insert((*first)->target); }
			return;
		}
		for (const State child : nodes[child_nodes[position]].bigger_set) {
			// Inside an equal-prefix range, rules are ordered by the next child.
			const auto matches{std::ranges::equal_range(first, last, child, {}, [position](const Rule rule) {
				return rule->children[position];
			})};
			if (!matches.empty()) { self(self, matches.begin(), matches.end(), position + 1); }
		}
	};
	collect(collect, rules.begin(), rules.end(), 0);
	return true;
}

Tree reconstruct_tree(const std::vector<Step>& steps, const size_t node_idx) {
	const Step& step{steps[node_idx]};
	std::vector<Tree> children{};
	children.reserve(step.children.size());
	for (const size_t child : step.children) { children.push_back(reconstruct_tree(steps, child)); }
	return Tree{step.symbol, std::move(children)};
}

Tree reconstruct_tree(const std::vector<Step>& steps, const Symbol symbol, const std::vector<size_t>& child_nodes) {
	std::vector<Tree> children{};
	children.reserve(child_nodes.size());
	for (const size_t child : child_nodes) { children.push_back(reconstruct_tree(steps, child)); }
	return Tree{symbol, std::move(children)};
}

} // namespace

bool is_included(const Ta& smaller, const Ta& bigger, Tree* const counterexample) {
	smaller.validate();
	bigger.validate();

	RulesBySymbol bigger_rules{index_rules_by_symbol(bigger)};
	const bool use_bitmaps{
		bigger.num_of_states() <= internal::max_state_bitmap_bits &&
		bigger.delta.size() >= std::max<size_t>(128, 8 * internal::state_bitmap_words(bigger.num_of_states()))
	};
	std::vector<Node> nodes{};
	std::vector<std::vector<uint64_t>> bigger_membership_bitmaps{};
	std::vector<Step> steps{};
	std::vector<size_t> worklist{};
	std::vector<ProcessedAntichain> processed(smaller.num_of_states());
	// Nodes already taken from the worklist, per smaller state. Dominated ones stay here and are skipped when read.
	std::vector<std::vector<size_t>> expanded_nodes(smaller.num_of_states());

	// Every visit corresponds to one concrete tree. Its bigger set is the complete post-image of the child
	// macrostates, not one nondeterministically selected bigger run.
	const auto visit = [&](const State smaller_state, StateSet bigger_set, const Symbol symbol,
						   const std::vector<size_t>& child_nodes) -> bool {
		// A subsumed pair can itself be the bad root, so this check must precede antichain subsumption.
		if (smaller.final.contains(smaller_state) && utils::are_disjoint(bigger_set, bigger.final)) {
			if (counterexample != nullptr) { *counterexample = reconstruct_tree(steps, symbol, child_nodes); }
			return false;
		}

		const uint64_t signature{nfa::algorithms::macrostate_signature(bigger_set)};
		if (processed[smaller_state].subsumes(nodes, bigger_set, signature)) { return true; }

		// Pruning clears only search data. Steps and smaller states stay intact because live descendants may
		// still refer to the pruned nodes while reconstructing a tree.
		processed[smaller_state].prune(nodes, bigger_set, signature, [&](Node& node) {
			node.dominated = true;
			node.bigger_set = StateSet{};
			if (use_bitmaps) {
				const size_t node_idx{static_cast<size_t>(&node - nodes.data())};
				bigger_membership_bitmaps[node_idx].clear();
				bigger_membership_bitmaps[node_idx].shrink_to_fit();
			}
		});
		const size_t node_idx{nodes.size()};
		nodes.push_back(
			Node{
				.smaller_state = smaller_state,
				.bigger_set = std::move(bigger_set),
				.signature = signature,
				.dominated = false,
			}
		);
		if (counterexample != nullptr) { steps.push_back(Step{symbol, child_nodes}); }
		processed[smaller_state].insert(nodes, node_idx);
		if (use_bitmaps) {
			bigger_membership_bitmaps.push_back(
				internal::make_membership_bitmap(nodes.back().bigger_set, bigger.num_of_states())
			);
		}
		worklist.push_back(node_idx);
		return true;
	};

	const auto bigger_post = [&](const Symbol symbol, const std::vector<size_t>& child_nodes) {
		for (const size_t child : child_nodes) {
			if (nodes[child].bigger_set.empty()) { return StateSet{}; }
		}
		const auto rules_it{bigger_rules.find(symbol)};
		if (rules_it == bigger_rules.end()) { return StateSet{}; }
		RuleIndex& index{rules_it->second};
		const auto& rules{index.rules};
		if (rules.front()->children.size() != child_nodes.size()) { return StateSet{}; }
		const auto collect = [&](auto& result, auto use_bitmap) {
			constexpr bool UseBitmap{decltype(use_bitmap)::value};
			if (rules.size() >= indexed_rule_minimum && !child_nodes.empty() &&
				collect_indexed_targets(index, nodes, child_nodes, result)) {
				return;
			}
			for (const Rule rule : rules) {
				bool matches{true};
				for (size_t position{0}; position < child_nodes.size(); ++position) {
					const size_t child_node{child_nodes[position]};
					const State child{rule->children[position]};
					bool contains{};
					if constexpr (UseBitmap) {
						const std::vector<uint64_t>& bitmap{bigger_membership_bitmaps[child_node]};
						contains = bitmap.empty() ? nodes[child_node].bigger_set.contains(child)
												  : internal::bitmap_contains(bitmap, child);
					} else {
						contains = nodes[child_node].bigger_set.contains(child);
					}
					if (!contains) {
						matches = false;
						break;
					}
				}
				if (matches) { result.insert(rule->target); }
			}
		};
		if (use_bitmaps) {
			if (rules.size() >= std::max<size_t>(128, 8 * internal::state_bitmap_words(bigger.num_of_states()))) {
				internal::AdaptiveTargetSet result{bigger.num_of_states()};
				collect(result, std::true_type{});
				return result.take();
			}
			StateSet result{};
			collect(result, std::true_type{});
			return result;
		}
		StateSet result{};
		collect(result, std::false_type{});
		return result;
	};

	// Nullary rules are the bootstrap: an empty bigger post-image is a genuine rejecting configuration, not an
	// absent product state that can be skipped.
	for (const auto& [target, transitions] : smaller.delta) {
		for (const Transition& transition : transitions) {
			if (!transition.children.empty()) { continue; }
			if (!visit(transition.target, bigger_post(transition.symbol, {}), transition.symbol, {})) { return false; }
		}
	}

	std::vector<std::vector<Rule>> rules_by_child(smaller.num_of_states());
	for (const auto& [target, transitions] : smaller.delta) {
		for (const Transition& transition : transitions) {
			if (transition.children.empty()) { continue; }
			const StateSet unique_children{transition.children};
			for (const State child : unique_children) { rules_by_child[child].push_back(&transition); }
		}
	}

	// Semi-naive expansion: a tuple of child nodes is instantiated once, when the last of its nodes is expanded, at
	// the first position holding that node. Earlier positions of the same smaller state draw only from the nodes
	// expanded before it, later ones also from the node itself, which keeps repeated children such as f(q,q).
	std::vector<size_t> same_state_nodes{};
	std::vector<std::vector<size_t>> choices{};
	std::vector<size_t> selected{};
	while (!worklist.empty()) {
		const size_t node_idx{worklist.back()};
		worklist.pop_back();
		if (nodes[node_idx].dominated) { continue; }
		const State smaller_state{nodes[node_idx].smaller_state};
		same_state_nodes.clear();
		for (const size_t earlier : expanded_nodes[smaller_state]) {
			if (!nodes[earlier].dominated) { same_state_nodes.push_back(earlier); }
		}
		same_state_nodes.push_back(node_idx);
		expanded_nodes[smaller_state].push_back(node_idx);
		const std::span<const size_t> earlier_nodes{same_state_nodes.data(), same_state_nodes.size() - 1};

		// A visit during this expansion can prune the node itself; its dominating replacement is queued and covers
		// every remaining tuple, so stop expanding rather than walking tuples the leaf check would all skip.
		for (const Rule smaller_rule : rules_by_child[smaller_state]) {
			if (nodes[node_idx].dominated) { break; }
			const size_t arity{smaller_rule->children.size()};
			choices.resize(arity);
			bool has_all_children{true};
			for (size_t position{0}; position < arity && has_all_children; ++position) {
				const State child{smaller_rule->children[position]};
				choices[position].clear();
				if (child == smaller_state) { continue; }
				for (const size_t child_node : expanded_nodes[child]) {
					if (!nodes[child_node].dominated) { choices[position].push_back(child_node); }
				}
				has_all_children = !choices[position].empty();
			}
			if (!has_all_children) { continue; }

			enum class Step { Continue, StopTuple, StopNode, Reject };
			selected.resize(arity);
			for (size_t new_position{0}; new_position < arity && !nodes[node_idx].dominated; ++new_position) {
				if (smaller_rule->children[new_position] != smaller_state) { continue; }
				const auto instantiate = [&](auto&& self, const size_t position) -> Step {
					if (position == arity) {
						for (const size_t child : selected) {
							if (nodes[child].dominated) {
								return nodes[node_idx].dominated ? Step::StopNode : Step::StopTuple;
							}
						}
						if (!visit(
								smaller_rule->target, bigger_post(smaller_rule->symbol, selected), smaller_rule->symbol,
								selected
							)) {
							return Step::Reject;
						}
						return nodes[node_idx].dominated ? Step::StopNode : Step::Continue;
					}
					if (position == new_position) {
						selected[position] = node_idx;
						return self(self, position + 1);
					}
					std::span<const size_t> options{choices[position]};
					if (smaller_rule->children[position] == smaller_state) {
						options = position < new_position ? earlier_nodes : std::span<const size_t>{same_state_nodes};
					}
					for (const size_t child_node : options) {
						// A visit can dominate both cached choices and nodes in a selected prefix.
						if (nodes[child_node].dominated) { continue; }
						selected[position] = child_node;
						const Step step{self(self, position + 1)};
						if (step == Step::StopTuple) { continue; }
						if (step != Step::Continue) { return step; }
					}
					return Step::Continue;
				};
				if (instantiate(instantiate, 0) == Step::Reject) { return false; }
			}
		}
	}
	return true;
}

} // namespace mata::ta
