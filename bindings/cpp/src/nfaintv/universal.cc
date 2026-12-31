/** @file
 * @brief Universality of interval NFAs and words of their complements.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"

#include "../ffi/bridge/inclusion.hh"
#include "../ffi/bridge/words.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../inclusion.hh"
#include "../parameter.hh"

#include <optional>
#include <vector>

using namespace mata::nfaintv;

namespace {

/// The alphabet of the universality checks: @p alphabet, or the intervals used by @p aut, EPSILON included.
std::vector<Interval> resolved(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return aut.get_used_intervals(); }
	return {alphabet.begin(), alphabet.end()};
}

/// A word over @p symbols that @p aut rejects, found by a determinization that stops at the first one.
std::optional<Word> rejected_word(const NfaIntv& aut, const std::vector<Interval>& symbols) {
	std::optional<Word> word{};
	mata::ffi::check(mata::ffi::find_rejected_word(aut, symbols, word));
	return word;
}

bool is_universal_naive(const NfaIntv& aut, const std::vector<Interval>& symbols, Run* const cex) {
	const std::optional<Word> word{rejected_word(aut, symbols)};
	if (cex != nullptr) { *cex = {.word = word.value_or(Word{}), .path = {}}; }
	return !word.has_value();
}

bool is_universal_antichains(const NfaIntv& aut, const std::vector<Interval>& symbols, Run* const cex) {
	bool is_universal{false};
	mata::ffi::Counterexample counterexample{cex};
	mata::ffi::check(mata::ffi::is_universal(aut, symbols, is_universal, counterexample));
	return is_universal;
}

} // namespace

bool algorithms::is_universal_naive(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	return ::is_universal_naive(aut, resolved(aut, alphabet), cex);
}

bool algorithms::is_universal_antichains(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	return ::is_universal_antichains(aut, resolved(aut, alphabet), cex);
}

bool NfaIntv::is_universal(const std::span<const Interval> alphabet, Run* const cex, const ParameterMap& params) const {
	const auto algorithm{parameter::choose<decltype(&::is_universal_naive)>(
		params, "algorithm", __func__, {{"naive", ::is_universal_naive}, {"antichains", ::is_universal_antichains}}
	)};
	// Both checks read EPSILON as a letter, so it has to go from the automaton and from the alphabet.
	std::vector<Interval> symbols{resolved(*this, alphabet)};
	std::erase_if(symbols, [](const Interval interval) { return interval.is_epsilon(); });
	NfaIntv storage{};
	return algorithm(mata::internal::epsilon_free(*this, storage), symbols, cex);
}

bool NfaIntv::is_universal(const std::span<const Interval> alphabet, const ParameterMap& params) const {
	return is_universal(alphabet, nullptr, params);
}

std::optional<Word> NfaIntv::get_word_from_complement(const std::span<const Interval> alphabet) const {
	return rejected_word(*this, resolved(*this, alphabet));
}
