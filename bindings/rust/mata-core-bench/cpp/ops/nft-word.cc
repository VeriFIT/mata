#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <functional>
#include <initializer_list>
#include <limits>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include "nft-glue.hh"

using mata::EpsilonClosureOpt;
using mata::Level;
using mata::Symbol;
using mata::Word;
using mata::nft::DONT_CARE;
using mata::nft::JumpMode;
using mata::nft::State;

/// Ends each post of one result, and marks a missing word or a thrown "unsupported jump mode".
constexpr uint32_t MARK{std::numeric_limits<uint32_t>::max()};

namespace {

JumpMode jump_mode(const uint32_t mode) {
	switch (mode) {
		case 0:
			return JumpMode::RepeatSymbol;
		case 1:
			return JumpMode::AppendDontCares;
		default:
			return JumpMode::NoJump;
	}
}

/// The deterministic probe word of each tape: symbols actually read by the NFT, with one EPSILON marker on the
/// first tape. At most eight symbols per tape keeps exhaustive negative post/read searches bounded.
std::vector<Word> probe_words(const Nft& aut) {
	std::vector<Symbol> symbols{};
	for (const auto& post : aut.delta) {
		for (const auto& symbol_post : post) {
			if (symbol_post.symbol != mata::EPSILON && symbol_post.symbol != DONT_CARE) {
				symbols.push_back(symbol_post.symbol);
			}
		}
	}
	std::ranges::sort(symbols);
	const auto duplicates{std::ranges::unique(symbols)};
	symbols.erase(duplicates.begin(), duplicates.end());
	std::vector<Word> words(aut.levels.num_of_levels);
	for (Level level{0}; level < aut.levels.num_of_levels; ++level) {
		const size_t count{std::min<size_t>(symbols.size(), 8)};
		for (size_t index{0}; index < count; ++index) {
			words[level].push_back(symbols[(index * 5 + level * 3) % symbols.size()]);
		}
	}
	if (!words.empty() && !words[0].empty()) { words[0][words[0].size() / 2] = mata::EPSILON; }
	return words;
}

Word flat_probe_word(const Nft& aut) {
	const std::vector<Word> words{probe_words(aut)};
	Word flat;
	for (size_t index{0}; !words.empty() && index < words[0].size(); ++index) {
		for (const Word& word : words) { flat.push_back(word[index]); }
	}
	return flat;
}

template <typename F> uint32_t* flat_result(F&& f, size_t* len) noexcept {
	return guarded(
		[&]() -> uint32_t* {
			const std::vector<uint32_t> result{f()};
			uint32_t* out{new uint32_t[result.size()]};
			if (!result.empty()) { std::memcpy(out, result.data(), result.size() * sizeof(uint32_t)); }
			*len = result.size();
			return out;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

std::vector<uint32_t> of_states(const mata::StateSet& states) { return {states.begin(), states.end()}; }

std::vector<uint32_t> of_post(const mata::StateSet& states, const mata::StateSet& visited) {
	std::vector<uint32_t> result{of_states(states)};
	result.push_back(std::numeric_limits<uint32_t>::max());
	result.insert(result.end(), visited.begin(), visited.end());
	return result;
}

std::vector<uint32_t> of_words(const std::vector<Word>& words) {
	std::vector<uint32_t> result{};
	for (const Word& word : words) {
		result.push_back(word.size());
		result.insert(result.end(), word.begin(), word.end());
	}
	return result;
}

EpsilonClosureOpt closure_opt(const uint32_t opt) {
	switch (opt) {
		case 0:
			return EpsilonClosureOpt::None;
		case 1:
			return EpsilonClosureOpt::Before;
		case 2:
			return EpsilonClosureOpt::After;
		default:
			return EpsilonClosureOpt::BeforeAndAfter;
	}
}

/// The least symbol other than EPSILON on a transition from an initial state, or EPSILON if there is none.
Symbol initial_symbol(const Nft& aut) {
	Symbol least{mata::EPSILON};
	for (const State state : aut.initial) {
		for (const auto& symbol_post : aut.delta[state]) {
			if (symbol_post.symbol != mata::EPSILON) {
				least = std::min(least, symbol_post.symbol);
				break;
			}
		}
	}
	return least;
}

void append_word(std::vector<uint32_t>& out, const Word& word) {
	out.push_back(word.size());
	out.insert(out.end(), word.begin(), word.end());
}

mata::StateSet arbitrary_sources(const Nft& aut) {
	std::vector<State> sources;
	for (State state{0}; state < aut.num_of_states(); ++state) {
		if (aut.levels[state] == 0 && !aut.initial.contains(state)) { sources.push_back(state); }
	}
	if (sources.empty()) {
		for (State state{0}; state < aut.num_of_states(); ++state) {
			if (aut.levels[state] == 0) { sources.push_back(state); }
		}
	}
	if (sources.empty()) { return mata::StateSet{aut.initial.begin(), aut.initial.end()}; }
	return {sources[sources.size() / 3], sources[2 * sources.size() / 3]};
}

std::vector<uint32_t> post_words_variant(const Nft& aut, const JumpMode mode, const uint32_t variant) {
	const std::vector<Word> words{probe_words(aut)};
	const mata::StateSet sources{
		variant == 3 ? arbitrary_sources(aut) : mata::StateSet{aut.initial.begin(), aut.initial.end()}
	};
	mata::StateSet visited;
	if (variant == 2) {
		std::vector<Word> mapped_words;
		std::vector<Level> mapped_levels;
		for (Level level{0}; level < words.size(); ++level) {
			if (words.size() == 1 || level % 2 == 1) {
				mapped_levels.push_back(level);
				mapped_words.push_back(words[level]);
			}
		}
		return of_post(aut.post(sources, mapped_words, mapped_levels, &visited, true, mode), visited);
	}
	mata::BoolVector selected(words.size(), true);
	if (variant == 1) {
		for (size_t level{0}; level < selected.size(); ++level) { selected[level] = level % 2 == 0; }
	}
	std::function<bool(State, const std::vector<size_t>&)> early_exit;
	if (variant == 5) {
		early_exit = [](State, const std::vector<size_t>& positions) {
			return std::ranges::any_of(positions, [](const size_t at) { return at != 0; });
		};
	} else if (variant == 6) {
		early_exit = [](State, const std::vector<size_t>& positions) {
			return std::ranges::all_of(positions, [](const size_t at) { return at == 0; });
		};
	}
	return of_post(aut.post(sources, words, selected, &visited, variant != 4, mode, early_exit), visited);
}

/// At most this many accepting runs are read back by get_word_for_path.
constexpr size_t NUM_RUNS{64};

/// Accepting runs through up to @c NUM_RUNS states spread evenly over the breadth-first order from the initial
///  states, among those reaching a final state: the breadth-first tree path to the state, then the first
///  transition (by symbol, then target) getting closer to a final state, until a final state.
std::vector<mata::Run> accepting_runs(const Nft& aut) {
	const size_t num_states{aut.num_of_states()};
	const std::vector<State> distances{aut.distances_to_final()};
	constexpr State unreached{std::numeric_limits<State>::max()};
	std::vector<State> parent(num_states, unreached);
	std::vector<bool> seen(num_states, false);
	std::vector<State> order{aut.initial.begin(), aut.initial.end()};
	std::ranges::sort(order);
	for (const State state : order) { seen[state] = true; }
	for (size_t head{0}; head < order.size(); ++head) {
		const State state{order[head]};
		for (const auto& symbol_post : aut.delta[state]) {
			for (const State target : symbol_post.targets) {
				if (seen[target]) { continue; }
				seen[target] = true;
				parent[target] = state;
				order.push_back(target);
			}
		}
	}
	std::vector<State> candidates;
	for (const State state : order) {
		if (distances[state] != unreached) { candidates.push_back(state); }
	}
	const size_t count{std::min(NUM_RUNS, candidates.size())};
	std::vector<mata::Run> runs;
	for (size_t index{0}; index < count; ++index) {
		State state{candidates[index * candidates.size() / count]};
		mata::Run run;
		for (State on_path{state}; on_path != unreached; on_path = parent[on_path]) { run.path.push_back(on_path); }
		std::ranges::reverse(run.path);
		while (!aut.final.contains(state)) {
			const State closer{[&]() {
				for (const auto& symbol_post : aut.delta[state]) {
					for (const State target : symbol_post.targets) {
						if (distances[target] < distances[state]) { return target; }
					}
				}
				throw std::logic_error("a state reaching a final state has no closer successor");
			}()};
			state = closer;
			run.path.push_back(state);
		}
		runs.push_back(std::move(run));
	}
	return runs;
}

} // namespace

extern "C" {

uint32_t* mcb_nft_post_words(const Nft* aut, const uint32_t mode, size_t* len) {
	return flat_result([&] { return post_words_variant(*aut, jump_mode(mode), 0); }, len);
}

uint32_t* mcb_nft_post_words_variant(const Nft* aut, const uint32_t mode, const uint32_t variant, size_t* len) {
	return flat_result([&] { return post_words_variant(*aut, jump_mode(mode), variant); }, len);
}

uint32_t* mcb_nft_read_word(const Nft* aut, const uint32_t mode, size_t* len) {
	return flat_result([&] { return of_states(aut->read_word_by_levels(probe_words(*aut), jump_mode(mode))); }, len);
}

uint32_t* mcb_nft_read_flat_word(const Nft* aut, const uint32_t mode, size_t* len) {
	return flat_result([&] { return of_states(aut->read_word(flat_probe_word(*aut), jump_mode(mode))); }, len);
}

int mcb_nft_is_in_lang(const Nft* aut, const uint32_t mode, const int prefix) {
	return guarded(
		[&] { return aut->is_in_lang_by_levels(probe_words(*aut), prefix != 0, jump_mode(mode), true) ? 1 : 0; }, -1
	);
}

int mcb_nft_is_in_lang_no_epsilon_cycles(const Nft* aut, const uint32_t mode, const int prefix) {
	return guarded(
		[&] { return aut->is_in_lang_by_levels(probe_words(*aut), prefix != 0, jump_mode(mode), false) ? 1 : 0; }, -1
	);
}

int mcb_nft_is_in_lang_exact(const Nft* aut, const uint32_t mode) {
	return guarded(
		[&] { return aut->is_in_lang_by_levels(probe_words(*aut), false, jump_mode(mode), true) ? 1 : 0; }, -1
	);
}

uint32_t* mcb_nft_level_word_roundtrip(const Nft* aut, size_t* len) {
	return flat_result(
		[&] {
			Word flat(6 * aut->levels.num_of_levels);
			for (size_t index{0}; index < flat.size(); ++index) { flat[index] = index; }
			return of_words(aut->mk_level_word_from_word(flat));
		},
		len
	);
}

uint32_t* mcb_nft_flat_word_roundtrip(const Nft* aut, size_t* len) {
	return flat_result([&] { return aut->mk_word_from_level_word(probe_words(*aut)); }, len);
}

uint32_t* mcb_nft_post_symbol(const Nft* aut, const uint32_t opt, size_t* len) {
	return flat_result(
		[&] {
			const mata::StateSet initial{aut->initial.begin(), aut->initial.end()};
			std::vector<uint32_t> out;
			for (const Symbol symbol : {initial_symbol(*aut), mata::EPSILON, DONT_CARE}) {
				const mata::StateSet states{aut->post(initial, symbol, closure_opt(opt))};
				out.insert(out.end(), states.begin(), states.end());
				out.push_back(MARK);
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nft_post_level(const Nft* aut, const uint32_t opt, const uint32_t mode, size_t* len) {
	return flat_result(
		[&] {
			const mata::StateSet initial{aut->initial.begin(), aut->initial.end()};
			const Symbol symbol{initial_symbol(*aut)};
			const Level last{static_cast<Level>(aut->levels.num_of_levels - 1)};
			std::vector<uint32_t> out;
			for (const auto& [probe, level] : std::initializer_list<std::pair<Symbol, Level>>{
					 {symbol, 0}, {symbol, last}, {mata::EPSILON, 0}, {DONT_CARE, last}
				 }) {
				const mata::StateSet states{aut->post(initial, probe, level, closure_opt(opt), jump_mode(mode))};
				out.insert(out.end(), states.begin(), states.end());
				out.push_back(MARK);
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nft_get_words(const Nft* aut, const uint32_t mode, const size_t max_length, size_t* len) {
	return flat_result(
		[&] {
			std::vector<uint32_t> out;
			try {
				for (const Word& word : aut->get_words(max_length, jump_mode(mode))) { append_word(out, word); }
			} catch (const std::runtime_error&) { out.assign(1, MARK); }
			return out;
		},
		len
	);
}

// `get_words_lazy` needs libmata's `std::generator` support, absent in Emscripten's standard library.
#if MATA_HAS_GENERATOR_SUPPORT
uint32_t* mcb_nft_get_words_lazy(const Nft* aut, const uint32_t mode, const size_t max_words, size_t* len) {
	return flat_result(
		[&] {
			std::vector<uint32_t> out;
			try {
				size_t count{0};
				for (Word&& word : aut->get_words_lazy(std::nullopt, jump_mode(mode))) {
					append_word(out, word);
					if (++count == max_words) { break; }
				}
			} catch (const std::runtime_error&) { out.push_back(MARK); }
			return out;
		},
		len
	);
}
#else
uint32_t* mcb_nft_get_words_lazy(const Nft*, const uint32_t, const size_t, size_t* len) {
	return flat_result([&] { return std::vector<uint32_t>{MARK}; }, len);
}
#endif
uint32_t* mcb_nft_get_word_for_path(const Nft* aut, double* seconds, size_t* len) {
	return flat_result(
		[&] {
			const std::vector<mata::Run> runs{accepting_runs(*aut)};
			std::vector<std::pair<mata::Run, bool>> words;
			words.reserve(runs.size());
			const auto start{std::chrono::steady_clock::now()};
			for (const mata::Run& run : runs) { words.push_back(aut->get_word_for_path(run)); }
			*seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
			std::vector<uint32_t> out;
			for (const auto& [word, found] : words) {
				if (found) {
					append_word(out, word.word);
				} else {
					out.push_back(MARK);
				}
			}
			return out;
		},
		len
	);
}

} // extern "C"
