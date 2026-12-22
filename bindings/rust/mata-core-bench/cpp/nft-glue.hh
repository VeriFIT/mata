// The C interface for transducers. A transducer crosses it as an owning `Nft*`; NFT operations live in
// cpp/ops/nft-<name>.cc.
#ifndef MATA_CORE_BENCH_NFT_GLUE_HH
#define MATA_CORE_BENCH_NFT_GLUE_HH

#include <utility>

#include "glue.hh"
#include "mata/nft/nft.hh"

using mata::nft::Nft;

/// A heap copy of @p aut for the Rust side to own, or null if libmata threw.
template <typename F> Nft* boxed_nft(F&& f) noexcept {
	return guarded([&]() -> Nft* { return new Nft(std::forward<F>(f)()); }, static_cast<Nft*>(nullptr));
}

#endif
