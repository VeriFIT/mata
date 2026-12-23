// Potential of choosing the order of adjacent delimiters per block-start state instead of globally.
// usage: perstate <product.mata> [max_evaluations]
// Prints: file, decision states, best uniform chains, local-search chains, evaluations, seconds.
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <map>
#include <tuple>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/applications/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"

using namespace mata;
using namespace mata::nfa;
namespace seg = mata::applications::strings::seg_nfa;

namespace {
constexpr Symbol L{EPSILON};
constexpr Symbol R{EPSILON - 1};
bool is_marker(const Symbol s) { return s == L || s == R; }

/// Words of @p aut whose every block of adjacent delimiters starting at state q is sorted by order[q]
///  (0: L before R, 1: R before L).
Nfa order_per_state(const Nfa& aut, const std::vector<unsigned char>& order) {
	constexpr size_t none{2};
	const auto rank = [](const Symbol s, const unsigned char ord) -> size_t { return (s == L) == (ord == 0) ? 0 : 1; };
	Nfa result{};
	std::map<std::tuple<State, size_t, unsigned char>, State> copy_of{};
	std::vector<std::tuple<State, size_t, unsigned char>> worklist{};
	const auto copy = [&](const State q, const size_t last, const unsigned char ord) {
		const auto key{std::make_tuple(q, last, last == none ? static_cast<unsigned char>(0) : ord)};
		auto [it, inserted]{copy_of.try_emplace(key, 0)};
		if (inserted) {
			it->second = result.add_state();
			worklist.push_back(key);
			if (aut.final.contains(q)) { result.final.insert(it->second); }
		}
		return it->second;
	};
	for (const State q : aut.initial) { result.initial.insert(copy(q, none, 0)); }
	while (!worklist.empty()) {
		const auto [q, last, ord0]{worklist.back()};
		worklist.pop_back();
		const State source{copy_of.at({q, last, ord0})};
		const unsigned char ord{last == none ? order[q] : ord0};
		for (const SymbolPost& sp : aut.delta[q]) {
			if (is_marker(sp.symbol)) {
				const size_t r{rank(sp.symbol, ord)};
				if (last != none && r < last) { continue; }
				for (const State t : sp.targets) { result.delta.add(source, sp.symbol, copy(t, r, ord)); }
			} else {
				for (const State t : sp.targets) { result.delta.add(source, sp.symbol, copy(t, none, 0)); }
			}
		}
	}
	result.trim();
	return result;
}

/// Chains of delimiter transitions (the noodles up to {ε}-segments), as in delimiter-chains.hh.
double chains(const Nfa& aut) {
	const size_t n{aut.num_of_states()};
	std::vector<double> entering(n, 0.0), reaching(n, 0.0);
	std::vector<char> is_entry(n, 0), is_touched(n, 0), reached(n, 0);
	std::vector<State> entries{}, next{}, touched{}, stack{}, closure{};
	const auto enter = [&](const State s, const double w, std::vector<State>& into) {
		if (!is_entry[s]) {
			is_entry[s] = 1;
			into.push_back(s);
		}
		entering[s] += w;
	};
	for (const State s : aut.initial) { enter(s, 1.0, entries); }
	double total{0.0};
	for (size_t round{0}; !entries.empty() && round <= n; ++round) {
		for (const State e : entries) {
			const double w{entering[e]};
			entering[e] = 0.0;
			is_entry[e] = 0;
			stack.assign(1, e);
			reached[e] = 1;
			closure.clear();
			while (!stack.empty()) {
				const State q{stack.back()};
				stack.pop_back();
				closure.push_back(q);
				for (const SymbolPost& sp : aut.delta[q]) {
					if (is_marker(sp.symbol)) { continue; }
					for (const State t : sp.targets) {
						if (!reached[t]) {
							reached[t] = 1;
							stack.push_back(t);
						}
					}
				}
			}
			for (const State q : closure) {
				reached[q] = 0;
				if (!is_touched[q]) {
					is_touched[q] = 1;
					touched.push_back(q);
				}
				reaching[q] += w;
			}
		}
		for (const State q : touched) {
			const double w{reaching[q]};
			reaching[q] = 0.0;
			is_touched[q] = 0;
			if (aut.final.contains(q)) { total += w; }
			for (const SymbolPost& sp : aut.delta[q]) {
				if (!is_marker(sp.symbol)) { continue; }
				for (const State t : sp.targets) { enter(t, w, next); }
			}
		}
		touched.clear();
		entries.swap(next);
		next.clear();
	}
	return total;
}

double evaluate(const Nfa& product, const std::vector<unsigned char>& order) {
	return chains(reduce(order_per_state(product, order)));
}
} // namespace

int main(int argc, char** argv) {
	if (argc < 2) {
		std::fprintf(stderr, "usage: %s <product.mata> [max-evaluations]\n", argv[0]);
		return 2;
	}
	const auto start{std::chrono::steady_clock::now()};
	IntAlphabet alphabet{};
	Nfa product{builder::parse_from_mata(std::filesystem::path{argv[1]}, &alphabet)};
	product.trim();
	const size_t max_evaluations{argc > 2 ? std::strtoul(argv[2], nullptr, 10) : 400};
	const size_t n{product.num_of_states()};
	// States where the order is a choice: a delimiter leads to a state with the other delimiter.
	std::vector<State> decisions{};
	for (State q{0}; q < n; ++q) {
		bool decides{false};
		for (const SymbolPost& sp : product.delta[q]) {
			if (!is_marker(sp.symbol)) { continue; }
			const Symbol other{sp.symbol == L ? R : L};
			for (const State t : sp.targets) {
				for (const SymbolPost& tp : product.delta[t]) { decides = decides || tp.symbol == other; }
			}
		}
		if (decides) { decisions.push_back(q); }
	}
	std::vector<unsigned char> order(n, 0);
	if (std::getenv("ROWS")) {
		std::vector<std::pair<int, int>> level(n, {-1, -1});
		std::vector<State> stack(product.initial.begin(), product.initial.end());
		for (const State q : product.initial) { level[q] = {0, 0}; }
		while (!stack.empty()) {
			const State q{stack.back()};
			stack.pop_back();
			for (const SymbolPost& sp : product.delta[q]) {
				for (const State t : sp.targets) {
					if (level[t].first >= 0) { continue; }
					level[t] = level[q];
					if (sp.symbol == L) { ++level[t].first; }
					if (sp.symbol == R) { ++level[t].second; }
					stack.push_back(t);
				}
			}
		}
		int rows{0}, cols{0};
		for (const State q : decisions) {
			rows = std::max(rows, level[q].first + 1);
			cols = std::max(cols, level[q].second + 1);
		}
		const auto build = [&](const std::vector<unsigned char>& row, const std::vector<unsigned char>& col) {
			// A state takes its row's order, flipped when its column says so.
			std::vector<unsigned char> o(n, 0);
			for (const State q : decisions) { o[q] = row[level[q].first] ^ col[level[q].second]; }
			return o;
		};
		std::vector<unsigned char> row(rows, 0), col(cols, 0);
		const double lf{evaluate(product, build(row, col))};
		std::ranges::fill(row, 1);
		const double rf{evaluate(product, build(row, col))};
		if (lf <= rf) { std::ranges::fill(row, 0); }
		const double uniform{std::min(lf, rf)};
		// Fixed rule: the last row flipped.
		std::vector<unsigned char> last_row{row};
		if (rows > 0) { last_row[rows - 1] ^= 1; }
		const double last_flipped{evaluate(product, build(last_row, col))};
		// Greedy over rows, then columns.
		double best{uniform};
		size_t evaluations{3};
		for (auto* vec : {&row, &col}) {
			for (size_t i{0}; i < vec->size(); ++i) {
				(*vec)[i] ^= 1;
				const double v{evaluate(product, build(row, col))};
				++evaluations;
				if (v < best) {
					best = v;
				} else {
					(*vec)[i] ^= 1;
				}
			}
		}
		const double seconds{std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count()};
		std::printf(
			"%s\t%d\t%d\t%.0f\t%.0f\t%.0f\t%zu\t%.2f\n", std::filesystem::path{argv[1]}.filename().c_str(), rows, cols,
			uniform, last_flipped, best, evaluations, seconds
		);
		return 0;
	}
	if (std::getenv("HEURISTICS")) {
		// For each decision state, the delimiters and letters leaving the successors over each delimiter.
		const auto stats = [&](const State q, const Symbol marker, size_t& letters, size_t& markers, size_t& count) {
			letters = markers = count = 0;
			for (const SymbolPost& sp : product.delta[q]) {
				if (sp.symbol != marker) { continue; }
				for (const State t : sp.targets) {
					++count;
					for (const SymbolPost& tp : product.delta[t]) {
						(is_marker(tp.symbol) ? markers : letters) += tp.targets.size();
					}
				}
			}
		};
		std::printf("%s", std::filesystem::path{argv[1]}.filename().c_str());
		for (int rule{0}; rule < 6; ++rule) {
			std::vector<unsigned char> h(n, 0);
			for (const State q : decisions) {
				size_t ll, lm, lc, rl, rm, rc;
				stats(q, L, ll, lm, lc);
				stats(q, R, rl, rm, rc);
				// L first (0) restricts the R successors (they cannot read L next); R first restricts the L ones.
				bool l_first{};
				switch (rule) {
					case 0:
						l_first = rl + rm <= ll + lm;
						break; // restrict the successors with fewer transitions
					case 1:
						l_first = rl + rm >= ll + lm;
						break;
					case 2:
						l_first = rl <= ll;
						break; // restrict the successors with fewer letters
					case 3:
						l_first = rl >= ll;
						break;
					case 4:
						l_first = rc <= lc;
						break; // restrict the fewer successors
					case 5:
						l_first = rc >= lc;
						break;
				}
				h[q] = l_first ? 0 : 1;
			}
			std::printf("\t%.0f", evaluate(product, h));
		}
		std::printf("\n");
		return 0;
	}
	const double lhs_first{evaluate(product, order)};
	std::ranges::fill(order, 1);
	const double rhs_first{evaluate(product, order)};
	if (lhs_first <= rhs_first) { std::ranges::fill(order, 0); }
	double best{std::min(lhs_first, rhs_first)};
	size_t evaluations{2};
	for (bool improved{true}; improved && evaluations < max_evaluations;) {
		improved = false;
		for (const State q : decisions) {
			if (evaluations >= max_evaluations) { break; }
			order[q] ^= 1;
			const double value{evaluate(product, order)};
			++evaluations;
			if (value < best) {
				best = value;
				improved = true;
			} else {
				order[q] ^= 1;
			}
		}
	}
	if (std::getenv("DUMP_CHOICES")) {
		// Delimiters of each side read before each state (unique in a product of two concatenations).
		std::vector<std::pair<int, int>> level(n, {-1, -1});
		std::vector<State> stack(product.initial.begin(), product.initial.end());
		for (const State q : product.initial) { level[q] = {0, 0}; }
		while (!stack.empty()) {
			const State q{stack.back()};
			stack.pop_back();
			for (const SymbolPost& sp : product.delta[q]) {
				for (const State t : sp.targets) {
					auto next{level[q]};
					if (sp.symbol == L) { ++next.first; }
					if (sp.symbol == R) { ++next.second; }
					if (level[t].first < 0) {
						level[t] = next;
						stack.push_back(t);
					} else if (level[t] != next) {
						std::fprintf(stderr, "level conflict at %u\n", t);
					}
				}
			}
		}
		for (const State q : decisions) {
			std::fprintf(stderr, "choice\t%d\t%d\t%u\n", level[q].first, level[q].second, order[q]);
		}
	}
	const double seconds{std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count()};
	std::printf(
		"%s\t%zu\t%.0f\t%.0f\t%.0f\t%zu\t%.2f\n", std::filesystem::path{argv[1]}.filename().c_str(), decisions.size(),
		lhs_first, rhs_first, best, evaluations, seconds
	);
}
