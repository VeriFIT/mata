/** @file
 * @brief Composition and application of chains of two-tape NFTs.
 */

#include <algorithm>
#include <memory>
#include <span>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <vector>

#include "chain-internal.hh"
#include "mata/nft/chain.hh"
#include "mata/utils/utils.hh"
#include "nft-internal.hh"

namespace mata::nft {
namespace {

void validate_chain(const std::span<const Nft> chain) {
	if (chain.empty()) { throw std::invalid_argument("NFT chain: expected at least one operand"); }
	for (const Nft& nft : chain) {
		if (nft.levels.num_of_levels != 2) { throw std::invalid_argument("NFT chain: expected two tapes"); }
		internal::validate_nft_levels(nft, "NFT chain");
		// Missing slots are rejected up front, like compose_alphabets(), rather than surfacing as std::out_of_range
		// from the result-alphabet lookup after the product is built.
		if (nft.alphabets) {
			const AlphabetLevels& alphabets{*nft.alphabets};
			if (alphabets.size() < (alphabets.mode() == AlphabetLevels::Mode::Global ? 1U : 2U)) {
				throw std::invalid_argument("NFT chain: an alphabet is missing for a tape");
			}
		}
		if (internal::unwinding_changes(nft, {})) {
			throw std::invalid_argument("NFT chain: jumps and DONT_CARE are not supported");
		}
	}
}

bool has_epsilon(const StatePost& post) { return !post.empty() && post.back().symbol == EPSILON; }

// Probe the larger sorted post once per distinct label of the smaller. EPSILON never joins two moves.
template <class Match> void match_labels(const StatePost& outputs, const StatePost& inputs, Match&& match) {
	const bool scan_outputs{outputs.size() <= inputs.size()};
	const StatePost& scan{scan_outputs ? outputs : inputs};
	const StatePost& probe{scan_outputs ? inputs : outputs};
	for (const SymbolPost& edge : scan) {
		if (edge.symbol == EPSILON) { break; }
		const auto found{probe.find(edge.symbol)};
		if (found == probe.end()) { continue; }
		if (scan_outputs) {
			match(edge.targets, found->targets);
		} else {
			match(found->targets, edge.targets);
		}
	}
}

struct Key {
	State lhs;
	State rhs;
	bool lhs_moved_alone; ///< Bars a move of the right side alone; see @c Product::expand().
	bool operator==(const Key&) const = default;
};

struct KeyHash {
	size_t operator()(const Key& key) const {
		return utils::hash_combine(utils::hash_combine(utils::hash_mix(key.lhs), key.rhs), key.lhs_moved_alone);
	}
};

/**
 * Reachable part of the composition of @p lhs (tape 1, or its only tape for an @p Image) with tape 0 of @p rhs,
 *  without the synchronized tape. Each result transition pairs a whole round of each side (a pair arc), so no
 *  operand level-1 state appears in the result. An @p Image composes a one-tape automaton and yields one.
 *
 * Expanding keys on first sight follows OpenFst 1.8.3, src/include/fst/compose.h (ComposeFstImpl::Expand and
 *  OrderedExpand). Chains fold this pairwise and trim between steps: an n-way product of the same chain reaches
 *  tuples whose pairwise parts are already dead, and exhausted memory on a Kleenex sequence that pairwise
 *  composition finishes in a fraction of a second.
 */
template <bool Image> class Product {
	const Nft& lhs_;
	const Nft& rhs_;
	Nft result_{Nft::with_levels(size_t{Image ? 1U : 2U})};
	std::unordered_map<Key, State, KeyHash> ids_{};
	std::vector<std::pair<Key, State>> work_{};

	State intern(const Key key) {
		const auto [it, fresh]{ids_.try_emplace(key, 0)};
		if (fresh) {
			it->second = result_.add_state();
			work_.emplace_back(key, it->second);
		}
		return it->second;
	}

	void expand(const Key key, const State id) {
		if (lhs_.final.contains(key.lhs) && rhs_.final.contains(key.rhs)) { result_.final.insert(id); }
		const StatePost& rhs_post{rhs_.delta[key.rhs]};
		const bool rhs_epsilon{has_epsilon(rhs_post)};
		// Share one level-1 state among all outputs of an input from this key.
		State epsilon_mid{Limits::max_state};
		const auto emit = [&](State& mid, const Symbol input, const Symbol output, const State target) {
			if constexpr (Image) {
				result_.delta.add(id, output, target);
			} else {
				if (mid == Limits::max_state) {
					mid = result_.add_state_with_level(1);
					result_.delta.add(id, input, mid);
				}
				result_.delta.add(mid, output, target);
			}
		};
		const auto rhs_rounds = [&](State& mid, const Symbol input, const SmallStateSet& rhs_mids, const State lhs) {
			for (const State rhs_mid : rhs_mids) {
				for (const SymbolPost& output : rhs_.delta[rhs_mid]) {
					for (const State rhs : output.targets) {
						emit(mid, input, output.symbol, intern({lhs, rhs, false}));
					}
				}
			}
		};
		// Moves of independent sides commute; keep the order that moves the right side alone first, as OpenFst
		//  1.8.3, src/include/fst/compose-filter.h (AltSequenceComposeFilter::FilterArc, the mirror of
		//  SequenceComposeFilter): after the left side moves alone, the right side may not. Without an EPSILON move
		//  of the right side, the flag changes nothing and is dropped, so that the keys merge.
		const auto lhs_moves = [&](State& mid, const Symbol input, const StatePost& outputs) {
			if (has_epsilon(outputs)) {
				for (const State lhs : outputs.back().targets) {
					emit(mid, input, EPSILON, intern({lhs, key.rhs, rhs_epsilon}));
				}
			}
			match_labels(outputs, rhs_post, [&](const SmallStateSet& lhs_targets, const SmallStateSet& rhs_mids) {
				for (const State lhs : lhs_targets) { rhs_rounds(mid, input, rhs_mids, lhs); }
			});
		};
		// A non-final right side with only EPSILON inputs has to move alone at some point, and nothing to its left
		//  can reach it until then; it moves first (alleps2_ of AltSequenceComposeFilter).
		const bool rhs_must_move{rhs_post.size() == 1 && rhs_epsilon && !rhs_.final.contains(key.rhs)};
		if (!rhs_must_move) {
			if constexpr (Image) {
				lhs_moves(epsilon_mid, EPSILON, lhs_.delta[key.lhs]);
			} else {
				for (const SymbolPost& edge : lhs_.delta[key.lhs]) {
					State mid{edge.symbol == EPSILON ? epsilon_mid : Limits::max_state};
					for (const State lhs_mid : edge.targets) { lhs_moves(mid, edge.symbol, lhs_.delta[lhs_mid]); }
					if (edge.symbol == EPSILON) { epsilon_mid = mid; }
				}
			}
		}
		if (!key.lhs_moved_alone && rhs_epsilon) { rhs_rounds(epsilon_mid, EPSILON, rhs_post.back().targets, key.lhs); }
	}

  public:
	Product(const Nft& lhs, const Nft& rhs) : lhs_{lhs}, rhs_{rhs} {}
	Product(const Product&) = delete;
	Product& operator=(const Product&) = delete;

	/// The untrimmed product.
	Nft build() {
		for (const State lhs : lhs_.initial) {
			for (const State rhs : rhs_.initial) { result_.initial.insert(intern({lhs, rhs, false})); }
		}
		while (!work_.empty()) {
			const auto [key, id]{work_.back()};
			work_.pop_back();
			expand(key, id);
		}
		return std::move(result_);
	}
};

// Iterated binary composition loses the alphabets as soon as one operand has none.
bool has_alphabets(const std::span<const Nft> chain) {
	return std::ranges::none_of(chain, [](const Nft& nft) { return nft.alphabets == nullptr; });
}

const utils::OrdVector<Level> lhs_sync{1};
const utils::OrdVector<Level> rhs_sync{0};

} // namespace

Nft detail::compose_pair(const Nft& lhs, const Nft& rhs) {
	Nft result{Product<false>{lhs, rhs}.build()};
	result.alphabets = compose_alphabets(lhs, rhs, lhs_sync, rhs_sync);
	return std::move(result).trim();
}

Nft compose_chain(const std::span<const Nft> chain) {
	validate_chain(chain);
	if (chain.size() == 1) { return Nft{chain.front()}.trim(); }
	Nft result{detail::compose_pair(chain[0], chain[1])};
	for (const Nft& nft : chain.subspan(2)) { result = detail::compose_pair(result, nft); }
	return result;
}

Nft apply_chain(const std::span<const Nft> chain, const Word& input) {
	validate_chain(chain);
	if (std::ranges::find(input, DONT_CARE) != input.end()) {
		throw std::invalid_argument("apply_chain: DONT_CARE is not supported in the input word");
	}
	// The word as a one-tape automaton, which each step replaces by its image through the next operand.
	Nft image{Nft::with_levels(size_t{1}, size_t{1}, {0})};
	State last{0};
	for (const Symbol symbol : input) {
		if (symbol == EPSILON) { continue; }
		const State next{image.add_state()};
		image.delta.add(last, symbol, next);
		last = next;
	}
	image.final.insert(last);
	for (const Nft& nft : chain) { image = Product<true>{image, nft}.build().trim(); }
	if (has_alphabets(chain)) {
		const AlphabetLevels& alphabets{*chain.back().alphabets};
		image.alphabets =
			std::make_shared<AlphabetLevels>(alphabets.at(alphabets.mode() == AlphabetLevels::Mode::Global ? 0U : 1U));
	}
	return image;
}

} // namespace mata::nft
