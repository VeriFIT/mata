// Control: the tiny equation of the "noodlify_for_equation() for profiling" test case, many times.
#include <algorithm>
#include <chrono>
#include <iostream>
#include <memory>
#include <string>
#include <vector>

#include "mata/applications/strings.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"

using namespace mata;
using namespace mata::applications::strings;
using nfa::Nfa;

int main(int argc, char** argv) {
	const bool interval{argc > 1 && std::string{argv[1]} == "interval"};
	const int iterations{argc > 2 ? std::stoi(argv[2]) : 20'000};
	Nfa left1{3};
	left1.initial.insert(0);
	left1.final.insert({1, 2});
	left1.delta.add(0, 'a', 1);
	left1.delta.add(0, 'b', 2);
	Nfa left2{2};
	left2.initial.insert(0);
	left2.final.insert(1);
	left2.delta.add(0, 'a', 1);
	Nfa left3{2};
	left3.initial.insert(0);
	left3.final.insert(1);
	left3.delta.add(0, 'b', 1);
	Nfa right_side{7};
	right_side.initial.insert(0);
	right_side.delta.add(0, 'a', 1);
	right_side.delta.add(1, 'a', 2);
	right_side.delta.add(2, 'b', 3);
	right_side.delta.add(0, 'b', 4);
	right_side.delta.add(4, 'a', 5);
	right_side.delta.add(5, 'b', 6);
	right_side.final.insert({3, 6});

	std::vector<double> times{};
	size_t count{0};
	for (int rep{0}; rep < 7; ++rep) {
		const auto start{std::chrono::steady_clock::now()};
		for (int i{0}; i < iterations; ++i) {
			if (interval) {
				using nfaintv::NfaIntv;
				const std::vector lhs{
					std::make_shared<NfaIntv>(NfaIntv::from_nfa(left1)),
					std::make_shared<NfaIntv>(NfaIntv::from_nfa(left2)),
					std::make_shared<NfaIntv>(NfaIntv::from_nfa(left3))
				};
				const std::vector rhs{std::make_shared<NfaIntv>(NfaIntv::from_nfa(right_side))};
				count += seg_nfaintv::noodlify_for_equation(lhs, rhs).size();
			} else {
				const std::vector lhs{
					std::make_shared<Nfa>(left1), std::make_shared<Nfa>(left2), std::make_shared<Nfa>(left3)
				};
				const std::vector rhs{std::make_shared<Nfa>(right_side)};
				count += seg_nfa::noodlify_for_equation(lhs, rhs).size();
			}
		}
		times.push_back(std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count());
	}
	std::ranges::sort(times);
	std::cout << (interval ? "interval" : "plain") << " count=" << count << " median_ms=" << times[3] * 1e3 << '\n';
}
