/** @file
 * @brief Texts in the `.mata` format, their sections and the parts of an automaton as Rust code reads them.
 */

#include "parser.hh"
#include "bridge/formulas.hh"
#include "bridge/parser.hh"
#include "mata/utils/utils.hh"

#include <algorithm>
#include <array>
#include <cstddef>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

using mata::ffi::BuildFromParts;
using mata::ffi::NamedTransition;
using mata::ffi::NamedTransitionList;
using mata::ffi::StateNames;
using mata::ffi::Status;
using mata::ffi::SymbolReader;
using mata::ffi::Text;

namespace {
/// How many lines Rust code gets at once.
constexpr size_t MAX_LINES{1'024};
/// How many transitions Rust code gets at once.
constexpr size_t MAX_TRANSITIONS{1'024};

using Names = std::vector<Text>;

/// The parts of an automaton other than its transitions.
struct Parts {
	Names initial{};
	Names finals{};
	Names levels{};
	std::optional<Names> num_of_levels{};
	std::vector<mata::ffi::FormulaNode> final_formula{};
};

/// The transitions that @p Read gives one after another.
template <typename Read> class Transitions final : public mata::ffi::NamedTransitions {
  public:
	/// @param read Stores the next transition. Returns @c false if there is none. After an exception, it can be called
	///  again and does the same. It has to outlive this object.
	Transitions(const size_t num_of_transitions, Read& read) : NamedTransitions{num_of_transitions}, read_{read} {}

	NamedTransitionList next_block() noexcept override {
		return guard().run(NamedTransitionList{}, [&]() -> NamedTransitionList {
			block_.clear();
			try {
				for (NamedTransition transition{}; block_.size() < MAX_TRANSITIONS && read_(transition);) {
					block_.push_back(transition);
				}
			} catch (...) {
				// Rust code may stop at a transition before the malformed one.
				if (block_.empty()) { throw; }
			}
			return block_;
		});
	}

  private:
	Read& read_;
	std::vector<NamedTransition> block_{};
};

/// The parts of the automaton in @p section.
Parts parts_of(const mata::parser::ParsedSection& section) {
	const auto names_of{[&](const std::string& key) {
		const auto it{section.dict.find(key)};
		return it == section.dict.end() ? std::nullopt : std::optional<Names>{{it->second.begin(), it->second.end()}};
	}};
	return {
		.initial = names_of("Initial").value_or(Names{}),
		.finals = names_of("Final").value_or(Names{}),
		.levels = names_of("Levels").value_or(Names{}),
		.num_of_levels = names_of("LevelsNum"),
	};
}

/// Calls @p build with all parts of an automaton.
/// @param read Reads the transitions, see @c Transitions.
template <typename Read>
void build_from(
	const Parts& parts,
	const size_t num_of_transitions,
	Read& read,
	SymbolReader& symbols,
	StateNames::Map* const state_map,
	const BuildFromParts& build
) {
	StateNames names{state_map};
	Transitions transitions{num_of_transitions, read};
	const Status status{build(
		{
			.initial = parts.initial,
			.finals = parts.finals,
			.levels = parts.levels,
			.counts_levels = parts.num_of_levels.has_value(),
			.num_levels = parts.num_of_levels.has_value() ? *parts.num_of_levels : mata::ffi::TextList{},
			.final_formula = parts.final_formula,
		},
		transitions, names
	)};
	symbols.check();
	transitions.check(status);
}
} // namespace

std::string mata::parser::read_whole_stream(std::istream& input) {
	std::string text;
	std::array<char, 1 << 16> chunk{};
	while (input.read(chunk.data(), chunk.size()) || input.gcount() > 0) {
		text.append(chunk.data(), static_cast<size_t>(input.gcount()));
	}
	return text;
}

namespace mata::ffi {

SectionHeader::SectionHeader(const parser::ParsedSection& section) : kind_{section.type}, values_{}, keys_{} {
	values_.reserve(section.dict.size());
	keys_.reserve(section.dict.size());
	for (const auto& [key, names] : section.dict) {
		const std::vector<Text>& values{values_.emplace_back(names.begin(), names.end())};
		keys_.push_back({.key = key, .values = values});
	}
}

SectionHeader::~SectionHeader() = default;

SectionKeyList SectionHeader::keys() const noexcept { return keys_; }

SectionBody::SectionBody(const std::span<const parser::BodyLine> lines) : lines_{lines}, tokens_{}, ends_{} {}

SectionBody::~SectionBody() = default;

LineBlock SectionBody::next_block() noexcept {
	const std::span block{lines_.first(std::min(lines_.size(), MAX_LINES))};
	lines_ = lines_.subspan(block.size());
	tokens_.clear();
	ends_.clear();
	for (const parser::BodyLine& line : block) {
		for (const auto& [name, quoted] : line) { tokens_.push_back({.name = name, .is_quoted = quoted}); }
		ends_.push_back(tokens_.size());
	}
	return {.tokens = tokens_, .ends = ends_};
}

} // namespace mata::ffi

void mata::ffi::build_from(
	const parser::ParsedSection& section,
	SymbolReader& symbols,
	StateNames::Map* const state_map,
	const BuildFromParts& build
) {
	auto line{section.body.begin()};
	auto read{[&](NamedTransition& transition) {
		if (line == section.body.end()) { return false; }
		const parser::BodyLine& tokens{*line};
		if (tokens.size() == 2) {
			throw std::runtime_error("Epsilon transitions not supported: " + utils::to_string(tokens));
		}
		if (tokens.size() != 3) { throw std::runtime_error("Invalid transition: " + utils::to_string(tokens)); }
		transition = {.source = tokens[0].token, .symbol = tokens[1].token, .target = tokens[2].token};
		++line;
		return true;
	}};
	::build_from(parts_of(section), section.body.size(), read, symbols, state_map, build);
}

void mata::ffi::build_from_labels(
	const parser::ParsedSection& section, StateNames::Map* const state_map, const BuildFromParts& build
) {
	auto line{section.body.begin()};
	size_t label{1};
	auto read{[&](NamedTransition& transition) {
		if (line == section.body.end()) { return false; }
		const parser::BodyLine& tokens{*line};
		if (tokens.size() < 3 || tokens.size() % 2 == 0) {
			throw std::runtime_error("Invalid transition: " + utils::to_string(tokens));
		}
		if (label > 1 && (tokens[label - 1].quoted || tokens[label - 1].token != "|")) {
			throw std::runtime_error("Invalid transition, labels are joined by '|': " + utils::to_string(tokens));
		}
		if (!tokens[label].quoted && tokens[label].token.size() == 1 &&
			std::string_view{"&|!()"}.contains(tokens[label].token[0])) {
			throw std::runtime_error("Invalid transition, an operator is no label: " + utils::to_string(tokens));
		}
		transition = {.source = tokens.front().token, .symbol = tokens[label].token, .target = tokens.back().token};
		label += 2;
		if (label + 1 >= tokens.size()) {
			++line;
			label = 1;
		}
		return true;
	}};
	SymbolReader symbols{nullptr};
	::build_from(parts_of(section), section.body.size(), read, symbols, state_map, build);
}

void mata::ffi::build_from(
	const IntermediateAut& automaton,
	SymbolReader& symbols,
	StateNames::Map* const state_map,
	const BuildFromParts& build
) {
	Parts parts{
		.levels = {automaton.levels.begin(), automaton.levels.end()},
		.num_of_levels = automaton.num_of_levels.transform([](const std::vector<std::string>& values) {
			return Names{values.begin(), values.end()};
		}),
	};
	append_nodes(parts.final_formula, automaton.final_formula);
	for (const FormulaGraphEntry& entry : automaton.initial_formula.entries()) {
		if (entry.node.is_operand()) { parts.initial.push_back(entry.node.name()); }
	}

	auto next{automaton.transitions.begin()};
	auto read{[&](NamedTransition& transition) {
		if (next == automaton.transitions.end()) { return false; }
		const auto& [source, formula]{*next};
		const FormulaGraphChildren children{formula.children()};
		if (children.size() == 1) { throw std::runtime_error("Epsilon transitions not supported"); }
		if (children.size() != 2) { throw std::runtime_error("Invalid transition"); }
		transition = {
			.source = source.name(), .symbol = children[0].node().name(), .target = children[1].node().name()
		};
		++next;
		return true;
	}};
	::build_from(parts, automaton.transitions.size(), read, symbols, state_map, build);
}
