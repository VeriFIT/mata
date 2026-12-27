#include <cstdint>
#include <vector>

#include "glue.hh"
#include "mata/nfa/algorithms.hh"

using Simlib::Util::PartitionRelation;

namespace {

// The members of a PartitionRelation, which keeps them private: an explicit instantiation may name a private member.
struct BlockOfTag {
	using type = std::vector<size_t> PartitionRelation::*;
	friend type block_of_member(BlockOfTag);
};
struct RowBeginTag {
	using type = std::vector<size_t> PartitionRelation::*;
	friend type row_begin_member(RowBeginTag);
};
struct ColumnsTag {
	using type = std::vector<size_t> PartitionRelation::*;
	friend type columns_member(ColumnsTag);
};
template <typename Tag, typename Tag::type Member> struct ExposeBlockOf {
	friend typename Tag::type block_of_member(Tag) { return Member; }
};
template <typename Tag, typename Tag::type Member> struct ExposeRowBegin {
	friend typename Tag::type row_begin_member(Tag) { return Member; }
};
template <typename Tag, typename Tag::type Member> struct ExposeColumns {
	friend typename Tag::type columns_member(Tag) { return Member; }
};
template struct ExposeBlockOf<BlockOfTag, &PartitionRelation::block_of_>;
template struct ExposeRowBegin<RowBeginTag, &PartitionRelation::row_begin_>;
template struct ExposeColumns<ColumnsTag, &PartitionRelation::columns_>;

void fnv1a_step(std::uint64_t& hash, const std::uint64_t value) {
	hash ^= value;
	hash *= 0x1'00'00'00'01'b3ULL;
}

/// FNV-1a over the size, the block of each element, then the length and the blocks of each row of the block
///  relation, as mata-core-bench hashes mata-core's partition relation.
std::uint64_t hash_partition_relation(const PartitionRelation& relation) {
	const std::vector<size_t>& block_of{relation.*block_of_member(BlockOfTag{})};
	const std::vector<size_t>& row_begin{relation.*row_begin_member(RowBeginTag{})};
	const std::vector<size_t>& columns{relation.*columns_member(ColumnsTag{})};
	std::uint64_t hash{0xcb'f2'9c'e4'84'22'23'25ULL};
	fnv1a_step(hash, block_of.size());
	for (const size_t block : block_of) { fnv1a_step(hash, block); }
	for (size_t b{0}; b + 1 < row_begin.size(); ++b) {
		fnv1a_step(hash, row_begin[b + 1] - row_begin[b]);
		for (size_t k{row_begin[b]}; k < row_begin[b + 1]; ++k) { fnv1a_step(hash, columns[k]); }
	}
	return hash;
}

/// The reachable states of @p aut as a BoolVector.
mata::BoolVector reachable_states(const Nfa& aut) {
	mata::BoolVector states(aut.num_of_states(), false);
	for (const mata::nfa::State q : aut.get_reachable_states()) { states[q] = true; }
	return states;
}

Nfa reduce_with(const Nfa& aut, const char* algorithm, const char* type, const char* direction) {
	mata::ParameterMap params{{"algorithm", algorithm}, {"direction", direction}};
	if (type != nullptr) { params["type"] = type; }
	return mata::nfa::reduce(aut, nullptr, params);
}

} // namespace

extern "C" {

Nfa* mcb_reduce_simulation_backward(const Nfa* aut) {
	return boxed([&] { return reduce_with(*aut, "simulation", nullptr, "backward"); });
}

Nfa* mcb_reduce_residual_with_forward(const Nfa* aut) {
	return boxed([&] { return reduce_with(*aut, "residual", "with", "forward"); });
}

Nfa* mcb_reduce_residual_with_backward(const Nfa* aut) {
	return boxed([&] { return reduce_with(*aut, "residual", "with", "backward"); });
}

Nfa* mcb_reduce_residual_after_forward(const Nfa* aut) {
	return boxed([&] { return reduce_with(*aut, "residual", "after", "forward"); });
}

Nfa* mcb_reduce_residual_after_backward(const Nfa* aut) {
	return boxed([&] { return reduce_with(*aut, "residual", "after", "backward"); });
}

Nfa* mcb_reduce_residual_with(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::reduce_residual_with(*aut); });
}

Nfa* mcb_reduce_residual_after(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::reduce_residual_after(*aut); });
}

/// The quotient of the reachable states of @p aut by its forward direct simulation as a BinaryRelation.
Nfa* mcb_quotient_by_simulation_reachable(const Nfa* aut) {
	return boxed([&] {
		const auto relation = mata::nfa::algorithms::compute_relation(*aut);
		std::vector<size_t> quot_proj;
		relation.get_symmetric_quotient_projection(quot_proj);
		const mata::BoolVector states{reachable_states(*aut)};
		return mata::nfa::algorithms::quotient_by_simulation(*aut, relation, quot_proj, &states);
	});
}

/// The quotient of the reachable states of @p aut by its forward direct simulation as a PartitionRelation.
Nfa* mcb_quotient_by_partition_reachable(const Nfa* aut) {
	return boxed([&] {
		const PartitionRelation relation{mata::nfa::algorithms::compute_partition_relation(*aut)};
		std::vector<size_t> quot_proj;
		relation.get_symmetric_quotient_projection(quot_proj);
		const mata::BoolVector states{reachable_states(*aut)};
		return mata::nfa::algorithms::quotient_by_simulation(*aut, relation, quot_proj, &states);
	});
}

int mcb_compute_partition_relation(const Nfa* aut, std::uint64_t* hash) {
	return guarded(
		[&] {
			*hash = hash_partition_relation(mata::nfa::algorithms::compute_partition_relation(*aut));
			return 0;
		},
		-1
	);
}

int mcb_is_included_hkc(const Nfa* smaller, const Nfa* bigger) {
	return guarded([&] { return mata::nfa::algorithms::is_included_hkc(*smaller, *bigger) ? 1 : 0; }, -1);
}

int mcb_is_included_hkc_dispatch(const Nfa* smaller, const Nfa* bigger) {
	return guarded(
		[&] { return mata::nfa::is_included(*smaller, *bigger, nullptr, nullptr, {{"algorithm", "hkc"}}) ? 1 : 0; }, -1
	);
}

int mcb_are_equivalent_hkc(const Nfa* lhs, const Nfa* rhs) {
	return guarded([&] { return mata::nfa::are_equivalent(*lhs, *rhs, {{"algorithm", "hkc"}}) ? 1 : 0; }, -1);
}

int mcb_are_equivalent_epsilon_as_symbol_antichains(const Nfa* lhs, const Nfa* rhs) {
	return guarded(
		[&] {
			return mata::nfa::algorithms::are_equivalent_epsilon_as_symbol(
					   *lhs, *rhs, nullptr, {{"algorithm", "antichains"}}
				   )
					   ? 1
					   : 0;
		},
		-1
	);
}

int mcb_are_equivalent_epsilon_as_symbol_hkc(const Nfa* lhs, const Nfa* rhs) {
	return guarded(
		[&] {
			return mata::nfa::algorithms::are_equivalent_epsilon_as_symbol(*lhs, *rhs, nullptr, {{"algorithm", "hkc"}})
					   ? 1
					   : 0;
		},
		-1
	);
}

/// HKC equivalence of @p aut with itself: the whole on-the-fly determinization up to congruence.
int mcb_are_equivalent_hkc_self(const Nfa* aut) {
	return guarded([&] { return mata::nfa::are_equivalent(*aut, *aut, {{"algorithm", "hkc"}}) ? 1 : 0; }, -1);
}

Nfa* mcb_reduce_sat_nfa(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::reduce_sat(*aut, "nfa", "cadical -q"); });
}

Nfa* mcb_reduce_sat_dfa(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::reduce_sat(*aut, "dfa", "cadical -q"); });
}

Nfa* mcb_reduce_sat_nfa_empty_epsilon(const Nfa* aut) {
	return boxed([&] { return mata::nfa::algorithms::reduce_sat(*aut, "nfa", "cadical -q", "empty"); });
}

/// Reduces over QDIMACS formulas; the command of an external QBF solver, and "letter" or "empty".
Nfa* mcb_reduce_qbf(const Nfa* aut, const char* solver, const char* epsilon) {
	return boxed([&] { return mata::nfa::algorithms::reduce_qbf(*aut, solver != nullptr ? solver : "", epsilon); });
}

} // extern "C"
