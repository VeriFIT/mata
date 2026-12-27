#include "mata/nfa/builder.hh"
#include <stdexcept>
#include <string_view>

#include "glue.hh"

extern "C" {

Nfa* mcb_create_random_nfa_sparse(const Nfa*) {
	return boxed([] { return mata::nfa::builder::create_random_nfa_tabakov_vardi(64, 2, 0.25, 0.375, 123); });
}

Nfa* mcb_create_random_nfa_bitmap(const Nfa*) {
	return boxed([] { return mata::nfa::builder::create_random_nfa_tabakov_vardi(16, 2, 16.0, 0.25, 7); });
}

Nfa* mcb_parse_explicit_nfa(const int fixture) {
	return boxed([&] {
		constexpr std::string_view PRINTED{R"(@NFA-explicit
%Alphabet-auto
%Initial q2
%Final q3
q2 <eps> q0
q0 7 q3
q3 4294967294 q3
)"};
		constexpr std::string_view SPARSE{R"(@NFA
%Initial q10 q2
%Final q7
q10 11 q4
q4 12 q7
q2 11 q4
)"};
		auto result{mata::nfa::builder::parse_explicit_from_mata(fixture == 0 ? PRINTED : SPARSE)};
		if (!result) { throw std::runtime_error("the explicit NFA fixture did not parse"); }
		return std::move(*result);
	});
}

} // extern "C"
