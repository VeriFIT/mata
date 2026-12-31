/** @file
 * @brief Member operations of interval NFTs.
 *
 * Operations that need the same symbols in all the transitions they compare run on the NFT numbered by an
 *  @c AlphabetPartition, and the result is converted back.
 */

#include "mata/nftintv/nftintv.hh"

#include "../combine.hh"
#include "../ffi/bridge/nft.hh"
#include "../ffi/bridge/printing.hh"
#include "../ffi/bridge/run.hh"
#include "../ffi/check.hh"
#include "../ffi/text.hh"
#include "../nft/post.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"
#include "mata/nftintv/partition.hh"
#include "mata/utils/assert.hh"

#include <algorithm>
#include <fstream>
#include <functional>
#include <optional>
#include <set>
#include <span>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using mata::BoolVector;
using mata::EnumAlphabet;
using mata::nft::Nft;
namespace nfa = mata::nfa;
namespace nfaintv = mata::nfaintv;
namespace nft = mata::nft;

namespace {

/// Each symbol of @p word as an interval.
std::vector<Interval> to_intervals(const mata::Word& word) { return {word.begin(), word.end()}; }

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

/// The classes of @p partition whose numbers are the symbols of @p word.
std::vector<Interval> interval_word(const AlphabetPartition& partition, const Word& word) {
	std::vector<Interval> result;
	result.reserve(word.size());
	for (const Symbol symbol : word) { result.push_back(partition.interval(symbol)); }
	return result;
}

} // namespace

const Targets& NftIntv::post(const State state, const Symbol symbol) const {
	static const Targets no_targets{};
	const Targets* const targets{delta[state].find(symbol)};
	return targets != nullptr ? *targets : no_targets;
}

State NftIntv::insert_word(const State source, const Word& word, const State target) {
	return add_transition_by_levels(source, to_intervals(word), target);
}

State NftIntv::insert_word(const State source, const Word& word) {
	return add_transition_by_levels(source, to_intervals(word));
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
	if (!intervals.empty()) { add_state(std::max(source, target)); }

	State end{target};
	ffi::check(ffi::nft_insert_word(*this, source, intervals, std::optional{target}, end));
	return end;
}

State NftIntv::add_transition_by_levels(const State source, const std::span<const Interval> intervals) {
	if (!intervals.empty() && num_of_states() <= source) { add_state(source); }

	State end{source};
	ffi::check(ffi::nft_insert_word(*this, source, intervals, std::optional<State>{}, end));
	return end;
}

State NftIntv::add_transition_with_length(
	const State source, const Interval interval, const size_t length, const JumpMode jump_mode
) {
	State end{source};
	ffi::check(ffi::nft_insert_transition_of_length(*this, source, interval, length, jump_mode, end));
	return end;
}

void NftIntv::add_transition_with_same_level_targets(
	const State source, const Interval interval, const StateSet& targets, const JumpMode jump_mode
) {
	ffi::check(ffi::nft_insert_transitions(*this, source, interval, targets, jump_mode));
}

State NftIntv::insert_word_by_levels(
	const State source, const std::vector<Word>& word_parts_on_levels, const State target
) {
	State end{target};
	const std::vector<ffi::SymbolList> words(word_parts_on_levels.begin(), word_parts_on_levels.end());
	ffi::check(ffi::nft_insert_words(*this, source, words, std::optional{target}, end));
	return end;
}

State NftIntv::insert_word_by_levels(const State source, const std::vector<Word>& word_parts_on_levels) {
	State end{source};
	const std::vector<ffi::SymbolList> words(word_parts_on_levels.begin(), word_parts_on_levels.end());
	ffi::check(ffi::nft_insert_words(*this, source, words, std::optional<State>{}, end));
	return end;
}

NftIntv& NftIntv::insert_identity(const State state, const Interval interval, const JumpMode jump_mode) {
	return insert_identity(state, std::span{&interval, 1}, jump_mode);
}

NftIntv&
	NftIntv::insert_identity(const State state, const std::span<const Interval> intervals, const JumpMode jump_mode) {
	add_state(state);
	const std::vector<Interval> used{intervals.empty() ? get_used_intervals(levels[state]) : std::vector<Interval>{}};
	ffi::check(ffi::nft_insert_identity(*this, state, intervals.empty() ? used : intervals, jump_mode));
	return *this;
}

bool NftIntv::contains_jump_transitions() const {
	bool contains_jumps{false};
	ffi::check(ffi::nft_contains_jumps(*this, contains_jumps));
	return contains_jumps;
}

NftIntv& NftIntv::unify_initial(const bool force_new_state) & {
	if (force_new_state || initial.size() > 1) { ffi::check(ffi::nft_add_unified_initial(*this)); }
	return *this;
}

NftIntv& NftIntv::unify_final(const bool force_new_state) & {
	if (force_new_state || final.size() > 1) { ffi::check(ffi::nft_add_unified_final(*this)); }
	return *this;
}

bool NftIntv::is_deterministic() const {
	bool is_deterministic{false};
	ffi::check(ffi::nft_is_deterministic(*this, is_deterministic));
	return is_deterministic;
}

bool NftIntv::is_complete(const std::span<const Interval> alphabet) const {
	bool is_complete{false};
	ffi::check(ffi::nft_is_complete(*this, alphabet, is_complete));
	return is_complete;
}

bool NftIntv::is_universal(const std::span<const Interval> alphabet, Run* const cex, const ParameterMap& params) const {
	const std::vector<Interval> used{
		alphabet.empty() ? mata::nftintv::get_used_intervals(*this) : std::vector<Interval>{}
	};
	const std::span<const Interval> symbols{alphabet.empty() ? used : alphabet};
	const AlphabetPartition partition{{*this}, symbols};
	const EnumAlphabet numbered_alphabet{partition.to_numbers(symbols)};
	const bool universal{partition.to_nft(*this).is_universal(numbered_alphabet, cex, params)};
	if (!universal && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return universal;
}

StateSet NftIntv::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	std::vector<State> closure{};
	ffi::check(ffi::epsilon_closure(*this, source_states, epsilons, closure));
	return StateSet{utils::sorted_unique, std::move(closure)};
}

StateSet NftIntv::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, [[maybe_unused]] PostWorkspace& workspace
) const {
	return mk_epsilon_closure(source_states, epsilons);
}

NftIntv& NftIntv::remove_epsilon(const Symbol epsilon) & {
	ffi::check(ffi::nft_remove_epsilon(*this, epsilon));
	return *this;
}

NftIntv& NftIntv::unite_nondet_with(const NftIntv& aut) & {
	if (this == &aut) { return *this; }
	return unite_nondet_with(NftIntv{aut});
}

NftIntv& NftIntv::unite_nondet_with(NftIntv&& aut) & {
	if (this != &aut) { mata::internal::unite_nondet(*this, aut); }
	return *this;
}

NftIntv NftIntv::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Symbol abstract_symbol) const {
	return get_one_letter_aut(levels_to_keep, Interval{abstract_symbol});
}

NftIntv NftIntv::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Interval abstract_interval) const {
	const std::vector<Level> kept(levels_to_keep.begin(), levels_to_keep.end());
	NftIntv result{};
	ffi::check(ffi::nft_one_letter(*this, kept, abstract_interval, result));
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
	std::ostringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
	return std::move(output).str();
}

void NftIntv::print_to_dot(
	std::ostream& output, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	const ffi::DotOptions options{
		.decodes_ascii = decode_ascii_chars, .uses_intervals = use_intervals, .max_label_len = max_label_length
	};
	ffi::Output target{output};
	target.finish(ffi::nft_write_dot(*this, options, target));
}

void NftIntv::print_to_dot(
	const std::string& filename, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
}

StateSet NftIntv::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	return nft::internal::post_symbol(*this, states, symbol, epsilon_closure_opt);
}

StateSet NftIntv::post(
	const StateSet& states,
	const Symbol symbol,
	const EpsilonClosureOpt epsilon_closure_opt,
	[[maybe_unused]] PostWorkspace& workspace
) const {
	return post(states, symbol, epsilon_closure_opt);
}

StateSet NftIntv::post(
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode
) const {
	return nft::internal::post_on_level(*this, states, symbol, symbol_level, epsilon_closure_opt, jump_mode);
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
	return nft::internal::post_words(
		*this, states, level_words, use_level, visited_zero_level_states, epsilon_closure_after, jump_mode,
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
	return nft::internal::post_words_of(
		*this, states, level_words, word_levels, visited_zero_level_states, epsilon_closure_after, jump_mode
	);
}

bool NftIntv::is_in_lang(
	const Run& run, const bool match_prefix, const JumpMode jump_mode, [[maybe_unused]] const bool has_epsilon_cycles
) const {
	Word storage{};
	return nft::internal::accepts_words(
		*this, nft::internal::split_to_tapes(*this, run.word, storage), match_prefix, jump_mode
	);
}

bool NftIntv::is_in_lang_by_levels(
	const std::vector<Word>& level_words,
	const bool match_prefix,
	const JumpMode jump_mode,
	[[maybe_unused]] const bool has_epsilon_cycles
) const {
	return nft::internal::accepts_words(
		*this, nft::internal::to_tape_words(level_words, levels.num_of_levels), match_prefix, jump_mode
	);
}

std::pair<Run, bool> NftIntv::get_word_for_path(const Run& run) const {
	std::optional<Word> word{};
	ffi::check(ffi::nft_word_for_path(*this, run.path, word));
	const bool is_found{word.has_value()};
	return {{.word = std::move(word).value_or(Word{})}, is_found};
}

StateSet NftIntv::read_word(const Run& run, const JumpMode jump_mode) const {
	Word storage{};
	return nft::internal::read_words(*this, nft::internal::split_to_tapes(*this, run.word, storage), jump_mode);
}

StateSet NftIntv::read_word_by_levels(const std::vector<Word>& level_words, const JumpMode jump_mode) const {
	return nft::internal::read_words(*this, nft::internal::to_tape_words(level_words, levels.num_of_levels), jump_mode);
}

std::vector<Word> NftIntv::mk_level_word_from_word(const Word& word) const {
	return nft::internal::split_by_levels(*this, word);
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
	const AlphabetPartition partition{{*this}, {}, JumpClasses::Labels};
	std::set<std::vector<Interval>> result;
	for (const Word& word : partition.to_nft(*this).get_words(max_length, jump_mode)) {
		result.insert(interval_word(partition, word));
	}
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
namespace {
/// Owns what it walks over, as the generator can outlive the transducer.
std::generator<std::vector<Interval>> generate_words(
	const AlphabetPartition partition, Nft numbered, const std::optional<size_t> max_length, const JumpMode jump_mode
) {
	for (const Word& word : std::move(numbered).get_words_lazy(max_length, jump_mode)) {
		co_yield interval_word(partition, word);
	}
}
} // namespace

std::generator<std::vector<Interval>>
	NftIntv::get_words_lazy(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	const AlphabetPartition partition{{*this}, {}, JumpClasses::Labels};
	return generate_words(partition, partition.to_nft(*this), max_length, jump_mode);
}
MATA_GENERATOR_COROUTINE_END
#endif

namespace {
/// As @c nft::Nft::apply() with @c JumpMode::RepeatSymbol: the composition of the one-level @p input on its level 0
///  with @p aut on @p level_to_apply_on, natively when @p aut has identity jumps; @c std::nullopt elsewhere.
std::optional<NftIntv> apply_identity_jumps(
	const NftIntv& input, const NftIntv& aut, const Level level_to_apply_on, const bool project_out_applied_level
) {
	return algorithms::compose_identity_jumps(
		input, aut, 0, level_to_apply_on, project_out_applied_level,
		project_out_applied_level ? CompositionNormalization::Trim : CompositionNormalization::Auto
	);
}
} // namespace

template <typename NfaIntv>
NftIntv NftIntv::apply(
	const NfaIntv& nfa, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	if (jump_mode == JumpMode::RepeatSymbol && contains_jump_transitions()) {
		const NftIntv input{NftIntv::with_levels(
			Levels{1, nfa.num_of_states(), DEFAULT_LEVEL}, Delta{nfa.delta}, nfa.initial, nfa.final
		)};
		if (std::optional<NftIntv> result{
				apply_identity_jumps(input, *this, level_to_apply_on, project_out_applied_level)
			}) {
			return std::move(*result);
		}
	}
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
	if (jump_mode == JumpMode::RepeatSymbol && contains_jump_transitions()) {
		const auto last{static_cast<State>(word.size())};
		NftIntv input{NftIntv::with_levels(Levels{1, word.size() + 1, DEFAULT_LEVEL}, word.size() + 1, {0}, {last})};
		for (State state{0}; state < word.size(); ++state) { input.add_transition(state, word[state], state + 1); }
		if (std::optional<NftIntv> result{
				apply_identity_jumps(input, *this, level_to_apply_on, project_out_applied_level)
			}) {
			return std::move(*result);
		}
	}
	// Each symbol of the word gets a class of its own, so that the numbered word reads exactly it.
	const AlphabetPartition partition{{*this}, to_intervals(word)};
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
	if (num_of_states() == 0) { return false; }

	const ffi::StateList sinks{sink_states ? ffi::StateList{*sink_states} : ffi::StateList{}};
	bool is_changed{false};
	ffi::check(ffi::nft_make_complete(*this, alphabet, sinks, is_changed));
	return is_changed;
}

std::vector<std::vector<Interval>> NftIntv::get_used_intervals() const {
	nft::internal::check_num_of_items(levels.num_of_levels);
	std::vector<std::vector<Interval>> result{};
	result.reserve(levels.num_of_levels);
	for (Level level{0}; level < levels.num_of_levels; ++level) { result.push_back(get_used_intervals(level)); }
	return result;
}

std::vector<Interval> NftIntv::get_used_intervals(const Level level) const {
	return mata::nftintv::get_used_intervals(*this, level);
}
