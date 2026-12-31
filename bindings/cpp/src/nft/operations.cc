/** @file
 * @brief Operations on Nondeterministic Finite Transducers (NFTs).
 */

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "../combine.hh"
#include "../ffi/bridge/determinize.hh"
#include "../ffi/bridge/nft.hh"
#include "../ffi/bridge/reduce.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../ffi/text.hh"
#include "../ffi/words.hh"
#include "../parameter.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/delta.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/detail/bitmap.hh"
#include "nft-internal.hh"
#include "post.hh"

using namespace mata::utils;
using namespace mata::nft;
using namespace mata::nfa;
using namespace mata;
using mata::Symbol;
using mata::ffi::WordWalk;

bool mata::nft::has_epsilon_cycle(const Nft& nft) {
	bool has_cycle{false};
	ffi::check(ffi::nft_has_epsilon_cycle(nft, has_cycle));
	return has_cycle;
}

Nft mata::nft::remove_epsilon(const Nft& aut, Symbol epsilon) { return Nft{aut}.remove_epsilon(epsilon); }

namespace {
/// The alphabets of @p nft without the ones of the levels for which @p is_kept is false.
std::shared_ptr<AlphabetLevels> kept_alphabets(const Nft& nft, const auto& is_kept) {
	if (nft.alphabets == nullptr || nft.alphabets->mode() == AlphabetLevels::Mode::Global) { return nft.alphabets; }

	std::vector<std::shared_ptr<Alphabet>> kept{};
	for (Level level{0}; level < nft.alphabets->size(); ++level) {
		if (is_kept(level)) { kept.push_back(nft.alphabets->at(level)); }
	}
	if (kept.size() == nft.alphabets->size()) { return nft.alphabets; }
	return std::make_shared<AlphabetLevels>(AlphabetLevels::multi_level_mode(std::move(kept)));
}
} // namespace

Nft mata::nft::project_out(const Nft& nft, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	Nft result{};
	ffi::check(ffi::nft_project_out(nft, levels_to_project, jump_mode, result));
	result.alphabets = kept_alphabets(nft, [&](const Level level) { return !levels_to_project.contains(level); });
	return result;
}

Nft mata::nft::project_out(const Nft& nft, const Level level_to_project, const JumpMode jump_mode) {
	return project_out(nft, utils::OrdVector{level_to_project}, jump_mode);
}

Nft mata::nft::project_to(const Nft& nft, const OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	Nft result{};
	ffi::check(ffi::nft_project_to(nft, levels_to_project, jump_mode, result));
	result.alphabets = kept_alphabets(nft, [&](const Level level) { return levels_to_project.contains(level); });
	return result;
}

Nft mata::nft::project_to(const Nft& nft, const Level level_to_project, const JumpMode jump_mode) {
	return project_to(nft, OrdVector<Level>{level_to_project}, jump_mode);
}

Nft mata::nft::insert_levels(
	const Nft& nft,
	const BoolVector& new_levels_mask,
	const std::vector<std::shared_ptr<Alphabet>>& new_level_alphabets,
	const JumpMode jump_mode
) {
	if (const auto num_of_new_levels = static_cast<size_t>(std::ranges::count(new_levels_mask, true));
		!new_level_alphabets.empty() && new_level_alphabets.size() != num_of_new_levels) {
		throw std::invalid_argument(
			"insert_levels(): new_level_alphabets must either be empty or have exactly one alphabet per "
			"newly-inserted level (expected " +
			std::to_string(num_of_new_levels) + ", got " + std::to_string(new_level_alphabets.size()) + ")"
		);
	}

	Nft result{};
	ffi::check(ffi::nft_insert_levels(nft, new_levels_mask, jump_mode, result));
	result.alphabets = nft.alphabets;

	if (new_levels_mask.size() != nft.levels.num_of_levels && nft.alphabets != nullptr &&
		nft.alphabets->mode() == AlphabetLevels::Mode::MultiLevel) {
		auto new_alphabets = std::make_shared<AlphabetLevels>(*nft.alphabets);
		size_t next_new_level_alphabet{0};
		for (size_t i{0}; i < new_levels_mask.size(); i++) {
			if (new_levels_mask[i]) {
				std::shared_ptr<Alphabet> alphabet_for_new_level{
					new_level_alphabets.empty() ? nullptr : new_level_alphabets[next_new_level_alphabet++]
				};
				new_alphabets->insert(
					new_alphabets->begin() + static_cast<std::ptrdiff_t>(i), std::move(alphabet_for_new_level)
				);
			}
		}
		result.alphabets = std::move(new_alphabets);
	}
	return result;
}

Nft mata::nft::insert_level(
	const Nft& nft, const Level new_level, std::shared_ptr<Alphabet> new_level_alphabet, const JumpMode jump_mode
) {
	Nft result{};
	ffi::check(ffi::nft_insert_level(nft, new_level, jump_mode, result));
	result.alphabets = nft.alphabets;

	if (nft.alphabets != nullptr && nft.alphabets->mode() == AlphabetLevels::Mode::MultiLevel) {
		auto new_alphabets = std::make_shared<AlphabetLevels>(*nft.alphabets);
		if (new_alphabets->size() < new_level) {
			// The levels between the last one and the new one are new too, but without an alphabet.
			internal::check_num_of_items(new_level);
			new_alphabets->resize(new_level);
		}
		new_alphabets->insert(
			new_alphabets->begin() + static_cast<std::ptrdiff_t>(new_level), std::move(new_level_alphabet)
		);
		result.alphabets = std::move(new_alphabets);
	}
	return result;
}

Nft nft::revert(const Nft& aut) {
	Nft result{};
	ffi::check(ffi::nft_revert(aut, result));
	return result;
}

Nft mata::nft::fragile_revert(const Nft& aut) { return revert(aut); }

Nft mata::nft::simple_revert(const Nft& aut) { return revert(aut); }

Nft mata::nft::somewhat_simple_revert(const Nft& aut) { return revert(aut); }

Nft nft::invert_levels(const Nft& aut, const JumpMode jump_mode) {
	Nft result{};
	ffi::check(ffi::nft_invert_levels(aut, jump_mode, result));
	result.alphabets = aut.alphabets;

	if (aut.alphabets != nullptr && aut.alphabets->mode() == AlphabetLevels::Mode::MultiLevel) {
		std::vector<std::shared_ptr<Alphabet>> inverted(aut.alphabets->begin(), aut.alphabets->end());
		std::ranges::reverse(inverted);
		result.alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels::multi_level_mode(std::move(inverted)));
	}
	return result;
}

bool Nft::is_in_lang(
	const Run& run, const bool match_prefix, const JumpMode jump_mode, [[maybe_unused]] const bool has_epsilon_cycles
) const {
	Word storage{};
	return internal::accepts_words(*this, internal::split_to_tapes(*this, run.word, storage), match_prefix, jump_mode);
}

bool Nft::is_in_lang_by_levels(
	const std::vector<Word>& level_words,
	const bool match_prefix,
	const JumpMode jump_mode,
	[[maybe_unused]] const bool has_epsilon_cycles
) const {
	return internal::accepts_words(
		*this, internal::to_tape_words(level_words, levels.num_of_levels), match_prefix, jump_mode
	);
}

StateSet Nft::read_word(const Run& run, const JumpMode jump_mode) const {
	Word storage{};
	return internal::read_words(*this, internal::split_to_tapes(*this, run.word, storage), jump_mode);
}

StateSet Nft::read_word_by_levels(const std::vector<Word>& level_words, const JumpMode jump_mode) const {
	return internal::read_words(*this, internal::to_tape_words(level_words, levels.num_of_levels), jump_mode);
}

std::pair<Run, bool> Nft::get_word_for_path(const Run& run) const {
	std::optional<Word> word{};
	ffi::check(ffi::nft_word_for_path(*this, run.path, word));
	const bool is_found{word.has_value()};
	return {{.word = std::move(word).value_or(Word{})}, is_found};
}

std::vector<Word> Nft::mk_level_word_from_word(const Word& word) const {
	return internal::split_by_levels(*this, word);
}

Word Nft::mk_word_from_level_word(const std::vector<Word>& level_words) const {
	const std::vector<ffi::SymbolList> words(level_words.begin(), level_words.end());
	Word word{};
	ffi::check(ffi::nft_join_words(*this, words, word));
	return word;
}

Nft mata::nft::algorithms::minimize_brzozowski(const Nft& aut) {
	// compute the minimal deterministic automaton, Brzozovski algorithm
	return determinize(revert(determinize(revert(aut))));
}

Nft mata::nft::minimize(const Nft& aut, const JumpMode jump_mode, const ParameterMap& params) {
	// Trimmed first: the "hopcroft" algorithm requires it, and the levels by distance are only consistent on a trimmed
	//  automaton.
	Nft result{builder::from_nfa_with_levels_advancing(
		nfa::minimize(aut.to_nfa_update_copy({DONT_CARE}, jump_mode).trim(), params), aut.levels.num_of_levels
	)};
	result.alphabets = aut.alphabets;
	return result;
}

OrdVector<Symbol> mata::nft::get_symbols_to_work_with(
	const Nft& nft, const Alphabet* const shared_alphabet, const std::optional<Level> level
) {
	return nft.resolve_alphabet(shared_alphabet, level)->get_alphabet_symbols();
}

Nft mata::nft::union_nondet(const Nft& lhs, const Nft& rhs) { return mata::internal::union_nondet(lhs, rhs); }

Nft mata::nft::union_nondet(Nft&& lhs, const Nft& rhs) { return mata::internal::union_nondet(std::move(lhs), rhs); }

Nft mata::nft::union_nondet(Nft&& lhs, Nft&& rhs) {
	return mata::internal::union_nondet(std::move(lhs), std::move(rhs));
}

// Reads 'this' only through the assertion, which release builds compile out.
// NOLINTNEXTLINE(readability-convert-member-functions-to-static)
void Nft::assert_num_of_levels_match_(const Nft& nft) const {
	MATA_ASSERT(
		this->levels.num_of_levels == nft.levels.num_of_levels,
		"Cannot perform this operation on two NFTs with different number of levels: this={} and nft={}.",
		this->levels.num_of_levels, nft.levels.num_of_levels
	);
	(void) nft; // Suppress unused parameter warning in release builds.
}

Nft& Nft::unite_nondet_with(const Nft& nft) & {
	assert_num_of_levels_match_(nft);
	if (this == &nft) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = nft;
		return *this;
	}
	if (nft.final.empty() || nft.initial.empty()) { return *this; }
	// Room for both transducers before the second one is copied, which keeps the peak memory low.
	delta.reserve(num_of_states() + nft.num_of_states());
	return unite_nondet_with(Nft{nft.delta, nft.initial, nft.final, nft.levels});
}

Nft& Nft::unite_nondet_with(Nft&& nft) & {
	assert_num_of_levels_match_(nft);
	// Self-union: one controlled snapshot of the operand; `this` keeps its own content.
	if (this == &nft) { return unite_nondet_with(Nft{nft}); }
	mata::internal::unite_nondet(*this, nft);
	return *this;
}

Simlib::Util::BinaryRelation mata::nft::algorithms::compute_relation(const Nft& aut, const ParameterMap& params) {
	const std::string& relation{parameter::required(params, "relation", __func__)};
	const std::string& direction{parameter::required(params, "direction", __func__)};
	if (relation != "simulation" || direction != "forward") {
		parameter::throw_unknown(relation, "relation", __func__);
	}
	std::vector<uint64_t> rows{};
	ffi::check(ffi::nft_simulation(aut, rows));
	const size_t num_of_states{aut.num_of_states()};
	const size_t words_per_row{utils::detail::bitmap_words(num_of_states)};
	Simlib::Util::BinaryRelation result{num_of_states};
	for (State p{0}; p < num_of_states; ++p) {
		const utils::detail::BitSpan<const uint64_t> row{rows.data() + (p * words_per_row), words_per_row};
		row.for_each([&](const size_t q) { result.set(p, q, true); });
	}
	return result;
}

Nft mata::nft::reduce(const Nft& aut, StateRenaming* state_renaming, const ParameterMap& params) {
	const std::string& algorithm{parameter::required(params, "algorithm", __func__)};
	Nft result{};
	std::vector<State> new_states{};
	if (algorithm == "simulation") {
		ffi::check(ffi::nft_reduce_by_simulation(aut, result, new_states));
	} else if (algorithm == "bisimulation" || algorithm == "bisimulation-once") {
		const bool once{algorithm == "bisimulation-once"};
		ffi::check(ffi::nft_reduce_by_bisimulation(aut, once, result, new_states));
		result.alphabets = aut.alphabets;
	} else {
		parameter::throw_unknown(algorithm, "algorithm", __func__);
	}

	if (state_renaming != nullptr) { mata::internal::rename_to(new_states, *state_renaming); }
	return result;
}

Nft nft::determinize(const Nft& nft, SubsetMap* subset_map) {
	Nft result{};
	ffi::Macrostates macrostates{subset_map};
	ffi::check(ffi::determinize(nft, result, macrostates));
	result.alphabets = nft.alphabets;
	return result;
}

std::ostream& mata::nft::operator<<(std::ostream& os, const Nft& nft) {
	nft.print_to_mata(os);
	return os;
}

Run mata::nft::encode_word(const Alphabet* alphabet, const std::vector<std::string>& input) {
	return mata::nfa::encode_word(alphabet, input);
}

bool nft::symbols_match(const Symbol a, const Symbol b) {
	return (a == EPSILON || b == EPSILON) ? (a == EPSILON && b == EPSILON)
										  : (a == b || a == DONT_CARE || b == DONT_CARE);
}

std::set<Word> Nft::get_words(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	return WordWalk::over_all(*this, max_length, jump_mode, true).collect();
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
namespace {
/// @param Transducer Either a reference to a transducer that outlives the generator, or one that it owns.
template <typename Transducer>
std::generator<Word> generate_words(Transducer nft, const std::optional<size_t> max_length, const JumpMode jump_mode) {
	WordWalk walk{WordWalk::over_all(nft, max_length, jump_mode, false)};
	while (const auto word{walk.next()}) { co_yield Word{word->begin(), word->end()}; }
}
} // namespace

std::generator<Word> Nft::get_words_lazy(const std::optional<size_t> max_length, const JumpMode jump_mode) const& {
	return generate_words<const Nft&>(*this, max_length, jump_mode);
}

std::generator<Word> Nft::get_words_lazy(const std::optional<size_t> max_length, const JumpMode jump_mode) && {
	return generate_words<Nft>(std::move(*this), max_length, jump_mode);
}
MATA_GENERATOR_COROUTINE_END
#endif // MATA_HAS_GENERATOR_SUPPORT
