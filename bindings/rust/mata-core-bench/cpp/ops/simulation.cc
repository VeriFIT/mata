#include <algorithm>
#include <cstdint>
#include <vector>

#include "glue.hh"
#include "mata/nfa/algorithms.hh"
// libmata's bit-row simulation is internal: its header is not installed, so it comes from the source tree this
//  crate lives in, which is the revision of the libmata it links.
#include "../../../../../src/simulation-bit-row.hh"

using mata::simulation::BitRowRelation;

namespace {

// The rows of a BitRowRelation, which keeps them private: an explicit instantiation may name a private member.
struct RowsTag {
	using type = std::vector<std::uint64_t> BitRowRelation::*;
	friend type rows_member(RowsTag);
};
template <typename Tag, typename Tag::type Member> struct Expose {
	friend typename Tag::type rows_member(Tag) { return Member; }
};
template struct Expose<RowsTag, &BitRowRelation::rows_>;

/// FNV-1a over the words of @p rows, as mata-core-bench hashes mata-core's rows.
std::uint64_t fnv1a(const std::vector<std::uint64_t>& rows) {
	std::uint64_t hash{0xcb'f2'9c'e4'84'22'23'25ULL};
	for (const std::uint64_t word : rows) {
		hash ^= word;
		hash *= 0x1'00'00'00'01'b3ULL;
	}
	return hash;
}

// Pack the rows in 64-bit words before hashing, as the Rust side does.
std::uint64_t hash_relation(const Simlib::Util::BinaryRelation& relation) {
	std::uint64_t hash{0xcb'f2'9c'e4'84'22'23'25ULL};
	const size_t size{relation.size()};
	for (size_t r{0}; r < size; ++r) {
		for (size_t start{0}; start < size; start += 64) {
			const size_t end{std::min(start + 64, size)};
			std::uint64_t word{0};
			for (size_t c{start}; c < end; ++c) {
				word |= static_cast<std::uint64_t>(relation.get(r, c)) << (c - start);
			}
			hash = (hash ^ word) * 0x1'00'00'00'01'b3ULL;
		}
	}
	return hash;
}

} // namespace

extern "C" {

Nfa* mcb_reduce(const Nfa* aut) {
	return boxed([&] { return mata::nfa::reduce(*aut); });
}

/// FNV-1a of the rows of libmata's bit-row forward direct simulation of @p aut.
std::uint64_t mcb_fw_direct_simulation_bit_row(const Nfa* aut) {
	const BitRowRelation relation{mata::simulation::bit_row_fw_direct_simulation(*aut)};
	return fnv1a(relation.*rows_member(RowsTag{}));
}

int mcb_fw_direct_simulation(const Nfa* aut, std::uint64_t* hash) {
	return guarded(
		[&] {
			const auto relation =
				mata::nfa::algorithms::compute_relation(*aut, {{"relation", "simulation"}, {"direction", "forward"}});
			*hash = hash_relation(relation);
			return 0;
		},
		-1
	);
}

uint32_t* mcb_identical_successor_classes(const Nfa* aut, size_t* len) {
	return guarded(
		[&] {
			const auto classes = mata::nfa::algorithms::identical_successor_classes(*aut, aut->num_of_states());
			auto* result = new uint32_t[classes.size()];
			std::ranges::copy(classes, result);
			*len = classes.size();
			return result;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

/// Whether libmata leaves @p aut to the simlib engine rather than computing its simulation on bit rows.
int mcb_skips_bit_row_simulation(const Nfa* aut) { return mata::simulation::computes_bit_row_simulation(*aut) ? 0 : 1; }

} // extern "C"
