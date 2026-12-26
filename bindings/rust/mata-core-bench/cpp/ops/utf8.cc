#include "glue.hh"

extern "C" {

Nfa* mcb_decode_utf8(const Nfa* aut) {
	return boxed([&] { return aut->decode_utf8(); });
}

} // extern "C"
