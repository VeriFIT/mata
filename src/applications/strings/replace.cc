/** @file
 * @brief String replacement operations for string solving.
 */

#include <algorithm>
#include <unordered_map>
#include <utility>

#include "mata/alphabet.hh"
#include "mata/applications/strings.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"

using namespace mata;
using mata::Symbol;
using nfa::Nfa;
using nfa::StatePost;
using nfa::SymbolPost;
using namespace mata::nft;
using applications::strings::replace::ReluctantReplace;
using applications::strings::replace::ReplaceMode;
using nft::Level;
using nft::Nft;
using nft::State;

namespace {
constexpr size_t KMP_ROWS_MIN_LITERAL_SIZE{32};

/// The length of the longest prefix of @p literal that is a suffix of `literal[0, i) c`, at most @p i.
size_t literal_border(const Word& literal, const size_t i, const Symbol c) {
	for (size_t k{i}; k > 0; --k) {
		if (literal[k - 1] == c && std::equal(
									   literal.begin(), literal.begin() + static_cast<std::ptrdiff_t>(k - 1),
									   literal.begin() + static_cast<std::ptrdiff_t>(i + 1 - k)
								   )) {
			return k;
		}
	}
	return 0;
}

/// Row i, column j is the longest literal prefix ending after reading symbols[j] in state i.
std::vector<size_t> kmp_transition_rows(const Word& literal, const std::vector<Symbol>& symbols) {
	std::vector<size_t> failure(literal.size());
	for (size_t i{1}; i < literal.size(); ++i) {
		size_t matched{failure[i - 1]};
		while (matched > 0 && literal[i] != literal[matched]) { matched = failure[matched - 1]; }
		if (literal[i] == literal[matched]) { ++matched; }
		failure[i] = matched;
	}

	std::vector<size_t> rows(literal.size() * symbols.size());
	for (size_t i{0}; i < literal.size(); ++i) {
		for (size_t j{0}; j < symbols.size(); ++j) {
			if (literal[i] == symbols[j]) {
				rows[i * symbols.size() + j] = i + 1;
			} else if (i > 0) {
				rows[i * symbols.size() + j] = rows[failure[i - 1] * symbols.size() + j];
			}
		}
	}
	return rows;
}

void add_end_marker_transitions_from_literal_states(
	const Symbol end_marker, const std::vector<std::pair<State, Word>>& state_word_pairs, Nft& nft
) {
	const State final{*nft.final.begin()};
	// With at most one nonempty proper prefix, no two output tails can share.
	if (state_word_pairs.size() <= 3) {
		for (size_t i{0}; i + 1 < state_word_pairs.size(); ++i) {
			const auto& [state, word]{state_word_pairs[i]};
			const State output{nft.add_state_with_level(1)};
			nft.delta.add(state, end_marker, output);
			nft.delta.add(output, word.empty() ? EPSILON : word.front(), final);
		}
		return;
	}
	// Reversed prefixes with a common prefix have the same output tail.
	using Prefix = std::pair<State, Word>;
	std::vector<const Prefix*> order;
	order.reserve(state_word_pairs.size() - 2);
	for (size_t i{1}; i + 1 < state_word_pairs.size(); ++i) { order.push_back(&state_word_pairs[i]); }
	std::ranges::sort(order, [](const Prefix* lhs, const Prefix* rhs) {
		return std::lexicographical_compare(
			lhs->second.rbegin(), lhs->second.rend(), rhs->second.rbegin(), rhs->second.rend()
		);
	});
	struct Tail {
		State output;
		State entry;
	};
	std::vector<Tail> path;
	path.reserve(state_word_pairs.size() - 2);
	const State empty{nft.add_state_with_level(1)};
	nft.delta.add(empty, EPSILON, final);
	nft.delta.add(state_word_pairs.front().first, end_marker, empty);
	const Word* previous{nullptr};
	for (const auto* prefix : order) {
		const auto& [state, word]{*prefix};
		const auto begin{word.rbegin()};
		const auto shared_end{
			previous == nullptr ? begin : std::mismatch(begin, word.rend(), previous->rbegin(), previous->rend()).first
		};
		path.resize(static_cast<size_t>(shared_end - begin));
		for (auto it{shared_end}; it != word.rend(); ++it) {
			State continuation{final};
			if (!path.empty()) {
				auto& [output, entry]{path.back()};
				if (entry == final) {
					entry = nft.add_state_with_level(0);
					nft.delta.add(entry, EPSILON, output);
				}
				continuation = entry;
			}
			const State output{nft.add_state_with_level(1)};
			nft.delta.add(output, *it, continuation);
			path.push_back({output, final});
		}
		nft.delta.add(state, end_marker, path.back().output);
		previous = &word;
	}
}

void handle_last_symbol_replacement(
	const Symbol end_marker,
	const ReplaceMode& replace_mode,
	Nft& nft,
	const utils::OrdVector<Symbol>& alphabet_symbols,
	State state_lvl1,
	const Symbol replacement
) {
	switch (replace_mode) {
		case ReplaceMode::All: {
			nft.delta.add(state_lvl1, replacement, *nft.initial.begin());
			break;
		}
		case ReplaceMode::Single: {
			const State state_lvl0{nft.add_state_with_level(0)};
			nft.delta.add(state_lvl1, replacement, state_lvl0);
			nft.insert_identity(state_lvl0, alphabet_symbols.to_vector(), JumpMode::RepeatSymbol);
			state_lvl1 = nft.add_state_with_level(1);
			nft.delta.add(state_lvl0, end_marker, state_lvl1);
			nft.delta.add(state_lvl1, EPSILON, *nft.final.begin());
			break;
		}
		default: {
			throw std::runtime_error("Unhandled replace mode.");
		}
	}
}

void add_replacement_transitions(
	const Word& replacement,
	const Symbol end_marker,
	const ReplaceMode& replace_mode,
	const std::vector<std::pair<State, Word>>& state_word_pairs,
	Nft& nft,
	const utils::OrdVector<Symbol>& alphabet_symbols
) {
	const auto replacement_end{replacement.end()};
	State state_lvl0{state_word_pairs.back().first};
	if (replacement.empty()) {
		const State state_lvl1{nft.add_state_with_level(1)};
		nft.delta.add(state_lvl0, EPSILON, state_lvl1);
		handle_last_symbol_replacement(end_marker, replace_mode, nft, alphabet_symbols, state_lvl1, EPSILON);
	}
	for (auto replacement_it{replacement.begin()}; replacement_it < replacement_end; ++replacement_it) {
		const State state_lvl1{nft.add_state_with_level(1)};
		nft.delta.add(state_lvl0, EPSILON, state_lvl1);
		if (replacement_it + 1 == replacement_end) {
			handle_last_symbol_replacement(
				end_marker, replace_mode, nft, alphabet_symbols, state_lvl1, *replacement_it
			);
		} else {
			state_lvl0 = nft.add_state_with_level(0);
			nft.delta.add(state_lvl1, *replacement_it, state_lvl0);
		}
	}
}

void add_generic_literal_transitions(
	const Word& literal,
	const std::vector<std::pair<State, Word>>& state_word_pairs,
	Nft& nft,
	const utils::OrdVector<Symbol>& alphabet_symbols
) {
	const size_t literal_size{literal.size()};
	const std::vector<Symbol>& symbols{alphabet_symbols.to_vector()};
	const bool use_transition_rows{
		literal_size >= KMP_ROWS_MIN_LITERAL_SIZE && !symbols.empty() &&
		literal_size <= std::vector<size_t>{}.max_size() / symbols.size()
	};
	const std::vector<size_t> transition_rows{
		use_transition_rows ? kmp_transition_rows(literal, symbols) : std::vector<size_t>{}
	};
	for (size_t i{0}; i < literal_size; ++i) {
		const Symbol literal_symbol = literal[i];
		const State word_state{state_word_pairs[i].first};
		for (size_t j{0}; j < symbols.size(); ++j) {
			Symbol symbol{symbols[j]};
			if (symbol == literal_symbol) { // Handle transition to next subword init_state.
				const State middle{nft.add_state_with_level(1)};
				nft.delta.add(word_state, literal_symbol, middle);
				nft.delta.add(middle, EPSILON, state_word_pairs[i + 1].first);
			} else {
				const State target_state{static_cast<State>(
					use_transition_rows ? transition_rows[i * symbols.size() + j] : literal_border(literal, i, symbol)
				)};
				// Output the buffered prefix that is not retained in the KMP fallback state.
				const size_t output_size{i + 1 - target_state};
				const Symbol input_symbol{symbol};
				State state_lvl0{word_state};
				for (size_t output_pos{0}; output_pos < output_size; ++output_pos) {
					const State state_lvl1 = nft.add_state_with_level(1);
					nft.delta.add(state_lvl0, symbol, state_lvl1);
					symbol = EPSILON;
					const Symbol output_symbol{output_pos == i ? input_symbol : literal[output_pos]};
					if (output_pos + 1 == output_size) {
						nft.delta.add(state_lvl1, output_symbol, target_state);
					} else {
						state_lvl0 = nft.add_state_with_level(0);
						nft.delta.add(state_lvl1, output_symbol, state_lvl0);
					}
				}
			}
		}
	}
}

/// Add transitions, optionally add @p source to @p dfa_generic_end_marker.final, and update @p labeling and @p
/// labeling_inv functions.
void process_source(
	const nfa::Nfa& regex,
	const utils::OrdVector<Symbol>& alphabet_symbols,
	nfa::Nfa& dfa_generic_end_marker,
	std::map<State, StateSet>& labeling,
	std::unordered_map<StateSet, State>& labeling_inv,
	const State source,
	StateSet& source_label,
	std::vector<State>& worklist
) {
	const State generic_initial_state{*regex.initial.begin()};
	for (const Symbol symbol : alphabet_symbols) {
		StateSet target_label{generic_initial_state};
		for (const State regex_state : source_label) {
			const StatePost& state_post{regex.delta[regex_state]};
			auto symbol_post_it{state_post.find(symbol)};
			if (symbol_post_it == state_post.end()) { continue; }
			target_label.insert(symbol_post_it->targets);
		}
		auto target_it{labeling_inv.find(target_label)};
		State target;
		if (target_it == labeling_inv.end()) {
			target = dfa_generic_end_marker.add_state();
			labeling.emplace(target, target_label);
			labeling_inv.emplace(target_label, target);
			worklist.push_back(target);
		} else {
			target = target_it->second;
		}
		dfa_generic_end_marker.delta.add(source, symbol, target);
	}
	dfa_generic_end_marker.final.insert(source);
}

/// Reverse the transitions of @p nfa but keep its initial and final states.
nfa::Nfa revert_delta(const nfa::Nfa& nfa) {
	nfa::Nfa reverted{revert(nfa)};
	std::swap(reverted.initial, reverted.final);
	return reverted;
}
} // namespace

Nfa mata::applications::strings::replace::reluctant_nfa(Nfa nfa) {
	for (const State final : nfa.final) { nfa.delta.mutable_state_post(final).clear(); }
	return nfa;
}

Nft mata::applications::strings::replace::create_identity(const Alphabet* const alphabet, const size_t num_of_levels) {
	if (num_of_levels == 0) { throw std::runtime_error("NFT must have at least one level"); }
	const auto alphabet_symbols{alphabet->get_alphabet_symbols()};
	// const size_t additional_states_per_symbol_num{ num_of_levels - 1 };
	// const size_t num_of_states{ alphabet_symbols.size() * additional_states_per_symbol_num + 1 };
	Nft nft{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
	nft.insert_identity(0, alphabet_symbols.to_vector(), JumpMode::NoJump);
	return nft;
}

Nft mata::applications::strings::replace::create_identity_with_single_symbol_replace(
	const Alphabet* const alphabet, const Symbol from_symbol, const Symbol replacement, const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, Word{replacement}, replace_mode);
}

Nft applications::strings::replace::create_identity_with_single_symbol_replace(
	const Alphabet* const alphabet, const Symbol from_symbol, const Word& replacement, const ReplaceMode replace_mode
) {
	Nft nft{create_identity(alphabet)};
	const auto symbol_post_to_state_with_replace{nft.delta.mutable_state_post(0).find(from_symbol)};
	if (symbol_post_to_state_with_replace == nft.delta.mutable_state_post(0).end()) {
		throw std::runtime_error("Alphabet does not contain symbol being replaced.");
	}
	State state_lvl1{symbol_post_to_state_with_replace->targets.front()};
	nft.delta.mutable_state_post(state_lvl1).clear();
	const auto replacement_end{replacement.end()};
	auto replacement_it{replacement.begin()};
	for (; replacement_it < replacement_end; ++replacement_it) {
		if (replacement_it + 1 == replacement_end) { break; }
		const State state_lvl0 = nft.add_state_with_level(0);
		nft.delta.add(state_lvl1, *replacement_it, state_lvl0);
		state_lvl1 = nft.add_state_with_level(1);
		nft.delta.add(state_lvl0, EPSILON, state_lvl1);
	}
	switch (replace_mode) {
		case ReplaceMode::All: {
			nft.delta.add(
				state_lvl1, replacement_it == replacement_end ? EPSILON : *replacement_it, *nft.initial.begin()
			);
			break;
		}
		case ReplaceMode::Single: {
			const State after_replace_state{nft.add_state_with_level(0)};
			nft.delta.add(
				state_lvl1, replacement_it == replacement_end ? EPSILON : *replacement_it, after_replace_state
			);
			nft.insert_identity(after_replace_state, alphabet->get_alphabet_symbols().to_vector(), JumpMode::NoJump);
			nft.final.insert(after_replace_state);
			break;
		}
		default: {
			throw std::runtime_error("Unhandled replace mode.");
		}
	}
	return nft;
}

Nft mata::applications::strings::replace::replace_reluctant_regex(
	const std::string& regex,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol begin_marker
) {
	// No simulation reduction: before determinization, it costs more than it saves (here and below).
	return replace_reluctant_regex(
		nfa::determinize(nfa::builder::create_from_regex(regex, false)), replacement, alphabet, replace_mode,
		begin_marker
	);
}

Nft mata::applications::strings::replace::replace_reluctant_regex(
	nfa::Nfa aut,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol begin_marker
) {
	return ReluctantReplace::replace_regex(std::move(aut), replacement, alphabet, replace_mode, begin_marker);
}

nfa::Nfa ReluctantReplace::end_marker_dfa(nfa::Nfa regex) {
	regex = as_dfa(std::move(regex));
	const std::vector<State> orig_finals(regex.final.begin(), regex.final.end());
	for (const State orig_final : orig_finals) {
		const State new_final = regex.add_state();
		regex.final.insert(new_final);
		regex.final.erase(orig_final);
		regex.delta.mutable_state_post(new_final) = std::move(regex.delta.mutable_state_post(orig_final));
		regex.delta.add(orig_final, EPSILON, new_final);
	}
	return regex;
}

Nft ReluctantReplace::marker_nft(const nfa::Nfa& marker_dfa, const Symbol marker) {
	Nft dft_marker{nft::builder::from_nfa_with_levels_zero(marker_dfa)};
	const size_t dft_marker_num_of_states{dft_marker.num_of_states()};
	std::vector<std::pair<State, State>> epsilon_moves;
	for (State source{0}; source < dft_marker_num_of_states; ++source) {
		for (const auto& [symbol, target] : dft_marker.delta[source].moves_epsilons()) {
			epsilon_moves.emplace_back(source, target);
		}
	}
	for (const auto& [source, target] : epsilon_moves) {
		const State marker_state{dft_marker.add_state()};
		dft_marker.levels.resize(marker_state + 1);
		dft_marker.levels[marker_state] = 1;
		dft_marker.delta.remove(source, EPSILON, target);
		dft_marker.delta.add(source, EPSILON, marker_state);
		dft_marker.delta.add(marker_state, marker, target);
	}
	return dft_marker;
}

nfa::Nfa ReluctantReplace::generic_marker_dfa(const std::string& regex, const Alphabet* const alphabet) {
	return generic_marker_dfa(nfa::determinize(nfa::builder::create_from_regex(regex, false)), alphabet);
}

nfa::Nfa ReluctantReplace::generic_marker_dfa(nfa::Nfa regex, const Alphabet* const alphabet) {
	regex = as_dfa(std::move(regex));

	const utils::OrdVector<Symbol> alphabet_symbols{alphabet->get_alphabet_symbols()};
	nfa::Nfa dfa_generic_end_marker{};
	dfa_generic_end_marker.initial.insert(0);
	std::map<State, StateSet> labeling{};
	std::unordered_map<StateSet, State> labeling_inv{};
	labeling.emplace(0, *regex.initial.begin());
	labeling_inv.emplace(*regex.initial.begin(), 0);

	std::vector<State> worklist{0};
	while (!worklist.empty()) {
		const State source{worklist.back()};
		worklist.pop_back();

		if (StateSet& source_label{labeling[source]}; regex.final.intersects_with(source_label)) {
			const State end_marker_target{dfa_generic_end_marker.add_state()};
			dfa_generic_end_marker.delta.add(source, EPSILON, end_marker_target);
			process_source(
				regex, alphabet_symbols, dfa_generic_end_marker, labeling, labeling_inv, end_marker_target,
				source_label, worklist
			);
		} else {
			process_source(
				regex, alphabet_symbols, dfa_generic_end_marker, labeling, labeling_inv, source, source_label, worklist
			);
		}
	}

	return dfa_generic_end_marker;
}

nfa::Nfa ReluctantReplace::begin_marker_nfa(const std::string& regex, const Alphabet* const alphabet) {
	return begin_marker_nfa(nfa::determinize(nfa::builder::create_from_regex(regex, false)), alphabet);
}

nfa::Nfa ReluctantReplace::begin_marker_nfa(nfa::Nfa regex, const Alphabet* const alphabet) {
	regex = revert(regex);
	const nfa::Nfa dfa_generic_end_marker{generic_marker_dfa(std::move(regex), alphabet)};
	return revert_delta(dfa_generic_end_marker);
}

Nft ReluctantReplace::begin_marker_nft(const nfa::Nfa& marker_nfa, const Symbol begin_marker) {
	Nft begin_marker_nft{marker_nft(marker_nfa, begin_marker)};
	const State new_initial{begin_marker_nft.add_state_with_level(0)};
	for (const State orig_final : begin_marker_nft.final) {
		begin_marker_nft.delta.add(new_initial, EPSILON, orig_final);
	}
	begin_marker_nft.final = begin_marker_nft.initial;
	begin_marker_nft.initial = {new_initial};
	return begin_marker_nft;
}

Nft ReluctantReplace::end_marker_dft(const nfa::Nfa& end_marker_dfa, const Symbol end_marker) {
	return marker_nft(end_marker_dfa, end_marker);
}

nfa::Nfa ReluctantReplace::reluctant_nfa_with_marker(
	const nfa::Nfa& nfa, const Symbol marker, const Alphabet* const alphabet
) {
	// Accept begin markers inside the shortest match but never after it, so that the next begin marker stays for the
	//  next replace. This is the reluctant NFA intersected with a guard NFA over {after a letter, after a marker}. In
	//  that product, (q, after a marker) has the same successors as (q, after a letter) and is never final, so the
	//  simulation reduction merges the two copies of every non-final q, while the copy behind a final q is a dead
	//  marker lasso. Build the reduced form directly: the part of the NFA reachable over alphabet letters, with
	//  final states without successors and a marker self-loop on every non-final state.
	const utils::OrdVector<Symbol> alphabet_symbols{alphabet->get_alphabet_symbols()};
	nfa::Nfa result{};
	std::vector<State> renaming(nfa.num_of_states(), nfa::Limits::max_state);
	std::vector<State> worklist{};
	const auto get_state = [&](const State state) {
		State& renamed{renaming[state]};
		if (renamed == nfa::Limits::max_state) {
			renamed = result.add_state();
			worklist.push_back(state);
		}
		return renamed;
	};
	for (const State initial : nfa.initial) { result.initial.insert(get_state(initial)); }
	while (!worklist.empty()) {
		const State state{worklist.back()};
		worklist.pop_back();
		const State source{renaming[state]};
		if (nfa.final.contains(state)) {
			result.final.insert(source);
			continue;
		}
		for (const SymbolPost& symbol_post : nfa.delta[state]) {
			if (!alphabet_symbols.contains(symbol_post.symbol)) { continue; }
			for (const State target : symbol_post.targets) {
				result.delta.add(source, symbol_post.symbol, get_state(target));
			}
		}
		result.delta.add(source, marker, source);
	}
	return reduce(result);
}

Nft ReluctantReplace::reluctant_leftmost_nft(
	const std::string& regex,
	const Alphabet* const alphabet,
	const Symbol begin_marker,
	const Word& replacement,
	const ReplaceMode replace_mode
) {
	return reluctant_leftmost_nft(
		nfa::determinize(nfa::builder::create_from_regex(regex, false)), alphabet, begin_marker, replacement,
		replace_mode
	);
}

Nft ReluctantReplace::reluctant_leftmost_nft(
	nfa::Nfa nfa,
	const Alphabet* const alphabet,
	Symbol begin_marker,
	const Word& replacement,
	const ReplaceMode replace_mode
) {
	nfa = reluctant_nfa_with_marker(nfa, begin_marker, alphabet);
	Nft nft_reluctant_leftmost{nft::builder::from_nfa_with_levels_zero(nfa, 2, true, {EPSILON})};
	const size_t regex_num_of_states{nft_reluctant_leftmost.num_of_states()};
	const utils::OrdVector<Symbol> alphabet_symbols{alphabet->get_alphabet_symbols()};
	nft_reluctant_leftmost.levels.resize(regex_num_of_states + (replacement.size() * 2) + 4);

	// Create self-loop on the new initial state.
	const State initial{nft_reluctant_leftmost.add_state_with_level(0)};
	nft_reluctant_leftmost.insert_identity(initial, alphabet_symbols.to_vector(), JumpMode::RepeatSymbol);

	// Move to replace mode when begin marker is encountered.
	auto curr_state{static_cast<State>(nft_reluctant_leftmost.num_of_states())};
	nft_reluctant_leftmost.delta.add(initial, begin_marker, curr_state);
	nft_reluctant_leftmost.delta.mutable_state_post(curr_state)
		.push_back(SymbolPost{EPSILON, StateSet{nft_reluctant_leftmost.initial}});
	nft_reluctant_leftmost.levels[curr_state] = 1;

	// Start outputting replacement by epsilon transition from all regex final states.
	const State replacement_begin{nft_reluctant_leftmost.add_state_with_level(1)};
	for (const State regex_final : nft_reluctant_leftmost.final) {
		nft_reluctant_leftmost.delta.add(regex_final, EPSILON, replacement_begin);
	}
	nft_reluctant_leftmost.final.clear();
	State replacement_end;
	switch (replace_mode) {
		case ReplaceMode::All: { // Return to beginning to possibly repeat replacement.
			replacement_end = initial;
			break;
		};
		case ReplaceMode::Single: { // End the replacement mode.
			nft_reluctant_leftmost.levels.resize(nft_reluctant_leftmost.levels.size() + 1);
			const State final{nft_reluctant_leftmost.add_state_with_level(0)};
			nft_reluctant_leftmost.final.insert(final);
			nft_reluctant_leftmost.insert_identity(final, alphabet_symbols.to_vector(), JumpMode::RepeatSymbol);
			nft_reluctant_leftmost.insert_word_by_levels(final, {{begin_marker}, {EPSILON}}, final);
			replacement_end = final;
			break;
		};
		default: {
			throw std::runtime_error("Unimplemented replace mode");
		}
	}
	// Output the replacement straight into replacement_end: each letter on level 1, an ε-step on level 0 between
	//  two letters, and a single ε for the empty replacement.
	curr_state = replacement_begin;
	for (size_t i{0}; i + 1 < replacement.size(); ++i) {
		const State after_letter{nft_reluctant_leftmost.add_state_with_level(0)};
		nft_reluctant_leftmost.delta.add(curr_state, replacement[i], after_letter);
		curr_state = nft_reluctant_leftmost.add_state_with_level(1);
		nft_reluctant_leftmost.delta.add(after_letter, EPSILON, curr_state);
	}
	nft_reluctant_leftmost.delta.add(curr_state, replacement.empty() ? EPSILON : replacement.back(), replacement_end);

	nft_reluctant_leftmost.initial = {initial};
	nft_reluctant_leftmost.final.insert(initial);

	return nft_reluctant_leftmost;
}

Nft applications::strings::replace::replace_reluctant_literal(
	const Word& literal,
	const Word& replacement,
	const Alphabet* const alphabet,
	const applications::strings::replace::ReplaceMode replace_mode,
	const Symbol end_marker
) {
	return ReluctantReplace::replace_literal(literal, replacement, alphabet, replace_mode, end_marker);
}

Nft ReluctantReplace::replace_literal_nft(
	const Word& literal,
	const Word& replacement,
	const Alphabet* const alphabet,
	const Symbol end_marker,
	const ReplaceMode replace_mode
) {
	Nft nft{};
	nft.levels.num_of_levels = 2;
	State init_state{nft.add_state_with_level(0)};
	nft.initial.insert(init_state);
	const std::vector<std::pair<State, Word>> state_word_pairs{[&]() {
		std::vector<std::pair<State, Word>> state_word_pairs_val{};
		state_word_pairs_val.emplace_back(init_state, Word{});
		const auto literal_begin{literal.begin()};
		const auto literal_end{literal.end()};
		for (auto literal_it{literal_begin}; literal_it < literal_end; ++literal_it) {
			state_word_pairs_val.emplace_back(nft.add_state_with_level(0), Word{literal_begin, literal_it + 1});
		}
		return state_word_pairs_val;
	}()};
	const utils::OrdVector<Symbol> alphabet_symbols{alphabet->get_alphabet_symbols()};
	add_generic_literal_transitions(literal, state_word_pairs, nft, alphabet_symbols);
	const State final{nft.add_state_with_level(0)};
	nft.final.insert(final);
	add_replacement_transitions(replacement, end_marker, replace_mode, state_word_pairs, nft, alphabet_symbols);
	add_end_marker_transitions_from_literal_states(end_marker, state_word_pairs, nft);
	return nft;
}

Nft applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol, const Word& replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return ReluctantReplace::replace_symbol(from_symbol, replacement, alphabet, replace_mode);
}

Nft applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol, const Symbol replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return ReluctantReplace::replace_symbol(from_symbol, replacement, alphabet, replace_mode);
}

Nft ReluctantReplace::replace_regex(
	nfa::Nfa aut,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol begin_marker
) {
	// if aut is empty, the operation does nothing -> we return identity
	if (aut.is_lang_empty()) { return create_identity(alphabet); }

	// SMT-LIB theory Strings (Unicode Strings): Semantics for matching empty words in replace regex functions:
	// ; (str.replace_re s r t) is the string obtained by replacing the
	// ; shortest leftmost match of r in s, if any, by t.
	// ; Note that if the language of r contains the empty string,
	// ; the result is to prepend t to s.
	// (str.replace_re String RegLan String String)
	//
	// ; (str.replace_re_all s r t) is the string obtained by replacing,
	// ; left-to right, each shortest *non-empty* match of r in s by t.
	// (str.replace_re_all String RegLan String String)
	if (replace_mode == ReplaceMode::All) {
		// Removing the empty string from aut.
		aut.unify_initial(true).final.erase(*aut.initial.begin());
	}

	const Nft dft_begin_marker{begin_marker_nft(begin_marker_nfa(aut, alphabet), begin_marker)};
	const Nft nft_reluctant_replace{
		reluctant_leftmost_nft(std::move(aut), alphabet, begin_marker, replacement, replace_mode)
	};
	return nft::algorithms::compose_fast(
		dft_begin_marker, nft_reluctant_replace, 1, 0, true, mata::nft::JumpMode::RepeatSymbol
	);
}

Nft ReluctantReplace::replace_literal(
	const Word& literal,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol end_marker
) {
	// SMT-LIB theory Strings (Unicode Strings): Semantics for matching empty words in replace literal functions:
	// ; Replace
	// ; (str.replace s t t') is the string obtained by replacing the first
	// ; occurrence of t in s, if any, by t'. Note that if t is empty, the
	// ; result is to prepend t' to s; also, if t does not occur in s then
	// ; the result is s.
	// (str.replace String String String String)
	//
	// ; (str.replace_all s t t’) is s if t is the empty string. Otherwise, it
	// ; is the string obtained from s by replacing all occurrences of t in s
	// ; by t’, starting with the first occurrence and proceeding in
	// ; left-to-right order.
	// (str.replace_all String String String String)
	if (replace_mode == ReplaceMode::All && literal.empty()) {
		return applications::strings::replace::create_identity(alphabet);
	}

	const Nft nft_end_marker{[&]() {
		Nft nft_end_marker_val{create_identity(alphabet)};
		const State middle{nft_end_marker_val.add_state_with_level(1)};
		const State end_marker_state{nft_end_marker_val.add_state_with_level(0)};
		nft_end_marker_val.delta.add(*nft_end_marker_val.initial.begin(), EPSILON, middle);
		nft_end_marker_val.delta.add(middle, end_marker, end_marker_state);
		nft_end_marker_val.final.clear();
		nft_end_marker_val.final.insert(end_marker_state);
		return nft_end_marker_val;
	}()};
	const Nft nft_literal_replace{replace_literal_nft(literal, replacement, alphabet, end_marker, replace_mode)};
	return nft::algorithms::compose_fast(
		nft_end_marker, nft_literal_replace, 1, 0, true, mata::nft::JumpMode::RepeatSymbol
	);
}

Nft ReluctantReplace::replace_symbol(
	const Symbol from_symbol, const Symbol replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}

Nft ReluctantReplace::replace_symbol(
	const Symbol from_symbol, const Word& replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}
