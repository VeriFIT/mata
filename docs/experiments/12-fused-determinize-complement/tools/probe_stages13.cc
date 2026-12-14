// The critical A/B: time the insert-or-find path the way each construction does it.
// Pattern A (mine, before fix): unify_targets() -> find(copy) -> on miss emplace(std::move(copy)).
// Pattern B (parent classical): unify_targets() -> try_emplace(move) once.
// Pattern F (four-russians): not reproducible here; compare A vs B only, but with the target state
//  registered BEFORE the next unify (identical work between lookups).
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

	auto run = [&](int pattern) {
		Nfa result{};
		std::unordered_map<StateSet, State> subset_map{};
		subset_map.reserve(1 << 14);
		std::vector<std::pair<State, const StateSet*>> worklist{};
		const State initial{result.add_state()};
		result.initial.insert(initial);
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
				if (pattern == 0) { // A: find then move-emplace
					StateSet orig_targets{synchronized_iterator.unify_targets()};
					const auto target_it{subset_map.find(orig_targets)};
					if (target_it != subset_map.end()) {
						StatePost& state_post{result.delta.mutable_state_post(state_res)};
						state_post.emplace_back(current_symbol, target_it->second);
					} else {
						const State s{result.add_state()};
						const auto new_it{subset_map.emplace(std::move(orig_targets), s).first};
						worklist.emplace_back(s, &new_it->first);
						StatePost& state_post{result.delta.mutable_state_post(state_res)};
						state_post.emplace_back(current_symbol, s);
					}
				} else { // B: try_emplace once
					const auto [target_it, inserted]{subset_map.try_emplace(synchronized_iterator.unify_targets(), 0)};
					if (inserted) {
						target_it->second = result.add_state();
						worklist.emplace_back(target_it->second, &target_it->first);
					}
					StatePost& state_post{result.delta.mutable_state_post(state_res)};
					state_post.emplace_back(current_symbol, target_it->second);
				}
			}
		}
		return result.num_of_states();
	};

	for (int round{0}; round < 2; ++round) {
		auto t0{std::chrono::steady_clock::now()};
		size_t a{run(0)};
		auto t1{std::chrono::steady_clock::now()};
		size_t b{run(1)};
		auto t2{std::chrono::steady_clock::now()};
		std::cout << "A find+emplace " << std::chrono::duration<double>(t1 - t0).count() << " (" << a
				  << ")  B try_emplace " << std::chrono::duration<double>(t2 - t1).count() << " (" << b << ")"
				  << std::endl;
	}
	return 0;
}
