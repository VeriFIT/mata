#include <filesystem>
#include <iostream>

#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfaintv/algorithms.hh"

#include IMPL_FILE

int main(int argc, char** argv) {
	const mata::ParameterMap params{{"reduce", "forward"}};
	for (int i{1}; i < argc; ++i) {
		mata::IntAlphabet alphabet{};
		auto nfa = mata::nfa::builder::parse_from_mata(std::filesystem::path{argv[i]}, &alphabet);
		nfa.trim();
		nfa.alphabet = nullptr;
#ifdef INTERVAL
		auto input = mata::nfaintv::NfaIntv::from_nfa(nfa);
		auto product = mata::applications::strings::seg_nfaintv::order_delimiters(std::move(input), params);
		std::vector<mata::applications::strings::seg_nfaintv::NoodleWithEpsilonsCounter> noodles{};
		if (product) {
			mata::applications::strings::seg_nfaintv::NoodleEnumerator enumerator{
				*product,
				{mata::nfa::EPSILON, mata::nfa::EPSILON - 1},
				false,
				mata::applications::strings::seg_nfaintv::NoodleEnumerator::Mode::MultEps
			};
			while (auto noodle = enumerator.next()) { noodles.push_back(std::move(*noodle)); }
		}
#else
		auto product = order_delimiters(std::move(nfa), params);
		const auto noodles = mata::applications::strings::seg_nfa::noodlify_mult_eps(
			product, {mata::nfa::EPSILON, mata::nfa::EPSILON - 1}, false
		);
#endif
		std::cout << std::filesystem::path{argv[i]}.filename() << '\t' << noodles.size() << '\n';
		for (const auto& noodle : noodles) {
			for (const auto& [segment, counters] : noodle) {
				for (const unsigned counter : counters) { std::cout << counter << ','; }
#ifdef INTERVAL
				std::cout << segment.to_nfa();
#else
				std::cout << segment.to_nfa();
#endif
			}
		}
	}
}
