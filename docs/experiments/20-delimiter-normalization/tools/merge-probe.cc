// Delimiter-ordering and noodle-merging variants on dumped equation products (z3-noodler pipeline: forward
//  simulation reduce, then noodlify_mult_eps without {ε} segments).
// usage: merge-probe <variant> <product.mata>   prints one TSV line:
//   file, variant, product states, product transitions, noodles, segment states, preparation s, noodlification s
//   variants: off | cur (order lhs-first, reduce) | rev (order rhs-first, reduce)
//             | red-cur (reduce, order lhs-first, reduce) | cur-merge (cur, then merge_noodles)
//             | off-bi | cur-bi | rev-bi (as off/cur/rev, plus backward simulation reduce)
#include <chrono>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/applications/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"

using namespace mata;
using namespace mata::nfa;
namespace seg = mata::applications::strings::seg_nfa;

namespace {
double since(const std::chrono::steady_clock::time_point start) {
	return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}
} // namespace

int main(int argc, char** argv) {
	if (argc != 3) { return 2; }
	const std::string variant{argv[1]};
	IntAlphabet alphabet{};
	const Nfa product{builder::parse_from_mata(std::filesystem::path{argv[2]}, &alphabet)};
	const std::vector<Symbol> lhs_first{EPSILON, EPSILON - 1};
	const std::vector<Symbol> rhs_first{EPSILON - 1, EPSILON};

	auto start{std::chrono::steady_clock::now()};
	Nfa aut{product};
	if (variant == "cur" || variant == "cur-merge") {
		aut = reduce(order_adjacent_markers(aut, lhs_first));
	} else if (variant == "rev") {
		aut = reduce(order_adjacent_markers(aut, rhs_first));
	} else if (variant == "red-cur") {
		aut = reduce(order_adjacent_markers(reduce(aut), lhs_first));
	} else if (variant == "cur-bi" || variant == "rev-bi" || variant == "off-bi") {
		if (variant != "off-bi") { aut = order_adjacent_markers(aut, variant == "cur-bi" ? lhs_first : rhs_first); }
		aut = reduce(aut);
		aut = reduce(aut, nullptr, {{"algorithm", "simulation"}, {"direction", "backward"}});
	} else if (variant == "off") {
		aut = reduce(aut);
	} else {
		return 2;
	}
	const double prepare_s{since(start)};
	start = std::chrono::steady_clock::now();
	auto noodles{seg::noodlify_mult_eps(aut, {EPSILON, EPSILON - 1}, false)};
	if (variant == "cur-merge") { noodles = seg::merge_noodles(std::move(noodles)); }
	const double noodlify_s{since(start)};
	size_t segment_states{0};
	for (const auto& noodle : noodles) {
		for (const auto& [segment, counter] : noodle) { segment_states += segment.to_nfa().num_of_states(); }
	}
	std::printf(
		"%s\t%s\t%zu\t%zu\t%zu\t%zu\t%.6f\t%.6f\n", std::filesystem::path{argv[2]}.filename().c_str(), variant.c_str(),
		aut.num_of_states(), aut.delta.num_of_transitions(), noodles.size(), segment_states, prepare_s, noodlify_s
	);
}
