/** @file
 * @brief Basic types of NFAs whose transitions are labelled by symbol intervals.
 */

#ifndef MATA_NFAINTV_TYPES_HH
#define MATA_NFAINTV_TYPES_HH

#include "mata/nfa/types.hh"

#include <cstdint>
#include <ostream>

namespace mata::nfaintv {

using State = mata::State;
using StateSet = mata::StateSet;
using Symbol = mata::Symbol;
using Word = mata::Word;
using Run = mata::Run;
using Limits = nfa::Limits;
using StateRenaming = nfa::StateRenaming;
/// Target states of one interval: an ordered set that stores small sets inline.
using Targets = mata::SmallStateSet;

using mata::EPSILON;
/// The NFT wildcard value. It is also a boundary between interval entries, so an NFT's explicit DONT_CARE singleton
///  is preserved by conversion. In an NFA the value remains an ordinary singleton symbol.
inline constexpr Symbol DONT_CARE{EPSILON - 1};

/**
 * @brief The symbols from @c lo to @c hi, both inclusive. A single symbol @c a is @c [a, a].
 *
 * @c EPSILON never shares an interval with an ordinary symbol: it is the largest @c Symbol, and an epsilon
 *  transition is the interval @c [EPSILON, EPSILON].
 *
 * The functions that add an interval to an automaton, remove one, or read one in an alphabet throw
 *  @c std::invalid_argument for one with @c lo > @c hi or one joining ordinary symbols and @c EPSILON.
 */
struct Interval {
	Symbol lo{};
	Symbol hi{};

	constexpr Interval() = default;
	/// The single symbol @p symbol.
	constexpr explicit Interval(const Symbol symbol) : lo{symbol}, hi{symbol} {}
	constexpr Interval(const Symbol lo, const Symbol hi) : lo{lo}, hi{hi} {}

	constexpr bool contains(const Symbol symbol) const { return lo <= symbol && symbol <= hi; }
	/// The number of symbols, which needs 33 bits for the whole symbol space.
	constexpr uint64_t size() const { return uint64_t{hi} - lo + 1; }
	constexpr bool is_epsilon() const { return lo == EPSILON; }

	constexpr bool operator==(const Interval&) const = default;
	constexpr auto operator<=>(const Interval&) const = default;
};

inline std::ostream& operator<<(std::ostream& os, const Interval& interval) {
	if (interval.lo == interval.hi) { return os << interval.lo; }
	return os << '[' << interval.lo << '-' << interval.hi << ']';
}

/// The transitions under @c interval to @c target, for a post.
struct IntervalMove {
	Interval interval;
	State target;
};

} // namespace mata::nfaintv

#endif // MATA_NFAINTV_TYPES_HH
