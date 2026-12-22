/** @file
 * @brief Member operations of interval NFTs.
 *
 * Word queries, epsilon closures, unification, completion, concatenation, epsilon removal and reversion are native.
 * Other symbol-aware operations use an @c AlphabetPartition or exact widening, and merge the result back.
 */

#include "mata/nftintv/nftintv.hh"

#include "../nft/nft-internal.hh"
#include "../nft/post-by-words.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"
#include "mata/nftintv/partition.hh"
#include "mata/utils/assert.hh"
#include "nftintv-internal.hh"

#include <algorithm>
#include <array>
#include <bit>
#include <cstdint>
#include <deque>
#include <fstream>
#include <functional>
#include <limits>
#include <optional>
#include <set>
#include <span>
#include <sstream>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using mata::BoolVector;
using mata::EnumAlphabet;
using mata::nft::Nft;
namespace nfa = mata::nfa;
namespace nfaintv = mata::nfaintv;
namespace nft = mata::nft;

namespace {

/// Splits special symbols out of @p interval and appends the parts to @p post.
void append_symbolic_parts(IntervalPost& post, const Interval interval, const Targets& targets) {
	if (interval.lo > interval.hi) { throw std::invalid_argument("NftIntv: an interval with lo > hi"); }
	if (interval.hi == EPSILON && !interval.is_epsilon()) {
		throw std::invalid_argument("NftIntv: an interval joins ordinary symbols and EPSILON");
	}
	if (interval.is_epsilon()) {
		post.append(interval, targets);
		return;
	}
	if (interval.lo < DONT_CARE) {
		post.append({interval.lo, std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1))}, targets);
	}
	if (interval.contains(DONT_CARE)) { post.append(Interval{DONT_CARE}, targets); }
}

std::vector<Interval> normalized_intervals(const std::span<const Interval> intervals) {
	std::vector<Interval> split;
	for (const Interval interval : intervals) {
		IntervalPost parts;
		append_symbolic_parts(parts, interval, Targets{0});
		for (const auto& entry : parts) { split.push_back(entry.interval()); }
	}
	std::ranges::sort(split);
	std::vector<Interval> result;
	for (const Interval interval : split) {
		if (!result.empty() && result.back().hi < DONT_CARE && interval.lo < DONT_CARE &&
			interval.lo <= uint64_t{result.back().hi} + 1) {
			result.back().hi = std::max(result.back().hi, interval.hi);
		} else if (result.empty() || result.back() != interval) {
			result.push_back(interval);
		}
	}
	return result;
}

std::vector<Interval> all_used_intervals(const NftIntv& aut) {
	std::vector<Interval> intervals;
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source]) { intervals.push_back(entry.interval()); }
	}
	return normalized_intervals(intervals);
}

std::vector<Interval> alphabet_or_used(const NftIntv& aut, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return all_used_intervals(aut); }
	return normalized_intervals(alphabet);
}

/// The runs of consecutive symbols of @p symbols: a partition respecting them has @p symbols as a union of classes.
std::vector<Interval> symbol_runs(const mata::utils::OrdVector<Symbol>& symbols) {
	std::vector<Interval> runs{};
	for (const Symbol symbol : symbols) {
		if (!runs.empty() && uint64_t{runs.back().hi} + 1 == symbol) {
			runs.back().hi = symbol;
		} else {
			runs.push_back(Interval{symbol});
		}
	}
	return runs;
}

/// A numbered NFT for word enumeration. Ordinary numbers denote elementary intervals; special labels stay special.
struct NumberedNft {
	nfaintv::AlphabetPartition partition;
	Nft nft;
};

NumberedNft numbered_nft_for_words(const NftIntv& aut) {
	nfaintv::NfaIntv shape{aut.num_of_states()};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		IntervalPost& target{shape.delta.mutable_post(source)};
		for (const auto& entry : aut.delta[source]) { append_symbolic_parts(target, entry.interval(), entry.targets); }
	}
	nfaintv::AlphabetPartition partition{{shape}};
	Nft numbered{aut.num_of_states(), aut.initial, aut.final, aut.levels};
	for (State source{0}; source < shape.delta.num_of_states(); ++source) {
		auto& state_post{numbered.delta.mutable_state_post(source)};
		for (const auto& entry : shape.delta[source]) {
			const Interval interval{entry.interval()};
			if (interval.lo >= DONT_CARE) {
				state_post.push_back(nft::SymbolPost{interval.lo, entry.targets});
				continue;
			}
			const auto [first, last]{partition.numbers(interval)};
			for (uint64_t number{first}; number <= last; ++number) {
				state_post.push_back(nft::SymbolPost{static_cast<Symbol>(number), entry.targets});
			}
		}
	}
	return {std::move(partition), std::move(numbered)};
}

std::vector<Interval> interval_word(const nfaintv::AlphabetPartition& partition, const Word& word) {
	std::vector<Interval> result;
	result.reserve(word.size());
	for (const Symbol symbol : word) {
		result.push_back(symbol >= DONT_CARE ? Interval{symbol} : partition.interval(symbol));
	}
	return result;
}

constexpr std::array<Symbol, 1> EPSILONS{EPSILON};

/// Extends @p states, in place, by the states reachable from them over transitions reading any of @p epsilons.
void close_over_epsilons(
	const Delta& delta, const std::span<const Symbol> epsilons, std::vector<State>& states, PostWorkspace& workspace
) {
	if (epsilons.empty()) { return; }
	size_t domain{delta.num_of_states()};
	for (const State state : states) { domain = std::max(domain, size_t{state} + 1); }
	// Used as a dense array of flags here, not as the hash table of mata::nfa::Delta.
	std::vector<State>& visited{workspace.visited};
	visited.assign(domain, 0);
	std::vector<State>& worklist{workspace.worklist};
	worklist.clear();
	for (const State state : states) {
		if (visited[state] == 0) {
			visited[state] = 1;
			worklist.push_back(state);
		}
	}
	while (!worklist.empty()) {
		const IntervalPost& post{delta[worklist.back()]};
		worklist.pop_back();
		for (const Symbol epsilon : epsilons) {
			const Targets* const targets{post.find(epsilon)};
			if (targets == nullptr) { continue; }
			for (const State target : *targets) {
				if (visited[target] == 0) {
					visited[target] = 1;
					states.push_back(target);
					worklist.push_back(target);
				}
			}
		}
	}
}

StateSet epsilon_closure(
	const Delta& delta, const StateSet& states, const std::span<const Symbol> epsilons, PostWorkspace& workspace
) {
	// An empty selection considers no symbols as epsilons, as in nft::Nft::mk_epsilon_closure().
	if (epsilons.empty()) { return states; }
	std::vector<State> closure{states.begin(), states.end()};
	close_over_epsilons(delta, epsilons, closure, workspace);
	return StateSet{std::move(closure)};
}

/// The entry of @p post holding @p symbol, or @c nullptr.
const IntervalPost::Entry* find_entry(const IntervalPost& post, const Symbol symbol) {
	const auto entries{post.entries()};
	const auto it{std::ranges::upper_bound(entries, symbol, {}, &IntervalPost::Entry::lo)};
	if (it == entries.begin() || std::prev(it)->hi < symbol) { return nullptr; }
	return &*std::prev(it);
}

/// Whether some symbol of @p entry matches @p symbol as in @c nft::symbols_match().
bool entry_matches(const IntervalPost::Entry& entry, const Symbol symbol) {
	if (entry.lo <= symbol && symbol <= entry.hi) { return true; }
	return (symbol == DONT_CARE || entry.lo == DONT_CARE) && symbol != EPSILON && entry.lo != EPSILON;
}

bool has_epsilon_transition(const IntervalPost& post) { return !post.empty() && post.entries().back().lo == EPSILON; }

bool has_no_transitions(const Delta& delta) {
	for (State source{0}; source < delta.num_of_states(); ++source) {
		if (!delta[source].empty()) { return false; }
	}
	return true;
}

/**
 * @brief Picks the transitions of a state that @c nft::internal::search_by_words() may fire.
 *
 * A symbol of a wide entry is compared only with the next input symbols of the levels its jump may read. Every symbol
 *  equal to none of them behaves like the lowest such symbol of the entry, so only that symbol and the equal ones are
 *  expanded, in ascending order as the widened NFT does.
 */
struct IntervalMoves {
	const NftIntv& aut;

	template <class Tuple, class Expand>
	void operator()(
		const nft::internal::PostQuery& query,
		const State state,
		const nft::internal::MoveFilter filter,
		const Tuple& positions,
		Expand& expand
	) const {
		const IntervalPost& post{aut.delta[state]};
		if (!filter.all) {
			if (const Targets* const targets{post.find(EPSILON)}; targets != nullptr && expand(EPSILON, *targets)) {
				return;
			}
			if (filter.symbol == EPSILON) { return; }
			if (const Targets* const targets{post.find(filter.symbol)};
				targets != nullptr && expand(filter.symbol, *targets)) {
				return;
			}
			if (const Targets* const targets{post.find(DONT_CARE)}; targets != nullptr) { expand(DONT_CARE, *targets); }
			return;
		}
		std::vector<Symbol> inputs{};
		bool inputs_collected{false};
		for (const auto& entry : post) {
			if (entry.lo == entry.hi) {
				if (expand(entry.lo, entry.targets)) { return; }
				continue;
			}
			if (!inputs_collected) {
				inputs_collected = true;
				// With JumpMode::AppendDontCares only the level of the state, which reads DONT_CARE or nothing here,
				//  compares the transition symbol.
				if (query.jump_mode != JumpMode::AppendDontCares) {
					for (size_t used{query.num_of_used_below[aut.levels[state]]}; used < query.used_levels.size();
						 ++used) {
						const Word& word{*query.used_words[used]};
						if (positions[used] < word.size() && word[positions[used]] < DONT_CARE) {
							inputs.push_back(word[positions[used]]);
						}
					}
					std::ranges::sort(inputs);
					inputs.erase(std::ranges::unique(inputs).begin(), inputs.end());
				}
			}
			Symbol generic{entry.lo};
			bool generic_expanded{false};
			for (const Symbol input : inputs) {
				if (input < entry.lo) { continue; }
				if (input > entry.hi) { break; }
				if (!generic_expanded && generic < input) {
					if (expand(generic, entry.targets)) { return; }
					generic_expanded = true;
				}
				if (expand(input, entry.targets)) { return; }
				if (generic == input) { ++generic; }
			}
			if (!generic_expanded && generic <= entry.hi && expand(generic, entry.targets)) { return; }
		}
	}
};

/// @c nft::Nft's membership worklist for JumpMode::RepeatSymbol and JumpMode::NoJump (see there), on intervals.
std::optional<bool> is_in_lang_by_levels_repeat_symbol(
	const NftIntv& aut, const std::vector<Word>& level_words, const bool match_prefix
) {
	// The exact configuration space has (num_of_states + 1) times one position past each word symbol configurations.
	//  Once it is exceeded, repeated expansion is certain.
	uint64_t max_num_configurations{aut.num_of_states() + 1};
	for (const Word& level_word : level_words) {
		const uint64_t radix{level_word.size() + 1};
		if (max_num_configurations > std::numeric_limits<uint64_t>::max() / radix) {
			max_num_configurations = std::numeric_limits<uint64_t>::max();
			break;
		}
		max_num_configurations *= radix;
	}
	const size_t num_of_levels{aut.levels.num_of_levels};
	const auto words_match = [&](const std::vector<size_t>& positions) {
		if (match_prefix) { return true; }
		for (Level level{0}; level < num_of_levels; ++level) {
			if (positions[level] != level_words[level].size()) { return false; }
		}
		return true;
	};

	const std::vector<size_t> start_positions(num_of_levels, 0);
	if (aut.final.intersects_with(aut.initial) && words_match(start_positions)) { return true; }

	std::deque<std::pair<State, std::vector<size_t>>> worklist{};
	for (const State state : aut.initial) { worklist.emplace_back(state, start_positions); }
	uint64_t num_expanded_configurations{0};
	while (!worklist.empty()) {
		if (num_expanded_configurations == max_num_configurations) { return std::nullopt; }
		++num_expanded_configurations;
		const auto [state, positions]{std::move(worklist.front())};
		worklist.pop_front();
		const Level level{aut.levels[state]};
		const IntervalPost& post{aut.delta[state]};

		// Epsilon transitions move without reading input.
		if (const Targets* const targets{post.find(EPSILON)}; targets != nullptr) {
			for (const State target : *targets) {
				if (aut.levels[target] == 0 && aut.final.contains(target) && words_match(positions)) { return true; }
				worklist.emplace_back(target, positions);
			}
		}
		if (positions[level] == level_words[level].size()) { continue; }
		const Symbol word_symbol{level_words[level][positions[level]]};

		// Some symbol of @p entry, repeated on each level of the jump, has to match the input there. A wide entry
		//  reads an ordinary symbol, fixed by the first ordinary input it meets.
		const auto handle_entry = [&](const IntervalPost::Entry& entry) {
			for (const State target : entry.targets) {
				const Level target_level{aut.levels[target]};
				std::vector<size_t> next_positions{positions};
				std::optional<Symbol> symbol{};
				if (entry.lo == entry.hi) { symbol = entry.lo; }
				const auto read = [&](const Level read_level) {
					if (next_positions[read_level] == level_words[read_level].size()) { return false; }
					const Symbol input{level_words[read_level][next_positions[read_level]]};
					if (symbol.has_value()) {
						if (!nft::symbols_match(*symbol, input)) { return false; }
					} else if (input == EPSILON || (input != DONT_CARE && (input < entry.lo || input > entry.hi))) {
						return false;
					} else if (input != DONT_CARE) {
						symbol = input;
					}
					++next_positions[read_level];
					return true;
				};
				bool jump_failed{false};
				if (level == 0 && target_level == 0) {
					for (Level read_level{0}; read_level < num_of_levels && !jump_failed; ++read_level) {
						jump_failed = !read(read_level);
					}
				} else {
					for (Level read_level{level}; read_level != target_level && !jump_failed;
						 read_level = aut.levels.next_level_after(read_level)) {
						jump_failed = !read(read_level);
					}
				}
				if (jump_failed) { continue; }
				if (target_level == 0 && aut.final.contains(target) && words_match(next_positions)) { return true; }
				worklist.emplace_back(target, std::move(next_positions));
			}
			return false;
		};

		// An input DONT_CARE is read by every non-epsilon transition.
		if (word_symbol == DONT_CARE) {
			for (const auto& entry : post) {
				if (entry.lo == EPSILON) { continue; }
				if (handle_entry(entry)) { return true; }
			}
		}
		if (word_symbol != EPSILON) {
			if (const IntervalPost::Entry* const entry{find_entry(post, DONT_CARE)};
				entry != nullptr && handle_entry(*entry)) {
				return true;
			}
		}
		if (const IntervalPost::Entry* const entry{find_entry(post, word_symbol)};
			entry != nullptr && handle_entry(*entry)) {
			return true;
		}
	}
	return false;
}

/// @c nft::Nft's fast path of @c read_word_by_levels() (see there), on intervals: correct only when it has a value.
std::optional<StateSet> read_word_by_levels_single_step(const NftIntv& aut, const std::vector<Word>& level_words) {
	MATA_ASSERT(std::ranges::all_of(aut.initial, [&](const State state) { return aut.levels[state] == 0; }));
	const size_t num_of_levels{level_words.size()};
	std::vector<size_t> position(num_of_levels, 0);
	StateSet current{aut.initial.begin(), aut.initial.end()};
	std::vector<State> next{};
	Level level{0};
	while (true) {
		if (level == 0) {
			bool all_consumed{true};
			for (size_t index{0}; index < num_of_levels && all_consumed; ++index) {
				all_consumed = position[index] == level_words[index].size();
			}
			if (all_consumed) {
				// The general search epsilon-closes past here.
				for (const State state : current) {
					if (has_epsilon_transition(aut.delta[state])) { return std::nullopt; }
				}
				return current;
			}
		}
		if (current.empty()) { return StateSet{}; }

		const bool level_has_symbol{position[level] < level_words[level].size()};
		const Symbol symbol{level_has_symbol ? level_words[level][position[level]] : EPSILON};
		const Level next_level{aut.levels.next_level_after(level)};
		next.clear();
		const auto add_targets = [&](const Targets& targets) {
			for (const State target : targets) {
				if (aut.levels[target] != next_level) { return false; }
				next.push_back(target);
			}
			return true;
		};
		for (const State state : current) {
			const IntervalPost& post{aut.delta[state]};
			if (has_epsilon_transition(post)) { return std::nullopt; }
			if (symbol == EPSILON) { continue; }
			if (symbol == DONT_CARE) {
				for (const auto& entry : post) {
					if (!add_targets(entry.targets)) { return std::nullopt; }
				}
				continue;
			}
			if (const Targets* const targets{post.find(symbol)}; targets != nullptr && !add_targets(*targets)) {
				return std::nullopt;
			}
			if (const Targets* const targets{post.find(DONT_CARE)}; targets != nullptr && !add_targets(*targets)) {
				return std::nullopt;
			}
		}
		current = StateSet{next};
		++position[level];
		level = next_level;
	}
}

/// The union of @p intervals as sorted, disjoint intervals, touching ones merged.
std::vector<Interval> merged_symbols(std::vector<Interval> intervals) {
	std::ranges::sort(intervals);
	std::vector<Interval> result;
	for (const Interval interval : intervals) {
		if (!result.empty() && interval.lo <= uint64_t{result.back().hi} + 1) {
			result.back().hi = std::max(result.back().hi, interval.hi);
		} else {
			result.push_back(interval);
		}
	}
	return result;
}

/// Appends `[lo, hi] -> targets` to @p post, keeping DONT_CARE and EPSILON separate singletons.
void append_split(IntervalPost& post, const uint64_t lo, const uint64_t hi, const Targets& targets) {
	if (lo < DONT_CARE) {
		post.append({static_cast<Symbol>(lo), static_cast<Symbol>(std::min<uint64_t>(hi, DONT_CARE - 1))}, targets);
	}
	if (lo <= DONT_CARE && DONT_CARE <= hi) { post.append(Interval{DONT_CARE}, targets); }
	if (hi == EPSILON) { post.append(Interval{EPSILON}, targets); }
}

/// The state posts of @p states united, symbol by symbol.
IntervalPost unite_posts(const Delta& delta, const auto& states) {
	std::vector<internal::LabelledTarget> labelled_targets{};
	for (const State state : states) {
		for (const auto& entry : delta[state]) {
			for (const State target : entry.targets) { labelled_targets.push_back({entry.lo, entry.hi, target}); }
		}
	}
	return internal::post_of(labelled_targets);
}

constexpr size_t SMALL_BITMAP_STATES{1'024}; // 128 B of bits, kept inline.
constexpr size_t STATE_BITMAP_MAX_STATES{64 * 1'024}; // 8 KiB of bits.
constexpr size_t BITMAP_MIN_STATES{64};
constexpr size_t SMALL_POST_STATES{16};

/// A set of states below a bounded domain, kept as bits; small domains need no allocation.
class StateBitmap {
	using Word = uint64_t;
	static constexpr size_t WORD_BITS{std::numeric_limits<Word>::digits};
	static constexpr size_t INLINE_WORDS{SMALL_BITMAP_STATES / WORD_BITS};

	std::array<Word, INLINE_WORDS> inline_words_{};
	std::vector<Word> heap_words_{};
	size_t num_of_words_;
	Word* words_;

  public:
	explicit StateBitmap(const size_t domain)
		: num_of_words_{(domain + WORD_BITS - 1) / WORD_BITS},
		  words_{inline_words_.data()} {
		if (num_of_words_ > INLINE_WORDS) {
			heap_words_.assign(num_of_words_, 0);
			words_ = heap_words_.data();
		}
	}
	StateBitmap(const StateBitmap&) = delete;
	StateBitmap& operator=(const StateBitmap&) = delete;

	bool insert(const State state) {
		Word& word{words_[state / WORD_BITS]};
		const Word bit{Word{1} << (state % WORD_BITS)};
		if ((word & bit) != 0) { return false; }
		word |= bit;
		return true;
	}

	/// The states, sorted.
	std::vector<State> states() const {
		std::vector<State> result{};
		for (size_t index{0}; index < num_of_words_; ++index) {
			for (Word bits{words_[index]}; bits != 0; bits &= bits - 1) {
				result.push_back(static_cast<State>(index * WORD_BITS + static_cast<size_t>(std::countr_zero(bits))));
			}
		}
		return result;
	}

	StateSet take() const { return StateSet{mata::utils::sorted_unique, states()}; }
};

[[gnu::always_inline]] inline bool insert_state(StateSet& states, const State state) {
	return states.insert(state).second;
}
[[gnu::always_inline]] inline bool insert_state(StateBitmap& states, const State state) { return states.insert(state); }

/// Extends @p closure by the states reachable from @p worklist over @p inner_post.
template <class InnerPost>
void close_bitmap(StateBitmap& closure, std::vector<State>& worklist, const InnerPost& inner_post) {
	while (!worklist.empty()) {
		const State state{worklist.back()};
		worklist.pop_back();
		for (const State target : inner_post(state)) {
			if (closure.insert(target)) { worklist.push_back(target); }
		}
	}
}

/// Resumes @c sorted_jump_closure() over a bitmap.
template <class InnerPost>
[[gnu::noinline]] StateSet finish_closure_densely(
	const StateSet& closure, std::vector<State>& worklist, const size_t domain, const InnerPost& inner_post
) {
	StateBitmap dense{domain};
	for (const State state : closure) { dense.insert(state); }
	close_bitmap(dense, worklist, inner_post);
	return dense.take();
}

/// The epsilon closure of the jump-aware post over sorted sets; with @p CanSwitch it moves to a bitmap once it has
///  added @p limit states to @p sources.
template <bool CanSwitch, class InnerPost>
StateSet
	sorted_jump_closure(const StateSet& sources, const size_t domain, const size_t limit, const InnerPost& inner_post) {
	StateSet closure{sources};
	std::vector<State> worklist{sources.begin(), sources.end()};
	while (!worklist.empty()) {
		const State state{worklist.back()};
		worklist.pop_back();
		for (const State target : inner_post(state)) {
			if (closure.insert(target).second) { worklist.push_back(target); }
		}
		if constexpr (CanSwitch) {
			if (closure.size() - sources.size() >= limit) [[unlikely]] {
				return finish_closure_densely(closure, worklist, domain, inner_post);
			}
		}
	}
	return closure;
}

/**
 * @brief The worklist of the jump-aware post.
 *
 * With @p CanSwitch it returns @c false, with every popped state fully expanded, once the expanded states had
 *  @p limit targets, so that the caller resumes it over bitmaps.
 */
template <bool CanSwitch, class Set>
bool expand_jump_post(
	const NftIntv& aut,
	const Symbol symbol,
	const Level symbol_level,
	const JumpMode jump_mode,
	std::vector<State>& stack,
	Set& result,
	Set& used_nonzero_states,
	const size_t limit
) {
	size_t num_of_targets{0};
	const auto enqueue = [&](const State target) {
		if (insert_state(used_nonzero_states, target)) { stack.push_back(target); }
	};
	const auto add_to_result_or_enqueue = [&](const State target) {
		if (aut.levels[target] == 0) {
			insert_state(result, target);
		} else {
			enqueue(target);
		}
	};
	while (!stack.empty()) {
		if constexpr (CanSwitch) {
			if (num_of_targets >= limit) [[unlikely]] { return false; }
		}
		const State current_state{stack.back()};
		stack.pop_back();
		const Level current_level{aut.levels[current_state]};
		for (const auto& entry : aut.delta[current_state]) {
			if constexpr (CanSwitch) { num_of_targets += entry.targets.size(); }
			const bool is_symbol_match{entry_matches(entry, symbol)};
			if (current_level > symbol_level || (current_level == symbol_level && is_symbol_match)) {
				// The symbol level is behind, or it reads the symbol now.
				for (const State target : entry.targets) { add_to_result_or_enqueue(target); }
			} else if (current_level < symbol_level) {
				for (const State target : entry.targets) {
					const Level target_level{aut.levels[target]};
					if (target_level <= symbol_level && target_level != 0) {
						enqueue(target);
					} else if (entry.interval().is_epsilon() || jump_mode == JumpMode::RepeatSymbol
								   ? is_symbol_match
								   : symbol != EPSILON) {
						// The jump crosses the symbol level, reading it as its mode says.
						add_to_result_or_enqueue(target);
					}
				}
			}
		}
	}
	return true;
}

/// Resumes @c expand_jump_post() over bitmaps.
[[gnu::noinline]] StateSet finish_jump_post_densely(
	const NftIntv& aut,
	const Symbol symbol,
	const Level symbol_level,
	const JumpMode jump_mode,
	std::vector<State>& stack,
	const StateSet& result,
	const StateSet& used_nonzero_states,
	const size_t domain
) {
	StateBitmap dense_result{domain};
	for (const State state : result) { dense_result.insert(state); }
	StateBitmap dense_used{domain};
	for (const State state : used_nonzero_states) { dense_used.insert(state); }
	expand_jump_post<false>(aut, symbol, symbol_level, jump_mode, stack, dense_result, dense_used, 0);
	return dense_result.take();
}

/// The jump-aware post over sorted sets; with @p CanSwitch, sets that grow large move to bitmaps over @p domain.
template <bool CanSwitch>
StateSet sorted_jump_post(
	const NftIntv& aut,
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode,
	const size_t domain
) {
	const size_t limit{std::max(BITMAP_MIN_STATES, domain / 8)};
	// The closure steps stay sorted, as the closure itself is the set that grows.
	const auto inner_post = [&](const State state) {
		return sorted_jump_post<false>(
			aut, StateSet{state}, EPSILON, symbol_level, EpsilonClosureOpt::None, jump_mode, domain
		);
	};
	StateSet result{};
	// Reading EPSILON with a closure may stay in the same zero-level states.
	if (symbol == EPSILON && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		result = states;
	}
	StateSet closure{};
	if (epsilon_closure_opt == EpsilonClosureOpt::Before) {
		closure = sorted_jump_closure<CanSwitch>(states, domain, limit, inner_post);
	}
	const StateSet& from_states{epsilon_closure_opt == EpsilonClosureOpt::Before ? closure : states};
	StateSet used_nonzero_states{}; // To avoid cycling.
	std::vector<State> stack{from_states.begin(), from_states.end()};
	if (!expand_jump_post<CanSwitch>(aut, symbol, symbol_level, jump_mode, stack, result, used_nonzero_states, limit))
		[[unlikely]] {
		result =
			finish_jump_post_densely(aut, symbol, symbol_level, jump_mode, stack, result, used_nonzero_states, domain);
	}
	if (epsilon_closure_opt == EpsilonClosureOpt::After) {
		return sorted_jump_closure<CanSwitch>(result, domain, limit, inner_post);
	}
	return result;
}

/// Words of both bit matrices of @c close_epsilon_runs_densely() at most: 4 MiB.
constexpr size_t EPSILON_MATRIX_MAX_WORDS{256 * 1'024};
constexpr size_t EPSILON_MATRIX_MIN_ROWS{128};

/**
 * @brief Finishes the transitive closure of @p eps_delta, from the pivot @p first_state on, over bit matrices.
 *
 * @p eps_delta_inverse is the transpose of @p eps_delta. Only the @p num_of_rows states in some pair get a row,
 *  numbered in state order, so rows are converted back sorted. The matrices must fit @c EPSILON_MATRIX_MAX_WORDS.
 */
void close_epsilon_runs_densely(
	std::vector<StateSet>& eps_delta,
	const std::vector<StateSet>& eps_delta_inverse,
	const State first_state,
	const size_t num_of_rows
) {
	using Word = uint64_t;
	constexpr size_t word_bits{std::numeric_limits<Word>::digits};
	const size_t num_of_states{eps_delta.size()};
	constexpr State no_row{std::numeric_limits<State>::max()};
	std::vector<State> row_of(num_of_states, no_row);
	const size_t row_words{(num_of_rows + word_bits - 1) / word_bits};
	std::vector<State> state_of_row{};
	state_of_row.reserve(num_of_rows);
	for (State state{0}; state < num_of_states; ++state) {
		if (!eps_delta[state].empty() || !eps_delta_inverse[state].empty()) {
			row_of[state] = static_cast<State>(state_of_row.size());
			state_of_row.push_back(state);
		}
	}
	MATA_ASSERT(state_of_row.size() == num_of_rows);
	std::vector<Word> after(num_of_rows * row_words, 0);
	std::vector<Word> before(num_of_rows * row_words, 0);
	const auto set_bit = [&](std::vector<Word>& matrix, const size_t row, const size_t column) {
		matrix[row * row_words + column / word_bits] |= Word{1} << (column % word_bits);
	};
	for (size_t row{0}; row < num_of_rows; ++row) {
		for (const State target : eps_delta[state_of_row[row]]) { set_bit(after, row, row_of[target]); }
		for (const State source : eps_delta_inverse[state_of_row[row]]) { set_bit(before, row, row_of[source]); }
	}
	const auto unite_rows = [&](std::vector<Word>& matrix, const size_t into, const size_t from) {
		Word* const into_words{matrix.data() + into * row_words};
		const Word* const from_words{matrix.data() + from * row_words};
		for (size_t word{0}; word < row_words; ++word) { into_words[word] |= from_words[word]; }
	};
	const auto for_each_column = [&](const std::vector<Word>& matrix, const size_t row, const auto& function) {
		const Word* const words{matrix.data() + row * row_words};
		for (size_t word{0}; word < row_words; ++word) {
			for (Word bits{words[word]}; bits != 0; bits &= bits - 1) {
				function(word * word_bits + static_cast<size_t>(std::countr_zero(bits)));
			}
		}
	};
	const auto is_empty_row = [&](const std::vector<Word>& matrix, const size_t row) {
		const Word* const words{matrix.data() + row * row_words};
		return std::all_of(words, words + row_words, [](const Word word) { return word == 0; });
	};
	for (State state{first_state}; state < num_of_states; ++state) {
		const State pivot{row_of[state]};
		if (pivot == no_row || is_empty_row(after, pivot) || is_empty_row(before, pivot)) { continue; }
		for_each_column(before, pivot, [&](const size_t row) {
			if (row != pivot) { unite_rows(after, row, pivot); }
		});
		for_each_column(after, pivot, [&](const size_t row) {
			if (row != pivot) { unite_rows(before, row, pivot); }
		});
	}
	for (size_t row{0}; row < num_of_rows; ++row) {
		std::vector<State> targets{};
		for_each_column(after, row, [&](const size_t column) { targets.push_back(state_of_row[column]); });
		eps_delta[state_of_row[row]] = StateSet{mata::utils::sorted_unique, std::move(targets)};
	}
	// The caller reads only eps_delta afterwards, so eps_delta_inverse stays as it is.
}

} // namespace

IntervalPost internal::post_of(const std::span<const LabelledTarget> labelled_targets) {
	PostBuffers buffers{};
	return post_of(labelled_targets, buffers);
}

IntervalPost internal::singleton_post_of(const std::span<const LabelledTarget> labelled_targets, PostBuffers& buffers) {
	IntervalPost result{};
	result.reserve(labelled_targets.size());
	std::vector<State>& targets{buffers.active};
	for (size_t begin{0}; begin < labelled_targets.size();) {
		const Symbol symbol{labelled_targets[begin].lo};
		targets.clear();
		for (; begin < labelled_targets.size() && labelled_targets[begin].lo == symbol; ++begin) {
			const State target{labelled_targets[begin].target};
			if (targets.empty() || targets.back() != target) { targets.push_back(target); }
		}
		result.append({symbol, symbol}, Targets(std::span<const State>{targets}));
	}
	return result;
}

IntervalPost internal::post_of(const std::span<const LabelledTarget> labelled_targets, PostBuffers& buffers) {
	IntervalPost result{};
	// A sorted group of singleton transitions, the common per-symbol case, unites by walking equal symbols.
	bool singletons_sorted{!labelled_targets.empty()};
	for (size_t i{0}; i < labelled_targets.size() && singletons_sorted; ++i) {
		const auto& current{labelled_targets[i]};
		singletons_sorted = current.lo == current.hi;
		if (i > 0 && singletons_sorted) {
			const auto& previous{labelled_targets[i - 1]};
			singletons_sorted =
				std::tie(previous.lo, previous.hi, previous.target) <= std::tie(current.lo, current.hi, current.target);
		}
	}
	if (singletons_sorted) { return singleton_post_of(labelled_targets, buffers); }
	// One interval per target is what append_shifted() and most callers hand over: already canonical.
	bool canonical{true};
	for (size_t i{1}; i < labelled_targets.size(); ++i) {
		const auto& previous{labelled_targets[i - 1]};
		const auto& current{labelled_targets[i]};
		const bool touching{previous.hi < EPSILON && current.lo == previous.hi + 1};
		if (previous.hi >= current.lo || (previous.target == current.target && touching)) {
			canonical = false;
			break;
		}
	}
	if (canonical) {
		result.reserve(labelled_targets.size());
		for (const auto& [lo, hi, target] : labelled_targets) { result.append({lo, hi}, Targets{target}); }
		return result;
	}
	// Sweep over the bounds: a target enters at its lo and leaves past its hi, leaving before entering.
	using Event = PostBuffers::Event;
	std::vector<Event>& events{buffers.events};
	events.clear();
	events.reserve(2 * labelled_targets.size());
	for (const auto& [lo, hi, target] : labelled_targets) {
		events.push_back(Event{lo, true, target});
		events.push_back(Event{uint64_t{hi} + 1, false, target});
	}
	std::ranges::sort(events, {}, [](const Event& event) {
		return std::tuple{event.position, event.entering, event.target};
	});
	std::vector<State>& active{
		buffers.active
	}; // Sorted, with a target once per transition covering the sweep position.
	active.clear();
	for (size_t event{0}; event < events.size();) {
		const uint64_t position{events[event].position};
		for (; event < events.size() && events[event].position == position; ++event) {
			const State target{events[event].target};
			if (events[event].entering) {
				active.insert(std::ranges::upper_bound(active, target), target);
			} else {
				active.erase(std::ranges::lower_bound(active, target));
			}
		}
		if (active.empty()) { continue; }
		// Every entering target leaves again, so a next bound exists.
		const Symbol lo{static_cast<Symbol>(position)};
		const Symbol hi{static_cast<Symbol>(events[event].position - 1)};
		result.append({lo, hi}, Targets(active.begin(), active.end()));
	}
	return result;
}

void internal::append_shifted(Delta& delta, const Delta& appended, const State offset) {
	MATA_ASSERT(&delta != &appended && delta.num_of_states() <= offset);
	delta.allocate(size_t{offset} + appended.num_of_states());
	for (State source{0}; source < appended.num_of_states(); ++source) {
		const IntervalPost& post{appended[source]};
		if (post.empty()) { continue; }
		IntervalPost& shifted{delta.mutable_post(offset + source)};
		shifted.reserve(post.size());
		for (const auto& entry : post) {
			Targets targets{};
			for (const State target : entry.targets) { targets.push_back(offset + target); }
			shifted.append(entry.interval(), std::move(targets));
		}
	}
}

const Targets& NftIntv::post(const State state, const Symbol symbol) const {
	static const Targets no_targets{};
	const Targets* const targets{delta[state].find(symbol)};
	return targets != nullptr ? *targets : no_targets;
}

State NftIntv::insert_interval_word_(
	const State source, const std::span<const Interval> intervals, const State target
) {
	MATA_ASSERT(!intervals.empty());
	add_state(std::max(source, target));
	if (levels[source] != levels[target]) {
		throw std::invalid_argument{"Inserting word between source and target states with different levels."};
	}
	State previous{source};
	for (size_t index{0}; index + 1 < intervals.size(); ++index) {
		const State inner{add_state_with_level(levels.next_level_after(levels[previous]))};
		add_transition(previous, intervals[index], inner);
		previous = inner;
	}
	add_transition(previous, intervals.back(), target);
	return target;
}

State NftIntv::insert_word(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	add_state(std::max(source, target));
	if (levels[source] != levels[target]) {
		throw std::invalid_argument{"Inserting word between source and target states with different levels."};
	}
	State previous{source};
	for (size_t index{0}; index + 1 < word.size(); ++index) {
		const State inner{add_state_with_level(levels.next_level_after(levels[previous]))};
		add_transition(previous, word[index], inner);
		previous = inner;
	}
	add_transition(previous, word.back(), target);
	return target;
}

State NftIntv::insert_word(const State source, const Word& word) {
	if (num_of_states() <= source) { add_state(source); }
	return insert_word(source, word, add_state_with_level(levels[source]));
}

State NftIntv::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols, const State target) {
	return insert_word(source, symbols, target);
}

State NftIntv::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols) {
	return insert_word(source, symbols);
}

State NftIntv::add_transition_by_levels(
	const State source, const std::span<const Interval> intervals, const State target
) {
	return insert_interval_word_(source, intervals, target);
}

State NftIntv::add_transition_by_levels(const State source, const std::span<const Interval> intervals) {
	if (num_of_states() <= source) { add_state(source); }
	return insert_interval_word_(source, intervals, add_state_with_level(levels[source]));
}

State NftIntv::add_transition_with_length(
	const State source, const Interval interval, const size_t length, const JumpMode jump_mode
) {
	MATA_ASSERT(source < num_of_states());
	if (length == 0) { return source; }
	MATA_ASSERT(levels[source] + length <= levels.num_of_levels);
	const auto target_level{static_cast<Level>((levels[source] + length) % levels.num_of_levels)};
	const State target{add_state_with_level(target_level)};
	add_transition_with_same_level_targets(source, interval, StateSet{target}, jump_mode);
	return target;
}

void NftIntv::add_transition_with_same_level_targets(
	const State source, const Interval interval, const StateSet& targets, const JumpMode jump_mode
) {
	MATA_ASSERT(!targets.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(std::ranges::all_of(targets, [&](const State target) { return target < num_of_states(); }));
	const Level target_level{levels[targets.front()]};
	const size_t transition_length{(target_level == 0 ? levels.num_of_levels : target_level) - levels[source]};
	MATA_ASSERT(std::ranges::all_of(targets, [&](const State target) { return levels[target] == target_level; }));
	MATA_ASSERT(target_level == 0 || target_level > levels[source]);
	MATA_ASSERT(transition_length > 0);

	if (transition_length == 1 || jump_mode == JumpMode::RepeatSymbol) {
		for (const State target : targets) { add_transition(source, interval, target); }
		return;
	}
	State inner_source{source};
	Level inner_level{static_cast<Level>(levels[inner_source] + 1)};
	for (size_t index{0}; index < transition_length - 1; ++index, ++inner_level) {
		MATA_ASSERT(inner_level < levels.num_of_levels);
		const State inner_target{add_state_with_level(inner_level)};
		add_transition(inner_source, interval, inner_target);
		inner_source = inner_target;
	}
	MATA_ASSERT(inner_level == levels[source] + transition_length);
	for (const State target : targets) { add_transition(inner_source, interval, target); }
}

State NftIntv::insert_word_by_levels(
	const State source, const std::vector<Word>& word_parts_on_levels, const State target
) {
	MATA_ASSERT(word_parts_on_levels.size() == levels.num_of_levels);
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());
	MATA_ASSERT(levels[source] == levels[target]);
	if (levels.num_of_levels == 1) { return insert_word(source, word_parts_on_levels[0], target); }

	const auto max_length{std::ranges::max_element(word_parts_on_levels, [](const Word& lhs, const Word& rhs) {
							  return lhs.size() < rhs.size();
						  })->size()};
	Word interleaved;
	interleaved.reserve(levels.num_of_levels * max_length);
	for (size_t index{0}; index < max_length; ++index) {
		Level level{levels[source]};
		for (size_t count{0}; count < levels.num_of_levels; ++count, level = levels.next_level_after(level)) {
			interleaved.push_back(
				index < word_parts_on_levels[level].size() ? word_parts_on_levels[level][index] : EPSILON
			);
		}
	}
	return insert_word(source, interleaved, target);
}

State NftIntv::insert_word_by_levels(const State source, const std::vector<Word>& word_parts_on_levels) {
	MATA_ASSERT(source < levels.size());
	return insert_word_by_levels(source, word_parts_on_levels, add_state_with_level(levels[source]));
}

NftIntv& NftIntv::insert_identity(const State state, const Interval interval, const JumpMode jump_mode) {
	add_state(state);
	if (jump_mode == JumpMode::RepeatSymbol && levels[state] == 0) {
		add_transition(state, interval, state);
	} else {
		const std::vector<Interval> labels(levels.num_of_levels, interval);
		insert_interval_word_(state, labels, state);
	}
	return *this;
}

NftIntv&
	NftIntv::insert_identity(const State state, const std::span<const Interval> intervals, const JumpMode jump_mode) {
	add_state(state);
	if (intervals.empty()) {
		const std::vector<Interval> used{get_used_intervals(levels[state])};
		for (const Interval interval : used) { insert_identity(state, interval, jump_mode); }
		return *this;
	}
	for (const Interval interval : intervals) { insert_identity(state, interval, jump_mode); }
	return *this;
}

bool NftIntv::contains_jump_transitions() const {
	if (levels.num_of_levels == 1) { return false; }
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) {
			for (const State target : entry.targets) {
				Level target_level{levels[target]};
				if (target_level == 0) { target_level += static_cast<Level>(levels.num_of_levels); }
				if (target_level - levels[source] != 1) { return true; }
			}
		}
	}
	return false;
}

NftIntv& NftIntv::unify_initial(const bool force_new_state) & {
	if (!force_new_state && initial.size() <= 1) { return *this; }
	const bool unified_state_is_final{initial.intersects_with(final)};
	const State new_initial{add_state()};
	delta.mutable_post(new_initial) = unite_posts(delta, initial);
	if (unified_state_is_final) { final.insert(new_initial); }
	initial.clear();
	initial.insert(new_initial);
	return *this;
}

NftIntv& NftIntv::unify_final(const bool force_new_state) & {
	if (!force_new_state && final.size() <= 1) { return *this; }
	const bool unified_state_is_initial{initial.intersects_with(final)};
	const State new_final{add_state()};
	const auto leads_to_final = [this](const IntervalPost::Entry& entry) {
		return std::ranges::any_of(entry.targets, [this](const State target) { return final.contains(target); });
	};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		const IntervalPost& source_post{delta[source]};
		if (std::ranges::none_of(source_post, leads_to_final)) { continue; }
		IntervalPost redirected;
		redirected.reserve(source_post.size());
		for (const auto& entry : source_post) {
			Targets targets{entry.targets};
			// The new state is above every state, so the targets stay sorted.
			if (leads_to_final(entry)) { targets.push_back(new_final); }
			redirected.append(entry.interval(), std::move(targets));
		}
		delta.mutable_post(source) = std::move(redirected);
	}
	if (unified_state_is_initial) { initial.insert(new_final); }
	final.clear();
	final.insert(new_final);
	return *this;
}

bool NftIntv::is_deterministic() const {
	if (initial.size() != 1) { return false; }
	for (State state{0}; state < delta.num_of_states(); ++state) {
		const IntervalPost& state_post{delta[state]};
		const Targets* dont_care_targets{nullptr};
		for (const auto& entry : state_post) {
			if (entry.targets.size() != 1) { return false; }
			if (entry.lo == DONT_CARE) { dont_care_targets = &entry.targets; }
		}
		if (dont_care_targets == nullptr) { continue; }
		// DONT_CARE overlaps every non-epsilon symbol; overlapping transitions to the same state stay deterministic.
		const State dont_care_target{*dont_care_targets->begin()};
		for (const auto& entry : state_post) {
			if (entry.lo != DONT_CARE && entry.lo != EPSILON && *entry.targets.begin() != dont_care_target) {
				return false;
			}
		}
	}
	return true;
}

bool NftIntv::is_complete(const std::span<const Interval> alphabet) const {
	const std::vector<Interval> symbols{merged_symbols(alphabet_or_used(*this, alphabet))};
	uint64_t num_of_symbols{0};
	for (const Interval interval : symbols) { num_of_symbols += interval.size(); }
	const bool epsilon_is_in_alphabet{!symbols.empty() && symbols.back().hi == EPSILON};
	const auto in_alphabet = [&](const Interval interval) {
		const auto it{std::ranges::upper_bound(symbols, interval.lo, {}, &Interval::lo)};
		return it != symbols.begin() && interval.hi <= std::prev(it)->hi;
	};

	// The breadth-first order of nft::Nft::is_complete(), which decides between a throw and a false.
	std::deque<State> worklist(initial.begin(), initial.end());
	std::vector<bool> processed(num_of_states(), false);
	for (const State state : initial) { processed[state] = true; }
	while (!worklist.empty()) {
		const State state{worklist.front()};
		worklist.pop_front();
		uint64_t num_of_exact_symbols{0};
		bool has_dont_care{false};
		bool has_epsilon{false};
		for (const auto& entry : delta[state]) {
			if (entry.lo < DONT_CARE) {
				if (!in_alphabet(entry.interval())) {
					throw std::runtime_error(
						std::string{__func__} + ": encountered a symbol that is not in the provided alphabet"
					);
				}
				num_of_exact_symbols += entry.interval().size();
			} else if (entry.lo == DONT_CARE) {
				has_dont_care = true;
			} else {
				has_epsilon = true;
				if (epsilon_is_in_alphabet) { ++num_of_exact_symbols; }
			}
			for (const State target : entry.targets) {
				if (!processed[target]) {
					processed[target] = true;
					worklist.push_back(target);
				}
			}
		}
		// DONT_CARE covers every non-epsilon symbol. EPSILON only matches itself.
		if (has_dont_care) {
			if (epsilon_is_in_alphabet && !has_epsilon) { return false; }
		} else if (num_of_exact_symbols != num_of_symbols) {
			return false;
		}
	}
	return true;
}

bool NftIntv::is_universal(const std::span<const Interval> alphabet, Run* const cex, const ParameterMap& params) const {
	const std::vector<Interval> symbols{alphabet_or_used(*this, alphabet)};
	const AlphabetPartition partition{{*this}, symbols};
	const EnumAlphabet numbered_alphabet{partition.to_numbers(symbols)};
	const bool universal{partition.to_nft(*this).is_universal(numbered_alphabet, cex, params)};
	if (!universal && cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return universal;
}

StateSet NftIntv::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	PostWorkspace workspace{};
	return mk_epsilon_closure(source_states, epsilons, workspace);
}

StateSet NftIntv::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
) const {
	return epsilon_closure(delta, source_states, epsilons, workspace);
}

NftIntv& NftIntv::remove_epsilon(const Symbol epsilon) & {
	// The NFT algorithm: only safe level-0-to-level-0 epsilon runs are removed, then every level-0 state takes the
	//  level-1 transitions of its epsilon closure. It keeps every state and its number, as nft::Nft does.
	const size_t num_of_states{this->num_of_states()};
	std::vector<size_t> in_degree(num_of_states, 0);
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) {
			for (const State target : entry.targets) { ++in_degree[target]; }
		}
	}

	// These nodes represent epsilon runs from level 0 states to level 0 states. All intermediate states have only one
	//  incoming and one outgoing transition, both epsilon. Runs share their prefix nodes, and node 0 terminates
	//  reconstruction.
	struct EpsilonRun {
		size_t predecessor;
		State target;
	};
	std::vector<EpsilonRun> epsilon_runs{{0, 0}};
	std::vector<size_t> safe_epsilon_runs{};
	std::vector<StateSet> eps_delta(num_of_states);
	std::vector<StateSet> eps_delta_inverse(num_of_states);
	// The states in some pair of eps_delta, which number the rows of close_epsilon_runs_densely().
	size_t num_of_rows{0};

	for (State state{0}; state != num_of_states; ++state) {
		if (levels[state] == DEFAULT_LEVEL) {
			epsilon_runs.push_back({0, state});
			std::vector<size_t> state_safe_epsilon_runs{epsilon_runs.size() - 1};
			for (Level cur_level{0}; cur_level < levels.num_of_levels; ++cur_level) {
				std::vector<size_t> new_state_safe_epsilon_runs{};
				for (const size_t safe_epsilon_run_index : state_safe_epsilon_runs) {
					const State state_s{epsilon_runs[safe_epsilon_run_index].target};
					const IntervalPost& post_s{delta[state_s]};
					const Targets* const eps_targets{post_s.find(epsilon)};
					if (eps_targets == nullptr) { continue; }
					if (cur_level != DEFAULT_LEVEL && post_s.size() != 1) {
						// For levels > DEFAULT_LEVEL there must be no transitions that are not with empty symbol.
						continue;
					}
					if (cur_level != levels.num_of_levels - 1 && eps_targets->size() > 1) {
						// Before the last level, multiple epsilon transitions would mix safe and unsafe runs.
						continue;
					}
					for (const State target : *eps_targets) {
						if (cur_level == levels.num_of_levels - 1) {
							MATA_ASSERT(levels[target] == DEFAULT_LEVEL);
							epsilon_runs.push_back({safe_epsilon_run_index, target});
							safe_epsilon_runs.push_back(epsilon_runs.size() - 1);
							// Closure unions only fill rows of states already in some pair.
							num_of_rows += eps_delta[state].empty() && eps_delta_inverse[state].empty();
							eps_delta[state].insert(target);
							num_of_rows += eps_delta[target].empty() && eps_delta_inverse[target].empty();
							eps_delta_inverse[target].insert(state);
						} else if (levels[target] == cur_level + 1 && in_degree[target] == 1) {
							epsilon_runs.push_back({safe_epsilon_run_index, target});
							new_state_safe_epsilon_runs.push_back(epsilon_runs.size() - 1);
						}
					}
				}
				if (new_state_safe_epsilon_runs.empty()) { break; }
				state_safe_epsilon_runs = std::move(new_state_safe_epsilon_runs);
			}
		}
	}

	// Transitive closure of the epsilon delta by the simplified Floyd-Warshall algorithm.
	const auto close_from = [&](const State pivot) {
		const StateSet& after_states{eps_delta[pivot]};
		const StateSet& before_states{eps_delta_inverse[pivot]};
		for (const State before_state : before_states) {
			if (before_state != pivot) { eps_delta[before_state].insert(after_states); }
		}
		for (const State after_state : after_states) {
			if (after_state != pivot) { eps_delta_inverse[after_state].insert(before_states); }
		}
	};
	const size_t row_words{(num_of_rows + 63) / 64};
	if (num_of_rows < EPSILON_MATRIX_MIN_ROWS || 2 * num_of_rows * row_words > EPSILON_MATRIX_MAX_WORDS) {
		// Few rows keep the sorted unions, which are short then; too many rows exceed the matrix bound.
		for (State state{0}; state < num_of_states; ++state) {
			if (!eps_delta[state].empty() && !eps_delta_inverse[state].empty()) { close_from(state); }
		}
	} else {
		// Once the sorted unions have read several times the words of the bit matrices, the matrices finish it.
		const size_t matrix_words{8 * num_of_rows * row_words + num_of_states / 8};
		size_t union_work{0};
		for (State state{0}; state < num_of_states; ++state) {
			const StateSet& after_states{eps_delta[state]};
			const StateSet& before_states{eps_delta_inverse[state]};
			if (after_states.empty() || before_states.empty()) { continue; }
			if (union_work > matrix_words) {
				close_epsilon_runs_densely(eps_delta, eps_delta_inverse, state, num_of_rows);
				break;
			}
			for (const State before_state : before_states) {
				if (before_state != state) { union_work += eps_delta[before_state].size() + after_states.size(); }
			}
			for (const State after_state : after_states) {
				if (after_state != state) {
					union_work += eps_delta_inverse[after_state].size() + before_states.size();
				}
			}
			close_from(state);
		}
	}

	std::set<IntervalTransition> safe_epsilon_runs_transitions{};
	for (const size_t safe_epsilon_run_index : safe_epsilon_runs) {
		std::vector<State> safe_epsilon_run{};
		safe_epsilon_run.reserve(levels.num_of_levels + 1);
		for (size_t node_index{safe_epsilon_run_index}; node_index != 0;
			 node_index = epsilon_runs[node_index].predecessor) {
			safe_epsilon_run.push_back(epsilon_runs[node_index].target);
		}
		std::ranges::reverse(safe_epsilon_run);
		for (size_t i{0}; i < safe_epsilon_run.size() - 1; ++i) {
			const IntervalTransition transition{safe_epsilon_run[i], Interval{epsilon}, safe_epsilon_run[i + 1]};
			if (!safe_epsilon_runs_transitions.contains(transition)) {
				delta.remove(transition.source, transition.interval, transition.target);
				safe_epsilon_runs_transitions.insert(transition);
			}
		}
	}

	for (State state{0}; state < num_of_states; ++state) {
		for (const State eps_cl_state : eps_delta[state]) {
			if (eps_cl_state == state) { continue; } // The transitions from state are already there.
			if (final[eps_cl_state]) { final.insert(state); }
			// We only need to add the first transition to a level 1 state.
			const IntervalPost& post{delta[eps_cl_state]};
			for (const auto& entry : post) {
				for (const State target : entry.targets) { delta.add(state, entry.interval(), target); }
			}
		}
	}
	return *this;
}

NftIntv& NftIntv::concatenate(const NftIntv& aut) & {
	MATA_ASSERT(levels.num_of_levels == aut.levels.num_of_levels);
	if (this == &aut) {
		const NftIntv snapshot{aut};
		return concatenate(snapshot);
	}
	const size_t num_of_states_this{num_of_states()};
	const size_t num_of_states_aut{aut.num_of_states()};
	mata::check_num_of_states(num_of_states_this + num_of_states_aut);
	const auto offset{static_cast<State>(num_of_states_this)};
	internal::append_shifted(delta, aut.delta, offset);
	nft::internal::append_shifted_levels(levels, num_of_states_this, aut.levels, num_of_states_aut);

	// Every final state takes over the transitions of every shifted initial state of aut.
	utils::SparseSet<State> result_final{};
	result_final.reserve(num_of_states_this + num_of_states_aut);
	for (const State state : aut.final) { result_final.insert(offset + state); }
	const bool aut_initial_is_final{aut.initial.intersects_with(aut.final)};
	std::vector<State> shifted_initial{};
	for (const State state : aut.initial) { shifted_initial.push_back(offset + state); }
	const IntervalPost connector{unite_posts(delta, shifted_initial)};
	std::vector<internal::LabelledTarget> labelled_targets{};
	for (const State state : final) {
		if (aut_initial_is_final) { result_final.insert(state); }
		if (connector.empty()) { continue; }
		labelled_targets.clear();
		for (const IntervalPost* const post : {&delta[state], &connector}) {
			for (const auto& entry : *post) {
				for (const State target : entry.targets) { labelled_targets.push_back({entry.lo, entry.hi, target}); }
			}
		}
		delta.mutable_post(state) = internal::post_of(labelled_targets);
	}
	final = std::move(result_final);
	return *this;
}

NftIntv& NftIntv::concatenate(NftIntv&& aut) & {
	concatenate(std::as_const(aut));
	if (this != &aut) { aut = NftIntv::with_levels(aut.levels.num_of_levels); }
	return *this;
}

NftIntv& NftIntv::unite_nondet_with(const NftIntv& aut) & {
	MATA_ASSERT(levels.num_of_levels == aut.levels.num_of_levels);
	if (this == &aut) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = aut;
		return *this;
	}
	if (aut.final.empty() || aut.initial.empty()) { return *this; }

	const size_t num_states_this{num_of_states()};
	const size_t num_states_aut{aut.num_of_states()};
	mata::check_num_of_states(num_states_this + num_states_aut);
	delta.append_shifted(aut.delta, static_cast<State>(num_states_this));
	for (const State state : aut.initial) { initial.insert(static_cast<State>(num_states_this + state)); }
	for (const State state : aut.final) { final.insert(static_cast<State>(num_states_this + state)); }
	levels.resize(num_states_this);
	levels.resize(num_states_this + num_states_aut, DEFAULT_LEVEL);
	std::copy_n(
		aut.levels.begin(), std::min(aut.levels.size(), num_states_aut),
		levels.begin() + static_cast<std::ptrdiff_t>(num_states_this)
	);
	return *this;
}

NftIntv& NftIntv::unite_nondet_with(NftIntv&& aut) & {
	MATA_ASSERT(levels.num_of_levels == aut.levels.num_of_levels);
	if (this == &aut) { return *this; }
	const size_t aut_num_of_levels{aut.levels.num_of_levels};
	if (final.empty() || initial.empty()) {
		*this = std::move(aut);
	} else {
		unite_nondet_with(std::as_const(aut));
	}
	aut = NftIntv::with_levels(aut_num_of_levels);
	return *this;
}

NftIntv NftIntv::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Symbol abstract_symbol) const {
	return get_one_letter_aut(levels_to_keep, Interval{abstract_symbol});
}

NftIntv NftIntv::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Interval abstract_interval) const {
	NftIntv result{with_levels(levels, num_of_states(), initial, final)};
	std::vector<State> targets{};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		if (levels_to_keep.contains(levels[source])) {
			result.delta.mutable_post(source) = delta[source];
			continue;
		}
		const auto& post{delta[source]};
		// The epsilon interval is the largest one, so its entry is the last one.
		const bool has_epsilon{!post.empty() && std::prev(post.end())->interval().is_epsilon()};
		if (has_epsilon) {
			const auto& entry{*std::prev(post.end())};
			for (const State target : entry.targets) { result.delta.add(source, entry.interval(), target); }
		}
		// The targets of all other entries united at once, instead of merged into the union entry by entry.
		utils::unite_sorted(
			std::ranges::subrange{post.begin(), has_epsilon ? std::prev(post.end()) : post.end()}, targets,
			[](const auto& entry) -> const Targets& { return entry.targets; }
		);
		for (const State target : targets) { result.delta.add(source, abstract_interval, target); }
	}
	return result;
}

void NftIntv::unwind_jumps_inplace(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) {
	*this = unwind_jumps(dont_care_symbol_replacements, jump_mode);
}

NftIntv NftIntv::unwind_jumps(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	const AlphabetPartition partition{{*this}, symbol_runs(dont_care_symbol_replacements)};
	Nft numbered{partition.to_nft(*this)};
	numbered.unwind_jumps_inplace(partition.to_numbers(dont_care_symbol_replacements), jump_mode);
	return partition.from_nft(numbered);
}

void NftIntv::unwind_jumps(
	NftIntv& result, const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	result = unwind_jumps(dont_care_symbol_replacements, jump_mode);
}

std::string
	NftIntv::print_to_dot(const bool decode_ascii_chars, const bool use_intervals, const int max_label_length) const {
	std::stringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
	return output.str();
}

void NftIntv::print_to_dot(
	std::ostream& output, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	const auto translate = [&](const Symbol symbol) -> std::string {
		if (symbol == EPSILON) { return "<eps>"; }
		if (symbol == DONT_CARE) { return "<dntcr>"; }
		if (!decode_ascii_chars) { return std::to_string(symbol); }
		if (symbol < 33 || symbol >= 127) { return "<" + std::to_string(symbol) + ">"; }
		switch (symbol) {
			case '"':
				return "\\\"";
			case '\\':
				return "\\\\";
			default:
				return std::string(1, static_cast<char>(symbol));
		}
	};
	const auto label_of = [&](const std::span<const Interval> intervals) {
		std::string label;
		for (const Interval interval : intervals) {
			if (interval.lo == interval.hi) {
				label += translate(interval.lo) + ",";
			} else if (use_intervals && interval.size() == 2) {
				label += translate(interval.lo) + "," + translate(interval.hi) + ",";
			} else {
				label += "[" + translate(interval.lo) + "-" + translate(interval.hi) + "],";
			}
		}
		label.pop_back();
		return label;
	};

	const size_t state_count{std::max(num_of_states(), levels.size())};
	BoolVector is_state_drawn(state_count, false);
	output << "digraph finiteAutomaton {\nnode [shape=circle];\n";
	for (const State state : final) {
		is_state_drawn[state] = true;
		output << state << " [shape=doublecircle];\n";
	}
	std::vector<std::pair<State, Interval>> target_intervals;
	std::vector<Interval> intervals;
	for (State source{0}; source < delta.num_of_states(); ++source) {
		target_intervals.clear();
		for (const auto& entry : delta[source]) {
			is_state_drawn[source] = true;
			for (const State target : entry.targets) {
				is_state_drawn[target] = true;
				target_intervals.emplace_back(target, entry.interval());
			}
		}
		std::ranges::sort(target_intervals);
		for (auto move{target_intervals.begin()}; move != target_intervals.end();) {
			const State target{move->first};
			intervals.clear();
			for (; move != target_intervals.end() && move->first == target; ++move) {
				const Interval interval{move->second};
				if (!intervals.empty() && intervals.back().hi < DONT_CARE && interval.lo < DONT_CARE &&
					uint64_t{intervals.back().hi} + 1 == interval.lo) {
					intervals.back().hi = interval.hi;
				} else {
					intervals.push_back(interval);
				}
			}
			if (max_label_length == 0) {
				output << source << " -> " << target << ";\n";
				continue;
			}
			std::string label{label_of(intervals)};
			const std::string hover{
				mata::utils::replace_all(mata::utils::replace_all(label, "<", "&lt;"), ">", "&gt;")
			};
			if (max_label_length > 0 && label.length() > static_cast<size_t>(max_label_length)) {
				label.replace(static_cast<size_t>(max_label_length), std::string::npos, "...");
				output << source << " -> " << target << " [label=\"" << label << "\", tooltip=\"" << hover << "\"];\n";
			} else {
				output << source << " -> " << target << " [label=\"" << label << "\"];\n";
			}
		}
	}
	for (State state{0}; state < state_count; ++state) {
		if (!is_state_drawn[state]) { output << state << " [shape=circle];\n"; }
	}
	output << "node [shape=none, label=\"\"];\nforcelabels=true;\n";
	for (State state{0}; state < levels.size(); ++state) {
		output << state << " [label=\"" << state << ":" << levels[state] << "\"];\n";
	}
	for (const State state : initial) { output << "i" << state << " -> " << state << ";\n"; }
	output << "}\n" << std::flush;
}

void NftIntv::print_to_dot(
	const std::string& filename, const bool decode_ascii_chars, const bool use_intervals, const int max_label_length
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length);
}

StateSet NftIntv::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	PostWorkspace workspace{};
	return post(states, symbol, epsilon_closure_opt, workspace);
}

StateSet NftIntv::post(
	const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
) const {
	std::vector<State> gathered{};
	// Reading EPSILON with a closure may stay in the same state.
	if (symbol == EPSILON && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		gathered.assign(states.begin(), states.end());
	}
	// As in nft::Nft::post(), only exactly Before and After close; BeforeAndAfter does not.
	const StateSet from_states{
		epsilon_closure_opt == EpsilonClosureOpt::Before ? epsilon_closure(delta, states, EPSILONS, workspace) : states
	};
	const auto gather = [&](const Targets& targets) {
		gathered.insert(gathered.end(), targets.begin(), targets.end());
	};
	for (const State state : from_states) {
		const IntervalPost& state_post{delta[state]};
		if (symbol == DONT_CARE) {
			for (const auto& entry : state_post) {
				if (entry.lo != EPSILON) { gather(entry.targets); }
			}
			continue;
		}
		if (const Targets* const targets{state_post.find(symbol)}; targets != nullptr) { gather(*targets); }
		if (symbol == EPSILON) { continue; }
		if (const Targets* const targets{state_post.find(DONT_CARE)}; targets != nullptr) { gather(*targets); }
	}
	StateSet result{std::move(gathered)};
	if (epsilon_closure_opt == EpsilonClosureOpt::After) { return epsilon_closure(delta, result, EPSILONS, workspace); }
	return result;
}

StateSet NftIntv::post(
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode
) const {
	MATA_ASSERT(std::ranges::all_of(states, [&](const State state) { return levels[state] == 0; }));

	// Every visited state indexes levels, so its size bounds the states.
	const size_t domain{levels.size()};
	// A post of a few states with few targets and no closure, such as each step of a closure, stays sorted.
	if (epsilon_closure_opt == EpsilonClosureOpt::None && states.size() < SMALL_POST_STATES) {
		size_t num_of_targets{0};
		for (const State state : states) {
			for (const auto& entry : delta[state]) { num_of_targets += entry.targets.size(); }
		}
		if (num_of_targets < BITMAP_MIN_STATES) {
			return sorted_jump_post<false>(*this, states, symbol, symbol_level, epsilon_closure_opt, jump_mode, domain);
		}
	}
	if (domain > STATE_BITMAP_MAX_STATES) {
		return sorted_jump_post<false>(*this, states, symbol, symbol_level, epsilon_closure_opt, jump_mode, domain);
	}
	return sorted_jump_post<true>(*this, states, symbol, symbol_level, epsilon_closure_opt, jump_mode, domain);
}

StateSet NftIntv::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const BoolVector& use_level,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode,
	const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config
) const {
	bool stopped{false};
	return nft::internal::post_by_words(
		*this, has_no_transitions(delta), states, level_words, use_level, visited_zero_level_states,
		epsilon_closure_after, jump_mode,
		nft::internal::PostStop{.is_early_exit_config = is_early_exit_config ? &is_early_exit_config : nullptr},
		stopped, IntervalMoves{*this}
	);
}

StateSet NftIntv::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const std::vector<Level>& word_levels,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode
) const {
	MATA_ASSERT(level_words.size() == word_levels.size());
	std::vector<Word> word_per_level(levels.num_of_levels);
	BoolVector use_level(levels.num_of_levels, false);
	for (size_t index{0}; index < level_words.size(); ++index) {
		use_level[word_levels[index]] = true;
		word_per_level[word_levels[index]] = level_words[index];
	}
	return post(states, word_per_level, use_level, visited_zero_level_states, epsilon_closure_after, jump_mode);
}

bool NftIntv::is_in_lang(
	const Run& run, const bool match_prefix, const JumpMode jump_mode, const bool has_epsilon_cycles
) const {
	return is_in_lang_by_levels(mk_level_word_from_word(run.word), match_prefix, jump_mode, has_epsilon_cycles);
}

bool NftIntv::is_in_lang_by_levels(
	const std::vector<Word>& level_words,
	const bool match_prefix,
	const JumpMode jump_mode,
	const bool has_epsilon_cycles
) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument("Invalid number of tracks. Expected " + std::to_string(levels.num_of_levels) + ".");
	}
	// As in nft::Nft: the worklist without a visited set is faster until duplicate expansion is certain.
	if ((jump_mode == JumpMode::RepeatSymbol || jump_mode == JumpMode::NoJump) && !has_epsilon_cycles) {
		MATA_ASSERT(!has_epsilon_cycle(*this));
		const bool has_literal_epsilon{std::ranges::any_of(level_words, [](const Word& word) {
			return std::ranges::find(word, EPSILON) != word.end();
		})};
		// Literal markers may be consumed on only some levels of an EPSILON jump.
		if (!has_literal_epsilon || !contains_jump_transitions()) {
			if (const auto accepted{is_in_lang_by_levels_repeat_symbol(*this, level_words, match_prefix)};
				accepted.has_value()) {
				return *accepted;
			}
		}
	}
	bool stopped{false};
	nft::internal::post_by_words(
		*this, has_no_transitions(delta), StateSet{initial.begin(), initial.end()}, level_words,
		BoolVector(level_words.size(), true), nullptr, true, jump_mode,
		nft::internal::PostStop{.at_final = true, .match_prefix = match_prefix}, stopped, IntervalMoves{*this}
	);
	return stopped;
}

std::pair<Run, bool> NftIntv::get_word_for_path(const Run& run) const {
	if (run.path.empty()) { return {{}, true}; }
	Run result;
	Level current_level{levels[run.path[0]]};
	for (size_t index{1}; index < run.path.size(); ++index) {
		const State source{run.path[index - 1]};
		const State target{run.path[index]};
		const auto entry{std::ranges::find_if(delta[source], [target](const IntervalPost::Entry& candidate) {
			return candidate.targets.contains(target);
		})};
		if (entry == delta[source].end()) { return {{}, false}; }
		const Level next_level{levels[target]};
		if (current_level == 0 && next_level == 0) {
			for (size_t count{0}; count < levels.num_of_levels; ++count) { result.word.push_back(entry->lo); }
		} else {
			for (Level level{current_level}; level != next_level; level = levels.next_level_after(level)) {
				result.word.push_back(entry->lo);
			}
		}
		current_level = next_level;
	}
	return {result, true};
}

StateSet NftIntv::read_word(const Run& run, const JumpMode jump_mode) const {
	return read_word_by_levels(mk_level_word_from_word(run.word), jump_mode);
}

StateSet NftIntv::read_word_by_levels(const std::vector<Word>& level_words, const JumpMode jump_mode) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument("Invalid number of tracks. Expected " + std::to_string(levels.num_of_levels) + ".");
	}
	// Correct for any jump mode when it has a value: it then traversed no jump.
	if (const std::optional<StateSet> fast_result{read_word_by_levels_single_step(*this, level_words)};
		fast_result.has_value()) {
		return *fast_result;
	}
	return post(StateSet{initial.begin(), initial.end()}, level_words, nullptr, true, jump_mode);
}

std::vector<Word> NftIntv::mk_level_word_from_word(const Word& word) const {
	if (word.size() % levels.num_of_levels != 0) {
		throw std::invalid_argument(
			"NftIntv::mk_level_word_from_word: word length is not a multiple of the number of levels"
		);
	}
	std::vector<Word> level_words(levels.num_of_levels);
	Level level{0};
	for (const Symbol symbol : word) {
		level_words[level].push_back(symbol);
		level = levels.next_level_after(level);
	}
	return level_words;
}

Word NftIntv::mk_word_from_level_word(const std::vector<Word>& level_words) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument("NftIntv::mk_word_from_level_word: wrong number of level words");
	}
	size_t length{0};
	for (const Word& word : level_words) { length += word.size(); }
	Word result;
	result.reserve(length);
	for (const Word& word : level_words) { result.insert(result.end(), word.begin(), word.end()); }
	return result;
}

std::set<std::vector<Interval>>
	NftIntv::get_words(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	NumberedNft numbered{numbered_nft_for_words(*this)};
	std::set<std::vector<Interval>> result;
	for (const Word& word : numbered.nft.get_words(max_length, jump_mode)) {
		result.insert(interval_word(numbered.partition, word));
	}
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<std::vector<Interval>>
	NftIntv::get_words_lazy(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	NumberedNft numbered{numbered_nft_for_words(*this)};
	for (const Word& word : numbered.nft.get_words_lazy(max_length, jump_mode)) {
		co_yield interval_word(numbered.partition, word);
	}
}
MATA_GENERATOR_COROUTINE_END
#endif

namespace {
/// As @c nft::Nft::apply() with @c JumpMode::RepeatSymbol: the composition of the one-level @p input on its level 0
///  with @p aut on @p level_to_apply_on, natively when @p aut has identity jumps; @c std::nullopt elsewhere.
std::optional<NftIntv> apply_identity_jumps(
	const NftIntv& input, const NftIntv& aut, const Level level_to_apply_on, const bool project_out_applied_level
) {
	return algorithms::compose_identity_jumps(
		input, aut, 0, level_to_apply_on, project_out_applied_level,
		project_out_applied_level ? CompositionNormalization::Trim : CompositionNormalization::Auto
	);
}
} // namespace

template <typename NfaIntv>
NftIntv NftIntv::apply(
	const NfaIntv& nfa, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	if (jump_mode == JumpMode::RepeatSymbol && contains_jump_transitions()) {
		const NftIntv input{NftIntv::with_levels(
			Levels{1, nfa.num_of_states(), DEFAULT_LEVEL}, Delta{nfa.delta}, nfa.initial, nfa.final
		)};
		if (std::optional<NftIntv> result{
				apply_identity_jumps(input, *this, level_to_apply_on, project_out_applied_level)
			}) {
			return std::move(*result);
		}
	}
	std::vector<Interval> nfa_intervals{};
	for (State source{0}; source < nfa.delta.num_of_states(); ++source) {
		for (const auto& entry : nfa.delta[source].entries()) { nfa_intervals.push_back(entry.interval()); }
	}
	const AlphabetPartition partition{{*this}, nfa_intervals};
	return partition.from_nft(
		partition.to_nft(*this).apply(partition.to_nfa(nfa), level_to_apply_on, project_out_applied_level, jump_mode)
	);
}

template NftIntv NftIntv::apply<nfaintv::NfaIntv>(const nfaintv::NfaIntv&, Level, bool, JumpMode) const;

NftIntv NftIntv::apply(
	const Word& word, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	if (jump_mode == JumpMode::RepeatSymbol && contains_jump_transitions()) {
		const auto last{static_cast<State>(word.size())};
		NftIntv input{NftIntv::with_levels(Levels{1, word.size() + 1, DEFAULT_LEVEL}, word.size() + 1, {0}, {last})};
		for (State state{0}; state < word.size(); ++state) { input.add_transition(state, word[state], state + 1); }
		if (std::optional<NftIntv> result{
				apply_identity_jumps(input, *this, level_to_apply_on, project_out_applied_level)
			}) {
			return std::move(*result);
		}
	}
	// Each symbol of the word gets a class of its own, so that the numbered word reads exactly it.
	std::vector<Interval> word_symbols{};
	word_symbols.reserve(word.size());
	for (const Symbol symbol : word) { word_symbols.push_back(Interval{symbol}); }
	const AlphabetPartition partition{{*this}, word_symbols};
	return partition.from_nft(partition.to_nft(*this).apply(
		partition.to_number_word(word), level_to_apply_on, project_out_applied_level, jump_mode
	));
}

nfa::Nfa NftIntv::to_nfa_update_copy(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	const AlphabetPartition partition{{*this}, symbol_runs(dont_care_symbol_replacements)};
	return partition.expand(
		partition.to_nft(*this).to_nfa_update_copy(partition.to_numbers(dont_care_symbol_replacements), jump_mode)
	);
}

nfa::Nfa NftIntv::to_nfa_update_move(
	const utils::OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) {
	nfa::Nfa result{to_nfa_update_copy(dont_care_symbol_replacements, jump_mode)};
	clear();
	return result;
}

bool NftIntv::make_complete(
	const std::span<const Interval> alphabet, const std::optional<std::vector<State>>& sink_states
) {
	const std::vector<Interval> symbols{merged_symbols(alphabet_or_used(*this, alphabet))};
	const size_t num_of_states_orig{num_of_states()};
	if (num_of_states_orig == 0) { return false; }

	std::vector<State> sinks{sink_states.value_or(std::vector<State>{})};
	if (sinks.empty()) {
		for (Level level{0}; level < levels.num_of_levels; ++level) { sinks.push_back(add_state_with_level(level)); }
	}
	MATA_ASSERT(
		sinks.size() == levels.num_of_levels, "NftIntv::make_complete: sink_states size must be equal to num_of_levels."
	);
	const auto next_level = [&](const Level level) {
		return (levels.num_of_levels == 1) ? level : static_cast<Level>((level + 1) % levels.num_of_levels);
	};

	// Each post is merged with the symbols in one pass; the symbols it misses go to the sink of the next level.
	bool transition_added{false};
	for (State state{0}; state < num_of_states_orig; ++state) {
		const IntervalPost& post{delta[state]};
		const Targets sink{sinks[next_level(levels[state])]};
		IntervalPost completed{};
		bool completed_some{false};
		auto entry{post.begin()};
		for (const Interval interval : symbols) {
			uint64_t next{interval.lo};
			for (; entry != post.end() && entry->hi < next; ++entry) {
				completed.append(entry->interval(), entry->targets);
			}
			while (next <= interval.hi) {
				if (entry == post.end() || entry->lo > interval.hi) {
					append_split(completed, next, interval.hi, sink);
					completed_some = true;
					break;
				}
				if (entry->lo > next) {
					append_split(completed, next, entry->lo - 1, sink);
					completed_some = true;
				}
				next = uint64_t{entry->hi} + 1;
				completed.append(entry->interval(), entry->targets);
				++entry;
			}
		}
		if (!completed_some) { continue; }
		for (; entry != post.end(); ++entry) { completed.append(entry->interval(), entry->targets); }
		transition_added = true;
		delta.mutable_post(state) = std::move(completed);
	}

	// Fresh sinks loop to the sink of the next level over every symbol.
	if (transition_added && num_of_states_orig < num_of_states()) {
		for (Level level{0}; level < levels.num_of_levels; ++level) {
			IntervalPost& sink_post{delta.mutable_post(sinks[level])};
			MATA_ASSERT(sink_post.empty(), "NftIntv::make_complete: the post of a fresh sink state must be empty.");
			const Targets sink{sinks[next_level(level)]};
			for (const Interval interval : symbols) { append_split(sink_post, interval.lo, interval.hi, sink); }
		}
	}
	return transition_added;
}

std::vector<std::vector<Interval>> NftIntv::get_used_intervals() const {
	std::vector<std::vector<Interval>> result(levels.num_of_levels);
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (const auto& entry : delta[source]) { result[levels[source]].push_back(entry.interval()); }
	}
	for (std::vector<Interval>& intervals : result) { intervals = normalized_intervals(intervals); }
	return result;
}

std::vector<Interval> NftIntv::get_used_intervals(const Level level) const {
	std::vector<Interval> result;
	for (State source{0}; source < delta.num_of_states(); ++source) {
		if (levels[source] != level) { continue; }
		for (const auto& entry : delta[source]) { result.push_back(entry.interval()); }
	}
	return normalized_intervals(result);
}
