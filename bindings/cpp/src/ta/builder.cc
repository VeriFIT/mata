/** @file
 * @brief Explicit ranked tree automaton reader.
 */

#include "mata/ta/builder.hh"

#include "../ffi/bridge/trees.hh"
#include "../ffi/parser.hh"
#include "trees.hh"

#include <fstream>
#include <stdexcept>

namespace mata::ta::builder {

Ta construct(const parser::ParsedSection& section, Alphabet* alphabet, NameStateMap* state_map) {
	return build_from_section<Ta>(section, alphabet, state_map, ffi::ta_build_from_section);
}

Ta parse_from_mata(const std::string& input, Alphabet* alphabet, NameStateMap* state_map) {
	return parse_text<Ta>(input, alphabet, state_map, ffi::ta_read_mata);
}

Ta parse_from_mata(std::istream& input, Alphabet* alphabet, NameStateMap* state_map) {
	return parse_from_mata(parser::read_whole_stream(input), alphabet, state_map);
}

Ta parse_from_mata(const std::filesystem::path& input, Alphabet* alphabet, NameStateMap* state_map) {
	std::ifstream stream{input};
	if (!stream) { throw std::runtime_error("cannot open TA input file: " + input.string()); }
	return parse_from_mata(stream, alphabet, state_map);
}

} // namespace mata::ta::builder
