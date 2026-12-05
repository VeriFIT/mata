/** @file
 * @brief The alphabet partition of interval NFTs.
 */

#include "mata/nftintv/partition.hh"

#include <algorithm>
#include <cstdint>
#include <stdexcept>

using namespace mata::nftintv;
using mata::nft::Nft;

AlphabetPartition::AlphabetPartition(
	const std::initializer_list<std::reference_wrapper<const NftIntv>> automata,
	const std::span<const Interval> intervals,
	const JumpClasses jump_classes
) {
	for (const NftIntv& aut : automata) {
		for (State source{0}; source < aut.delta.num_of_states(); ++source) {
			for (const auto& entry : aut.delta[source].entries()) { cut(entry.interval()); }
		}
		if (jump_classes == JumpClasses::Singletons) { cut_jumps(aut); }
	}
	for (const Interval interval : intervals) { cut(interval); }
	starts_.push_back(0);
	starts_.push_back(DONT_CARE);
	std::ranges::sort(starts_);
	starts_.erase(std::ranges::unique(starts_).begin(), starts_.end());
}

void AlphabetPartition::cut(const Interval interval) {
	if (interval.lo > interval.hi) { throw std::invalid_argument("AlphabetPartition: an interval with lo > hi"); }
	if (interval.lo >= DONT_CARE) { return; }
	starts_.push_back(interval.lo);
	starts_.push_back(std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1)) + 1);
}

void AlphabetPartition::cut_jumps(const NftIntv& aut) {
	const auto num_of_levels{static_cast<Level>(aut.levels.num_of_levels)};
	const auto level_of = [&](const State state) {
		return state < aut.levels.size() ? aut.levels[state] : DEFAULT_LEVEL;
	};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		const Level source_level{level_of(source)};
		for (const auto& entry : aut.delta[source].entries()) {
			// The length as @c mata::nft measures it: a target level below the source level wraps around.
			const bool is_jump{std::ranges::any_of(entry.targets, [&](const State target) {
				const Level target_level{level_of(target)};
				return (target_level == 0 ? num_of_levels - source_level : target_level - source_level) != 1;
			})};
			if (!is_jump || entry.lo >= DONT_CARE) { continue; }
			const Symbol last{std::min(entry.hi, static_cast<Symbol>(DONT_CARE - 1))};
			for (uint64_t symbol{entry.lo}; symbol <= last; ++symbol) {
				starts_.push_back(static_cast<Symbol>(symbol));
			}
			starts_.push_back(last + 1);
		}
	}
}

template <typename OnNumber>
void AlphabetPartition::for_each_number(const Interval interval, OnNumber&& on_number) const {
	if (interval.lo > interval.hi) { throw std::invalid_argument("AlphabetPartition: an interval with lo > hi"); }
	if (interval.lo < DONT_CARE) {
		const Symbol last{number(std::min(interval.hi, static_cast<Symbol>(DONT_CARE - 1)))};
		for (uint64_t number{this->number(interval.lo)}; number <= last; ++number) {
			on_number(static_cast<Symbol>(number));
		}
	}
	if (interval.contains(DONT_CARE)) { on_number(DONT_CARE); }
	if (interval.contains(EPSILON)) { on_number(EPSILON); }
}

Symbol AlphabetPartition::number(const Symbol symbol) const {
	if (symbol >= DONT_CARE) { return symbol; }
	return static_cast<Symbol>(std::ranges::upper_bound(starts_, symbol) - starts_.begin() - 1);
}

Interval AlphabetPartition::interval(const Symbol number) const {
	if (number >= DONT_CARE) { return Interval{number}; }
	if (number + size_t{1} >= starts_.size()) {
		throw std::out_of_range("AlphabetPartition: no class with this number");
	}
	return {starts_[number], static_cast<Symbol>(starts_[number + 1] - 1)};
}

Nft AlphabetPartition::to_nft(const NftIntv& aut) const {
	Nft result{aut.num_of_states(), aut.initial, aut.final, aut.levels};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		auto& state_post{result.delta.mutable_state_post(source)};
		for (const auto& entry : aut.delta[source].entries()) {
			for_each_number(entry.interval(), [&](const Symbol number) {
				state_post.push_back(nft::SymbolPost{number, entry.targets});
			});
		}
	}
	return result;
}

NftIntv AlphabetPartition::from_nft(const Nft& nft) const {
	NftIntv result{nft.num_of_states(), nft.initial, nft.final, nft.levels};
	for (State source{0}; source < nft.delta.num_of_states(); ++source) {
		IntervalPost& post{result.delta.mutable_post(source)};
		// Numbers keep the order of symbols, so the intervals arrive in order.
		for (const auto& symbol_post : nft.delta[source]) {
			post.append(interval(symbol_post.symbol), Targets{symbol_post.targets.span()});
		}
	}
	return result;
}

mata::nfa::Nfa AlphabetPartition::to_nfa(const nfaintv::NfaIntv& aut) const {
	nfa::Nfa result{aut.num_of_states(), aut.initial, aut.final};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		auto& state_post{result.delta.mutable_state_post(source)};
		for (const auto& entry : aut.delta[source].entries()) {
			for_each_number(entry.interval(), [&](const Symbol number) {
				state_post.push_back(nfa::SymbolPost{number, entry.targets});
			});
		}
	}
	return result;
}

mata::nfa::Nfa AlphabetPartition::expand(const nfa::Nfa& nfa) const {
	nfa::Nfa result{nfa.num_of_states(), nfa.initial, nfa.final};
	for (State source{0}; source < nfa.delta.num_of_states(); ++source) {
		auto& state_post{result.delta.mutable_state_post(source)};
		for (const auto& symbol_post : nfa.delta[source]) {
			const Interval symbols{interval(symbol_post.symbol)};
			for (uint64_t symbol{symbols.lo}; symbol <= symbols.hi; ++symbol) {
				state_post.push_back(nfa::SymbolPost{static_cast<Symbol>(symbol), symbol_post.targets});
			}
		}
	}
	return result;
}

mata::utils::OrdVector<Symbol> AlphabetPartition::to_numbers(const std::span<const Interval> intervals) const {
	std::vector<Symbol> numbers{};
	for (const Interval interval : intervals) {
		for_each_number(interval, [&](const Symbol number) { numbers.push_back(number); });
	}
	return utils::OrdVector<Symbol>{std::move(numbers)};
}

mata::utils::OrdVector<Symbol> AlphabetPartition::to_numbers(const utils::OrdVector<Symbol>& symbols) const {
	std::vector<Symbol> numbers{};
	numbers.reserve(symbols.size());
	for (const Symbol symbol : symbols) { numbers.push_back(number(symbol)); }
	return utils::OrdVector<Symbol>{std::move(numbers)};
}

Word AlphabetPartition::to_number_word(const Word& word) const {
	Word result{};
	result.reserve(word.size());
	for (const Symbol symbol : word) { result.push_back(number(symbol)); }
	return result;
}

Word AlphabetPartition::to_word(const Word& word) const {
	Word result{};
	result.reserve(word.size());
	for (const Symbol number : word) { result.push_back(representative(number)); }
	return result;
}
