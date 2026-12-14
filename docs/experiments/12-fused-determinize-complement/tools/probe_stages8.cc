// Determinize the SAME instance with the public API twice: once plain, once restricted, + my loop, side by side.
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/synchronized-symbol-post-iterator.hh"
#include <chrono>
#include <fstream>
#include <iostream>
#include <iterator>
using namespace mata::nfa;
using mata::Symbol;

int main(int argc, char** argv) {
	std::ifstream in{argv[1]};
	const std::string input{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
	mata::OnTheFlyAlphabet alphabet;
	mata::nfa::builder::BitvectorNfaReader reader;
	reader.add(input, true);
	Nfa aut{std::move(reader.build(&alphabet).back())};
	mata::utils::OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};

	for (int i{0}; i < 2; ++i) {
		auto t0{std::chrono::steady_clock::now()};
		Nfa det1{determinize(aut, nullptr, std::nullopt, &symbols)};
		auto t1{std::chrono::steady_clock::now()};
		Nfa det2{determinize(aut, nullptr, std::nullopt, nullptr)};
		auto t2{std::chrono::steady_clock::now()};
		Nfa det3{mata::nfa::algorithms::determinize_classical(
			aut, nullptr, std::nullopt, &symbols, mata::nfa::algorithms::DeterminizationReduction::None
		)};
		auto t3{std::chrono::steady_clock::now()};
		std::cout << "det(symbols) " << std::chrono::duration<double>(t1 - t0).count() << " (" << det1.num_of_states()
				  << ")  det(all) " << std::chrono::duration<double>(t2 - t1).count() << " (" << det2.num_of_states()
				  << ")  classical(symbols,None) " << std::chrono::duration<double>(t3 - t2).count() << " ("
				  << det3.num_of_states() << ")" << std::endl;
	}
	return 0;
}
