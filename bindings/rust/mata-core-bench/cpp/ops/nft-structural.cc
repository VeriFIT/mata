#include <algorithm>
#include <vector>

#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using mata::nft::JumpMode;

namespace {

/// The symbols of the transitions of @p aut, collected by an explicit loop as on the Rust side:
///  Delta::get_used_symbols() caches its result in the delta, which copies of the input may carry.
mata::utils::OrdVector<mata::Symbol> used_symbols(const Nft& aut) {
	std::vector<mata::Symbol> symbols;
	for (const mata::nft::StatePost& post : aut.delta) {
		for (const mata::nft::SymbolPost& symbol_post : post) { symbols.push_back(symbol_post.symbol); }
	}
	std::ranges::sort(symbols);
	symbols.erase(std::ranges::unique(symbols).begin(), symbols.end());
	return mata::utils::OrdVector<mata::Symbol>{mata::utils::sorted_unique, std::move(symbols)};
}

/// Every level of @p aut followed by a new one.
mata::BoolVector interleaved_mask(const Nft& aut) {
	mata::BoolVector mask;
	for (size_t level{0}; level < aut.levels.num_of_levels; ++level) {
		mask.push_back(false);
		mask.push_back(true);
	}
	return mask;
}

/// The last state of each level of @p aut, as the Rust side picks them; empty when a level has none.
std::vector<mata::nft::State> last_state_of_each_level(const Nft& aut) {
	std::vector<mata::nft::State> sinks(aut.levels.num_of_levels, mata::nft::Limits::max_state);
	for (mata::nft::State state{0}; state < aut.num_of_states(); ++state) { sinks[aut.levels[state]] = state; }
	if (std::ranges::find(sinks, mata::nft::Limits::max_state) != sinks.end()) { sinks.clear(); }
	return sinks;
}

void write_renaming(uint32_t* words, const size_t count, const mata::StateRenaming& renaming) {
	std::fill_n(words, count, mata::nft::Limits::max_state);
	for (const auto& [state, renamed] : renaming) { words[state] = renamed; }
}

uint32_t* trim_renaming(Nft& aut, size_t* len, const bool all_reachable) {
	return guarded(
		[&] {
			*len = aut.num_of_states();
			mata::StateRenaming renaming;
			if (all_reachable) {
				aut.trim_reachable(&renaming);
			} else {
				aut.trim(&renaming);
			}
			auto* words = new uint32_t[*len];
			write_renaming(words, *len, renaming);
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

template <typename F> int in_place(F&& mutate) {
	return guarded(
		[&] {
			mutate();
			return 0;
		},
		-1
	);
}

} // namespace

extern "C" {

uint64_t mcb_nft_count_level_zero(const Nft* aut) { return aut->num_of_states_with_level(0); }

uint32_t* mcb_nft_post(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			mata::Symbol symbol{};
			for (const auto& post : aut->delta) {
				if (!post.empty()) {
					symbol = post.front().symbol;
					break;
				}
			}
			const auto& targets{aut->post(0, symbol)};
			*len = targets.size();
			auto* words = new uint32_t[*len];
			std::ranges::copy(targets, words);
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_nft_is_epsilon(const Nft* aut) {
	(void) aut;
	return Nft::is_epsilon(mata::EPSILON) && !Nft::is_epsilon(0) ? 1 : 0;
}

int mcb_nft_trim(Nft* aut) {
	return guarded(
		[&] {
			aut->trim();
			return 0;
		},
		-1
	);
}

int mcb_nft_trim_reachable(Nft* aut) {
	return in_place([&] { aut->trim_reachable(); });
}

uint32_t* mcb_nft_trim_with_renaming(Nft* aut, size_t* len) { return trim_renaming(*aut, len, false); }

uint32_t* mcb_nft_trim_reachable_with_renaming(Nft* aut, size_t* len) { return trim_renaming(*aut, len, true); }

Nft* mcb_nft_unwind_jumps(const Nft* aut) {
	return boxed_nft([&] { return aut->unwind_jumps({mata::nft::DONT_CARE}, mata::nft::JumpMode::RepeatSymbol); });
}

Nft* mcb_nft_wind_jumps(const Nft* aut) {
	return boxed_nft([&] { return aut->wind_jumps(mata::nft::JumpMode::RepeatSymbol); });
}

Nft* mcb_nft_unwind_jumps_concrete(const Nft* aut) {
	return boxed_nft([&] { return aut->unwind_jumps({65, 66}, mata::nft::JumpMode::RepeatSymbol); });
}

Nft* mcb_nft_unwind_jumps_append(const Nft* aut) {
	return boxed_nft([&] { return aut->unwind_jumps({65, 66}, mata::nft::JumpMode::AppendDontCares); });
}

Nft* mcb_nft_unwind_jumps_no_jump(const Nft* aut) {
	return boxed_nft([&] { return aut->unwind_jumps({65, 66}, mata::nft::JumpMode::NoJump); });
}

Nft* mcb_nft_wind_jumps_append(const Nft* aut) {
	return boxed_nft([&] { return aut->wind_jumps(mata::nft::JumpMode::AppendDontCares); });
}

int mcb_nft_unwind_jumps_in_place(Nft* aut) {
	return in_place([&] { aut->unwind_jumps_inplace(); });
}

int mcb_nft_unwind_jumps_in_place_concrete(Nft* aut) {
	return in_place([&] { aut->unwind_jumps_inplace({65, 66}, JumpMode::RepeatSymbol); });
}

int mcb_nft_unwind_jumps_in_place_append(Nft* aut) {
	return in_place([&] { aut->unwind_jumps_inplace({65, 66}, JumpMode::AppendDontCares); });
}

int mcb_nft_unwind_jumps_in_place_no_jump(Nft* aut) {
	return in_place([&] { aut->unwind_jumps_inplace({65, 66}, JumpMode::NoJump); });
}

int mcb_nft_wind_jumps_in_place(Nft* aut) {
	return in_place([&] { aut->wind_jumps_inplace(); });
}

int mcb_nft_wind_jumps_in_place_append(Nft* aut) {
	return in_place([&] { aut->wind_jumps_inplace(JumpMode::AppendDontCares); });
}

int mcb_nft_unify_initial(Nft* aut) {
	return guarded(
		[&] {
			aut->unify_initial();
			return 0;
		},
		-1
	);
}

int mcb_nft_unify_final(Nft* aut) {
	return guarded(
		[&] {
			aut->unify_final();
			return 0;
		},
		-1
	);
}

int mcb_nft_unify_initial_force(Nft* aut) {
	return guarded(
		[&] {
			aut->unify_initial(true);
			return 0;
		},
		-1
	);
}

int mcb_nft_unify_final_force(Nft* aut) {
	return guarded(
		[&] {
			aut->unify_final(true);
			return 0;
		},
		-1
	);
}

int mcb_nft_is_deterministic(const Nft* aut) {
	return guarded([&] { return aut->is_deterministic() ? 1 : 0; }, -1);
}

int mcb_nft_contains_jumps(const Nft* aut) {
	return guarded([&] { return aut->contains_jump_transitions() ? 1 : 0; }, -1);
}

Nft* mcb_nft_revert(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::revert(*aut); });
}

Nft* mcb_nft_union_nondet_move(Nft* lhs, Nft* rhs) {
	return boxed_nft([&] { return mata::nft::union_nondet(std::move(*lhs), std::move(*rhs)); });
}

int mcb_nft_unite_nondet_with_move(Nft* lhs, Nft* rhs) {
	return in_place([&] { lhs->unite_nondet_with(std::move(*rhs)); });
}

Nft* mcb_nft_union_nondet(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] { return mata::nft::union_nondet(*lhs, *rhs); });
}

int mcb_nft_unite_nondet_with(Nft* lhs, const Nft* rhs) {
	return guarded(
		[&] {
			lhs->unite_nondet_with(*rhs);
			return 0;
		},
		-1
	);
}

int mcb_nft_remove_epsilon(Nft* aut) {
	return guarded(
		[&] {
			aut->remove_epsilon();
			return 0;
		},
		-1
	);
}

int mcb_nft_remove_epsilon_concrete(Nft* aut) {
	return guarded(
		[&] {
			aut->remove_epsilon(65);
			return 0;
		},
		-1
	);
}

Nft* mcb_nft_remove_epsilon_copy(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::remove_epsilon(*aut); });
}

int mcb_nft_has_epsilon_cycle(const Nft* aut) {
	return guarded([&] { return mata::nft::has_epsilon_cycle(*aut) ? 1 : 0; }, -1);
}

Nft* mcb_nft_concatenate_eps_move(Nft* lhs, Nft* rhs, bool use_epsilon) {
	return boxed_nft([&] {
		return mata::nft::algorithms::concatenate_eps(
			std::move(*lhs), std::move(*rhs), mata::nft::EPSILON, use_epsilon
		);
	});
}

int mcb_nft_concatenate_in_place_move(Nft* lhs, Nft* rhs) {
	return in_place([&] { lhs->concatenate(std::move(*rhs)); });
}

Nft* mcb_nft_concatenate(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] { return mata::nft::concatenate(*lhs, *rhs, false); });
}

Nft* mcb_nft_concatenate_with_renamings(const Nft* lhs, const Nft* rhs, uint32_t** map, size_t* len) {
	return boxed_nft([&] {
		mata::StateRenaming lhs_map{}, rhs_map{};
		Nft result = mata::nft::concatenate(*lhs, *rhs, false, &lhs_map, &rhs_map);
		const size_t lhs_size{lhs->num_of_states()}, rhs_size{rhs->num_of_states()};
		*len = lhs_size + rhs_size;
		auto* words = new uint32_t[*len];
		write_renaming(words, lhs_size, lhs_map);
		write_renaming(words + lhs_size, rhs_size, rhs_map);
		*map = words;
		return result;
	});
}

Nft* mcb_nft_concatenate_eps(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] { return mata::nft::algorithms::concatenate_eps(*lhs, *rhs, mata::nft::EPSILON, true); });
}

Nft* mcb_nft_concatenate_eps_concrete(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] { return mata::nft::algorithms::concatenate_eps(*lhs, *rhs, 65, true); });
}

Nft* mcb_nft_concatenate_eps_concrete_remove(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] { return mata::nft::algorithms::concatenate_eps(*lhs, *rhs, 65, false); });
}

/// @p aut concatenated with itself five times: two squarings and two multiplications.
Nft* mcb_nft_concatenate_nth_power(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::concatenate_nth_power(*aut, 5); });
}

int mcb_nft_concatenate_in_place(Nft* lhs, const Nft* rhs) {
	return guarded(
		[&] {
			lhs->concatenate(*rhs);
			return 0;
		},
		-1
	);
}

int mcb_nft_clear(Nft* aut) {
	return guarded(
		[&] {
			aut->clear();
			return 0;
		},
		-1
	);
}

int mcb_nft_is_identical(const Nft* lhs, const Nft* rhs) {
	return guarded([&] { return lhs->is_identical(*rhs) ? 1 : 0; }, -1);
}

uint32_t* mcb_nft_get_symbols_to_work_with(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			const auto symbols{aut->get_symbols_to_work_with().to_vector()};
			*len = symbols.size();
			auto* words = new uint32_t[*len];
			std::ranges::copy(symbols, words);
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

Nfa* mcb_nft_to_nfa_copy(const Nft* aut) {
	return boxed([&] { return aut->to_nfa_copy(); });
}

Nfa* mcb_nft_to_nfa_move(Nft* aut) {
	return boxed([&] { return aut->to_nfa_move(); });
}

Nfa* mcb_nft_to_nfa_update_copy(const Nft* aut) {
	return boxed([&] { return aut->to_nfa_update_copy(); });
}

Nfa* mcb_nft_to_nfa_update_copy_append(const Nft* aut) {
	return boxed([&] { return aut->to_nfa_update_copy({65, 66}, JumpMode::AppendDontCares); });
}

Nfa* mcb_nft_to_nfa_update_move(Nft* aut) {
	return boxed([&] { return aut->to_nfa_update_move({mata::nft::DONT_CARE}, JumpMode::RepeatSymbol); });
}

Nfa* mcb_nft_to_nfa_update_move_append(Nft* aut) {
	return boxed([&] { return aut->to_nfa_update_move({65, 66}, JumpMode::AppendDontCares); });
}

int mcb_nft_is_lang_empty(const Nft* aut) {
	return guarded([&] { return aut->is_lang_empty() ? 1 : 0; }, -1);
}

uint32_t* mcb_nft_get_accepting_run(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			mata::Run run;
			const bool empty{aut->is_lang_empty(&run)};
			std::vector<uint32_t> words{empty};
			words.insert(words.end(), run.path.begin(), run.path.end());
			*len = words.size();
			auto* result = new uint32_t[*len];
			std::ranges::copy(words, result);
			return result;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_mk_epsilon_closure(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			const mata::nft::StateSet initial{std::vector<mata::nft::State>{aut->initial.begin(), aut->initial.end()}};
			const auto closure{aut->mk_epsilon_closure(initial, {65, mata::nft::EPSILON})};
			*len = closure.size();
			auto* result = new uint32_t[*len];
			std::ranges::copy(closure, result);
			return result;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

Nft* mcb_nft_insert_level(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::insert_level(*aut, 1, nullptr, JumpMode::RepeatSymbol); });
}

Nft* mcb_nft_insert_levels(const Nft* aut) {
	return boxed_nft([&] {
		return mata::nft::insert_levels(*aut, interleaved_mask(*aut), {}, JumpMode::AppendDontCares);
	});
}

Nft* mcb_nft_insert_levels_repeat(const Nft* aut) {
	return boxed_nft([&] {
		return mata::nft::insert_levels(*aut, interleaved_mask(*aut), {}, JumpMode::RepeatSymbol);
	});
}

Nft* mcb_nft_invert_levels(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::invert_levels(*aut, JumpMode::RepeatSymbol); });
}

Nft* mcb_nft_invert_levels_append(const Nft* aut) {
	return boxed_nft([&] { return mata::nft::invert_levels(*aut, JumpMode::AppendDontCares); });
}

/// Completes @p aut over the symbols of its transitions, to new sink states.
int mcb_nft_make_complete(Nft* aut) {
	return guarded(
		[&] {
			aut->make_complete(used_symbols(*aut), std::nullopt);
			return 0;
		},
		-1
	);
}

/// Completes @p aut over the symbols of its transitions, to its last state of each level.
int mcb_nft_make_complete_sinks(Nft* aut) {
	return guarded(
		[&] {
			aut->make_complete(used_symbols(*aut), last_state_of_each_level(*aut));
			return 0;
		},
		-1
	);
}

/// Whether @p aut is complete over the symbols of its transitions.
int mcb_nft_is_complete(const Nft* aut) {
	return guarded([&] { return aut->is_complete(used_symbols(*aut)) ? 1 : 0; }, -1);
}

Nft* mcb_nft_get_one_letter_aut(const Nft* aut) {
	return boxed_nft([&] { return aut->get_one_letter_aut(); });
}

Nft* mcb_nft_get_one_letter_aut_keep_1(const Nft* aut) {
	return boxed_nft([&] { return aut->get_one_letter_aut({1}, 'z'); });
}

} // extern "C"
