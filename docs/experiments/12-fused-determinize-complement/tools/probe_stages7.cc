// Hypothesis test: timing probes themselves distort. Time A-loop with NO inner timers at all, 3 runs.
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/synchronized-symbol-post-iterator.hh"
#include <chrono>
#include <fstream>
#include <iostream>
#include <iterator>
using namespace mata::nfa;
using mata::Symbol;

static Nfa run(int mode, const Nfa& aut, const mata::utils::OrdVector<Symbol>& symbols) {
	Nfa result{};
	std::unordered_map<StateSet, State> subset_map{};
	std::vector<std::pair<State, const StateSet*>> worklist{};
	const State initial{result.add_state()};
	result.initial.insert(initial);
	if (!aut.final.intersects_with(StateSet{aut.initial})) { result.final.insert(initial); }
	const auto initial_it{subset_map.emplace(StateSet{aut.initial}, initial).first};
	worklist.emplace_back(initial, &initial_it->first);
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
			const auto [target_it, inserted]{subset_map.try_emplace(std::move(orig_targets), 0)};
			if (inserted) {
				target_it->second = result.add_state();
				if (!aut.final.intersects_with(target_it->first)) { result.final.insert(target_it->second); }
				worklist.emplace_back(target_it->second, &target_it->first);
			}
			StatePost& state_post{result.delta.mutable_state_post(state_res)};
			state_post.emplace_back(current_symbol, target_it->second);
		}
	}
	return result;
}

int main(int argc, char** argv) {
	std::ifstream in{argv[1]};
	const std::string input{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
	mata::OnTheFlyAlphabet alphabet;
	mata::nfa::builder::BitvectorNfaReader reader;
	reader.add(input, true);
	Nfa aut{std::move(reader.build(&alphabet).back())};
	mata::utils::OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};
	for (int i{0}; i < 3; ++i) {
		auto t0{std::chrono::steady_clock::now()};
		Nfa det{run(0, aut, symbols)};
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "plain-subset-loop " << std::chrono::duration<double>(t1 - t0).count() << " ("
				  << det.num_of_states() << " states)" << std::endl;
	}
	return 0;
}
