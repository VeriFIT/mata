#include <stdexcept>
#include <string_view>

#include "mata/nft/builder.hh"
#include "nft-glue.hh"

namespace {

constexpr std::string_view PRINTED{R"(@NFT-explicit
%Alphabet-auto
%Initial q0
%Final q2
%Levels q0:0 q1:1 q2:0
%LevelsNum 2
q0 <dntcr> q1
q1 <eps> q2
)"};

constexpr std::string_view SPARSE{R"(@NFT
%Initial q10 q2
%Final q7
%LevelsNum 3
%Levels q10:0 q2:0 q7:0 q4:1 q9:2
q10 11 q4
q4 12 q9
q9 13 q7
q2 11 q4
)"};

} // namespace

extern "C" {

Nft* mcb_nft_parse_explicit(const int fixture) {
	return boxed_nft([&] {
		auto result{mata::nft::builder::parse_explicit_from_mata(fixture == 0 ? PRINTED : SPARSE)};
		if (!result) { throw std::runtime_error("the explicit NFT fixture did not parse"); }
		return std::move(*result);
	});
}

} // extern "C"
