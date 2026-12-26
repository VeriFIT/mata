#include <cstdint>
#include <cstring>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include "glue.hh"

using mata::EPSILON;
using mata::Run;
using mata::Symbol;
using mata::Word;
using mata::nfa::State;
using mata::nfa::StatePost;
using mata::nfa::StateSet;

namespace {

/// The length of the probe walk.
constexpr size_t WALK_LENGTH{1'000};

/// A deterministic walk from the first initial state over non-epsilon transitions, picking the symbol post and
///  the target by the step number; mata-core-bench's `walk` takes the same one.
Run walk(const Nfa& aut) {
	Run run{};
	if (aut.initial.empty()) { return run; }
	State state{*aut.initial.begin()};
	run.path.push_back(state);
	for (size_t step{0}; step < WALK_LENGTH; ++step) {
		const StatePost& post{aut.delta[state]};
		const size_t num_of_symbols{post.size() - (!post.empty() && post.back().symbol == EPSILON ? 1 : 0)};
		if (num_of_symbols == 0) { break; }
		const auto& symbol_post{*std::next(post.begin(), static_cast<std::ptrdiff_t>((step * 7'919) % num_of_symbols))};
		if (symbol_post.targets.empty()) { break; }
		state = *std::next(symbol_post.targets.begin(), static_cast<std::ptrdiff_t>(step % symbol_post.targets.size()));
		run.word.push_back(symbol_post.symbol);
		run.path.push_back(state);
	}
	return run;
}

uint32_t* copy_out(const std::vector<uint32_t>& words, size_t* len) {
	auto* out = new uint32_t[words.size()];
	if (!words.empty()) { std::memcpy(out, words.data(), words.size() * sizeof(uint32_t)); }
	*len = words.size();
	return out;
}

template <typename F> uint32_t* words_out(F&& f, size_t* len) noexcept {
	return guarded([&] { return copy_out(std::forward<F>(f)(), len); }, static_cast<uint32_t*>(nullptr));
}

std::vector<uint32_t> of_states(const StateSet& states) { return {states.begin(), states.end()}; }

/// `[0]` for no word, `[1, symbols...]` for a word.
std::vector<uint32_t> of_optional(const std::optional<Word>& word) {
	if (!word.has_value()) { return {0}; }
	std::vector<uint32_t> out{1};
	out.insert(out.end(), word->begin(), word->end());
	return out;
}

/// Each word as its length followed by its symbols.
template <typename Words> std::vector<uint32_t> of_words(const Words& words) {
	std::vector<uint32_t> out;
	for (const Word& word : words) {
		out.push_back(static_cast<uint32_t>(word.size()));
		out.insert(out.end(), word.begin(), word.end());
	}
	return out;
}

StateSet initial_set(const Nfa& aut) { return StateSet{std::vector<State>{aut.initial.begin(), aut.initial.end()}}; }

} // namespace

extern "C" {

uint32_t* mcb_epsilon_closure(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_states(aut->mk_epsilon_closure(initial_set(*aut))); }, len);
}

uint32_t* mcb_epsilon_closure_custom(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_states(aut->mk_epsilon_closure(initial_set(*aut), {0, 1})); }, len);
}

uint32_t* mcb_post_walk(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			const Run run{walk(*aut)};
			StateSet current{initial_set(*aut)};
			std::vector<uint32_t> sizes;
			for (const Symbol symbol : run.word) {
				current = aut->post(current, symbol, mata::EpsilonClosureOpt::BeforeAndAfter);
				sizes.push_back(static_cast<uint32_t>(current.size()));
			}
			sizes.insert(sizes.end(), current.begin(), current.end());
			return sizes;
		},
		len
	);
}

uint32_t* mcb_read_word(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_states(aut->read_word(walk(*aut))); }, len);
}

uint32_t* mcb_read_word_eps(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_states(aut->read_word(walk(*aut), true)); }, len);
}

int mcb_read_word_det(const Nfa* aut, uint64_t* state) {
	return guarded(
		[&] {
			const std::optional<State> reached{aut->read_word_det(walk(*aut))};
			*state = reached.has_value() ? *reached : UINT64_MAX;
			return 0;
		},
		-1
	);
}

int mcb_is_in_lang(const Nfa* aut) {
	return guarded([&] { return aut->is_in_lang(walk(*aut)) ? 1 : 0; }, -1);
}

int mcb_is_in_lang_eps(const Nfa* aut) {
	return guarded([&] { return aut->is_in_lang(walk(*aut), true) ? 1 : 0; }, -1);
}

int mcb_is_in_lang_prefix(const Nfa* aut) {
	return guarded([&] { return aut->is_in_lang_prefix(walk(*aut)) ? 1 : 0; }, -1);
}

uint32_t* mcb_get_word_for_path(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			const auto [run, found]{aut->get_word_for_path(walk(*aut))};
			return of_optional(found ? std::optional<Word>{run.word} : std::nullopt);
		},
		len
	);
}

uint32_t* mcb_get_word(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_optional(aut->get_word()); }, len);
}

uint32_t* mcb_get_shortest_word(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_optional(aut->get_shortest_word()); }, len);
}

/// The shortest accepting run from the first initial state (in the dense order) that reaches a final state, as the
///  word length, the word, and the path; empty when there is none.
uint32_t* mcb_get_shortest_accepting_run(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			const std::vector<State> distances{aut->distances_to_final()};
			std::vector<uint32_t> out;
			for (const State state : aut->initial) {
				if (distances[state] == std::numeric_limits<State>::max()) { continue; }
				const Run run{aut->get_shortest_accepting_run_from_state(state, distances)};
				out.push_back(static_cast<uint32_t>(run.word.size()));
				out.insert(out.end(), run.word.begin(), run.word.end());
				out.insert(out.end(), run.path.begin(), run.path.end());
				break;
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_get_words(const Nfa* aut, size_t* len) {
	return words_out([&] { return of_words(aut->get_words(2)); }, len);
}

// `get_words_lazy` needs libmata's `std::generator` support, absent in Emscripten's standard library.
#if MATA_HAS_GENERATOR_SUPPORT
uint32_t* mcb_get_words_lazy(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			std::vector<Word> words;
			for (Word&& word : aut->get_words_lazy()) {
				words.push_back(std::move(word));
				if (words.size() == 1'000) { break; }
			}
			return of_words(words);
		},
		len
	);
}
#else
uint32_t* mcb_get_words_lazy(const Nfa*, size_t* len) { return copy_out({std::numeric_limits<uint32_t>::max()}, len); }
#endif
} // extern "C"
