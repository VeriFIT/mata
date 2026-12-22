#include "glue.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/algorithms.hh"

#include <cstring>
#include <vector>

namespace {

uint32_t* copy_words(const std::vector<uint32_t>& words, size_t* len) {
	auto* out = new uint32_t[words.size()];
	if (!words.empty()) { std::memcpy(out, words.data(), words.size() * sizeof(uint32_t)); }
	*len = words.size();
	return out;
}

std::vector<uint32_t> optional_word(const std::optional<mata::Word>& word) {
	std::vector<uint32_t> out{word.has_value() ? 1U : 0U};
	if (word.has_value()) { out.insert(out.end(), word->begin(), word->end()); }
	return out;
}

} // namespace

extern "C" {

Nfa* mcb_lang_difference(const Nfa* included, const Nfa* excluded) {
	return boxed([&] { return mata::nfa::lang_difference(*included, *excluded); });
}

Nfa* mcb_lang_difference_callback(const Nfa* included, const Nfa* excluded) {
	return boxed([&] {
		return mata::nfa::lang_difference(
			*included, *excluded,
			[](const Nfa&, const Nfa&, const mata::StateSet&, const mata::StateSet&, mata::State state, const Nfa&) {
				return state < 1'023;
			}
		);
	});
}

uint32_t* mcb_get_word_from_lang_difference(const Nfa* included, const Nfa* excluded, size_t* len) {
	return guarded(
		[&] { return copy_words(optional_word(mata::nfa::get_word_from_lang_difference(*included, *excluded)), len); },
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_is_included_naive(const Nfa* smaller, const Nfa* bigger) {
	return guarded([&] { return mata::nfa::algorithms::is_included_naive(*smaller, *bigger) ? 1 : 0; }, -1);
}

// The alphabet is the symbols on the transitions, as for `mcb_is_universal`.
int mcb_is_universal_naive(const Nfa* aut) {
	return guarded(
		[&] {
			const mata::EnumAlphabet alphabet{aut->delta.get_used_symbols_vec()};
			return mata::nfa::algorithms::is_universal_naive(*aut, alphabet, nullptr) ? 1 : 0;
		},
		-1
	);
}

uint32_t* mcb_get_word_from_complement(const Nfa* aut, size_t* len) {
	return guarded(
		[&] {
			const mata::EnumAlphabet alphabet{aut->delta.get_used_symbols_vec()};
			return copy_words(optional_word(aut->get_word_from_complement(&alphabet)), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_is_included_naive_witness(const Nfa* smaller, const Nfa* bigger, size_t* len) {
	return guarded(
		[&] {
			mata::Run run{};
			const bool included = mata::nfa::algorithms::is_included_naive(*smaller, *bigger, nullptr, &run);
			std::vector<uint32_t> words{included ? 0U : 1U};
			if (!included) {
				const bool valid = smaller->is_in_lang(run) && !bigger->is_in_lang(run);
				words.push_back(valid ? 1U : 0U);
			}
			return copy_words(words, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // extern "C"
