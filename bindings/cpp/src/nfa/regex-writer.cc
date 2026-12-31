/** @file
 * @brief Printing an NFA as a regular expression.
 *
 * The conversion is written in Rust. Here is the output.
 */

#include "mata/alphabet.hh"
#include "mata/nfa/nfa.hh"

#include "../ffi/bridge/regex.hh"
#include "../ffi/text.hh"

#include <fstream>
#include <ios>
#include <ostream>
#include <sstream>
#include <string>
#include <utility>

using namespace mata::nfa;

namespace {

/// Writes the regex of @p aut to @p output and flushes it.
void write_regex(
	const Nfa& aut,
	const mata::ffi::RegexSyntax syntax,
	const RegexPrintMode mode,
	const mata::Alphabet* const alphabet,
	std::ostream& output
) {
	mata::ffi::SymbolNamer names{alphabet != nullptr ? alphabet : aut.alphabet.get()};
	mata::ffi::Output target{output};
	const mata::ffi::Status status{mata::ffi::write_regex(aut, mode != RegexPrintMode::Fast, syntax, names, target)};
	names.check();
	target.finish(status);
}

std::string regex_of(
	const Nfa& aut, const mata::ffi::RegexSyntax syntax, const RegexPrintMode mode, const mata::Alphabet* alphabet
) {
	std::ostringstream output{};
	// The stream would hide that there is not enough memory.
	output.exceptions(std::ios::badbit);
	write_regex(aut, syntax, mode, alphabet, output);
	return std::move(output).str();
}

} // namespace

std::string Nfa::print_to_regex(const RegexPrintMode mode, const Alphabet* alphabet) const {
	return regex_of(*this, ffi::RegexSyntax::Re2, mode, alphabet);
}

std::string Nfa::print_to_smtlib_regex(const RegexPrintMode mode, const Alphabet* alphabet) const {
	return regex_of(*this, ffi::RegexSyntax::SmtLib, mode, alphabet);
}

void Nfa::print_to_regex(std::ostream& output, const RegexPrintMode mode, const Alphabet* alphabet) const {
	write_regex(*this, ffi::RegexSyntax::Re2, mode, alphabet, output);
}

void Nfa::print_to_regex(const std::string& filename, const RegexPrintMode mode, const Alphabet* alphabet) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	output.exceptions(std::ios::failbit | std::ios::badbit);
	print_to_regex(output, mode, alphabet);
	output.close();
}
