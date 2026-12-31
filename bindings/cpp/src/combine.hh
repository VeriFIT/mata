/** @file
 * @brief Unions and concatenations of automata and transducers, over symbols or over intervals; not installed.
 */

#ifndef MATA_SRC_COMBINE_HH_
#define MATA_SRC_COMBINE_HH_

#include <cstddef>
#include <stdexcept>
#include <type_traits>
#include <utility>

#include "ffi/bridge/ops.hh"
#include "ffi/check.hh"
#include "mata/types.hh"
#include "mata/utils/assert.hh"

namespace mata::internal {

/// An automaton whose states have levels, i.e., a transducer.
template <typename Automaton>
concept HasLevels = requires(const Automaton& automaton) { automaton.levels.num_of_levels; };

/// Two transducers have to have the same number of levels.
template <typename Automaton>
void assert_same_levels([[maybe_unused]] const Automaton& lhs, [[maybe_unused]] const Automaton& rhs) {
	if constexpr (HasLevels<Automaton>) { MATA_ASSERT(lhs.levels.num_of_levels == rhs.levels.num_of_levels); }
}

/// An automaton without states. A transducer has as many levels as @p automaton.
template <typename Automaton> Automaton empty_like([[maybe_unused]] const Automaton& automaton) {
	if constexpr (HasLevels<Automaton>) {
		return Automaton::with_levels(automaton.levels.num_of_levels);
	} else {
		return Automaton{};
	}
}

/// @p operand without its alphabets, which a concatenation does not have. Its parts are copied or moved, as it is
/// given.
template <typename Operand> std::remove_cvref_t<Operand> parts_of(Operand&& operand) {
	using Automaton = std::remove_cvref_t<Operand>;
	if constexpr (HasLevels<Automaton>) {
		return Automaton{
			std::forward<Operand>(operand).delta, std::forward<Operand>(operand).initial,
			std::forward<Operand>(operand).final, std::forward<Operand>(operand).levels
		};
	} else {
		return Automaton{
			std::forward<Operand>(operand).delta, std::forward<Operand>(operand).initial,
			std::forward<Operand>(operand).final
		};
	}
}

/// Adds the words of @p other to @p automaton and leaves @p other empty. They have to be two objects.
template <typename Automaton> void unite_nondet(Automaton& automaton, Automaton& other) {
	assert_same_levels(automaton, other);
	if (automaton.final.empty() || automaton.initial.empty()) {
		// Together with its alphabets.
		automaton = std::move(other);
	} else if (!other.final.empty() && !other.initial.empty()) {
		check_num_of_states(automaton.num_of_states() + other.num_of_states());
		ffi::check(ffi::unite(automaton, other));
	}
	other = empty_like(other);
}

/// The union of two automata, which may be one object. An operand that is not constant is left empty.
template <typename Lhs, typename Rhs> std::remove_cvref_t<Lhs> union_nondet(Lhs&& lhs, Rhs&& rhs) {
	using Automaton = std::remove_cvref_t<Lhs>;
	if constexpr (!std::is_lvalue_reference_v<Lhs>) {
		// One object is copied before it is consumed.
		if (&lhs == &rhs) { return union_nondet(std::move(lhs), Automaton{rhs}); }
	}
	Automaton result{std::forward<Lhs>(lhs)};
	result.unite_nondet_with(std::forward<Rhs>(rhs));
	return result;
}

/// Whether the transitions of @p lhs and @p rhs read the same symbols.
template <typename Automaton> bool have_same_symbols(const Automaton& lhs, const Automaton& rhs) {
	if constexpr (requires { lhs.get_used_intervals(); }) {
		return lhs.get_used_intervals() == rhs.get_used_intervals();
	} else {
		return lhs.get_symbols_to_work_with() == rhs.get_symbols_to_work_with();
	}
}

/// The union of two deterministic automata that are complete over the same symbols, as their product.
template <typename Automaton> Automaton union_det_complete(const Automaton& lhs, const Automaton& rhs) {
	if (!lhs.is_deterministic() || !rhs.is_deterministic()) {
		throw std::invalid_argument{"union_det_complete requires deterministic automata."};
	}
	if (!lhs.is_complete() || !rhs.is_complete()) {
		throw std::invalid_argument{"union_det_complete requires complete automata."};
	}
	// The product has no transitions under a symbol of only one automaton, so it would miss the words with it. Without
	//  final states in one automaton, the union is the other one.
	if (!lhs.final.empty() && !rhs.final.empty() && !have_same_symbols(lhs, rhs)) {
		throw std::invalid_argument{"union_det_complete requires automata that are complete over the same symbols."};
	}
	return product(lhs, rhs, ProductFinalStateCondition::Or, EPSILON);
}

/// Appends @p other to @p automaton and leaves @p other empty. They have to be two objects.
template <typename Automaton> void concatenate(Automaton& automaton, Automaton& other) {
	assert_same_levels(automaton, other);
	check_num_of_states(automaton.num_of_states() + other.num_of_states());
	ffi::check(ffi::concatenate(automaton, other));
	other = empty_like(other);
}

/// The maps from the states of the operands to those of the concatenation, @c nullptr for one that is not requested.
struct Renamings {
	StateRenaming* lhs;
	StateRenaming* rhs;

	/// Fills the requested maps. The states of lhs keep their numbers and those of rhs follow them. A state is left out
	///  if its number is not below @p num_of_states, the number of states of the result.
	void fill(const size_t num_of_lhs_states, const size_t num_of_rhs_states, const size_t num_of_states) const {
		fill(lhs, num_of_lhs_states, 0, num_of_states);
		fill(rhs, num_of_rhs_states, num_of_lhs_states, num_of_states);
	}

  private:
	static void fill(
		StateRenaming* const renaming,
		const size_t num_of_operand_states,
		const size_t offset,
		const size_t num_of_states
	) {
		if (renaming == nullptr) { return; }
		renaming->clear();
		renaming->reserve(num_of_operand_states);
		for (size_t state{0}; state < num_of_operand_states && offset + state < num_of_states; ++state) {
			renaming->emplace(static_cast<State>(state), static_cast<State>(offset + state));
		}
	}
};

/// Whether the concatenation of @p lhs and @p rhs has no state of either operand, i.e., is the empty automaton.
template <typename Automaton> bool concatenation_is_empty(const Automaton& lhs, const Automaton& rhs) {
	return lhs.num_of_states() == 0 || rhs.num_of_states() == 0 || lhs.initial.empty() || lhs.final.empty() ||
		   rhs.initial.empty() || rhs.final.empty();
}

/// The concatenation if @c concatenation_is_empty(). The maps still describe the full one.
template <typename Automaton>
Automaton concatenate_empty(const Automaton& lhs, const Automaton& rhs, const Renamings& renamings) {
	const size_t num_of_states{lhs.num_of_states() + rhs.num_of_states()};
	check_num_of_states(num_of_states);
	renamings.fill(lhs.num_of_states(), rhs.num_of_states(), num_of_states);
	return empty_like(lhs);
}

/// The concatenation if it is not @c concatenation_is_empty(). It takes the parts of both operands.
template <typename Automaton>
Automaton concatenate_nonempty(
	Automaton& lhs, Automaton& rhs, const Symbol epsilon, const bool use_epsilon, const Renamings& renamings
) {
	const size_t num_of_lhs_states{lhs.num_of_states()};
	const size_t num_of_rhs_states{rhs.num_of_states()};
	check_num_of_states(num_of_lhs_states + num_of_rhs_states);

	Automaton result{parts_of(std::move(lhs))};
	ffi::check(
		use_epsilon ? ffi::concatenate_over(result, rhs, epsilon)
					: ffi::concatenate_and_remove_epsilon(result, rhs, epsilon)
	);
	renamings.fill(num_of_lhs_states, num_of_rhs_states, result.num_of_states());
	return result;
}

/**
 * @brief The concatenation of two automata, which may be one object. An operand that is not constant is left empty.
 *
 * @param epsilon A copy, since the symbol of the caller may be in one of the maps, which are cleared.
 * @param use_epsilon Whether transitions under @p epsilon connect the operands. Otherwise, they read nothing, and the
 *  result has none.
 */
template <typename Lhs, typename Rhs>
std::remove_cvref_t<Lhs>
	concatenate_eps(Lhs&& lhs, Rhs&& rhs, const Symbol epsilon, const bool use_epsilon, const Renamings& renamings) {
	using Automaton = std::remove_cvref_t<Lhs>;
	assert_same_levels<Automaton>(lhs, rhs);
	if constexpr (std::is_lvalue_reference_v<Lhs>) {
		// Do not copy possibly large operands only to throw them away.
		if (concatenation_is_empty(lhs, rhs)) { return concatenate_empty(lhs, rhs, renamings); }
		Automaton copy{parts_of(lhs)};
		if constexpr (requires { copy.delta.reserve(size_t{}); }) {
			// Room for both operands before the second one is copied, which keeps the peak memory low.
			copy.delta.reserve(lhs.num_of_states() + rhs.num_of_states());
		}
		return concatenate_eps(std::move(copy), parts_of(rhs), epsilon, use_epsilon, renamings);
	} else if constexpr (std::is_lvalue_reference_v<Rhs>) {
		// `rhs` may be `lhs`: the copy is made before `lhs` is consumed.
		return concatenate_eps(std::move(lhs), parts_of(rhs), epsilon, use_epsilon, renamings);
	} else {
		if (&lhs == &rhs) { return concatenate_eps(std::move(lhs), parts_of(rhs), epsilon, use_epsilon, renamings); }
		Automaton result{
			concatenation_is_empty(lhs, rhs) ? concatenate_empty(lhs, rhs, renamings)
											 : concatenate_nonempty(lhs, rhs, epsilon, use_epsilon, renamings)
		};
		lhs = empty_like(lhs);
		rhs = empty_like(rhs);
		return result;
	}
}

/// The concatenation of @p exponent copies of @p automaton, which is left empty.
template <typename Automaton> Automaton concatenate_nth_power(Automaton& automaton, const unsigned exponent) {
	const size_t num_of_states{automaton.num_of_states()};
	// The result has the state of the empty word and those of `exponent` copies.
	if (num_of_states != 0 && exponent > (Limits::max_num_of_states - 1) / num_of_states) { throw_state_overflow(); }
	Automaton result{};
	ffi::check(ffi::power(automaton, exponent, result));
	return result;
}

} // namespace mata::internal

#endif // MATA_SRC_COMBINE_HH_
