#include "glue.hh"
#include "mata/nfa/algorithms.hh"

namespace {
int unify_initial(Nfa* aut, const bool force_new_state) {
	return guarded(
		[&] {
			aut->unify_initial(force_new_state);
			return 0;
		},
		-1
	);
}

int unify_final(Nfa* aut, const bool force_new_state) {
	return guarded(
		[&] {
			aut->unify_final(force_new_state);
			return 0;
		},
		-1
	);
}

const mata::Word probe_word(512, 97);

template <typename F> int mutate(Nfa* aut, F&& op) {
	return guarded(
		[&] {
			op(*aut);
			return 0;
		},
		-1
	);
}
} // namespace

extern "C" {

Nfa* mcb_as_dfa(const Nfa* aut) {
	return boxed([&] { return mata::nfa::as_dfa(*aut); });
}

Nfa* mcb_as_dfa_owned(Nfa* aut) {
	return boxed([&] { return mata::nfa::as_dfa(std::move(*aut)); });
}

int mcb_is_flat(const Nfa* aut) {
	return guarded([&] { return aut->is_flat() ? 1 : 0; }, -1);
}

int mcb_clear_nfa(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.clear(); });
}

int mcb_add_state_at(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.add_state(static_cast<mata::State>(nfa.num_of_states() + 63)); });
}

int mcb_add_state(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.add_state(); });
}

int mcb_make_complete(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.make_complete(nfa.delta.get_used_symbols_vec()); });
}

int mcb_swap_final_nonfinal(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.swap_final_nonfinal(); });
}

int mcb_is_deterministic(const Nfa* aut) {
	return guarded([&] { return aut->is_deterministic() ? 1 : 0; }, -1);
}

uint32_t* mcb_nfa_post(const Nfa* aut, size_t* len) {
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

int mcb_insert_word(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.insert_word(nfa.add_state(0), probe_word, 0); });
}

int mcb_insert_word_to_new(Nfa* aut) {
	return mutate(aut, [](Nfa& nfa) { nfa.insert_word(nfa.add_state(0), probe_word); });
}

int mcb_is_identical(const Nfa* lhs, const Nfa* rhs) {
	return guarded([&] { return lhs->is_identical(*rhs) ? 1 : 0; }, -1);
}

int mcb_is_identical_self(const Nfa* aut) { return mcb_is_identical(aut, aut); }

int mcb_has_epsilon_label(const Nfa* aut) {
	return guarded(
		[&] {
			for (const auto& post : aut->delta) {
				if (!post.empty() && Nfa::is_epsilon(post.back().symbol)) { return 1; }
			}
			return 0;
		},
		-1
	);
}

uint32_t* mcb_get_symbols_to_work_with(const Nfa* aut, size_t* len) {
	return guarded(
		[&] {
			const auto symbols = aut->get_symbols_to_work_with();
			*len = symbols.size();
			auto* out = new uint32_t[symbols.size()];
			size_t i = 0;
			for (const mata::Symbol symbol : symbols) { out[i++] = symbol; }
			return out;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_unify_initial(Nfa* aut) { return unify_initial(aut, false); }

int mcb_unify_initial_forced(Nfa* aut) { return unify_initial(aut, true); }

int mcb_unify_final(Nfa* aut) { return unify_final(aut, false); }

int mcb_unify_final_forced(Nfa* aut) { return unify_final(aut, true); }

Nfa* mcb_get_one_letter_aut(const Nfa* aut) {
	return boxed([&] { return aut->get_one_letter_aut(); });
}

// Without an alphabet: the automaton's own symbols, which `resolve_alphabet()` computes on every call.
int mcb_is_complete(const Nfa* aut) {
	return guarded([&] { return aut->is_complete() ? 1 : 0; }, -1);
}

int mcb_is_minimal(const Nfa* aut) {
	return guarded([&] { return aut->is_minimal() ? 1 : 0; }, -1);
}

Nfa* mcb_concatenate_cube(const Nfa* aut) {
	return boxed([&] { return mata::nfa::concatenate_nth_power(*aut, 3); });
}

Nfa* mcb_complement_brzozowski(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::complement_brzozowski(*aut, aut->delta.get_used_symbols_vec()); });
}

Nfa* mcb_union_det_complete(const Nfa* lhs, const Nfa* rhs) {
	return boxed([&] { return mata::nfa::union_det_complete(*lhs, *rhs); });
}

} // extern "C"
