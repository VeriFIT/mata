/** @file
 * @brief Member definitions of @c mata::posts::DeltaBase.
 */

#ifndef MATA_CORE_DELTA_TPP
#define MATA_CORE_DELTA_TPP

#include <algorithm>
#include <bit>
#include <cstdint>
#include <limits>
#include <span>
#include <utility>
#include <vector>

#include "mata/utils/detail/bitmap.hh"

namespace mata::posts {

template <typename D, typename P, typename TT>
typename DeltaReads<D, P, TT>::PostType::const_iterator
	DeltaReads<D, P, TT>::epsilon_symbol_posts(const State state, const Key<0> epsilon) const {
	return epsilon_symbol_posts(self().state_post(state), epsilon);
}

template <typename D, typename P, typename TT>
typename DeltaReads<D, P, TT>::PostType::const_iterator
	DeltaReads<D, P, TT>::epsilon_symbol_posts(const PostType& state_post, const Key<0> epsilon) {
	if (state_post.empty()) { return state_post.end(); }
	// Fast path: when nothing can sort above the relation's own epsilon, an entry carrying it can
	//  only be the last one, and it is also the *smallest* epsilon because it is the only possible one.
	if constexpr (Reserved<0>::epsilon_is_greatest) {
		if (epsilon == Reserved<0>::min_epsilon) {
			if (const auto& back = state_post.back(); back.key() == epsilon) { return std::prev(state_post.end()); }
			return state_post.end();
		}
	}
	return state_post.find(epsilon);
}

template <typename D, typename P, typename TT>
typename DeltaReads<D, P, TT>::Successors DeltaReads<D, P, TT>::get_successors(const State state) const {
	return self().state_post(state).get_successors();
}

template <typename D, typename P, typename TT>
typename DeltaReads<D, P, TT>::KeyedSuccessors
	DeltaReads<D, P, TT>::get_successors(const State state, const Key<0> symbol) const {
	return self().state_post(state).get_successors(symbol);
}

template <typename D, typename P, typename TT>
std::vector<typename DeltaReads<D, P, TT>::TransitionType>
	DeltaReads<D, P, TT>::get_transitions_to(const State state_to) const {
	std::vector<TransitionType> transitions_to_state{};
	const size_t num_of_states{self().num_of_states()};
	for (State state_from{0}; state_from < num_of_states; ++state_from) {
		collect_transitions_to_(state_from, state_to, transitions_to_state);
	}
	return transitions_to_state;
}

template <typename D, typename P, typename TT>
std::vector<typename DeltaReads<D, P, TT>::TransitionType>
	DeltaReads<D, P, TT>::get_transitions_between(const State state_from, const State state_to) const {
	std::vector<TransitionType> transitions_between{};
	collect_transitions_to_(state_from, state_to, transitions_between);
	return transitions_between;
}

template <typename D, typename P>
void KeyedAccess<D, P, std::index_sequence<0>>::add(const State source, Key symbol, TargetArg target) {
	self().resize_for_states(source, D::state_of(target));

	if (P& state_transitions{self().state_posts_[source]};
		state_transitions.empty() || state_transitions.back().symbol < symbol) {
		state_transitions.emplace_back(symbol, target);
		self().note_added(internal::Counts::of_entry(1));
	} else {
		// We need to insert into the middle of the vector.
		if (const auto symbol_transitions{state_transitions.find(typename P::Entry{symbol})};
			symbol_transitions != state_transitions.end()) {
			if (symbol_transitions->insert(target)) {
				const size_t size{symbol_transitions->nested().size()};
				self().note_change(internal::Counts::of_entry(size - 1), internal::Counts::of_entry(size));
			}
		} else {
			// Add transition to a new Move struct with symbol yet unused on transitions from state_from.
			state_transitions.insert(typename P::Entry{symbol, target});
			self().note_added(internal::Counts::of_entry(1));
		}
	}
}

template <typename D, typename P>
void KeyedAccess<D, P, std::index_sequence<0>>::add(const State source, const Key symbol, const Nested& targets) {
	// @p targets may be borrowed from this relation, and no copy is needed: resizing moves the posts, which leaves
	// their
	//  entries in place (see mata::posts::PostLike), and a new entry copies @p targets before it is inserted.
	if (targets.empty()) { return; }
	if constexpr (std::same_as<Target, State>) {
		// Sorted, so the last target is the largest state.
		self().resize_for_states(source, last_target(targets));
	} else {
		// A target may not be sorted.
		State max_state{0};
		for (const Target& target : targets) { max_state = std::max(max_state, D::state_of(target)); }
		self().resize_for_states(source, max_state);
	}

	// Read before any insert: @p targets may be borrowed from the entry that grows.
	const size_t num_of_targets{targets.size()};
	if (P& state_transitions{self().state_posts_[source]}; state_transitions.empty()) {
		state_transitions.insert({symbol, targets});
		self().note_added(internal::Counts::of_entry(num_of_targets));
	} else if (state_transitions.back().symbol < symbol) {
		state_transitions.insert({symbol, targets});
		self().note_added(internal::Counts::of_entry(num_of_targets));
	} else {
		// We need to insert into the middle of the vector.
		if (const auto symbol_transitions{state_transitions.find(symbol)};
			symbol_transitions != state_transitions.end()) {
			const size_t old_size{symbol_transitions->nested().size()};
			symbol_transitions->insert(targets);
			self().note_change(
				internal::Counts::of_entry(old_size), internal::Counts::of_entry(symbol_transitions->nested().size())
			);
		} else {
			// Add transition to a new Move struct with symbol yet unused on transitions from state_from.
			state_transitions.insert(typename P::Entry{symbol, targets});
			self().note_added(internal::Counts::of_entry(num_of_targets));
		}
	}
}

template <typename D, typename P>
void KeyedAccess<D, P, std::index_sequence<0>>::remove(const State source, const Key symbol, TargetArg target) {
	if (source >= self().state_posts_.size()) { return; }

	if (P& state_transitions{self().state_posts_[source]}; state_transitions.empty()) {
		throw std::invalid_argument(
			"TransitionType [" + utils::format_or_unprintable(source) + ", " + utils::format_or_unprintable(symbol) +
			", " + utils::format_or_unprintable(D::state_of(target)) + "] does not exist."
		);
	} else if (state_transitions.back().symbol < symbol) {
		throw std::invalid_argument(
			"TransitionType [" + utils::format_or_unprintable(source) + ", " + utils::format_or_unprintable(symbol) +
			", " + utils::format_or_unprintable(D::state_of(target)) + "] does not exist."
		);
	} else {
		if (const auto symbol_transitions{state_transitions.find(symbol)};
			symbol_transitions == state_transitions.end()) {
			throw std::invalid_argument(
				"TransitionType [" + utils::format_or_unprintable(source) + ", " +
				utils::format_or_unprintable(symbol) + ", " + utils::format_or_unprintable(D::state_of(target)) +
				"] does not exist."
			);
		} else {
			const auto before{internal::Counts::of_entry(symbol_transitions->nested().size())};
			const bool removed{symbol_transitions->erase(target)};
			if (symbol_transitions->empty()) {
				self().state_posts_[source].erase(*symbol_transitions);
				// Erasing an empty entry changes the relation even when @p target was absent.
				self().note_change(before, {});
			} else if (removed) {
				self().note_change(before, internal::Counts::of_entry(symbol_transitions->nested().size()));
			}
		}
	}
}

template <typename D, typename P>
bool KeyedAccess<D, P, std::index_sequence<0>>::contains(const State source, const Key symbol, TargetArg target) const {
	if (self().state_posts_.size() <= source) {
		// Such source does not exist in the relation.
		return false;
	}

	const P& tl = self().state_posts_[source];
	if (tl.empty()) {
		// The source state has no transitions.
		return false;
	}
	const auto symbol_transitions{tl.find(typename P::Entry{symbol})};
	if (symbol_transitions == tl.cend()) {
		// The source state has no transitions under the given symbol.
		return false;
	}

	return symbol_transitions->targets.contains(target);
}

template <typename P, typename TT> size_t DeltaBase<P, TT>::num_of_transitions() const {
	const auto count_by_scan{[this] {
		internal::Counts counts{};
		for (const PostType& state_post : state_posts_) { counts += counts_of_(state_post); }
		return counts;
	}};
	// Concurrent const callers may all recount, and they store the same values.
	if (!counts_.are_known()) { counts_.set(count_by_scan()); }
	const size_t count{counts_.get().transitions};
	// Catches a missed count update, or an edit through a `mutable_state_post()` reference kept past a query.
	MATA_EXPENSIVE_ASSERT(count == count_by_scan().transitions);
	return count;
}

template <typename P, typename TT>
bool DeltaBase<P, TT>::has_unique_targets() const
	requires(arity_of<typename P::Nested> == 0)
{
	if (counts_.are_known()) { return counts_.get().non_unique_entries == 0; }
	// Not stored: a mutable_state_post() reference may still be edited until the next count query.
	return std::ranges::all_of(state_posts_, [](const PostType& state_post) {
		return std::ranges::all_of(state_post, [](const Entry& entry) { return entry.nested().size() == 1; });
	});
}

template <typename D, typename P, typename TT>
std::vector<typename DeltaReads<D, P, TT>::PostType>
	DeltaReads<D, P, TT>::renumber_targets(const std::function<State(State)>& target_renumberer) const {
	std::vector<PostType> copied_state_posts;
	copied_state_posts.reserve(self().num_of_states());
	for (const PostType& state_post : self()) {
		copied_state_posts.emplace_back(renumbered(state_post, target_renumberer));
	}
	return copied_state_posts;
}

template <typename P, typename TT>
typename DeltaBase<P, TT>::PostType& DeltaBase<P, TT>::mutable_state_post(const State q) {
	// Edits through the returned reference cannot be seen here.
	mark_count_dirty();
	if (q >= state_posts_.size()) {
		utils::reserve_on_insert(state_posts_, q);
		const size_t new_size{num_of_states_for_(q)};
		state_posts_.resize(new_size);
	}
	return state_posts_[q];
}

template <typename P, typename TT>
DeltaBase<P, TT> defragment(
	const DeltaBase<P, TT>& delta,
	const BoolVector& is_staying,
	const std::vector<typename DeltaBase<P, TT>::State>& renaming
) {
	// Built from the staying posts only, instead of copying the whole relation and then filtering the copy.
	DeltaBase<P, TT> result{};
	const size_t num_of_states{delta.num_of_states()};
	result.reserve(
		static_cast<size_t>(std::count(
			is_staying.begin(),
			is_staying.begin() + static_cast<std::ptrdiff_t>(std::min(num_of_states, is_staying.size())), true
		))
	);
	for (size_t source{0}; source < num_of_states; ++source) {
		if (!is_staying[source]) { continue; }
		result.emplace_back(
			defragmented(delta.state_post(static_cast<typename DeltaBase<P, TT>::State>(source)), is_staying, renaming)
		);
	}
	return result;
}

template <typename P, typename TT>
DeltaBase<P, TT>& DeltaBase<P, TT>::defragment(const BoolVector& is_staying, const std::vector<State>& renaming) {
	// Drops the transitions of the leaving states without counting them, so the next query recounts.
	mark_count_dirty();
	size_t source_new{0};
	for (size_t source_orig{0}, num_of_states{this->num_of_states()}; source_orig < num_of_states; ++source_orig) {
		if (!is_staying[source_orig]) { continue; }
		// Filtered and renamed in place: no post is rebuilt, so nothing is allocated.
		defragment_in_place(state_posts_[source_orig], is_staying, renaming);
		if (source_new != source_orig) { state_posts_[source_new] = std::move(state_posts_[source_orig]); }
		++source_new;
	}
	state_posts_.resize(source_new);
	return *this;
}

template <typename P, typename TT> bool DeltaBase<P, TT>::operator==(const DeltaBase& other) const {
	const size_t states{std::max(num_of_states(), other.num_of_states())};
	for (State source{0}; source < states; ++source) {
		// Using posts_equal rather than operator== because the latter compares only keys, not targets.
		// state_post on nonexistent states returns an empty post, so the relation comparison does not
		// require the same number of states, only the same transitions.
		if (!posts_equal(state_post(source), other.state_post(source))) { return false; }
	}
	return true;
}
/// @name Post and epsilon closure with reusable buffers, generic in the key arity.
///@{
/// Empty slot of the visited table; no relation can reach it, as that would take max_state + 1 state posts.
template <typename State> constexpr State NO_STATE{std::numeric_limits<State>::max()};

/// Slot of @p state in the open-addressed @p table (power-of-two size, at most half full): the slot holding
///  @p state, or the empty slot where it belongs.
template <typename State> size_t slot_of(const std::vector<State>& table, const State state) {
	const auto shift{std::numeric_limits<uint64_t>::digits - std::countr_zero(table.size())};
	const size_t mask{table.size() - 1};
	size_t slot{static_cast<size_t>((static_cast<uint64_t>(state) * 0x9E'37'79'B9'7F'4A'7C'15ULL) >> shift)};
	while (table[slot] != NO_STATE<State> && table[slot] != state) { slot = (slot + 1) & mask; }
	return slot;
}

// Keep initialization and resizing out of the small-closure traversal's instruction footprint.
template <typename State>
[[gnu::noinline]] void
	rebuild_visited(std::vector<State>& visited, const size_t num_of_slots, const std::vector<State>& closure) {
	visited.assign(num_of_slots, NO_STATE<State>);
	for (const State state : closure) { visited[slot_of(visited, state)] = state; }
}

constexpr size_t EPSILON_BITMAP_MAX_WORDS{1'024};
constexpr size_t EPSILON_SPARSE_SLOT_LIMIT{16 * EPSILON_BITMAP_MAX_WORDS};

/// Resume a sparse closure whose table reached the switch threshold, using bounded-bitmap membership when possible.
template <typename D>
[[gnu::noinline]] void close_over_epsilons_adaptive(
	const D& delta,
	const std::span<const typename D::template Key<0>> epsilons,
	std::vector<typename D::State>& closure,
	PostWorkspace& workspace
) {
	using State = typename D::State;
	using Key = typename D::template Key<0>;
	using Target = typename D::Target;
	using Word = uint64_t;
	std::vector<State>& visited{workspace.visited};
	std::vector<State>& worklist{workspace.worklist};
	const auto rebuild_table{[&](const size_t num_of_slots) { rebuild_visited(visited, num_of_slots, closure); }};
	const std::span<const Key> effective_epsilons{epsilons};
	std::vector<Word> bitmap{};
	bool bitmap_allowed{true};
	const auto switch_to_bitmap{[&] {
		if (!bitmap_allowed || visited.size() < EPSILON_SPARSE_SLOT_LIMIT) { return false; }
		if (delta.num_of_states() > utils::detail::BitSpan<Word>::word_bits * EPSILON_BITMAP_MAX_WORDS) {
			bitmap_allowed = false;
			return false;
		}
		if (std::ranges::any_of(closure, [&](const State state) { return state >= delta.num_of_states(); })) {
			bitmap_allowed = false;
			return false;
		}
		bitmap.assign(utils::detail::bitmap_words<Word>(delta.num_of_states()), 0);
		const utils::detail::BitSpan bits{bitmap};
		for (const State state : closure) { bits.set(state); }
		visited.clear();
		return true;
	}};
	switch_to_bitmap();
	bool bitmap_traversal{false};
	while (true) {
		if (bitmap.empty()) {
			while (!worklist.empty()) {
				const State source{worklist.back()};
				worklist.pop_back();
				const typename D::PostType& state_post{delta.state_post(source)};
				for (const Key epsilon : effective_epsilons) {
					const auto symbol_post_it{D::epsilon_symbol_posts(state_post, epsilon)};
					if (symbol_post_it == state_post.end()) { continue; }
					if constexpr (D::key_arity == 1) {
						for (const Target& target : symbol_post_it->nested()) {
							const State state{delta.state_of(target)};
							const size_t slot{slot_of(visited, state)};
							if (visited[slot] == state) { continue; }
							visited[slot] = state;
							closure.push_back(state);
							worklist.push_back(state);
							if (2 * closure.size() > visited.size()) {
								rebuild_table(2 * visited.size());
								if (visited.size() > EPSILON_SPARSE_SLOT_LIMIT && switch_to_bitmap()) {
									worklist.push_back(source);
									bitmap_traversal = true;
									break;
								}
							}
						}
						if (bitmap_traversal) { break; }
					} else {
						visit_targets(symbol_post_it->nested(), [&](const Target& target) {
							const State state{delta.state_of(target)};
							const size_t slot{slot_of(visited, state)};
							if (visited[slot] == state) { return; }
							visited[slot] = state;
							closure.push_back(state);
							worklist.push_back(state);
							if (2 * closure.size() > visited.size()) { rebuild_table(2 * visited.size()); }
						});
					}
				}
				if (bitmap_traversal) { break; }
				if constexpr (D::key_arity != 1) {
					if (visited.size() > EPSILON_SPARSE_SLOT_LIMIT && switch_to_bitmap()) {
						worklist.push_back(source);
						break;
					}
				}
			}
			if (bitmap.empty()) { break; }
		}
		bool switch_to_sparse{false};
		const utils::detail::BitSpan bits{bitmap};
		while (!worklist.empty() && !switch_to_sparse) {
			const State source{worklist.back()};
			worklist.pop_back();
			const typename D::PostType& state_post{delta.state_post(source)};
			for (const Key epsilon : effective_epsilons) {
				const auto symbol_post_it{D::epsilon_symbol_posts(state_post, epsilon)};
				if (symbol_post_it == state_post.end()) { continue; }
				visit_targets(symbol_post_it->nested(), [&](const Target& target) {
					if (switch_to_sparse) { return; }
					const State state{delta.state_of(target)};
					if (!bits.holds(state)) [[unlikely]] {
						// Raw posts can carry targets outside the allocated state-post range. Requeue the
						//  source so the sparse path also returns this target and any remaining keys.
						worklist.push_back(source);
						bitmap_allowed = false;
						switch_to_sparse = true;
						return;
					}
					if (!bits.claim(state)) { return; }
					closure.push_back(state);
					worklist.push_back(state);
				});
				if (switch_to_sparse) { break; }
			}
		}
		if (!switch_to_sparse) { break; }
		bitmap.clear();
		rebuild_table(std::bit_ceil(std::max<size_t>(16, 2 * closure.size())));
		bitmap_traversal = false;
	}
}

/// Appends to @p closure every state reachable from it over @p epsilons that it does not hold yet. Visited states

///  are kept in a hash table sized to the closure unless the closure can grow large enough for a bounded bitmap.
template <typename D>
void close_over_epsilons(
	const D& delta,
	const std::vector<typename D::template Key<0>>& epsilons,
	std::vector<typename D::State>& closure,
	PostWorkspace& workspace
) {
	using State = typename D::State;
	using Key = typename D::template Key<0>;
	using Target = typename D::Target;
	std::vector<State>& visited{workspace.visited};
	std::vector<State>& worklist{workspace.worklist};
	const auto rebuild_table{[&](const size_t num_of_slots) { rebuild_visited(visited, num_of_slots, closure); }};
	rebuild_table(std::bit_ceil(std::max<size_t>(16, 2 * closure.size())));
	worklist.assign(closure.begin(), closure.end());
	// An empty @p epsilons means the relation's own smallest epsilon, as at the default argument of
	//  @c epsilon_symbol_posts().
	constexpr auto default_epsilon{D::PostType::Reserved::min_epsilon};
	// Copy only an aliased list: closure growth may reallocate the vector the span would otherwise read.
	const std::vector<Key> aliased_epsilons{
		static_cast<const void*>(&epsilons) == static_cast<const void*>(&closure) ? epsilons : std::vector<Key>{}
	};
	const std::span<const Key> effective_epsilons{
		epsilons.empty() ? std::span<const Key>{&default_epsilon, 1}
		: static_cast<const void*>(&epsilons) == static_cast<const void*>(&closure)
			? std::span<const Key>{aliased_epsilons}
			: std::span<const Key>{epsilons}
	};
	bool adaptive_traversal{false};
	while (!worklist.empty() && !adaptive_traversal) {
		const State source{worklist.back()};
		worklist.pop_back();
		const typename D::PostType& state_post{delta.state_post(source)};
		for (const Key epsilon : effective_epsilons) {
			const auto symbol_post_it{D::epsilon_symbol_posts(state_post, epsilon)};
			if (symbol_post_it == state_post.end()) { continue; }
			visit_targets(symbol_post_it->nested(), [&](const Target& target) {
				if (adaptive_traversal) { return; }
				const State state{delta.state_of(target)};
				const size_t slot{slot_of(visited, state)};
				if (visited[slot] == state) { return; }
				visited[slot] = state;
				closure.push_back(state);
				worklist.push_back(state);
				if (2 * closure.size() > visited.size()) {
					if (2 * visited.size() > EPSILON_SPARSE_SLOT_LIMIT) [[unlikely]] {
						worklist.push_back(source);
						adaptive_traversal = true;
						return;
					}
					rebuild_table(2 * visited.size());
				}
			});
			if (adaptive_traversal) { break; }
		}
	}
	if (adaptive_traversal) {
		close_over_epsilons_adaptive(
			delta,
			static_cast<const void*>(&epsilons) == static_cast<const void*>(&closure)
				? std::span<const Key>{aliased_epsilons}
				: effective_epsilons,
			closure, workspace
		);
	}
}

template <typename D, typename P, typename TT>
std::vector<typename DeltaReads<D, P, TT>::State>& DeltaReads<D, P, TT>::gather_post(
	const std::vector<State>& states,
	const Key<0> key,
	const EpsilonClosureOpt epsilon_closure_opt,
	const std::vector<Key<0>>& epsilons,
	PostWorkspace& workspace
) const {
	if (closes_before(epsilon_closure_opt)) {
		workspace.sources.assign(states.begin(), states.end());
		close_over_epsilons(self(), epsilons, workspace.sources, workspace);
	}
	const std::vector<State>& sources{closes_before(epsilon_closure_opt) ? workspace.sources : states};

	std::vector<State>& gathered{workspace.gathered};
	// A caller may chain steps by passing the result of an earlier call over the same workspace as @p states; the
	//  aliased input must be copied before @c gathered is cleared. Without a before-closure, @c workspace.worklist
	//  is the one buffer no earlier stage of this call still needs. With one, the before-closure has already
	//  expanded the aliased input into @c workspace.sources, which the step loop reads instead.
	const bool aliased_states{&gathered == &states};
	if (aliased_states) { workspace.worklist.assign(states.begin(), states.end()); }
	gathered.clear();
	const std::vector<State>& step_sources{
		aliased_states ? (closes_before(epsilon_closure_opt) ? workspace.sources : workspace.worklist) : sources
	};
	// Stepping over epsilon with a closure requested means the input states are reachable as well; the output
	//  seeds with the input states, while the step reads the closure or the aliased copy of the input.
	if (key == Reserved<0>::min_epsilon && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		gathered.assign(
			aliased_states ? workspace.worklist.begin() : states.begin(),
			aliased_states ? workspace.worklist.end() : states.end()
		);
	}
	for (const State state : step_sources) {
		const PostType& state_post{self().state_post(state)};
		const auto symbol_post_it{state_post.find(key)};
		if (symbol_post_it == state_post.end()) { continue; }
		visit_targets(symbol_post_it->nested(), [&](const Target& target) { gathered.push_back(state_of(target)); });
	}
	if (closes_after(epsilon_closure_opt)) { close_over_epsilons(self(), epsilons, gathered, workspace); }
	return gathered;
}

template <typename D, typename P, typename TT>
std::vector<typename DeltaReads<D, P, TT>::State> DeltaReads<D, P, TT>::epsilon_closure(
	const std::vector<State>& states, const std::vector<Key<0>>& epsilons, PostWorkspace& workspace
) const {
	std::vector<State>& closure{workspace.gathered};
	// The epsilon list may alias the output buffer, which the assignment below would overwrite.
	const bool aliased_epsilons{static_cast<const void*>(&epsilons) == static_cast<const void*>(&closure)};
	const std::vector<Key<0>> stable_epsilons{aliased_epsilons ? epsilons : std::vector<Key<0>>{}};
	if (&closure != &states) { closure.assign(states.begin(), states.end()); }
	close_over_epsilons(self(), aliased_epsilons ? stable_epsilons : epsilons, closure, workspace);
	// The declaration promises a sorted, duplicate-free closure; the traversal order and duplicate input states
	//  would otherwise leak to the caller.
	std::sort(closure.begin(), closure.end());
	closure.erase(std::unique(closure.begin(), closure.end()), closure.end());
	return closure;
}
///@}

} // namespace mata::posts.

#endif // MATA_CORE_DELTA_TPP
