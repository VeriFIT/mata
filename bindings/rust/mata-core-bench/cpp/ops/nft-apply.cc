// NFT application with the arguments of automata-lib-bench's cc-programs/nft-apply.cc variants. A forward
// group is [language, transducer], a backward group [transducer, language].
#include <optional>

#include <mata/nfa/nfa.hh>

#include "nft-glue.hh"

using mata::Word;
using mata::nfa::Nfa;
using mata::nft::JumpMode;
using mata::nft::Level;

namespace {

Nfa language_of(const Nft& identity) { return mata::nft::project_to(identity, 0).to_nfa_move(); }

std::optional<Word> literal_of(const Nft& identity) {
	// A literal may be written with EPSILON transitions, which get_word() skips.
	Nfa nfa{mata::nfa::remove_epsilon(language_of(identity))};
	const auto word{nfa.get_word()};
	if (word && nfa.trim().delta.num_of_transitions() != word->size()) {
		throw std::invalid_argument("--via=word: the language is not one word");
	}
	return word;
}

Nft* apply_language(
	const Nft* first,
	const Nft* second,
	const bool forward,
	const Level level,
	const bool project,
	const JumpMode jump_mode
) {
	const Nft& language{forward ? *first : *second};
	const Nft& transducer{forward ? *second : *first};
	return boxed_nft([&] { return transducer.apply(language_of(language), level, project, jump_mode); });
}

Nft* apply_compose(const Nft* first, const Nft* second, const bool forward, const JumpMode jump_mode) {
	const Nft& language{forward ? *first : *second};
	const Nft& transducer{forward ? *second : *first};
	return boxed_nft([&] {
		return forward ? mata::nft::project_out(mata::nft::compose(language, transducer, 1, 0, true, jump_mode), 0)
					   : mata::nft::project_out(mata::nft::compose(transducer, language, 1, 0, true, jump_mode), 1);
	});
}

Nft* apply_word(const Nft* first, const Nft* second, const bool forward, const bool project, const JumpMode jump_mode) {
	const Nft& language{forward ? *first : *second};
	const Nft& transducer{forward ? *second : *first};
	const Level level{forward ? 0U : 1U};
	return boxed_nft([&] {
		Nft image{};
		if (const auto word{literal_of(language)}) { image = transducer.apply(*word, level, project, jump_mode); }
		return image;
	});
}

Nft* apply_invert(const Nft* transducer, const Nft* language, const JumpMode jump_mode) {
	return boxed_nft([&] {
		return mata::nft::invert_levels(*transducer).apply(language_of(*language), 0, true, jump_mode);
	});
}

} // namespace

extern "C" {

Nft* mcb_nft_apply(const Nft* language, const Nft* transducer) {
	return apply_language(language, transducer, true, 0, true, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_fast(const Nft* language, const Nft* transducer) {
	return apply_language(language, transducer, true, 0, true, JumpMode::NoJump);
}

Nft* mcb_nft_apply_keep(const Nft* language, const Nft* transducer) {
	return apply_language(language, transducer, true, 0, false, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_append(const Nft* language, const Nft* transducer) {
	return apply_language(language, transducer, true, 0, true, JumpMode::AppendDontCares);
}

Nft* mcb_nft_apply_keep_append(const Nft* language, const Nft* transducer) {
	return apply_language(language, transducer, true, 0, false, JumpMode::AppendDontCares);
}

Nft* mcb_nft_apply_compose(const Nft* language, const Nft* transducer) {
	return apply_compose(language, transducer, true, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_word(const Nft* language, const Nft* transducer) {
	return apply_word(language, transducer, true, true, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_word_keep(const Nft* language, const Nft* transducer) {
	return apply_word(language, transducer, true, false, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_word_append(const Nft* language, const Nft* transducer) {
	return apply_word(language, transducer, true, true, JumpMode::AppendDontCares);
}

Nft* mcb_nft_apply_word_keep_append(const Nft* language, const Nft* transducer) {
	return apply_word(language, transducer, true, false, JumpMode::AppendDontCares);
}

Nft* mcb_nft_apply_backward(const Nft* transducer, const Nft* language) {
	return apply_language(transducer, language, false, 1, true, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_backward_fast(const Nft* transducer, const Nft* language) {
	return apply_language(transducer, language, false, 1, true, JumpMode::NoJump);
}

Nft* mcb_nft_apply_backward_compose(const Nft* transducer, const Nft* language) {
	return apply_compose(transducer, language, false, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_backward_word(const Nft* transducer, const Nft* language) {
	return apply_word(transducer, language, false, true, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_apply_backward_invert(const Nft* transducer, const Nft* language) {
	return apply_invert(transducer, language, JumpMode::RepeatSymbol);
}

} // extern "C"
