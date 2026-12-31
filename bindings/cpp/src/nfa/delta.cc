/** @file
 * @brief The transitions of an automaton: members of @c SymbolPost, @c StatePost and @c Delta.
 */

#include "mata/relation.hh"

#include "../ffi/bridge/delta.hh"
#include "../ffi/check.hh"

#include <algorithm>
#include <cstddef>
#include <iterator>
#include <limits>
#include <span>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

using namespace mata;

std::span<const State> SmallStateSet::block_() const noexcept {
	const ffi::StateBlock states{ffi::targets_block(*this)};
	return {states.start, states.size};
}

void SmallStateSet::destroy_() noexcept { ffi::destroy_targets(*this); }

SmallStateSet::iterator
	SmallStateSet::splice_(const size_type first, const size_type last, const std::span<const State> states) {
	ffi::check(ffi::targets_splice(*this, first, last, states));
	return begin() + first;
}

size_t SmallStateSet::capacity() const noexcept { return ffi::targets_capacity(*this); }

void SmallStateSet::reserve(const size_type capacity) { ffi::check(ffi::targets_reserve(*this, capacity)); }

std::pair<SmallStateSet::iterator, bool> SmallStateSet::insert(const State state) {
	// Most sets start with states in increasing order, which lie in the object itself.
	if (has_block_ == 0 && inline_size_ < inline_capacity && (inline_size_ == 0 || back() < state)) {
		State& place{inline_states_[inline_size_++]};
		place = state;
		return {&place, true};
	}
	bool is_new{false};
	const State* const place{ffi::targets_insert(*this, state, is_new)};
	return {place, is_new};
}

bool SmallStateSet::insert(const std::span<const State> states) {
	std::vector<State> united{};
	united.reserve(size() + states.size());
	std::ranges::set_union(span(), states, std::back_inserter(united));
	const bool is_inserted{united.size() > size()};
	if (is_inserted) { assign_(united); }
	return is_inserted;
}

SmallStateSet::size_type SmallStateSet::erase(const State state) {
	const State* const position{find(state)};
	if (position == end()) { return 0; }
	erase(position);
	return 1;
}

size_t SymbolPost::insert(const std::span<const State> states) {
	const size_t old_size{targets.size()};
	targets.insert(states);
	return targets.size() - old_size;
}

StatePost::StatePost(std::vector<SymbolPost> symbol_posts) {
	utils::sort_and_rmdupl(symbol_posts);
	append_(symbol_posts);
}

StatePost::iterator StatePost::insert_(const size_t index, SymbolPost& symbol_post) {
	ffi::check(ffi::post_insert(*this, index, symbol_post));
	return begin() + index;
}

void StatePost::append_(const std::span<SymbolPost> symbol_posts) {
	reserve(size() + symbol_posts.size());
	for (SymbolPost& symbol_post : symbol_posts) { insert_(size(), symbol_post); }
}

StatePost::iterator StatePost::erase_(const size_t first, const size_t last) {
	ffi::check(ffi::post_erase(*this, first, last));
	return begin() + first;
}

std::pair<StatePost::iterator, bool> StatePost::insert(SymbolPost&& symbol_post) {
	const auto position{std::lower_bound(begin(), end(), symbol_post)};
	if (position != end() && *position == symbol_post) { return {position, false}; }
	const auto index{static_cast<size_t>(position - begin())};
	return {insert_(index, symbol_post), true};
}

std::pair<StatePost::iterator, bool> StatePost::insert(const iterator position, const SymbolPost& symbol_post) {
	const bool is_in_order{
		(position == begin() || *std::prev(position) < symbol_post) && (position == end() || symbol_post < *position)
	};
	if (!is_in_order) { return insert(symbol_post); }
	SymbolPost inserted{symbol_post};
	const auto index{static_cast<size_t>(position - begin())};
	return {insert_(index, inserted), true};
}

bool StatePost::insert(const std::span<const SymbolPost> symbol_posts) {
	std::vector<SymbolPost> merged{};
	merged.reserve(size() + symbol_posts.size());
	std::ranges::set_union(*this, symbol_posts, std::back_inserter(merged));
	const bool is_inserted{merged.size() > size()};
	if (is_inserted) { *this = StatePost{utils::sorted_unique, std::move(merged)}; }
	return is_inserted;
}

size_t StatePost::erase(const SymbolPost& symbol_post) {
	const auto position{find(symbol_post)};
	if (position == end()) { return 0; }
	erase(position);
	return 1;
}

void StatePost::reserve(const size_t capacity) { ffi::check(ffi::post_reserve(*this, capacity)); }

StatePost& Delta::mutable_state_post(const State source) {
	num_of_states_for(source); // Throws if it cannot be a state.
	return *ffi::delta_post(*this, source);
}

size_t Delta::num_of_transitions() const { return ffi::delta_num_transitions(*this); }

bool Delta::has_unique_targets() const { return ffi::delta_has_unique_targets(*this); }

void Delta::reserve(const size_t num_of_states) { ffi::check(ffi::delta_reserve(*this, num_of_states)); }

void Delta::allocate(const size_t num_of_states) {
	MATA_ASSERT(num_of_states >= this->num_of_states());
	check_num_of_states(num_of_states);
	ffi::check(ffi::delta_allocate(*this, num_of_states));
}

void Delta::clear() { ffi::delta_clear(*this); }

Delta& Delta::defragment(const BoolVector& is_staying, const std::vector<State>& renaming) {
	ffi::check(ffi::delta_defragment(*this, is_staying, renaming));
	return *this;
}

bool Delta::operator==(const Delta& other) const {
	const auto max_num_of_states{std::max(num_of_states(), other.num_of_states())};
	for (State source{0}; source < max_num_of_states; ++source) {
		if (!(state_post(source) == other.state_post(source))) { return false; }
	}
	return true;
}

void Delta::add(const State source, const Symbol symbol, const State target) {
	resize_for_states(source, target); // Throws if one of them cannot be a state.
	ffi::delta_insert(*this, source, symbol, target);
}

void Delta::add(const State source, const Symbol symbol, const std::span<const State> targets) {
	if (targets.empty()) { return; }
	num_of_states_for(std::max(source, targets.back())); // Throws if one of them cannot be a state.
	SymbolPost symbol_post{symbol, SmallStateSet{targets}};
	ffi::check(ffi::delta_add_entry(*this, source, symbol_post));
}

// The targets are moved out of the symbol post by the call.
// NOLINTNEXTLINE(cppcoreguidelines-rvalue-reference-param-not-moved)
void Delta::add(const State source, SymbolPost&& symbol_post) {
	if (symbol_post.empty()) { return; }
	num_of_states_for(std::max(source, symbol_post.targets.back())); // Throws if one of them cannot be a state.
	ffi::check(ffi::delta_add_entry(*this, source, symbol_post));
}

// NOLINTNEXTLINE(cppcoreguidelines-rvalue-reference-param-not-moved)
void Delta::add(std::vector<Transition>&& transitions) {
	State max_state{0};
	for (const Transition& transition : transitions) {
		max_state = std::max({max_state, transition.source, transition.target});
	}
	num_of_states_for(max_state); // Throws if it cannot be a state.
	ffi::check(ffi::delta_add_transitions(*this, transitions));
}

bool Delta::remove(const State source, const Symbol symbol, const State target) {
	return ffi::delta_remove(*this, source, symbol, target);
}

Delta& Delta::append_shifted(const Delta& other, const State offset) { return append_shifted(Delta{other}, offset); }

// The states are moved out of the other relation by the call.
// NOLINTNEXTLINE(cppcoreguidelines-rvalue-reference-param-not-moved)
Delta& Delta::append_shifted(Delta&& other, const State offset) {
	if (this == &other) { return append_shifted(Delta{other}, offset); }
	if (static_cast<size_t>(Limits::max_state) - offset < other.num_of_states()) {
		throw std::overflow_error(
			"Delta::append_shifted: offset (" + std::to_string(offset) + ") + other.num_of_states() (" +
			std::to_string(other.num_of_states()) + ") exceeds max_state"
		);
	}
	ffi::check(ffi::delta_append_shifted(*this, other, offset));
	return *this;
}

Delta Delta::reverted(const size_t num_of_states) const {
	Delta reverted{};
	ffi::check(ffi::delta_revert(*this, num_of_states, reverted));
	return reverted;
}

utils::OrdVector<Symbol> Delta::get_used_symbols() const {
	std::vector<Symbol> symbols{};
	ffi::delta_used_symbols(*this, symbols);
	return utils::OrdVector<Symbol>{utils::sorted_unique, std::move(symbols)};
}

StateSet Delta::epsilon_closure(
	const StateSet& states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
) const {
	return StateSet{this->DeltaReads::epsilon_closure(states.to_vector(), epsilons, workspace)};
}

StateSet Delta::post(
	const StateSet& states,
	const Symbol symbol,
	const EpsilonClosureOpt epsilon_closure_opt,
	const std::vector<Symbol>& epsilons,
	PostWorkspace& workspace
) const {
	return StateSet{
		this->DeltaReads::gather_post(states.to_vector(), symbol, epsilon_closure_opt, epsilons, workspace)
	};
}

StateSet
	Delta::get_successors(const State state, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	PostWorkspace workspace{};
	return post(StateSet{state}, symbol, epsilon_closure_opt, {EPSILON}, workspace);
}
