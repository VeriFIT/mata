/** @file
 * @brief Formulas, intermediate automata and minterms on their way between C++ and Rust.
 */

#ifndef MATA_FFI_FORMULAS_HH
#define MATA_FFI_FORMULAS_HH

#include "bridge.hh"
#include "check.hh"
#include "mata/parser/inter-aut.hh"

#include <cstddef>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace mata::ffi {

// The bridge defines them after it has included this file.
struct AutomatonHeader;
struct FormulaNode;

using FormulaNodeList = Items<FormulaNode>;

/// Appends the nodes of @p formula in postfix order to @p nodes. The names of @p formula have to outlive them.
void append_nodes(std::vector<FormulaNode>& nodes, FormulaGraphView formula);

/// Sets @p key to what tells @p formula from formulas with other nodes. The marker of a name does not matter.
void assign_key(std::string& key, FormulaGraphView formula);

using mata::IntermediateAut;

using AlphabetType = IntermediateAut::AlphabetType;
using AutomatonType = IntermediateAut::AutomatonType;
using Naming = IntermediateAut::Naming;

/**
 * @brief Stores what Rust code reads into an intermediate automaton.
 *
 * The names of the nodes are copied, except for those that lie in the name storage of the section. The functions
 *  return @c false after an exception.
 */
class IntermediateStore {
  public:
	explicit IntermediateStore(IntermediateAut& automaton) : automaton_{automaton} {}
	IntermediateStore(const IntermediateStore&) = delete;
	IntermediateStore(IntermediateStore&&) = delete;
	IntermediateStore& operator=(const IntermediateStore&) = delete;
	IntermediateStore& operator=(IntermediateStore&&) = delete;
	~IntermediateStore() = default;

	void set_header(AutomatonHeader header) noexcept;
	bool set_initial(FormulaNodeList formula) noexcept;
	bool set_final(FormulaNodeList formula) noexcept;
	bool add_level(Text level) noexcept;
	/// Adds the transitions whose nodes stand one after another in @p nodes up to their @p ends, the source first.
	bool add_transitions(FormulaNodeList nodes, SizeList ends) noexcept;

	/// Throws what was thrown when something was stored, or else the exception for a failed call.
	void check(const Status status) const { guard_.check(status); }

  private:
	std::string_view kept_name(Text name);
	mata::FormulaNode kept_node(const FormulaNode& node);
	FormulaGraph kept_formula(std::span<const FormulaNode> nodes);

	IntermediateAut& automaton_;
	/// Where the name storage of the section looks first.
	size_t names_hint_{0};
	/// A buffer for the nodes of a formula.
	std::vector<mata::FormulaNode> postfix_{};
	Guard guard_{};
};

/// Takes the minterms of a sequence of functions from Rust code.
class MintermPartition {
  public:
	void set_minterms(const BddList minterms) { minterms_.assign(minterms.begin(), minterms.end()); }
	/// Takes the indices of the minterms of the next function.
	void add_source(const SizeList minterms) { minterms_of_source_.emplace_back(minterms.begin(), minterms.end()); }

	const std::vector<Bdd>& minterms() const { return minterms_; }
	std::vector<std::vector<size_t>>& minterms_of_source() { return minterms_of_source_; }

  private:
	std::vector<Bdd> minterms_{};
	std::vector<std::vector<size_t>> minterms_of_source_{};
};

} // namespace mata::ffi

#endif // MATA_FFI_FORMULAS_HH
