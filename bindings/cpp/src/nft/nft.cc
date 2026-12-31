/** @file
 * @brief Methods for NFTs.
 */

#include <algorithm>
#include <fstream>
#include <optional>
#include <ranges>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nfa/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/sparse-set.hh"
#include "nft-internal.hh"
#include "post.hh"

#include "../ffi/bridge/nft.hh"
#include "../ffi/bridge/printing.hh"
#include "../ffi/bridge/product.hh"
#include "../ffi/bridge/run.hh"
#include "../ffi/check.hh"
#include "../ffi/text.hh"

using namespace mata::utils;
using namespace mata::nft;
using mata::BoolVector;
using mata::Symbol;
using mata::Word;

const std::string mata::nft::TYPE_NFT = "NFT";

namespace {
/// The level of @p state, which is the default one if @p levels are too few.
Level level_of(const Levels& levels, const State state) {
	return state < levels.size() ? levels[state] : DEFAULT_LEVEL;
}
} // namespace

Levels::Levels(const size_t num_of_levels, const size_t count, const Level value)
	: super(count, value),
	  num_of_levels{num_of_levels} {
	MATA_ASSERT(value < num_of_levels, "Levels::Levels: level is out of range of the set number of levels.");
}

Levels::Levels(const size_t num_of_levels, const std::initializer_list<Level> levels)
	: super{levels},
	  num_of_levels{num_of_levels} {
	MATA_ASSERT(check_levels_in_range_(), "Levels::Levels: level is out of range of the set number of levels.");
}

Levels& Levels::operator=(const std::initializer_list<Level> other) {
	super::operator=(other);
	num_of_levels = num_of_levels_used().value_or(DEFAULT_NUM_OF_LEVELS);
	return *this;
}

Levels& Levels::operator=(const std::vector<Level>& levels) {
	assign(levels.begin(), levels.end());
	num_of_levels = num_of_levels_used().value_or(DEFAULT_NUM_OF_LEVELS);
	return *this;
}

void Levels::swap(std::vector<Level>& levels) {
	const std::vector<Level> old_levels(begin(), end());
	assign(levels.begin(), levels.end());
	levels = old_levels;
}

Levels& Levels::set(const State state, const Level level) {
	MATA_ASSERT(level < num_of_levels, "Levels::set: level is out of range of the set number of levels.");
	if (state == size()) {
		push_back(level);
		return *this;
	}
	if (size() < state) { resize(nfa::num_of_states_for(state), DEFAULT_LEVEL); }
	(*this)[state] = level;
	return *this;
}

Levels& Levels::set(const std::vector<Level>& levels) {
	assign(levels.begin(), levels.end());
	MATA_ASSERT(check_levels_in_range_(), "Levels::set: level is out of range of the set number of levels.");
	return *this;
}

void Levels::append(const Levels& levels_vector) {
	insert(end(), levels_vector.begin(), levels_vector.end());
	MATA_ASSERT(check_levels_in_range_(), "Levels::append: level is out of range of the set number of levels.");
}

std::vector<Level> Levels::get_levels_of(const SparseSet<State>& states) const {
	std::vector<Level> result;
	result.reserve(states.size());
	for (const State state : states) { result.push_back((*this)[state]); }
	return result;
}

std::vector<Level> Levels::get_levels_of(const StateSet& states) const {
	std::vector<Level> result;
	result.reserve(states.size());
	for (const State state : states) { result.push_back((*this)[state]); }
	return result;
}

std::optional<Level> Levels::get_minimal_level_of(const StateSet& states, Ordering::Compare levels_ordering) const {
	if (states.empty()) { return std::nullopt; }
	auto levels = states | std::views::transform([&](const State& state) { return (*this)[state]; });
	return std::ranges::min(levels, std::move(levels_ordering));
}

std::optional<Level> Levels::get_minimal_next_level_of(const StateSet& states) const {
	return get_minimal_level_of(states, Ordering::Next);
}

bool Levels::can_follow(const Level source_level, const Level target_level) {
	return source_level < target_level || target_level == 0;
}

bool Levels::can_follow_for_states(const State source, const State target) const {
	return can_follow((*this)[source], (*this)[target]);
}

size_t Nft::num_of_states_with_level(const Level level) const { return levels.count(level); }

Nft& Nft::trim(StateRenaming* state_renaming) & { return internal::trim(*this, state_renaming); }

Nft& Nft::trim_reachable(StateRenaming* state_renaming) & {
	MATA_ASSERT(get_reachable_states().size() == num_of_states(), "trim_reachable(): every state must be reachable");
	std::vector<State> old_states{};
	ffi::check(ffi::nft_trim_reachable(*this, old_states));
	if (state_renaming != nullptr) { mata::internal::rename_from(old_states, *state_renaming); }
	return *this;
}

Nft& Nft::remove_epsilon(const Symbol epsilon) & {
	ffi::check(ffi::nft_remove_epsilon(*this, epsilon));
	return *this;
}

std::string Nft::print_to_dot(
	const bool decode_ascii_chars, const bool use_intervals, const int max_label_length, const Alphabet* alphabet
) const {
	std::ostringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
	return std::move(output).str();
}

void Nft::print_to_dot(
	std::ostream& output,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	const ffi::DotOptions options{
		.decodes_ascii = decode_ascii_chars, .uses_intervals = use_intervals, .max_label_len = max_label_length
	};
	ffi::SymbolNamer names{alphabet, alphabets.get()};
	ffi::Output target{output};
	const ffi::Status status{ffi::nft_write_dot(*this, names, options, target)};
	names.check();
	target.finish(status);
}

void Nft::print_to_dot(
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

std::string Nft::print_to_mata() const {
	std::ostringstream output;
	print_to_mata(output);
	return std::move(output).str();
}

void Nft::print_to_mata(std::ostream& output) const {
	ffi::SymbolNamer names{nullptr, alphabets.get()};
	ffi::Output target{output};
	const ffi::Status status{ffi::nft_write_mata(*this, names, target)};
	names.check();
	target.finish(status);
}

void Nft::print_to_mata(const std::string& filename) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_mata(output);
}

Nft Nft::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Symbol abstract_symbol) const {
	const std::vector<Level> kept(levels_to_keep.begin(), levels_to_keep.end());
	Nft result;
	ffi::check(ffi::nft_one_letter(*this, kept, abstract_symbol, result));
	return result;
}

void Nft::get_one_letter_aut(Nft& result) const { result = get_one_letter_aut(); }

StateSet Nft::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	return internal::post_symbol(*this, states, symbol, epsilon_closure_opt);
}

StateSet Nft::post(
	const StateSet& states,
	const Symbol symbol,
	const EpsilonClosureOpt epsilon_closure_opt,
	[[maybe_unused]] PostWorkspace& workspace
) const {
	return post(states, symbol, epsilon_closure_opt);
}

void mata::nft::internal::validate_nft_levels(const Nft& nft, const char* const operation) {
	ffi::check(ffi::nft_check_levels(nft, std::string_view{operation}));
}

void Nft::unwind_jumps_inplace(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) {
	ffi::check(
		ffi::nft_unwind_jumps(*this, jump_mode, dont_care_symbol_replacements, std::string_view{"unwind_jumps_inplace"})
	);
}

Nft Nft::unwind_jumps(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) const {
	Nft result{*this};
	ffi::check(
		ffi::nft_unwind_jumps(result, jump_mode, dont_care_symbol_replacements, std::string_view{"unwind_jumps"})
	);
	return result;
}

void Nft::unwind_jumps(
	Nft& result, const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	result = unwind_jumps(dont_care_symbol_replacements, jump_mode);
}

void Nft::wind_jumps_inplace(const JumpMode jump_mode) { ffi::check(ffi::nft_wind_jumps(*this, jump_mode)); }

Nft Nft::wind_jumps(const JumpMode jump_mode) const {
	Nft result{*this};
	result.wind_jumps_inplace(jump_mode);
	return result;
}

StateSet Nft::post(
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode
) const {
	return internal::post_on_level(*this, states, symbol, symbol_level, epsilon_closure_opt, jump_mode);
}

StateSet Nft::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const BoolVector& use_level,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode,
	const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config
) const {
	return internal::post_words(
		*this, states, level_words, use_level, visited_zero_level_states, epsilon_closure_after, jump_mode,
		is_early_exit_config
	);
}

StateSet Nft::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const std::vector<Level>& word_levels,
	StateSet* visited_zero_level_states,
	const bool epsilon_closure_after,
	JumpMode jump_mode
) const {
	return internal::post_words_of(
		*this, states, level_words, word_levels, visited_zero_level_states, epsilon_closure_after, jump_mode
	);
}

Nft& Nft::operator=(Nft&& other) noexcept {
	if (this != &other) {
		Automaton::operator=(std::move(other));
		// Only the 'Automaton' base of 'other' has been moved from; its own members are intact.
		// NOLINTNEXTLINE(bugprone-use-after-move)
		levels = std::move(other.levels);
		alphabets = std::exchange(other.alphabets, nullptr);
	}
	return *this;
}

State Nft::add_state() {
	const State state{Automaton::add_state()};
	levels.set(state);
	return state;
}

State Nft::add_state(const State state) {
	// Do not reset the level of a state that is already in this NFT; only newly added states get the default level.
	if (state >= levels.size()) { levels.resize(nfa::num_of_states_for(state), DEFAULT_LEVEL); }
	return Automaton::add_state(state);
}

State Nft::add_state_with_level(const Level level) {
	const State state{Automaton::add_state()};
	levels.set(state, level);
	return state;
}

State Nft::add_state_with_level(const State state, const Level level) {
	levels.set(state, level);
	return Automaton::add_state(state);
}

State Nft::insert_word(const State source, const Word& word, const State target) {
	// Ensure both states exist in the NFT.
	if (!word.empty()) { add_state(std::max(source, target)); }

	State end{target};
	ffi::check(ffi::nft_insert_word(*this, source, word, std::optional{target}, end));
	return end;
}

State Nft::insert_word(const State source, const Word& word) {
	if (!word.empty() && num_of_states() <= source) { add_state(source); }

	State end{source};
	ffi::check(ffi::nft_insert_word(*this, source, word, std::optional<State>{}, end));
	return end;
}

State Nft::insert_word_by_levels(
	const State source, const std::vector<Word>& word_parts_on_levels, const State target
) {
	State end{target};
	const std::vector<ffi::SymbolList> words(word_parts_on_levels.begin(), word_parts_on_levels.end());
	ffi::check(ffi::nft_insert_words(*this, source, words, std::optional{target}, end));
	return end;
}

State Nft::insert_word_by_levels(const State source, const std::vector<Word>& word_parts_on_levels) {
	State end{source};
	const std::vector<ffi::SymbolList> words(word_parts_on_levels.begin(), word_parts_on_levels.end());
	ffi::check(ffi::nft_insert_words(*this, source, words, std::optional<State>{}, end));
	return end;
}

State Nft::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols, const State target) {
	return insert_word(source, symbols, target);
}

State Nft::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols) {
	return insert_word(source, symbols);
}

State Nft::add_transition_with_length(
	const State source, const Symbol symbol, const size_t length, const JumpMode jump_mode
) {
	State end{source};
	ffi::check(ffi::nft_insert_transition_of_length(*this, source, symbol, length, jump_mode, end));
	return end;
}

void Nft::add_transition_with_same_level_targets(
	State source, Symbol symbol, const StateSet& targets, JumpMode jump_mode
) {
	ffi::check(ffi::nft_insert_transitions(*this, source, symbol, targets, jump_mode));
}

void Nft::add_transition(
	const State source, const std::string& symbol_name, const State target, Alphabet* const alphabet
) {
	if (alphabet == nullptr && alphabets == nullptr) {
		throw std::runtime_error(
			"Nft::add_transition(): no alphabet available to translate symbol '" + symbol_name + "' for level " +
			std::to_string(level_of(levels, source))
		);
	}

	ffi::SymbolReader symbols{alphabet, alphabets.get()};
	symbols.check(ffi::nft_insert_named_transition(*this, source, symbol_name, target, symbols));
}

Nft& Nft::insert_identity(const State state, const std::vector<Symbol>& symbols, const JumpMode jump_mode) {
	if (symbols.empty()) { return *this; }

	add_state(state);
	ffi::check(ffi::nft_insert_identity(*this, state, symbols, jump_mode));
	return *this;
}

Nft& Nft::insert_identity(const State state, const Alphabet* alphabet, const JumpMode jump_mode) {
	return insert_identity(state, get_symbols_to_work_with(alphabet, level_of(levels, state)).to_vector(), jump_mode);
}

Nft& Nft::insert_identity(const State state, const Symbol symbol, const JumpMode jump_mode) {
	return insert_identity(state, std::vector{symbol}, jump_mode);
}

std::shared_ptr<const mata::Alphabet>
	Nft::resolve_alphabet(const Alphabet* const alphabet, const std::optional<Level> level) const {
	if (alphabet != nullptr) {
		return {alphabet, [](const Alphabet*) {}};
	}
	if (this->alphabets != nullptr) { return this->alphabets->for_level(level); }
	return {std::make_shared<mata::EnumAlphabet>(EnumAlphabet{delta.get_used_symbols()})};
}

OrdVector<Symbol>
	Nft::get_symbols_to_work_with(const Alphabet* const alphabet, const std::optional<Level> level) const {
	return mata::nft::get_symbols_to_work_with(*this, alphabet, level);
}

bool Nft::contains_jump_transitions() const {
	bool contains_jumps{false};
	ffi::check(ffi::nft_contains_jumps(*this, contains_jumps));
	return contains_jumps;
}

void Nft::clear() {
	Automaton::clear();
	levels.clear();
}

Nft& Nft::unify_initial(const bool force_new_state) & {
	if (force_new_state || initial.size() > 1) { ffi::check(ffi::nft_add_unified_initial(*this)); }
	return *this;
}

Nft& Nft::unify_final(const bool force_new_state) & {
	if (force_new_state || final.size() > 1) { ffi::check(ffi::nft_add_unified_final(*this)); }
	return *this;
}

bool Nft::is_deterministic() const {
	bool is_deterministic{false};
	ffi::check(ffi::nft_is_deterministic(*this, is_deterministic));
	return is_deterministic;
}

bool Nft::is_complete(const OrdVector<Symbol>& symbols) const {
	bool is_complete{false};
	ffi::check(ffi::nft_is_complete(*this, symbols, is_complete));
	return is_complete;
}

StateSet Nft::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	std::vector<State> closure{};
	ffi::check(ffi::epsilon_closure(*this, source_states, epsilons, closure));
	return StateSet{sorted_unique, std::move(closure)};
}

StateSet Nft::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, [[maybe_unused]] PostWorkspace& workspace
) const {
	return mk_epsilon_closure(source_states, epsilons);
}

void Nft::fill_alphabet(OnTheFlyAlphabet& alphabet_to_fill) const {
	// Distinct symbols only: a symbol used by n posts would otherwise be converted and hashed n times. DONT_CARE
	//  and EPSILON sort last and are no letters.
	const OrdVector<Symbol> used_symbols{delta.get_used_symbols()};
	for (const Symbol symbol : used_symbols) {
		if (symbol >= DONT_CARE) { break; }
		alphabet_to_fill.update_next_symbol_value(symbol);
		alphabet_to_fill.try_add_new_symbol(std::to_string(symbol), symbol);
	}
}

bool Nft::is_identical(const Nft& aut) const {
	// Nft's own is_identical() hides Automaton::is_identical() by name, so an unqualified call here
	//  would recurse into this very function instead of reaching the structural comparison.
	return levels.num_of_levels == aut.levels.num_of_levels && levels == aut.levels && Automaton::is_identical(aut);
}

bool mata::nft::internal::unwinding_changes(const Nft& nft, const OrdVector<Symbol>& dont_care_symbol_replacements) {
	bool is_unwound{false};
	ffi::check(ffi::nft_is_unwound(nft, dont_care_symbol_replacements, is_unwound));
	return !is_unwound;
}

mata::nfa::Nfa
	Nft::to_nfa_update_copy(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) const {
	internal::validate_nft_levels(*this, "to_nfa_update_copy");
	if (!internal::unwinding_changes(*this, dont_care_symbol_replacements)) { return to_nfa_copy(); }
	// Unwind a private copy and move it out instead of copying the unwound transducer once more.
	Nft unwound{*this};
	unwound.unwind_jumps_inplace(dont_care_symbol_replacements, jump_mode);
	return unwound.to_nfa_move();
}

mata::nfa::Nfa
	Nft::to_nfa_update_move(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) {
	unwind_jumps_inplace(dont_care_symbol_replacements, jump_mode);
	return to_nfa_move();
}

Nft Nft::apply(
	const mata::nfa::Nfa& nfa,
	const Level level_to_apply_on,
	const bool project_out_applied_level,
	const JumpMode jump_mode
) const {
	// A projected image is trimmed anyway; asking for it explicitly lets the composer race both directions, which
	//  matters for applying languages, where the forward composition can build orders of magnitude more dead states.
	return compose(
		Nft{nfa}, *this, 0, level_to_apply_on, project_out_applied_level, jump_mode, CompositionMode::Auto,
		project_out_applied_level ? CompositionNormalization::Trim : CompositionNormalization::Auto
	);
}

Nft Nft::apply(
	const Word& word, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	if (project_out_applied_level) {
		Nft result{};
		bool is_made{false};
		ffi::check(ffi::nft_apply_long_word(*this, word, level_to_apply_on, result, is_made));
		if (is_made) { return result; }
	}
	return apply(nfa::builder::create_single_word_nfa(word), level_to_apply_on, project_out_applied_level, jump_mode);
}

bool Nft::make_complete(const Alphabet* const alphabet, const std::optional<std::vector<State>>& sink_states) {
	return make_complete(get_symbols_to_work_with(alphabet), sink_states);
}

bool Nft::make_complete(const OrdVector<Symbol>& symbols, const std::optional<std::vector<State>>& sink_states) {
	if (num_of_states() == 0) { return false; }

	const ffi::StateList sinks{sink_states ? ffi::StateList{*sink_states} : ffi::StateList{}};
	bool is_changed{false};
	ffi::check(ffi::nft_make_complete(*this, symbols, sinks, is_changed));
	return is_changed;
}
