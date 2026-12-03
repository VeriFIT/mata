/** @file
 * @brief Interval NFAs: the member operations of @c mata::nfa::Nfa.
 *
 * Operations reading symbols as opaque labels run on @c mata::nfa::Nfa through an @c AlphabetPartition, unless they
 *  are symbol-blind; operations reading symbol values, and the local structural ones, work on the intervals directly.
 */

#include "concatenation-internal.hh"
#include "mata/alphabet.hh"
#include "mata/core/tarjan.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/assert.hh"

#include "subset-construction.hh"

#include <algorithm>
#include <cstdint>
#include <deque>
#include <fstream>
#include <limits>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

using namespace mata::nfaintv;
using mata::BoolVector;
using mata::nfa::Nfa;
using mata::nfaintv::internal::normalized;

namespace {

const std::vector<Symbol> EPSILONS{EPSILON};

/// The alphabet an operation works with: @p alphabet, or the intervals used by @p aut when it is empty.
std::vector<Interval> intervals_to_work_with(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return aut.get_used_intervals(); }
	return normalized({alphabet.begin(), alphabet.end()});
}

/// Marks a state that is in no epsilon component.
constexpr uint32_t NO_COMPONENT{std::numeric_limits<uint32_t>::max()};

/// The strongly connected components of the epsilon graph over the states with a transition over the epsilon.
struct EpsilonComponents {
	std::vector<State> members{}; ///< States grouped by component.
	std::vector<size_t> ends{}; ///< End of each component in @c members.
	std::vector<uint32_t> component_of{}; ///< Component of each state with an epsilon transition, else NO_COMPONENT.

	size_t size() const { return ends.size(); }
	std::span<const State> members_of(const size_t component) const {
		const size_t begin{component == 0 ? 0 : ends[component - 1]};
		return {members.data() + begin, ends[component] - begin};
	}
};

/// The epsilon components by iterative Tarjan's algorithm, as in @c mata::nfa: a component comes after every
///  component it reaches.
EpsilonComponents find_epsilon_components(const Delta& delta, const Symbol epsilon) {
	constexpr uint32_t unvisited{std::numeric_limits<uint32_t>::max()};
	const size_t num_of_states{delta.num_of_states()};
	std::vector<const Targets*> epsilon_targets(num_of_states, nullptr);
	for (State state{0}; state < num_of_states; ++state) { epsilon_targets[state] = delta[state].find(epsilon); }

	EpsilonComponents components;
	components.component_of.assign(num_of_states, NO_COMPONENT);
	std::vector<uint32_t> index(num_of_states, unvisited);
	std::vector<uint32_t> low(num_of_states, 0);
	std::vector<State> stack;
	struct Frame {
		State state;
		size_t next_target;
	};
	std::vector<Frame> frames;
	uint32_t next_index{0};
	const auto visit{[&](const State state) {
		index[state] = next_index;
		low[state] = next_index;
		++next_index;
		stack.push_back(state);
		frames.push_back({.state = state, .next_target = 0});
	}};

	for (State root{0}; root < num_of_states; ++root) {
		if (epsilon_targets[root] == nullptr || index[root] != unvisited) { continue; }
		visit(root);
		while (!frames.empty()) {
			Frame& frame{frames.back()};
			const Targets& targets{*epsilon_targets[frame.state]};
			if (frame.next_target < targets.size()) {
				const State target{targets[frame.next_target]};
				++frame.next_target;
				if (target >= num_of_states || epsilon_targets[target] == nullptr) { continue; }
				if (index[target] == unvisited) {
					visit(target);
				} else if (components.component_of[target] == NO_COMPONENT) {
					low[frame.state] = std::min(low[frame.state], index[target]);
				}
				continue;
			}
			const State state{frame.state};
			frames.pop_back();
			if (!frames.empty()) { low[frames.back().state] = std::min(low[frames.back().state], low[state]); }
			if (low[state] != index[state]) { continue; }
			const auto component{static_cast<uint32_t>(components.size())};
			State member{};
			do {
				member = stack.back();
				stack.pop_back();
				components.component_of[member] = component;
				components.members.push_back(member);
			} while (member != state);
			components.ends.push_back(components.members.size());
		}
	}
	return components;
}

/// Adds the transitions of @p post except those over @p epsilon to @p builder.
void add_without(IntervalPostBuilder& builder, const IntervalPost& post, const Symbol epsilon) {
	for (const auto& entry : post) {
		if (!entry.interval().contains(epsilon)) {
			builder.add(entry.interval(), entry.targets);
			continue;
		}
		if (entry.lo < epsilon) { builder.add({entry.lo, epsilon - 1}, entry.targets); }
		if (epsilon < entry.hi) { builder.add({epsilon + 1, entry.hi}, entry.targets); }
	}
}

std::optional<Word> to_word(const AlphabetPartition& partition, const std::optional<Word>& word) {
	if (!word.has_value()) { return std::nullopt; }
	return partition.to_word(*word);
}

/// Extends @p states, in place, by the states reachable from them over transitions containing any of @p epsilons.
void close_over_epsilons(
	const Delta& delta,
	const std::span<const Symbol> epsilons,
	std::vector<State>& states,
	mata::PostWorkspace& workspace
) {
	if (epsilons.empty()) { return; }
	size_t domain{delta.num_of_states()};
	for (const State state : states) { domain = std::max(domain, size_t{state} + 1); }
	// Used as a dense array of flags here, not as the hash table of mata::nfa::Delta.
	std::vector<State>& visited{workspace.visited};
	visited.assign(domain, 0);
	std::vector<State>& worklist{workspace.worklist};
	worklist.clear();
	for (const State state : states) {
		if (visited[state] == 0) {
			visited[state] = 1;
			worklist.push_back(state);
		}
	}
	while (!worklist.empty()) {
		const IntervalPost& post{delta[worklist.back()]};
		worklist.pop_back();
		for (const Symbol epsilon : epsilons) {
			const Targets* const targets{post.find(epsilon)};
			if (targets == nullptr) { continue; }
			for (const State target : *targets) {
				if (visited[target] == 0) {
					visited[target] = 1;
					states.push_back(target);
					worklist.push_back(target);
				}
			}
		}
	}
}

/// The post mapping each symbol to the union of its targets in @p posts.
IntervalPost unite_posts(const std::span<const IntervalPost* const> posts) {
	std::vector<Symbol> cuts;
	for (const IntervalPost* const post : posts) {
		for (const auto& entry : post->entries()) {
			cuts.push_back(entry.lo);
			if (entry.hi < EPSILON) { cuts.push_back(entry.hi + 1); }
		}
	}
	std::ranges::sort(cuts);
	cuts.erase(std::ranges::unique(cuts).begin(), cuts.end());
	// Every cut is an entry boundary, so each piece between two cuts lies inside or outside each entry.
	std::vector<size_t> positions(posts.size(), 0);
	IntervalPost result;
	Targets targets;
	for (size_t cut{0}; cut < cuts.size(); ++cut) {
		const Symbol lo{cuts[cut]};
		const Symbol hi{cut + 1 < cuts.size() ? cuts[cut + 1] - 1 : EPSILON};
		targets.clear();
		for (size_t post{0}; post < posts.size(); ++post) {
			const auto entries{posts[post]->entries()};
			size_t& position{positions[post]};
			while (position < entries.size() && entries[position].hi < lo) { ++position; }
			if (position < entries.size() && entries[position].lo <= lo) {
				targets.insert(entries[position].targets.span());
			}
		}
		if (!targets.empty()) { result.append({lo, hi}, targets); }
	}
	return result;
}

/// @p interval as a valid transition label.
void check_interval(const Interval interval) {
	if (interval.lo > interval.hi) { throw std::invalid_argument("NfaIntv: an interval with lo > hi"); }
	if (interval.hi == EPSILON && !interval.is_epsilon()) {
		throw std::invalid_argument("NfaIntv: an interval joins ordinary symbols and EPSILON");
	}
}

// The regex syntax of mata::nfa::Nfa::print_to_regex(), see src/nfa/regex-writer.cc.
constexpr Symbol MAX_CHAR{0x10'FF'FF};
constexpr Symbol MIN_SURROGATE{0xD8'00};
constexpr Symbol MAX_SURROGATE{0xDF'FF};
constexpr Symbol SURROGATES{MAX_SURROGATE - MIN_SURROGATE + 1};
/// The first placeholder character standing for an elementary interval. Above 0xFF, so the writer prints every
///  placeholder as '\x{...}'.
constexpr Symbol FIRST_PLACEHOLDER{0x1'00};
constexpr size_t NUM_OF_PLACEHOLDERS{MAX_CHAR + 1 - FIRST_PLACEHOLDER - SURROGATES};

/// The placeholder of the elementary interval @p number: increasing in @p number and never a surrogate.
Symbol placeholder(const Symbol number) {
	const Symbol character{FIRST_PLACEHOLDER + number};
	return character < MIN_SURROGATE ? character : character + SURROGATES;
}

Symbol number_of_placeholder(const Symbol character) {
	return (character > MAX_SURROGATE ? character - SURROGATES : character) - FIRST_PLACEHOLDER;
}

/// Throws unless every symbol of @p range is a Unicode scalar value.
void check_unicode(const Interval range) {
	if (range.lo <= MAX_SURROGATE && range.hi >= MIN_SURROGATE) {
		throw std::invalid_argument(
			"print_to_regex: symbol " + std::to_string(std::max(range.lo, MIN_SURROGATE)) +
			" is not a Unicode scalar value"
		);
	}
	if (range.hi > MAX_CHAR) {
		throw std::invalid_argument(
			"print_to_regex: symbol " + std::to_string(std::max(range.lo, MAX_CHAR + 1)) +
			" is not a Unicode scalar value"
		);
	}
}

/// Appends @p character as the regex writer does, inside (@p in_class) or outside of a character class.
void append_char(std::string& text, const Symbol character, const bool in_class) {
	constexpr std::string_view hex_digits{"0123456789ABCDEF"};
	switch (character) {
		case '\t':
			text += "\\t";
			return;
		case '\n':
			text += "\\n";
			return;
		case '\v':
			text += "\\v";
			return;
		case '\f':
			text += "\\f";
			return;
		case '\r':
			text += "\\r";
			return;
		default:
			break;
	}
	if (character > 0xFF) {
		text += "\\x{";
		bool leading{true};
		for (int shift{20}; shift >= 0; shift -= 4) {
			const Symbol digit{(character >> shift) & 0xFU};
			leading = leading && digit == 0;
			if (!leading) { text += hex_digits[digit]; }
		}
		text += '}';
	} else if (character < 0x20 || character >= 0x7F) {
		text += "\\x";
		text += hex_digits[character >> 4U];
		text += hex_digits[character & 0xFU];
	} else {
		const std::string_view reserved{in_class ? R"(\]^-[)" : R"(\.[](){}*+?|^$)"};
		const auto ascii{static_cast<char>(character)};
		if (reserved.contains(ascii)) { text += '\\'; }
		text += ascii;
	}
}

/// Appends the character class of the sorted, disjoint and non-touching @p ranges; one symbol needs no brackets.
void append_class(std::string& text, const std::span<const Interval> ranges) {
	for (const Interval range : ranges) { check_unicode(range); }
	if (ranges.size() == 1 && ranges.front().lo == ranges.front().hi) {
		append_char(text, ranges.front().lo, false);
		return;
	}
	text += '[';
	for (const Interval range : ranges) {
		append_char(text, range.lo, true);
		if (range.hi == range.lo) { continue; }
		if (range.hi > range.lo + 1) { text += '-'; }
		append_char(text, range.hi, true);
	}
	text += ']';
}

/// @p regex over placeholders with every placeholder replaced by its elementary interval of @p partition.
std::string replace_placeholders(const std::string_view regex, const AlphabetPartition& partition) {
	std::string result;
	result.reserve(regex.size());
	size_t pos{0};
	// Every character of the regex is a placeholder, written '\x{...}'.
	const auto read_interval = [&]() -> Interval {
		if (regex.substr(pos, 3) != "\\x{") { throw std::logic_error("print_to_regex: unexpected regex syntax"); }
		pos += 3;
		Symbol character{0};
		for (; pos < regex.size() && regex[pos] != '}'; ++pos) {
			const char digit{regex[pos]};
			character = character * 16 + static_cast<Symbol>(digit <= '9' ? digit - '0' : digit - 'A' + 10);
		}
		++pos;
		return partition.interval(number_of_placeholder(character));
	};
	std::vector<Interval> ranges;
	while (pos < regex.size()) {
		if (regex[pos] == '\\') {
			const Interval interval{read_interval()};
			append_class(result, {&interval, 1});
		} else if (regex[pos] == '[') {
			++pos;
			ranges.clear();
			while (regex.at(pos) != ']') {
				Interval range{read_interval()};
				if (regex.at(pos) == '-') {
					++pos;
					range.hi = read_interval().hi;
				}
				// Consecutive placeholders written apart stand for touching intervals.
				if (!ranges.empty() && uint64_t{ranges.back().hi} + 1 == range.lo) {
					ranges.back().hi = range.hi;
				} else {
					ranges.push_back(range);
				}
			}
			++pos;
			append_class(result, ranges);
		} else {
			result += regex[pos];
			++pos;
		}
	}
	return result;
}

} // namespace

State NfaIntv::insert_word(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());
	const size_t word_len{word.size()};
	if (word_len == 1) {
		delta.add(source, Interval{word[0]}, target);
		return target;
	}
	State prev_state{add_state()};
	delta.add(source, Interval{word[0]}, prev_state);
	for (size_t idx{1}; idx < word_len - 1; ++idx) {
		const State inner_state{add_state()};
		delta.add(prev_state, Interval{word[idx]}, inner_state);
		prev_state = inner_state;
	}
	delta.add(prev_state, Interval{word[word_len - 1]}, target);
	return target;
}

State NfaIntv::insert_word(const State source, const Word& word) { return insert_word(source, word, add_state()); }

NfaIntv& NfaIntv::unify_initial(const bool force_new_state) & {
	if (!force_new_state && initial.size() <= 1) { return *this; }
	const bool unified_state_is_final{initial.intersects_with(final)};
	const State new_initial{add_state()};
	std::vector<const IntervalPost*> posts;
	posts.reserve(initial.size());
	for (const State state : initial) { posts.push_back(&delta[state]); }
	IntervalPost merged{unite_posts(posts)};
	delta.mutable_post(new_initial) = std::move(merged);
	if (unified_state_is_final) { final.insert(new_initial); }
	initial.clear();
	initial.insert(new_initial);
	return *this;
}

NfaIntv& NfaIntv::unify_final(const bool force_new_state) & {
	if (!force_new_state && final.size() <= 1) { return *this; }
	const bool unified_state_is_initial{initial.intersects_with(final)};
	const State new_final{add_state()};
	const auto leads_to_final = [this](const IntervalPost::Entry& entry) {
		return std::ranges::any_of(entry.targets, [this](const State target) { return final.contains(target); });
	};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		const IntervalPost& source_post{delta[source]};
		if (std::ranges::none_of(source_post, leads_to_final)) { continue; }
		IntervalPost redirected;
		redirected.reserve(source_post.size());
		for (const auto& entry : source_post) {
			Targets targets{entry.targets};
			// The new state is above every state, so the targets stay sorted.
			if (leads_to_final(entry)) { targets.push_back(new_final); }
			redirected.append(entry.interval(), std::move(targets));
		}
		delta.mutable_post(source) = std::move(redirected);
	}
	if (unified_state_is_initial) { initial.insert(new_final); }
	final.clear();
	final.insert(new_final);
	return *this;
}

NfaIntv NfaIntv::decode_utf8() const {
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) {
			if (!entry.interval().is_epsilon() && entry.hi > 0xFF) {
				throw std::invalid_argument("decode_utf8: symbol " + std::to_string(entry.hi) + " is not a byte");
			}
		}
	}
	// Every interval holds at most 256 symbols, so the expansion is bounded.
	return from_nfa(to_nfa().decode_utf8());
}

StateSet NfaIntv::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	PostWorkspace workspace{};
	return mk_epsilon_closure(source_states, epsilons, workspace);
}

StateSet NfaIntv::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
) const {
	std::vector<State> closure{source_states.begin(), source_states.end()};
	close_over_epsilons(delta, epsilons, closure, workspace);
	return StateSet{std::move(closure)};
}

Run NfaIntv::get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const {
	Run result{.word = {}, .path = {state}};
	while (!final[state]) {
		const auto step{[&]() -> std::optional<std::pair<Symbol, State>> {
			for (const auto& entry : delta[state]) {
				for (const State target : entry.targets) {
					if (distances_to_final[target] < distances_to_final[state]) { return std::pair{entry.lo, target}; }
				}
			}
			return std::nullopt;
		}()};
		if (!step.has_value()) { break; }
		result.word.push_back(step->first);
		result.path.push_back(step->second);
		state = step->second;
	}
	return result;
}

void NfaIntv::remove_epsilon(const Symbol epsilon) {
	// As mata::nfa::Nfa::remove_epsilon(): all states of an epsilon component have the same closure, whose post unites
	//  the posts of its members and the closure posts of the components it reaches, which are written before it.
	const EpsilonComponents components{find_epsilon_components(delta, epsilon)};
	BoolVector is_final(components.size(), false);
	std::vector<uint32_t> merged_into(delta.num_of_states(), NO_COMPONENT);
	IntervalPostBuilder builder;
	for (size_t component{0}; component < components.size(); ++component) {
		const auto marker{static_cast<uint32_t>(component)};
		const std::span<const State> members{components.members_of(component)};
		bool closure_is_final{false};
		for (const State member : members) {
			closure_is_final = closure_is_final || final.contains(member);
			const IntervalPost& post{delta[member]};
			add_without(builder, post, epsilon);
			for (const State target : *post.find(epsilon)) {
				if (target >= components.component_of.size()) {
					// The target has no post, but its finality is part of the closure.
					closure_is_final = closure_is_final || final.contains(target);
					continue;
				}
				const uint32_t target_component{components.component_of[target]};
				if (target_component == marker) { continue; }
				// A component is marked by its first member, which already holds the closure post.
				const bool in_component{target_component != NO_COMPONENT};
				const State marked{in_component ? components.members_of(target_component).front() : target};
				if (merged_into[marked] == marker) { continue; }
				merged_into[marked] = marker;
				builder.add(delta[marked]);
				closure_is_final =
					closure_is_final || (in_component ? is_final[target_component] != 0 : final.contains(target));
			}
		}
		is_final[component] = closure_is_final;
		IntervalPost closure{builder.build()};
		for (const State member : members.first(members.size() - 1)) { delta.mutable_post(member) = closure; }
		delta.mutable_post(members.back()) = std::move(closure);
	}
	for (State state{0}; state < components.component_of.size(); ++state) {
		if (const uint32_t component{components.component_of[state]};
			component != NO_COMPONENT && is_final[component] != 0) {
			final.insert(state);
		}
	}
	delta.shrink_to_used();
}

NfaIntv& NfaIntv::concatenate(const NfaIntv& aut) & {
	const size_t n{num_of_states()};
	const size_t aut_n{aut.num_of_states()};
	mata::check_num_of_states(n + aut_n);
	delta.append_shifted(aut.delta, static_cast<State>(n));
	// `aut` may be `*this`: its initial and final states are only read until the final states are replaced.
	final = internal::connect_concatenation(delta, final, aut.initial, aut.final, static_cast<State>(n), n + aut_n);
	return *this;
}

NfaIntv& NfaIntv::concatenate(NfaIntv&& aut) & {
	if (this == &aut) {
		const NfaIntv snapshot{aut};
		return concatenate(snapshot);
	}
	const size_t n{num_of_states()};
	const size_t aut_n{aut.num_of_states()};
	mata::check_num_of_states(n + aut_n);
	delta.append_shifted(std::move(aut.delta), static_cast<State>(n));
	final = internal::connect_concatenation(delta, final, aut.initial, aut.final, static_cast<State>(n), n + aut_n);
	aut = NfaIntv{};
	return *this;
}

NfaIntv& NfaIntv::unite_nondet_with(const NfaIntv& nfa) & {
	if (this == &nfa) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = nfa;
		return *this;
	}
	if (nfa.final.empty() || nfa.initial.empty()) { return *this; }

	const size_t num_of_states_this{num_of_states()};
	mata::check_num_of_states(num_of_states_this + nfa.num_of_states());
	const auto offset{static_cast<State>(num_of_states_this)};
	delta.allocate(num_of_states_this + nfa.delta.num_of_states());
	for (State source{0}; source < nfa.delta.num_of_states(); ++source) {
		IntervalPost& shifted_post{delta.mutable_post(offset + source)};
		for (const auto& entry : nfa.delta[source]) {
			Targets targets;
			targets.reserve(entry.targets.size());
			for (const State target : entry.targets) { targets.push_back(offset + target); }
			shifted_post.append(entry.interval(), std::move(targets));
		}
	}
	for (const State state : nfa.final) { final.insert(offset + state); }
	for (const State state : nfa.initial) { initial.insert(offset + state); }
	return *this;
}

NfaIntv& NfaIntv::unite_nondet_with(NfaIntv&& nfa) & {
	if (this == &nfa) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = std::move(nfa);
	} else {
		unite_nondet_with(std::as_const(nfa));
	}
	nfa.clear();
	return *this;
}

NfaIntv NfaIntv::get_one_letter_aut(const Symbol abstract_symbol) const {
	return get_one_letter_aut(Interval{abstract_symbol});
}

NfaIntv NfaIntv::get_one_letter_aut(const Interval abstract_interval) const {
	check_interval(abstract_interval);
	NfaIntv digraph{num_of_states(), initial, final};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		Targets targets;
		for (const auto& entry : delta[source]) { targets.insert(entry.targets.span()); }
		if (!targets.empty()) { digraph.delta.mutable_post(source).append(abstract_interval, std::move(targets)); }
	}
	return digraph;
}

void NfaIntv::get_one_letter_aut(NfaIntv& result) const { result = get_one_letter_aut(); }

std::string
	NfaIntv::print_to_dot(const bool decode_ascii_chars, const bool use_intervals, const int max_label_length) const {
	std::stringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
	return output.str();
}

void NfaIntv::print_to_dot(
	std::ostream& output, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	const auto translate = [&](const Symbol symbol) -> std::string {
		if (symbol == EPSILON) { return "<eps>"; }
		if (!decode_ascii_chars) { return std::to_string(symbol); }
		// Translate only printable ASCII characters.
		if (symbol < 33 || symbol >= 127) { return "<" + std::to_string(symbol) + ">"; }
		switch (symbol) {
			case '"':
				return "\\\"";
			case '\\':
				return "\\\\";
			default:
				// NOLINTNEXTLINE(modernize-return-braced-init-list)
				return std::string(1, static_cast<char>(symbol));
		}
	};
	const auto label_of = [&](const std::span<const Interval> intervals) {
		std::string label;
		for (const Interval interval : intervals) {
			if (interval.lo == interval.hi) {
				label += translate(interval.lo) + ",";
			} else if (use_intervals && interval.size() == 2) {
				label += translate(interval.lo) + "," + translate(interval.hi) + ",";
			} else {
				label += "[" + translate(interval.lo) + "-" + translate(interval.hi) + "],";
			}
		}
		label.pop_back(); // Remove the last comma.
		return label;
	};

	BoolVector is_state_drawn(num_of_states(), false);
	output << "digraph finiteAutomaton {\n" << "node [shape=circle];\n";
	for (const State final_state : final) {
		is_state_drawn[final_state] = true;
		output << final_state << " [shape=doublecircle];\n";
	}

	// (target, interval) pairs of the current source, sorted so that edges print in ascending target order.
	std::vector<std::pair<State, Interval>> target_intervals{};
	std::vector<Interval> intervals{};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		target_intervals.clear();
		for (const auto& entry : delta[source]) {
			is_state_drawn[source] = true;
			for (const State target : entry.targets) {
				is_state_drawn[target] = true;
				target_intervals.emplace_back(target, entry.interval());
			}
		}
		std::ranges::sort(target_intervals);
		for (auto move_it{target_intervals.begin()}; move_it != target_intervals.end();) {
			// One edge per target, over the maximal intervals leading to it.
			const State target{move_it->first};
			intervals.clear();
			for (; move_it != target_intervals.end() && move_it->first == target; ++move_it) {
				const Interval interval{move_it->second};
				if (!intervals.empty() && !interval.is_epsilon() && uint64_t{intervals.back().hi} + 1 == interval.lo) {
					intervals.back().hi = interval.hi;
				} else {
					intervals.push_back(interval);
				}
			}
			if (max_label_length == 0) {
				output << source << " -> " << target << ";\n";
				continue;
			}
			std::string label{label_of(intervals)};
			const std::string on_hover_label{
				mata::utils::replace_all(mata::utils::replace_all(label, "<", "&lt;"), ">", "&gt;")
			};
			if (max_label_length > 0 && label.length() > static_cast<size_t>(max_label_length)) {
				label.replace(static_cast<size_t>(max_label_length), std::string::npos, "...");
				output << source << " -> " << target << " [label=\"" << label << "\", tooltip=\"" << on_hover_label
					   << "\"];\n";
			} else {
				output << source << " -> " << target << " [label=\"" << label << "\"];\n";
			}
		}
	}

	for (State state{0}; state < is_state_drawn.size(); ++state) {
		if (is_state_drawn[state] == 0) { output << state << " [shape=circle];\n"; }
	}
	output << "node [shape=none, label=\"\"];\n";
	for (const State init_state : initial) { output << "i" << init_state << " -> " << init_state << ";\n"; }
	output << "}\n" << std::flush;
}

void NfaIntv::print_to_dot(
	const std::string& filename, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
}

std::string NfaIntv::print_to_regex(const nfa::RegexPrintMode mode) const {
	if (is_lang_empty()) { return Nfa{}.print_to_regex(mode); }
	// The regex writer of mata::nfa::Nfa runs on placeholder characters, one per elementary interval, which keep the
	//  order of the intervals; its character classes then map back to classes of intervals.
	const AlphabetPartition partition{{*this}};
	if (partition.size() - 1 > NUM_OF_PLACEHOLDERS) {
		throw std::invalid_argument("print_to_regex: too many distinct intervals");
	}
	Nfa placeholders{num_of_states()};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		auto& state_post{placeholders.delta.mutable_state_post(source)};
		for (const auto& entry : delta[source]) {
			const auto [first, last]{partition.numbers(entry.interval())};
			for (uint64_t number{first}; number <= last; ++number) {
				const auto symbol{static_cast<Symbol>(number)};
				state_post.push_back(nfa::SymbolPost{symbol == EPSILON ? EPSILON : placeholder(symbol), entry.targets});
			}
		}
	}
	for (const State state : initial) { placeholders.initial.insert(state); }
	for (const State state : final) { placeholders.final.insert(state); }
	return replace_placeholders(placeholders.print_to_regex(mode), partition);
}

void NfaIntv::print_to_regex(std::ostream& output, const nfa::RegexPrintMode mode) const {
	output << print_to_regex(mode);
	output.flush();
}

void NfaIntv::print_to_regex(const std::string& filename, const nfa::RegexPrintMode mode) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	output.exceptions(std::ios::failbit | std::ios::badbit);
	print_to_regex(output, mode);
	output.close();
}

StateSet NfaIntv::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	PostWorkspace workspace{};
	return post(states, symbol, epsilon_closure_opt, workspace);
}

StateSet NfaIntv::post(
	const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
) const {
	std::vector<State>& sources{workspace.sources};
	sources.assign(states.begin(), states.end());
	if (closes_before(epsilon_closure_opt)) { close_over_epsilons(delta, EPSILONS, sources, workspace); }
	std::vector<State> gathered;
	// As in mata::nfa::Nfa: a step over epsilon with a closure keeps the input states.
	if (symbol == EPSILON && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		gathered.assign(states.begin(), states.end());
	}
	for (const State source : sources) {
		if (const Targets* const targets{delta[source].find(symbol)}; targets != nullptr) {
			gathered.insert(gathered.end(), targets->begin(), targets->end());
		}
	}
	if (closes_after(epsilon_closure_opt)) { close_over_epsilons(delta, EPSILONS, gathered, workspace); }
	return StateSet{std::move(gathered)};
}

const Targets& NfaIntv::post(const State state, const Symbol symbol) const {
	static const Targets no_targets{};
	const Targets* const targets{delta[state].find(symbol)};
	return targets != nullptr ? *targets : no_targets;
}

bool NfaIntv::is_deterministic() const {
	if (initial.size() != 1) { return false; }
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) {
			if (entry.targets.size() != 1) { return false; }
		}
	}
	return true;
}

bool NfaIntv::is_minimal() const {
	if (!is_deterministic()) { return false; }
	const AlphabetPartition partition{{*this}};
	return partition.to_nfa(*this).is_minimal();
}

bool NfaIntv::is_complete(const std::span<const Interval> alphabet) const {
	// Joined where they touch, so every entry inside the alphabet lies inside one of its intervals.
	const std::vector<Interval> symbols{intervals_to_work_with(*this, alphabet)};
	uint64_t num_of_symbols{0};
	for (const Interval interval : symbols) { num_of_symbols += interval.size(); }
	// Breadth-first search over the reachable states, as mata::nfa::Nfa::is_complete(): a symbol outside the alphabet
	//  throws, which takes precedence over a missing symbol of the same state.
	std::vector<State> worklist(initial.begin(), initial.end());
	std::vector<char> visited(num_of_states(), 0);
	const auto visit{[&visited](const State state) {
		if (state >= visited.size()) { visited.resize(size_t{state} + 1, 0); }
		if (visited[state] != 0) { return false; }
		visited[state] = 1;
		return true;
	}};
	for (const State state : initial) { visit(state); }
	for (size_t head{0}; head < worklist.size(); ++head) {
		auto symbols_it{symbols.begin()};
		uint64_t covered{0};
		for (const auto& entry : delta[worklist[head]]) {
			while (symbols_it != symbols.end() && symbols_it->hi < entry.lo) { ++symbols_it; }
			if (symbols_it == symbols.end() || symbols_it->lo > entry.lo || symbols_it->hi < entry.hi) {
				throw std::runtime_error("is_complete: encountered a symbol that is not in the provided alphabet");
			}
			covered += entry.interval().size();
			for (const State target : entry.targets) {
				if (visit(target)) { worklist.push_back(target); }
			}
		}
		if (covered != num_of_symbols) { return false; }
	}
	return true;
}

bool NfaIntv::is_flat() const {
	bool flat{true};
	std::vector<size_t> scc_id(num_of_states(), 0);
	size_t current_id{0};
	const mata::internal::TarjanCallbacks callbacks{
		std::nullptr_t{}, std::nullptr_t{},
		[this, &flat, &scc_id,
		 &current_id](const std::span<const State> scc, const std::span<const State> remaining_stack) {
			(void) remaining_stack;
			++current_id;
			for (const State state : scc) { scc_id[state] = current_id; }
			for (const State state : scc) {
				// Every symbol of an interval is one transition of mata::nfa::Nfa.
				uint64_t transitions_in_scc{0};
				for (const auto& entry : delta[state]) {
					for (const State target : entry.targets) {
						if (scc_id[target] != current_id) { continue; }
						transitions_in_scc += entry.interval().size();
						if (transitions_in_scc > 1) {
							flat = false;
							return true;
						}
					}
				}
			}
			return false;
		},
		std::nullptr_t{}
	};
	mata::internal::tarjan_scc_discover(delta, num_of_states(), initial, callbacks);
	return flat;
}

std::vector<Interval> NfaIntv::get_used_intervals() const {
	std::vector<Interval> intervals;
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) { intervals.push_back(entry.interval()); }
	}
	return normalized(std::move(intervals));
}

StateSet NfaIntv::read_word(const Run& run, const bool use_epsilon) const {
	StateSet current_post(initial);
	PostWorkspace workspace{};
	if (use_epsilon) { current_post = post(current_post, EPSILON, EpsilonClosureOpt::Before, workspace); }
	const EpsilonClosureOpt epsilon_closure_opt{use_epsilon ? EpsilonClosureOpt::After : EpsilonClosureOpt::None};
	for (const Symbol symbol : run.word) {
		current_post = post(current_post, symbol, epsilon_closure_opt, workspace);
		if (current_post.empty()) { return current_post; }
	}
	return current_post;
}

std::optional<State> NfaIntv::read_word_det(const Run& run) const {
	if (initial.empty()) { return std::nullopt; }
	State current{*initial.begin()};
	for (const Symbol symbol : run.word) {
		const Targets& successors{post(current, symbol)};
		if (successors.empty()) { return std::nullopt; }
		current = successors.front();
	}
	return current;
}

bool NfaIntv::is_in_lang(const Run& run, const bool use_epsilon, const bool match_prefix) const {
	if (!match_prefix) { return final.intersects_with(read_word(run, use_epsilon)); }
	StateSet current_post(initial);
	PostWorkspace workspace{};
	if (use_epsilon) { current_post = post(current_post, EPSILON, EpsilonClosureOpt::Before, workspace); }
	const EpsilonClosureOpt epsilon_closure_opt{use_epsilon ? EpsilonClosureOpt::After : EpsilonClosureOpt::None};
	for (const Symbol symbol : run.word) {
		if (final.intersects_with(current_post)) { return true; }
		current_post = post(current_post, symbol, epsilon_closure_opt, workspace);
		if (current_post.empty()) { return false; }
	}
	return final.intersects_with(current_post);
}

std::pair<Run, bool> NfaIntv::get_word_for_path(const Run& run) const {
	if (run.path.empty()) { return {{}, true}; }
	Run result;
	for (size_t i{1}; i < run.path.size(); ++i) {
		const State target{run.path[i]};
		const IntervalPost& source_post{delta[run.path[i - 1]]};
		const auto entry{std::ranges::find_if(source_post, [target](const IntervalPost::Entry& e) {
			return e.targets.contains(target);
		})};
		if (entry == source_post.end()) { return {{}, false}; }
		result.word.push_back(entry->lo);
	}
	return {result, true};
}

namespace {
std::vector<Interval> to_intervals(const AlphabetPartition& partition, const Word& word) {
	std::vector<Interval> result;
	result.reserve(word.size());
	for (const Symbol number : word) { result.push_back(partition.interval(number)); }
	return result;
}
} // namespace

std::set<std::vector<Interval>> NfaIntv::get_words(const size_t max_length) const {
	const AlphabetPartition partition{{*this}};
	std::set<std::vector<Interval>> result;
	for (const Word& word : partition.to_nfa(*this).get_words(max_length)) {
		result.insert(to_intervals(partition, word));
	}
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<std::vector<Interval>> NfaIntv::get_words_lazy(const std::optional<size_t> max_length) const {
	const AlphabetPartition partition{{*this}};
	const Nfa numbered{partition.to_nfa(*this)};
	for (const Word& word : numbered.get_words_lazy(max_length)) { co_yield to_intervals(partition, word); }
}
MATA_GENERATOR_COROUTINE_END
#endif // MATA_HAS_GENERATOR_SUPPORT

std::optional<Word> NfaIntv::get_word(const std::optional<Symbol> first_epsilon) const {
	if (initial.empty() || final.empty()) { return std::nullopt; }
	if (initial.intersects_with(final)) { return Word{}; }

	// The depth-first search of mata::nfa::Nfa::get_word(). An entry stands for its symbols: when the search leaves
	//  its first symbol, the others have only searched targets. So a frame reads the lowest symbol of its entry.
	using Entry = IntervalPost::Entry;
	struct Frame {
		const Entry* entry;
		const Entry* entries_end;
		const State* target;
	};
	std::vector<Frame> worklist;
	std::vector<bool> searched(num_of_states(), false);
	bool final_found{false};
	for (const State initial_state : initial) {
		if (searched[initial_state]) { continue; }
		searched[initial_state] = true;
		const std::span<const Entry> initial_entries{delta[initial_state].entries()};
		const Entry* entry{initial_entries.data()};
		const Entry* const entries_end{entry + initial_entries.size()};
		while (worklist.empty() && entry != entries_end) {
			const State* target{entry->targets.begin()};
			do {
				if (searched[*target]) {
					++target;
				} else {
					worklist.push_back({entry, entries_end, target});
					break;
				}
			} while (target != entry->targets.end());
			if (target == entry->targets.end()) { ++entry; }
		}

		while (!worklist.empty()) {
			Frame& frame{worklist.back()};
			if (frame.entry == frame.entries_end) {
				worklist.pop_back();
				if (!worklist.empty()) { ++worklist.back().target; }
				continue;
			}
			if (frame.target == frame.entry->targets.end()) {
				++frame.entry;
				if (frame.entry != frame.entries_end) { frame.target = frame.entry->targets.begin(); }
				continue;
			}
			const State target{*frame.target};
			if (searched[target]) {
				++frame.target;
				continue;
			}
			if (final.contains(target)) {
				final_found = true;
				break;
			}
			searched[target] = true;
			const std::span<const Entry> entries{delta[target].entries()};
			if (entries.empty()) {
				++frame.target;
			} else {
				worklist.push_back({entries.data(), entries.data() + entries.size(), entries.front().targets.begin()});
			}
		}
		if (final_found) { break; }
	}

	if (!final_found) { return std::nullopt; }
	Word word;
	word.reserve(worklist.size());
	for (const Frame& frame : worklist) {
		if (!first_epsilon.has_value() || frame.entry->lo < *first_epsilon) { word.push_back(frame.entry->lo); }
	}
	return word;
}

std::optional<Word> NfaIntv::get_shortest_word(const std::optional<Symbol> first_epsilon) const {
	if (initial.empty() || final.empty()) { return std::nullopt; }

	// The 0-1 breadth-first search of mata::nfa::Nfa::get_shortest_word(). Of the symbols of an entry, only the first
	//  one below first_epsilon and the first one from it up can improve a distance.
	struct Predecessor {
		State prev;
		Symbol symbol;
	};
	const size_t num_of_states{this->num_of_states()};
	std::deque<State> worklist;
	std::vector<int> dist(num_of_states, -1);
	std::vector<bool> finalized(num_of_states, false);
	std::vector<Predecessor> pred(num_of_states);
	for (const State initial_state : initial) {
		dist[initial_state] = 0;
		pred[initial_state] = {.prev = initial_state, .symbol = 0};
		worklist.push_back(initial_state);
		if (final.contains(initial_state)) { return Word{}; }
	}

	while (!worklist.empty()) {
		const State state{worklist.front()};
		worklist.pop_front();
		if (finalized[state]) { continue; }
		finalized[state] = true;
		// Finalize rather than return on discovery: an epsilon path can still reach another final state for free.
		if (final.contains(state)) {
			Word word;
			for (State backtrack{state}; pred[backtrack].prev != backtrack; backtrack = pred[backtrack].prev) {
				const Symbol symbol{pred[backtrack].symbol};
				if (!first_epsilon.has_value() || symbol < *first_epsilon) { word.push_back(symbol); }
			}
			std::ranges::reverse(word);
			return word;
		}
		for (const auto& entry : delta[state]) {
			const auto relax{[&](const Symbol symbol, const bool is_epsilon) {
				const int next_dist{dist[state] + (is_epsilon ? 0 : 1)};
				for (const State target : entry.targets) {
					if (finalized[target] || (dist[target] != -1 && dist[target] <= next_dist)) { continue; }
					dist[target] = next_dist;
					pred[target] = {.prev = state, .symbol = symbol};
					if (is_epsilon) {
						worklist.push_front(target);
					} else {
						worklist.push_back(target);
					}
				}
			}};
			if (!first_epsilon.has_value() || entry.lo < *first_epsilon) { relax(entry.lo, false); }
			if (first_epsilon.has_value() && entry.hi >= *first_epsilon) {
				relax(std::max(entry.lo, *first_epsilon), true);
			}
		}
	}
	return std::nullopt;
}

bool NfaIntv::make_complete(const std::span<const Interval> alphabet, const std::optional<State> sink_state) {
	const std::vector<Interval> symbols{intervals_to_work_with(*this, alphabet)};
	if (symbols.empty()) { return false; }

	bool transition_added{false};
	const size_t num_of_states{this->num_of_states()};
	const State sink{sink_state.value_or(static_cast<State>(num_of_states))};
	const Targets sink_targets{sink};
	std::vector<Interval> gaps;
	IntervalPost completed;
	for (State state{0}; state < num_of_states; ++state) {
		// Read through the constant accessor: 'mutable_post()' allocates, and a complete state must not.
		const auto entries{delta[state].entries()};
		gaps.clear();
		size_t entry{0};
		for (const Interval interval : symbols) {
			uint64_t next{interval.lo}; // The lowest symbol of 'interval' not known to be covered.
			while (next <= interval.hi) {
				while (entry < entries.size() && entries[entry].hi < next) { ++entry; }
				if (entry < entries.size() && entries[entry].lo <= next) {
					next = uint64_t{entries[entry].hi} + 1;
					continue;
				}
				const uint64_t gap_end{
					entry < entries.size() ? std::min<uint64_t>(interval.hi, entries[entry].lo - 1) : interval.hi
				};
				gaps.emplace_back(static_cast<Symbol>(next), static_cast<Symbol>(gap_end));
				next = gap_end + 1;
			}
		}
		if (gaps.empty()) { continue; }
		transition_added = true;
		// Gaps and entries are disjoint and sorted: merge them by appending.
		completed.clear();
		completed.reserve(entries.size() + gaps.size());
		size_t gap{0};
		for (const auto& original : entries) {
			for (; gap < gaps.size() && gaps[gap].lo < original.lo; ++gap) {
				completed.append(gaps[gap], sink_targets);
			}
			completed.append(original.interval(), original.targets);
		}
		for (; gap < gaps.size(); ++gap) { completed.append(gaps[gap], sink_targets); }
		std::swap(delta.mutable_post(state), completed);
	}

	if (transition_added && num_of_states <= sink) {
		IntervalPost& sink_post{delta.mutable_post(sink)};
		for (const Interval interval : symbols) { sink_post.append(interval, sink_targets); }
	}
	return transition_added;
}

NfaIntv& NfaIntv::complement_deterministic(
	const std::span<const Interval> alphabet, const std::optional<State> sink_state
) & {
	const State sink{sink_state.value_or(static_cast<State>(num_of_states()))};
	if (initial.empty()) { initial.insert(sink); }
	make_complete(alphabet, sink);
	swap_final_nonfinal();
	return *this;
}
