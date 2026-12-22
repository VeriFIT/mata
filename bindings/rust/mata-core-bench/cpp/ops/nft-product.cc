#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using mata::nft::JumpMode;
using mata::nft::State;

namespace {

using ProductMap = std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>;

Nft* intersection(const Nft* lhs, const Nft* rhs, const JumpMode jump_mode) {
	return boxed_nft([&] { return mata::nft::intersection(*lhs, *rhs, nullptr, jump_mode); });
}

/// The product as composition builds it, with every state of both operands a non-auxiliary one.
Nft* composition_product(const Nft* lhs, const Nft* rhs, const JumpMode jump_mode) {
	return boxed_nft([&] {
		const auto both_final = [&](const State lhs_state, const State rhs_state) {
			return lhs->final.contains(lhs_state) && rhs->final.contains(rhs_state);
		};
		return mata::nft::algorithms::composition_product(
			*lhs, *rhs, both_final, jump_mode, static_cast<State>(lhs->num_of_states()),
			static_cast<State>(rhs->num_of_states())
		);
	});
}

int is_included(const Nft* smaller, const Nft* bigger, const JumpMode jump_mode) {
	return guarded([&] { return mata::nft::is_included(*smaller, *bigger, nullptr, jump_mode) ? 1 : 0; }, -1);
}

int are_equivalent(const Nft* lhs, const Nft* rhs, const JumpMode jump_mode) {
	return guarded([&] { return mata::nft::are_equivalent(*lhs, *rhs, jump_mode) ? 1 : 0; }, -1);
}

} // namespace

extern "C" {

Nft* mcb_nft_intersection(const Nft* lhs, const Nft* rhs) { return intersection(lhs, rhs, JumpMode::RepeatSymbol); }

Nft* mcb_nft_intersection_adc(const Nft* lhs, const Nft* rhs) {
	return intersection(lhs, rhs, JumpMode::AppendDontCares);
}

Nft* mcb_nft_composition_product(const Nft* lhs, const Nft* rhs) {
	return composition_product(lhs, rhs, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_intersection_no_jump(const Nft* lhs, const Nft* rhs) { return intersection(lhs, rhs, JumpMode::NoJump); }

Nft* mcb_nft_composition_product_no_jump(const Nft* lhs, const Nft* rhs) {
	return composition_product(lhs, rhs, JumpMode::NoJump);
}

Nft* mcb_nft_product_aux(const Nft* lhs, const Nft* rhs, uint32_t** map, size_t* len) {
	return boxed_nft([&] {
		ProductMap product_map{};
		const auto lhs_final_only = [&](const State lhs_state, const State rhs_state) {
			return lhs->final.contains(lhs_state) && !rhs->final.contains(rhs_state);
		};
		Nft result{mata::nft::algorithms::product(*lhs, *rhs, lhs_final_only, &product_map, JumpMode::NoJump, 2, 2)};
		std::vector<std::pair<std::pair<State, State>, State>> entries{product_map.begin(), product_map.end()};
		std::ranges::sort(entries);
		*len = 3 * entries.size();
		*map = new uint32_t[*len];
		size_t at{0};
		for (const auto& [pair, product] : entries) {
			(*map)[at++] = pair.first;
			(*map)[at++] = pair.second;
			(*map)[at++] = product;
		}
		return result;
	});
}

int mcb_nft_is_included(const Nft* smaller, const Nft* bigger) {
	return is_included(smaller, bigger, JumpMode::RepeatSymbol);
}

int mcb_nft_is_included_adc(const Nft* smaller, const Nft* bigger) {
	return is_included(smaller, bigger, JumpMode::AppendDontCares);
}

int mcb_nft_is_included_no_jump(const Nft* smaller, const Nft* bigger) {
	return is_included(smaller, bigger, JumpMode::NoJump);
}

int mcb_nft_is_included_self(const Nft* aut) { return is_included(aut, aut, JumpMode::RepeatSymbol); }

int mcb_nft_are_equivalent(const Nft* lhs, const Nft* rhs) { return are_equivalent(lhs, rhs, JumpMode::RepeatSymbol); }

} // extern "C"
