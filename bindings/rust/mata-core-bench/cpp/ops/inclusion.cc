#include "glue.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/algorithms.hh"

#include <cstring>
#include <stdexcept>
#include <vector>

namespace {

uint32_t* copy_run(const mata::Run& run, const bool present, size_t* len) {
	std::vector<uint32_t> words{present ? 1U : 0U};
	if (present) {
		words.push_back(run.word.size());
		words.insert(words.end(), run.word.begin(), run.word.end());
		words.push_back(run.path.size());
		words.insert(words.end(), run.path.begin(), run.path.end());
	}
	auto* out = new uint32_t[words.size()];
	std::memcpy(out, words.data(), words.size() * sizeof(uint32_t));
	*len = words.size();
	return out;
}

template <typename F> uint32_t* witness(F&& f, size_t* len) noexcept {
	return guarded(
		[&] {
			auto [run, present] = std::forward<F>(f)();
			return copy_run(run, present, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

const mata::ParameterMap HKC{{"algorithm", "hkc"}};

/// [failed] or [failed, 1]: whether the decision failed, and then that the word of @p run is accepted by
///  @p accepting and rejected by @p rejecting, reading epsilon as silent. An invalid witness is an error, so that
///  it shows as one even when both sides agree on it.
uint32_t* validity(const bool failed, const mata::Run& run, const Nfa& accepting, const Nfa& rejecting, size_t* len) {
	std::vector<uint32_t> words{failed ? 1U : 0U};
	if (failed) {
		const mata::Run word{.word = run.word, .path = {}};
		if (!accepting.is_in_lang(word, true) || rejecting.is_in_lang(word, true)) {
			throw std::runtime_error("invalid HKC witness");
		}
		words.push_back(1U);
	}
	auto* out = new uint32_t[words.size()];
	std::memcpy(out, words.data(), words.size() * sizeof(uint32_t));
	*len = words.size();
	return out;
}

} // namespace

extern "C" {

int mcb_is_included(const Nfa* smaller, const Nfa* bigger) {
	return guarded([&] { return mata::nfa::is_included(*smaller, *bigger) ? 1 : 0; }, -1);
}

int mcb_are_equivalent(const Nfa* lhs, const Nfa* rhs) {
	return guarded([&] { return mata::nfa::are_equivalent(*lhs, *rhs) ? 1 : 0; }, -1);
}

// The alphabet is the symbols on the transitions, computed without the cache of `get_used_symbols()` so that
// every run pays for it, as the Rust side does.
int mcb_is_universal(const Nfa* aut) {
	return guarded(
		[&] {
			const mata::EnumAlphabet alphabet{aut->delta.get_used_symbols_vec()};
			return aut->is_universal(alphabet) ? 1 : 0;
		},
		-1
	);
}

uint32_t* mcb_is_included_witness(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::is_included(*smaller, *bigger, &run);
			return std::pair{run, !included};
		},
		len
	);
}

uint32_t* mcb_are_equivalent_witness(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool equivalent = mata::nfa::are_equivalent(*lhs, *rhs, {{"algorithm", "antichains"}}, &run);
			return std::pair{run, !equivalent};
		},
		len
	);
}

uint32_t* mcb_is_included_hkc_witness(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::algorithms::is_included_hkc(*smaller, *bigger, nullptr, &run);
			return std::pair{std::move(run), !included};
		},
		len
	);
}

uint32_t* mcb_is_included_hkc_dispatch_witness(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::is_included(*smaller, *bigger, &run, nullptr, HKC);
			return std::pair{std::move(run), !included};
		},
		len
	);
}

// The raw antichain inclusion of EPSILON-as-a-letter automata: mata::nfa::is_included() without the
// epsilon removal, as nft does for unwound transducers.
uint32_t* mcb_is_included_epsilon_as_symbol_antichains_witness(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::algorithms::is_included_antichains(*smaller, *bigger, nullptr, &run);
			return std::pair{std::move(run), !included};
		},
		len
	);
}

int mcb_is_included_epsilon_as_symbol_antichains(const Nfa* smaller, const Nfa* bigger) {
	return guarded([&] { return mata::nfa::algorithms::is_included_antichains(*smaller, *bigger) ? 1 : 0; }, -1);
}

// Like `mcb_is_included_hkc_witness_valid`, but epsilon reads as a letter, so the replay must not
// follow it.
uint32_t*
	mcb_is_included_epsilon_as_symbol_antichains_witness_valid(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return guarded(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::algorithms::is_included_antichains(*smaller, *bigger, nullptr, &run);
			const mata::Run word{.word = run.word, .path = {}};
			std::vector<uint32_t> words{included ? 0U : 1U};
			if (!included) {
				if (!smaller->is_in_lang(word) || bigger->is_in_lang(word)) {
					throw std::runtime_error("invalid antichain witness");
				}
				words.push_back(1U);
			}
			auto* out = new uint32_t[words.size()];
			std::memcpy(out, words.data(), words.size() * sizeof(uint32_t));
			*len = words.size();
			return out;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_are_equivalent_hkc_witness(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool equivalent = mata::nfa::are_equivalent(*lhs, *rhs, HKC, &run);
			return std::pair{std::move(run), !equivalent};
		},
		len
	);
}

uint32_t* mcb_are_equivalent_epsilon_as_symbol_hkc_witness(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool equivalent =
				mata::nfa::algorithms::are_equivalent_epsilon_as_symbol(*lhs, *rhs, nullptr, HKC, &run);
			return std::pair{std::move(run), !equivalent};
		},
		len
	);
}

// The validity of the witness is checked after the operation, so these are correctness checks, not timings.
uint32_t* mcb_is_included_hkc_witness_valid(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return guarded(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::is_included(*smaller, *bigger, &run, nullptr, HKC);
			return validity(!included, run, *smaller, *bigger, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_are_equivalent_hkc_witness_valid(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return guarded(
		[&] {
			mata::Run run{};
			const bool equivalent = mata::nfa::are_equivalent(*lhs, *rhs, HKC, &run);
			// Exactly one operand accepts the word.
			const bool lhs_only{!equivalent && lhs->is_in_lang(mata::Run{.word = run.word, .path = {}}, true)};
			return lhs_only ? validity(true, run, *lhs, *rhs, len) : validity(!equivalent, run, *rhs, *lhs, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_universality_counterexample(const Nfa* aut, size_t* len) {
	return witness(
		[&] {
			const mata::EnumAlphabet alphabet{aut->delta.get_used_symbols_vec()};
			mata::Run run{};
			const bool universal = aut->is_universal(alphabet, &run);
			return std::pair{std::move(run), !universal};
		},
		len
	);
}

int mcb_is_universal_naive_dispatch(const Nfa* aut) {
	return guarded(
		[&] {
			const mata::EnumAlphabet alphabet{aut->delta.get_used_symbols_vec()};
			return aut->is_universal(alphabet, {{"algorithm", "naive"}}) ? 1 : 0;
		},
		-1
	);
}

uint32_t* mcb_universality_counterexample_naive(const Nfa* aut, size_t* len) {
	return witness(
		[&] {
			const mata::EnumAlphabet alphabet{aut->delta.get_used_symbols_vec()};
			mata::Run run{};
			const bool universal = aut->is_universal(alphabet, &run, {{"algorithm", "naive"}});
			return std::pair{std::move(run), !universal};
		},
		len
	);
}

uint32_t* mcb_intersection_witness(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool empty = mata::nfa::is_intersection_empty(*lhs, *rhs, &run);
			return std::pair{std::move(run), !empty};
		},
		len
	);
}

uint32_t* mcb_get_accepting_run(const Nfa* aut, size_t* len) {
	return witness(
		[&] {
			mata::Run run{};
			const bool empty = aut->is_lang_empty(&run);
			return std::pair{std::move(run), !empty};
		},
		len
	);
}

} // extern "C"
