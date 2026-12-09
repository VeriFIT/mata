// The fair fight: my fused loop replaced by four-russians-style macrostate handling is not reproducible in a
// probe. Instead measure what four_russians does NOT pay: (a) full find() per symbol transition (its table
// hashes once per successor, not per transition), and (b) the subset_map double hashing.
// Time: hash only on inserts? Simulate: dedup keys first, find only unique keys with prefetch.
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

	// Gather the 116979 (key, macrostate_of_prev) pairs once, in order.
	struct Lookup {
		StateSet key;
		State source;
		Symbol symbol;
	};
	std::vector<Lookup> lookups{};
	std::unordered_map<StateSet, State> subset_map{};
	subset_map.reserve(1 << 14);
	{
		std::vector<std::pair<State, const StateSet*>> worklist{};
		const State initial{0};
		const auto initial_it{subset_map.emplace(StateSet{aut.initial}, initial).first};
		worklist.emplace_back(initial, &initial_it->first);
		SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
		while (!worklist.empty()) {
			const auto [state_res, ptr]{worklist.back()};
			worklist.pop_back();
			synchronized_iterator.reset();
			for (State q : *ptr) { mata::utils::push_back(synchronized_iterator, aut.delta[q]); }
			while (synchronized_iterator.advance()) {
				const auto& sp = synchronized_iterator.get_current();
				Symbol sym = (*sp.begin())->symbol;
				if (!symbols.contains(sym)) { continue; }
				StateSet t{synchronized_iterator.unify_targets()};
				const auto [it, ins]{subset_map.try_emplace(t, 0)};
				if (ins) {
					it->second = subset_map.size() - 1;
					worklist.emplace_back(it->second, &it->first);
				}
				lookups.push_back(Lookup{t, state_res, sym});
			}
		}
	}
	std::cout << "lookups " << lookups.size() << " macrostates " << subset_map.size() << std::endl;

	// A: the naive per-transition find (current fused behavior).
	size_t sink{0};
	for (int r{0}; r < 2; ++r) {
		auto t0{std::chrono::steady_clock::now()};
		for (const auto& lk : lookups) { sink += subset_map.find(lk.key)->second; }
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "A per-transition find: " << std::chrono::duration<double>(t1 - t0).count() << " s" << std::endl;
	}
	// B: per-source dedup: consecutive lookups of the same source collapsed (like a cached-post check).
	// In four-russians, per source state the successors are batched and each hashed once — same as A here.
	// C: what if the transition list per source is built once and deduplicated? count distinct (source,symbol).
	size_t distinct{0};
	{
		State prev_src = static_cast<State>(-1);
		Symbol prev_sym = static_cast<Symbol>(-1);
		for (const auto& lk : lookups) {
			if (lk.source != prev_src || lk.symbol != prev_sym) {
				++distinct;
				prev_src = lk.source;
				prev_sym = lk.symbol;
			}
		}
	}
	std::cout << "distinct (source,symbol) pairs: " << distinct << std::endl;
	std::cout << "sink " << sink << std::endl;
	return 0;
}
