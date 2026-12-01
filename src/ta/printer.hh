/** @file
 * @brief Shared pieces of the @c @TA-explicit and @c @TT-explicit printers.
 */

#ifndef MATA_TA_PRINTER_HH
#define MATA_TA_PRINTER_HH

#include "../mata-writer.hh"
#include "mata/ta/ta.hh"

#include <algorithm>
#include <span>
#include <string>
#include <unordered_map>
#include <vector>

namespace mata::ta::detail {

/// Prints symbols by their quoted alphabet names, translating each symbol once, or as numbers without an alphabet.
class SymbolNames {
  public:
	explicit SymbolNames(const Alphabet* alphabet) : alphabet_{alphabet} {}
	SymbolNames(const SymbolNames&) = delete;
	SymbolNames(SymbolNames&&) = delete;
	SymbolNames& operator=(const SymbolNames&) = delete;
	SymbolNames& operator=(SymbolNames&&) = delete;
	~SymbolNames() = default;

	void write(parser::MataWriter& writer, const Symbol symbol) {
		if (alphabet_ == nullptr) {
			writer << symbol;
			return;
		}
		auto it{names_.find(symbol)};
		if (it == names_.end()) {
			const std::string name{alphabet_->reverse_translate_symbol(symbol)};
			// The tree readers also split unquoted names at "->", ",", and ":".
			const bool tree_syntax{
				name.find("->") != std::string::npos || name.find_first_of(",:") != std::string::npos
			};
			std::string quoted{quote_symbol_name(name)};
			if (tree_syntax && quoted.front() != '"') { quoted = '"' + quoted + '"'; }
			it = names_.emplace(symbol, std::move(quoted)).first;
		}
		writer << it->second;
	}

  private:
	const Alphabet* alphabet_;
	std::unordered_map<Symbol, std::string> names_{};
};

inline void write_final(parser::MataWriter& writer, const StateSet& final) {
	writer << "%Final";
	for (const State state : final) { writer << " q" << state; }
	writer.end_line();
}

/// Writes @c symbol or @c symbol (qc1,qc2,...). The space keeps a quoted symbol a token of its own.
inline void write_lhs(
	parser::MataWriter& writer, SymbolNames& names, const Symbol symbol, const std::span<const State> children
) {
	names.write(writer, symbol);
	if (children.empty()) { return; }
	writer << " (";
	for (size_t index{0}; index < children.size(); ++index) {
		if (index != 0) { writer << ','; }
		writer << 'q' << children[index];
	}
	writer << ')';
}

/// The targets of a target-indexed rule map in increasing order, so that the output is deterministic.
template <typename TargetMap> std::vector<State> sorted_targets(const TargetMap& transitions) {
	std::vector<State> targets{};
	targets.reserve(transitions.size());
	for (const auto& [target, rules] : transitions) { targets.push_back(target); }
	std::ranges::sort(targets);
	return targets;
}

} // namespace mata::ta::detail

#endif // MATA_TA_PRINTER_HH
