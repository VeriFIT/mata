/** @file
 * @brief The alphabet partition through which symbol-aware interval NFT operations run on @c mata::nft::Nft.
 */

#ifndef MATA_NFTINTV_PARTITION_HH
#define MATA_NFTINTV_PARTITION_HH

#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"

#include <functional>
#include <initializer_list>
#include <span>

namespace mata::nftintv {

/// How an @c AlphabetPartition cuts the labels of jumps.
enum class JumpClasses : uint8_t {
	/// Every symbol a jump reads is a class of its own. Needed by every operation that may unwind a jump into a chain
	///  of per-level edges or combine it with independent edges over the same class.
	Singletons,
	/// A jump label is cut like any other label. Only for operations that treat numbers as opaque labels and keep
	///  every numbered jump whole, such as simulation reduction and EPSILON removal: a numbered jump over a class
	///  then stands for the union over the class of the jumps of each symbol, which @c from_nft() restores.
	Labels,
};

/**
 * @brief The coarsest partition of the ordinary symbols (those below @c DONT_CARE) that respects the labels of
 *  interval NFTs and a set of symbol intervals, and by default puts every symbol read by a jump into a class of its
 *  own.
 *
 * Classes are numbered densely in symbol order, all below @c DONT_CARE; @c DONT_CARE and @c EPSILON keep their values.
 * A one-level edge over a class number stands for an independent choice of any symbol of the class, so the
 * operations of @c mata::nft, which treat symbols as opaque labels, give on the numbered NFT the numbered form of
 * their result on the widened NFT. A @c JumpMode::RepeatSymbol jump repeats one symbol on every level it crosses
 * instead, and @c mata::nft splits jumps into chains of the repeated symbol: on a class of one symbol, the chain and
 * the jump mean the same. Turning a single one-level edge into a jump keeps its meaning too, as the union over the
 * class of the jumps of each symbol. @c JumpClasses::Labels drops the singleton classes for operations that never
 * split or unwind a jump.
 */
class AlphabetPartition {
  public:
	/// The partition respecting the labels and jumps of @p automata and the symbols of @p intervals.
	explicit AlphabetPartition(
		std::initializer_list<std::reference_wrapper<const NftIntv>> automata,
		std::span<const Interval> intervals = {},
		JumpClasses jump_classes = JumpClasses::Singletons
	);

	/// The number of ordinary classes.
	size_t size() const { return starts_.size() - 2; }
	/// The number of the class holding @p symbol; @c DONT_CARE and @c EPSILON are their own numbers.
	Symbol number(Symbol symbol) const;
	/// The class numbered @p number.
	/// @throws std::out_of_range If there is none.
	Interval interval(Symbol number) const;
	/// The lowest symbol of the class numbered @p number.
	Symbol representative(const Symbol number) const { return interval(number).lo; }

	/// @p aut with every label replaced by the numbers of its classes, keeping states and levels.
	nft::Nft to_nft(const NftIntv& aut) const;
	/// @p nft over numbers with every number replaced by its class, merging touching classes with equal targets.
	/// @throws std::out_of_range If there is no class for a number.
	NftIntv from_nft(const nft::Nft& nft) const;
	/// @p aut with every label replaced by the numbers of its classes.
	nfa::Nfa to_nfa(const nfaintv::NfaIntv& aut) const;
	/// @p nfa over numbers with every number replaced by each symbol of its class.
	/// @throws std::out_of_range If there is no class for a number.
	nfa::Nfa expand(const nfa::Nfa& nfa) const;

	/// The numbers of the classes covering @p intervals.
	utils::OrdVector<Symbol> to_numbers(std::span<const Interval> intervals) const;
	/// The numbers of the classes of @p symbols.
	utils::OrdVector<Symbol> to_numbers(const utils::OrdVector<Symbol>& symbols) const;
	/// @p word with every symbol replaced by the number of its class.
	Word to_number_word(const Word& word) const;
	/// @p word over numbers with every number replaced by its representative.
	Word to_word(const Word& word) const;

  private:
	/// The lowest symbol of each class, ascending; the last two are DONT_CARE and EPSILON.
	std::vector<Symbol> starts_{};
};

} // namespace mata::nftintv

#endif // MATA_NFTINTV_PARTITION_HH
