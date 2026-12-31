/** @file
 * @brief The types that the bridges between C++ and Rust code share.
 *
 * The files in `bridge/` are made from the modules of the crate `mata-cpp`. Its docs, in
 *  mata-cpp/src/lib.rs, explain how C++ and Rust code work together.
 */

#ifndef MATA_FFI_BRIDGE_HH
#define MATA_FFI_BRIDGE_HH

#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"

#include <concepts>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <ranges>
#include <string>
#include <vector>

namespace mata::ffi {

/// What became of a call, see bridge/status.hh.
enum class Status : uint8_t;

using mata::BoolVector;
using mata::Delta;
using mata::Level;
using mata::State;
using mata::StatePost;
using mata::SymbolPost;
using mata::Transition;
using mata::Word;
using mata::nfaintv::Interval;
using mata::nfaintv::IntervalPost;
using mata::nft::Levels;
using mata::nft::Nft;
using mata::nft::internal::LevelItems;

using Automaton = AutomatonBase<Delta>;
/// The number of the function that a @c BDD refers to.
using Bdd = uint32_t;
using IntervalDelta = nfaintv::Delta;
using IntervalNfa = AutomatonBase<IntervalDelta>;
using IntervalNft = nftintv::NftIntv;
using States = utils::SparseSet<State>;
using Targets = SmallStateSet;

/// @name The places for new objects
///@{
using DeltaPlace = Delta;
using IntervalDeltaPlace = IntervalDelta;
using IntervalPostPlace = IntervalPost;
using LevelItemsPlace = LevelItems;
using StatePostPlace = StatePost;
using StatesPlace = States;
///@}

/// Items that belong to somebody else.
template <typename Item> class Items {
  public:
	/// No items.
	Items() = default;

	/// @param items Has to outlive this object.
	template <std::ranges::contiguous_range Range>
		requires std::same_as<std::ranges::range_value_t<Range>, Item>
	explicit(false) Items(const Range& items) : start_{std::ranges::data(items)},
												len_{std::ranges::size(items)} {}

	/// @param item The only item if there is one. It has to outlive this object.
	template <typename Option>
		requires std::same_as<Option, std::optional<Item>>
	explicit(false) Items(const Option& item) : start_{item ? &*item : nullptr},
												len_{item ? 1u : 0u} {}

	const Item* begin() const { return start_; }
	const Item* end() const { return start_ + len_; }
	const Item& operator[](const size_t index) const { return start_[index]; }
	size_t size() const { return len_; }

  private:
	const Item* start_{nullptr};
	size_t len_{0};
};

struct TapeWord;

using AutomatonList = Items<const Automaton*>;
using BddList = Items<Bdd>;
using BitList = Items<uint64_t>;
using BoolList = Items<bool>;
using ByteList = Items<uint8_t>;
using CountLists = Items<Items<unsigned>>;
using IntervalList = Items<Interval>;
using IntervalMoveList = Items<nfaintv::IntervalMove>;
using IntervalNfaList = Items<const IntervalNfa*>;
using IntervalNftList = Items<const IntervalNft*>;
using LengthList = Items<unsigned>;
using LevelList = Items<Level>;
using NftList = Items<const Nft*>;
using SizeList = Items<size_t>;
using StateList = Items<State>;
using SymbolList = Items<Symbol>;
using TapeWordList = Items<TapeWord>;
using Text = Items<char>;
using TextList = Items<Text>;
using TransitionList = Items<Transition>;
using WordList = Items<SymbolList>;

/// @name Containers of C++ code that Rust code fills
///@{
using BddBuffer = std::vector<Bdd>;
using BitBuffer = std::vector<uint64_t>;
using FoundWord = std::optional<Word>;
using IntervalBuffer = std::vector<Interval>;
using SizeBuffer = std::vector<size_t>;
using StateBuffer = std::vector<State>;
using TextBuffer = std::string;

inline void assign_bdds(BddBuffer& buffer, const BddList bdds) { buffer.assign(bdds.begin(), bdds.end()); }
inline void assign_bits(BitBuffer& buffer, const BitList words) { buffer.assign(words.begin(), words.end()); }
inline void assign_intervals(IntervalBuffer& buffer, const IntervalList intervals) {
	buffer.assign(intervals.begin(), intervals.end());
}
inline void assign_marks(BoolVector& marks, const BoolList items) { marks.assign(items.begin(), items.end()); }
inline void assign_sizes(SizeBuffer& buffer, const SizeList sizes) { buffer.assign(sizes.begin(), sizes.end()); }
inline void assign_states(StateBuffer& buffer, const StateList states) { buffer.assign(states.begin(), states.end()); }
inline void assign_text(TextBuffer& buffer, const Text text) { buffer.assign(text.begin(), text.end()); }
inline void assign_word(Word& word, const SymbolList symbols) { word.assign(symbols.begin(), symbols.end()); }
inline void set_word(FoundWord& word, const SymbolList symbols) { word.emplace(symbols.begin(), symbols.end()); }
///@}

} // namespace mata::ffi

#endif // MATA_FFI_BRIDGE_HH
