#include <chrono>
#include <filesystem>
#include <iostream>
#include <string_view>

#include "mata/nfa/builder.hh"

#include IMPL_FILE

int main(int argc, char** argv) {
	using Clock = std::chrono::steady_clock;
	if (argc < 3) {
		std::cerr << "usage: " << argv[0] << " time|<other> <product.mata>...\n";
		return 2;
	}
	const bool timing{std::string_view{argv[1]} == "time"};
	const mata::ParameterMap params{{"reduce", "forward"}};
	for (int i{2}; i < argc; ++i) {
		mata::IntAlphabet alphabet{};
		auto nfa = mata::nfa::builder::parse_from_mata(std::filesystem::path{argv[i]}, &alphabet);
		nfa.trim();
		nfa.alphabet = nullptr;
#ifdef INTERVAL
		const auto input = mata::nfaintv::NfaIntv::from_nfa(nfa);
		using mata::applications::strings::seg_nfaintv::order_delimiters;
#else
		const auto& input = nfa;
#endif
		if (!timing) {
			auto copy = input;
			auto result = order_delimiters(std::move(copy), params);
			std::cout << argv[i] << '\n';
#ifdef INTERVAL
			if (result) { std::cout << result->to_nfa(); }
#else
			std::cout << result;
#endif
			continue;
		}
		size_t iterations{};
		size_t states{};
		const auto start = Clock::now();
		double elapsed{};
		do {
			auto copy = input;
			auto result = order_delimiters(std::move(copy), params);
#ifdef INTERVAL
			states += result ? result->num_of_states() : 0;
#else
			states += result.num_of_states();
#endif
			++iterations;
			elapsed = std::chrono::duration<double>(Clock::now() - start).count();
		} while (elapsed < 0.035);
		std::cout << argv[i] << '\t' << (elapsed / static_cast<double>(iterations)) << '\t' << states << '\n';
	}
}
