/** @file
 * @brief The subset construction on interval NFAs, computed on the intervals, and the complement built on it.
 *
 * The post of a macrostate is read once as pieces on which its targets do not change. Mata's classical construction
 *  on the expanded automaton reads the symbols of a piece in increasing order and maps all of them to one
 *  macrostate, created at the first one, so the macrostates are discovered and numbered as there.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"

#include "../intern-table.hh"
#include "subset-construction.hh"

#include <limits>
#include <stdexcept>
#include <tuple>

using namespace mata::nfaintv;
using mata::SubsetMap;

namespace {

using Entry = IntervalPost::Entry;
using MacrostateTable = mata::utils::InternTable<StateSet>;
using MacrostateDiscover = std::optional<algorithms::MacrostateDiscover>;

constexpr State UNSEEN{std::numeric_limits<State>::max()};

/// The parts of ascending pieces inside an alphabet, which is read forward once.
class AlphabetClip {
  public:
	/// Clips to @p alphabet, a normalized one, or to nothing if @c nullptr.
	explicit AlphabetClip(const std::vector<Interval>* const alphabet) : alphabet_{alphabet} {}

	/// Starts reading a new sequence of ascending pieces.
	void reset() { next_ = 0; }

	/// Calls @p f(part) for the parts of @p piece inside the alphabet until it returns false; false if it did.
	template <typename F> bool for_each_part(const Interval piece, F&& f) {
		if (alphabet_ == nullptr) { return f(piece); }
		const std::vector<Interval>& alphabet{*alphabet_};
		while (next_ < alphabet.size() && alphabet[next_].hi < piece.lo) { ++next_; }
		for (size_t i{next_}; i < alphabet.size() && alphabet[i].lo <= piece.hi; ++i) {
			if (!f(Interval{std::max(piece.lo, alphabet[i].lo), std::min(piece.hi, alphabet[i].hi)})) { return false; }
		}
		return true;
	}

  private:
	const std::vector<Interval>* alphabet_;
	size_t next_{0};
};

/// The subset construction of the deterministic @p aut: a renaming of its reachable part in mata's order, without
///  hashing one-state macrostates.
NfaIntv determinize_deterministic(
	const NfaIntv& aut, SubsetMap* const subset_map, const MacrostateDiscover& macrostate_discover, AlphabetClip clip
) {
	NfaIntv result{};
	const State initial_res{result.add_state()};
	result.initial.insert(initial_res);
	const State initial_orig{*aut.initial.begin()};
	if (aut.final.contains(initial_orig)) { result.final.insert(initial_res); }
	if (subset_map != nullptr) { (*subset_map)[StateSet{initial_orig}] = initial_res; }
	if (!internal::has_transitions(aut)) { return result; }
	if (macrostate_discover.has_value() && !(*macrostate_discover)(result, initial_res, StateSet{initial_orig})) {
		return result;
	}
	std::vector<State> renaming(aut.num_of_states(), UNSEEN);
	renaming[initial_orig] = initial_res;
	std::vector<State> worklist{initial_orig};
	while (!worklist.empty()) {
		const State state_orig{worklist.back()};
		worklist.pop_back();
		const State state_res{renaming[state_orig]};
		clip.reset();
		for (const Entry& entry : aut.delta[state_orig].entries()) {
			const State target_orig{entry.targets.front()};
			const bool go_on{clip.for_each_part(entry.interval(), [&](const Interval part) {
				State& target_res{renaming[target_orig]};
				const bool target_is_new{target_res == UNSEEN};
				if (target_is_new) {
					target_res = result.add_state();
					if (subset_map != nullptr) { (*subset_map)[StateSet{target_orig}] = target_res; }
					if (aut.final.contains(target_orig)) { result.final.insert(target_res); }
					worklist.push_back(target_orig);
				}
				result.delta.mutable_post(state_res).append(part, Targets{target_res});
				return !target_is_new || !macrostate_discover.has_value() ||
					   (*macrostate_discover)(result, target_res, StateSet{target_orig});
			})};
			if (!go_on) { return result; }
		}
	}
	return result;
}

/// Publish each new macrostate before the discovery callback can see it.
std::pair<State, bool> insert_macrostate(
	NfaIntv& result,
	MacrostateTable& macrostates,
	const NfaIntv& aut,
	SubsetMap* const subset_map,
	StateSet&& macrostate,
	const std::optional<uint32_t> hash = std::nullopt
) {
	const auto [state, inserted]{
		hash ? macrostates.insert_with_hash(std::move(macrostate), *hash) : macrostates.insert(std::move(macrostate))
	};
	if (inserted) {
		result.add_state();
		if (aut.final.intersects_with(macrostates[state])) { result.final.insert(state); }
		if (subset_map != nullptr) { subset_map->insert_or_assign(macrostates[state], state); }
	}
	return {state, inserted};
}

/// The subset construction of @p aut, as mata's generic classical one.
NfaIntv determinize_subsets(
	const NfaIntv& aut, SubsetMap* const subset_map, const MacrostateDiscover& macrostate_discover, AlphabetClip clip
) {
	NfaIntv result{};
	// Numbered as the states of the result.
	MacrostateTable macrostates{};
	const State initial_res{insert_macrostate(result, macrostates, aut, subset_map, StateSet{aut.initial}).first};
	result.initial.insert(initial_res);
	if (!internal::has_transitions(aut)) { return result; }
	if (macrostate_discover.has_value() && !(*macrostate_discover)(result, initial_res, macrostates[initial_res])) {
		return result;
	}
	std::vector<State> worklist{initial_res};
	internal::MacrostatePost post{true};
	while (!worklist.empty()) {
		const State state_res{worklist.back()};
		worklist.pop_back();
		clip.reset();
		// The macrostate is read before the first piece, so inserting new ones does not disturb the reading.
		const bool go_on{
			post.for_each_piece(aut.delta, macrostates[state_res], [&](const Interval piece, StateSet& targets) {
				State target_res{UNSEEN};
				return clip.for_each_part(piece, [&](const Interval part) {
					bool inserted{false};
					if (target_res == UNSEEN) {
						std::tie(target_res, inserted) = insert_macrostate(
							result, macrostates, aut, subset_map, std::move(targets), post.targets_hash()
						);
						if (inserted) { worklist.push_back(target_res); }
					}
					result.delta.mutable_post(state_res).append(part, Targets{target_res});
					return !inserted || !macrostate_discover.has_value() ||
						   (*macrostate_discover)(result, target_res, macrostates[target_res]);
				});
			})
		};
		if (!go_on) { return result; }
	}
	return result;
}

} // namespace

std::vector<Interval> internal::normalized(std::vector<Interval> intervals) {
	for (const Interval interval : intervals) {
		if (interval.lo > interval.hi) { throw std::invalid_argument("NfaIntv: an interval with lo > hi"); }
		if (interval.hi == EPSILON && !interval.is_epsilon()) {
			throw std::invalid_argument("NfaIntv: an interval joins ordinary symbols and EPSILON");
		}
	}
	std::ranges::sort(intervals);
	size_t last{0};
	for (size_t i{1}; i < intervals.size(); ++i) {
		if (intervals[i].is_epsilon() == intervals[last].is_epsilon() &&
			intervals[i].lo <= uint64_t{intervals[last].hi} + 1) {
			intervals[last].hi = std::max(intervals[last].hi, intervals[i].hi);
		} else {
			intervals[++last] = intervals[i];
		}
	}
	if (!intervals.empty()) { intervals.resize(last + 1); }
	return intervals;
}

bool internal::has_transitions(const NfaIntv& aut) {
	for (State state{0}; state < aut.delta.num_of_states(); ++state) {
		if (!aut.delta[state].empty()) { return true; }
	}
	return false;
}

void internal::restrict_to(NfaIntv& aut, const std::span<const Interval> alphabet) {
	IntervalPost restricted{};
	for (State state{0}; state < aut.delta.num_of_states(); ++state) {
		const std::span<const Entry> entries{aut.delta[state].entries()};
		const auto inside{[&](const Entry& entry) {
			const auto it{std::ranges::lower_bound(alphabet, entry.lo, {}, &Interval::hi)};
			return it != alphabet.end() && it->lo <= entry.lo && entry.hi <= it->hi;
		}};
		if (std::ranges::all_of(entries, inside)) { continue; }
		restricted.clear();
		size_t next{0};
		for (const Entry& entry : entries) {
			while (next < alphabet.size() && alphabet[next].hi < entry.lo) { ++next; }
			for (size_t i{next}; i < alphabet.size() && alphabet[i].lo <= entry.hi; ++i) {
				restricted.append(
					{std::max(entry.lo, alphabet[i].lo), std::min(entry.hi, alphabet[i].hi)}, entry.targets
				);
			}
		}
		std::swap(aut.delta.mutable_post(state), restricted);
	}
}

NfaIntv internal::determinize(
	const NfaIntv& aut,
	SubsetMap* const subset_map,
	const std::optional<std::function<bool(const NfaIntv&, State, const StateSet&)>>& macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols
) {
	std::optional<std::vector<Interval>> alphabet{};
	if (restrict_to_symbols != nullptr) { alphabet.emplace(normalized(*restrict_to_symbols)); }
	const AlphabetClip clip{alphabet.has_value() ? &*alphabet : nullptr};
	if (aut.is_deterministic()) { return determinize_deterministic(aut, subset_map, macrostate_discover, clip); }
	return determinize_subsets(aut, subset_map, macrostate_discover, clip);
}

NfaIntv internal::complement_classical(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (aut.is_deterministic()) { return internal::complement_classical(NfaIntv{aut}, alphabet); }
	const std::vector<Interval> symbols{alphabet.begin(), alphabet.end()};
	NfaIntv result{algorithms::determinize_four_russians(aut, {}, nullptr, std::nullopt, &symbols)};
	result.trim();
	result.complement_deterministic(alphabet);
	return result;
}

NfaIntv internal::complement_classical(NfaIntv&& aut, const std::span<const Interval> alphabet) {
	if (!aut.is_deterministic()) { return internal::complement_classical(aut, alphabet); }
	restrict_to(aut, alphabet);
	aut.trim();
	aut.complement_deterministic(alphabet);
	return std::move(aut);
}

NfaIntv internal::complement_brzozowski(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	NfaIntv result{algorithms::minimize_brzozowski(aut)};
	restrict_to(result, alphabet);
	// An empty language leaves the initial state alone, and it becomes the sink instead of a new one.
	const std::optional<State> sink{
		result.final.empty() && !result.initial.empty() ? std::optional<State>{*result.initial.begin()} : std::nullopt
	};
	result.complement_deterministic(alphabet, sink);
	return result;
}
