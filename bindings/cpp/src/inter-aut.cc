/*
 * inter-aut.hh -- intermediate representation of automata.
 *
 * It represents automaton after parsing and before translation to particular automaton.
 */

#include "mata/parser/inter-aut.hh"
#include "mata/utils/assert.hh"

#include "ffi/bridge/formulas.hh"

#include <algorithm>
#include <ranges>
#include <span>

namespace {

/// Writes @p graph in infix notation, parenthesizing the operand of a negation that is an operator and the operands of
///  a binary operator that are binary operators. Iterative, so that deep formulas cannot exhaust the call stack.
std::string serialize_graph(const mata::FormulaGraphView graph) {
	/// What is left to write: a subformula, or the text between subformulas.
	struct Pending {
		mata::FormulaGraphView graph;
		std::string_view text;
		bool is_text;
	};
	std::string result;
	std::vector<Pending> pending{{graph, {}, false}};
	// Pushed in reverse, as the stack pops them.
	const auto push_text = [&](const std::string_view text) { pending.push_back({{}, text, true}); };
	const auto push_operand = [&](const mata::FormulaGraphView operand, const bool parenthesized) {
		if (parenthesized) { push_text(")"); }
		pending.push_back({operand, {}, false});
		if (parenthesized) { push_text("("); }
	};
	while (!pending.empty()) {
		const Pending item{pending.back()};
		pending.pop_back();
		if (item.is_text) {
			result += item.text;
			continue;
		}
		const mata::FormulaNode& node{item.graph.node()};
		if (node.is_operand()) {
			result += node.raw;
			continue;
		}
		const mata::FormulaGraphChildren children{item.graph.children()};
		if (children.size() == 1) { // unary operator
			result += node.raw;
			push_operand(children[0], !children[0].node().is_operand());
		} else if (children.size() == 2) {
			push_operand(children[1], children[1].children().size() == 2);
			push_text(" ");
			push_text(node.raw);
			push_text(" ");
			push_operand(children[0], children[0].children().size() == 2);
		} else {
			throw std::runtime_error(
				"Cannot serialize a formula graph with a node '" + std::string{node.raw} +
				"' that is neither an operand nor an operator."
			);
		}
	}
	return result;
}

/**
 * Copies @p node with its name stored in @p names, so that the copy does not depend on the storage the name of
 *  the original points into.
 */
mata::FormulaNode stored_copy(const mata::FormulaNode& node, mata::NameStore& names) {
	mata::FormulaNode copy{node};
	copy.raw = names.store(node.raw);
	return copy;
}

/// Adds the transitions on @p lines to @p aut, whose namings tell what the names on them are.
void read_transitions(mata::IntermediateAut& aut, const std::span<const mata::parser::BodyLine> lines) {
	const auto texts{[](const std::unordered_set<std::string>& names) {
		return std::vector<mata::ffi::Text>{names.begin(), names.end()};
	}};
	const std::vector states{texts(aut.states_names)};
	const std::vector symbols{texts(aut.symbols_names)};
	const std::vector nodes{texts(aut.nodes_names)};
	const mata::ffi::AutomatonHeader header{
		.kind = aut.automaton_type,
		.alphabet = aut.alphabet_type,
		.states = aut.state_naming,
		.symbols = aut.symbol_naming,
		.nodes = aut.node_naming,
	};
	mata::ffi::SectionBody body{lines};
	mata::ffi::IntermediateStore store{aut};
	store.check(
		mata::ffi::read_transitions(header, {.states = states, .symbols = symbols, .nodes = nodes}, body, store)
	);
}

/// Whether @p names, the values of a key, are a list of states and not a formula with operators.
bool is_list(const std::vector<std::string>& names) {
	return std::ranges::none_of(names, [](const std::string& name) {
		return name.starts_with('&') || name.starts_with('|') || name.starts_with('!');
	});
}

/// The automaton in @p section.
mata::IntermediateAut mf_to_aut(const mata::parser::ParsedSection& section) {
	mata::IntermediateAut aut;
	aut.section_names = section.name_store;

	mata::ffi::IntermediateStore store{aut};
	store.check(mata::ffi::read_automaton_header(mata::ffi::SectionHeader{section}, store));

	for (const auto& [key, values] : section.dict) {
		if (key == "Initial") {
			aut.initial_enumerated = is_list(values);
		} else if (key == "Final") {
			aut.final_enumerated = is_list(values);
		} else if (key == "States-enum") {
			aut.states_names.insert(values.begin(), values.end());
		} else if (key == "Alphabet-enum") {
			aut.symbols_names.insert(values.begin(), values.end());
		} else if (key == "Nodes-enum") {
			aut.nodes_names.insert(values.begin(), values.end());
		} else if (key == "LevelsNum" && aut.is_nft()) {
			aut.num_of_levels = values;
		}
	}

	aut.transitions.reserve(section.body.size());
	read_transitions(aut, section.body);
	return aut;
}
} // Anonymous namespace.

void mata::ffi::IntermediateStore::set_header(const AutomatonHeader header) noexcept {
	automaton_.automaton_type = header.kind;
	automaton_.alphabet_type = header.alphabet;
	automaton_.state_naming = header.states;
	automaton_.symbol_naming = header.symbols;
	automaton_.node_naming = header.nodes;
}

bool mata::ffi::IntermediateStore::set_initial(const FormulaNodeList formula) noexcept {
	return guard_.try_run([&] { automaton_.initial_formula = kept_formula(formula); });
}

bool mata::ffi::IntermediateStore::set_final(const FormulaNodeList formula) noexcept {
	return guard_.try_run([&] { automaton_.final_formula = kept_formula(formula); });
}

bool mata::ffi::IntermediateStore::add_level(const Text level) noexcept {
	return guard_.try_run([&] { automaton_.levels.emplace_back(level.begin(), level.end()); });
}

bool mata::ffi::IntermediateStore::add_transitions(const FormulaNodeList nodes, const SizeList ends) noexcept {
	return guard_.try_run([&] {
		const FormulaNode* source{nodes.begin()};
		for (const size_t end : ends) {
			const FormulaNode* const next_source{nodes.begin() + end};
			const mata::FormulaNode kept_source{kept_node(*source)};
			automaton_.transitions.emplace_back(kept_source, kept_formula({source + 1, next_source}));
			source = next_source;
		}
	});
}

/// The view itself if it points into the name storage of the section, otherwise a copy in that of the automaton.
std::string_view mata::ffi::IntermediateStore::kept_name(const Text name) {
	const std::string_view view{name.begin(), name.end()};
	if (automaton_.section_names != nullptr && automaton_.section_names->contains(view, names_hint_)) { return view; }
	return automaton_.name_store->store(view);
}

mata::FormulaNode mata::ffi::IntermediateStore::kept_node(const FormulaNode& node) {
	using Kind = FormulaNodeKind;
	using Type = mata::FormulaNode::Type;
	using OperandType = mata::FormulaNode::OperandType;
	using OperatorType = mata::FormulaNode::OperatorType;
	switch (node.kind) {
		case Kind::State:
			return {Type::Operand, kept_name(node.name), OperandType::State, node.is_marked};
		case Kind::Node:
			return {Type::Operand, kept_name(node.name), OperandType::Node, node.is_marked};
		case Kind::Symbol:
			return {Type::Operand, kept_name(node.name), OperandType::Symbol, node.is_marked};
		case Kind::True:
			return {Type::Operand, "\\true", OperandType::True};
		case Kind::False:
			return {Type::Operand, "\\false", OperandType::False};
		case Kind::Not:
			return {Type::Operator, "!", OperatorType::Neg};
		case Kind::And:
			return {Type::Operator, "&", OperatorType::And};
		case Kind::Or:
			return {Type::Operator, "|", OperatorType::Or};
		case Kind::Opening:
			return {Type::LeftParenthesis, "("};
		case Kind::Closing:
			return {Type::RightParenthesis, ")"};
	}
	return {};
}

/// The formula with the nodes @p nodes in postfix order.
mata::FormulaGraph mata::ffi::IntermediateStore::kept_formula(const std::span<const FormulaNode> nodes) {
	postfix_.clear();
	for (const FormulaNode& node : nodes) { postfix_.push_back(kept_node(node)); }
	return mata::FormulaGraph::from_postfix(postfix_);
}

size_t mata::IntermediateAut::get_number_of_disjuncts() const {
	size_t res = 0;

	for (const auto& formula_graph : this->transitions | std::views::values) {
		const auto trans_disjuncts{
			static_cast<size_t>(std::ranges::count_if(formula_graph.entries(), [](const FormulaGraphEntry& entry) {
				return entry.node.is_operator() && entry.node.operator_type == FormulaNode::OperatorType::Or;
			}))
		};
		res += std::max(trans_disjuncts, size_t{1});
	}

	return res;
}

void mata::IntermediateAut::parse_transition(mata::IntermediateAut& aut, const mata::parser::BodyLine& tokens) {
	read_transitions(aut, {&tokens, 1});
}

mata::FormulaGraph mata::FormulaGraph::from_postfix(const std::span<const FormulaNode> postfix) {
	FormulaGraph graph;
	graph.entries_.resize(postfix.size());
	FormulaGraphEntry* const entries{graph.entries_.data()};
	// The number of the subtrees before the current node that are not children of a node yet.
	size_t num_trees{0};
	for (size_t i{0}; i < postfix.size(); ++i) {
		const FormulaNode& node{postfix[i]};
		uint32_t size{1};
		switch (node.type) {
			case FormulaNode::Type::Operand:
				++num_trees;
				break;
			case FormulaNode::Type::Operator:
				if (node.is_neg()) {
					if (num_trees == 0) { throw std::runtime_error("Malformed formula: '!' without an operand"); }
					size += entries[i - 1].subtree_size;
				} else {
					if (num_trees < 2) {
						throw std::runtime_error(
							"Malformed formula: '" + std::string{node.raw} + "' needs two operands"
						);
					}
					--num_trees;
					size += entries[i - 1].subtree_size;
					size += entries[i - size].subtree_size;
				}
				break;
			default:
				throw std::runtime_error("Malformed formula: unexpected '" + std::string{node.raw} + "'");
		}
		entries[i] = {node, size};
	}
	if (num_trees > 1) { throw std::runtime_error("Malformed formula: operands without an operator between them"); }
	return graph;
}

mata::FormulaGraph::FormulaGraph(const FormulaNode& node) {
	if (node.is_operator()) {
		throw std::invalid_argument(
			"Formula graph: the operator '" + std::string{node.raw} + "' needs operands to be a graph"
		);
	}
	entries_.push_back({node, 1});
}

mata::FormulaGraph::FormulaGraph(const FormulaGraphView tree)
	: entries_{tree.entries().begin(), tree.entries().end()} {}

mata::FormulaGraph::FormulaGraph(const FormulaNode& op, const FormulaGraphView operand) {
	if (!op.is_neg() || operand.entries().empty()) {
		throw std::invalid_argument(
			"Formula graph: expected a negation of a formula, got '" + std::string{op.raw} + "'"
		);
	}
	entries_.reserve(operand.entries().size() + 1);
	append(operand);
	append_root(op);
}

mata::FormulaGraph::FormulaGraph(const FormulaNode& op, const FormulaGraphView lhs, const FormulaGraphView rhs) {
	if (!op.is_operator() || op.is_neg() || lhs.entries().empty() || rhs.entries().empty()) {
		throw std::invalid_argument(
			"Formula graph: expected a binary operator of two formulas, got '" + std::string{op.raw} + "'"
		);
	}
	entries_.reserve(lhs.entries().size() + rhs.entries().size() + 1);
	append(lhs);
	append(rhs);
	append_root(op);
}

void mata::FormulaGraph::append(const FormulaGraphView tree) {
	entries_.insert(entries_.end(), tree.entries().begin(), tree.entries().end());
}

void mata::FormulaGraph::append_root(const FormulaNode& node) {
	uint32_t size{1 + entries_.back().subtree_size};
	if (!node.is_neg()) { size += entries_[entries_.size() - size].subtree_size; }
	entries_.push_back({node, size});
}

void mata::FormulaGraph::store_names(NameStore& names) {
	for (FormulaGraphEntry& entry : entries_) { entry.node.raw = names.store(entry.node.raw); }
}

std::unordered_set<std::string> mata::FormulaGraphView::collect_node_names() const {
	std::unordered_set<std::string> res;
	for (const FormulaGraphEntry& entry : entries()) {
		if (entry.node.is_operand()) { res.emplace(entry.node.name()); }
	}
	return res;
}

void mata::FormulaGraphView::print_tree(std::ostream& os) const {
	std::vector<FormulaGraphView> next_level;

	next_level.push_back(*this);
	while (!next_level.empty()) {
		const std::vector<FormulaGraphView> this_level = next_level;
		next_level.clear();
		for (const FormulaGraphView graph : this_level) {
			for (const FormulaGraphView child : graph.children()) { next_level.push_back(child); }
			os << graph.node().raw << "    ";
		}
		os << "\n";
	}
}

std::vector<mata::IntermediateAut> mata::IntermediateAut::parse_from_mf(const mata::parser::Parsed& parsed) {
	std::vector<mata::IntermediateAut> result;
	result.reserve(parsed.size());

	for (const parser::ParsedSection& parsed_section : parsed) {
		if (parsed_section.type.find("FA") == std::string::npos &&
			parsed_section.type.find("FT") == std::string::npos) {
			continue;
		}
		result.push_back(mf_to_aut(parsed_section));
	}

	return result;
}

mata::FormulaGraphView
	mata::IntermediateAut::get_symbol_part_of_transition(const std::pair<FormulaNode, FormulaGraph>& transition) const {
	if (!this->is_nfa()) { throw std::runtime_error("We currently support symbol extraction only for NFA"); }
	const FormulaGraphView rhs{transition.second};
	const FormulaGraphChildren children{rhs.children()};
	// A conjunction of the symbol part with the target state.
	if (!transition.first.is_operand() || children.size() != 2 || !children[1].node().is_operand()) {
		throw std::runtime_error(
			"Malformed transition from '" + std::string{transition.first.raw} +
			"': expected a symbol formula and a target state"
		);
	}
	return children[0];
}

void mata::IntermediateAut::add_transition(
	const FormulaNode& lhs, const FormulaNode& symbol, const FormulaGraphView rhs
) {
	const FormulaNode conjunction(FormulaNode::Type::Operator, "&", FormulaNode::OperatorType::And);
	FormulaGraph graph{conjunction, FormulaGraph{symbol}, rhs};
	graph.store_names(*name_store);
	this->transitions.emplace_back(stored_copy(lhs, *name_store), std::move(graph));
}

void mata::IntermediateAut::add_transition(const FormulaNode& lhs, const FormulaNode& rhs) {
	MATA_ASSERT(rhs.is_operand());
	this->transitions.emplace_back(stored_copy(lhs, *name_store), stored_copy(rhs, *name_store));
}

void mata::IntermediateAut::print_transitions_trees(std::ostream& os) const {
	for (const auto& [formula_node, formula_graph] : transitions) {
		os << formula_node.raw << " -> ";
		formula_graph.print_tree(os);
	}
}

std::unordered_set<std::string> mata::IntermediateAut::get_positive_finals() const {
	if (!is_graph_conjunction_of_negations(this->final_formula)) {
		throw(std::runtime_error("Final formula is not a conjunction of negations"));
	}

	std::unordered_set<std::string> all = initial_formula.collect_node_names();
	for (const auto& [formula_node, formula_graph] : this->transitions) {
		all.emplace(formula_node.name());
		// get names from state part of transition
		const auto node_names = formula_graph.children()[1].collect_node_names();
		all.insert(node_names.begin(), node_names.end());
	}

	for (const std::string& nonfinal : final_formula.collect_node_names()) { all.erase(nonfinal); }

	return all;
}

bool mata::IntermediateAut::is_graph_conjunction_of_negations(FormulaGraphView graph) {
	for (FormulaGraphChildren children{graph.children()}; children.size() == 2; children = graph.children()) {
		// this node is conjunction and the left son is negation, otherwise returns false
		if (graph.node().is_and() && children[0].node().is_neg()) {
			graph = children[1];
		} else {
			return false;
		}
	}

	// the last child needs to be negation
	return graph.node().is_neg();
}

std::ostream& mata::operator<<(std::ostream& os, const IntermediateAut& inter_aut) {
	std::string type;
	if (inter_aut.is_nfa()) {
		type = "NFA";
#ifdef MATA_AFA_SUPPORT
	} else if (inter_aut.is_afa()) {
		type = "AFA";
#endif
	} else {
		type = "Unknown";
	}
	os << "Intermediate automaton type " << type << '\n';
	os << "Naming - state: " << static_cast<size_t>(inter_aut.state_naming)
	   << " symbol: " << static_cast<size_t>(inter_aut.symbol_naming)
	   << " node: " << static_cast<size_t>(inter_aut.node_naming) << '\n';
	os << "Alphabet " << static_cast<size_t>(inter_aut.alphabet_type) << '\n';

	os << "Initial states: ";
	for (const auto& state : inter_aut.initial_formula.collect_node_names()) { os << state << ' '; }
	os << '\n';

	os << "Final states: ";
	for (const auto& state : inter_aut.final_formula.collect_node_names()) { os << state << ' '; }
	os << '\n';

	os << "Transitions: \n";
	for (const auto& [formula_node, formula_graph] : inter_aut.transitions) {
		os << formula_node.raw << " -> " << serialize_graph(formula_graph) << '\n';
	}
	os << "\n";

	return os;
}
