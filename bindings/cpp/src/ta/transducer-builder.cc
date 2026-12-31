/** @file
 * @brief Explicit ranked tree transducer reader.
 */

#include "mata/ta/transducer-builder.hh"

#include "../ffi/bridge/trees.hh"
#include "../ffi/parser.hh"
#include "trees.hh"

#include <fstream>
#include <stdexcept>

namespace mata::ta::transducer_builder {

TreeTransducer construct(const parser::ParsedSection& section, Alphabet* alphabet, NameStateMap* state_map) {
	return build_from_section<TreeTransducer>(section, alphabet, state_map, ffi::tt_build_from_section);
}

TreeTransducer parse_from_mata(const std::string& input, Alphabet* alphabet, NameStateMap* state_map) {
	return parse_text<TreeTransducer>(input, alphabet, state_map, ffi::tt_read_mata);
}

TreeTransducer parse_from_mata(std::istream& input, Alphabet* alphabet, NameStateMap* state_map) {
	return parse_from_mata(parser::read_whole_stream(input), alphabet, state_map);
}

TreeTransducer parse_from_mata(const std::filesystem::path& input, Alphabet* alphabet, NameStateMap* state_map) {
	std::ifstream stream{input};
	if (!stream) { throw std::runtime_error("Cannot open TT file: " + input.string()); }
	return parse_from_mata(stream, alphabet, state_map);
}

} // namespace mata::ta::transducer_builder
