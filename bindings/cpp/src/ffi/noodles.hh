/** @file
 * @brief Noodles and their segments, which Rust code makes and C++ code keeps.
 */

#ifndef MATA_FFI_NOODLES_HH
#define MATA_FFI_NOODLES_HH

#include "bridge.hh"
#include "check.hh"
#include "mata/applications/strings.hh"

#include <concepts>
#include <cstddef>
#include <memory>
#include <utility>
#include <vector>

namespace rust {
inline namespace cxxbridge1 {
template <typename T> class Box;
}
} // namespace rust

namespace mata::ffi {

// The bridge defines them after it has included this file.
struct NoodleWalk;
struct Segmentation;

using NoodleWalkOwner = std::shared_ptr<NoodleWalk>;
using SegmentationOwner = std::shared_ptr<Segmentation>;

/// Gives @p object, which Rust code has made, to @p owner.
template <typename T> void give(std::shared_ptr<T>& owner, rust::Box<T> object) {
	owner.reset(object.into_raw(), [](T* const raw) { rust::Box<T>::from_raw(raw); });
}

using NoodleOrderKind = applications::strings::seg_nfa::NoodleOrder::Kind;
using SegmentPartObserver = Visitor<bool(State, State, size_t, State)>;

/// The class as which Rust code knows automata of class @p Automaton.
template <typename Automaton> struct RawOf {
	using Type = Automaton;
};
template <> struct RawOf<nfa::Nfa> {
	using Type = ffi::Automaton;
};
template <> struct RawOf<nfaintv::NfaIntv> {
	using Type = IntervalNfa;
};
template <typename Automaton> using Raw = typename RawOf<Automaton>::Type;

/// Keeps the automata of segments, which Rust code then knows by their numbers. It has to outlive the Rust code that
/// uses them.
template <typename Automaton> class SegmentStore {
  public:
	SegmentStore() = default;
	SegmentStore(const SegmentStore&) = delete;
	SegmentStore(SegmentStore&&) = delete;
	SegmentStore& operator=(const SegmentStore&) = delete;
	SegmentStore& operator=(SegmentStore&&) = delete;
	~SegmentStore() = default;

	/// Moves @p automaton to where it stays.
	/// @param[out] index The number of the automaton.
	const Raw<Automaton>& keep(Raw<Automaton>& automaton, size_t& index) {
		index = automata_.size();
		if constexpr (std::same_as<Raw<Automaton>, Automaton>) {
			automata_.push_back(std::make_shared<Automaton>(std::move(automaton)));
		} else {
			automata_.push_back(
				std::make_shared<Automaton>(
					std::move(automaton.delta), std::move(automaton.initial), std::move(automaton.final)
				)
			);
		}
		return *automata_.back();
	}

	/// The automaton with the number @p index.
	const std::shared_ptr<Automaton>& operator[](const size_t index) const { return automata_[index]; }

  private:
	std::vector<std::shared_ptr<Automaton>> automata_{};
};

using AutomatonStore = SegmentStore<nfa::Nfa>;
using IntervalNfaStore = SegmentStore<nfaintv::NfaIntv>;
using IntervalNftStore = SegmentStore<nftintv::NftIntv>;

} // namespace mata::ffi

#endif // MATA_FFI_NOODLES_HH
