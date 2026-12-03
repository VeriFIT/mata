/** @file
 * @brief Compare the interval NFA operations with `mata::nfa` on automata-lib-bench instances.
 *
 * Usage: `bench-nfaintv --rep <mata|intv> [--no-inclusion] [--ops <op,...>] <aut.mata>...`.
 * The default operation group `product` times the left-folded intersection, emptiness and inclusion; `--ops` selects
 *  operations of @c measure_op() instead, printing `RESULT <op> <value>` for the caller to compare. Conversion to
 *  @c NfaIntv and intervals in results are reported separately. One representation per process.
 */

#include <algorithm>
#include <chrono>
#include <fstream>
#include <iostream>
#include <ranges>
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

/// The ordinary symbols of @p auts, as mata's complement and universality take them.
mata::utils::OrdVector<Symbol> used_symbols(const std::vector<mata::nfa::Nfa>& auts) {
	mata::utils::OrdVector<Symbol> symbols;
	for (const auto& aut : auts) {
		for (State source{0}; source < aut.delta.num_of_states(); ++source) {
			for (const auto& symbol_post : aut.delta[source]) { symbols.insert(symbol_post.symbol); }
		}
	}
	return symbols;
}

/// The same symbols as maximal intervals.
std::vector<mata::nfaintv::Interval> used_intervals(const std::vector<NfaIntv>& auts) {
	std::vector<mata::nfaintv::Interval> intervals;
	for (const auto& aut : auts) {
		for (const auto interval : aut.get_used_intervals()) { intervals.push_back(interval); }
	}
	std::ranges::sort(intervals, {}, &mata::nfaintv::Interval::lo);
	std::vector<mata::nfaintv::Interval> merged;
	for (const auto interval : intervals) {
		if (!merged.empty() && uint64_t{merged.back().hi} + 1 >= interval.lo) {
			merged.back().hi = std::max(merged.back().hi, interval.hi);
		} else {
			merged.push_back(interval);
		}
	}
	return merged;
}

/// Times @p op on the inputs, unary operations on the first one, binary ones on the first two; prints
///  `RESULT <op> <value>`, the number of states of the result or the boolean answer.
template <typename Aut, typename Ops> void measure_op(const std::string& op, const std::vector<Aut>& auts, Ops ops) {
	const char* rep{ops.rep};
	const Aut& aut{auts[0]};
	size_t value{0};
	if (op == "revert") {
		value = timed("revert", rep, [&] { return ops.revert(aut); }).num_of_states();
	} else if (op == "trim") {
		value = timed("trim", rep, [&] { return ops.trim(aut); }).num_of_states();
	} else if (op == "determinize") {
		value = timed("determinize", rep, [&] { return ops.determinize(aut); }).num_of_states();
	} else if (op == "minimize") {
		value = timed("minimize", rep, [&] { return ops.minimize(aut); }).num_of_states();
	} else if (op == "reduce") {
		value = timed("reduce", rep, [&] { return ops.reduce(aut); }).num_of_states();
	} else if (op == "complement") {
		value = timed("complement", rep, [&] { return ops.complement(aut); }).num_of_states();
	} else if (op == "universality") {
		value = timed("universality", rep, [&] { return ops.is_universal(aut); });
	} else if (op == "union" && auts.size() >= 2) {
		value = timed("union", rep, [&] { return ops.union_nondet(auts[0], auts[1]); }).num_of_states();
	} else if (op == "concatenate" && auts.size() >= 2) {
		value = timed("concatenate", rep, [&] { return ops.concatenate(auts[0], auts[1]); }).num_of_states();
	} else if (op == "remove_epsilon" && auts.size() >= 2) {
		const Aut with_epsilon{ops.concatenate_eps(auts[0], auts[1])};
		value = timed("remove_epsilon", rep, [&] { return ops.remove_epsilon(with_epsilon); }).num_of_states();
	} else {
		return;
	}
	std::cout << "RESULT " << op << ' ' << value << '\n';
}

struct MataOps {
	const char* rep{"mata"};
	mata::utils::OrdVector<Symbol> symbols;
	mata::EnumAlphabet alphabet;
	using Nfa = mata::nfa::Nfa;
	Nfa revert(const Nfa& aut) const { return mata::nfa::revert(aut); }
	Nfa trim(const Nfa& aut) const { return mata::nfa::trim(aut); }
	Nfa determinize(const Nfa& aut) const { return mata::nfa::determinize(aut); }
	Nfa minimize(const Nfa& aut) const { return mata::nfa::minimize(aut); }
	Nfa reduce(const Nfa& aut) const { return mata::nfa::reduce(aut); }
	Nfa complement(const Nfa& aut) const { return mata::nfa::complement(aut, symbols); }
	bool is_universal(const Nfa& aut) const { return aut.is_universal(alphabet); }
	Nfa union_nondet(const Nfa& lhs, const Nfa& rhs) const { return mata::nfa::union_nondet(lhs, rhs); }
	Nfa concatenate(const Nfa& lhs, const Nfa& rhs) const { return mata::nfa::concatenate(lhs, rhs); }
	Nfa concatenate_eps(const Nfa& lhs, const Nfa& rhs) const { return mata::nfa::concatenate(lhs, rhs, true); }
	Nfa remove_epsilon(const Nfa& aut) const { return mata::nfa::remove_epsilon(aut); }
};

struct IntvOps {
	const char* rep{"intv"};
	std::vector<mata::nfaintv::Interval> intervals;
	NfaIntv revert(const NfaIntv& aut) const { return mata::nfaintv::revert(aut); }
	NfaIntv trim(const NfaIntv& aut) const { return mata::nfaintv::trim(aut); }
	NfaIntv determinize(const NfaIntv& aut) const { return mata::nfaintv::determinize(aut); }
	NfaIntv minimize(const NfaIntv& aut) const { return mata::nfaintv::minimize(aut); }
	NfaIntv reduce(const NfaIntv& aut) const { return mata::nfaintv::reduce(aut); }
	NfaIntv complement(const NfaIntv& aut) const { return mata::nfaintv::complement(aut, intervals); }
	bool is_universal(const NfaIntv& aut) const { return aut.is_universal(intervals); }
	NfaIntv union_nondet(const NfaIntv& lhs, const NfaIntv& rhs) const { return mata::nfaintv::union_nondet(lhs, rhs); }
	NfaIntv concatenate(const NfaIntv& lhs, const NfaIntv& rhs) const { return mata::nfaintv::concatenate(lhs, rhs); }
	NfaIntv concatenate_eps(const NfaIntv& lhs, const NfaIntv& rhs) const {
		return mata::nfaintv::concatenate(lhs, rhs, true);
	}
	NfaIntv remove_epsilon(const NfaIntv& aut) const { return mata::nfaintv::remove_epsilon(aut); }
};

/// Runs the operations of @p ops other than the product group, which @c measure() runs.
void measure_ops(const std::string& rep, const std::vector<mata::nfa::Nfa>& auts, const std::vector<std::string>& ops) {
	if (rep == "mata") {
		MataOps mata_ops{.symbols = used_symbols(auts), .alphabet = mata::EnumAlphabet{}};
		mata_ops.alphabet = mata::EnumAlphabet{mata_ops.symbols.begin(), mata_ops.symbols.end()};
		for (const std::string& op : ops) { measure_op(op, auts, mata_ops); }
		return;
	}
	std::vector<NfaIntv> intv_auts;
	for (const auto& aut : auts) { intv_auts.push_back(NfaIntv::from_nfa(aut)); }
	const IntvOps intv_ops{.intervals = used_intervals(intv_auts)};
	for (const std::string& op : ops) { measure_op(op, intv_auts, intv_ops); }
}

} // namespace

int main(const int argc, char* argv[]) {
	std::vector<std::string> args{argv + 1, argv + argc};
	if (args.size() < 2) {
		std::cerr << "usage: bench-nfaintv --rep <mata|intv> [--no-inclusion] [--ops <op,...>] <aut.mata>...\n";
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
	// `product` is the left-folded intersection, emptiness and inclusion; the others are measure_op()'s.
	std::vector<std::string> ops{"product"};
	if (args[0] == "--ops") {
		ops.clear();
		for (const auto part : std::views::split(args[1], ',')) { ops.emplace_back(part.begin(), part.end()); }
		args.erase(args.begin(), args.begin() + 2);
	}
	try {
		const auto auts{load(args)};
		if (std::ranges::any_of(auts, has_epsilon)) {
			std::cout << "SKIP epsilon transitions\n";
			return 3;
		}
		if (std::ranges::contains(ops, "product")) {
			const auto out{measure(rep, auts, inclusion)};
			std::cout << "OUTCOME " << out.product_states << ' ' << out.empty << ' ' << out.included << '\n';
		}
		measure_ops(rep, auts, ops);
		return 0;
	} catch (const std::exception& error) {
		std::cerr << "SKIP " << error.what() << '\n';
		return 3;
	}
}
