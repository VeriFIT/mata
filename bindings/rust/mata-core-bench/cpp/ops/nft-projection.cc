#include <cstdint>

#include "nft-glue.hh"

using mata::nft::JumpMode;
using mata::nft::Level;

namespace {

Nft* project_out(const Nft* aut, const mata::utils::OrdVector<Level>& levels, const JumpMode mode) {
	return boxed_nft([&] { return mata::nft::project_out(*aut, levels, mode); });
}

Nft* project_to(const Nft* aut, const mata::utils::OrdVector<Level>& levels, const JumpMode mode) {
	return boxed_nft([&] { return mata::nft::project_to(*aut, levels, mode); });
}

} // namespace

extern "C" {

Nft* mcb_nft_project_out(const Nft* aut, uint32_t level) {
	return project_out(aut, {Level{level}}, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_project_to(const Nft* aut, uint32_t level) {
	return project_to(aut, {Level{level}}, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_project_out_01(const Nft* aut, uint32_t mode) {
	return project_out(aut, {0, 1}, static_cast<JumpMode>(mode));
}

Nft* mcb_nft_project_to_02(const Nft* aut, uint32_t mode) {
	return project_to(aut, {0, 2}, static_cast<JumpMode>(mode));
}

} // extern "C"
