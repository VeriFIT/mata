/** @file
 * @brief Ranked tree simulation computation and simulation-based reduction.
 */

#include "mata/ta/simulation.hh"

#include <algorithm>
#include <deque>
#include <stdexcept>

namespace mata::ta {
namespace {

using Simlib::Util::BinaryRelation;
using RuleKey = std::pair<Symbol, size_t>;

bool rule_covered(const Transition& source, const Delta::TransitionList& candidates, const BinaryRelation& downward) {
	for (const Transition& candidate : candidates) {
		if (source.symbol != candidate.symbol || source.children.size() != candidate.children.size()) { continue; }
		bool covered{true};
		for (size_t i{0}; i < source.children.size(); ++i) {
			if (!downward.get(source.children[i], candidate.children[i])) {
				covered = false;
				break;
			}
		}
		if (covered) { return true; }
	}
	return false;
}

class RuleIndex {
	struct Bucket {
		RuleKey key;
		size_t begin;
		size_t end;
	};

	const Delta::TransitionList* rules_;
	bool homogeneous_{false};
	std::vector<const Transition*> sorted_rules_{};
	std::vector<Bucket> buckets_{};

  public:
	RuleIndex(const RuleIndex&) = delete;
	RuleIndex& operator=(const RuleIndex&) = delete;
	RuleIndex(RuleIndex&&) noexcept = default;
	RuleIndex& operator=(RuleIndex&&) noexcept = default;

	explicit RuleIndex(const Delta::TransitionList& rules) : rules_{&rules} {
		constexpr size_t min_indexed_rules{16};
		if (rules.size() < min_indexed_rules) { return; }
		const RuleKey first_key{rules.front().symbol, rules.front().children.size()};
		bool uniform{true};
		for (size_t sample{1}; sample < min_indexed_rules; ++sample) {
			const Transition& rule{rules[sample * rules.size() / min_indexed_rules]};
			if (first_key != RuleKey{rule.symbol, rule.children.size()}) {
				uniform = false;
				break;
			}
		}
		if (uniform) {
			homogeneous_ = true;
			return;
		}

		sorted_rules_.reserve(rules.size());
		for (const Transition& rule : rules) { sorted_rules_.push_back(&rule); }
		const auto key_less = [](const Transition* lhs, const Transition* rhs) {
			return RuleKey{lhs->symbol, lhs->children.size()} < RuleKey{rhs->symbol, rhs->children.size()};
		};
		if (!std::is_sorted(sorted_rules_.begin(), sorted_rules_.end(), key_less)) {
			std::sort(sorted_rules_.begin(), sorted_rules_.end(), key_less);
		}
		for (size_t begin{0}; begin < sorted_rules_.size();) {
			const Transition& rule{*sorted_rules_[begin]};
			const RuleKey key{rule.symbol, rule.children.size()};
			size_t end{begin + 1};
			while (end < sorted_rules_.size() &&
				   key == RuleKey{sorted_rules_[end]->symbol, sorted_rules_[end]->children.size()}) {
				++end;
			}
			buckets_.push_back(Bucket{key, begin, end});
			begin = end;
		}
	}

	bool covers(const Transition& source, const BinaryRelation& downward) const {
		if (homogeneous_) {
			const RuleKey key{source.symbol, source.children.size()};
			if (key != RuleKey{rules_->front().symbol, rules_->front().children.size()}) { return false; }
			for (const Transition& candidate : *rules_) {
				bool covered{true};
				for (size_t i{0}; i < source.children.size(); ++i) {
					if (!downward.get(source.children[i], candidate.children[i])) {
						covered = false;
						break;
					}
				}
				if (covered) { return true; }
			}
			return false;
		}
		if (buckets_.empty()) { return rule_covered(source, *rules_, downward); }
		const RuleKey key{source.symbol, source.children.size()};
		const auto bucket{
			std::lower_bound(buckets_.begin(), buckets_.end(), key, [](const Bucket& bucket, const RuleKey& key) {
				return bucket.key < key;
			})
		};
		if (bucket == buckets_.end() || bucket->key != key) { return false; }
		for (size_t i{bucket->begin}; i < bucket->end; ++i) {
			const Transition& candidate{*sorted_rules_[i]};
			bool covered{true};
			for (size_t j{0}; j < source.children.size(); ++j) {
				if (!downward.get(source.children[j], candidate.children[j])) {
					covered = false;
					break;
				}
			}
			if (covered) { return true; }
		}
		return false;
	}
};

BinaryRelation downward_simulation(const Ta& aut) {
	const size_t num_of_states{aut.num_of_states()};
	std::vector<RuleIndex> rule_indexes;
	rule_indexes.reserve(num_of_states);
	for (State state{0}; state < num_of_states; ++state) { rule_indexes.emplace_back(aut.delta[state]); }
	BinaryRelation relation{num_of_states, true};
	bool changed{true};
	while (changed) {
		changed = false;
		for (State q{0}; q < num_of_states; ++q) {
			for (State r{0}; r < num_of_states; ++r) {
				if (!relation.get(q, r)) { continue; }
				for (const Transition& source : aut.delta[q]) {
					if (!rule_indexes[r].covers(source, relation)) {
						relation.set(q, r, false);
						changed = true;
						break;
					}
				}
			}
		}
	}
	return relation;
}

struct OneHoleEnvironment {
	const Transition* rule;
	size_t hole;
};

using Environments = std::vector<std::vector<OneHoleEnvironment>>;

bool same_environment(const OneHoleEnvironment& lhs, const OneHoleEnvironment& rhs) {
	if (lhs.rule->symbol != rhs.rule->symbol || lhs.hole != rhs.hole || lhs.rule->target != rhs.rule->target) {
		return false;
	}
	for (size_t i{0}; i < lhs.rule->children.size(); ++i) {
		if (i != lhs.hole && lhs.rule->children[i] != rhs.rule->children[i]) { return false; }
	}
	return true;
}

Environments collect_environments(const Ta& aut) {
	Environments environments(aut.num_of_states());
	for (const auto& [target, rules] : aut.delta) {
		for (const Transition& rule : rules) {
			for (size_t hole{0}; hole < rule.children.size(); ++hole) {
				const OneHoleEnvironment environment{&rule, hole};
				auto& state_environments{environments[rule.children[hole]]};
				bool duplicate{false};
				for (const OneHoleEnvironment& other : state_environments) {
					if (same_environment(environment, other)) {
						duplicate = true;
						break;
					}
				}
				if (!duplicate) { state_environments.push_back(environment); }
			}
		}
	}
	return environments;
}

bool environment_covered(
	const OneHoleEnvironment& source,
	const OneHoleEnvironment& candidate,
	const BinaryRelation& downward,
	const BinaryRelation& upward
) {
	if (source.rule->symbol != candidate.rule->symbol || source.hole != candidate.hole ||
		!upward.get(source.rule->target, candidate.rule->target)) {
		return false;
	}
	for (size_t i{0}; i < source.rule->children.size(); ++i) {
		if (i != source.hole && !downward.get(source.rule->children[i], candidate.rule->children[i])) { return false; }
	}
	return true;
}

BinaryRelation upward_simulation(const Ta& aut, const BinaryRelation& downward) {
	const size_t num_of_states{aut.num_of_states()};
	const Environments environments{collect_environments(aut)};
	BinaryRelation relation{num_of_states, false};
	for (State q{0}; q < num_of_states; ++q) {
		for (State r{0}; r < num_of_states; ++r) {
			relation.set(q, r, !aut.final.contains(q) || aut.final.contains(r));
		}
	}

	bool changed{true};
	while (changed) {
		changed = false;
		for (State q{0}; q < num_of_states; ++q) {
			for (State r{0}; r < num_of_states; ++r) {
				if (!relation.get(q, r)) { continue; }
				for (const OneHoleEnvironment& source : environments[q]) {
					bool covered{false};
					for (const OneHoleEnvironment& candidate : environments[r]) {
						if (environment_covered(source, candidate, downward, relation)) {
							covered = true;
							break;
						}
					}
					if (!covered) {
						relation.set(q, r, false);
						changed = true;
						break;
					}
				}
			}
		}
	}
	return relation;
}

BinaryRelation composed_simulation(const Ta& aut) {
	const size_t num_of_states{aut.num_of_states()};
	const BinaryRelation downward{downward_simulation(aut)};
	const BinaryRelation upward{upward_simulation(aut, downward)};

	// Start with downward composed with inverse upward, then retain its maximal downward-extensible fragment.
	BinaryRelation relation{num_of_states, false};
	for (State q{0}; q < num_of_states; ++q) {
		for (State r{0}; r < num_of_states; ++r) {
			for (State mediator{0}; mediator < num_of_states; ++mediator) {
				if (downward.get(q, mediator) && upward.get(r, mediator)) {
					relation.set(q, r, true);
					break;
				}
			}
		}
	}
	std::deque<std::pair<State, State>> missing_pairs;
	for (State q{0}; q < num_of_states; ++q) {
		for (State r{0}; r < num_of_states; ++r) {
			if (!relation.get(q, r)) { missing_pairs.emplace_back(q, r); }
		}
	}
	while (!missing_pairs.empty()) {
		const auto [q, s]{missing_pairs.front()};
		missing_pairs.pop_front();
		for (State r{0}; r < num_of_states; ++r) {
			if (downward.get(r, s) && relation.get(q, r)) {
				relation.set(q, r, false);
				missing_pairs.emplace_back(q, r);
			}
		}
	}
	return relation;
}

Ta quotient(const Ta& aut, const BinaryRelation& relation) {
	const size_t num_of_states{aut.num_of_states()};
	std::vector<size_t> representatives;
	relation.get_symmetric_quotient_projection(representatives);
	std::vector<State> reduced_states(num_of_states);
	Ta result{aut.delta.alphabet()};
	for (State q{0}; q < num_of_states; ++q) {
		if (representatives[q] == q) { reduced_states[q] = result.add_state(); }
	}
	for (State q{0}; q < num_of_states; ++q) {
		reduced_states[q] = reduced_states[representatives[q]];
		if (aut.final.contains(q)) { result.final.insert(reduced_states[q]); }
	}
	for (State q{0}; q < num_of_states; ++q) {
		for (const Transition& rule : aut.delta[q]) {
			std::vector<State> children;
			children.reserve(rule.children.size());
			for (const State child : rule.children) { children.push_back(reduced_states[child]); }
			result.add_transition(rule.symbol, std::move(children), reduced_states[q]);
		}
	}
	return std::move(result).trim();
}

} // namespace

Simlib::Util::BinaryRelation compute_simulation(const Ta& aut, const SimulationDirection direction) {
	aut.validate();
	switch (direction) {
		case SimulationDirection::Downward:
			return downward_simulation(aut);
		case SimulationDirection::Upward: {
			const BinaryRelation downward{downward_simulation(aut)};
			return upward_simulation(aut, downward);
		}
	}
	throw std::invalid_argument("unknown tree simulation direction");
}

Ta reduce_by_simulation(const Ta& aut, const SimulationDirection direction) {
	aut.validate();
	if (direction == SimulationDirection::Upward) {
		throw std::invalid_argument("upward simulation alone is not a sound tree automaton reduction");
	}
	if (direction != SimulationDirection::Downward) {
		throw std::invalid_argument("unknown tree simulation direction");
	}
	return quotient(aut, downward_simulation(aut));
}

Ta reduce_by_composed_simulation(const Ta& aut) {
	aut.validate();
	return quotient(aut, composed_simulation(aut));
}

} // namespace mata::ta
