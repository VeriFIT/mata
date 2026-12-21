/** @file
 * @brief Subset construction over the jumps of an NFT, without unwinding them.
 */

#include "jump-subsets.hh"

#include <algorithm>
#include <bit>

using namespace mata::nft;
using mata::utils::OrdVector;

namespace {

/// The level of @p state, also of a state past the level vector.
Level level_of(const Nft& nft, const State state) {
	return state < nft.levels.size() ? nft.levels[state] : DEFAULT_LEVEL;
}

/// @p targets, sorted and without duplicates, as a set.
StateSet to_set(std::vector<State>&& targets) {
	std::ranges::sort(targets);
	targets.erase(std::ranges::unique(targets).begin(), targets.end());
	return StateSet{mata::utils::sorted_unique, std::move(targets)};
}

/// Below this many targets, sorting them beats a bitmap; letter moves need twice as many.
constexpr size_t MIN_DENSE_TARGETS{32};
/// A bitmap may span at most this many words per target it deduplicates.
constexpr size_t MAX_WORDS_PER_TARGET{2};
constexpr size_t WORD_BITS{64};

} // namespace

bool internal::JumpSubsets::applies(const Nft& nft, const OrdVector<Symbol>& symbols) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	if (num_of_levels == 0) { return false; }
	const size_t num_of_states{nft.num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		if (level_of(nft, state) >= num_of_levels) { return false; }
	}
	if (std::ranges::any_of(nft.initial, [&](const State state) { return level_of(nft, state) != 0; }) ||
		std::ranges::any_of(nft.final, [&](const State state) { return level_of(nft, state) != 0; })) {
		return false;
	}
	// Without a jump or a DONT_CARE to spell out, the unwinding changes nothing.
	const bool wildcard{symbols != OrdVector<Symbol>{DONT_CARE}};
	bool unwinds{false};
	const size_t num_of_delta_states{nft.delta.num_of_states()};
	for (State source{0}; source < num_of_delta_states; ++source) {
		const Level source_level{level_of(nft, source)};
		for (const SymbolPost& symbol_post : nft.delta[source]) {
			unwinds = unwinds || (wildcard && symbol_post.symbol == DONT_CARE);
			for (const State target : symbol_post.targets) {
				const Level target_level{level_of(nft, target)};
				if (target_level != 0 && target_level <= source_level) { return false; }
				unwinds = unwinds || (target_level == 0 ? num_of_levels : target_level) > source_level + 1;
			}
		}
	}
	return unwinds;
}

internal::JumpSubsets::JumpSubsets(const Nft& nft, const OrdVector<Symbol>& symbols)
	: nft_{nft},
	  symbols_{symbols},
	  num_of_levels_{static_cast<Level>(nft.levels.num_of_levels)},
	  wildcard_{symbols != OrdVector<Symbol>{DONT_CARE}},
	  num_of_original_states_{nft.num_of_states()} {
	levels_.reserve(num_of_original_states_);
	for (State state{0}; state < num_of_original_states_; ++state) { levels_.push_back(level_of(nft, state)); }

	// The cursors, sorted, so that a jump finds its own by a binary search.
	const size_t num_of_delta_states{nft.delta.num_of_states()};
	for (State source{0}; source < num_of_delta_states; ++source) {
		for (const SymbolPost& symbol_post : nft.delta[source]) {
			for (const State target : symbol_post.targets) {
				if (reached_level(target) > levels_[source] + 1) { cursors_.emplace_back(target, symbol_post.symbol); }
			}
		}
	}
	std::ranges::sort(cursors_);
	cursors_.erase(std::ranges::unique(cursors_).begin(), cursors_.end());

	move_offsets_.reserve(num_of_original_states_ + 1);
	move_offsets_.push_back(0);
	for (State source{0}; source < num_of_original_states_; ++source) {
		if (source < num_of_delta_states) {
			for (const SymbolPost& symbol_post : nft.delta[source]) {
				for (const State target : symbol_post.targets) {
					if (reached_level(target) == levels_[source] + 1) {
						moves_.emplace_back(symbol_post.symbol, target);
					} else {
						const auto cursor{std::ranges::lower_bound(cursors_, Cursor{target, symbol_post.symbol})};
						moves_.emplace_back(
							symbol_post.symbol,
							static_cast<State>(num_of_original_states_ + static_cast<size_t>(cursor - cursors_.begin()))
						);
					}
				}
			}
		}
		move_offsets_.push_back(moves_.size());
	}
}

bool internal::JumpSubsets::has_final(const StateSet& places) const {
	return std::ranges::any_of(places, [&](const State place) {
		return !is_cursor(place) && nft_.final.contains(place);
	});
}

Level internal::JumpSubsets::next_event_level(const StateSet& places, const Level level) const {
	Level event_level{num_of_levels_};
	for (const State place : places) {
		if (!is_cursor(place)) { return level + 1; }
		event_level = std::min(event_level, reached_level(cursors_[place - num_of_original_states_].first));
	}
	return event_level;
}

void internal::JumpSubsets::deduplicate_many_wildcard_targets() {
	const auto [min, max]{std::ranges::minmax_element(wildcard_targets_)};
	const size_t first_word{*min / WORD_BITS};
	const size_t num_of_words{*max / WORD_BITS - first_word + 1};
	if (num_of_words > MAX_WORDS_PER_TARGET * wildcard_targets_.size()) {
		std::ranges::sort(wildcard_targets_);
		wildcard_targets_.erase(std::ranges::unique(wildcard_targets_).begin(), wildcard_targets_.end());
		return;
	}
	if (bits_.size() < num_of_words) { bits_.resize(num_of_words); }
	for (const State target : wildcard_targets_) {
		bits_[target / WORD_BITS - first_word] |= uint64_t{1} << (target % WORD_BITS);
	}
	targets_.clear();
	for (size_t word{0}; word < num_of_words; ++word) {
		for (uint64_t bits{bits_[word]}; bits != 0; bits &= bits - 1) {
			targets_.push_back(
				static_cast<State>((first_word + word) * WORD_BITS + static_cast<size_t>(std::countr_zero(bits)))
			);
		}
		bits_[word] = 0;
	}
	std::swap(targets_, wildcard_targets_);
}

void internal::JumpSubsets::group_many_letter_moves() {
	if (letters_.empty()) {
		// The moves of a state come grouped by their labels, and so do most of the cursors.
		const auto add_letter = [&](const Symbol label) {
			if (!is_wildcard(label) && (letters_.empty() || letters_.back() != label)) { letters_.push_back(label); }
		};
		for (const Move& move : moves_) { add_letter(move.first); }
		for (const Cursor& cursor : cursors_) { add_letter(cursor.second); }
		std::ranges::sort(letters_);
		letters_.erase(std::ranges::unique(letters_).begin(), letters_.end());
		letter_rows_.assign(letters_.size(), 0);
	}
	// The rank of its label replaces the label of each move until the moves are rebuilt; each label in use gets a
	//  bitmap row over the window of all the targets.
	used_letters_.clear();
	Symbol last_label{letter_moves_.front().first};
	auto rank{static_cast<uint32_t>(std::ranges::lower_bound(letters_, last_label) - letters_.begin())};
	State min{letter_moves_.front().second};
	State max{min};
	for (auto& [label, target] : letter_moves_) {
		if (label != last_label) {
			last_label = label;
			rank = static_cast<uint32_t>(std::ranges::lower_bound(letters_, label) - letters_.begin());
		}
		label = rank;
		if (letter_rows_[rank] == 0) {
			used_letters_.push_back(rank);
			letter_rows_[rank] = static_cast<uint32_t>(used_letters_.size());
		}
		min = std::min(min, target);
		max = std::max(max, target);
	}
	const size_t first_word{min / WORD_BITS};
	const size_t num_of_words{max / WORD_BITS - first_word + 1};
	const size_t max_words_per_letter{MAX_WORDS_PER_TARGET * letter_moves_.size() / used_letters_.size()};
	if (num_of_words > max_words_per_letter) {
		// The ranks order as their labels do.
		std::ranges::sort(letter_moves_);
		letter_moves_.erase(std::ranges::unique(letter_moves_).begin(), letter_moves_.end());
		for (auto& [label, target] : letter_moves_) { label = letters_[label]; }
		for (const uint32_t letter : used_letters_) { letter_rows_[letter] = 0; }
		return;
	}
	const size_t num_of_bitmap_words{used_letters_.size() * num_of_words};
	if (bits_.size() < num_of_bitmap_words) { bits_.resize(num_of_bitmap_words); }
	for (const auto& [letter, target] : letter_moves_) {
		bits_[(letter_rows_[letter] - 1) * num_of_words + target / WORD_BITS - first_word] |= uint64_t{1}
																							  << (target % WORD_BITS);
	}
	std::ranges::sort(used_letters_);
	letter_moves_.clear();
	for (const uint32_t letter : used_letters_) {
		uint64_t* const row{bits_.data() + (letter_rows_[letter] - 1) * num_of_words};
		letter_rows_[letter] = 0;
		for (size_t word{0}; word < num_of_words; ++word) {
			for (uint64_t bits{row[word]}; bits != 0; bits &= bits - 1) {
				letter_moves_.emplace_back(
					letters_[letter],
					static_cast<State>((first_word + word) * WORD_BITS + static_cast<size_t>(std::countr_zero(bits)))
				);
			}
			row[word] = 0;
		}
	}
}

void internal::JumpSubsets::successors(
	const StateSet& places, const Level level, const bool only_symbols, Successors& successors
) {
	successors.clear();
	letter_moves_.clear();
	wildcard_targets_.clear();
	const auto add_move = [&](const Symbol label, const State target) {
		if (is_wildcard(label)) {
			wildcard_targets_.push_back(target);
		} else {
			letter_moves_.emplace_back(label, target);
		}
	};
	for (const State place : places) {
		if (is_cursor(place)) {
			const auto& [target, label]{cursors_[place - num_of_original_states_]};
			add_move(label, reached_level(target) == level + 1 ? target : place);
		} else {
			for (size_t move{move_offsets_[place]}; move < move_offsets_[place + 1]; ++move) {
				add_move(moves_[move].first, moves_[move].second);
			}
		}
	}
	if (letter_moves_.size() < 2 * MIN_DENSE_TARGETS) {
		std::ranges::sort(letter_moves_);
		letter_moves_.erase(std::ranges::unique(letter_moves_).begin(), letter_moves_.end());
	} else {
		group_many_letter_moves();
	}
	if (wildcard_targets_.size() < MIN_DENSE_TARGETS) {
		std::ranges::sort(wildcard_targets_);
		wildcard_targets_.erase(std::ranges::unique(wildcard_targets_).begin(), wildcard_targets_.end());
	} else {
		deduplicate_many_wildcard_targets();
	}

	// The letters are the symbols merged with the letters of the moves.
	auto symbol{symbols_.begin()};
	auto letter_move{letter_moves_.begin()};
	while (symbol != symbols_.end() || letter_move != letter_moves_.end()) {
		const bool is_symbol{
			symbol != symbols_.end() && (letter_move == letter_moves_.end() || *symbol <= letter_move->first)
		};
		const Symbol letter{is_symbol ? *symbol : letter_move->first};
		if (is_symbol) { ++symbol; }
		targets_.clear();
		for (; letter_move != letter_moves_.end() && letter_move->first == letter; ++letter_move) {
			targets_.push_back(letter_move->second);
		}
		if (!is_symbol && only_symbols) { continue; }
		if (is_symbol && !wildcard_targets_.empty()) {
			// Both are sorted and duplicate-free.
			const auto letter_end{static_cast<std::ptrdiff_t>(targets_.size())};
			targets_.insert(targets_.end(), wildcard_targets_.begin(), wildcard_targets_.end());
			std::ranges::inplace_merge(targets_, targets_.begin() + letter_end);
			targets_.erase(std::ranges::unique(targets_).begin(), targets_.end());
		}
		successors.emplace_back(letter, StateSet{utils::sorted_unique, std::vector<State>{targets_}});
	}
}

bool internal::JumpSubsets::reads_only(const StateSet& places, const Symbol letter) const {
	if (symbols_.size() > 1 || (symbols_.size() == 1 && symbols_.front() != letter)) { return false; }
	return std::ranges::all_of(places, [&](const State place) {
		if (!is_cursor(place)) { return false; }
		const Symbol label{cursors_[place - num_of_original_states_].second};
		return is_wildcard(label) || label == letter;
	});
}

template <typename Predicate>
StateSet internal::JumpSubsets::follow_if(const StateSet& places, const Level event_level, const Predicate keep) const {
	std::vector<State> reached{};
	reached.reserve(places.size());
	for (const State place : places) {
		const auto& [target, label]{cursors_[place - num_of_original_states_]};
		if (keep(label)) { reached.push_back(reached_level(target) == event_level ? target : place); }
	}
	return to_set(std::move(reached));
}

StateSet internal::JumpSubsets::follow(const StateSet& places, const Level event_level, const Symbol letter) const {
	return follow_if(places, event_level, [&](const Symbol label) { return reads(label, letter); });
}

StateSet internal::JumpSubsets::follow_wildcards(const StateSet& places, const Level event_level) const {
	return follow_if(places, event_level, [&](const Symbol label) { return is_wildcard(label); });
}
