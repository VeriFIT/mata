#include <cstdint>
#include <iostream>
#include <string>
#include <vector>

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/builder.hh"
#include "mata/nftintv/operations.hh"
#include "nft-glue.hh"

using mata::Symbol;
using mata::nft::CompositionNormalization;
using mata::nft::JumpMode;
using mata::nftintv::Interval;
using mata::nftintv::NftIntv;

namespace {

template <typename F> std::string* text(F&& f) noexcept {
	return guarded([&] { return new std::string(std::forward<F>(f)()); }, static_cast<std::string*>(nullptr));
}

template <typename F> std::string* unary(const Nft* aut, F&& f) noexcept {
	return text([&] { return mata::nftintv::print_to_mata(f(NftIntv::from_nft(*aut))); });
}

template <typename F> std::string* binary(const Nft* lhs, const Nft* rhs, F&& f) noexcept {
	return text([&] { return mata::nftintv::print_to_mata(f(NftIntv::from_nft(*lhs), NftIntv::from_nft(*rhs))); });
}

template <typename F> int32_t decision(F&& f) noexcept {
	return guarded([&] { return f() ? 1 : 0; }, -1);
}

std::string words_text(const NftIntv& aut) {
	std::string result{};
	for (const auto& word : aut.get_words(3, JumpMode::RepeatSymbol)) {
		for (const Interval interval : word) {
			result += std::to_string(interval.lo) + ":" + std::to_string(interval.hi) + " ";
		}
		result += "\n";
	}
	return result;
}

/// The message of the last exception an operation threw, for the Rust side to echo back verbatim.
std::string last_error;

} // namespace

extern "C" {

std::string* mcb_nftintv_print(const Nft* aut) {
	return text([&] { return mata::nftintv::print_to_mata(NftIntv::from_nft(*aut)); });
}

std::string* mcb_nftintv_dot(const Nft* aut) {
	return text([&] { return NftIntv::from_nft(*aut).print_to_dot(true, true, -1); });
}

std::string* mcb_nftintv_project_out(const Nft* aut, uint32_t level) {
	return unary(aut, [&](const NftIntv& a) { return mata::nftintv::project_out(a, level, JumpMode::RepeatSymbol); });
}

std::string* mcb_nftintv_project_out_append(const Nft* aut, uint32_t level) {
	return unary(aut, [&](const NftIntv& a) {
		return mata::nftintv::project_out(a, level, JumpMode::AppendDontCares);
	});
}

std::string* mcb_nftintv_project_to(const Nft* aut, uint32_t level) {
	return unary(aut, [&](const NftIntv& a) { return mata::nftintv::project_to(a, level, JumpMode::RepeatSymbol); });
}

std::string* mcb_nftintv_reduce(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::reduce(a); });
}

std::string* mcb_nftintv_determinize(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::determinize(a); });
}

std::string* mcb_nftintv_minimize(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::algorithms::minimize_brzozowski(a); });
}

std::string* mcb_nftintv_revert(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::revert(a); });
}

std::string* mcb_nftintv_trim(const Nft* aut) {
	return unary(aut, [](NftIntv a) {
		a.trim();
		return a;
	});
}

std::string* mcb_nftintv_remove_epsilon(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::remove_epsilon(a); });
}

std::string* mcb_nftintv_unwind(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) {
		return a.unwind_jumps({mata::nftintv::DONT_CARE}, JumpMode::RepeatSymbol);
	});
}

std::string* mcb_nftintv_invert_levels(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::invert_levels(a, JumpMode::RepeatSymbol); });
}

std::string* mcb_nftintv_invert_levels_append(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::invert_levels(a, JumpMode::AppendDontCares); });
}

std::string* mcb_nftintv_insert_level(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) {
		return mata::nftintv::insert_level(a, 1, std::span<const Interval>{}, JumpMode::RepeatSymbol);
	});
}

std::string* mcb_nftintv_complete(const Nft* aut) {
	return unary(aut, [](NftIntv a) {
		a.make_complete(std::vector<Interval>{{0, 4}});
		return a;
	});
}

std::string* mcb_nftintv_complement(const Nft* aut) {
	return unary(aut, [](const NftIntv& a) { return mata::nftintv::complement(a, std::vector<Interval>{{0, 4}}); });
}

std::string* mcb_nftintv_words(const Nft* aut) {
	return text([&] { return words_text(NftIntv::from_nft(*aut)); });
}

std::string* mcb_nftintv_apply_word(const Nft* aut, int32_t* failed) {
	try {
		*failed = 0;
		return new std::string(
			mata::nftintv::print_to_mata(NftIntv::from_nft(*aut).apply(mata::Word{1}, 0, true, JumpMode::RepeatSymbol))
		);
	} catch (const std::exception& error) {
		*failed = 1;
		return new std::string(error.what());
	}
}

std::string* mcb_nftintv_union(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) { return mata::nftintv::union_nondet(a, b); });
}

std::string* mcb_nftintv_concatenate(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) { return mata::nftintv::concatenate(a, b); });
}

std::string* mcb_nftintv_concatenate_keep_epsilon(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) { return mata::nftintv::concatenate(a, b, true); });
}

std::string* mcb_nftintv_concatenate_custom_epsilon(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) {
		return mata::nftintv::algorithms::concatenate_eps(a, b, 7, false);
	});
}

std::string* mcb_nftintv_intersection(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) {
		return mata::nftintv::intersection(a, b, nullptr, JumpMode::RepeatSymbol);
	});
}

std::string* mcb_nftintv_intersection_append(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) {
		return mata::nftintv::intersection(a, b, nullptr, JumpMode::AppendDontCares);
	});
}

std::string* mcb_nftintv_intersection_no_jump(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) {
		return mata::nftintv::intersection(a, b, nullptr, JumpMode::NoJump);
	});
}

std::string* mcb_nftintv_compose(const Nft* lhs, const Nft* rhs) {
	return binary(lhs, rhs, [](const NftIntv& a, const NftIntv& b) {
		return mata::nftintv::compose(a, b, 1, 0, true, JumpMode::RepeatSymbol);
	});
}

std::string* mcb_nftintv_identity(const bool chain) {
	return text([&] {
		const Interval wide{1, 1'000'000};
		NftIntv jump{NftIntv::with_levels(mata::nftintv::Levels{2, {0}})};
		jump.initial.insert(0);
		jump.final.insert(0);
		jump.delta.add(0, wide, 0);
		NftIntv input = [&] {
			if (chain) {
				NftIntv aut{NftIntv::with_levels(mata::nftintv::Levels{2, {0, 1, 0}})};
				aut.delta.add(0, wide, 1);
				aut.delta.add(1, wide, 2);
				aut.initial.insert(0);
				aut.final.insert(2);
				return aut;
			}
			NftIntv aut{NftIntv::with_levels(mata::nftintv::Levels{1, {0, 0}})};
			aut.delta.add(0, wide, 1);
			aut.initial.insert(0);
			aut.final.insert(1);
			return aut;
		}();
		const auto result{mata::nftintv::algorithms::compose_identity_jumps(
			input, jump, chain ? 1 : 0, 0, false, CompositionNormalization::Trim
		)};
		return mata::nftintv::print_to_mata(result.value());
	});
}

int32_t mcb_nftintv_included(const Nft* lhs, const Nft* rhs) {
	return decision([&] {
		return mata::nftintv::is_included(
			NftIntv::from_nft(*lhs), NftIntv::from_nft(*rhs), std::span<const Interval>{}, JumpMode::RepeatSymbol
		);
	});
}

int32_t mcb_nftintv_equivalent(const Nft* lhs, const Nft* rhs) {
	return decision([&] {
		return mata::nftintv::are_equivalent(NftIntv::from_nft(*lhs), NftIntv::from_nft(*rhs), JumpMode::RepeatSymbol);
	});
}

int32_t mcb_nftintv_member(const Nft* aut, uint32_t which, int32_t* failed) {
	try {
		*failed = 0;
		const NftIntv a{NftIntv::from_nft(*aut)};
		const std::vector<mata::Word> words =
			which == 0 ? std::vector<mata::Word>{{1}, {1}} : std::vector<mata::Word>{{1}, {2}};
		return a.is_in_lang_by_levels(words, false, JumpMode::RepeatSymbol) ? 1 : 0;
	} catch (const std::exception& error) {
		*failed = 1;
		last_error = error.what();
		std::cerr << "libmata threw: " << error.what() << "\n";
		return -1;
	}
}

/// The message of the last exception, or an empty string; the Rust side echoes it back so both sides
/// report the same failure for `member`.
std::string* mcb_nftintv_last_error() { return new std::string(last_error); }

} // extern "C"
