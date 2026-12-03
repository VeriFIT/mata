// Microbenchmark: std::lower_bound vs linear scans on small sorted ranges of
// the element types Mata searches.
//
// Every query picks a random set and a key, so the set is not predictable. Hit rates 100/50/0% draw the key
// uniformly (from the set, or from the gaps); "end" draws the last key of the set or a key above all of them, half
// and half, as the stats build found the NFT programs searching (mostly at or behind the last entry).
// Two modes: "tput": independent queries (the CPU may overlap them); "lat": the next query depends on the previous
// result.
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <random>
#include <span>
#include <string>
#include <vector>

#include "mata/nfa/delta.hh"

using Clock = std::chrono::steady_clock;
using mata::Symbol;
using mata::nfa::State;
using mata::nfa::SymbolPost;

static volatile uint64_t sink;

namespace {

constexpr size_t total_elements{1 << 16};
constexpr size_t num_queries{1 << 20};
constexpr int repeats{7};

template <class It, class T, class Less> It lower_bound_std(It first, It last, const T& v, Less less) {
	return std::lower_bound(first, last, v, less);
}
template <class It, class T, class Less> It linear_exit(It first, const It last, const T& v, Less less) {
	while (first != last && less(*first, v)) { ++first; }
	return first;
}
// Default: no early exit, counts the elements below v, which the compiler can vectorise for plain integers.
// MATA_LINEAR_BACK: the follow-up's early-exit scan from the back, replacing the count scan.
template <class It, class T, class Less> It linear_count(const It first, const It last, const T& v, Less less) {
#ifdef MATA_LINEAR_BACK
	It result{last};
	while (result != first && !less(*(result - 1), v)) { --result; }
	return result;
#else
	std::ptrdiff_t below{0};
	for (It it{first}; it != last; ++it) { below += less(*it, v) ? 1 : 0; }
	return first + below;
#endif
}

template <class F> double time_ns(F&& f) {
	const auto start{Clock::now()};
	f();
	return std::chrono::duration<double, std::nano>(Clock::now() - start).count() / static_cast<double>(num_queries);
}

using Samples = std::array<double, repeats>;

void print_samples(const char* const name, const Samples& samples) {
	std::printf(" %s=", name);
	for (int r{0}; r < repeats; ++r) { std::printf("%s%.2f", r == 0 ? "" : ",", samples[r]); }
}

struct Query {
	uint32_t set;
	uint32_t key;
};

/// Sorted unique keys in [0, 4n) for each of @p sets sets of @p n keys, and queries of which @p hit_percent hit;
///  a negative @p hit_percent asks for the "end" pattern.
struct Workload {
	std::vector<std::vector<uint32_t>> keys;
	std::vector<Query> queries;
	Workload(const size_t n, const size_t sets, const int hit_percent, std::mt19937_64& rng) : keys(sets) {
		std::vector<uint32_t> universe(4 * n);
		for (uint32_t i{0}; i < universe.size(); ++i) { universe[i] = i; }
		for (auto& set : keys) {
			std::ranges::shuffle(universe, rng);
			set.assign(universe.begin(), universe.begin() + static_cast<std::ptrdiff_t>(n));
			std::ranges::sort(set);
		}
		std::uniform_int_distribution<uint32_t> pick_set(0, static_cast<uint32_t>(sets - 1));
		std::uniform_int_distribution<uint32_t> pick_index(0, static_cast<uint32_t>(n - 1));
		std::uniform_int_distribution<uint32_t> pick_key(0, static_cast<uint32_t>(4 * n - 1));
		std::uniform_int_distribution<int> percent(0, 99);
		queries.resize(num_queries);
		for (Query& q : queries) {
			q.set = pick_set(rng);
			const auto& set{keys[q.set]};
			if (hit_percent < 0) {
				q.key = percent(rng) < 50 ? set.back() : static_cast<uint32_t>(4 * n);
			} else if (percent(rng) < hit_percent) {
				q.key = set[pick_index(rng)];
			} else {
				do { q.key = pick_key(rng); } while (std::ranges::binary_search(set, q.key));
			}
		}
	}
};

/// Runs @p search over all queries; @p range(set) gives the searched [first,
/// last), @p found(it, last, key) the hit.
template <bool Dependent, class Range, class Search, class Found>
double run(const Workload& w, Range range, Search search, Found found) {
	return time_ns([&] {
		uint64_t acc{0};
		size_t next{0};
		for (size_t i{0}; i < num_queries; ++i) {
			const Query& q{w.queries[Dependent ? next : i]};
			const auto [first, last]{range(q.set)};
			const auto it{search(first, last, q.key)};
			const uint64_t hit{found(it, last, q.key)};
			acc += hit + static_cast<uint64_t>(it - first);
			if constexpr (Dependent) { next = (i + 1 + (acc & 1)) & (num_queries - 1); }
		}
		sink = acc;
	});
}

template <bool Dependent, class Range, class Less, class Found>
void row(const char* kind, const size_t n, const int hit, const Workload& w, Range range, Less less, Found found) {
	Samples std_samples{}, exit_samples{}, count_samples{};
	std::string order;
	for (int r{0}; r < repeats; ++r) {
		for (int position{0}; position < 3; ++position) {
			// Rotate through all positions; the first implementation is not always the same.
			const char implementation{"SEC"[(r + position) % 3]};
			order += implementation;
			if (implementation == 'S') {
				std_samples[r] = run<Dependent>(
					w, range, [&](auto f, auto l, uint32_t k) { return lower_bound_std(f, l, k, less); }, found
				);
			} else if (implementation == 'E') {
				exit_samples[r] = run<Dependent>(
					w, range, [&](auto f, auto l, uint32_t k) { return linear_exit(f, l, k, less); }, found
				);
			} else {
				count_samples[r] = run<Dependent>(
					w, range, [&](auto f, auto l, uint32_t k) { return linear_count(f, l, k, less); }, found
				);
			}
		}
		if (r + 1 < repeats) { order += ','; }
	}
	const double std_lb{*std::min_element(std_samples.begin(), std_samples.end())};
	const double exit{*std::min_element(exit_samples.begin(), exit_samples.end())};
	const double count{*std::min_element(count_samples.begin(), count_samples.end())};
	char label[8];
	if (hit < 0) {
		std::snprintf(label, sizeof(label), "end");
	} else {
		std::snprintf(label, sizeof(label), "%d%%", hit);
	}
	std::printf(
		"%-11s %-4s %4zu %5s %8.2f %8.2f %8.2f %6.2f %6.2f %s", kind, Dependent ? "lat" : "tput", n, label, std_lb,
		exit, count, exit / std_lb, count / std_lb, order.c_str()
	);
	print_samples("std_ns", std_samples);
	print_samples("exit_ns", exit_samples);
	print_samples("count_ns", count_samples);
	std::printf("\n");
}

} // namespace

int main() {
	std::mt19937_64 rng{1};
	std::printf(
		"%-11s %-4s %4s %5s %8s %8s %8s %6s %6s order std_ns exit_ns count_ns\n", "element", "mode", "n", "hit",
		"std ns", "exit ns", "count ns", "exit/", "count/"
	);
	for (const size_t n : {1UL, 2UL, 3UL, 4UL, 6UL, 8UL, 12UL, 16UL, 24UL, 32UL, 48UL, 64UL, 128UL}) {
		const size_t sets{std::max<size_t>(1, total_elements / n)};
		for (const int hit : {100, 50, 0, -1}) {
			const Workload w{n, sets, hit, rng};

			// State sets and target sets: plain sorted uint32_t ranges, as in
			// OrdVector<State> and SmallOrdVector.
			std::vector<uint32_t> flat;
			std::vector<uint32_t> offset;
			for (const auto& set : w.keys) {
				offset.push_back(static_cast<uint32_t>(flat.size()));
				flat.insert(flat.end(), set.begin(), set.end());
			}
			const auto key_range = [&](const uint32_t s) {
				const uint32_t* const first{flat.data() + offset[s]};
				return std::pair{first, first + n};
			};
			const auto key_found = [](const uint32_t* it, const uint32_t* last, const uint32_t k) {
				return it != last && *it == k;
			};
			row<false>("uint32", n, hit, w, key_range, std::less<>{}, key_found);
			row<true>("uint32", n, hit, w, key_range, std::less<>{}, key_found);

			// State posts: each set is a separate vector of SymbolPost, searched by
			// symbol as Post::find() does.
			std::vector<std::vector<SymbolPost>> posts(w.keys.size());
			for (size_t s{0}; s < posts.size(); ++s) {
				for (const uint32_t symbol : w.keys[s]) { posts[s].emplace_back(Symbol{symbol}, State{symbol}); }
			}
			const auto post_range = [&](const uint32_t s) {
				const SymbolPost* const first{posts[s].data()};
				return std::pair{first, first + n};
			};
			const auto post_less = [](const SymbolPost& p, const uint32_t k) { return p.symbol < k; };
			const auto post_found = [](const SymbolPost* it, const SymbolPost* last, const uint32_t k) {
				return it != last && it->symbol == k;
			};
			row<false>("SymbolPost", n, hit, w, post_range, post_less, post_found);
			row<true>("SymbolPost", n, hit, w, post_range, post_less, post_found);
		}
	}
	return 0;
}
