// Simulate four-russians sharing on the b-armc-incl-hard/aut1 shape: cache the (pattern -> entry) reuse by
// measuring how many distinct block patterns of size 8 the 6607 macrostates touch, and how many times
// for_each_post would hit the memo instead of recomputing.
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/synchronized-symbol-post-iterator.hh"
#include <chrono>
#include <fstream>
#include <iostream>
#include <iterator>
#include <set>
#include <unordered_map>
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

	// Build all 6607 macrostates, the initial one included.
	std::vector<StateSet> macrostates{};
	{
		std::unordered_map<StateSet, State> subset_map{};
		std::vector<std::pair<State, const StateSet*>> worklist{};
		const auto initial_it{subset_map.emplace(StateSet{aut.initial}, 0).first};
		macrostates.push_back(initial_it->first);
		worklist.emplace_back(0, &initial_it->first);
		SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
		while (!worklist.empty()) {
			const auto [s, ptr]{worklist.back()};
			worklist.pop_back();
			synchronized_iterator.reset();
			for (State q : *ptr) { mata::utils::push_back(synchronized_iterator, aut.delta[q]); }
			while (synchronized_iterator.advance()) {
				const auto& sp = synchronized_iterator.get_current();
				if (!symbols.contains((*sp.begin())->symbol)) { continue; }
				const auto [it, ins]{subset_map.try_emplace(synchronized_iterator.unify_targets(), 0)};
				if (ins) {
					it->second = macrostates.size();
					macrostates.push_back(it->first);
					worklist.emplace_back(it->second, &it->first);
				}
			}
		}
	}
	std::cout << "macrostates " << macrostates.size() << std::endl;

	// Count block patterns of size 8 over 434 states (7 words) across all macrostates.
	constexpr unsigned block_size{8};
	constexpr uint64_t block_mask{(uint64_t{1} << block_size) - 1};
	// A pattern is its bits and its word, like the Chunk key of PatternMemo in src/nfa/determinize.cc.
	std::set<std::pair<uint64_t, size_t>> patterns{};
	size_t total_blocks{0};
	for (const auto& ms : macrostates) {
		std::vector<bool> bits(aut.num_of_states(), false);
		for (State q : ms) { bits[q] = true; }
		for (size_t w{0}; w * 64 < aut.num_of_states(); ++w) {
			uint64_t word{0};
			for (unsigned b{0}; b < 64; ++b) {
				size_t q = w * 64 + b;
				if (q < bits.size() && bits[q]) { word |= uint64_t{1} << b; }
			}
			if (word == 0) { continue; }
			for (uint64_t bits2 = word; bits2 != 0;) {
				const unsigned block_start = static_cast<unsigned>(std::countr_zero(bits2)) & ~(block_size - 1);
				const uint64_t pattern_bits = bits2 & (block_mask << block_start);
				bits2 ^= pattern_bits;
				patterns.emplace(pattern_bits, w);
				++total_blocks;
			}
		}
	}
	std::cout << "total blocks (per-macrostate) " << total_blocks << "; distinct patterns " << patterns.size()
			  << " (reuse ratio " << double(total_blocks) / patterns.size() << ")" << std::endl;
	return 0;
}
