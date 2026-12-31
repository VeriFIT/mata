/** @file
 * @brief The alphabet partition of interval NFTs.
 */

#include "mata/nftintv/partition.hh"

#include "../ffi/bridge/intervals.hh"
#include "../ffi/check.hh"

#include <algorithm>
#include <stdexcept>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using mata::nft::Nft;
using mata::utils::OrdVector;

AlphabetPartition::AlphabetPartition(
	const std::initializer_list<std::reference_wrapper<const NftIntv>> automata,
	const std::span<const Interval> intervals,
	const JumpClasses jump_classes
) {
	std::vector<const NftIntv*> pointers{};
	pointers.reserve(automata.size());
	for (const NftIntv& aut : automata) { pointers.push_back(&aut); }
	ffi::check(ffi::nft_partition(pointers, intervals, jump_classes == JumpClasses::Singletons, starts_));
}

Symbol AlphabetPartition::number(const Symbol symbol) const {
	if (symbol >= DONT_CARE) { return symbol; }
	return static_cast<Symbol>(std::ranges::upper_bound(starts_, symbol) - starts_.begin() - 1);
}

Interval AlphabetPartition::interval(const Symbol number) const {
	if (number >= DONT_CARE) { return Interval{number}; }
	if (number >= size()) { throw std::out_of_range("AlphabetPartition: no class with this number"); }
	return {starts_[number], static_cast<Symbol>(starts_[number + 1] - 1)};
}

Nft AlphabetPartition::to_nft(const NftIntv& aut) const {
	Nft result{};
	ffi::check(ffi::nft_partition_to_nft(starts_, aut, result));
	return result;
}

NftIntv AlphabetPartition::from_nft(const Nft& nft) const {
	NftIntv result{};
	ffi::check(ffi::nft_partition_from_nft(starts_, nft, result));
	return result;
}

mata::nfa::Nfa AlphabetPartition::to_nfa(const nfaintv::NfaIntv& aut) const {
	nfa::Nfa result{};
	ffi::check(ffi::nft_partition_to_nfa(starts_, aut, result));
	return result;
}

mata::nfa::Nfa AlphabetPartition::expand(const nfa::Nfa& nfa) const {
	nfa::Nfa result{};
	ffi::check(ffi::nft_partition_expand(starts_, nfa, result));
	return result;
}

OrdVector<Symbol> AlphabetPartition::to_numbers(const std::span<const Interval> intervals) const {
	std::vector<Symbol> numbers{};
	ffi::check(ffi::nft_partition_numbers(starts_, intervals, numbers));
	return OrdVector<Symbol>{utils::sorted_unique, std::move(numbers)};
}

OrdVector<Symbol> AlphabetPartition::to_numbers(const OrdVector<Symbol>& symbols) const {
	std::vector<Symbol> numbers{};
	numbers.reserve(symbols.size());
	for (const Symbol symbol : symbols) { numbers.push_back(number(symbol)); }
	return OrdVector<Symbol>{std::move(numbers)};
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
