#include <algorithm>
#include <functional>
#include <limits>
#include <vector>

#include "glue.hh"
#include "mata/nfa/algorithms.hh"

extern "C" {

int mcb_trim(Nfa* aut) {
	return guarded(
		[&] {
			aut->trim();
			return 0;
		},
		-1
	);
}

uint32_t* mcb_trim_with_renaming(Nfa* aut, size_t* len) {
	return guarded(
		[&] {
			*len = aut->num_of_states();
			mata::StateRenaming renaming;
			aut->trim(&renaming);
			auto* out = new uint32_t[*len];
			std::fill_n(out, *len, std::numeric_limits<uint32_t>::max());
			for (const auto& [state, renamed] : renaming) { out[state] = renamed; }
			return out;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

Nfa* mcb_trim_between(const Nfa* aut) {
	return boxed([&] {
		mata::utils::SparseSet<mata::State> initial{};
		mata::utils::SparseSet<mata::State> final{};
		if (aut->num_of_states() != 0) {
			initial.insert(0);
			final.insert(aut->num_of_states() - 1);
		}
		return mata::nfa::trim(*aut, nullptr, std::cref(initial), std::cref(final));
	});
}

Nfa* mcb_revert(const Nfa* aut) {
	return boxed([&] { return mata::nfa::revert(*aut); });
}

Nfa* mcb_union_nondet(const Nfa* lhs, const Nfa* rhs) {
	return boxed([&] { return mata::nfa::union_nondet(*lhs, *rhs); });
}

Nfa* mcb_concatenate(const Nfa* lhs, const Nfa* rhs) {
	return boxed([&] { return mata::nfa::concatenate(*lhs, *rhs); });
}

/// Concatenation with explicit epsilon and keep/drop of the connecting transitions.
Nfa* mcb_concatenate_eps(const Nfa* lhs, const Nfa* rhs, unsigned int epsilon, unsigned char use_epsilon) {
	return boxed([&] { return mata::nfa::algorithms::concatenate_eps(*lhs, *rhs, epsilon, use_epsilon != 0); });
}

Nfa* mcb_concatenate_with_renamings(
	const Nfa* lhs, const Nfa* rhs, unsigned int epsilon, unsigned char use_epsilon, uint32_t** maps, size_t* len
) {
	return boxed([&] {
		mata::StateRenaming lhs_renaming;
		mata::StateRenaming rhs_renaming;
		Nfa result{
			mata::nfa::algorithms::concatenate_eps(*lhs, *rhs, epsilon, use_epsilon != 0, &lhs_renaming, &rhs_renaming)
		};
		*len = 1 + lhs->num_of_states() + rhs->num_of_states();
		*maps = new uint32_t[*len];
		(*maps)[0] = lhs->num_of_states();
		for (const auto& [state, renamed] : lhs_renaming) { (*maps)[1 + state] = renamed; }
		for (const auto& [state, renamed] : rhs_renaming) { (*maps)[1 + lhs->num_of_states() + state] = renamed; }
		return result;
	});
}

int mcb_concatenate_in_place(Nfa* lhs, const Nfa* rhs) {
	return guarded(
		[&] {
			lhs->concatenate(*rhs);
			return 0;
		},
		-1
	);
}

Nfa* mcb_remove_epsilon_copy(const Nfa* aut) {
	return boxed([&] { return mata::nfa::remove_epsilon(*aut); });
}

int mcb_remove_epsilon(Nfa* aut) {
	return guarded(
		[&] {
			aut->remove_epsilon();
			return 0;
		},
		-1
	);
}

int mcb_is_lang_empty(const Nfa* aut) {
	return guarded([&] { return aut->is_lang_empty() ? 1 : 0; }, -1);
}

int mcb_is_acyclic(const Nfa* aut) {
	return guarded([&] { return aut->is_acyclic() ? 1 : 0; }, -1);
}

/// Complements @p aut over the symbols of its transitions. The symbols are collected by an explicit loop, as on
///  the Rust side: Delta::get_used_symbols() caches its result in the delta, which copies of the input may carry.
int mcb_complement_deterministic(Nfa* aut) {
	return guarded(
		[&] {
			std::vector<mata::Symbol> symbols;
			for (const mata::nfa::StatePost& post : aut->delta) {
				for (const mata::nfa::SymbolPost& symbol_post : post) { symbols.push_back(symbol_post.symbol); }
			}
			std::ranges::sort(symbols);
			symbols.erase(std::ranges::unique(symbols).begin(), symbols.end());
			aut->complement_deterministic(
				mata::utils::OrdVector<mata::Symbol>{mata::utils::sorted_unique, std::move(symbols)}
			);
			return 0;
		},
		-1
	);
}

} // extern "C"
