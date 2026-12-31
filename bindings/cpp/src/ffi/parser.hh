/** @file
 * @brief Texts in the `.mata` format, their sections and the parts of an automaton on their way between C++ and Rust.
 */

#ifndef MATA_FFI_PARSER_HH
#define MATA_FFI_PARSER_HH

#include "bridge.hh"
#include "check.hh"
#include "formulas.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"
#include "text.hh"

#include <cstddef>
#include <functional>
#include <istream>
#include <span>
#include <string>
#include <vector>

namespace mata::parser {

/// Reads the rest of @p input, which the readers of the `.mata` format take as a whole.
std::string read_whole_stream(std::istream& input);

} // namespace mata::parser

namespace mata::ffi {

// The bridge defines them after it has included this file.
struct AutomatonParts;
struct LineBlock;
struct LineToken;
struct NamedTransition;
struct SectionKey;

using LineTokenList = Items<LineToken>;
using NamedTransitionList = Items<NamedTransition>;
using SectionKeyList = Items<SectionKey>;

/// The type and the keys of a section.
class SectionHeader {
  public:
	/// @param section Has to outlive this object without a change.
	explicit SectionHeader(const parser::ParsedSection& section);
	SectionHeader(const SectionHeader&) = delete;
	SectionHeader(SectionHeader&&) = delete;
	SectionHeader& operator=(const SectionHeader&) = delete;
	SectionHeader& operator=(SectionHeader&&) = delete;
	~SectionHeader();

	Text kind() const noexcept { return kind_; }
	SectionKeyList keys() const noexcept;

  private:
	Text kind_;
	std::vector<std::vector<Text>> values_;
	std::vector<SectionKey> keys_;
};

/// The lines of a body, which Rust code asks for block by block, so that the list of their tokens stays short.
class SectionBody {
  public:
	/// @param lines Have to outlive this object without a change.
	explicit SectionBody(std::span<const parser::BodyLine> lines);
	SectionBody(const SectionBody&) = delete;
	SectionBody(SectionBody&&) = delete;
	SectionBody& operator=(const SectionBody&) = delete;
	SectionBody& operator=(SectionBody&&) = delete;
	~SectionBody();

	/// How many lines are left.
	size_t num_lines() const noexcept { return lines_.size(); }
	/// The next lines, which live until the next call.
	LineBlock next_block() noexcept;

  private:
	/// The lines that are left.
	std::span<const parser::BodyLine> lines_;
	std::vector<LineToken> tokens_;
	std::vector<size_t> ends_;
};

/// The transitions of an automaton by their names, which Rust code asks for block by block.
class NamedTransitions {
  public:
	NamedTransitions(const NamedTransitions&) = delete;
	NamedTransitions(NamedTransitions&&) = delete;
	NamedTransitions& operator=(const NamedTransitions&) = delete;
	NamedTransitions& operator=(NamedTransitions&&) = delete;

	/// The number of transitions, or of the lines with them.
	size_t num_transitions() const noexcept { return num_transitions_; }
	/// The next transitions, which live until the next call. There are none at the end and after an exception.
	virtual NamedTransitionList next_block() noexcept = 0;
	/// Whether there was an exception.
	bool has_failed() const noexcept { return guard_.has_failed(); }

	/// Throws what was thrown when a transition was read, or else the exception for a failed call.
	void check(const Status status) const { guard_.check(status); }

  protected:
	explicit NamedTransitions(const size_t num_transitions) : num_transitions_{num_transitions} {}
	~NamedTransitions() = default;

	Guard& guard() { return guard_; }

  private:
	size_t num_transitions_;
	Guard guard_{};
};

/// Takes the sections of a text from Rust code. The functions return @c false after an exception.
class SectionStore {
  public:
	bool start_section(Text kind) noexcept;
	bool add_values(Text key, TextList values) noexcept;
	bool add_lines(TextList sources, LineBlock lines) noexcept;

	/// The sections that the call with the result @p status stored. Throws the exception for a failed call.
	parser::Parsed take(Status status);

  private:
	parser::Parsed sections_{};
	Guard guard_{};
};

/// Builds an automaton from its parts and stores the names of its states.
using BuildFromParts = std::function<Status(const AutomatonParts&, NamedTransitions&, StateNames&)>;

/// Calls @p build with the parts of the automaton in @p section, whose names are taken as they are.
/// @param state_map The names of the states, which get the new ones too, or null.
void build_from(
	const parser::ParsedSection& section, SymbolReader& symbols, StateNames::Map* state_map, const BuildFromParts& build
);

/// Calls @p build with the parts of an automaton over intervals in @p section, where a line has several labels with `|`
///  between them. There is a transition for each label.
/// @param state_map The names of the states, which get the new ones too, or null.
void build_from_labels(const parser::ParsedSection& section, StateNames::Map* state_map, const BuildFromParts& build);

/// Calls @p build with the parts of @p automaton.
/// @param state_map The names of the states, which get the new ones too, or null.
void build_from(
	const IntermediateAut& automaton, SymbolReader& symbols, StateNames::Map* state_map, const BuildFromParts& build
);

} // namespace mata::ffi

#endif // MATA_FFI_PARSER_HH
