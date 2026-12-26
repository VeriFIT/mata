#include <stdexcept>
#include <string>

#include "glue.hh"

using mata::nfa::RegexPrintMode;

namespace {

/// The text @p f prints, moved to the heap for the Rust side to own; if libmata threw, the kind and the message of
///  the exception instead, with @p failed set.
template <typename F> std::string* printed(F&& f, int* failed) noexcept {
	*failed = 1;
	try {
		auto* text{new std::string(std::forward<F>(f)())};
		*failed = 0;
		return text;
	} catch (const std::invalid_argument& ex) {
		return new std::string(std::string{"invalid_argument: "} + ex.what());
	} catch (const std::length_error& ex) {
		return new std::string(std::string{"length_error: "} + ex.what());
	} catch (const std::exception& ex) { return new std::string(std::string{"other: "} + ex.what()); }
}

RegexPrintMode mode_of(const int readable) { return readable != 0 ? RegexPrintMode::Readable : RegexPrintMode::Fast; }

} // namespace

extern "C" {

std::string* mcb_print_to_regex(const Nfa* aut, const int readable, int* failed) {
	return printed([&] { return aut->print_to_regex(mode_of(readable)); }, failed);
}

std::string* mcb_print_to_smtlib_regex(const Nfa* aut, const int readable, int* failed) {
	return printed([&] { return aut->print_to_smtlib_regex(mode_of(readable)); }, failed);
}

const char* mcb_text_data(const std::string* text) { return text->data(); }

size_t mcb_text_size(const std::string* text) { return text->size(); }

void mcb_text_free(std::string* text) { delete text; }

} // extern "C"
