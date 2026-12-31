/** @file
 * @brief The sections of the `.mata` format for C++ callers. The builders of automata read their texts in Rust.
 */

#include "mata/parser/parser.hh"

#include "ffi/bridge/parser.hh"
#include "ffi/parser.hh"

#include <algorithm>
#include <cctype>
#include <functional>
#include <utility>

using mata::NameStore;
using mata::parser::BodyLine;
using mata::parser::Parsed;
using mata::parser::ParsedSection;

namespace {
/// Whether @p name is a part of @p text.
bool is_part_of(const std::string_view name, const std::string_view text) {
	const std::less_equal<const char*> is_before;
	return is_before(text.data(), name.data()) && is_before(name.data() + name.size(), text.data() + text.size());
}

/**
 * Reads the sections of @p input, or only the first one unless @p reads_all, and removes from @p input what was read.
 */
Parsed read_sections(std::string_view& input, const bool keep_quotes, const bool reads_all) {
	mata::ffi::SectionStore sections{};
	size_t num_read{0};
	Parsed read{sections.take(mata::ffi::read_sections(input, keep_quotes, reads_all, sections, num_read))};
	input.remove_prefix(num_read);
	return read;
}
} // namespace

bool mata::ffi::SectionStore::start_section(const Text kind) noexcept {
	return guard_.try_run([&] { sections_.emplace_back().type.assign(kind.begin(), kind.end()); });
}

bool mata::ffi::SectionStore::add_values(const Text key, const TextList values) noexcept {
	return guard_.try_run([&] {
		std::vector<std::string>& names{sections_.back().dict[std::string{key.begin(), key.end()}]};
		for (const Text value : values) { names.emplace_back(value.begin(), value.end()); }
	});
}

bool mata::ffi::SectionStore::add_lines(const TextList sources, const LineBlock lines) noexcept {
	return guard_.try_run([&] {
		ParsedSection& section{sections_.back()};
		NameStore& names{*section.name_store};
		const LineToken* token{lines.tokens.begin()};
		for (size_t i{0}; i < sources.size(); ++i) {
			const std::string_view source{sources[i].begin(), sources[i].end()};
			const std::string_view stored{names.store(source)};
			const LineToken* const last{lines.tokens.begin() + lines.ends[i]};
			BodyLine& line{section.body.emplace_back()};
			line.reserve(static_cast<size_t>(last - token));
			for (; token != last; ++token) {
				const std::string_view name{token->name.begin(), token->name.end()};
				if (is_part_of(name, source)) {
					const auto offset{static_cast<size_t>(name.data() - source.data())};
					line.emplace_back(stored.substr(offset, name.size()), token->is_quoted);
				} else {
					line.emplace_back(names.store(name), token->is_quoted);
				}
			}
		}
	});
}

Parsed mata::ffi::SectionStore::take(const Status status) {
	guard_.check(status);
	return std::move(sections_);
}

bool mata::NameStore::find(const std::string_view name, std::size_t& hint) const {
	// The range of the last chunk starting at or before the name.
	const auto next{
		std::ranges::upper_bound(ranges_, reinterpret_cast<std::uintptr_t>(name.data()), {}, &Range::begin)
	};
	if (next == ranges_.begin() || !std::prev(next)->spans(name)) { return false; }
	hint = static_cast<std::size_t>(std::prev(next) - ranges_.begin());
	return true;
}

void mata::NameStore::add_chunk(const std::size_t size) {
	const std::size_t capacity{std::max(size, chunk_capacity_)};
	chunks_.push_back(Chunk{.data = std::make_unique_for_overwrite<char[]>(capacity), .capacity = capacity});
	const auto begin{reinterpret_cast<std::uintptr_t>(chunks_.back().data.get())};
	ranges_.insert(std::ranges::upper_bound(ranges_, begin, {}, &Range::begin), Range{begin, begin + capacity});
	used_ = 0;
}

Parsed mata::parser::parse_mf(const std::string& input, const bool keep_quotes) {
	std::string_view view{input};
	return read_sections(view, keep_quotes, true);
}

Parsed mata::parser::parse_mf(std::istream& input, const bool keep_quotes) {
	return parse_mf(read_whole_stream(input), keep_quotes);
}

ParsedSection mata::parser::parse_mf_section(std::istream& input, const bool keep_quotes) {
	// Gather the lines of this section only, so that the stream stays at the next @TYPE line.
	std::string text;
	bool type_seen = false;
	std::string line;
	while (input.good()) {
		while (input.good() && std::isspace(input.peek())) { input.get(); }
		if (!input.good() || std::char_traits<char>::eof() == input.peek()) { break; }
		if (type_seen && '@' == input.peek()) { break; }
		std::getline(input, line);
		if (!type_seen && !line.empty() && '#' != line[0]) { type_seen = true; }
		text += line;
		text += '\n';
	}
	std::string_view view{text};
	return parse_mf_section_view(view, keep_quotes);
}

ParsedSection mata::parser::parse_mf_section(const std::string& input, const bool keep_quotes) {
	std::string_view view{input};
	return parse_mf_section_view(view, keep_quotes);
}

ParsedSection mata::parser::parse_mf_section_view(std::string_view& input, const bool keep_quotes) {
	Parsed sections{read_sections(input, keep_quotes, false)};
	return sections.empty() ? ParsedSection{} : std::move(sections.front());
}

const std::vector<std::string>& mata::parser::ParsedSection::operator[](const std::string& key) const {
	const auto it = this->dict.find(key);
	if (this->dict.end() == it) { throw std::runtime_error("Key '" + key + "' not found in parsed section"); }
	return it->second;
}

bool mata::parser::ParsedSection::operator==(const ParsedSection& rhs) const {
	return this->type == rhs.type && this->dict == rhs.dict && this->body == rhs.body;
}

std::ostream& mata::parser::operator<<(std::ostream& os, const ParsedSection& parsec) {
	os << "@" << parsec.type << "\n";
	for (const auto& [string, strings] : parsec.dict) {
		os << "%" << string;
		for (const std::string& str : strings) { os << " " << str; }
		os << "\n";
	}

	os << "# Body:\n";
	for (const auto& body_line : parsec.body) {
		bool first = true;
		for (const auto& token : body_line) {
			if (!first) { os << " "; }
			first = false;
			os << token.token;
		}
		os << "\n";
	}
	return os;
}
