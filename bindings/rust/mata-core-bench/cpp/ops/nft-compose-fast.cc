#include <stdexcept>

#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

extern "C" {

Nft* mcb_nft_compose_fast(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_fast(
			*lhs, *rhs, 1, 0, true, mata::nft::JumpMode::RepeatSymbol, mata::nft::CompositionNormalization::None
		);
	});
}

int mcb_nft_compose_fast_no_jump(const Nft* lhs, const Nft* rhs, const bool project, Nft** result) {
	using mata::nft::CompositionNormalization;
	return guarded(
		[&] {
			try {
				*result = new Nft(
					mata::nft::algorithms::compose_fast_no_jump(
						*lhs, *rhs, 1, 0, project,
						project ? CompositionNormalization::Auto : CompositionNormalization::Trim
					)
				);
				return 0;
			} catch (const std::invalid_argument&) { return 1; }
		},
		-1
	);
}

} // extern "C"
