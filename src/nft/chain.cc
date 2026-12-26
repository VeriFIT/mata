/** @file
 * @brief Composition and application of chains of two-tape NFTs.
 */

#include <algorithm>
#include <array>
#include <cstdint>
#include <limits>
#include <memory>
#include <optional>
#include <span>
#include <stdexcept>
#include <unordered_set>
#include <utility>
#include <vector>

#include "chain-internal.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nft/chain.hh"
#include "mata/utils/detail/flat-table.hh"
#include "mata/utils/utils.hh"
#include "nft-internal.hh"

namespace mata::nft {
namespace {

/// Checks @p chain and returns it with every jump unwound, read as @c JumpMode::RepeatSymbol like the default of
///  @c compose(). @p unwound holds the copies of the operands when one of them has jumps.
std::span<const Nft> validate_chain(const std::span<const Nft> chain, std::vector<Nft>& unwound) {
	if (chain.empty()) { throw std::invalid_argument("NFT chain: expected at least one operand"); }
	bool has_jumps{false};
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
		has_jumps = has_jumps || internal::unwinding_changes(nft, {});
	}
	if (!has_jumps) { return chain; }
	unwound.reserve(chain.size());
	for (const Nft& nft : chain) {
		unwound.push_back(internal::unwinding_changes(nft, {}) ? nft.unwind_jumps() : nft);
		// Unwinding keeps DONT_CARE, which the product would read as a literal symbol.
		if (internal::unwinding_changes(unwound.back(), {})) {
			throw std::invalid_argument("NFT chain: DONT_CARE is not supported");
		}
	}
	return unwound;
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

// One mix of the packed states: product keys are dense, so they need mixing to spread over the slots. Packing is
//  lossless only for 32-bit states and a 64-bit size_t; otherwise each state is combined on its own.
struct KeyHash {
	size_t operator()(const Key& key) const {
		if constexpr (sizeof(size_t) == sizeof(uint64_t) && sizeof(State) == sizeof(uint32_t)) {
			constexpr uint64_t moved_alone_bit{0x9e'37'79'b9'7f'4a'7c'15ULL};
			return utils::hash_mix(
				((static_cast<uint64_t>(key.lhs) << 32) | key.rhs) ^ (key.lhs_moved_alone ? moved_alone_bit : 0)
			);
		} else {
			return utils::hash_combine(
				utils::hash_combine(utils::hash_combine(utils::HASH_SEED, key.lhs), key.rhs), key.lhs_moved_alone
			);
		}
	}
};

/// A state of the product. Its number in the table is its number in the product.
struct Interned {
	Key key;
	State first_round; ///< The first of the rounds of the state, which are contiguous. Set when the state is expanded.
};

struct KeyOfInterned {
	const Key& operator()(const Interned& interned) const { return interned.key; }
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
 *
 * The pair arcs are collected in flat arrays and trimmed there. Only the useful ones, often a small part, are then
 *  written to a @c Delta, each post once and in its final size.
 */
template <bool Image> class Product {
	/// A transition that writes @c output, to a state of the product.
	struct Arc {
		Symbol output;
		State target;
		auto operator<=>(const Arc&) const = default;
	};
	/// The arcs of one source with the same input, up to the first arc of the next round. They leave a level-1 state of
	///  the result, except in an @p Image, where they leave the source.
	struct Round {
		Symbol input;
		State source;
		State num_of_older_states; ///< States of the product found before the round: places its level-1 state.
		size_t first_arc;
	};

	const Nft& lhs_;
	const Nft& rhs_;
	// Keys in a vector, indexed by their hashes, as OpenFst 1.8.5 keeps the state tuples of ComposeFst
	//  (src/include/fst/bi-table.h, CompactHashBiTable); open addressing also avoids a node allocation per key.
	utils::detail::FlatTable<Interned, KeyOfInterned, KeyHash, uint32_t> states_{};
	std::vector<State> work_{};
	std::vector<Round> rounds_{};
	std::vector<Arc> arcs_{};
	utils::SparseSet<State> initial_{};
	utils::SparseSet<State> final_{};
	size_t max_arcs_{std::numeric_limits<size_t>::max()};
	struct TooManyArcs {};

	State intern(const Key key) {
		const auto [state, fresh]{states_.insert(key, State{0})};
		if (fresh) { work_.push_back(state); }
		return state;
	}

	void expand(const State source) {
		const Key key{states_[source].key};
		if (lhs_.final.contains(key.lhs) && rhs_.final.contains(key.rhs)) { final_.insert(source); }
		const StatePost& rhs_post{rhs_.delta[key.rhs]};
		const bool rhs_epsilon{has_epsilon(rhs_post)};
		const size_t first_round{rounds_.size()};
		states_[source].first_round = static_cast<State>(first_round);
		// Inputs come in order and EPSILON is the last one, so the arcs of an input are contiguous.
		const auto emit = [&](const Symbol input, const Symbol output, const State target) {
			if (arcs_.size() == max_arcs_) { throw TooManyArcs{}; }
			if (rounds_.size() == first_round || rounds_.back().input != input) {
				// Every round but those of an Image becomes a state, next to the states of the keys.
				if (rounds_.size() >= Limits::max_state - states_.size()) {
					throw std::length_error("NFT chain: too many states");
				}
				rounds_.push_back(
					{.input = input,
					 .source = source,
					 .num_of_older_states = static_cast<State>(states_.size()),
					 .first_arc = arcs_.size()}
				);
			}
			arcs_.push_back({.output = output, .target = target});
		};
		const auto rhs_rounds = [&](const Symbol input, const SmallStateSet& rhs_mids, const State lhs) {
			for (const State rhs_mid : rhs_mids) {
				for (const SymbolPost& output : rhs_.delta[rhs_mid]) {
					for (const State rhs : output.targets) { emit(input, output.symbol, intern({lhs, rhs, false})); }
				}
			}
		};
		// Moves of independent sides commute; keep the order that moves the right side alone first, as OpenFst
		//  1.8.3, src/include/fst/compose-filter.h (AltSequenceComposeFilter::FilterArc, the mirror of
		//  SequenceComposeFilter): after the left side moves alone, the right side may not. Without an EPSILON move
		//  of the right side, the flag changes nothing and is dropped, so that the keys merge.
		const auto lhs_moves = [&](const Symbol input, const StatePost& outputs) {
			if (has_epsilon(outputs)) {
				for (const State lhs : outputs.back().targets) {
					emit(input, EPSILON, intern({lhs, key.rhs, rhs_epsilon}));
				}
			}
			match_labels(outputs, rhs_post, [&](const SmallStateSet& lhs_targets, const SmallStateSet& rhs_mids) {
				for (const State lhs : lhs_targets) { rhs_rounds(input, rhs_mids, lhs); }
			});
		};
		// A non-final right side with only EPSILON inputs has to move alone at some point, and nothing to its left
		//  can reach it until then; it moves first (alleps2_ of AltSequenceComposeFilter).
		const bool rhs_must_move{rhs_post.size() == 1 && rhs_epsilon && !rhs_.final.contains(key.rhs)};
		if (!rhs_must_move) {
			if constexpr (Image) {
				lhs_moves(EPSILON, lhs_.delta[key.lhs]);
			} else {
				for (const SymbolPost& edge : lhs_.delta[key.lhs]) {
					for (const State lhs_mid : edge.targets) { lhs_moves(edge.symbol, lhs_.delta[lhs_mid]); }
				}
			}
		}
		if (!key.lhs_moved_alone && rhs_epsilon) { rhs_rounds(EPSILON, rhs_post.back().targets, key.lhs); }
	}

	void run() {
		for (const State lhs : lhs_.initial) {
			for (const State rhs : rhs_.initial) { initial_.insert(intern({lhs, rhs, false})); }
		}
		while (!work_.empty()) {
			const State state{work_.back()};
			work_.pop_back();
			expand(state);
		}
	}

	std::span<const Arc> arcs_of(const size_t round) const {
		return std::span{arcs_}.subspan(
			rounds_[round].first_arc, rounds_[round + 1].first_arc - rounds_[round].first_arc
		);
	}

	/// The states that reach a final one. Every state is reachable.
	BoolVector find_useful_states() const {
		mata::internal::PredecessorIndex<State> index{};
		index.offsets.resize(states_.size() + 1);
		for (const Arc& arc : arcs_) { ++index.offsets[arc.target + 1]; }
		index.sources.resize(mata::internal::prepare_cursors(index.offsets));
		for (size_t round{0}; round + 1 < rounds_.size(); ++round) {
			for (const Arc& arc : arcs_of(round)) {
				index.sources[index.offsets[arc.target + 1]++] = rounds_[round].source;
			}
		}
		return mata::internal::backward_reachable(index, final_);
	}

	/// The trimmed result. States keep the order in which the product found them, level-1 states included.
	Nft finish() {
		if (final_.empty()) { return Nft::with_levels(size_t{Image ? 1U : 2U}); }
		// The end of the last round, and a source that ends the rounds of every state.
		rounds_.push_back(
			{.input = EPSILON, .source = Limits::max_state, .num_of_older_states = 0, .first_arc = arcs_.size()}
		);
		const size_t num_of_states{states_.size()};
		const size_t num_of_rounds{rounds_.size() - 1};
		// States found after the last round was added are not in its check.
		if (!Image && num_of_rounds > Limits::max_state - num_of_states) {
			throw std::length_error("NFT chain: too many states");
		}
		const BoolVector useful{find_useful_states()};
		const auto is_round_useful = [&](const size_t round) {
			return std::ranges::any_of(arcs_of(round), [&](const Arc& arc) { return useful[arc.target] != 0; });
		};

		// Number the useful states and rounds.
		std::vector<State> state_names(num_of_states, Limits::max_state);
		std::vector<State> round_names(Image ? 0 : num_of_rounds, Limits::max_state);
		State num_of_names{0};
		for (size_t state{0}, round{0}; state <= num_of_states; ++state) {
			if constexpr (!Image) {
				for (; round < num_of_rounds && rounds_[round].num_of_older_states == state; ++round) {
					if (is_round_useful(round)) { round_names[round] = num_of_names++; }
				}
			}
			if (state < num_of_states && useful[state]) { state_names[state] = num_of_names++; }
		}

		Levels levels{size_t{Image ? 1U : 2U}, num_of_names, Level{0}};
		DeltaBuilder builder{num_of_names};
		std::vector<Arc> post{};
		const auto build_post_of_round = [&](const size_t round) {
			post.clear();
			for (const Arc& arc : arcs_of(round)) {
				if (useful[arc.target]) { post.push_back({.output = arc.output, .target = state_names[arc.target]}); }
			}
			if (post.size() > 1) {
				std::ranges::sort(post);
				const auto duplicates{std::ranges::unique(post)};
				post.erase(duplicates.begin(), duplicates.end());
			}
			size_t num_of_outputs{0};
			for (size_t arc{0}; arc < post.size(); ++arc) {
				num_of_outputs += arc == 0 || post[arc].output != post[arc - 1].output;
			}
			builder.reserve_keys(num_of_outputs);
			for (size_t arc{0}; arc < post.size();) {
				const Symbol output{post[arc].output};
				builder.begin_key(output);
				for (; arc < post.size() && post[arc].output == output; ++arc) {
					builder.push_sorted_target(post[arc].target);
				}
				builder.finish_key();
			}
		};
		for (size_t state{0}, round{0}; state <= num_of_states; ++state) {
			if constexpr (!Image) {
				for (; round < num_of_rounds && rounds_[round].num_of_older_states == state; ++round) {
					if (round_names[round] == Limits::max_state) { continue; }
					levels[round_names[round]] = 1;
					builder.begin_state(round_names[round]);
					build_post_of_round(round);
					builder.finish_state();
				}
			}
			if (state == num_of_states || !useful[state]) { continue; }
			builder.begin_state(state_names[state]);
			const size_t first_round{states_[state].first_round};
			if constexpr (Image) {
				if (rounds_[first_round].source == state) { build_post_of_round(first_round); }
			} else {
				size_t end_round{first_round};
				size_t num_of_inputs{0};
				for (; rounds_[end_round].source == state; ++end_round) {
					num_of_inputs += round_names[end_round] != Limits::max_state;
				}
				builder.reserve_keys(num_of_inputs);
				for (size_t own_round{first_round}; own_round < end_round; ++own_round) {
					if (round_names[own_round] == Limits::max_state) { continue; }
					builder.begin_key(rounds_[own_round].input);
					builder.push_sorted_target(round_names[own_round]);
					builder.finish_key();
				}
			}
			builder.finish_state();
		}

		const auto rename = [&](utils::SparseSet<State>& states) {
			states.filter([&](const State state) { return useful[state] != 0; });
			utils::SparseSet<State> renamed{};
			for (const State state : states) { renamed.insert(state_names[state]); }
			return renamed;
		};
		return Nft::with_levels(std::move(levels), builder.finish(), rename(initial_), rename(final_));
	}

  public:
	Product(const Nft& lhs, const Nft& rhs) : lhs_{lhs}, rhs_{rhs} {}
	Product(const Product&) = delete;
	Product& operator=(const Product&) = delete;

	/// The trimmed product.
	Nft build() {
		run();
		return finish();
	}

	/// The trimmed product if it has at most @p max_arcs pair arcs before trimming.
	std::optional<Nft> build_within(const size_t max_arcs) {
		max_arcs_ = max_arcs;
		try {
			run();
		} catch (const TooManyArcs&) { return std::nullopt; }
		return finish();
	}
};

/// The work a @c LazyEmptiness may do before it throws std::runtime_error.
struct SearchBudget {
	size_t tuples{10'000};
	/// Pair arcs taken in all: one move propagates through every operand, so a few tuples can already branch into
	///  exponentially many combinations (bakery and take-away sequences of autosat-liveness and lstar-psynth-games).
	size_t steps{4'000'000};
};

/**
 * Emptiness of the composition of a chain of operands, decided by a depth-first search over tuples of
 *  level-0 states that stops at the first tuple where every component is final. As the delayed composition of OpenFst
 *  1.8.5 (src/include/fst/compose.h, ComposeFst) expands a state only when it is asked for, no tuple beyond that point
 *  is built, and no intermediate relation is.
 *
 * A move starts with a pair arc of one operand that reads nothing from its left neighbour (any input for the first
 *  operand, EPSILON for the others). Each non-EPSILON output is then read by a pair arc of the next operand, until an
 *  output is EPSILON or leaves the last operand.
 *
 * Useless states only prolong the search, they never change its answer. Most searches end in less time than it takes to
 *  find the useful states, so the search looks for them only once it takes long, and skips the others from then on.
 */
class LazyEmptiness {
	SearchBudget budget_;
	static constexpr size_t bitmap_cap{64 * 1'024 * 8};
	/// Searches that end within this many tuples compare them directly instead of indexing them.
	static constexpr size_t linear_tuples{8};
	size_t steps_{0};
	/// Once the search takes more steps, it finds the useful states if it has not yet, and otherwise gives up.
	size_t step_limit_{0};
	bool pruned_{false};
	/// Tuples with useless states found before the search was pruned: they do not count towards the budget.
	size_t num_of_useless_tuples_{0};
	std::vector<const Nft*> chain_{};
	/// The useful states of each operand. Empty before the search is pruned, and if every operand is trim.
	std::vector<BoolVector> useful_{};
	size_t length_;
	/// The tuples found so far, @c length_ states each, numbered by their order.
	std::vector<State> tuples_{};
	struct TupleEntry {
		const LazyEmptiness* owner;
		size_t offset;

		TupleEntry(const std::span<const State> states, LazyEmptiness& search)
			: owner{&search},
			  offset{search.tuples_.size()} {
			search.tuples_.insert(search.tuples_.end(), states.begin(), states.end());
		}
	};
	struct TupleKey {
		std::span<const State> operator()(const TupleEntry& entry) const {
			return std::span{entry.owner->tuples_}.subspan(entry.offset, entry.owner->length_);
		}
	};
	struct TupleHash {
		size_t operator()(const std::span<const State> states) const {
			size_t hash{0};
			for (const State state : states) { hash = utils::hash_combine(hash, state); }
			return hash;
		}
	};
	struct TupleEqual {
		bool operator()(const std::span<const State> lhs, const std::span<const State> rhs) const {
			return std::ranges::equal(lhs, rhs);
		}
	};
	utils::detail::FlatTable<TupleEntry, TupleKey, TupleHash, uint32_t, TupleEqual> ids_{};
	std::vector<size_t> work_{};
	std::vector<State> current_{};
	std::vector<size_t> radices_{};
	/// The number of each useful state among the useful states of its operand, as trimming renames them. Only for the
	///  operands with useless states, in a bitmap allocated after the search was pruned.
	std::vector<std::vector<State>> ranks_{};
	/// Tuples the bitmap can index, or 0 when it cannot index them all.
	size_t bitmap_domain_{0};
	std::vector<bool> visited_{};

	/// @p num_of_states holds the number of states of each operand the bitmap has to tell apart.
	void initialize_bitmap(const std::span<const size_t> num_of_states) {
		bitmap_domain_ = 0;
		size_t domain{1};
		for (const size_t states : num_of_states) {
			if (states == 0 || domain > bitmap_cap / states) { return; }
			domain *= states;
		}
		if (domain < 64) { return; }
		radices_.assign(num_of_states.begin(), num_of_states.end());
		bitmap_domain_ = domain;
	}

	/// Skip the useless states from now on. The tuples found so far may have some.
	[[gnu::noinline]] void prune() {
		pruned_ = true;
		step_limit_ = budget_.steps;
		std::vector<BoolVector> useful{};
		useful.reserve(length_);
		std::vector<size_t> num_of_useful{};
		num_of_useful.reserve(length_);
		bool trim{true};
		for (const Nft* const nft : chain_) {
			const BoolVector& states{useful.emplace_back(nft->get_useful_states())};
			const auto count{std::ranges::count_if(states, [](const uint8_t is_useful) { return is_useful != 0; })};
			num_of_useful.push_back(static_cast<size_t>(count));
			trim = trim && num_of_useful.back() == states.size();
		}
		if (trim) { return; }
		useful_ = std::move(useful);
		for (size_t number{0}, found{tuples_.size() / length_}; number < found; ++number) {
			num_of_useless_tuples_ += !are_useful(tuple(number));
		}
		if (!visited_.empty()) { return; } // The bitmap in use tells all states apart.
		initialize_bitmap(num_of_useful);
		if (bitmap_domain_ == 0) { return; }
		ranks_.resize(length_);
		for (size_t index{0}; index < length_; ++index) {
			const BoolVector& states{useful_[index]};
			if (num_of_useful[index] == states.size()) { continue; }
			std::vector<State>& ranks{ranks_[index]};
			ranks.resize(states.size());
			for (State state{0}, rank{0}; state < states.size(); ++state) {
				ranks[state] = rank;
				rank += states[state] != 0;
			}
		}
	}

	size_t compact_key(const std::span<const State> states) const {
		size_t key{0};
		for (size_t i{0}; i < length_; ++i) {
			key = key * radices_[i] + (ranks_.empty() || ranks_[i].empty() ? states[i] : ranks_[i][states[i]]);
		}
		return key;
	}

	bool is_useful(const size_t index, const State state) const {
		return useful_.empty() || useful_[index][state] != 0;
	}

	bool are_useful(const std::span<const State> states) const {
		if (useful_.empty()) { return true; }
		for (size_t index{0}; index < length_; ++index) {
			if (useful_[index][states[index]] == 0) { return false; }
		}
		return true;
	}

	/// Zero the bitmap only once it costs at most 64 B per tuple found: most searches end after a few tuples.
	bool bitmap_pays_off(const size_t num_of_tuples) const {
		return bitmap_domain_ != 0 && 512 * num_of_tuples >= bitmap_domain_;
	}

	[[gnu::noinline]] void switch_to_bitmap() {
		visited_.resize(bitmap_domain_);
		for (size_t number{0}, found{tuples_.size() / length_}; number < found; ++number) {
			// Useless states have no rank of their own.
			if (are_useful(tuple(number))) { visited_[compact_key(tuple(number))] = true; }
		}
		ids_ = {};
	}

	/// Index the tuples found by the linear search; re-adding them in order keeps their numbers.
	[[gnu::noinline]] void switch_to_table() {
		const std::vector<State> found{std::exchange(tuples_, {})};
		for (size_t offset{0}; offset < found.size(); offset += length_) {
			ids_.insert(std::span<const State>{found}.subspan(offset, length_), *this);
		}
	}

	bool claim_compact_tuple() {
		const size_t key{compact_key(current_)};
		if (visited_[key]) { return false; }
		visited_[key] = true;
		return true;
	}

	std::span<const State> tuple(const size_t number) const {
		return std::span{tuples_}.subspan(number * length_, length_);
	}

	/// Record @c current_ unless it has useless states; whether every component is final.
	bool visit() {
		// The move during which the search was pruned may have started in useless states.
		if (!are_useful(current_)) { return false; }
		size_t number;
		if (!visited_.empty()) {
			if (!claim_compact_tuple()) { return false; }
			number = tuples_.size() / length_;
			tuples_.insert(tuples_.end(), current_.begin(), current_.end());
		} else if (ids_.size() != 0) {
			const auto [id, fresh]{ids_.insert(std::span<const State>{current_}, *this)};
			if (!fresh) { return false; }
			number = id;
			if (bitmap_pays_off(ids_.size())) { switch_to_bitmap(); }
		} else {
			number = tuples_.size() / length_;
			for (size_t found{0}; found < number; ++found) {
				if (std::ranges::equal(tuple(found), current_)) { return false; }
			}
			tuples_.insert(tuples_.end(), current_.begin(), current_.end());
			if (number + 1 == linear_tuples) {
				if (bitmap_pays_off(linear_tuples)) {
					switch_to_bitmap();
				} else {
					switch_to_table();
				}
			}
		}
		work_.push_back(number);
		bool accepting{true};
		for (size_t index{0}; index < length_ && accepting; ++index) {
			accepting = chain_[index]->final.contains(current_[index]);
		}
		if (accepting) { return true; }
		// A large product of a dead chain can have few useful states; a Kleenex sequence or an autosat-liveness
		//  operand exhausts the search, and one move can already find many tuples. Do not duplicate that search: let
		//  the pairwise fold finish it.
		const auto exceeds_budget = [&] { return number + 1 - num_of_useless_tuples_ > budget_.tuples; };
		// Large operands reach this budget before the step limit.
		if (exceeds_budget() && !pruned_) { prune(); }
		if (exceeds_budget()) { throw std::runtime_error("lazy chain search exceeded its budget"); }
		return false;
	}

	void count_step() {
		if (++steps_ <= step_limit_) { return; }
		if (pruned_ || steps_ > budget_.steps) { throw std::runtime_error("lazy chain search exceeded its budget"); }
		prune();
	}

	/// Let operand @p index read @p symbol, written by its left neighbour, and pass its output on.
	bool pass(const size_t index, const Symbol symbol) {
		if (index == length_ || symbol == EPSILON) { return visit(); }
		const StatePost& post{chain_[index]->delta[current_[index]]};
		const auto found{post.find(symbol)};
		return found != post.end() && take(index, *found);
	}

	/// Take the pair arcs of operand @p index whose input is @p edge, each passing its output on.
	bool take(const size_t index, const SymbolPost& edge) {
		const Nft& operand{*chain_[index]};
		const State source{current_[index]};
		for (const State mid : edge.targets) {
			if (!is_useful(index, mid)) { continue; }
			for (const SymbolPost& output : operand.delta[mid]) {
				for (const State target : output.targets) {
					if (!is_useful(index, target)) { continue; }
					count_step();
					current_[index] = target;
					if (pass(index + 1, output.symbol)) { return true; }
				}
			}
		}
		current_[index] = source;
		return false;
	}

	/// The operand from which on moves have to start. One that is not final and reads only EPSILON has to move alone at
	///  some point, and nothing to its left can reach it until then, so the moves of its left side can wait; as
	///  @c rhs_must_move in @c Product::expand().
	size_t first_to_move() const {
		for (size_t index{length_ - 1}; index > 0; --index) {
			const StatePost& post{chain_[index]->delta[current_[index]]};
			if (post.size() == 1 && has_epsilon(post) && !chain_[index]->final.contains(current_[index])) {
				return index;
			}
		}
		return 0;
	}

	bool expand(const size_t number) {
		const std::span<const State> source{tuple(number)};
		current_.assign(source.begin(), source.end());
		const size_t first{first_to_move()};
		if (first == 0) {
			for (const SymbolPost& edge : chain_[0]->delta[current_[0]]) {
				if (take(0, edge)) { return true; }
			}
		}
		for (size_t index{std::max(first, size_t{1})}; index < length_; ++index) {
			const StatePost& post{chain_[index]->delta[current_[index]]};
			if (has_epsilon(post) && take(index, post.back())) { return true; }
		}
		return false;
	}

	/// Visit every combination of initial states, varying the components from @p index on.
	bool visit_initial(const size_t index) {
		if (index == length_) { return visit(); }
		for (const State state : chain_[index]->initial) {
			if (!is_useful(index, state)) { continue; }
			count_step();
			current_[index] = state;
			if (visit_initial(index + 1)) { return true; }
		}
		return false;
	}

  public:
	LazyEmptiness(const std::span<const Nft* const> chain, const SearchBudget budget)
		: budget_{budget},
		  chain_(chain.begin(), chain.end()),
		  length_{chain.size()},
		  current_(chain.size()) {
		std::vector<size_t> num_of_states{};
		num_of_states.reserve(length_);
		size_t all_states{0};
		for (const Nft* const nft : chain) {
			num_of_states.push_back(nft->num_of_states());
			all_states += num_of_states.back();
		}
		step_limit_ = std::min(budget.steps, 1'024 + all_states / 16);
		initialize_bitmap(num_of_states);
	}
	LazyEmptiness(const LazyEmptiness&) = delete;
	LazyEmptiness& operator=(const LazyEmptiness&) = delete;

	bool is_empty() {
		if (visit_initial(0)) { return false; }
		while (!work_.empty()) {
			const size_t number{work_.back()};
			work_.pop_back();
			if (are_useful(tuple(number)) && expand(number)) { return false; }
		}
		return true;
	}
};

// Iterated binary composition loses the alphabets as soon as one operand has none.
bool has_alphabets(const std::span<const Nft> chain) {
	return std::ranges::none_of(chain, [](const Nft& nft) { return nft.alphabets == nullptr; });
}

const utils::OrdVector<Level> lhs_sync{1};
const utils::OrdVector<Level> rhs_sync{0};

/// The minimal automaton of @p nft if its subset construction stays within @p budget macrostates.
/// foma 80b8d657, constructions.c (fsm_compose()) minimizes both operands by fsm_minimize(); this is its bounded form.
std::optional<Nft> minimize_within(const Nft& nft, const size_t budget, bool* const budget_exceeded) {
	if (budget_exceeded) { *budget_exceeded = false; }
	// Operands of a chain have no jumps or DONT_CARE, so the flat automaton reads the relation as it is.
	nfa::Nfa flat{nft.to_nfa_copy()};
	flat.trim();
	if (flat.num_of_states() == 0) { return std::nullopt; }
	if (!flat.is_deterministic()) {
		size_t discovered{0};
		flat = nfa::determinize(flat, nullptr, [&](const nfa::Nfa&, State, const StateSet&) {
			return ++discovered <= budget;
		});
		if (discovered > budget) {
			if (budget_exceeded) { *budget_exceeded = true; }
			return std::nullopt;
		}
		flat.trim();
	}
	Nft result{internal::from_flat_by_distance(nfa::algorithms::minimize_hopcroft(flat), 2)};
	result.alphabets = nft.alphabets;
	return result;
}

/// Which operands and intermediates to minimize, decided from their sizes. Once a minimization is useful, larger
/// intermediates get a try; after a failure, retry only when the intermediate quadrupled. These caps bound unsuccessful
/// attempts; the keep threshold avoids replacing a large operand when that only makes the composition larger.
class Shrinker {
	static constexpr size_t operand_cap{10'000};
	static constexpr size_t small_cap{10'000};
	static constexpr size_t large_cap{100'000};
	bool retry_{false};
	size_t failed_size_{0};
	bool operand_budget_failed_{false};

  public:
	std::optional<Nft> shrink(const Nft& nft, const ChainMinimization mode, const bool operand) {
		switch (mode) {
			case ChainMinimization::None:
				return std::nullopt;
			case ChainMinimization::Always:
				return minimize(nft);
			case ChainMinimization::Auto:
				break;
		}
		const size_t size{nft.num_of_states()};
		if (operand ? size > operand_cap : size > (retry_ ? large_cap : small_cap)) { return std::nullopt; }
		if (!operand && size < 4 * failed_size_) { return std::nullopt; }
		// A failed 4x operand construction makes another 4x attempt on its sibling a poor bet. Intermediates keep the
		// full budget: their successful deep constructions are what keeps long sequences small.
		const size_t budget{operand && operand_budget_failed_ ? size : 4 * size};
		bool budget_exceeded{false};
		std::optional<Nft> minimized{minimize_within(nft, budget, &budget_exceeded)};
		operand_budget_failed_ = operand_budget_failed_ || (operand && budget_exceeded);
		if (minimized && minimized->num_of_states() < size) { retry_ = true; }
		if (minimized && 4 * minimized->num_of_states() < 3 * size) { return minimized; }
		if (!operand) { failed_size_ = size; }
		return std::nullopt;
	}
};

/// The composition of @p lhs and @p rhs, unless its product outgrows them: has more pair arcs than both together
///  have transitions.
std::optional<Nft> compose_pair_within(const Nft& lhs, const Nft& rhs) {
	std::optional<Nft> result{
		Product<false>{lhs, rhs}.build_within(lhs.delta.num_of_transitions() + rhs.delta.num_of_transitions())
	};
	if (!result) { return std::nullopt; }
	result->alphabets = compose_alphabets(lhs, rhs, lhs_sync, rhs_sync);
	return result;
}

/// Emptiness of the composition of @p chain, which is too large for the search of whole tuples: composes all operands
///  but the last and searches the last composition instead of building it. Both operands are minimized first only when
///  they are nondeterministic operands of @p chain, as in @c compose_chain(). Otherwise a search as long as the
///  operands usually decides sooner than a minimization, above all of the composed prefix.
bool is_folded_chain_empty(const std::span<const Nft> chain) {
	if (chain.size() == 1) { return chain.front().is_lang_empty(); }
	constexpr size_t unlimited{std::numeric_limits<size_t>::max()};
	const Nft& rhs{chain.back()};
	std::optional<Nft> prefix{};
	if (chain.size() > 2) { prefix = compose_chain(chain.first(chain.size() - 1)); }
	const Nft& lhs{prefix ? *prefix : chain.front()};
	if (prefix || lhs.is_deterministic() || rhs.is_deterministic()) {
		try {
			return LazyEmptiness{
				std::array{&lhs, &rhs},
				{.tuples = unlimited, .steps = lhs.delta.num_of_transitions() + rhs.delta.num_of_transitions()}
			}.is_empty();
		} catch (const std::runtime_error&) {} // Search the minimized operands.
	}
	Shrinker shrinker;
	const std::optional<Nft> small_lhs{shrinker.shrink(lhs, ChainMinimization::Auto, !prefix)};
	const std::optional<Nft> small_rhs{shrinker.shrink(rhs, ChainMinimization::Auto, true)};
	return LazyEmptiness{
		std::array{small_lhs ? &*small_lhs : &lhs, small_rhs ? &*small_rhs : &rhs},
		{.tuples = unlimited, .steps = unlimited}
	}.is_empty();
}

} // namespace

Nft detail::compose_pair(const Nft& lhs, const Nft& rhs) {
	Nft result{Product<false>{lhs, rhs}.build()};
	result.alphabets = compose_alphabets(lhs, rhs, lhs_sync, rhs_sync);
	return result;
}

Nft compose_chain(const std::span<const Nft> chain) { return compose_chain(chain, ChainMinimization::Auto); }

bool is_compose_chain_lang_empty(const std::span<const Nft> chain) {
	std::vector<Nft> unwound{};
	const std::span<const Nft> operands{validate_chain(chain, unwound)};
	std::vector<const Nft*> pointers{};
	pointers.reserve(operands.size());
	for (const Nft& nft : operands) { pointers.push_back(&nft); }
	try {
		return LazyEmptiness{pointers, SearchBudget{}}.is_empty();
	} catch (const std::runtime_error&) { return is_folded_chain_empty(operands); }
}

Nft compose_chain(const std::span<const Nft> chain, const ChainMinimization minimization) {
	std::vector<Nft> unwound{};
	const std::span<const Nft> operands{validate_chain(chain, unwound)};
	if (operands.size() == 1) { return Nft{operands.front()}.trim(); }
	Shrinker shrinker;
	// Composes @p lhs, an operand if @p lhs_operand, else the intermediate result, with the operand @p rhs.
	const auto step = [&](const Nft& lhs, const Nft& rhs, const bool lhs_operand) {
		// A minimal operand only pays off when the product multiplies the branches of the operands, which is likely
		//  when both are nondeterministic. Otherwise, compose them as they are first and give up once that outgrows
		//  them; minimizing the many small operands that compose quickly would cost several times their composition.
		if (minimization == ChainMinimization::Auto && (lhs.is_deterministic() || rhs.is_deterministic())) {
			if (std::optional<Nft> result{compose_pair_within(lhs, rhs)}) { return std::move(*result); }
		}
		const std::optional<Nft> small_lhs{lhs_operand ? shrinker.shrink(lhs, minimization, true) : std::nullopt};
		const std::optional<Nft> small_rhs{shrinker.shrink(rhs, minimization, true)};
		return detail::compose_pair(small_lhs ? *small_lhs : lhs, small_rhs ? *small_rhs : rhs);
	};
	Nft result{step(operands[0], operands[1], true)};
	for (const Nft& nft : operands.subspan(2)) {
		if (std::optional<Nft> smaller{shrinker.shrink(result, minimization, false)}) { result = std::move(*smaller); }
		result = step(result, nft, false);
	}
	return result;
}

Nft apply_chain(const std::span<const Nft> chain, const Word& input) {
	std::vector<Nft> unwound{};
	const std::span<const Nft> operands{validate_chain(chain, unwound)};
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
	for (const Nft& nft : operands) { image = Product<true>{image, nft}.build(); }
	if (has_alphabets(operands)) {
		const AlphabetLevels& alphabets{*operands.back().alphabets};
		image.alphabets =
			std::make_shared<AlphabetLevels>(alphabets.at(alphabets.mode() == AlphabetLevels::Mode::Global ? 0U : 1U));
	}
	return image;
}

} // namespace mata::nft
