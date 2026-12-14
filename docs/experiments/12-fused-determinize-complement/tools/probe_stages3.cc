// Time the parent determinize inner loop phases on the same instance, same timers as probe_stages2.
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

	Nfa result{};
	std::unordered_map<StateSet, State> subset_map{};
	std::vector<std::pair<State, const StateSet*>> worklist{};
	const State initial{result.add_state()};
	result.initial.insert(initial);
	subset_map.emplace(StateSet{aut.initial}, initial);
	worklist.emplace_back(initial, &subset_map.begin()->first);

	SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
	double t_unify = 0.0, t_hash = 0.0, t_posts = 0.0, t_push = 0.0;
	size_t num_unify = 0, num_hash = 0, num_posts = 0;
	while (!worklist.empty()) {
		const auto [state_res, states_orig_ptr]{worklist.back()};
		worklist.pop_back();
		const StateSet& states_orig{*states_orig_ptr};
		synchronized_iterator.reset();
		auto p0{std::chrono::steady_clock::now()};
		for (State q : states_orig) { mata::utils::push_back(synchronized_iterator, aut.delta[q]); }
		auto p1{std::chrono::steady_clock::now()};
		t_push += std::chrono::duration<double>(p1 - p0).count();
		while (synchronized_iterator.advance()) {
			const auto& symbol_posts = synchronized_iterator.get_current();
			Symbol current_symbol = (*symbol_posts.begin())->symbol;
			if (!symbols.contains(current_symbol)) { continue; }
			auto u0{std::chrono::steady_clock::now()};
			const auto [target_it, inserted]{subset_map.try_emplace(synchronized_iterator.unify_targets(), 0)};
			auto u1{std::chrono::steady_clock::now()};
			t_unify += std::chrono::duration<double>(u1 - u0).count();
			++num_unify;
			if (inserted) {
				auto h0{std::chrono::steady_clock::now()};
				target_it->second = result.add_state();
				if (aut.final.intersects_with(target_it->first)) { result.final.insert(target_it->second); }
				worklist.emplace_back(target_it->second, &target_it->first);
				auto h1{std::chrono::steady_clock::now()};
				t_hash += std::chrono::duration<double>(h1 - h0).count();
				++num_hash;
			}
			auto q0{std::chrono::steady_clock::now()};
			StatePost& state_post{result.delta.mutable_state_post(state_res)};
			state_post.emplace_back(current_symbol, target_it->second);
			auto q1{std::chrono::steady_clock::now()};
			t_posts += std::chrono::duration<double>(q1 - q0).count();
			++num_posts;
		}
	}
	std::cout << "parent-style: unify+hash " << t_unify << " (" << num_unify << ") new-state " << t_hash << " ("
			  << num_hash << ") posts " << t_posts << " (" << num_posts << ") push " << t_push << " states "
			  << result.num_of_states() << std::endl;
	return 0;
}
