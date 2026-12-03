/** @file
 * @brief Member operations of interval NFTs.
 *
 * Symbol-aware operations run @c mata::nft on the NFT numbered by an @c AlphabetPartition, or widen to
 * @c mata::nft::Nft exactly, and merge the result back. Only local construction, structural operations, native
 * printing, path witnesses and elementary-interval word enumeration need neither.
 */

#include "mata/nftintv/nftintv.hh"

#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/partition.hh"
#include "mata/utils/assert.hh"

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>

using namespace mata::nftintv;
using mata::BoolVector;
using mata::EnumAlphabet;
using mata::nft::Nft;
namespace nfa = mata::nfa;
namespace nfaintv = mata::nfaintv;
namespace nft = mata::nft;

namespace {

/// Splits special symbols out of @p interval and appends the parts to @p post.
void append_symbolic_parts(IntervalPost& post, const Interval interval, const Targets& targets) {
	if (interval.lo > interval.hi) { throw std::invalid_argument("NftIntv: an interval with lo > hi"); }
	if (interval.hi == EPSILON && !interval.is_epsilon()) {
		throw std::invalid_argument("NftIntv: an interval joins ordinary symbols and EPSILON");
	}
	if (interval.is_epsilon()) {
		post.append(interval, targets);
		return;
	}
	if (interval.lo < DONT_CARE) {
		post.append({interval.lo, std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1))}, targets);
	}
	if (interval.contains(DONT_CARE)) { post.append(Interval{DONT_CARE}, targets); }
}

std::vector<Interval> normalized_intervals(std::vector<Interval> intervals) {
	std::vector<Interval> split;
	for (const Interval interval : intervals) {
		IntervalPost parts;
		append_symbolic_parts(parts, interval, Targets{0});
		for (const auto& entry : parts) { split.push_back(entry.interval()); }
	}
	std::ranges::sort(split);
	std::vector<Interval> result;
	for (const Interval interval : split) {
		if (!result.empty() && result.back().hi < DONT_CARE && interval.lo < DONT_CARE &&
			interval.lo <= uint64_t{result.back().hi} + 1) {
			result.back().hi = std::max(result.back().hi, interval.hi);
		} else if (result.empty() || result.back() != interval) {
			result.push_back(interval);
		}
	}
	return result;
}

std::vector<Interval> all_used_intervals(const NftIntv& aut) {
	std::vector<Interval> intervals;
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source]) { intervals.push_back(entry.interval()); }
	}
	return normalized_intervals(std::move(intervals));
}

std::vector<Interval> alphabet_or_used(const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return all_used_intervals(aut); }
	return normalized_intervals({alphabet.begin(), alphabet.end()});
}

/// Alphabet expansion is part of the exact-widening fallback, not an elementary-interval partition.
mata::utils::OrdVector<Symbol> expand_symbols(const std::span<const Interval> intervals) {
	std::vector<Symbol> symbols;
	for (const Interval interval : intervals) {
		if (interval.lo > interval.hi) { throw std::invalid_argument("NftIntv: an interval with lo > hi"); }
		for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			symbols.push_back(static_cast<Symbol>(symbol));
		}
	}
	return mata::utils::OrdVector<Symbol>{std::move(symbols)};
}

/// The runs of consecutive symbols of @p symbols: a partition respecting them has @p symbols as a union of classes.
std::vector<Interval> symbol_runs(const mata::utils::OrdVector<Symbol>& symbols) {
	std::vector<Interval> runs{};
	for (const Symbol symbol : symbols) {
		if (!runs.empty() && uint64_t{runs.back().hi} + 1 == symbol) {
			runs.back().hi = symbol;
		} else {
			runs.push_back(Interval{symbol});
		}
	}
	return runs;
}

/// A numbered NFT for word enumeration. Ordinary numbers denote elementary intervals; special labels stay special.
struct NumberedNft {
	nfaintv::AlphabetPartition partition;
	Nft nft;
};

NumberedNft numbered_nft_for_words(const NftIntv& aut) {
	nfaintv::NfaIntv shape{aut.num_of_states()};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		IntervalPost& target{shape.delta.mutable_post(source)};
		for (const auto& entry : aut.delta[source]) { append_symbolic_parts(target, entry.interval(), entry.targets); }
	}
	nfaintv::AlphabetPartition partition{{shape}};
	Nft numbered{aut.num_of_states(), aut.initial, aut.final, aut.levels};
	for (State source{0}; source < shape.delta.num_of_states(); ++source) {
		auto& state_post{numbered.delta.mutable_state_post(source)};
		for (const auto& entry : shape.delta[source]) {
			const Interval interval{entry.interval()};
			if (interval.lo >= DONT_CARE) {
				state_post.push_back(nft::SymbolPost{interval.lo, entry.targets});
				continue;
			}
			const auto [first, last]{partition.numbers(interval)};
			for (uint64_t number{first}; number <= last; ++number) {
				state_post.push_back(nft::SymbolPost{static_cast<Symbol>(number), entry.targets});
			}
		}
	}
	return {std::move(partition), std::move(numbered)};
}

std::vector<Interval> interval_word(const nfaintv::AlphabetPartition& partition, const Word& word) {
	std::vector<Interval> result;
	result.reserve(word.size());
	for (const Symbol symbol : word) {
		result.push_back(symbol >= DONT_CARE ? Interval{symbol} : partition.interval(symbol));
	}
	return result;
}

} // namespace

const Targets& NftIntv::post(const State state, const Symbol symbol) const {
	static const Targets no_targets{};
	const Targets* const targets{delta[state].find(symbol)};
	return targets != nullptr ? *targets : no_targets;
}

State NftIntv::insert_interval_word_(
	const State source, const std::span<const Interval> intervals, const State target
) {
	MATA_ASSERT(!intervals.empty());
	add_state(std::max(source, target));
	if (levels[source] != levels[target]) {
		throw std::invalid_argument{"Inserting word between source and target states with different levels."};
	}
	State previous{source};
	for (size_t index{0}; index + 1 < intervals.size(); ++index) {
		const State inner{add_state_with_level(levels.next_level_after(levels[previous]))};
		add_transition(previous, intervals[index], inner);
		previous = inner;
	}
	add_transition(previous, intervals.back(), target);
	return target;
}

State NftIntv::insert_word(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	add_state(std::max(source, target));
	if (levels[source] != levels[target]) {
		throw std::invalid_argument{"Inserting word between source and target states with different levels."};
	}
	State previous{source};
	for (size_t index{0}; index + 1 < word.size(); ++index) {
		const State inner{add_state_with_level(levels.next_level_after(levels[previous]))};
		add_transition(previous, word[index], inner);
		previous = inner;
	}
	add_transition(previous, word.back(), target);
	return target;
}

State NftIntv::insert_word(const State source, const Word& word) {
	if (num_of_states() <= source) { add_state(source); }
	return insert_word(source, word, add_state_with_level(levels[source]));
}

State NftIntv::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols, const State target) {
	return insert_word(source, symbols, target);
}

State NftIntv::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols) {
	return insert_word(source, symbols);
}

State NftIntv::add_transition_by_levels(
	const State source, const std::span<const Interval> intervals, const State target
) {
	return insert_interval_word_(source, intervals, target);
}

State NftIntv::add_transition_by_levels(const State source, const std::span<const Interval> intervals) {
	if (num_of_states() <= source) { add_state(source); }
	return insert_interval_word_(source, intervals, add_state_with_level(levels[source]));
}

State NftIntv::add_transition_with_length(
	const State source, const Interval interval, const size_t length, const JumpMode jump_mode
) {
	MATA_ASSERT(source < num_of_states());
	if (length == 0) { return source; }
	MATA_ASSERT(levels[source] + length <= levels.num_of_levels);
	const auto target_level{static_cast<Level>((levels[source] + length) % levels.num_of_levels)};
	const State target{add_state_with_level(target_level)};
	add_transition_with_same_level_targets(source, interval, StateSet{target}, jump_mode);
	return target;
}

void NftIntv::add_transition_with_same_level_targets(
	const State source, const Interval interval, const StateSet& targets, const JumpMode jump_mode
) {
	MATA_ASSERT(!targets.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(std::ranges::all_of(targets, [&](const State target) { return target < num_of_states(); }));
	const Level target_level{levels[targets.front()]};
	const size_t transition_length{(target_level == 0 ? levels.num_of_levels : target_level) - levels[source]};
	MATA_ASSERT(std::ranges::all_of(targets, [&](const State target) { return levels[target] == target_level; }));
	MATA_ASSERT(target_level == 0 || target_level > levels[source]);
	MATA_ASSERT(transition_length > 0);

	if (transition_length == 1 || jump_mode == JumpMode::RepeatSymbol) {
		for (const State target : targets) { add_transition(source, interval, target); }
		return;
	}
	State inner_source{source};
	Level inner_level{static_cast<Level>(levels[inner_source] + 1)};
	for (size_t index{0}; index < transition_length - 1; ++index, ++inner_level) {
		MATA_ASSERT(inner_level < levels.num_of_levels);
		const State inner_target{add_state_with_level(inner_level)};
		add_transition(inner_source, interval, inner_target);
		inner_source = inner_target;
	}
	MATA_ASSERT(inner_level == levels[source] + transition_length);
	for (const State target : targets) { add_transition(inner_source, interval, target); }
}

State NftIntv::insert_word_by_levels(
	const State source, const std::vector<Word>& word_parts_on_levels, const State target
) {
	MATA_ASSERT(word_parts_on_levels.size() == levels.num_of_levels);
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());
	MATA_ASSERT(levels[source] == levels[target]);
	if (levels.num_of_levels == 1) { return insert_word(source, word_parts_on_levels[0], target); }

	const auto max_length{std::ranges::max_element(word_parts_on_levels, [](const Word& lhs, const Word& rhs) {
							  return lhs.size() < rhs.size();
						  })->size()};
	Word interleaved;
	interleaved.reserve(levels.num_of_levels * max_length);
	for (size_t index{0}; index < max_length; ++index) {
		Level level{levels[source]};
		for (size_t count{0}; count < levels.num_of_levels; ++count, level = levels.next_level_after(level)) {
			interleaved.push_back(
				index < word_parts_on_levels[level].size() ? word_parts_on_levels[level][index] : EPSILON
			);
		}
	}
	return insert_word(source, interleaved, target);
}

State NftIntv::insert_word_by_levels(const State source, const std::vector<Word>& word_parts_on_levels) {
	MATA_ASSERT(source < levels.size());
	return insert_word_by_levels(source, word_parts_on_levels, add_state_with_level(levels[source]));
}

NftIntv& NftIntv::insert_identity(const State state, const Interval interval, const JumpMode jump_mode) {
	add_state(state);
	if (jump_mode == JumpMode::RepeatSymbol && levels[state] == 0) {
		add_transition(state, interval, state);
	} else {
		const std::vector<Interval> labels(levels.num_of_levels, interval);
		insert_interval_word_(state, labels, state);
	}
	return *this;
}

NftIntv&
	NftIntv::insert_identity(const State state, const std::span<const Interval> intervals, const JumpMode jump_mode) {
	add_state(state);
	if (intervals.empty()) {
		const std::vector<Interval> used{get_used_intervals(levels[state])};
		for (const Interval interval : used) { insert_identity(state, interval, jump_mode); }
		return *this;
	}
	for (const Interval interval : intervals) { insert_identity(state, interval, jump_mode); }
	return *this;
}

bool NftIntv::contains_jump_transitions() const {
	if (levels.num_of_levels == 1) { return false; }
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) {
			for (const State target : entry.targets) {
				Level target_level{levels[target]};
				if (target_level == 0) { target_level += static_cast<Level>(levels.num_of_levels); }
				if (target_level - levels[source] != 1) { return true; }
			}
		}
	}
	return false;
}

NftIntv& NftIntv::unify_initial(const bool force_new_state) & {
	*this = from_nft(to_nft().unify_initial(force_new_state));
	return *this;
}

NftIntv& NftIntv::unify_final(const bool force_new_state) & {
	*this = from_nft(to_nft().unify_final(force_new_state));
	return *this;
}

bool NftIntv::is_deterministic() const { return to_nft().is_deterministic(); }

bool NftIntv::is_complete(const std::span<const Interval> alphabet) const {
	const std::vector<Interval> symbols{alphabet_or_used(*this, alphabet)};
	return to_nft().is_complete(expand_symbols(symbols));
}

bool NftIntv::is_universal(const std::span<const Interval> alphabet, Run* const cex, const ParameterMap& params) const {
	const std::vector<Interval> symbols{alphabet_or_used(*this, alphabet)};
	const AlphabetPartition partition{{*this}, symbols};
	const EnumAlphabet numbered_alphabet{partition.to_numbers(symbols)};
	const bool universal{partition.to_nft(*this).is_universal(numbered_alphabet, cex, params)};
	if (!universal && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return universal;
}

StateSet NftIntv::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	return to_nft().mk_epsilon_closure(source_states, epsilons);
}

StateSet NftIntv::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
) const {
	return to_nft().mk_epsilon_closure(source_states, epsilons, workspace);
}

void NftIntv::remove_epsilon(const Symbol epsilon) {
	const Interval epsilon_class{epsilon};
	const AlphabetPartition partition{{*this}, {&epsilon_class, 1}};
	Nft numbered{partition.to_nft(*this)};
	numbered.remove_epsilon(partition.number(epsilon));
	*this = partition.from_nft(numbered);
}

NftIntv& NftIntv::concatenate(const NftIntv& aut) & {
	MATA_ASSERT(levels.num_of_levels == aut.levels.num_of_levels);
	Nft expanded{to_nft()};
	expanded.concatenate(aut.to_nft());
	*this = from_nft(expanded);
	return *this;
}

NftIntv& NftIntv::concatenate(NftIntv&& aut) & {
	if (this == &aut) { return concatenate(std::as_const(aut)); }
	const size_t aut_num_of_levels{aut.levels.num_of_levels};
	Nft expanded{to_nft()};
	Nft expanded_aut{aut.to_nft()};
	expanded.concatenate(std::move(expanded_aut));
	*this = from_nft(expanded);
	aut = NftIntv::with_levels(aut_num_of_levels);
	return *this;
}

NftIntv& NftIntv::unite_nondet_with(const NftIntv& aut) & {
	MATA_ASSERT(levels.num_of_levels == aut.levels.num_of_levels);
	if (this == &aut) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = aut;
		return *this;
	}
	if (aut.final.empty() || aut.initial.empty()) { return *this; }

	const size_t num_states_this{num_of_states()};
	const size_t num_states_aut{aut.num_of_states()};
	mata::check_num_of_states(num_states_this + num_states_aut);
	delta.allocate(num_states_this);
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		IntervalPost& shifted{delta.mutable_post(static_cast<State>(num_states_this + source))};
		for (const auto& entry : aut.delta[source]) {
			Targets targets;
			targets.reserve(entry.targets.size());
			for (const State target : entry.targets) {
				targets.push_back(static_cast<State>(num_states_this + target));
			}
			shifted.append(entry.interval(), std::move(targets));
		}
	}
	for (const State state : aut.initial) { initial.insert(static_cast<State>(num_states_this + state)); }
	for (const State state : aut.final) { final.insert(static_cast<State>(num_states_this + state)); }
	levels.resize(num_states_this);
	levels.resize(num_states_this + num_states_aut, DEFAULT_LEVEL);
	std::copy_n(
		aut.levels.begin(), std::min(aut.levels.size(), num_states_aut),
		levels.begin() + static_cast<std::ptrdiff_t>(num_states_this)
	);
	return *this;
}

NftIntv& NftIntv::unite_nondet_with(NftIntv&& aut) & {
	MATA_ASSERT(levels.num_of_levels == aut.levels.num_of_levels);
	if (this == &aut) { return *this; }
	const size_t aut_num_of_levels{aut.levels.num_of_levels};
	if (final.empty() || initial.empty()) {
		*this = std::move(aut);
	} else {
		unite_nondet_with(std::as_const(aut));
	}
	aut = NftIntv::with_levels(aut_num_of_levels);
	return *this;
}

NftIntv NftIntv::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Symbol abstract_symbol) const {
	return get_one_letter_aut(levels_to_keep, Interval{abstract_symbol});
}

NftIntv NftIntv::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Interval abstract_interval) const {
	NftIntv result{with_levels(levels, num_of_states(), initial, final)};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		if (levels_to_keep.contains(levels[source])) {
			result.delta.mutable_post(source) = delta[source];
			continue;
		}
		Targets targets;
		for (const auto& entry : delta[source]) {
			if (entry.interval().is_epsilon()) {
				for (const State target : entry.targets) { result.delta.add(source, entry.interval(), target); }
			} else {
				targets.insert(entry.targets.span());
			}
		}
		for (const State target : targets) { result.delta.add(source, abstract_interval, target); }
	}
	return result;
}

void NftIntv::unwind_jumps_inplace(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) {
	*this = unwind_jumps(dont_care_symbol_replacements, jump_mode);
}

NftIntv NftIntv::unwind_jumps(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	const AlphabetPartition partition{{*this}, symbol_runs(dont_care_symbol_replacements)};
	Nft numbered{partition.to_nft(*this)};
	numbered.unwind_jumps_inplace(partition.to_numbers(dont_care_symbol_replacements), jump_mode);
	return partition.from_nft(numbered);
}

void NftIntv::unwind_jumps(
	NftIntv& result, const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	result = unwind_jumps(dont_care_symbol_replacements, jump_mode);
}

std::string
	NftIntv::print_to_dot(const bool decode_ascii_chars, const bool use_intervals, const int max_label_length) const {
	std::stringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
	return output.str();
}

void NftIntv::print_to_dot(
	std::ostream& output, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	const auto translate = [&](const Symbol symbol) -> std::string {
		if (symbol == EPSILON) { return "<eps>"; }
		if (symbol == DONT_CARE) { return "<dntcr>"; }
		if (!decode_ascii_chars) { return std::to_string(symbol); }
		if (symbol < 33 || symbol >= 127) { return "<" + std::to_string(symbol) + ">"; }
		switch (symbol) {
			case '"':
				return "\\\"";
			case '\\':
				return "\\\\";
			default:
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
		label.pop_back();
		return label;
	};

	const size_t state_count{std::max(num_of_states(), levels.size())};
	BoolVector is_state_drawn(state_count, false);
	output << "digraph finiteAutomaton {\nnode [shape=circle];\n";
	for (const State state : final) {
		is_state_drawn[state] = true;
		output << state << " [shape=doublecircle];\n";
	}
	std::vector<std::pair<State, Interval>> target_intervals;
	std::vector<Interval> intervals;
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
		for (auto move{target_intervals.begin()}; move != target_intervals.end();) {
			const State target{move->first};
			intervals.clear();
			for (; move != target_intervals.end() && move->first == target; ++move) {
				const Interval interval{move->second};
				if (!intervals.empty() && intervals.back().hi < DONT_CARE && interval.lo < DONT_CARE &&
					uint64_t{intervals.back().hi} + 1 == interval.lo) {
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
			const std::string hover{
				mata::utils::replace_all(mata::utils::replace_all(label, "<", "&lt;"), ">", "&gt;")
			};
			if (max_label_length > 0 && label.length() > static_cast<size_t>(max_label_length)) {
				label.replace(static_cast<size_t>(max_label_length), std::string::npos, "...");
				output << source << " -> " << target << " [label=\"" << label << "\", tooltip=\"" << hover << "\"];\n";
			} else {
				output << source << " -> " << target << " [label=\"" << label << "\"];\n";
			}
		}
	}
	for (State state{0}; state < state_count; ++state) {
		if (!is_state_drawn[state]) { output << state << " [shape=circle];\n"; }
	}
	output << "node [shape=none, label=\"\"];\nforcelabels=true;\n";
	for (State state{0}; state < levels.size(); ++state) {
		output << state << " [label=\"" << state << ":" << levels[state] << "\"];\n";
	}
	for (const State state : initial) { output << "i" << state << " -> " << state << ";\n"; }
	output << "}\n" << std::flush;
}

void NftIntv::print_to_dot(
	const std::string& filename, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
}

StateSet NftIntv::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	return to_nft().post(states, symbol, epsilon_closure_opt);
}

StateSet NftIntv::post(
	const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
) const {
	return to_nft().post(states, symbol, epsilon_closure_opt, workspace);
}

StateSet NftIntv::post(
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode
) const {
	return to_nft().post(states, symbol, symbol_level, epsilon_closure_opt, jump_mode);
}

StateSet NftIntv::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const BoolVector& use_level,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode,
	const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config
) const {
	return to_nft().post(
		states, level_words, use_level, visited_zero_level_states, epsilon_closure_after, jump_mode,
		is_early_exit_config
	);
}

StateSet NftIntv::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const std::vector<Level>& word_levels,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode
) const {
	return to_nft().post(states, level_words, word_levels, visited_zero_level_states, epsilon_closure_after, jump_mode);
}

bool NftIntv::is_in_lang(
	const Run& run, const bool match_prefix, const JumpMode jump_mode, const bool has_epsilon_cycles
) const {
	return to_nft().is_in_lang(run, match_prefix, jump_mode, has_epsilon_cycles);
}

bool NftIntv::is_in_lang_by_levels(
	const std::vector<Word>& level_words,
	const bool match_prefix,
	const JumpMode jump_mode,
	const bool has_epsilon_cycles
) const {
	return to_nft().is_in_lang_by_levels(level_words, match_prefix, jump_mode, has_epsilon_cycles);
}

std::pair<Run, bool> NftIntv::get_word_for_path(const Run& run) const {
	if (run.path.empty()) { return {{}, true}; }
	Run result;
	Level current_level{levels[run.path[0]]};
	for (size_t index{1}; index < run.path.size(); ++index) {
		const State source{run.path[index - 1]};
		const State target{run.path[index]};
		const auto entry{std::ranges::find_if(delta[source], [target](const IntervalPost::Entry& candidate) {
			return candidate.targets.contains(target);
		})};
		if (entry == delta[source].end()) { return {{}, false}; }
		const Level next_level{levels[target]};
		if (current_level == 0 && next_level == 0) {
			for (size_t count{0}; count < levels.num_of_levels; ++count) { result.word.push_back(entry->lo); }
		} else {
			for (Level level{current_level}; level != next_level; level = levels.next_level_after(level)) {
				result.word.push_back(entry->lo);
			}
			result.word.push_back(entry->lo);
		}
		current_level = next_level;
	}
	return {result, true};
}

StateSet NftIntv::read_word(const Run& run, const JumpMode jump_mode) const {
	return to_nft().read_word(run, jump_mode);
}

StateSet NftIntv::read_word_by_levels(const std::vector<Word>& level_words, const JumpMode jump_mode) const {
	return to_nft().read_word_by_levels(level_words, jump_mode);
}

std::vector<Word> NftIntv::mk_level_word_from_word(const Word& word) const {
	if (word.size() % levels.num_of_levels != 0) {
		throw std::invalid_argument(
			"NftIntv::mk_level_word_from_word: word length is not a multiple of the number of levels"
		);
	}
	std::vector<Word> level_words(levels.num_of_levels);
	Level level{0};
	for (const Symbol symbol : word) {
		level_words[level].push_back(symbol);
		level = levels.next_level_after(level);
	}
	return level_words;
}

Word NftIntv::mk_word_from_level_word(const std::vector<Word>& level_words) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument("NftIntv::mk_word_from_level_word: wrong number of level words");
	}
	size_t length{0};
	for (const Word& word : level_words) { length += word.size(); }
	Word result;
	result.reserve(length);
	for (const Word& word : level_words) { result.insert(result.end(), word.begin(), word.end()); }
	return result;
}

std::set<std::vector<Interval>>
	NftIntv::get_words(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	NumberedNft numbered{numbered_nft_for_words(*this)};
	std::set<std::vector<Interval>> result;
	for (const Word& word : numbered.nft.get_words(max_length, jump_mode)) {
		result.insert(interval_word(numbered.partition, word));
	}
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<std::vector<Interval>>
	NftIntv::get_words_lazy(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	NumberedNft numbered{numbered_nft_for_words(*this)};
	for (const Word& word : numbered.nft.get_words_lazy(max_length, jump_mode)) {
		co_yield interval_word(numbered.partition, word);
	}
}
MATA_GENERATOR_COROUTINE_END
#endif

template <typename NfaIntv>
NftIntv NftIntv::apply(
	const NfaIntv& nfa, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	std::vector<Interval> nfa_intervals{};
	for (State source{0}; source < nfa.delta.num_of_states(); ++source) {
		for (const auto& entry : nfa.delta[source].entries()) { nfa_intervals.push_back(entry.interval()); }
	}
	const AlphabetPartition partition{{*this}, nfa_intervals};
	return partition.from_nft(
		partition.to_nft(*this).apply(partition.to_nfa(nfa), level_to_apply_on, project_out_applied_level, jump_mode)
	);
}

template NftIntv NftIntv::apply<nfaintv::NfaIntv>(const nfaintv::NfaIntv&, Level, bool, JumpMode) const;

NftIntv NftIntv::apply(
	const Word& word, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	// Each symbol of the word gets a class of its own, so that the numbered word reads exactly it.
	std::vector<Interval> word_symbols{};
	word_symbols.reserve(word.size());
	for (const Symbol symbol : word) { word_symbols.push_back(Interval{symbol}); }
	const AlphabetPartition partition{{*this}, word_symbols};
	return partition.from_nft(partition.to_nft(*this).apply(
		partition.to_number_word(word), level_to_apply_on, project_out_applied_level, jump_mode
	));
}

nfa::Nfa NftIntv::to_nfa_update_copy(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	const AlphabetPartition partition{{*this}, symbol_runs(dont_care_symbol_replacements)};
	return partition.expand(
		partition.to_nft(*this).to_nfa_update_copy(partition.to_numbers(dont_care_symbol_replacements), jump_mode)
	);
}

nfa::Nfa NftIntv::to_nfa_update_move(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) {
	nfa::Nfa result{to_nfa_update_copy(dont_care_symbol_replacements, jump_mode)};
	clear();
	return result;
}

bool NftIntv::make_complete(
	const std::span<const Interval> alphabet, const std::optional<std::vector<State>>& sink_states
) {
	const std::vector<Interval> symbols{alphabet_or_used(*this, alphabet)};
	Nft expanded{to_nft()};
	const bool result{expanded.make_complete(expand_symbols(symbols), sink_states)};
	*this = from_nft(expanded);
	return result;
}

std::vector<std::vector<Interval>> NftIntv::get_used_intervals() const {
	std::vector<std::vector<Interval>> result(levels.num_of_levels);
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) { result[levels[source]].push_back(entry.interval()); }
	}
	for (std::vector<Interval>& intervals : result) { intervals = normalized_intervals(std::move(intervals)); }
	return result;
}

std::vector<Interval> NftIntv::get_used_intervals(const Level level) const {
	std::vector<Interval> result;
	for (State source{0}; source < delta.num_of_states(); ++source) {
		if (levels[source] != level) { continue; }
		for (const auto& entry : delta[source]) { result.push_back(entry.interval()); }
	}
	return normalized_intervals(std::move(result));
}
