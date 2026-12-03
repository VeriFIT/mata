/** @file
 * @brief Builders of interval NFAs, and the reader and writer of their `@NFA-intervals` sections.
 */

#include "mata/nfaintv/builder.hh"
#include "mata/nfa/builder.hh"

#include "../explicit-section-reader.hh"
#include "../mata-writer.hh"

#include <algorithm>
#include <array>
#include <charconv>
#include <cstdint>
#include <fstream>
#include <stdexcept>
#include <unordered_set>
#include <vector>

namespace {

using mata::EPSILON;
using mata::nfaintv::Interval;
using mata::nfaintv::NfaIntv;
using mata::nfaintv::State;
using mata::nfaintv::Symbol;
using mata::nfaintv::builder::NameStateMap;

/// The last symbol of the alphabet, `\max`.
constexpr Symbol MAX_SYMBOL{EPSILON - 1};

/// Reads the intervals of one label, see the documentation of `mata/nfaintv/builder.hh` for the syntax.
class LabelReader {
  public:
	explicit LabelReader(const std::string_view label) : label_{label} {
		// A quoted label keeps its quotes under `keep_quotes`; `"` is no letter, so they can only be such quotes.
		if (label_.size() >= 2 && label_.front() == '"' && label_.back() == '"') {
			label_ = label_.substr(1, label_.size() - 2);
		}
	}

	/// Appends the intervals of the label to @p intervals, which may then overlap.
	void read(std::vector<Interval>& intervals) {
		if (label_ == mata::EPSILON_NAME) {
			intervals.emplace_back(EPSILON);
			return;
		}
		if (label_.empty()) { fail("an empty label"); }
		if (label_.front() != '[') {
			const Symbol symbol{letter(false)};
			if (pos_ != label_.size()) { fail("a label outside a class is a single letter"); }
			intervals.emplace_back(symbol);
			return;
		}

		++pos_;
		const bool negated{pos_ < label_.size() && label_[pos_] == '^'};
		if (negated) { ++pos_; }
		std::vector<Interval> items;
		while (true) {
			if (pos_ == label_.size()) { fail("missing ']'"); }
			if (label_[pos_] == ']') { break; }
			const Symbol lo{letter(true)};
			Symbol hi{lo};
			if (pos_ < label_.size() && label_[pos_] == '-') {
				++pos_;
				if (pos_ == label_.size() || label_[pos_] == ']') { fail("a range without its end"); }
				hi = letter(true);
				if (hi < lo) { fail("a range whose end is below its start"); }
			}
			items.emplace_back(lo, hi);
		}
		if (++pos_ != label_.size()) { fail("characters after ']'"); }
		if (!negated) {
			intervals.insert(intervals.end(), items.begin(), items.end());
			return;
		}

		std::ranges::sort(items);
		// The lowest symbol not yet known to be in an item; 64 bits, as it may pass MAX_SYMBOL.
		uint64_t next{0};
		for (const Interval item : items) {
			if (item.lo > next) { intervals.emplace_back(static_cast<Symbol>(next), item.lo - 1); }
			next = std::max(next, uint64_t{item.hi} + 1);
		}
		if (next <= MAX_SYMBOL) { intervals.emplace_back(static_cast<Symbol>(next), MAX_SYMBOL); }
	}

  private:
	[[noreturn]] void fail(const std::string_view reason) const {
		throw std::runtime_error("Invalid interval label '" + std::string{label_} + "': " + std::string{reason});
	}

	/// Reads the letter at the position; @p in_class Whether the letter is inside a class.
	Symbol letter(const bool in_class) {
		const char ch{label_[pos_]};
		if (ch == '\\') {
			const std::string_view rest{label_.substr(pos_)};
			if (rest.starts_with("\\u{")) { return hex(); }
			if (rest.starts_with("\\min")) {
				pos_ += 4;
				return 0;
			}
			if (rest.starts_with("\\max")) {
				pos_ += 4;
				return MAX_SYMBOL;
			}
			if (++pos_ == label_.size()) { fail("a '\\' escaping nothing"); }
			return character();
		}
		if (ch == '"') { fail("'\"' is written as \\u{22}"); }
		if (in_class && ch == '-') { fail("an unescaped '-' outside a range"); }
		return character();
	}

	/// Reads the letter `\u{hex}` at the position.
	Symbol hex() {
		pos_ += 3;
		const size_t end{label_.find('}', pos_)};
		if (end == std::string_view::npos) { fail("missing '}' of '\\u{'"); }
		const char* const first{label_.data() + pos_};
		const char* const last{label_.data() + end};
		Symbol value{};
		const auto [ptr, error]{std::from_chars(first, last, value, 16)};
		if (first == last || error != std::errc{} || ptr != last) { fail("no hexadecimal symbol in '\\u{...}'"); }
		if (value == EPSILON) { fail("\\u{ffffffff} is EPSILON, written <eps>"); }
		pos_ = end + 1;
		return value;
	}

	/// Reads the UTF-8 encoded character at the position as its code point.
	Symbol character() {
		const auto lead{static_cast<unsigned char>(label_[pos_])};
		if (lead < 0x80) {
			++pos_;
			return lead;
		}
		size_t length{};
		Symbol code{};
		if ((lead & 0xE0U) == 0xC0U) {
			length = 2;
			code = lead & 0x1FU;
		} else if ((lead & 0xF0U) == 0xE0U) {
			length = 3;
			code = lead & 0x0FU;
		} else if ((lead & 0xF8U) == 0xF0U) {
			length = 4;
			code = lead & 0x07U;
		} else {
			fail("invalid UTF-8");
		}
		if (pos_ + length > label_.size()) { fail("truncated UTF-8"); }
		for (size_t i{1}; i < length; ++i) {
			const auto byte{static_cast<unsigned char>(label_[pos_ + i])};
			if ((byte & 0xC0U) != 0x80U) { fail("invalid UTF-8"); }
			code = (code << 6U) | (byte & 0x3FU);
		}
		constexpr std::array<Symbol, 5> MIN_CODE{0, 0, 0x80, 0x8'00, 0x1'00'00};
		if (code < MIN_CODE[length] || code > 0x10'FF'FF || (code >= 0xD8'00 && code <= 0xDF'FF)) {
			fail("invalid UTF-8");
		}
		pos_ += length;
		return code;
	}

	std::string_view label_;
	size_t pos_{0};
};

/// Gives the states of state names, as @c mata::nfa::builder::construct() does: a name of @p state_map allocates its
///  state, and a new name gets the lowest state the automaton does not have and no name of the map has.
class StateNames {
  public:
	StateNames(NfaIntv& aut, NameStateMap& state_map) : aut_{aut}, state_map_{state_map}, new_states_{state_map} {}

	State operator()(const std::string_view name) {
		if (const auto it{state_map_.find(name)}; it != state_map_.end()) { return aut_.add_state(it->second); }
		const State state{aut_.add_state(new_states_.next(aut_.num_of_states()))};
		state_map_.emplace(name, state);
		return state;
	}

  private:
	NfaIntv& aut_;
	NameStateMap& state_map_;
	mata::parser::NewStates new_states_;
};

/// Writes the letter of @p symbol: digits and ASCII letters as they are, `\u{hex}` otherwise.
void write_letter(mata::parser::MataWriter& writer, const Symbol symbol) {
	if ((symbol >= '0' && symbol <= '9') || (symbol >= 'a' && symbol <= 'z') || (symbol >= 'A' && symbol <= 'Z')) {
		writer << static_cast<char>(symbol);
		return;
	}
	std::array<char, 8> digits{};
	const char* const end{std::to_chars(digits.data(), digits.data() + digits.size(), symbol, 16).ptr};
	writer << "\\u{" << std::string_view{digits.data(), end} << '}';
}

void write_mata(const NfaIntv& aut, mata::parser::MataWriter& writer) {
	writer << "@" << mata::nfaintv::builder::TYPE_NFA_INTERVALS << "\n" << "%Alphabet-utf\n";
	if (!aut.initial.empty()) {
		writer << "%Initial";
		for (const State state : aut.initial) { writer << " q" << state; }
		writer.end_line();
	}
	if (!aut.final.empty()) {
		writer << "%Final";
		for (const State state : aut.final) { writer << " q" << state; }
		writer.end_line();
	}
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source].entries()) {
			for (const State target : entry.targets) {
				writer << 'q' << source << ' ';
				if (entry.interval().is_epsilon()) {
					writer << mata::EPSILON_NAME;
				} else {
					writer << '[';
					write_letter(writer, entry.lo);
					if (entry.hi != entry.lo) {
						writer << '-';
						write_letter(writer, entry.hi);
					}
					writer << ']';
				}
				writer << " q" << target;
				writer.end_line();
			}
		}
	}
}

} // namespace

namespace mata::nfaintv {

void print_to_mata(const NfaIntv& aut, std::ostream& output) {
	parser::MataWriter writer{output};
	write_mata(aut, writer);
	writer.flush();
}

std::string print_to_mata(const NfaIntv& aut) {
	parser::MataWriter writer;
	write_mata(aut, writer);
	return writer.take();
}

} // namespace mata::nfaintv

namespace mata::nfaintv::builder {

NfaIntv create_single_word_nfa(const Word& word) {
	const size_t word_size{word.size()};
	NfaIntv aut{word_size + 1};
	aut.initial.insert(0);
	aut.final.insert(nfa::to_state(word_size));
	for (State state{0}; state < word_size; ++state) { aut.add_transition(state, word[state], state + 1); }
	return aut;
}

NfaIntv create_empty_string_nfa() {
	NfaIntv aut{1};
	aut.initial.insert(0);
	aut.final.insert(0);
	return aut;
}

NfaIntv create_sigma_star_nfa(const std::span<const Interval> alphabet) {
	NfaIntv aut{create_empty_string_nfa()};
	for (const Interval interval : alphabet) { aut.delta.add(0, interval, 0); }
	return aut;
}

NfaIntv create_random_nfa_tabakov_vardi(
	const size_t num_of_states,
	const size_t alphabet_size,
	const double states_transitions_ratio_per_symbol,
	const double final_state_density,
	const std::optional<unsigned int>& seed
) {
	return NfaIntv::from_nfa(
		nfa::builder::create_random_nfa_tabakov_vardi(
			num_of_states, alphabet_size, states_transitions_ratio_per_symbol, final_state_density, seed
		)
	);
}

NfaIntv construct(const parser::ParsedSection& parsec, NameStateMap* state_map) {
	if (parsec.type != TYPE_NFA_INTERVALS) {
		throw std::runtime_error(
			std::string{__func__} + ": expecting type \"" + std::string{TYPE_NFA_INTERVALS} + "\", got \"" +
			parsec.type + "\""
		);
	}
	NameStateMap tmp_state_map;
	if (state_map == nullptr) { state_map = &tmp_state_map; }

	NfaIntv aut;
	StateNames state_of{aut, *state_map};
	if (const auto it{parsec.dict.find("Initial")}; it != parsec.dict.end()) {
		for (const std::string& name : it->second) { aut.initial.insert(state_of(name)); }
	}
	if (const auto it{parsec.dict.find("Final")}; it != parsec.dict.end()) {
		for (const std::string& name : it->second) { aut.final.insert(state_of(name)); }
	}

	std::vector<Interval> intervals;
	for (const parser::BodyLine& line : parsec.body) {
		if (line.size() < 3 || line.size() % 2 == 0) {
			throw std::runtime_error("Invalid transition: " + utils::to_string(line));
		}
		// Sequenced, so that a mapped source is allocated before a new target gets a state.
		const State source{state_of(line[0].token)};
		intervals.clear();
		for (size_t i{1}; i + 1 < line.size(); i += 2) {
			if (i > 1 && (line[i - 1].quoted || line[i - 1].token != "|")) {
				throw std::runtime_error("Invalid transition, labels are joined by '|': " + utils::to_string(line));
			}
			if (const std::string_view token{line[i].token};
				!line[i].quoted && token.size() == 1 && std::string_view{"&|!()"}.contains(token[0])) {
				throw std::runtime_error("Invalid transition, an operator is no label: " + utils::to_string(line));
			}
			LabelReader{line[i].token}.read(intervals);
		}
		const State target{state_of(line.back().token)};
		for (const Interval interval : intervals) { aut.delta.add(source, interval, target); }
	}
	return aut;
}

NfaIntv construct(const IntermediateAut& inter_aut, NameStateMap* state_map) {
	if (!inter_aut.is_nfa() || inter_aut.alphabet_type != IntermediateAut::AlphabetType::Intervals) {
		throw std::runtime_error(
			std::string{__func__} + ": expecting type \"" + std::string{TYPE_NFA_INTERVALS} + "\""
		);
	}
	NameStateMap tmp_state_map;
	if (state_map == nullptr) { state_map = &tmp_state_map; }

	NfaIntv aut;
	StateNames state_of{aut, *state_map};
	for (const std::string& name : inter_aut.initial_formula.collect_node_names()) {
		aut.initial.insert(state_of(name));
	}

	std::vector<Interval> intervals;
	for (const auto& [formula_node, formula_graph] : inter_aut.transitions) {
		const FormulaGraphChildren children{formula_graph.children()};
		if (children.size() != 2 || !children[0].node().is_operand() || !children[1].node().is_operand()) {
			throw std::runtime_error("Invalid transition");
		}
		const State source{state_of(formula_node.name())};
		intervals.clear();
		LabelReader{children[0].node().name()}.read(intervals);
		const State target{state_of(children[1].node().name())};
		for (const Interval interval : intervals) { aut.delta.add(source, interval, target); }
	}

	// The final states as in nfa::builder::construct(): a constant true or a conjunction of negated states makes final
	//  every named state not negated.
	std::unordered_set<std::string> final_names;
	if (!inter_aut.final_formula.node().is_constant()) { final_names = inter_aut.final_formula.collect_node_names(); }
	if (inter_aut.final_formula.node().is_true() || inter_aut.are_final_states_conjunction_of_negation()) {
		for (const auto& [name, state] : *state_map) {
			if (!final_names.contains(name)) { aut.final.insert(state); }
		}
	} else {
		for (const std::string& name : final_names) { aut.final.insert(state_of(name)); }
	}
	return aut;
}

void construct(NfaIntv* result, const IntermediateAut& inter_aut, NameStateMap* state_map) {
	*result = construct(inter_aut, state_map);
}

NfaIntv parse_from_mata(const std::string& nfa_in_mata, NameStateMap* state_map, const bool keep_quotes) {
	const parser::Parsed parsed{parser::parse_mf(nfa_in_mata, keep_quotes)};
	if (parsed.size() != 1) {
		throw std::runtime_error(
			"The number of sections in the input is '" + std::to_string(parsed.size()) + "'. Required is '1'."
		);
	}
	return construct(parsed[0], state_map);
}

NfaIntv parse_from_mata(std::istream& nfa_stream, NameStateMap* state_map, const bool keep_quotes) {
	return parse_from_mata(parser::read_whole_stream(nfa_stream), state_map, keep_quotes);
}

NfaIntv parse_from_mata(const std::filesystem::path& nfa_file, NameStateMap* state_map, const bool keep_quotes) {
	std::ifstream file_stream{nfa_file};
	if (!file_stream) { throw std::runtime_error("Could not open file '" + nfa_file.string() + "'"); }
	return parse_from_mata(file_stream, state_map, keep_quotes);
}

NfaIntv create_from_regex(const std::string& regex, const bool reduce) {
	return NfaIntv::from_nfa(nfa::builder::create_from_regex(regex, reduce));
}

NfaIntv create_from_regex(const std::string& regex, const parser::Re2Options& options) {
	parser::Re2Options options_with_epsilon{options};
	options_with_epsilon.epsilon = EPSILON;
	return NfaIntv::from_nfa(nfa::builder::create_from_regex(regex, options_with_epsilon));
}

} // namespace mata::nfaintv::builder
