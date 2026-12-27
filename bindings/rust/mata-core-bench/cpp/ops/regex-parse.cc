#include <cstdint>
#include <string>

#include "glue.hh"
#include "mata/parser/re2parser.hh"

namespace {

mata::parser::Re2Options options_of(const std::uint32_t flags, const std::int64_t max_mem) {
	mata::parser::Re2Options options{};
	options.keep_epsilon = flags & 1;
	options.epsilon = 306;
	options.encoding = (flags & 2) ? Encoding::Utf8 : Encoding::Latin1;
	options.trim = flags & 4;
	options.reduce = flags & 8;
	options.max_mem = max_mem;
	return options;
}

} // namespace

extern "C" {

/// create_nfa(pattern, options): the automaton, or null and the exception libmata threw as kind and message.
Nfa* mcb_re2_create_nfa(
	const std::uint8_t* pattern,
	const size_t len,
	const std::uint32_t flags,
	const std::int64_t max_mem,
	std::string** error
) noexcept {
	try {
		const std::string text{reinterpret_cast<const char*>(pattern), len};
		return new Nfa{mata::parser::create_nfa(text, options_of(flags, max_mem))};
	} catch (const std::exception& ex) {
		std::string kind{"other"};
		if (dynamic_cast<const std::invalid_argument*>(&ex)) {
			kind = "invalid_argument";
		} else if (dynamic_cast<const std::length_error*>(&ex)) {
			kind = "length_error";
		} else if (dynamic_cast<const std::runtime_error*>(&ex)) {
			kind = "runtime_error";
		}
		*error = new std::string{kind + ": " + ex.what()};
		return nullptr;
	}
}

} // extern "C"
