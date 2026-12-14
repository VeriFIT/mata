// One automaton, one complement() call, one timing line. Usage: <probe> <aut.mata>
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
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
	if (reader.add(input, true) != mata::nfa::builder::BitvectorNfaReader::Read::Rejected) {
		auto built{reader.build(&alphabet)};
		if (built.size() != 1) {
			std::cout << "SKIP multi\n";
			return 0;
		}
		Nfa aut{std::move(built.back())};
		mata::utils::OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};
		auto t0{std::chrono::steady_clock::now()};
		Nfa cmpl{complement(aut, symbols, {{"algorithm", "classical"}})};
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "ok " << std::chrono::duration<double>(t1 - t0).count() << " " << aut.num_of_states() << " "
				  << (aut.is_deterministic() ? 1 : 0) << "\n";
		return 0;
	}
	try {
		Nfa aut{mata::nfa::builder::parse_from_mata(input, &alphabet, nullptr, true)};
		mata::utils::OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};
		auto t0{std::chrono::steady_clock::now()};
		Nfa cmpl{complement(aut, symbols, {{"algorithm", "classical"}})};
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "ok " << std::chrono::duration<double>(t1 - t0).count() << " " << aut.num_of_states() << " "
				  << (aut.is_deterministic() ? 1 : 0) << "\n";
	} catch (const std::exception&) { std::cout << "SKIP parse\n"; }
	return 0;
}
