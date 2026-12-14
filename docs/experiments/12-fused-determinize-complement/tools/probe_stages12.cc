// Equality cost: for each of 116979 keys, find() in a map of 6606 entries (average comparisons per lookup).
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

	std::vector<StateSet> keys{};
	std::unordered_map<StateSet, State> subset_map{};
	{
		std::vector<std::pair<State, const StateSet*>> worklist{};
		const auto initial_it{subset_map.emplace(StateSet{aut.initial}, 0).first};
		worklist.emplace_back(0, &initial_it->first);
		SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
		while (!worklist.empty()) {
			const auto [state_res, states_orig_ptr]{worklist.back()};
			worklist.pop_back();
			const StateSet& states_orig{*states_orig_ptr};
			synchronized_iterator.reset();
			for (State q : states_orig) { mata::utils::push_back(synchronized_iterator, aut.delta[q]); }
			while (synchronized_iterator.advance()) {
				const auto& symbol_posts = synchronized_iterator.get_current();
				Symbol current_symbol = (*symbol_posts.begin())->symbol;
				if (!symbols.contains(current_symbol)) { continue; }
				StateSet orig_targets{synchronized_iterator.unify_targets()};
				const auto [target_it, inserted]{subset_map.try_emplace(orig_targets, 0)};
				if (inserted) {
					target_it->second = subset_map.size() - 1;
					worklist.emplace_back(target_it->second, &target_it->first);
				}
				keys.push_back(orig_targets);
			}
		}
	}

	// Full find loop (hash + probe + compare) on the complete map, like the real construction.
	size_t sink{0};
	for (int round{0}; round < 3; ++round) {
		auto t0{std::chrono::steady_clock::now()};
		for (const auto& k : keys) { sink += subset_map.find(k)->second; }
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "full find() over " << keys.size() << " keys in map of " << subset_map.size() << ": "
				  << std::chrono::duration<double>(t1 - t0).count() << " s" << std::endl;
	}
	// Same set of keys but only unique keys (should be ~6607 finds).
	std::vector<StateSet> unique_keys{};
	for (const auto& [k, v] : subset_map) { unique_keys.push_back(k); }
	for (int round{0}; round < 2; ++round) {
		auto t0{std::chrono::steady_clock::now()};
		for (const auto& k : unique_keys) { sink += subset_map.find(k)->second; }
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "find() over " << unique_keys.size()
				  << " unique keys: " << std::chrono::duration<double>(t1 - t0).count() << " s" << std::endl;
	}
	std::cout << "sink " << sink << std::endl;
	return 0;
}
