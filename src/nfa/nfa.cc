/** @file
 * @brief Operations for NFA.
 */

#include <algorithm>
#include <fstream>
#include <iterator>
#include <list>
#include <optional>
#include <queue>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/core/tarjan.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/sparse-set.hh"
#include <mata/simlib/explicit_lts.hh>
#include <mata/utils/assert.hh>

#include "../mata-writer.hh"

using namespace mata::utils;
using namespace mata::nfa;
using mata::BoolVector;
using mata::Symbol;
using mata::Word;

using StateBoolArray = std::vector<bool>; ///< Bool array for states in the automaton.

const std::string mata::nfa::TYPE_NFA = "NFA";

void mata::throw_state_overflow() {
	throw std::overflow_error(
		"mata: state numbers have to stay below Limits::max_state (" + std::to_string(Limits::max_state) +
		"); rebuild Mata with MATA_STATE_BITS=64 for more states"
	);
}

Run Nfa::get_shortest_accepting_run_from_state(State state, const std::vector<State>& distances_to_final) const {
	Run result{.word = {}, .path = {state}};
	while (!final[state]) {
		for (auto [symbol, target] : delta[state].moves()) {
			if (distances_to_final[target] < distances_to_final[state]) {
				result.word.push_back(symbol);
				result.path.push_back(target);
				state = target;
				break;
			}
		}
	}
	return result;
}

Nfa mata::nfa::trim(
	const Nfa& nfa,
	StateRenaming* state_renaming,
	std::optional<std::reference_wrapper<const SparseSet<State>>> initial_states,
	std::optional<std::reference_wrapper<const SparseSet<State>>> final_states
) {
	if (!initial_states) { initial_states = nfa.initial; }
	if (!final_states) { final_states = nfa.final; }

	// Compute useful states using two reachability passes.
	// The result is a bool vector where true means the state is useful.
	const BoolVector useful_states{nfa.get_useful_states(initial_states, final_states)};
	// Build the result from the useful states directly instead of copying and trimming in place, which would copy
	//  every transition only to discard those of the useless states.
	Nfa nfa_trimmed{};
	nfa_trimmed.alphabet = nfa.alphabet;
	nfa_trimmed.attributes = nfa.attributes;

	const size_t useful_states_size{useful_states.size()};
	std::vector<State> renaming(useful_states_size);
	for (State new_state{0}, orig_state{0}; orig_state < useful_states_size; ++orig_state) {
		if (useful_states[orig_state]) {
			renaming[orig_state] = new_state;
			++new_state;
		}
	}

	nfa_trimmed.delta = defragment(nfa.delta, useful_states, renaming);

	nfa_trimmed.initial = initial_states.value_or(nfa.initial);
	nfa_trimmed.final = final_states.value_or(nfa.final);

	auto is_state_useful = [&](const State q) { return q < useful_states.size() && useful_states[q]; };
	nfa_trimmed.initial.filter(is_state_useful);
	nfa_trimmed.final.filter(is_state_useful);
	auto rename_state = [&](const State q) { return renaming[q]; };
	nfa_trimmed.initial.rename(rename_state);
	nfa_trimmed.final.rename(rename_state);
	nfa_trimmed.initial.truncate();
	nfa_trimmed.final.truncate();
	if (state_renaming != nullptr) {
		state_renaming->clear();
		state_renaming->reserve(useful_states_size);
		for (State q{0}; q < useful_states_size; ++q) {
			if (useful_states[q]) { (*state_renaming)[q] = renaming[q]; }
		}
	}
	return nfa_trimmed;
}

bool Nfa::is_flat() const {
	bool flat = true;
	// Stamp the states of the current SCC instead of searching every SymbolPost for every member of the SCC, which
	//  is quadratic in the size of the SCC and never exits early on a flat automaton.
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
				size_t targets_in_scc{0};
				for (const SymbolPost& symbol_post : this->delta[state]) {
					for (const State target : symbol_post.targets) {
						// As before, every in-SCC (symbol, target) pair counts, so parallel edges are not flat either.
						if (scc_id[target] == current_id && ++targets_in_scc > 1) {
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
	mata::internal::tarjan_scc_discover(this->delta, this->num_of_states(), this->initial, callbacks);
	return flat;
}

std::string Nfa::print_to_dot(
	const bool decode_ascii_chars, const bool use_intervals, const int max_label_length, const Alphabet* alphabet
) const {
	std::stringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
	return output.str();
}

void Nfa::print_to_dot(
	std::ostream& output,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	auto to_ascii = [&](const Symbol symbol) -> std::string {
		// Translate only printable ASCII characters.
		if (symbol < 33 || symbol >= 127) { return "<" + std::to_string(symbol) + ">"; }
		switch (symbol) {
			case '"':
				return "\\\"";
			case '\\':
				return "\\\\";
			default:
				// Not a braced initializer list: '{1, c}' would build the two-character string "\x01c".
				// NOLINTNEXTLINE(modernize-return-braced-init-list)
				return std::string(1, static_cast<char>(symbol));
		}
	};

	std::unordered_map<Symbol, std::string> symbol_names{};
	auto translate_symbol = [&](const Symbol symbol) -> std::string {
		switch (symbol) {
			case EPSILON:
				return "<eps>";
			default:
				break;
		}
		if (decode_ascii_chars) { return to_ascii(symbol); }
		const Alphabet* const used_alphabet{alphabet != nullptr ? alphabet : this->alphabet.get()};
		if (used_alphabet != nullptr) {
			// Reverse lookups may scan the whole alphabet; translate each symbol once.
			if (const auto it{symbol_names.find(symbol)}; it != symbol_names.end()) { return it->second; }
			return symbol_names.emplace(symbol, used_alphabet->reverse_translate_symbol(symbol)).first->second;
		}
		return std::to_string(symbol);
	};

	auto vec_of_symbols_to_string = [&](const std::vector<Symbol>& symbols) {
		std::string result;
		for (const Symbol& symbol : symbols) { result += translate_symbol(symbol) + ","; }
		result.pop_back(); // Remove last comma
		return result;
	};

	auto vec_of_symbols_to_string_with_intervals = [&](const std::vector<Symbol>& symbols) {
		std::string result;

		const auto intervals{[&]() {
			std::vector<std::pair<Symbol, Symbol>> intervals_val;
			auto symbols_it = symbols.begin();
			std::pair<Symbol, Symbol> interval{*symbols_it, *symbols_it};
			++symbols_it;
			for (; symbols_it != symbols.end(); ++symbols_it) {
				if (*symbols_it == interval.second + 1) {
					interval.second = *symbols_it;
				} else {
					intervals_val.push_back(interval);
					interval = {*symbols_it, *symbols_it};
				}
			}
			intervals_val.push_back(interval);
			return intervals_val;
		}()};

		for (const auto& [symbol_from, symbol_to] : intervals) {
			if (const size_t interval_size{symbol_to - symbol_from + 1}; interval_size == 1) {
				result += translate_symbol(symbol_from) + ",";
			} else if (interval_size == 2) {
				result += translate_symbol(symbol_from) + "," + translate_symbol(symbol_to) + ",";
			} else {
				result += "[" + translate_symbol(symbol_from) + "-" + translate_symbol(symbol_to) + "],";
			}
		}

		result.pop_back(); // Remove last comma
		return result;
	};

	BoolVector is_state_drawn(num_of_states(), false);
	output << "digraph finiteAutomaton {\n" << "node [shape=circle];\n";

	// Double circle for final states
	for (const State final_state : final) {
		is_state_drawn[final_state] = true;
		output << final_state << " [shape=doublecircle];\n";
	}

	// Print transitions
	const size_t delta_size = delta.num_of_states();
	// (target, symbol) moves of the current source, sorted so that its edges print in ascending target order whatever
	// was printed before; a reused hash map instead iterates in bucket order. Both buffers are reused across sources.
	std::vector<std::pair<State, Symbol>> target_symbols{};
	std::vector<Symbol> symbols{};
	for (State source = 0; source != delta_size; ++source) {
		target_symbols.clear();
		for (const SymbolPost& move : delta[source]) {
			is_state_drawn[source] = true;
			for (const State target : move.targets) {
				is_state_drawn[target] = true;
				target_symbols.emplace_back(target, move.symbol);
			}
		}
		std::sort(target_symbols.begin(), target_symbols.end());
		for (auto move_it{target_symbols.begin()}; move_it != target_symbols.end();) {
			// One edge per target, over the sorted symbols leading to it.
			const State target{move_it->first};
			symbols.clear();
			for (; move_it != target_symbols.end() && move_it->first == target; ++move_it) {
				if (symbols.empty() || symbols.back() != move_it->second) { symbols.push_back(move_it->second); }
			}
			if (max_label_length == 0) {
				output << source << " -> " << target << ";\n";
				continue;
			}

			std::string label =
				(use_intervals) ? vec_of_symbols_to_string_with_intervals(symbols) : vec_of_symbols_to_string(symbols);
			const std::string on_hover_label = utils::replace_all(utils::replace_all(label, "<", "&lt;"), ">", "&gt;");
			bool is_shortened = false;
			if (max_label_length > 0 && label.length() > static_cast<size_t>(max_label_length)) {
				label.replace(static_cast<size_t>(max_label_length), std::string::npos, "...");
				is_shortened = true;
			}

			if (is_shortened) {
				output << source << " -> " << target << " [label=\"" << label << "\", tooltip=\"" << on_hover_label
					   << "\"];\n";
			} else {
				output << source << " -> " << target << " [label=\"" << label << "\"];\n";
			}
		}
	}

	// Circle for isolated states with no transitions
	for (State state{0}; state < is_state_drawn.size(); ++state) {
		if (!is_state_drawn[state]) { output << state << " [shape=circle];\n"; }
	}

	// Arrow for initial states
	output << "node [shape=none, label=\"\"];\n";
	for (const State init_state : initial) { output << "i" << init_state << " -> " << init_state << ";\n"; }

	// Lines end with '\n', not std::endl: flushing per line costs one write() per line. Flush once so the caller's
	//  stream holds the whole automaton when this returns.
	output << "}\n" << std::flush;
}

void Nfa::print_to_dot(
	const std::string& filename,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
}

namespace {
/// Writes @p nfa as @c Nfa::print_to_mata() prints it.
void write_mata(const Nfa& nfa, const mata::Alphabet* alphabet, mata::parser::MataWriter& writer) {
	writer << "@NFA-explicit\n" << "%Alphabet-auto\n";
	// TODO should be this, but we cannot parse %Alphabet-numbers yet
	//<< "%Alphabet-numbers\n";

	if (!nfa.initial.empty()) {
		writer << "%Initial";
		for (const State init_state : nfa.initial) { writer << " q" << init_state; }
		writer.end_line();
	}

	if (!nfa.final.empty()) {
		writer << "%Final";
		for (const State final_state : nfa.final) { writer << " q" << final_state; }
		writer.end_line();
	}

	const mata::Alphabet* const used_alphabet{alphabet != nullptr ? alphabet : nfa.alphabet.get()};
	// Reverse lookups may scan the whole alphabet; translate each symbol once.
	std::unordered_map<Symbol, std::string> symbol_names{};
	for (const Transition& trans : nfa.delta.transitions()) {
		writer << "q" << trans.source << " ";
		// EPSILON is not a member of any alphabet; print the name the parser maps back.
		if (trans.symbol == EPSILON) {
			writer << mata::EPSILON_NAME;
		} else if (used_alphabet != nullptr) {
			auto it{symbol_names.find(trans.symbol)};
			if (it == symbol_names.end()) {
				it =
					symbol_names
						.emplace(
							trans.symbol, mata::quote_symbol_name(used_alphabet->reverse_translate_symbol(trans.symbol))
						)
						.first;
			}
			writer << it->second;
		} else {
			writer << trans.symbol;
		}
		writer << " q" << trans.target;
		writer.end_line();
	}
}
} // namespace

std::string Nfa::print_to_mata(const Alphabet* alphabet) const {
	parser::MataWriter writer;
	write_mata(*this, alphabet, writer);
	return writer.take();
}

void Nfa::print_to_mata(std::ostream& output, const Alphabet* alphabet) const {
	parser::MataWriter writer{output};
	write_mata(*this, alphabet, writer);
	writer.flush();
}

void Nfa::print_to_mata(const std::string& filename, const Alphabet* alphabet) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_mata(output, alphabet);
}

Nfa Nfa::get_one_letter_aut(const Symbol abstract_symbol) const {
	Nfa digraph{num_of_states(), initial, final};
	// One symbol post per state, with the targets of all its symbol posts united at once: adding the transitions one
	//  by one inserts targets of later symbols into the middle of the post.
	std::vector<State> targets{};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		utils::unite_sorted(delta[source], targets, &SymbolPost::targets);
		if (targets.empty()) { continue; }
		digraph.delta.mutable_state_post(source).push_back(
			SymbolPost{abstract_symbol, std::span<const State>{targets}}
		);
	}
	return digraph;
}

void Nfa::get_one_letter_aut(Nfa& result) const { result = get_one_letter_aut(); }

namespace {
/// The epsilon list of @c Nfa::post(), built once rather than allocated by every call.
const std::vector<Symbol>& default_epsilons() {
	static const std::vector<Symbol> epsilons{EPSILON};
	return epsilons;
}
} // namespace

StateSet Nfa::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	PostWorkspace workspace{};
	return delta.post_adopt_buffer(states, symbol, epsilon_closure_opt, default_epsilons(), workspace);
}

StateSet Nfa::post(
	const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
) const {
	return delta.post_adopt_buffer(states, symbol, epsilon_closure_opt, default_epsilons(), workspace);
}

Nfa& Nfa::unify_initial(const bool force_new_state) & {
	if (!force_new_state && (initial.empty() || initial.size() == 1)) { return *this; }

	const bool unified_state_is_final{initial.intersects_with(final)};
	// Allocates the delta for the new state, hence 'mutable_state_post()' below cannot reallocate the delta.
	const State new_initial_state{add_state()};

	// Merge the state posts of all the original initial states symbol by symbol. The synchronized iterator yields
	//  the symbols in an increasing order, therefore the new state post stays sorted when appending to it.
	SynchronizedExistentialSymbolPostIterator sync_iterator{};
	sync_iterator.reserve(initial.size());
	for (const State orig_initial_state : initial) {
		const StatePost& state_post{delta.state_post(orig_initial_state)};
		sync_iterator.push_back(state_post.cbegin(), state_post.cend());
	}
	StatePost& new_state_post{delta.mutable_state_post(new_initial_state)};
	while (sync_iterator.advance()) {
		new_state_post.push_back(
			SymbolPost{sync_iterator.get_current_minimum()->symbol, sync_iterator.unify_targets()}
		);
	}

	if (unified_state_is_final) { final.insert(new_initial_state); }
	initial.clear();
	initial.insert(new_initial_state);
	return *this;
}

Nfa& Nfa::unify_final(const bool force_new_state) & {
	if (!force_new_state && (final.empty() || final.size() == 1)) { return *this; }

	const bool unified_state_is_initial{final.intersects_with(initial)};
	// Allocates the delta for the new state, hence 'mutable_state_post()' below cannot reallocate the delta.
	const State new_final_state{add_state()};

	// A single pass over the delta: redirect every transition leading to a final state to the new final state, too.
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (SymbolPost& symbol_post : delta.mutable_state_post(source)) {
			if (std::ranges::any_of(symbol_post.targets, [&](const State target) { return final[target]; })) {
				// The new state is greater than any state in the delta, hence the targets remain sorted.
				symbol_post.targets.push_back(new_final_state);
			}
		}
	}

	if (unified_state_is_initial) { initial.insert(new_final_state); }
	final.clear();
	final.insert(new_final_state);
	return *this;
}

Nfa& Nfa::operator=(Nfa&& other) noexcept {
	if (this != &other) {
		Automaton::operator=(std::move(other));
		// Only the 'Automaton' base of 'other' has been moved from; its own members are intact.
		// NOLINTNEXTLINE(bugprone-use-after-move)
		alphabet = std::move(other.alphabet);
		attributes = std::move(other.attributes);
	}
	return *this;
}

void Nfa::add_transition(
	const State source, const std::string& symbol_name, const State target, Alphabet* const alphabet
) {
	Alphabet* const resolved_alphabet{alphabet != nullptr ? alphabet : this->alphabet.get()};
	if (resolved_alphabet == nullptr) {
		throw std::runtime_error(
			"Nfa::add_transition(): no alphabet available to translate symbol '" + symbol_name + "'"
		);
	}
	delta.add(source, resolved_alphabet->translate_symb(symbol_name), target);
}

State Nfa::insert_word(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());

	const size_t word_len = word.size();
	if (word_len == 1) {
		delta.add(source, word[0], target);
		return target;
	}

	// Add transition source --> inner_state.
	State inner_state = add_state();
	delta.add(source, word[0], inner_state);

	// Add transitions inner_state --> inner_state
	State prev_state = inner_state;
	for (size_t idx{1}; idx < word_len - 1; idx++) {
		inner_state = add_state();
		delta.add(prev_state, word[idx], inner_state);
		prev_state = inner_state;
	}

	// Add transition inner_state --> target
	delta.add(prev_state, word[word_len - 1], target);
	return target;
}

State Nfa::insert_word(const State source, const Word& word) { return insert_word(source, word, add_state()); }

Nfa& Nfa::complement_deterministic(const OrdVector<Symbol>& symbols, const std::optional<State> sink_state) & {
	const State sink{sink_state.value_or(num_of_states())};
	if (initial.empty()) { // The automaton has no reachable states (accepting an empty language).
		// Insert a single initial sink state.
		initial.insert(sink);
	}
	make_complete(symbols, sink);
	swap_final_nonfinal();
	return *this;
}

Nfa& Nfa::unite_nondet_with(const mata::nfa::Nfa& nfa) & {
	if (this == &nfa) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = nfa;
		return *this;
	}
	if (nfa.final.empty() || nfa.initial.empty()) { return *this; }

	const size_t num_of_states_this{this->num_of_states()};
	const size_t num_of_states_aut{nfa.num_of_states()};
	const size_t num_of_states_result{num_of_states_this + num_of_states_aut};
	check_num_of_states(num_of_states_result);

	this->delta.reserve(num_of_states_result);
	// Allocate space for initial and final states from 'this' which might be missing in Delta.
	// This ensures that the next state appended to Delta will have the correct index for the first state of 'aut'.
	this->delta.allocate(num_of_states_this);

	auto renumber_states{[&](const State state) { return static_cast<State>(num_of_states_this + state); }};
	this->delta.append_shifted(nfa.delta, static_cast<State>(num_of_states_this));

	// Set accepting states.
	this->final.reserve(num_of_states_result);
	for (const State& aut_fin : nfa.final) { this->final.insert(renumber_states(aut_fin)); }
	// Set initial states.
	this->initial.reserve(num_of_states_result);
	for (const State& aut_ini : nfa.initial) { this->initial.insert(renumber_states(aut_ini)); }

	return *this;
}

Nfa& Nfa::unite_nondet_with(Nfa&& nfa) & {
	if (this == &nfa) {
		// Self-union: one controlled snapshot of the operand; `this` keeps its own content.
		// NOLINTNEXTLINE(performance-unnecessary-copy-initialization)
		const Nfa snapshot{nfa};
		return unite_nondet_with(snapshot);
	}

	if (final.empty() || initial.empty()) {
		*this = std::move(nfa);
		nfa = Nfa{};
		return *this;
	}
	if (nfa.final.empty() || nfa.initial.empty()) {
		nfa = Nfa{};
		return *this;
	}

	const size_t num_of_states_this{this->num_of_states()};
	const size_t num_of_states_aut{nfa.num_of_states()};
	const size_t num_of_states_result{num_of_states_this + num_of_states_aut};
	check_num_of_states(num_of_states_result);
	const auto renumber_states{[&](const State state) { return static_cast<State>(num_of_states_this + state); }};

	this->delta.reserve(num_of_states_result);
	this->delta.allocate(num_of_states_this);

	// Use append_shifted to move the rhs state posts without copying.
	this->delta.append_shifted(std::move(nfa.delta), static_cast<State>(num_of_states_this));

	// Set accepting states.
	this->final.reserve(num_of_states_result);
	for (const State& aut_fin : nfa.final) { this->final.insert(renumber_states(aut_fin)); }
	// Set initial states.
	this->initial.reserve(num_of_states_result);
	for (const State& aut_ini : nfa.initial) { this->initial.insert(renumber_states(aut_ini)); }

	// Reset `nfa` to leave it valid and empty; `clear()` keeps the state domain of the sparse sets.
	nfa = Nfa{};
	return *this;
}

Nfa Nfa::decode_utf8() const {
	Nfa result{num_of_states(), {initial}, {final}};
	BoolVector used(num_of_states(), false);
	std::stack<State> worklist;

	// Pushes a set of states to the worklist and marks them as used.
	auto push_state_set = [&](const std::span<const State> set) {
		for (const State state : set) {
			if (used[state]) { continue; }
			worklist.push(state);
			used[state] = true;
		}
	};

	// Adds a symbol_post to the state_post.
	// If the transition sequence is deterministic, we can use emplace_back
	// because symbols are discovered in ascending order. However, in cases
	// of nondeterministic sequences, we must use insert to ensure proper ordering.
	// For example, consider the sequences 0xC8 0x80 and 0xC8 0x88.
	// Based solely on the first byte (0xC8), we cannot determine which sequence
	// will result in the higher number.
	auto add_to_state_post = [&](StatePost& state_post, const SymbolPost& symbol_post, const bool is_nondet) {
		if (is_nondet) {
			if (auto [it, inserted] = state_post.insert(symbol_post); !inserted) { it->insert(symbol_post.targets); }
		} else {
			state_post.emplace_back(symbol_post);
		}
	};

	// UTF-8 Byte Patterns:
	// U+0000   to U+007F  : 0xxxxxxx
	// U+0080   to U+07FF  : 110xxxxx 10xxxxxx
	// U+0800   to U+FFFF  : 1110xxxx 10xxxxxx 10xxxxxx
	// U+010000 to U+10FFFF: 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx
	// NOTE: Due to the nature of RE2, the automaton language can contain unexpected (invalid)
	//       UTF-8 sequences, such as 11000000 10000000 (U+0300). Because of that,
	//       we need to check if the decoded symbol is within the valid range of Unicode code points.
	push_state_set(StateSet{this->initial});
	while (!worklist.empty()) {
		const State q1 = worklist.top();
		StatePost& q1_state_post = result.delta.mutable_state_post(q1);
		worklist.pop();
		// 1st Byte
		for (const SymbolPost& sp1 : this->delta[q1]) {
			const Symbol s1 = sp1.symbol;
			if ((s1 & 0x80) == 0x00) {
				q1_state_post.emplace_back(SymbolPost{s1, sp1.targets});
				;
				push_state_set(sp1.targets);
				continue;
			}
			// 2nd Byte
			const bool is_nondet1 = sp1.targets.size() > 1;
			for (const State q2 : sp1.targets) {
				for (const SymbolPost& sp2 : this->delta[q2]) {
					const Symbol s2 = sp2.symbol;
					if ((s1 & 0xE0) == 0xC0) {
						MATA_ASSERT((s2 & 0xC0) == 0x80);
						const Symbol symbol = ((s1 & 0x1F) << 6) | (s2 & 0x3F);
						if (symbol < 0x80) {
							continue; // Invalid UTF-8 sequence
						}
						MATA_ASSERT(symbol <= 0x7'FF);
						add_to_state_post(q1_state_post, SymbolPost{symbol, sp2.targets}, is_nondet1);
						push_state_set(sp2.targets);
						continue;
					}
					// 3rd Byte
					const bool is_nondet2 = is_nondet1 || sp2.targets.size() > 1;
					for (const State q3 : sp2.targets) {
						for (const SymbolPost& sp3 : this->delta[q3]) {
							const Symbol s3 = sp3.symbol;
							if ((s1 & 0xF0) == 0xE0) {
								MATA_ASSERT((s3 & 0xC0) == 0x80);
								const Symbol symbol = ((s1 & 0x0F) << 12) | ((s2 & 0x3F) << 6) | (s3 & 0x3F);
								if (symbol < 0x8'00) {
									continue; // Invalid UTF-8 sequence
								}
								MATA_ASSERT(symbol <= 0xFF'FF);
								add_to_state_post(q1_state_post, SymbolPost{symbol, sp3.targets}, is_nondet2);
								push_state_set(sp3.targets);
								continue;
							}
							// 4th Byte
							const bool is_nondet3 = is_nondet2 || sp3.targets.size() > 1;
							for (const State q4 : sp3.targets) {
								for (const SymbolPost& sp4 : this->delta[q4]) {
									const Symbol s4 = sp4.symbol;
									MATA_ASSERT((s1 & 0xF8) == 0xF0);
									MATA_ASSERT((s4 & 0xC0) == 0x80);
									const Symbol symbol =
										((s1 & 0x07) << 18) | ((s2 & 0x3F) << 12) | ((s3 & 0x3F) << 6) | (s4 & 0x3F);
									if (symbol < 0x1'00'00 || symbol > 0x10'FF'FF) {
										continue; // Invalid UTF-8 sequence
									}
									add_to_state_post(q1_state_post, SymbolPost{symbol, sp4.targets}, is_nondet3);
									push_state_set(sp4.targets);
								}
							}
						}
					}
				}
			}
		}
	}

	return result;
}

StateSet Nfa::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	PostWorkspace workspace{};
	return mk_epsilon_closure(source_states, epsilons, workspace);
}

StateSet Nfa::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
) const {
	// An empty selection considers no symbols as epsilons; the shared closure would otherwise substitute the
	//  relation's default epsilon and close over it.
	if (epsilons.empty()) { return source_states; }
	return delta.epsilon_closure(source_states, epsilons, workspace);
}
