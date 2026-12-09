// Time the fused path phases on one instance by replicating the loop inline (links candidate libmata).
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
	const auto initial_it{subset_map.emplace(StateSet{aut.initial}, initial).first};
	if (!aut.final.intersects_with(initial_it->first)) { result.final.insert(initial); }
	worklist.emplace_back(initial, &initial_it->first);

	SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
	StatePost macrostate_post{};
	double t_subsets = 0.0, t_unify = 0.0, t_posts = 0.0, t_hash = 0.0;
	size_t num_unify = 0, num_hash = 0;
	while (!worklist.empty()) {
		const State macrostate{worklist.back().first};
		const StateSet& states{*worklist.back().second};
		worklist.pop_back();
		synchronized_iterator.reset();
		for (const State orig_state : states) { mata::utils::push_back(synchronized_iterator, aut.delta[orig_state]); }
		bool sync_it_advanced{synchronized_iterator.advance()};
		auto symbols_it{symbols.begin()};
		const auto symbols_end{symbols.end()};
		macrostate_post.clear();
		while (sync_it_advanced || symbols_it != symbols_end) {
			if (!sync_it_advanced) {
				for (; symbols_it != symbols_end; ++symbols_it) { macrostate_post.emplace_back(*symbols_it, 0); }
				break;
			}
			const Symbol symbol_advanced_to{(*synchronized_iterator.get_current().begin())->symbol};
			if (symbols_it != symbols_end && symbol_advanced_to == *symbols_it) {
				auto u0{std::chrono::steady_clock::now()};
				StateSet orig_targets{synchronized_iterator.unify_targets()};
				auto u1{std::chrono::steady_clock::now()};
				t_unify += std::chrono::duration<double>(u1 - u0).count();
				++num_unify;
				State target_macrostate;
				auto h0{std::chrono::steady_clock::now()};
				const auto target_macrostate_it{subset_map.find(orig_targets)};
				if (target_macrostate_it != subset_map.end()) {
					target_macrostate = target_macrostate_it->second;
				} else {
					target_macrostate = result.add_state();
					if (!aut.final.intersects_with(orig_targets)) { result.final.insert(target_macrostate); }
					const auto new_it{subset_map.emplace(std::move(orig_targets), target_macrostate).first};
					worklist.emplace_back(target_macrostate, &new_it->first);
				}
				auto h1{std::chrono::steady_clock::now()};
				t_hash += std::chrono::duration<double>(h1 - h0).count();
				++num_hash;
				macrostate_post.emplace_back(symbol_advanced_to, target_macrostate);
				++symbols_it;
				sync_it_advanced = synchronized_iterator.advance();
			} else if (symbols_it == symbols_end || symbol_advanced_to < *symbols_it) {
				sync_it_advanced = synchronized_iterator.advance();
			} else {
				macrostate_post.emplace_back(*symbols_it, 0);
				++symbols_it;
			}
		}
		auto p0{std::chrono::steady_clock::now()};
		std::swap(result.delta.mutable_state_post(macrostate), macrostate_post);
		auto p1{std::chrono::steady_clock::now()};
		t_posts += std::chrono::duration<double>(p1 - p0).count();
	}
	std::cout << "unify " << t_unify << " (" << num_unify << ") hash+add " << t_hash << " (" << num_hash << ") posts "
			  << t_posts << " states " << result.num_of_states() << std::endl;
	return 0;
}
