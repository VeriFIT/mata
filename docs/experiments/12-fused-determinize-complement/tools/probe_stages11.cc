// Hash cost measurement: hash 116,979 sets of ~82 states with hash_range (the unordered_map path).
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

	// Build all unique macrostates (6607) and all 116979 lookup keys.
	std::vector<StateSet> keys{};
	std::vector<StateSet> unique{};
	{
		std::unordered_map<StateSet, State> subset_map{};
		std::vector<std::pair<State, const StateSet*>> worklist{};
		const auto initial_it{subset_map.emplace(StateSet{aut.initial}, 0).first};
		unique.push_back(initial_it->first);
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
					target_it->second = unique.size();
					unique.push_back(orig_targets);
					worklist.emplace_back(target_it->second, &target_it->first);
				}
				keys.push_back(orig_targets);
			}
		}
	}
	std::cout << "keys " << keys.size() << " unique " << unique.size() << std::endl;

	// Time: hash all 116979 keys with hash_range.
	size_t sink{0};
	for (int round{0}; round < 3; ++round) {
		auto t0{std::chrono::steady_clock::now()};
		for (const auto& k : keys) { sink += mata::utils::hash_range(k.begin(), k.end()); }
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "hash_range over all keys: " << std::chrono::duration<double>(t1 - t0).count() << " s (sink "
				  << sink << ")" << std::endl;
	}
	// Time: hash only the 6607 unique.
	for (int round{0}; round < 3; ++round) {
		auto t0{std::chrono::steady_clock::now()};
		for (const auto& k : unique) { sink += mata::utils::hash_range(k.begin(), k.end()); }
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "hash_range over unique: " << std::chrono::duration<double>(t1 - t0).count() << " s (sink " << sink
				  << ")" << std::endl;
	}
	return 0;
}
