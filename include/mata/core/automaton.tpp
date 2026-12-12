/** @file
 * @brief Member definitions for @c mata::AutomatonBase.
 */

#ifndef MATA_CORE_AUTOMATON_TPP_
#define MATA_CORE_AUTOMATON_TPP_

#include <algorithm>
#include <chrono>
#include <deque>
#include <iterator>
#include <limits>
#include <memory>
#include <span>
#include <utility>

#include "mata/core/graph-index.hh"
#include "mata/core/tarjan.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/sparse-set.hh"

namespace mata {

template <DeltaLike D>
AutomatonBase<D>& AutomatonBase<D>::operator=(
	AutomatonBase&& other
) noexcept(std::is_nothrow_move_assignable_v<D> && std::is_nothrow_move_assignable_v<utils::SparseSet<State>>) {
	if (this != &other) {
		delta = std::move(other.delta);
		initial = std::move(other.initial);
		final = std::move(other.final);
	}
	return *this;
}

template <DeltaLike D> typename AutomatonBase<D>::State AutomatonBase<D>::add_state() {
	const size_t num_of_states{this->num_of_states()};
	delta.allocate(num_of_states + 1); // Throws when the new state would be the max_state sentinel.
	return static_cast<State>(num_of_states);
}

template <DeltaLike D> typename AutomatonBase<D>::State AutomatonBase<D>::add_state(const State state) {
	if (state == std::numeric_limits<State>::max()) [[unlikely]] {
		throw std::overflow_error("mata: the no-state sentinel cannot become a state");
	}
	if (state >= delta.num_of_states()) { delta.allocate(static_cast<size_t>(state) + 1); }
	return state;
}

// Inline, so that callers inline it despite the explicit instantiation (extern template) of AutomatonBase<Delta>:
//  loops over the states call it on every iteration.
template <DeltaLike D> inline size_t AutomatonBase<D>::num_of_states() const {
	// DeltaLike asks only for a count convertible to size_t; std::max needs one type.
	const size_t num_of_states{
		std::max({initial.domain_size(), final.domain_size(), static_cast<size_t>(delta.num_of_states())})
	};
	// Every algorithm starts here, so this is where a state at the reserved maximum is caught.
	MATA_ASSERT(
		num_of_states <= static_cast<size_t>(std::numeric_limits<State>::max()),
		"the largest State is reserved as \"no state\"; an initial or final state cannot be it"
	);
	return num_of_states;
}

template <DeltaLike D> void AutomatonBase<D>::clear() {
	delta.clear();
	// SparseSet::clear() keeps the domain, which num_of_states() reads, so it is truncated as well.
	initial.clear();
	initial.truncate();
	final.clear();
	final.truncate();
}

template <DeltaLike D>
typename AutomatonBase<D>::StateBoolArray AutomatonBase<D>::reachable_states_(
	const utils::SparseSet<State>& initial_states, const std::optional<const StateBoolArray>& states_to_consider
) const {
	const size_t num_of_states{this->num_of_states()};
	// A local moved out at the end: stores into the caller's result could alias the relation and reload it.
	StateBoolArray reachable(num_of_states, false);
	// Each state is pushed at most once, so the worklist never grows. A growth call in the loop would make the
	//  compiler reload the relation for every state.
	const std::unique_ptr<State[]> worklist{std::make_unique_for_overwrite<State[]>(num_of_states)};
	// A pointer to the top, not an index: indexed pushes and pops are up to 27% slower on long chains.
	State* worklist_top{worklist.get()};
	for (const State state : initial_states) {
		if (state < num_of_states && (!states_to_consider.has_value() || states_to_consider.value()[state])) {
			*worklist_top++ = state;
			reachable[state] = true;
		}
	}

	while (worklist_top != worklist.get()) {
		const State state{*--worklist_top};
		delta.for_each_successor(state, [&](const Target& target) {
			const State target_state{D::state_of(target)};
			if (!reachable[target_state] &&
				(!states_to_consider.has_value() || states_to_consider.value()[target_state])) {
				*worklist_top++ = target_state;
				reachable[target_state] = true;
			}
		});
	}
	return StateBoolArray{std::move(reachable)};
}

template <DeltaLike D>
typename AutomatonBase<D>::StateSet
	AutomatonBase<D>::get_reachable_states(const std::function<bool(State)>& filter) const {
	const StateBoolArray reachable_bool_array{reachable_states_(initial)};

	StateSet reachable_states{};
	const size_t num_of_states{this->num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		if (reachable_bool_array[state] && (not filter || filter(state))) { reachable_states.insert(state); }
	}
	return reachable_states;
}

namespace internal {
/// A filtered index already omits unreachable sources. A shared, full index must check them during traversal.
template <bool CheckSources = false, typename State>
BoolVector backward_reachable(
	const PredecessorIndex<State>& pred_index,
	const utils::SparseSet<State>& final,
	const BoolVector* const reachable = nullptr
) {
	const size_t num_of_states{pred_index.offsets.size() - 1};
	BoolVector terminating(num_of_states, false);
	std::vector<State> worklist{};
	for (const State state : final) {
		if (state < num_of_states && (!reachable || (*reachable)[state])) {
			terminating[state] = true;
			worklist.push_back(state);
		}
	}
	while (!worklist.empty()) {
		const State state{worklist.back()};
		worklist.pop_back();
		for (const State predecessor : pred_index.predecessors(state)) {
			if constexpr (CheckSources) {
				if (!(*reachable)[predecessor]) { continue; }
			}
			if (!terminating[predecessor]) {
				terminating[predecessor] = true;
				worklist.push_back(predecessor);
			}
		}
	}
	return terminating;
}

template <typename State>
utils::OrdVector<State> terminating_states(const PredecessorIndex<State>& index, const utils::SparseSet<State>& final) {
	const BoolVector terminating{backward_reachable(index, final)};
	utils::OrdVector<State> result{};
	for (State state{0}; state < terminating.size(); ++state) {
		if (terminating[state]) { result.insert(state); }
	}
	return result;
}
} // namespace internal

template <DeltaLike D> typename AutomatonBase<D>::StateSet AutomatonBase<D>::get_terminating_states() const {
	return internal::terminating_states(internal::build_predecessor_index(delta, num_of_states()), final);
}

template <DeltaLike D> std::vector<typename AutomatonBase<D>::State> AutomatonBase<D>::distances_from_initial() const {
	// Spelled off @c State rather than through @c mata::Limits, which is tied to @c mata::State.
	std::vector<State> distances(num_of_states() + 1, std::numeric_limits<State>::max());
	BoolVector visited(num_of_states() + 1, false);
	std::deque<State> que;

	for (const State qi : initial) {
		visited[qi] = true;
		distances[qi] = 0;
		que.push_back(qi);
	}

	while (!que.empty()) {
		const State src = que.front();
		que.pop_front();
		delta.for_each_successor(src, [&](const Target& target) {
			const State target_state{D::state_of(target)};
			if (!visited[target_state]) {
				visited[target_state] = true;
				distances[target_state] = distances[src] + 1;
				que.push_back(target_state);
			}
		});
	}

	return distances;
}

namespace internal {
template <typename State>
std::vector<State> distances_to_final(const PredecessorIndex<State>& pred_index, const utils::SparseSet<State>& final) {
	const size_t num_states{pred_index.offsets.size() - 1};
	constexpr State unreached{std::numeric_limits<State>::max()};
	std::vector<State> distances(num_states + 1, unreached);
	// Each state enters the queue only once: the final set is unique and the first visit sets its distance.
	const auto queue{std::make_unique_for_overwrite<State[]>(num_states)};
	State* tail{queue.get()};
	for (const State target_final : final) {
		distances[target_final] = 0;
		*tail++ = target_final;
	}
	for (const State* head{queue.get()}; head != tail; ++head) {
		const State target{*head};
		for (const State predecessor : pred_index.predecessors(target)) {
			if (distances[predecessor] == unreached) {
				distances[predecessor] = distances[target] + 1;
				*tail++ = predecessor;
			}
		}
	}
	return distances;
}
} // namespace internal

template <DeltaLike D> std::vector<typename AutomatonBase<D>::State> AutomatonBase<D>::distances_to_final() const {
	return internal::distances_to_final(internal::build_predecessor_index(delta, num_of_states()), final);
}

/**
 * @brief This function employs non-recursive version of Tarjan's algorithm for finding SCCs
 * (see https://en.wikipedia.org/wiki/Tarjan%27s_strongly_connected_components_algorithm, in particular
 * strongconnect(v)) The method saturates a bool vector @p reached_and_reaching in a way that reached_and_reaching[i] =
 * true iff the state `i` is useful at the end. To break the recursiveness, we use @p program_stack simulating the
 * program stack during the recursive calls of strongconnect(v) (see the wiki).
 *
 * Node data
 *  - lowlink, index, on_stack (the same as from strongconnect(v))
 *  - initialized (flag denoting whether the node started to be processing in strongconnect)
 *  - bunch of iterators allowing to iterate over successors (and store the state of the iteration)
 *
 * Program stack @p program_stack
 *  - contains nodes
 *  - node on the top is being currently processed
 *  - node is removed after it has been completely processed (after the end of strongconnect)
 *
 * Simulation of strongconnect( @p act_state = v )
 *  - if @p act_state is not initialized yet (corresponds to the initial phase of strongconnect), initialize
 *  - if @p act_state has already been initialized (i.e., processing of @p act_state was resumed by a
 *    recursive call, which already finished and we continue in processing of @p act_state ), we set
 *    @p act_state lowlink to min of current lowlink and the current successor @p act_succ of @p act_state.
 *    @p act_succ corresponds to w in strongconnect(v). In particular, in strongconnect(v) we called
 *    strongconnect(w) and now we continue after the return.
 *  - Then, we continue iterating over successors @p next_state of @p act_state:
 *      * if @p next_state is not initialized (corresponds to the first if in strongconnect(v)), we simulate
 *        the recursive call of strongconnect( @p next_state ): we put @p next_state on @p program_stack and
 *        jump to the processing of a new node from @p program_stack (we do not remove @p act_state from program
 *        stack yet).
 *      * otherwise update the lowlink
 *  - The rest corresponds to the last part of strongconnect(v) with a difference that if a node in the closed
 *    SCC if useful, we declare all nodes in the SCC useful and moreover we propagate usefulness also the states
 *    in @p tarjan_stack as it contains states that can reach this closed SCC.
 *
 */
template <DeltaLike D>
void AutomatonBase<D>::tarjan_scc_discover(
	const TarjanDiscoverCallback& callback,
	const std::optional<std::reference_wrapper<const utils::SparseSet<State>>> initial_states
) const {
	// A copy of a std::function copies its target, so a stateful callback would mutate the copy instead of the
	//  caller's object. Wrap with lambdas that forward to the originals, and keep the old skips of empty functions.
	auto state_discover = [&callback](const State state) {
		if (!callback.state_discover) { return false; }
		return callback.state_discover(state);
	};
	auto succ_state_discover = [&callback](const State from, const State to) {
		if (callback.succ_state_discover) { callback.succ_state_discover(from, to); }
	};
	auto scc_discover = [&callback](const std::span<const State> scc, const std::span<const State> remaining_stack) {
		if (!callback.scc_discover) { return false; }
		// Keep the std::vector-based public interface and its pop order (top of the Tarjan stack first). Internal
		//  callers take the spans directly and avoid these copies.
		const std::vector<State> scc_vector{scc.rbegin(), scc.rend()};
		const std::vector<State> stack_vector{remaining_stack.begin(), remaining_stack.end()};
		return callback.scc_discover(scc_vector, stack_vector);
	};
	auto scc_state_discover = [&callback](const State state) {
		if (callback.scc_state_discover) { callback.scc_state_discover(state); }
	};
	const internal::TarjanCallbacks callbacks{
		std::move(state_discover), std::move(succ_state_discover), std::move(scc_discover),
		std::move(scc_state_discover)
	};
	internal::tarjan_scc_discover(delta, this->num_of_states(), initial_states.value_or(this->initial), callbacks);
}

template <DeltaLike D>
BoolVector AutomatonBase<D>::get_useful_states(
	const std::optional<std::reference_wrapper<const utils::SparseSet<State>>> initial_states,
	const std::optional<std::reference_wrapper<const utils::SparseSet<State>>> final_states
) const {
	const size_t num_of_states{this->num_of_states()};
	const utils::SparseSet<State>& used_initial_states{initial_states.value_or(initial)};
	const utils::SparseSet<State>& used_final_states{final_states.value_or(this->final)};

	// Forward pass: find all states reachable from initial states.
	const BoolVector reachable{reachable_states_(used_initial_states)};

	// Build predecessor index for forward-reachable states.
	const auto pred_index{internal::build_predecessor_index(delta, num_of_states, &reachable)};
	return internal::backward_reachable(pred_index, used_final_states, &reachable);
}

namespace internal {
/// Pipeline-local views of one live automaton. Re-read initial and final states on every traversal;
///  only the transition relation and state domain determine whether the index can be shared.
template <typename D> class AnalysisContext {
	using State = typename D::State;
	using Clock = std::chrono::steady_clock;
	const AutomatonBase<D>& aut_;
	std::optional<GraphIndex<D>> index_{};
	std::optional<uint64_t> epoch_{};
	size_t states_{};
	size_t reuse_count_{};
	Clock::duration build_time_{};

  public:
	explicit AnalysisContext(const AutomatonBase<D>& aut) : aut_{aut} {}
	AnalysisContext(const AutomatonBase<D>&&) = delete;
	AnalysisContext(const AnalysisContext&) = delete;
	AnalysisContext& operator=(const AnalysisContext&) = delete;

	/// Borrow until the next mutation or context call. An outstanding mutable post can change without another
	///  epoch bump, so never reuse or publish a snapshot while the transition count is dirty.
	const GraphIndex<D>& graph(const GraphFeature features) {
		const D& delta{aut_.delta};
		const size_t n{aut_.num_of_states()};
		const uint64_t epoch{delta.mutation_epoch()};
		const bool dirty{delta.count_dirty_.load(std::memory_order_acquire)};
		const bool valid{!dirty && epoch_ == epoch && states_ == n};
		if (valid && index_->has(features)) {
			++reuse_count_;
			return *index_;
		}
		const auto start{Clock::now()};
		if (valid) {
			index_->extend(delta, n, features, nullptr);
		} else {
			epoch_.reset();
			index_.emplace(delta, n, features);
			states_ = n;
			if (!dirty) { epoch_ = epoch; }
		}
		build_time_ += Clock::now() - start;
		return *index_;
	}

	std::vector<State> distances_to_final() {
		return internal::distances_to_final(graph(GraphFeature::Incoming).incoming(), aut_.final);
	}

	utils::OrdVector<State> get_terminating_states() {
		return terminating_states(graph(GraphFeature::Incoming).incoming(), aut_.final);
	}

	BoolVector get_useful_states() {
		const BoolVector reachable{aut_.reachable_states_(aut_.initial)};
		return backward_reachable<true>(graph(GraphFeature::Incoming).incoming(), aut_.final, &reachable);
	}

	size_t reuse_count() const { return reuse_count_; }
	size_t retained_bytes() const { return index_ ? index_->retained_bytes() : 0; }
	Clock::duration build_time() const { return build_time_; }
};
} // namespace internal

template <DeltaLike D> bool AutomatonBase<D>::find_accepting_path_(std::vector<State>& path) const {
	// BFS over a vector queue, so the witness is still shortest in the number of transitions.
	// `predecessors[q] == unvisited` marks an unvisited state, an initial state is its own predecessor.
	constexpr State unvisited{std::numeric_limits<State>::max()};
	const size_t num_states{num_of_states()};
	std::vector<State> worklist{};
	std::vector<State> predecessors(num_states, unvisited);
	for (const State state : initial) {
		if (state < num_states && predecessors[state] == unvisited) {
			predecessors[state] = state;
			worklist.push_back(state);
		}
	}

	for (size_t head{0}; head < worklist.size(); ++head) {
		State state{worklist[head]};
		if (final[state]) {
			path.clear();
			path.push_back(state);
			while (predecessors[state] != state) {
				state = predecessors[state];
				path.push_back(state);
			}
			std::ranges::reverse(path);
			return true;
		}
		// No `delta.empty()` guard: visiting the successors of an empty or unallocated state post does nothing.
		delta.for_each_successor(state, [&](const Target& target) {
			const State target_state{D::state_of(target)};
			if (predecessors[target_state] != unvisited) { return; }
			predecessors[target_state] = state;
			worklist.push_back(target_state);
		});
	}
	return false;
}

template <DeltaLike D> bool AutomatonBase<D>::has_no_accepting_path() const {
	// Reachability only: a breadth-first search that stops at the first final state. Tarjan's SCC discovery used to
	//  answer this and pays for its per-state bookkeeping even when the whole reachable part has to be traversed.
	//  The queue order also keeps the scan of `delta` close to ascending, which a LIFO worklist does not.
	const size_t num_states{num_of_states()};
	std::vector<State> worklist{};
	BoolVector visited(num_states, false);
	for (const State state : initial) {
		if (state < num_states && !visited[state]) {
			visited[state] = true;
			worklist.push_back(state);
		}
	}

	for (size_t head{0}; head < worklist.size(); ++head) {
		const State state{worklist[head]};
		// Once per visited state, not once per incoming transition: `final` is a sparse set, so every lookup is an
		//  indirect read and there are more transitions than states.
		if (final.contains(state)) { return false; }
		delta.for_each_successor(state, [&](const Target& target) {
			const State target_state{D::state_of(target)};
			if (visited[target_state]) { return; }
			visited[target_state] = true;
			worklist.push_back(target_state);
		});
	}
	return true;
}

template <DeltaLike D> bool AutomatonBase<D>::is_acyclic() const {
	bool acyclic = true;
	const internal::TarjanCallbacks callbacks{
		std::nullptr_t{}, std::nullptr_t{},
		[this, &acyclic](const std::span<const State> scc, const std::span<const State> remaining_stack) {
			(void) remaining_stack;
			if (scc.size() > 1 || delta.has_self_loop(scc[0])) {
				acyclic = false;
				return true;
			}
			return false;
		},
		std::nullptr_t{}
	};
	internal::tarjan_scc_discover(delta, this->num_of_states(), this->initial, callbacks);
	return acyclic;
}

template <DeltaLike D>
template <typename Self>
bool AutomatonBase<D>::is_identical(this const Self& self, const Self& other) {
	if (utils::OrdVector<State>(self.initial) != utils::OrdVector<State>(other.initial)) { return false; }
	if (utils::OrdVector<State>(self.final) != utils::OrdVector<State>(other.final)) { return false; }
	return self.delta == other.delta;
}

template <DeltaLike D>
template <typename Self>
Self& AutomatonBase<D>::trim(this Self& self, StateRenaming* state_renaming) {
	const BoolVector useful_states{self.get_useful_states()};
	return self.trim_impl(useful_states, state_renaming);
}

template <DeltaLike D>
template <typename Self>
Self& AutomatonBase<D>::trim_impl(this Self& self, const BoolVector& useful_states, StateRenaming* state_renaming) {
	const size_t useful_states_size{useful_states.size()};
	// Nothing to remove: the renaming would be the identity, so the transitions are left as they are.
	if (std::ranges::all_of(useful_states, [](const auto is_useful) { return is_useful != 0; })) {
		if (state_renaming != nullptr) {
			state_renaming->clear();
			state_renaming->reserve(useful_states_size);
			for (State q{0}; q < useful_states_size; ++q) { (*state_renaming)[q] = q; }
		}
		return self;
	}
	std::vector<State> renaming(useful_states_size);
	for (State new_state{0}, orig_state{0}; orig_state < useful_states_size; ++orig_state) {
		if (useful_states[orig_state]) {
			renaming[orig_state] = new_state;
			++new_state;
		}
	}

	self.delta.defragment(useful_states, renaming);
	// Only useful states have a meaningful entry in `renaming`.
	// Removed states keep the default zero.
	// Check that the useful-state projection is the expected dense, ascending sequence.
	MATA_ASSERT(
		[&] {
			State expected_new_state{0};
			for (State orig_state{0}; orig_state < useful_states_size; ++orig_state) {
				if (useful_states[orig_state]) {
					if (renaming[orig_state] != expected_new_state) { return false; }
					++expected_new_state;
				}
			}
			return true;
		}(),
		"AutomatonBase::trim_impl: useful states must be renamed densely in ascending order."
	);

	auto is_state_useful = [&](const State q) { return q < useful_states_size && useful_states[q]; };
	self.initial.filter(is_state_useful);
	self.final.filter(is_state_useful);
	auto rename_state = [&](const State q) { return renaming[q]; };
	self.initial.rename(rename_state);
	self.final.rename(rename_state);
	self.initial.truncate();
	self.final.truncate();
	if (state_renaming != nullptr) {
		state_renaming->clear();
		state_renaming->reserve(useful_states_size);
		for (State q{0}; q < useful_states_size; ++q) {
			if (useful_states[q]) { (*state_renaming)[q] = renaming[q]; }
		}
	}
	return self;
}

} // namespace mata.

#endif // MATA_CORE_AUTOMATON_TPP_
