// Graph queries of AutomatonBase on NFAs and NFTs (reachability, termination, distances, Tarjan events), and the
// posts and epsilon closures with and without a reusable PostWorkspace.
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <functional>
#include <iterator>
#include <limits>
#include <utility>
#include <vector>

#include "nft-glue.hh"

using mata::EpsilonClosureOpt;
using mata::PostWorkspace;
using mata::StateSet;
using mata::Symbol;
using mata::nfa::State;

namespace {

/// Separates the parts of one result.
constexpr uint32_t MARK{std::numeric_limits<uint32_t>::max()};
/// The number of steps of the subset walk.
constexpr size_t WALK_LENGTH{1'000};
/// The number of states whose epsilon closures are taken.
constexpr size_t CLOSURE_STATES{1'024};

template <typename F> uint32_t* words_out(F&& f, size_t* len) noexcept {
	return guarded(
		[&]() -> uint32_t* {
			const std::vector<uint32_t> words{std::forward<F>(f)()};
			auto* out = new uint32_t[words.size()];
			if (!words.empty()) { std::memcpy(out, words.data(), words.size() * sizeof(uint32_t)); }
			*len = words.size();
			return out;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

std::vector<uint32_t> of_states(const StateSet& states) { return {states.begin(), states.end()}; }

template <typename Aut> std::vector<uint32_t> reachable_filter(const Aut& aut) {
	std::vector<uint32_t> out;
	const StateSet states{aut.get_reachable_states([&](const State state) {
		out.push_back(state);
		return state % 3 != 0;
	})};
	out.push_back(MARK);
	out.insert(out.end(), states.begin(), states.end());
	return out;
}

/// Every event in order: `0 q` a discovered state, `1 p q` a visited transition, `2 q` a member leaving the
///  stack, `3 n scc... m stack...` a closed SCC in pop order and the remaining stack. Mode 1 stops at the
///  discovery of the (n+1)/2-th state, mode 2 at the second SCC, mode 3 starts from the final states.
template <typename Aut> std::vector<uint32_t> tarjan_trace(const Aut& aut, const uint32_t mode) {
	std::vector<uint32_t> out;
	size_t discovered{0};
	size_t closed{0};
	const size_t stop_state{(aut.num_of_states() + 1) / 2};
	typename Aut::TarjanDiscoverCallback callback{};
	callback.state_discover = [&](const State state) {
		out.push_back(0);
		out.push_back(state);
		++discovered;
		return mode == 1 && discovered == stop_state;
	};
	callback.succ_state_discover = [&](const State source, const State target) {
		out.push_back(1);
		out.push_back(source);
		out.push_back(target);
	};
	callback.scc_state_discover = [&](const State state) {
		out.push_back(2);
		out.push_back(state);
	};
	callback.scc_discover = [&](const std::vector<State>& scc, const std::vector<State>& stack) {
		out.push_back(3);
		out.push_back(static_cast<uint32_t>(scc.size()));
		out.insert(out.end(), scc.begin(), scc.end());
		out.push_back(static_cast<uint32_t>(stack.size()));
		out.insert(out.end(), stack.begin(), stack.end());
		++closed;
		return mode == 2 && closed == 2;
	};
	if (mode == 3) {
		aut.tarjan_scc_discover(callback, std::cref(aut.final));
	} else {
		aut.tarjan_scc_discover(callback);
	}
	return out;
}

/// Each SCC as its size and its members in pop order; only the SCC handler is set.
template <typename Aut> std::vector<uint32_t> tarjan_sccs(const Aut& aut) {
	std::vector<uint32_t> out;
	typename Aut::TarjanDiscoverCallback callback{};
	callback.scc_discover = [&](const std::vector<State>& scc, const std::vector<State>&) {
		out.push_back(static_cast<uint32_t>(scc.size()));
		out.insert(out.end(), scc.begin(), scc.end());
		return false;
	};
	aut.tarjan_scc_discover(callback);
	return out;
}

/// From the initial states, steps over the symbol post picked by the step number among the non-epsilon posts of
///  the least current state, cycling the closure options; the size after each step, then the last set.
template <typename Aut> std::vector<uint32_t> subset_walk(const Aut& aut, PostWorkspace* const workspace) {
	constexpr EpsilonClosureOpt OPTS[]{
		EpsilonClosureOpt::None, EpsilonClosureOpt::Before, EpsilonClosureOpt::After, EpsilonClosureOpt::BeforeAndAfter
	};
	StateSet current{std::vector<State>{aut.initial.begin(), aut.initial.end()}};
	std::vector<uint32_t> out;
	for (size_t step{0}; step < WALK_LENGTH && !current.empty(); ++step) {
		const auto& post{aut.delta[*current.begin()]};
		const size_t num_of_symbols{post.size() - (!post.empty() && post.back().symbol == mata::EPSILON ? 1 : 0)};
		if (num_of_symbols == 0) { break; }
		const Symbol symbol{
			std::next(post.begin(), static_cast<std::ptrdiff_t>((step * 7'919) % num_of_symbols))->symbol
		};
		const EpsilonClosureOpt opt{OPTS[step % 4]};
		current = workspace != nullptr ? aut.post(current, symbol, opt, *workspace) : aut.post(current, symbol, opt);
		out.push_back(static_cast<uint32_t>(current.size()));
	}
	out.insert(out.end(), current.begin(), current.end());
	return out;
}

/// The epsilon closure of each of the first states, as its size and its members.
template <typename Aut> std::vector<uint32_t> closures(const Aut& aut, PostWorkspace* const workspace) {
	std::vector<uint32_t> out;
	const size_t num_of_states{std::min(aut.num_of_states(), CLOSURE_STATES)};
	for (State state{0}; state < num_of_states; ++state) {
		const StateSet closure{
			workspace != nullptr ? aut.mk_epsilon_closure(StateSet{state}, {mata::EPSILON}, *workspace)
								 : aut.mk_epsilon_closure(StateSet{state})
		};
		out.push_back(static_cast<uint32_t>(closure.size()));
		out.insert(out.end(), closure.begin(), closure.end());
	}
	return out;
}

/// Query @p query of either kind of automaton.
template <typename Aut> std::vector<uint32_t> query(const Aut& aut, const uint32_t query) {
	switch (query) {
		case 0:
			return of_states(aut.get_reachable_states());
		case 1:
			return reachable_filter(aut);
		case 2:
			return of_states(aut.get_terminating_states());
		case 3: {
			const std::vector<State> distances{aut.distances_from_initial()};
			return {distances.begin(), distances.end()};
		}
		case 4: {
			const std::vector<State> distances{aut.distances_to_final()};
			return {distances.begin(), distances.end()};
		}
		case 5:
			return tarjan_sccs(aut);
		case 6: {
			PostWorkspace workspace{};
			return subset_walk(aut, &workspace);
		}
		case 7:
			return subset_walk(aut, nullptr);
		case 8: {
			PostWorkspace workspace{};
			return closures(aut, &workspace);
		}
		default:
			return closures(aut, nullptr);
	}
}

} // namespace

extern "C" {

uint32_t* mcb_graph_query(const Nfa* aut, const uint32_t which, size_t* len) {
	return words_out([&] { return query(*aut, which); }, len);
}

uint32_t* mcb_graph_tarjan_trace(const Nfa* aut, const uint32_t mode, size_t* len) {
	return words_out([&] { return tarjan_trace(*aut, mode); }, len);
}

uint32_t* mcb_graph_nft_query(const Nft* aut, const uint32_t which, size_t* len) {
	return words_out([&] { return query(*aut, which); }, len);
}

uint32_t* mcb_graph_nft_tarjan_trace(const Nft* aut, const uint32_t mode, size_t* len) {
	return words_out([&] { return tarjan_trace(*aut, mode); }, len);
}
}
