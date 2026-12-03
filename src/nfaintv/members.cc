/** @file
 * @brief Interval NFAs: the member operations of @c mata::nfa::Nfa.
 *
 * Operations reading symbols as opaque labels run on @c mata::nfa::Nfa through an @c AlphabetPartition; operations
 *  reading symbol values, and the local structural ones, work on the intervals directly.
 */

#include "mata/alphabet.hh"
#include "mata/core/tarjan.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/assert.hh"

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

using namespace mata::nfaintv;
using mata::BoolVector;
using mata::EnumAlphabet;
using mata::nfa::Nfa;

namespace {

const std::vector<Symbol> EPSILONS{EPSILON};

/// @p intervals sorted, with overlapping and touching ones joined; @c [EPSILON, EPSILON] is never joined.
std::vector<Interval> normalized(std::vector<Interval> intervals) {
	for (const Interval interval : intervals) {
		if (interval.lo > interval.hi) { throw std::invalid_argument("NfaIntv: an interval with lo > hi"); }
		if (interval.hi == EPSILON && !interval.is_epsilon()) {
			throw std::invalid_argument("NfaIntv: an interval joins ordinary symbols and EPSILON");
		}
	}
	std::ranges::sort(intervals);
	size_t last{0};
	for (size_t i{1}; i < intervals.size(); ++i) {
		if (intervals[i].is_epsilon() == intervals[last].is_epsilon() &&
			intervals[i].lo <= uint64_t{intervals[last].hi} + 1) {
			intervals[last].hi = std::max(intervals[last].hi, intervals[i].hi);
		} else {
			intervals[++last] = intervals[i];
		}
	}
	if (!intervals.empty()) { intervals.resize(last + 1); }
	return intervals;
}

/// The alphabet an operation works with: @p alphabet, or the intervals used by @p aut when it is empty.
std::vector<Interval> intervals_to_work_with(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return aut.get_used_intervals(); }
	return normalized({alphabet.begin(), alphabet.end()});
}

/// The cut making every symbol at or above @p first_epsilon map to a number at or above the number of it.
std::vector<Interval> epsilon_cut(const std::optional<Symbol> first_epsilon) {
	if (!first_epsilon.has_value() || *first_epsilon >= EPSILON) { return {}; }
	return {Interval{*first_epsilon, EPSILON - 1}};
}

std::optional<Symbol> to_number(const AlphabetPartition& partition, const std::optional<Symbol> symbol) {
	if (!symbol.has_value()) { return std::nullopt; }
	return partition.number(*symbol);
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
	const Interval epsilon_interval{epsilon};
	const AlphabetPartition partition{{*this}, {&epsilon_interval, 1}};
	Nfa nfa{partition.to_nfa(*this)};
	nfa.remove_epsilon(partition.number(epsilon));
	*this = partition.from_nfa(nfa);
}

NfaIntv& NfaIntv::concatenate(const NfaIntv& aut) & {
	const AlphabetPartition partition{{*this, aut}};
	*this = partition.from_nfa(partition.to_nfa(*this).concatenate(partition.to_nfa(aut)));
	return *this;
}

NfaIntv& NfaIntv::concatenate(NfaIntv&& aut) & {
	concatenate(std::as_const(aut));
	if (&aut != this) { aut.clear(); }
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
	const std::vector<Interval> symbols{intervals_to_work_with(*this, alphabet)};
	const AlphabetPartition partition{{*this}, symbols};
	return partition.to_nfa(*this).is_complete(partition.to_symbols(symbols));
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

bool NfaIntv::is_universal(const std::span<const Interval> alphabet, Run* const cex, const ParameterMap& params) const {
	const std::vector<Interval> symbols{intervals_to_work_with(*this, alphabet)};
	const AlphabetPartition partition{{*this}, symbols};
	const EnumAlphabet numbers{partition.to_symbols(symbols)};
	const bool universal{partition.to_nfa(*this).is_universal(numbers, cex, params)};
	if (cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return universal;
}

bool NfaIntv::is_universal(const std::span<const Interval> alphabet, const ParameterMap& params) const {
	return is_universal(alphabet, nullptr, params);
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
	const std::vector<Interval> cut{epsilon_cut(first_epsilon)};
	const AlphabetPartition partition{{*this}, cut};
	return to_word(partition, partition.to_nfa(*this).get_word(to_number(partition, first_epsilon)));
}

std::optional<Word> NfaIntv::get_shortest_word(const std::optional<Symbol> first_epsilon) const {
	const std::vector<Interval> cut{epsilon_cut(first_epsilon)};
	const AlphabetPartition partition{{*this}, cut};
	return to_word(partition, partition.to_nfa(*this).get_shortest_word(to_number(partition, first_epsilon)));
}

std::optional<Word> NfaIntv::get_word_from_complement(const std::span<const Interval> alphabet) const {
	const std::vector<Interval> symbols{intervals_to_work_with(*this, alphabet)};
	const AlphabetPartition partition{{*this}, symbols};
	const EnumAlphabet numbers{partition.to_symbols(symbols)};
	return to_word(partition, partition.to_nfa(*this).get_word_from_complement(&numbers));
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
