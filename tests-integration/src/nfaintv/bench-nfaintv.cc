/** @file
 * @brief Compare the interval NFA operations with `mata::nfa` on automata-lib-bench instances.
 *
 * Usage: `bench-nfaintv --rep <mata|intv> [--no-inclusion] <aut.mata>...`.
 * Times the left-folded intersection, emptiness and inclusion. Conversion to @c NfaIntv and intervals in results are
 *  reported separately. One representation per process; the caller compares the OUTCOME lines.
 */

#include <algorithm>
#include <chrono>
#include <fstream>
#include <iostream>
#include <string>
#include <vector>

#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/mintermization.hh"
#include "mata/parser/parser.hh"

namespace {

using mata::State;
using mata::Symbol;
using mata::nfaintv::NfaIntv;

/// Prints the time of one run of @p f; a run under 10 ms is repeated for about 50 ms and the mean printed.
template <typename F> auto timed(const char* operation, const char* rep, F&& f) {
	using Clock = std::chrono::steady_clock;
	auto start{Clock::now()};
	auto result{f()};
	std::chrono::duration<double> elapsed{Clock::now() - start};
	if (elapsed.count() < 0.01) {
		const int repeats{static_cast<int>(std::min(1000.0, 0.05 / std::max(elapsed.count(), 1e-7)))};
		start = Clock::now();
		for (int i{0}; i < repeats; ++i) { result = f(); }
		elapsed = (Clock::now() - start) / std::max(repeats, 1);
	}
	std::cout << "TIME " << operation << ' ' << rep << ' ' << elapsed.count() << '\n' << std::flush;
	return result;
}

mata::IntermediateAut load_intermediate(const std::string& filename) {
	std::fstream fs(filename, std::ios::in);
	if (!fs) { throw std::runtime_error("could not open file: " + filename); }
	const mata::parser::Parsed parsed{mata::parser::parse_mf(fs, true)};
	if (parsed.size() != 1 || !parsed[0].type.starts_with(mata::nfa::TYPE_NFA)) {
		throw std::runtime_error(filename + ": not a single NFA section");
	}
	return mata::IntermediateAut::parse_from_mf(parsed)[0];
}

/// Loads the inputs as the ALB harness does, except that decimal symbol names keep their value, so character codes
///  stay contiguous. Bitvector inputs are mintermized; their minterm numbers carry no order.
std::vector<mata::nfa::Nfa> load(const std::vector<std::string>& files) {
	std::vector<mata::IntermediateAut> auts;
	for (const std::string& file : files) { auts.push_back(load_intermediate(file)); }
	const bool bitvector{std::ranges::any_of(auts, [](const auto& aut) {
		return aut.alphabet_type == mata::IntermediateAut::AlphabetType::Bitvector;
	})};
	if (bitvector) {
		auts = mata::Mintermization{}.mintermize(auts);
		std::cout << "INFO symbols minterm\n";
	} else {
		try {
			mata::IntAlphabet probe;
			std::vector<mata::nfa::Nfa> nfas;
			for (const auto& aut : auts) { nfas.push_back(mata::nfa::builder::construct(aut, &probe)); }
			std::cout << "INFO symbols int\n";
			return nfas;
		} catch (const std::exception&) { std::cout << "INFO symbols named\n"; }
	}
	static mata::OnTheFlyAlphabet alphabet;
	std::vector<mata::nfa::Nfa> nfas;
	for (const auto& aut : auts) { nfas.push_back(mata::nfa::builder::construct(aut, &alphabet)); }
	return nfas;
}

bool has_epsilon(const mata::nfa::Nfa& aut) {
	return std::ranges::any_of(aut.delta, [](const auto& post) {
		return std::ranges::any_of(post, [](const auto& symbol_post) { return symbol_post.symbol == mata::EPSILON; });
	});
}

/// The symbol-to-target map sizes of either representation, not the byte sizes of their different entries.
template <typename Aut> void report_size(const char* population, const char* rep, const Aut& aut) {
	size_t entries{0};
	size_t targets{0};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source]) {
			++entries;
			targets += entry.targets.size();
		}
	}
	std::cout << "SIZE " << population << ' ' << rep << ' ' << entries << ' ' << targets << '\n';
}

struct Outcome {
	size_t product_states{0};
	bool empty{false};
	int included{-1};
	bool operator==(const Outcome&) const = default;
};

Outcome measure(const std::string& rep, const std::vector<mata::nfa::Nfa>& auts, const bool inclusion) {
	Outcome out;
	if (rep == "mata") {
		for (const auto& aut : auts) { report_size("input", rep.c_str(), aut); }
		if (auts.size() >= 2) {
			const mata::nfa::Nfa product{timed("intersection", rep.c_str(), [&] {
				mata::nfa::Nfa acc{mata::nfa::intersection(auts[0], auts[1])};
				for (size_t i{2}; i < auts.size(); ++i) { acc = mata::nfa::intersection(acc, auts[i]); }
				return acc;
			})};
			report_size("product", rep.c_str(), product);
			out.product_states = product.num_of_states();
			out.empty = timed("emptiness", rep.c_str(), [&] { return product.is_lang_empty(); });
		}
		if (inclusion && auts.size() >= 2) {
			out.included = timed("inclusion", rep.c_str(), [&] { return mata::nfa::is_included(auts[0], auts[1]); });
		}
		return out;
	}

	const std::vector<NfaIntv> intv_auts{timed("convert", rep.c_str(), [&] {
		std::vector<NfaIntv> result;
		for (const auto& aut : auts) { result.push_back(NfaIntv::from_nfa(aut)); }
		return result;
	})};
	for (const auto& aut : intv_auts) { report_size("input", rep.c_str(), aut); }
	if (auts.size() >= 2) {
		const NfaIntv product{timed("intersection", rep.c_str(), [&] {
			NfaIntv acc{mata::nfaintv::intersection(intv_auts[0], intv_auts[1])};
			for (size_t i{2}; i < intv_auts.size(); ++i) { acc = mata::nfaintv::intersection(acc, intv_auts[i]); }
			return acc;
		})};
		report_size("product", rep.c_str(), product);
		out.product_states = product.num_of_states();
		out.empty = timed("emptiness", rep.c_str(), [&] { return product.is_lang_empty(); });
	}
	if (inclusion && intv_auts.size() >= 2) {
		out.included =
			timed("inclusion", rep.c_str(), [&] { return mata::nfaintv::is_included(intv_auts[0], intv_auts[1]); });
	}
	return out;
}

} // namespace

int main(const int argc, char* argv[]) {
	std::vector<std::string> args{argv + 1, argv + argc};
	if (args.size() < 2) {
		std::cerr << "usage: bench-nfaintv --rep <mata|intv> [--no-inclusion] <aut.mata>...\n";
		return EXIT_FAILURE;
	}
	if (args[0] != "--rep") {
		std::cerr << "--rep must come first\n";
		return EXIT_FAILURE;
	}
	const std::string rep{args[1]};
	if (rep != "mata" && rep != "intv") {
		std::cerr << "unknown representation: " << rep << '\n';
		return EXIT_FAILURE;
	}
	args.erase(args.begin(), args.begin() + 2);
	bool inclusion{true};
	if (args[0] == "--no-inclusion") {
		inclusion = false;
		args.erase(args.begin());
	}
	try {
		const auto auts{load(args)};
		if (std::ranges::any_of(auts, has_epsilon)) {
			std::cout << "SKIP epsilon transitions\n";
			return 3;
		}
		const auto out{measure(rep, auts, inclusion)};
		std::cout << "OUTCOME " << out.product_states << ' ' << out.empty << ' ' << out.included << '\n';
		return 0;
	} catch (const std::exception& error) {
		std::cerr << "SKIP " << error.what() << '\n';
		return 3;
	}
}
