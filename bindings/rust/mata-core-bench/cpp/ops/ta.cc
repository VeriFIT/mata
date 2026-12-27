#include "glue.hh"

#include "mata/ta/abstraction.hh"
#include "mata/ta/builder.hh"
#include "mata/ta/inclusion.hh"
#include "mata/ta/simulation.hh"
#include "mata/ta/transducer-builder.hh"
#include "mata/ta/transducer.hh"

#include <algorithm>
#include <array>
#include <numeric>
#include <stdexcept>
#include <string>
#include <tuple>
#include <vector>

namespace {
using namespace mata::ta;
using Words = std::vector<uint32_t>;

// Must match the Rust shim's discriminants.
enum class Op : uint32_t {
	Evaluate,
	Accepts,
	Emptiness,
	Deterministic,
	Determinize,
	Trim,
	Inclusion,
	Witness,
	Downward,
	Upward,
	Reduce,
	ReduceComposed,
	Intersection,
	Predicates,
	PredicateLanguages,
	Height,
	Apply,
	Print,
	Build,
	RankError,
	Invert,
	TransducerPrint,
	TransducerBuild,
	TransducerRankError,
};

constexpr State seed_states{6};
constexpr State shift{5};

Ta fixture(const Nfa& seed) {
	const State size{static_cast<State>(std::min<size_t>(seed.num_of_states(), seed_states))};
	Ta aut{size + shift, {{20, 3}}};
	aut.final.insert(2);
	for (const Transition& rule : {
			 Transition{0, 0},
			 Transition{0, 1},
			 Transition{1, 1},
			 Transition{2, 0},
			 Transition{0, 4},
			 Transition{1, 4},
			 Transition{3, {0, 1}, 2},
			 Transition{3, {1, 0}, 3},
			 Transition{3, {0, 4}, 2},
			 Transition{4, {2}, 2},
		 }) {
		aut.add_transition(rule);
	}
	for (const State state : seed.initial) {
		if (state < size) { aut.add_transition(6, state + shift); }
	}
	for (const State state : seed.final) {
		if (state < size) { aut.final.insert(state + shift); }
	}
	if (size != 0) { aut.add_transition(7, {shift, shift}, 2); }
	unsigned edges{0};
	for (State source{0}; source < std::min<size_t>(size, seed.delta.num_of_states()); ++source) {
		for (const auto& post : seed.delta[source]) {
			for (const State target : post.targets) {
				if (target >= size) { break; }
				aut.add_transition(8 + post.symbol % 5, {source + shift}, target + shift);
				if (++edges == 24) { return aut; }
			}
		}
	}
	return aut;
}

TreeTransducer transducer(const Ta& input) {
	TreeTransducer result{input.num_of_states(), input.delta.alphabet(), {{52, 3}}};
	result.final = input.final;
	for (const auto& [target, rules] : input.delta) {
		for (const Transition& rule : rules) {
			result.add_transition(rule.symbol, rule.children, rule.symbol + 32, target);
		}
	}
	result.add_transition(1, 65, 1);
	return result;
}

std::array<Tree, 7> trees() {
	const auto ordered = [] { return Tree{3, {Tree{2}, Tree{1}}}; };
	Tree deep{ordered()};
	for (unsigned depth{0}; depth < 96; ++depth) {
		std::vector<Tree> children;
		children.push_back(std::move(deep));
		deep = Tree{4, std::move(children)};
	}
	return {Tree{0},   ordered(),	   Tree{3, {Tree{1}, Tree{2}}}, Tree{3, {Tree{0}, Tree{0}}}, Tree{3, {Tree{1}}},
			Tree{999}, std::move(deep)};
}

void append_set(Words& out, const StateSet& states) {
	out.push_back(static_cast<uint32_t>(states.size()));
	out.insert(out.end(), states.begin(), states.end());
}

using EncodedRule = std::tuple<Symbol, std::vector<State>, State>;

void encode(const Ta& aut, const std::vector<State>& numbering, Words& out) {
	std::vector<State> final;
	for (const State state : aut.final) { final.push_back(numbering[state]); }
	std::ranges::sort(final);
	out.push_back(static_cast<uint32_t>(aut.num_of_states()));
	out.push_back(static_cast<uint32_t>(final.size()));
	out.insert(out.end(), final.begin(), final.end());
	const auto& arities = aut.delta.alphabet().arities();
	std::vector<std::pair<Symbol, size_t>> ranks{arities.begin(), arities.end()};
	std::ranges::sort(ranks);
	out.push_back(static_cast<uint32_t>(ranks.size()));
	for (const auto& [symbol, arity] : ranks) {
		out.push_back(symbol);
		out.push_back(static_cast<uint32_t>(arity));
	}
	std::vector<EncodedRule> rules;
	rules.reserve(aut.delta.size());
	for (const auto& [target, transitions] : aut.delta) {
		for (const Transition& rule : transitions) {
			std::vector<State> children;
			children.reserve(rule.children.size());
			for (const State child : rule.children) { children.push_back(numbering[child]); }
			rules.emplace_back(rule.symbol, std::move(children), numbering[target]);
		}
	}
	std::ranges::sort(rules);
	out.push_back(static_cast<uint32_t>(rules.size()));
	for (const auto& [symbol, children, target] : rules) {
		out.push_back(symbol);
		out.push_back(static_cast<uint32_t>(children.size()));
		out.insert(out.end(), children.begin(), children.end());
		out.push_back(target);
	}
}

void encode_numbered(const Ta& aut, Words& out) {
	std::vector<State> numbering(aut.num_of_states());
	std::iota(numbering.begin(), numbering.end(), State{0});
	encode(aut, numbering, out);
}

void encode_subsets(const Ta& aut, const mata::SubsetMap& subsets, Words& out) {
	std::vector<std::pair<const StateSet*, State>> order;
	for (const auto& [states, original] : subsets) { order.emplace_back(&states, original); }
	std::ranges::sort(order, [](const auto& left, const auto& right) {
		return std::lexicographical_compare(
			left.first->begin(), left.first->end(), right.first->begin(), right.first->end()
		);
	});
	std::vector<State> numbering(order.size());
	State canonical{0};
	for (const auto& [states, original] : order) {
		numbering[original] = canonical++;
		append_set(out, *states);
	}
	encode(aut, numbering, out);
}

void encode_canonical(const Ta& aut, Words& out) {
	out.insert(
		out.end(), {static_cast<uint32_t>(aut.num_of_states()), static_cast<uint32_t>(aut.final.size()),
					static_cast<uint32_t>(aut.delta.size())}
	);
	const Ta det{aut.determinize()};
	std::vector<State> numbering(det.num_of_states(), Limits::max_state);
	State next{0};
	std::vector<EncodedRule> enabled;
	while (next < numbering.size()) {
		enabled.clear();
		for (const auto& [target, transitions] : det.delta) {
			if (numbering[target] != Limits::max_state) { continue; }
			for (const Transition& rule : transitions) {
				if (!std::ranges::all_of(rule.children, [&](const State child) {
						return numbering[child] != Limits::max_state;
					})) {
					continue;
				}
				std::vector<State> children;
				children.reserve(rule.children.size());
				for (const State child : rule.children) { children.push_back(numbering[child]); }
				enabled.emplace_back(rule.symbol, std::move(children), target);
			}
		}
		if (enabled.empty()) { throw std::logic_error("subset construction produced an unreachable state"); }
		std::ranges::sort(enabled);
		for (const auto& [symbol, children, target] : enabled) {
			if (numbering[target] == Limits::max_state) { numbering[target] = next++; }
		}
	}
	encode(det, numbering, out);
}

Words run_words(const Nfa& first, const Nfa* second, const Op op) {
	Ta aut{fixture(first)};
	Words out;
	switch (op) {
		case Op::Evaluate:
			for (const Tree& tree : trees()) { append_set(out, aut.evaluate(tree)); }
			break;
		case Op::Accepts:
			for (const Tree& tree : trees()) { out.push_back(aut.accepts(tree)); }
			break;
		case Op::Emptiness: {
			out.push_back(aut.is_lang_empty());
			Tree tree{0};
			out.push_back(aut.is_lang_empty(&tree) ? 0 : 1 + aut.accepts(tree));
			break;
		}
		case Op::Deterministic:
			out.push_back(aut.is_deterministic());
			break;
		case Op::Determinize: {
			mata::SubsetMap subsets;
			const Ta det{aut.determinize(&subsets)};
			encode_subsets(det, subsets, out);
			break;
		}
		case Op::Trim: {
			StateRenaming renaming;
			out.resize(aut.num_of_states(), Limits::max_state);
			aut.trim(&renaming);
			for (const auto& [old_state, new_state] : renaming) { out[old_state] = new_state; }
			encode_numbered(aut, out);
			break;
		}
		case Op::Inclusion:
			out.push_back(is_included(aut, fixture(*second)));
			break;
		case Op::Witness: {
			const Ta right{fixture(*second)};
			Tree tree{0};
			out.push_back(is_included(aut, right, &tree) ? 0 : 1 + (aut.accepts(tree) && !right.accepts(tree)));
			break;
		}
		case Op::Downward:
		case Op::Upward: {
			const auto relation{compute_simulation(
				aut, op == Op::Downward ? SimulationDirection::Downward : SimulationDirection::Upward
			)};
			const size_t states{aut.num_of_states()};
			out.push_back(static_cast<uint32_t>(states));
			for (size_t q{0}; q < states; ++q) {
				for (size_t r{0}; r < states; ++r) { out.push_back(relation.get(q, r)); }
			}
			break;
		}
		case Op::Reduce:
			encode_numbered(reduce_by_simulation(aut), out);
			break;
		case Op::ReduceComposed:
			encode_numbered(reduce_by_composed_simulation(aut), out);
			break;
		case Op::Intersection:
			encode_canonical(intersection(aut, fixture(*second)), out);
			break;
		case Op::Predicates:
		case Op::PredicateLanguages: {
			const Ta predicate{fixture(*second)};
			encode_canonical(collapse_by_predicates(aut, {&predicate}, op == Op::PredicateLanguages), out);
			break;
		}
		case Op::Height:
			encode_canonical(collapse_by_height(aut, 2), out);
			break;
		case Op::Apply:
			encode_canonical(transducer(aut).apply(fixture(*second)), out);
			break;
		default:
			throw std::logic_error("not a tree words operation");
	}
	return out;
}

std::string run_text(const Nfa& first, const Op op) {
	Ta aut{fixture(first)};
	switch (op) {
		case Op::Print: {
			mata::IntAlphabet alphabet;
			return aut.print_to_mata(&alphabet);
		}
		case Op::Build: {
			mata::IntAlphabet alphabet;
			return builder::parse_from_mata(aut.print_to_mata(), &alphabet).print_to_mata();
		}
		case Op::RankError:
			aut.add_transition(0, {0}, 0);
			return aut.print_to_mata();
		case Op::Invert:
			return transducer(aut).invert().print_to_mata();
		case Op::TransducerPrint: {
			mata::IntAlphabet alphabet;
			return transducer(aut).print_to_mata(&alphabet);
		}
		case Op::TransducerBuild: {
			mata::IntAlphabet alphabet;
			return transducer_builder::parse_from_mata(transducer(aut).print_to_mata(), &alphabet).print_to_mata();
		}
		case Op::TransducerRankError: {
			TreeTransducer tt{transducer(aut)};
			tt.add_transition(999, {0}, 32, 0);
			return tt.print_to_mata();
		}
		default:
			throw std::logic_error("not a tree text operation");
	}
}
} // namespace

extern "C" uint32_t* mcb_ta_words(const Nfa* first, const Nfa* second, const uint32_t op, size_t* length) {
	return guarded(
		[&] {
			const Words words{run_words(*first, second, static_cast<Op>(op))};
			*length = words.size();
			auto* result = new uint32_t[*length];
			std::ranges::copy(words, result);
			return result;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

extern "C" std::string* mcb_ta_text(const Nfa* first, const uint32_t op, int* success) {
	return guarded(
		[&] {
			try {
				auto text{run_text(*first, static_cast<Op>(op))};
				*success = 1;
				return new std::string(std::move(text));
			} catch (const std::invalid_argument& error) {
				*success = 0;
				return new std::string(error.what());
			}
		},
		static_cast<std::string*>(nullptr)
	);
}
