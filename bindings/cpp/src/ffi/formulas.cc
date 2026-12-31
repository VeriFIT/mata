/** @file
 * @brief Formulas as Rust code reads them.
 */

#include "bridge/formulas.hh"

namespace {
using mata::ffi::FormulaNodeKind;

FormulaNodeKind kind_of(const mata::FormulaNode& node) {
	using Type = mata::FormulaNode::Type;
	using OperandType = mata::FormulaNode::OperandType;
	switch (node.type) {
		case Type::Operator:
			return node.is_neg() ? FormulaNodeKind::Not : (node.is_and() ? FormulaNodeKind::And : FormulaNodeKind::Or);
		case Type::LeftParenthesis:
			return FormulaNodeKind::Opening;
		case Type::RightParenthesis:
			return FormulaNodeKind::Closing;
		default:
			break;
	}
	switch (node.operand_type) {
		case OperandType::State:
			return FormulaNodeKind::State;
		case OperandType::Node:
			return FormulaNodeKind::Node;
		case OperandType::True:
			return FormulaNodeKind::True;
		case OperandType::False:
			return FormulaNodeKind::False;
		default:
			return FormulaNodeKind::Symbol;
	}
}
} // namespace

void mata::ffi::append_nodes(std::vector<FormulaNode>& nodes, const FormulaGraphView formula) {
	for (const FormulaGraphEntry& entry : formula.entries()) {
		const mata::FormulaNode& node{entry.node};
		nodes.push_back({.name = node.raw, .kind = kind_of(node), .is_marked = node.name().size() < node.raw.size()});
	}
}

void mata::ffi::assign_key(std::string& key, const FormulaGraphView formula) {
	// Stands before a character of a name that could be the kind of the next node. All kinds are smaller.
	constexpr char ESCAPE{0x1F};
	size_t max_size{0};
	for (const FormulaGraphEntry& entry : formula.entries()) { max_size += 1 + 2 * entry.node.raw.size(); }
	// Appending the characters one by one would be slower.
	key.resize_and_overwrite(max_size, [&](char* const start, size_t) {
		char* end{start};
		for (const FormulaGraphEntry& entry : formula.entries()) {
			const mata::FormulaNode& node{entry.node};
			*end++ = static_cast<char>(kind_of(node));
			if (!node.is_operand()) { continue; }
			for (const char c : node.name()) {
				if (static_cast<unsigned char>(c) <= ESCAPE) { *end++ = ESCAPE; }
				*end++ = c;
			}
		}
		return static_cast<size_t>(end - start);
	});
}
