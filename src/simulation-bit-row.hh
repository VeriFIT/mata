#ifndef MATA_SIMULATION_BIT_ROW_HH
#define MATA_SIMULATION_BIT_ROW_HH

#include "mata/relation.hh"

#include <bit>
#include <cstdint>
#include <limits>
#include <span>
#include <utility>
#include <vector>

namespace mata::simulation {

/// A relation on states as rows of bits: bit q of row p is whether q simulates p.
class BitRowRelation {
  public:
	BitRowRelation(const size_t num_of_states, std::vector<std::uint64_t> rows)
		: num_of_states_{num_of_states},
		  num_of_words_{(num_of_states + 63) / 64},
		  rows_{std::move(rows)} {}

	bool get(const size_t p, const size_t q) const {
		return ((rows_[(p * num_of_words_) + (q / 64)] >> (q % 64)) & 1) != 0;
	}

	/// As Simlib::Util::BinaryRelation::get_symmetric_quotient_projection(), on the set bits of the rows only.
	void get_symmetric_quotient_projection(std::vector<size_t>& quot_proj) const {
		constexpr size_t NO_PROJECTION{std::numeric_limits<size_t>::max()};
		quot_proj.assign(num_of_states_, NO_PROJECTION);
		for (size_t p{0}; p < num_of_states_; ++p) {
			if (quot_proj[p] != NO_PROJECTION) { continue; }
			quot_proj[p] = p;
			const size_t first_word{(p + 1) / 64};
			for (size_t word{first_word}; word < num_of_words_; ++word) {
				std::uint64_t bits{rows_[(p * num_of_words_) + word]};
				if (word == first_word) { bits &= ~std::uint64_t{0} << ((p + 1) % 64); }
				for (; bits != 0; bits &= bits - 1) {
					const size_t q{(word * 64) + static_cast<size_t>(std::countr_zero(bits))};
					if (get(q, p)) { quot_proj[q] = p; }
				}
			}
		}
	}

  private:
	size_t num_of_states_;
	size_t num_of_words_;
	std::vector<std::uint64_t> rows_;
};

bool computes_bit_row_simulation(const Automaton& aut);
BitRowRelation bit_row_fw_direct_simulation(const Automaton& aut, std::span<const Level> levels = {});

} // namespace mata::simulation

#endif
