/** @file
 * @brief Tree automata, tree transducers and trees on their way between C++ and Rust, with their readers and printers.
 */

#ifndef MATA_TA_TREES_HH
#define MATA_TA_TREES_HH

#include "../ffi/bridge/trees.hh"
#include "../ffi/check.hh"
#include "../ffi/parser.hh"
#include "../ffi/text.hh"
#include "mata/parser/parser.hh"
#include "mata/ta/transducer.hh"

#include <algorithm>
#include <cstddef>
#include <ostream>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

namespace mata::ffi {

/// The rule as Rust code reads it. Its children live as long as @p transition.
inline TreeRule to_rule(const ta::Transition& transition) {
	return {
		.input = transition.symbol,
		.output = transition.symbol,
		.target = transition.target,
		.children = transition.children
	};
}

/// Does the same for a rule of a transducer.
inline TreeRule to_rule(const ta::TransducerTransition& transition) {
	return {
		.input = transition.input_symbol,
		.output = transition.output_symbol,
		.target = transition.target,
		.children = transition.children
	};
}

/// A @c ta::Ta or a @c ta::TreeTransducer as Rust code reads it.
template <class Automaton> class TreeSource {
  public:
	/// @param automaton Has to outlive this object without a change.
	explicit TreeSource(const Automaton& automaton)
		: num_states_{automaton.num_of_states()},
		  finals_{automaton.final.to_vector()} {
		rules_.reserve(automaton.delta.size());
		for (const auto& [target, transitions] : automaton.delta) {
			for (const auto& transition : transitions) { rules_.push_back(to_rule(transition)); }
		}
	}

	/// The parts of the automaton, which live as long as this object.
	explicit(false) operator TreeParts() const { return {num_states_, finals_, rules_}; }

  private:
	size_t num_states_;
	StateList finals_;
	std::vector<TreeRule> rules_{};
};

/// Takes a @c ta::Ta or a @c ta::TreeTransducer from Rust code.
template <class Automaton> class TreeSink final : public TreeStore {
  public:
	/// @param alphabets The ranked alphabets of the automaton with all symbols of its rules. Without them, the rules
	/// give the symbols.
	template <typename... Alphabets>
	explicit TreeSink(const Alphabets&... alphabets) : delta_{alphabets...},
													   adds_symbols_{sizeof...(Alphabets) == 0} {}

	bool store(const TreeParts& automaton) noexcept override {
		return guard_.try_run([&] {
			std::vector<size_t> num_with_target(automaton.num_states);
			for (const TreeRule& rule : automaton.rules) { ++num_with_target[rule.target]; }
			for (const TreeRule& rule : automaton.rules) { add_rule(rule, num_with_target[rule.target]); }

			automaton_ = Automaton{automaton.num_states};
			automaton_.final = ta::StateSet{utils::sorted_unique, {automaton.finals.begin(), automaton.finals.end()}};
			automaton_.delta = std::move(delta_);
		});
	}

	/// The automaton that the call with the result @p status stored. Throws the exception for a failed call.
	Automaton take(const Status status) {
		guard_.check(status);
		return std::move(automaton_);
	}

  private:
	void add_rule(const TreeRule& rule, const size_t num_with_target) {
		std::vector<State> children{rule.children.begin(), rule.children.end()};
		if constexpr (std::is_same_v<Automaton, ta::Ta>) {
			if (adds_symbols_) { delta_.alphabet_.add(rule.input, children.size()); }
			delta_.add_new({rule.input, std::move(children), rule.target}, num_with_target);
		} else {
			if (adds_symbols_) {
				delta_.input_alphabet_.add(rule.input, children.size());
				delta_.output_alphabet_.add(rule.output, children.size());
			}
			delta_.add_new({rule.input, std::move(children), rule.output, rule.target}, num_with_target);
		}
	}

	decltype(Automaton::delta) delta_;
	bool adds_symbols_;
	Automaton automaton_{};
	Guard guard_{};
};

} // namespace mata::ffi

namespace mata::ta {

/// The nodes of @p tree in postorder.
inline std::vector<ffi::TreeNode> to_nodes(const Tree& tree) {
	std::vector<ffi::TreeNode> nodes{};
	std::vector<const Tree*> open{&tree};
	// The nodes come from the last to the first one, so the last child is right after its parent.
	while (!open.empty()) {
		const Tree& node{*open.back()};
		open.pop_back();
		nodes.push_back({.symbol = node.symbol, .rank = node.children.size()});
		for (const Tree& child : node.children) { open.push_back(&child); }
	}
	std::ranges::reverse(nodes);
	return nodes;
}

/// Calls @p read with the names of the states, the alphabet and the place for the result.
/// @param alphabet The alphabet of the names, or null for one that is thrown away.
/// @param state_map The names of the states, which get the new ones too, or null.
template <class Automaton, class Read>
Automaton read_with_names(Alphabet* const alphabet, utils::StringMap<State>* const state_map, const Read& read) {
	OnTheFlyAlphabet local_alphabet{};
	ffi::SymbolReader symbols{alphabet == nullptr ? &local_alphabet : alphabet};
	ffi::StateNames names{state_map};
	ffi::TreeSink<Automaton> sink{};
	const ffi::Status status{read(names, symbols, sink)};
	symbols.check();
	return sink.take(status);
}

/// Reads the only automaton in @p text with the bridge function @p parse.
template <class Automaton, class Parse>
Automaton parse_text(
	const std::string_view text, Alphabet* const alphabet, utils::StringMap<State>* const state_map, const Parse& parse
) {
	return read_with_names<Automaton>(alphabet, state_map, [&](auto& names, auto& symbols, auto& sink) {
		return parse(text, names, symbols, sink);
	});
}

/// Builds the automaton in @p section with the bridge function @p build.
template <class Automaton, class Build>
Automaton build_from_section(
	const parser::ParsedSection& section,
	Alphabet* const alphabet,
	utils::StringMap<State>* const state_map,
	const Build& build
) {
	const ffi::SectionHeader header{section};
	ffi::SectionBody body{section.body};
	return read_with_names<Automaton>(alphabet, state_map, [&](auto& names, auto& symbols, auto& sink) {
		return build(header, body, names, symbols, sink);
	});
}

/// Prints @p automaton with the bridge function @p write and flushes @p output.
/// @param alphabet Names the symbols, which are printed as numbers if it is null.
template <class Automaton, class Write>
void print(const Automaton& automaton, const Alphabet* const alphabet, std::ostream& output, const Write& write) {
	ffi::SymbolNamer names{alphabet};
	ffi::Output target{output};
	const ffi::Status status{write(ffi::TreeSource{automaton}, names, target)};
	names.check();
	target.finish(status);
}

} // namespace mata::ta

#endif // MATA_TA_TREES_HH
