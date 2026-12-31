/*
 * mintermization.hh -- Mintermization of automaton.
 *
 * It transforms an automaton with a bitvector formula used a symbol to mintermized version of the automaton.
 */

#include "mata/parser/mintermization.hh"
#include "mata/utils/assert.hh"

#include "ffi/bridge/formulas.hh"
#include "ffi/check.hh"

#include <algorithm>
#include <cstdint>
#include <ranges>
#include <vector>

using mata::BDD;
using mata::ffi::check;

// TODO(afa): Re-add the alternating automata support. The AFA code is kept, but not compiled: `MATA_AFA_SUPPORT` is
//  never defined.
#ifdef MATA_AFA_SUPPORT
namespace {
const mata::FormulaGraph* detect_state_part(const mata::FormulaGraph* node) {
	if (node->node.is_state()) { return node; }

	std::vector<const mata::FormulaGraph*> worklist{node};
	while (!worklist.empty()) {
		const auto* const act_node = worklist.back();
		MATA_ASSERT(act_node != nullptr);
		worklist.pop_back();
		if (act_node->children.size() != 2) { continue; }

		if (act_node->children.front().node.is_and() && act_node->children[1].node.is_state()) {
			return act_node; // ... & a1 & q1 ... & qn
		}
		if (act_node->children.front().node.is_state() && act_node->children[1].node.is_and()) {
			return act_node; // ... & a1 & q1 ... & qn
		}
		if (act_node->children.front().node.is_state() && act_node->children[1].node.is_state()) {
			return act_node; // ... & a1 & q1 & q2
		}
		if (act_node->children.front().node.is_state() && act_node->children[1].node.is_state()) {
			return act_node; // ... & a1 & q1 & q2
		}
		if (act_node->node.is_operator() && act_node->children[1].node.is_state()) {
			return &act_node->children[1]; // a1 & q1
		}
		if (act_node->children.front().node.is_state() && act_node->node.is_operator()) {
			return &act_node->children.front(); // a1 & q1
		}
		for (const mata::FormulaGraph& child : act_node->children) { worklist.push_back(&child); }
	}

	return nullptr;
}
} // namespace
#endif

void mata::Mintermization::add_source_bdd(const BDD& bdd) {
	if (source_bdd_to_index_.contains(bdd)) {
		return; // Already registered
	}
	source_bdd_to_index_[bdd] = source_bdds_.size();
	source_bdds_.push_back(bdd);
}

void mata::Mintermization::trans_to_bdd_nfa(const IntermediateAut& aut) {
	MATA_ASSERT(aut.is_nfa());

	// One formula usually labels many transitions, so each one gets an index and is passed only once.
	std::unordered_map<std::string, size_t> indices{};
	// The root of the formula of each transition and the index of the formula.
	std::vector<std::pair<const FormulaNode*, size_t>> labels{};
	labels.reserve(aut.transitions.size());
	std::vector<ffi::FormulaNode> nodes{};
	std::vector<size_t> ends{};
	std::string key{};
	for (const auto& transition : aut.transitions) {
		const FormulaGraphView symbol_part{aut.get_symbol_part_of_transition(transition)};
		ffi::assign_key(key, symbol_part);
		const auto [formula, is_new]{indices.try_emplace(key, indices.size())};
		labels.emplace_back(&symbol_part.node(), formula->second);
		if (is_new) {
			ffi::append_nodes(nodes, symbol_part);
			ends.push_back(nodes.size());
		}
	}

	ffi::BddBuffer functions{};
	check(bdd_mng_->bdds_->formulas(nodes, ends, functions));
	for (const auto& [symbol_part, index] : labels) {
		const BDD bdd{bdd_mng_.get(), functions[index]};
		if (bdd.is_zero()) { continue; }
		add_source_bdd(bdd);
		trans_to_bddvar_[symbol_part] = bdd;
	}
}

#ifdef MATA_AFA_SUPPORT
void mata::Mintermization::trans_to_bdd_afa(const IntermediateAut& aut) {
	MATA_ASSERT(aut.is_afa());

	for (const auto& [formula_node, formula_graph] : aut.transitions) {
		lhs_to_disjuncts_and_states_[&formula_node] = std::vector<DisjunctStatesPair>();
		if (formula_graph.node.is_state()) { // node from state to state
			lhs_to_disjuncts_and_states_[&formula_node].emplace_back(&formula_graph, &formula_graph);
		}
		// split transition to disjuncts
		const FormulaGraph* act_graph = &formula_graph;

		if (!formula_graph.node.is_state() && act_graph->node.is_operator() &&
			act_graph->node.operator_type != FormulaNode::OperatorType::Or) { // there are no disjuncts
			lhs_to_disjuncts_and_states_[&formula_node].emplace_back(act_graph, detect_state_part(act_graph));
		} else if (!formula_graph.node.is_state()) {
			while (act_graph->node.is_operator() && act_graph->node.operator_type == FormulaNode::OperatorType::Or) {
				// map lhs to disjunct and its state formula. The content of disjunct is right son of actual graph
				// since the left one is a rest of formula
				lhs_to_disjuncts_and_states_[&formula_node].emplace_back(
					&act_graph->children[1], detect_state_part(&act_graph->children[1])
				);
				act_graph = &(act_graph->children.front());
			}

			// take care of last disjunct
			lhs_to_disjuncts_and_states_[&formula_node].emplace_back(act_graph, detect_state_part(act_graph));
		}

		// Foreach disjunct create a BDD
		for (const auto& [disjunct_lhs, disjunct_rhs] : lhs_to_disjuncts_and_states_[&formula_node]) {
			// create bdd for the whole disjunct
			const auto bdd = (disjunct_lhs == disjunct_rhs) ? // disjunct contains only states
								 OptionalBdd(bdd_mng_->one())
															: // transition from state to states -> add true as symbol
								 graph_to_bdd_afa(*disjunct_lhs);
			MATA_ASSERT(bdd.type == OptionalBdd::Type::BddE);
			if (bdd.val.is_zero()) { continue; }
			trans_to_bddvar_[disjunct_lhs] = bdd.val;
			add_source_bdd(bdd.val);
		}
	}
}
#endif

std::unordered_set<BDD> mata::Mintermization::compute_minterms(const std::unordered_set<BDD>& source_bdds) const {
	const MintermPartition partition{compute_minterms_with_incidence({source_bdds.begin(), source_bdds.end()})};
	return {partition.minterms.begin(), partition.minterms.end()};
}

mata::Mintermization::MintermPartition
	mata::Mintermization::compute_minterms_with_incidence(const std::vector<BDD>& source_bdds) const {
	BddManager::Partition partition{bdd_mng_->partition(source_bdds)};
	return {.minterms = std::move(partition.minterms), .minterms_of_source = std::move(partition.minterms_of_source)};
}

#ifdef MATA_AFA_SUPPORT
mata::Mintermization::OptionalBdd mata::Mintermization::graph_to_bdd_afa(const FormulaGraph& graph) {
	const FormulaNode& node = graph.node;
	if (node.is_operand()) {
		if (node.is_state()) { return OptionalBdd(OptionalBdd::Type::NothingE); }
		return OptionalBdd(symbol_bdd(
			node.name(), node.is_true() ? std::optional{true} : (node.is_false() ? std::optional{false} : std::nullopt)
		));
	}

	if (node.is_operator()) {
		if (node.operator_type == FormulaNode::OperatorType::And) {
			MATA_ASSERT(graph.children.size() == 2);
			const OptionalBdd op1 = graph_to_bdd_afa(graph.children[0]);
			const OptionalBdd op2 = graph_to_bdd_afa(graph.children[1]);
			return op1 * op2;
		}
		if (node.operator_type == FormulaNode::OperatorType::Or) {
			MATA_ASSERT(graph.children.size() == 2);
			const OptionalBdd op1 = graph_to_bdd_afa(graph.children[0]);
			const OptionalBdd op2 = graph_to_bdd_afa(graph.children[1]);
			return op1 + op2;
		}
		if (node.operator_type == FormulaNode::OperatorType::Neg) {
			MATA_ASSERT(graph.children.size() == 1);
			const OptionalBdd op1 = graph_to_bdd_afa(graph.children[0]);
			return !op1;
		}
		MATA_ASSERT(false, "Unknown type of operation. It should conjunction, disjunction, or negation.");
	}

	MATA_ASSERT(false);
	return {};
}
#endif

BDD mata::Mintermization::symbol_bdd(const std::string_view name, const std::optional<bool> constant) {
	if (constant.has_value()) { return *constant ? bdd_mng_->one() : bdd_mng_->zero(); }
	uint32_t variable{};
	check(bdd_mng_->bdds_->symbol(name, variable));
	return {bdd_mng_.get(), variable};
}

mata::Mintermization::Checkpoint mata::Mintermization::checkpoint() const {
	Checkpoint checkpoint{};
	bdd_mng_->bdds_->checkpoint(checkpoint.num_of_symbols, checkpoint.num_of_formulas);
	return checkpoint;
}

void mata::Mintermization::rollback(const Checkpoint& checkpoint) {
	bdd_mng_->bdds_->rollback(checkpoint.num_of_symbols, checkpoint.num_of_formulas);
}

BDD mata::Mintermization::graph_to_bdd_nfa(const FormulaGraphView graph) {
	if (graph.entries().empty()) {
		MATA_ASSERT(false);
		return {};
	}
	std::vector<ffi::FormulaNode> nodes{};
	ffi::append_nodes(nodes, graph);
	ffi::BddBuffer functions{};
	check(bdd_mng_->bdds_->formulas(nodes, std::vector{nodes.size()}, functions));
	return {bdd_mng_.get(), functions.front()};
}

namespace {
/// One leaf per minterm holding its symbol, copied into every transition over that symbol.
std::vector<mata::FormulaGraph> symbol_leaves(const size_t num_of_minterms, mata::NameStore& names) {
	std::vector<mata::FormulaGraph> leaves{};
	leaves.reserve(num_of_minterms);
	for (size_t symbol{0}; symbol < num_of_minterms; ++symbol) {
		leaves.emplace_back(
			mata::FormulaNode{
				mata::FormulaNode::Type::Operand, names.store(std::to_string(symbol)),
				mata::FormulaNode::OperandType::Symbol
			}
		);
	}
	return leaves;
}

/// The number of minterms that lie below some source BDD, that is, the symbols a conversion can emit.
size_t num_of_symbols(const std::vector<std::vector<size_t>>& minterms_of_source) {
	size_t num_of_symbols{0};
	for (const std::vector<size_t>& minterms : minterms_of_source) {
		if (!minterms.empty()) { num_of_symbols = std::max(num_of_symbols, minterms.back() + 1); }
	}
	return num_of_symbols;
}

/// The ascending numbers of the minterms below the source BDD @p bdd, or @c nullptr if @p bdd is not a source BDD
///  (should not happen).
const std::vector<size_t>* minterms_below(
	const BDD& bdd,
	const std::unordered_map<BDD, size_t>& source_bdd_to_index,
	const std::vector<std::vector<size_t>>& minterms_of_source
) {
	const auto source{source_bdd_to_index.find(bdd)};
	return source == source_bdd_to_index.end() ? nullptr : &minterms_of_source[source->second];
}
} // namespace

void mata::Mintermization::minterms_to_aut_nfa(
	IntermediateAut& res, const IntermediateAut& aut, const std::vector<std::vector<size_t>>& minterms_of_source
) {
	const std::vector<FormulaGraph> symbols{symbol_leaves(num_of_symbols(minterms_of_source), *res.name_store)};
	const FormulaNode conjunction{FormulaNode::Type::Operator, "&", FormulaNode::OperatorType::And};
	// The minterms below the BDD of the symbol part of a transition, or nullptr if the transition had a zero BDD and
	//  so was not added to the map.
	const auto minterms_of_transition{[&](const FormulaGraph& formula_graph) -> const std::vector<size_t>* {
		const auto bdd{trans_to_bddvar_.find(&formula_graph.children()[0].node())};
		if (bdd == trans_to_bddvar_.end()) { return nullptr; }
		return minterms_below(bdd->second, source_bdd_to_index_, minterms_of_source);
	}};

	// Two passes: the first one sizes the result, the second one fills it.
	size_t num_of_transitions{0};
	for (const FormulaGraph& formula_graph : aut.transitions | std::views::values) {
		if (const std::vector<size_t>* minterms{minterms_of_transition(formula_graph)}; minterms != nullptr) {
			num_of_transitions += minterms->size();
		}
	}
	res.transitions.reserve(res.transitions.size() + num_of_transitions);

	for (const auto& [formula_node, formula_graph] : aut.transitions) {
		// for each t=(q1,s,q2)
		const std::vector<size_t>* minterms{minterms_of_transition(formula_graph)};
		if (minterms == nullptr) { continue; }
		// For each minterm x below BDD_s, add q1,x,q2 to transitions.
		const FormulaGraphView target{formula_graph.children()[1]};
		for (const size_t symbol : *minterms) {
			res.transitions.emplace_back(formula_node, FormulaGraph{conjunction, symbols[symbol], target});
		}
	}
}

#ifdef MATA_AFA_SUPPORT
void mata::Mintermization::minterms_to_aut_afa(
	IntermediateAut& res, const IntermediateAut& aut, const std::vector<std::vector<size_t>>& minterms_of_source
) {
	const std::vector<FormulaGraph> symbols{symbol_leaves(num_of_symbols(minterms_of_source), *res.name_store)};
	const FormulaNode conjunction{FormulaNode::Type::Operator, "&", FormulaNode::OperatorType::And};
	for (const auto& formula_node : aut.transitions | std::views::keys) {
		for (const auto& [disjunct, formula_graph] : lhs_to_disjuncts_and_states_[&formula_node]) {
			// for each t=(q1,s,q2)
			const auto bdd{trans_to_bddvar_.find(disjunct)};
			if (bdd == trans_to_bddvar_.end()) {
				continue; // Transition had zero bdd so it was not added to map
			}
			const std::vector<size_t>* minterms{minterms_below(bdd->second, source_bdd_to_index_, minterms_of_source)};
			if (minterms == nullptr) { continue; }
			// For each minterm x below BDD_s, add q1,x,q2 to transitions.
			for (const size_t symbol : *minterms) {
				if (formula_graph != nullptr) {
					FormulaGraph graph{conjunction};
					graph.children.push_back(symbols[symbol]);
					graph.children.push_back(*formula_graph);
					res.transitions.emplace_back(formula_node, std::move(graph));
				} else { // transition without state on the right-handed side
					res.transitions.emplace_back(formula_node, symbols[symbol]);
				}
			}
		}
	}
}
#endif

mata::IntermediateAut mata::Mintermization::mintermize(const IntermediateAut& aut) {
	return std::move(mintermize(std::vector<const IntermediateAut*>{&aut})[0]);
}

/**
 * Mintermize all input automata over one shared minterm partition, preserving non-transition metadata while replacing
 * bitvector transitions with explicit symbols.
 */
std::vector<mata::IntermediateAut> mata::Mintermization::mintermize(const std::vector<const IntermediateAut*>& auts) {
	// The state of an earlier call would add its BDDs to the partition, and its maps are keyed by addresses into
	//  automata that may be gone. The symbol variables stay: the same name keeps its variable across calls.
	source_bdds_.clear();
	source_bdd_to_index_.clear();
	trans_to_bddvar_.clear();
#ifdef MATA_AFA_SUPPORT
	lhs_to_disjuncts_and_states_.clear();
#endif

	for (const IntermediateAut* aut : auts) {
#ifdef MATA_AFA_SUPPORT
		if ((!aut->is_nfa() && !aut->is_afa()) || aut->alphabet_type != IntermediateAut::AlphabetType::Bitvector) {
			throw std::runtime_error("We currently support mintermization only for NFA and AFA with bitvectors");
		}

		aut->is_nfa() ? trans_to_bdd_nfa(*aut) : trans_to_bdd_afa(*aut);
#else
		if (!aut->is_nfa() || aut->alphabet_type != IntermediateAut::AlphabetType::Bitvector) {
			throw std::runtime_error("We currently support mintermization only for NFA with bitvectors");
		}

		trans_to_bdd_nfa(*aut);
#endif
	}

	// Build minterm tree over BDDs with incidence tracking
	const auto partition = compute_minterms_with_incidence(source_bdds_);

	std::vector<IntermediateAut> res;
	for (const IntermediateAut* aut : auts) {
		// The transitions are replaced below; copying their formula trees only to clear them dominates large inputs.
		IntermediateAut mintermized_aut;
		// The formula and transition copies below keep the names of their nodes as views into the source automaton,
		//  so sharing its name storages keeps them valid for as long as the mintermized automaton lives.
		mintermized_aut.name_store = aut->name_store;
		mintermized_aut.section_names = aut->section_names;
		mintermized_aut.state_naming = aut->state_naming;
		mintermized_aut.symbol_naming = aut->symbol_naming;
		mintermized_aut.node_naming = aut->node_naming;
		mintermized_aut.alphabet_type = IntermediateAut::AlphabetType::Explicit;
		mintermized_aut.automaton_type = aut->automaton_type;
		mintermized_aut.states_names = aut->states_names;
		mintermized_aut.symbols_names = aut->symbols_names;
		mintermized_aut.nodes_names = aut->nodes_names;
		mintermized_aut.initial_formula = aut->initial_formula;
		mintermized_aut.final_formula = aut->final_formula;
		mintermized_aut.initial_enumerated = aut->initial_enumerated;
		mintermized_aut.final_enumerated = aut->final_enumerated;

		if (aut->is_nfa()) {
			minterms_to_aut_nfa(mintermized_aut, *aut, partition.minterms_of_source);
#ifdef MATA_AFA_SUPPORT
		} else if (aut->is_afa()) {
			minterms_to_aut_afa(mintermized_aut, *aut, partition.minterms_of_source);
#endif
		}

		res.push_back(std::move(mintermized_aut));
	}

	return res;
}

std::vector<mata::IntermediateAut> mata::Mintermization::mintermize(const std::vector<IntermediateAut>& auts) {
	std::vector<const IntermediateAut*> auts_pointers;
	auts_pointers.reserve(auts.size());
	for (const IntermediateAut& aut : auts) { auts_pointers.push_back(&aut); }
	return mintermize(auts_pointers);
}

#ifdef MATA_AFA_SUPPORT
mata::Mintermization::OptionalBdd mata::Mintermization::OptionalBdd::operator*(const OptionalBdd& b) const {
	if (this->type == Type::NothingE) { return b; }
	if (b.type == Type::NothingE) { return *this; }
	return OptionalBdd{Type::BddE, this->val * b.val};
}

mata::Mintermization::OptionalBdd mata::Mintermization::OptionalBdd::operator+(const OptionalBdd& b) const {
	if (this->type == Type::NothingE) { return b; }
	if (b.type == Type::NothingE) { return *this; }
	return OptionalBdd{Type::BddE, this->val + b.val};
}

mata::Mintermization::OptionalBdd mata::Mintermization::OptionalBdd::operator!() const {
	if (this->type == Type::NothingE) { return OptionalBdd(Type::NothingE); }
	return OptionalBdd{Type::BddE, !this->val};
}
#endif
