/** @file
 * @brief String replacement transducers over interval alphabets.
 *
 * The transducers are built directly, without composing marker transducers: an identity over a symbol range is one
 *  @c JumpMode::RepeatSymbol jump between level-zero states, and every other edge keeps its interval on level zero
 *  only where the output is @c EPSILON or a concrete symbol, so no interval is enumerated.
 */

#include <algorithm>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <vector>

#include "mata/applications/strings.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/builder.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/utils/utils.hh"

using namespace mata;
using applications::strings::replace::ReplaceMode;
using nfaintv::Interval;
using nfaintv::IntervalPost;
using nfaintv::IntervalPostBuilder;
using nfaintv::NfaIntv;
using nftintv::NftIntv;

namespace {
void check_alphabet(const std::span<const Interval> alphabet) {
	for (size_t i{0}; i < alphabet.size(); ++i) {
		const Interval interval{alphabet[i]};
		if (interval.lo > interval.hi || interval.hi >= nfaintv::DONT_CARE) {
			throw std::invalid_argument("A replace alphabet holds non-empty intervals without DONT_CARE and EPSILON");
		}
		if (i > 0 && alphabet[i - 1].hi >= interval.lo) {
			throw std::invalid_argument("A replace alphabet holds sorted disjoint intervals");
		}
	}
}

bool alphabet_contains(const std::span<const Interval> alphabet, const Symbol symbol) {
	const auto it{std::ranges::upper_bound(alphabet, symbol, {}, &Interval::lo)};
	return it != alphabet.begin() && std::prev(it)->contains(symbol);
}

/// @p alphabet without the sorted, unique @p symbols.
std::vector<Interval> remove_symbols(const std::span<const Interval> alphabet, const std::span<const Symbol> symbols) {
	std::vector<Interval> result{};
	auto symbol_it{symbols.begin()};
	for (const Interval interval : alphabet) {
		uint64_t lo{interval.lo};
		for (; symbol_it != symbols.end() && *symbol_it <= interval.hi; ++symbol_it) {
			if (*symbol_it < lo) { continue; }
			if (*symbol_it > lo) { result.emplace_back(static_cast<Symbol>(lo), *symbol_it - 1); }
			lo = uint64_t{*symbol_it} + 1;
		}
		if (lo <= interval.hi) { result.emplace_back(static_cast<Symbol>(lo), interval.hi); }
	}
	return result;
}

Interval interval_of(const Interval interval) { return interval; }
Interval interval_of(const IntervalPost::Entry& entry) { return entry.interval(); }

/// Calls @p f with every non-empty intersection of an entry of @p lhs with an entry of @p rhs, both sorted.
template <typename LhsEntry, typename RhsEntry, typename F>
void for_each_overlap(const std::span<const LhsEntry> lhs, const std::span<const RhsEntry> rhs, F&& f) {
	auto rhs_begin{rhs.begin()};
	for (const LhsEntry& lhs_entry : lhs) {
		const Interval lhs_interval{interval_of(lhs_entry)};
		while (rhs_begin != rhs.end() && interval_of(*rhs_begin).hi < lhs_interval.lo) { ++rhs_begin; }
		for (auto rhs_it{rhs_begin}; rhs_it != rhs.end() && interval_of(*rhs_it).lo <= lhs_interval.hi; ++rhs_it) {
			const Interval rhs_interval{interval_of(*rhs_it)};
			f(Interval{std::max(lhs_interval.lo, rhs_interval.lo), std::min(lhs_interval.hi, rhs_interval.hi)},
			  lhs_entry, *rhs_it);
		}
	}
}

/// Two-level transducer under construction, with level-one states shared by edges whose output is @c EPSILON.
class TransducerBuilder {
  public:
	NftIntv nft{NftIntv::with_levels(2)};

	State add_state() { return nft.add_state_with_level(0); }

	/// Reads @p read on level zero (@c EPSILON for none), writes @p output on level one and moves to @p target.
	void transduce(const State source, const Interval read, const Word& output, const State target) {
		nft.delta.add(source, read, output_head(output, target));
	}

	/// A level-one state from which @p output is written and @p target is reached. A one-level edge into it is an
	///  independent choice of any symbol of its interval, as no output copies it.
	State output_head(const Word& output, const State target) {
		if (output.empty()) {
			const auto [it, inserted]{silent_heads_.try_emplace(target)};
			if (inserted) {
				it->second = nft.add_state_with_level(1);
				nft.delta.add(it->second, Interval{EPSILON}, target);
			}
			return it->second;
		}
		const State head{nft.add_state_with_level(1)};
		State state_lvl1{head};
		for (size_t i{0}; i + 1 < output.size(); ++i) {
			const State state_lvl0{nft.add_state_with_level(0)};
			nft.delta.add(state_lvl1, Interval{output[i]}, state_lvl0);
			state_lvl1 = nft.add_state_with_level(1);
			nft.delta.add(state_lvl0, Interval{EPSILON}, state_lvl1);
		}
		nft.delta.add(state_lvl1, Interval{output.back()}, target);
		return head;
	}

	/// Copies every symbol of @p intervals from @p source to @p target by one RepeatSymbol jump per interval.
	void copy(const State source, const std::span<const Interval> intervals, const State target) {
		for (const Interval interval : intervals) { nft.delta.add(source, interval, target); }
	}

  private:
	std::unordered_map<State, State> silent_heads_{};
};

/// The length of the longest prefix of @p literal that is a suffix of `literal[0, i) c`, at most @p i.
size_t border(const Word& literal, const size_t i, const Symbol c) {
	for (size_t k{i}; k > 0; --k) {
		if (literal[k - 1] == c && std::equal(
									   literal.begin(), literal.begin() + static_cast<std::ptrdiff_t>(k - 1),
									   literal.begin() + static_cast<std::ptrdiff_t>(i + 1 - k)
								   )) {
			return k;
		}
	}
	return 0;
}

/// The part of the DFA @p regex reachable over @p alphabet, with no transition leaving a final state, trimmed: the
///  shortest match from a position, as @c ReluctantReplace::reluctant_nfa_with_marker() without its markers.
NfaIntv reluctant_matcher(const NfaIntv& regex, const std::span<const Interval> alphabet) {
	NfaIntv matcher{};
	std::vector<State> renaming(regex.num_of_states(), nfa::Limits::max_state);
	std::vector<State> worklist{};
	const auto get_state = [&](const State state) {
		State& renamed{renaming[state]};
		if (renamed == nfa::Limits::max_state) {
			renamed = matcher.add_state();
			worklist.push_back(state);
		}
		return renamed;
	};
	for (const State initial : regex.initial) { matcher.initial.insert(get_state(initial)); }
	while (!worklist.empty()) {
		const State state{worklist.back()};
		worklist.pop_back();
		const State source{renaming[state]};
		if (regex.final.contains(state)) {
			matcher.final.insert(source);
			continue;
		}
		for_each_overlap(
			regex.delta[state].entries(), alphabet,
			[&](const Interval piece, const IntervalPost::Entry& entry, const Interval&) {
				for (const State target : entry.targets) { matcher.delta.add(source, piece, get_state(target)); }
			}
		);
	}
	return nfaintv::trim(matcher);
}

/**
 * @brief An NFA over @p alphabet and @c EPSILON that accepts each word once, with one @c EPSILON exactly at the
 *  positions where a word of @p regex starts: @c ReluctantReplace::begin_marker_nfa() with @c EPSILON as the marker.
 *
 * A complete DFA of Σ*·reverse(L) reads the reversed word; it ends a match where it is final. Reverting it, with
 *  those states split by an @c EPSILON edge, marks the match starts of the forward word.
 */
NfaIntv begin_marker_nfa(const NfaIntv& regex, const std::vector<Interval>& alphabet) {
	NfaIntv reversed{nfaintv::revert(regex)};
	const State start{reversed.add_state()};
	IntervalPostBuilder post_builder{};
	for (const State initial : reversed.initial) { post_builder.add(reversed.delta[initial]); }
	for (const Interval interval : alphabet) { post_builder.add(interval, start); }
	IntervalPost start_post{post_builder.build()};
	reversed.delta.mutable_post(start) = std::move(start_post);
	if (reversed.initial.intersects_with(reversed.final)) { reversed.final.insert(start); }
	reversed.initial.clear();
	reversed.initial.insert(start);
	NfaIntv marked{nfaintv::determinize(reversed, nullptr, std::nullopt, &alphabet)};

	const size_t num_of_states{marked.num_of_states()};
	utils::SparseSet<State> accepting{};
	for (State state{0}; state < num_of_states; ++state) {
		if (!marked.final.contains(state)) {
			accepting.insert(state);
			continue;
		}
		const State marked_state{marked.add_state()};
		IntervalPost post{std::move(marked.delta.mutable_post(state))};
		marked.delta.mutable_post(state).clear();
		marked.delta.mutable_post(marked_state) = std::move(post);
		marked.delta.add(state, Interval{EPSILON}, marked_state);
		accepting.insert(marked_state);
	}
	marked.final = std::move(accepting);
	return nfaintv::revert(marked);
}
} // namespace

NftIntv mata::applications::strings::replace::create_identity(
	const std::span<const Interval> alphabet, const size_t num_of_levels
) {
	check_alphabet(alphabet);
	if (num_of_levels == 0) { throw std::invalid_argument("NFT must have at least one level"); }
	return nftintv::builder::create_sigma_star_nft(alphabet, num_of_levels);
}

NftIntv mata::applications::strings::replace::create_identity_with_single_symbol_replace(
	const std::span<const Interval> alphabet,
	const Symbol from_symbol,
	const Symbol replacement,
	const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, Word{replacement}, replace_mode);
}

NftIntv mata::applications::strings::replace::create_identity_with_single_symbol_replace(
	const std::span<const Interval> alphabet,
	const Symbol from_symbol,
	const Word& replacement,
	const ReplaceMode replace_mode
) {
	check_alphabet(alphabet);
	if (!alphabet_contains(alphabet, from_symbol)) {
		throw std::runtime_error("Alphabet does not contain symbol being replaced.");
	}
	return replace_reluctant_literal(Word{from_symbol}, replacement, alphabet, replace_mode);
}

NftIntv mata::applications::strings::replace::replace_reluctant_literal(
	const Word& literal,
	const Word& replacement,
	const std::span<const Interval> alphabet,
	const ReplaceMode replace_mode
) {
	check_alphabet(alphabet);
	if (replace_mode != ReplaceMode::All && replace_mode != ReplaceMode::Single) {
		throw std::runtime_error("Unhandled replace mode.");
	}
	if (literal.empty() && replace_mode == ReplaceMode::All) { return create_identity(alphabet); }

	TransducerBuilder builder{};
	NftIntv& nft{builder.nft};
	const size_t literal_size{literal.size()};
	// State i has buffered literal[0, i), the longest literal prefix that ends the input read so far.
	for (size_t i{0}; i < std::max(literal_size, size_t{1}); ++i) { builder.add_state(); }
	nft.initial.insert(0);
	State after_match{0};
	if (replace_mode == ReplaceMode::Single) {
		after_match = builder.add_state();
		nft.final.insert(after_match);
		builder.copy(after_match, alphabet, after_match);
	}
	if (literal.empty()) { // Single: prepend the replacement.
		builder.transduce(0, Interval{EPSILON}, replacement, after_match);
		return nft;
	}
	nft.final.insert(0);

	// Symbols outside the literal never continue a match: they flush the buffer and are copied, as one interval.
	std::vector<Symbol> literal_symbols{};
	for (const Symbol symbol : literal) {
		if (alphabet_contains(alphabet, symbol)) { literal_symbols.push_back(symbol); }
	}
	std::ranges::sort(literal_symbols);
	literal_symbols.erase(std::ranges::unique(literal_symbols).begin(), literal_symbols.end());

	std::vector<Symbol> kept_symbols{};
	for (State i{0}; i < literal_size; ++i) {
		const Word buffer{literal.begin(), literal.begin() + i};
		// Symbols that keep a literal prefix buffered; every other one flushes the buffer and is copied.
		kept_symbols.clear();
		for (const Symbol symbol : literal_symbols) {
			if (symbol == literal[i]) {
				if (i + 1 == literal_size) {
					builder.transduce(i, Interval{symbol}, replacement, after_match);
				} else {
					builder.transduce(i, Interval{symbol}, {}, i + 1);
				}
			} else if (const size_t kept{border(literal, i, symbol)}; kept > 0) {
				builder.transduce(
					i, Interval{symbol}, Word{buffer.begin(), buffer.end() - static_cast<std::ptrdiff_t>(kept - 1)},
					static_cast<State>(kept)
				);
			} else {
				continue;
			}
			kept_symbols.push_back(symbol);
		}
		// The flushed state is final: the input may end with the buffer written out.
		State flushed{i};
		if (i > 0) {
			flushed = builder.add_state();
			nft.final.insert(flushed);
			builder.transduce(i, Interval{EPSILON}, buffer, flushed);
		}
		builder.copy(flushed, remove_symbols(alphabet, kept_symbols), 0);
	}
	// Drops the prefixes past a literal symbol outside the alphabet.
	nft.trim();
	return nft;
}

NftIntv mata::applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol,
	const Symbol replacement,
	const std::span<const Interval> alphabet,
	const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}

NftIntv mata::applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol,
	const Word& replacement,
	const std::span<const Interval> alphabet,
	const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}

NftIntv mata::applications::strings::replace::replace_reluctant_regex(
	NfaIntv aut, const Word& replacement, const std::span<const Interval> alphabet, const ReplaceMode replace_mode
) {
	check_alphabet(alphabet);
	if (replace_mode != ReplaceMode::All && replace_mode != ReplaceMode::Single) {
		throw std::runtime_error("Unhandled replace mode.");
	}
	if (aut.is_lang_empty()) { return create_identity(alphabet); }
	aut = nfaintv::as_dfa(std::move(aut));
	// SMT-LIB: replace_re_all replaces non-empty matches only; replace_re prepends the replacement on an empty match.
	if (replace_mode == ReplaceMode::All) { aut.unify_initial(true).final.erase(*aut.initial.begin()); }
	const NfaIntv matcher{reluctant_matcher(aut, alphabet)};
	if (matcher.initial.empty()) { return create_identity(alphabet); }
	const std::vector<Interval> alphabet_intervals(alphabet.begin(), alphabet.end());
	const NfaIntv marker_nfa{begin_marker_nfa(aut, alphabet_intervals)};

	// The product of the marked input with the reluctant leftmost replacer, built directly instead of composing two
	//  transducers. A phase is a matcher state while replacing, or copying before (and, for Single, after) a match.
	const State matcher_initial{*matcher.initial.begin()};
	const auto num_of_matcher_states{static_cast<State>(matcher.num_of_states())};
	const State copying{num_of_matcher_states};
	const State copying_after_match{num_of_matcher_states + 1};
	const State after_replacement{replace_mode == ReplaceMode::All ? copying : copying_after_match};

	TransducerBuilder builder{};
	NftIntv& nft{builder.nft};
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>> product_states{};
	std::vector<std::pair<std::pair<State, State>, State>> worklist{};
	const auto get_state = [&](const State marker_state, const State phase) {
		const auto [it, inserted]{product_states.try_emplace({marker_state, phase})};
		if (inserted) {
			it->second = builder.add_state();
			worklist.push_back({{marker_state, phase}, it->second});
		}
		return it->second;
	};
	std::unordered_map<State, State> replacement_heads{};
	const auto replacement_head = [&](const State target) {
		const auto [it, inserted]{replacement_heads.try_emplace(target)};
		if (inserted) { it->second = builder.output_head(replacement, target); }
		return it->second;
	};

	for (const State initial : marker_nfa.initial) { nft.initial.insert(get_state(initial, copying)); }
	while (!worklist.empty()) {
		const auto [key, source]{worklist.back()};
		const auto [marker_state, phase]{key};
		worklist.pop_back();
		const IntervalPost& marker_post{marker_nfa.delta[marker_state]};
		if (phase >= copying) {
			if (marker_nfa.final.contains(marker_state)) { nft.final.insert(source); }
			for (const IntervalPost::Entry& entry : marker_post) {
				if (entry.lo == EPSILON) { // A match starts: replace it, or drop the marker after the match.
					const State next_phase{phase == copying ? matcher_initial : copying_after_match};
					for (const State target : entry.targets) {
						builder.transduce(source, Interval{EPSILON}, {}, get_state(target, next_phase));
					}
				} else {
					for (const State target : entry.targets) {
						nft.delta.add(source, entry.interval(), get_state(target, phase));
					}
				}
			}
		} else if (matcher.final.contains(phase)) {
			nft.delta.add(source, Interval{EPSILON}, replacement_head(get_state(marker_state, after_replacement)));
		} else {
			const std::span<const IntervalPost::Entry> marker_entries{marker_post.entries()};
			for (const IntervalPost::Entry& entry : marker_entries) {
				if (entry.lo != EPSILON) { continue; }
				for (const State target : entry.targets) {
					builder.transduce(source, Interval{EPSILON}, {}, get_state(target, phase));
				}
			}
			for_each_overlap(
				marker_entries, matcher.delta[phase].entries(),
				[&](const Interval piece, const IntervalPost::Entry& marker_entry,
					const IntervalPost::Entry& matcher_entry) {
					if (marker_entry.lo == EPSILON) { return; }
					for (const State marker_target : marker_entry.targets) {
						for (const State matcher_target : matcher_entry.targets) {
							builder.transduce(source, piece, {}, get_state(marker_target, matcher_target));
						}
					}
				}
			);
		}
	}
	nft.trim();
	return nft;
}
