#include "mata/nfaintv/delta.hh"

#include <algorithm>
#include <chrono>
#include <cstdlib>
#include <iostream>
#include <random>
#include <string_view>
#include <utility>
#include <vector>

using namespace mata::nfaintv;
using Pair = std::pair<Interval, State>;

IntervalPost build(IntervalPostBuilder& builder, const std::vector<Pair>& pairs) {
	for (const auto& [label, target] : pairs) { builder.add(label, target); }
	return builder.build();
}

void require(bool condition) {
	if (!condition) { std::abort(); }
}

void oracle() {
	using mata::EPSILON;
	const auto dc = EPSILON - 1;
	std::vector<Pair> records{{{2, 4}, 2},		{{1, 3}, 1},		   {{2, 4}, 2},		  {Interval{5}, 2},
							  {Interval{7}, 2}, {Interval{dc - 1}, 3}, {Interval{dc}, 3}, {Interval{EPSILON}, 3}};
	IntervalPost expected;
	expected.append(Interval{1}, Targets{1});
	expected.append({2, 3}, Targets{1, 2});
	expected.append({4, 5}, Targets{2});
	expected.append(Interval{7}, Targets{2});
	expected.append(Interval{dc - 1}, Targets{3});
	expected.append(Interval{dc}, Targets{3});
	expected.append(Interval{EPSILON}, Targets{3});
	require(expected.size() == 7);
	IntervalPostBuilder builder;
	for (unsigned trial = 0; trial < 64; ++trial) {
		std::mt19937 engine(trial);
		std::shuffle(records.begin(), records.end(), engine);
		auto post = build(builder, records);
		require(post.check_invariants() && post == expected);
		require(post.find(6) == nullptr);
		require(builder.empty());
		std::ranges::sort(records, [](const Pair& a, const Pair& b) {
			if (a.first.lo != b.first.lo) { return a.first.lo < b.first.lo; }
			if (a.first.hi != b.first.hi) { return a.first.hi < b.first.hi; }
			return a.second < b.second;
		});
		require(build(builder, records) == expected);
	}
}

void screen(std::string_view kind, unsigned count, unsigned reps, bool shuffle, bool overlap) {
	std::vector<Pair> pairs;
	IntervalPost reference;
	for (unsigned i = 0; i < count; ++i) {
		const Symbol lo = i * 4;
		const State target = i % 23;
		const Interval label{lo, lo + (overlap ? 11 : 0)};
		pairs.emplace_back(label, target);
		reference.add(label, target);
	}
	if (shuffle) {
		std::mt19937 engine(42);
		std::shuffle(pairs.begin(), pairs.end(), engine);
	}
	IntervalPostBuilder builder;
	require(build(builder, pairs) == reference);
	const auto start = std::chrono::steady_clock::now();
	size_t entries = 0;
	for (unsigned i = 0; i < reps; ++i) { entries += build(builder, pairs).size(); }
	const auto ns =
		std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - start).count();
	require(entries == reps * reference.size());
	std::cout << kind << ',' << entries << ',' << ns << '\n';
}

int main() {
	oracle();
	screen("tiny-sorted", 2, 60'000, false, false);
	screen("tiny-unsorted", 4, 60'000, true, false);
	screen("wide-sorted", 4'096, 1'000, false, false);
	screen("wide-unsorted", 4'096, 1'000, true, false);
	screen("overlap-sorted", 128, 15'000, false, true);
	screen("overlap-unsorted", 128, 15'000, true, true);
}
