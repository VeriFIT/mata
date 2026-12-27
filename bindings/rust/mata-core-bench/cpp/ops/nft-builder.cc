#include <optional>
#include <stdexcept>
#include <vector>

#include "mata/nft/builder.hh"
#include "nft-glue.hh"

using mata::Word;
using mata::nft::JumpMode;
using mata::nft::State;
using mata::nft::StateSet;

namespace {

uint32_t* state_result(Nft& aut, const State state, size_t* len) {
	return guarded(
		[&] {
			*len = 1;
			return new uint32_t[1]{state};
		},
		static_cast<uint32_t*>(nullptr)
	);
}

State fresh_sparse_state(const Nft& aut) { return aut.num_of_states() + 2; }

mata::Level last_level(const Nft& aut) { return aut.levels.num_of_levels - 1; }

std::vector<Word> word_parts(const Nft& aut) {
	std::vector<Word> parts(aut.levels.num_of_levels);
	for (mata::Level level{0}; level < aut.levels.num_of_levels; ++level) {
		for (mata::Symbol index{0}; index <= level % 3; ++index) { parts[level].push_back(20 + 4 * level + index); }
	}
	return parts;
}

uint32_t* insert_transition_with_length(Nft& aut, const JumpMode mode, size_t* len) {
	return guarded(
		[&] {
			const State source{aut.add_state()};
			return state_result(aut, aut.add_transition_with_length(source, 30, aut.levels.num_of_levels, mode), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

int insert_with_same_level_targets(Nft& aut, const JumpMode mode) {
	return guarded(
		[&] {
			const State source{aut.add_state()};
			const StateSet targets{aut.add_state(), aut.add_state()};
			aut.add_transition_with_same_level_targets(source, 31, targets, mode);
			return 0;
		},
		-1
	);
}

int insert_identity(Nft& aut, const JumpMode mode) {
	return guarded(
		[&] {
			const State state{aut.add_state()};
			aut.insert_identity(state, 32, mode);
			return 0;
		},
		-1
	);
}

} // namespace

extern "C" {

/// @p aut on level 0 of three levels, every transition spelled over the next levels.
Nft* mcb_nft_from_nfa_with_levels_zero(const Nfa* aut) {
	return boxed_nft([&] { return mata::nft::builder::from_nfa_with_levels_zero(*aut, 3, true, std::nullopt); });
}

/// @p aut on level 0 of three levels, every transition followed by one DONT_CARE jump.
Nft* mcb_nft_from_nfa_with_levels_zero_jump(const Nfa* aut) {
	return boxed_nft([&] {
		return mata::nft::builder::from_nfa_with_levels_zero(*aut, 3, false, mata::nft::DONT_CARE);
	});
}

/// The automaton of @p aut with levels by distance, or null when they are inconsistent (silently: the timing loop
///  repeats it).
Nft* mcb_nft_from_nfa_with_levels_advancing(const Nft* aut) {
	try {
		return new Nft(
			mata::nft::builder::from_nfa_with_levels_advancing(
				Nfa{aut->delta, aut->initial, aut->final}, aut->levels.num_of_levels
			)
		);
	} catch (const std::runtime_error&) { return nullptr; }
}

uint32_t* mcb_nft_add_state(Nft* aut, size_t* len) {
	return guarded([&] { return state_result(*aut, aut->add_state(), len); }, static_cast<uint32_t*>(nullptr));
}

uint32_t* mcb_nft_add_state_at(Nft* aut, size_t* len) {
	return guarded(
		[&] { return state_result(*aut, aut->add_state(fresh_sparse_state(*aut)), len); },
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_add_state_with_level(Nft* aut, size_t* len) {
	return guarded(
		[&] { return state_result(*aut, aut->add_state_with_level(last_level(*aut)), len); },
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_add_state_at_with_level(Nft* aut, size_t* len) {
	return guarded(
		[&] { return state_result(*aut, aut->add_state_with_level(fresh_sparse_state(*aut), last_level(*aut)), len); },
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_nft_set_level(Nft* aut) {
	return guarded(
		[&] {
			aut->levels.set(aut->num_of_states() + 1, last_level(*aut));
			return 0;
		},
		-1
	);
}

uint32_t* mcb_nft_insert_word(Nft* aut, size_t* len) {
	return guarded(
		[&] { return state_result(*aut, aut->insert_word(0, {11, 12, 13, 14}, 0), len); },
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_insert_word_to_new(Nft* aut, size_t* len) {
	return guarded(
		[&] { return state_result(*aut, aut->insert_word(aut->num_of_states() + 1, Word{15, 16, 17}), len); },
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_insert_word_by_levels(Nft* aut, size_t* len) {
	return guarded(
		[&] {
			aut->add_state(0);
			return state_result(*aut, aut->insert_word_by_levels(0, word_parts(*aut), 0), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_add_transition_with_length(Nft* aut, size_t* len) {
	return insert_transition_with_length(*aut, JumpMode::RepeatSymbol, len);
}

uint32_t* mcb_nft_add_transition_with_length_append(Nft* aut, size_t* len) {
	return insert_transition_with_length(*aut, JumpMode::AppendDontCares, len);
}

int mcb_nft_add_transition_with_same_level_targets(Nft* aut) {
	return insert_with_same_level_targets(*aut, JumpMode::RepeatSymbol);
}

int mcb_nft_add_transition_with_same_level_targets_append(Nft* aut) {
	return insert_with_same_level_targets(*aut, JumpMode::AppendDontCares);
}

int mcb_nft_insert_identity(Nft* aut) { return insert_identity(*aut, JumpMode::RepeatSymbol); }

int mcb_nft_insert_identity_append(Nft* aut) { return insert_identity(*aut, JumpMode::AppendDontCares); }

uint32_t* mcb_nft_insert_word_by_levels_to_new(Nft* aut, size_t* len) {
	return guarded(
		[&] {
			aut->add_state(0);
			return state_result(*aut, aut->insert_word_by_levels(0, word_parts(*aut)), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_add_transition_by_levels(Nft* aut, size_t* len) {
	return guarded(
		[&] {
			aut->add_state(0);
			return state_result(*aut, aut->add_transition_by_levels(0, {11, 12, 13, 14}, 0), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_add_transition_by_levels_to_new(Nft* aut, size_t* len) {
	return guarded(
		[&] {
			aut->add_state(0);
			return state_result(*aut, aut->add_transition_by_levels(0, {15, 16, 17}), len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_nft_add_transition_with_target(Nft* aut) {
	return guarded(
		[&] {
			const State source{aut->add_state()};
			const State target{aut->add_state()};
			aut->add_transition_with_target(source, 33, target, JumpMode::RepeatSymbol);
			return 0;
		},
		-1
	);
}

int mcb_nft_insert_identity_symbols(Nft* aut) {
	return guarded(
		[&] {
			const State state{aut->add_state()};
			aut->insert_identity(state, std::vector<mata::Symbol>{32, 33}, JumpMode::RepeatSymbol);
			return 0;
		},
		-1
	);
}

Nft* mcb_nft_create_empty_string(const Nft*) {
	return boxed_nft([] { return mata::nft::builder::create_empty_string_nft(3); });
}

Nft* mcb_nft_create_single_word(const Nft*) {
	return boxed_nft([] { return mata::nft::builder::create_single_word_nft(Word{7, mata::nft::EPSILON, 42, 11}); });
}

Nft* mcb_nft_create_sigma_star(const Nft*) {
	return boxed_nft([] { return mata::nft::builder::create_sigma_star_nft(3); });
}

Nft* mcb_nft_create_sigma_star_symbols(const Nft*) {
	return boxed_nft([] {
		auto alphabet = std::make_shared<mata::EnumAlphabet>(mata::utils::OrdVector<mata::Symbol>{1, 2, 7});
		return mata::nft::builder::create_sigma_star_nft(alphabet, 2);
	});
}

} // extern "C"
