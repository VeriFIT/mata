// Transducers across the C interface: the flat encoding of mata-core's `flat::encode_nft`, copies, preparation,
// and loading the sections of an automata-lib-bench NFT file as its cc-programs/nft.hh does.
#include <cstdint>
#include <cstring>
#include <fstream>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>

#include "mata/nft/builder.hh"
#include "mata/parser/parser.hh"
#include "nft-glue.hh"

using mata::nft::Level;
using mata::nft::State;
using mata::nft::StatePost;
using mata::nft::SymbolPost;

namespace {

Nft from_flat(std::span<const uint32_t> words) {
	const auto take = [&]() {
		if (words.empty()) { throw std::invalid_argument("truncated flat NFT"); }
		const auto word = words.front();
		words = words.subspan(1);
		return word;
	};
	const auto n = take();
	if (n > words.size()) { throw std::invalid_argument("truncated flat state posts"); }
	const auto state = [&]() {
		const auto q = take();
		if (q >= n) { throw std::invalid_argument("flat state out of range"); }
		return q;
	};
	Nft aut{};
	aut.delta.allocate(n);
	for (uint32_t k = take(); k > 0; --k) { aut.initial.insert(state()); }
	for (uint32_t k = take(); k > 0; --k) { aut.final.insert(state()); }
	for (State q = 0; q < n; ++q) {
		for (uint32_t posts = take(); posts > 0; --posts) {
			const mata::Symbol symbol = take();
			for (uint32_t targets = take(); targets > 0; --targets) { aut.delta.add(q, symbol, state()); }
		}
	}
	const size_t num_of_levels = take();
	std::vector<Level> levels(take());
	for (Level& level : levels) { level = take(); }
	aut.levels = mata::nft::Levels{num_of_levels, std::move(levels)};
	if (!words.empty()) { throw std::invalid_argument("trailing flat NFT data"); }
	return aut;
}

void to_flat(const Nft& aut, std::vector<uint32_t>& out) {
	const size_t n = aut.num_of_states();
	out.push_back(static_cast<uint32_t>(n));
	out.push_back(static_cast<uint32_t>(aut.initial.size()));
	for (const State q : aut.initial) { out.push_back(q); }
	out.push_back(static_cast<uint32_t>(aut.final.size()));
	for (const State q : aut.final) { out.push_back(q); }
	for (State q = 0; q < n; ++q) {
		const StatePost& post = aut.delta[q];
		out.push_back(static_cast<uint32_t>(post.size()));
		for (const SymbolPost& symbol_post : post) {
			out.push_back(symbol_post.symbol);
			out.push_back(static_cast<uint32_t>(symbol_post.targets.size()));
			for (const State t : symbol_post.targets) { out.push_back(t); }
		}
	}
	out.push_back(static_cast<uint32_t>(aut.levels.num_of_levels));
	out.push_back(static_cast<uint32_t>(aut.levels.size()));
	for (const Level level : aut.levels) { out.push_back(level); }
}

uint32_t* copy_words(const std::vector<uint32_t>& words, size_t* len) {
	auto* out = new uint32_t[words.size()];
	std::memcpy(out, words.data(), words.size() * sizeof(uint32_t));
	*len = words.size();
	return out;
}

} // namespace

extern "C" {

Nft* mcb_nft_from_flat(const uint32_t* words, size_t len) {
	return boxed_nft([&] { return from_flat({words, len}); });
}

Nft* mcb_nft_clone(const Nft* aut) {
	return boxed_nft([&] { return *aut; });
}

void mcb_nft_free(Nft* aut) { delete aut; }

uint32_t* mcb_nft_to_flat(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			std::vector<uint32_t> words;
			to_flat(*aut, words);
			return copy_words(words, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

/// Prepares @p aut for an operation by the step @p step:
/// - "trim": replace @p aut by the result;
/// - "skip_jumps": skip the input if it has a jump transition;
/// - "wind_jumps": wind jumps in RepeatSymbol mode;
/// - "skip_no_jumps": skip the input if it has no jump transition;
/// - "dont_care_first_symbol": replace the least ordinary symbol by DONT_CARE;
/// - "skip_empty_language": skip the input if its relation is empty.
/// - "skip_epsilon_cycles": skip the input if it has an epsilon cycle.
/// - "skip_single_level": skip inputs with fewer than two levels.
/// - "single_word": skip inputs whose level-0 language is not empty or one literal.
/// Returns 0 to go on, 1 to skip the input, -1 for an error.
int mcb_nft_prepare(Nft* aut, const char* step) {
	return guarded(
		[&] {
			const std::string name{step};
			if (name == "trim") {
				aut->trim();
			} else if (name == "wind_jumps") {
				*aut = aut->wind_jumps(mata::nft::JumpMode::RepeatSymbol);
			} else if (name == "skip_no_jumps") {
				return aut->contains_jump_transitions() ? 0 : 1;
			} else if (name == "dont_care_first_symbol") {
				const auto& used = aut->delta.get_used_symbols();
				if (used.empty() || used.front() >= mata::nft::DONT_CARE) { return 0; }
				const mata::Symbol first = used.front();
				for (State q = 0; q < aut->delta.num_of_states(); ++q) {
					const StatePost& post = aut->delta[q];
					const auto symbol_post = post.find(first);
					if (symbol_post == post.end()) { continue; }
					// Removing a transition can invalidate the post's iterators.
					const auto targets = symbol_post->targets;
					for (const State target : targets) {
						aut->delta.remove(q, first, target);
						aut->delta.add(q, mata::nft::DONT_CARE, target);
					}
				}
			} else if (name == "skip_jumps") {
				return aut->contains_jump_transitions() ? 1 : 0;
			} else if (name == "skip_unreachable") {
				return aut->get_reachable_states().size() < aut->num_of_states() ? 1 : 0;
			} else if (name == "skip_empty_language") {
				return aut->is_lang_empty() ? 1 : 0;
			} else if (name == "skip_epsilon_cycles") {
				return mata::nft::has_epsilon_cycle(*aut) ? 1 : 0;
			} else if (name == "skip_single_level") {
				return aut->levels.num_of_levels < 2 ? 1 : 0;
			} else if (name == "skip_below_three_levels") {
				return aut->levels.num_of_levels < 3 ? 1 : 0;
			} else if (name == "skip_unwindable") {
				// Interval operations need unwound RepeatSymbol jumps on every level.
				try {
					aut->unwind_jumps_inplace({mata::nft::DONT_CARE}, mata::nft::JumpMode::RepeatSymbol);
				} catch (const std::exception&) { return 1; }
				return 0;
			} else if (name == "single_word") {
				Nfa language{mata::nfa::remove_epsilon(mata::nft::project_to(*aut, 0).to_nfa_move())};
				const auto word{language.get_word()};
				if (!word) { return 0; }
				return language.trim().delta.num_of_transitions() == word->size() ? 0 : 1;
			} else {
				std::cerr << "unknown NFT preparation step " << name << "\n";
				return -1;
			}
			return 0;
		},
		-1
	);
}

/// Loads every section of the NFT file @p path over one numeric alphabet, as a flat group.
/// Returns the group, or null on an error.
uint32_t* mcb_load_nft_group(const char* path, size_t* len) {
	return guarded(
		[&]() -> uint32_t* {
			std::ifstream file{path};
			if (!file) { throw std::runtime_error(std::string{"cannot open "} + path); }
			const mata::parser::Parsed parsed{mata::parser::parse_mf(file, true)};
			mata::IntAlphabet alphabet{};
			std::vector<uint32_t> words{static_cast<uint32_t>(parsed.size())};
			std::vector<uint32_t> one;
			for (const mata::parser::ParsedSection& section : parsed) {
				one.clear();
				to_flat(mata::nft::builder::construct(section, &alphabet), one);
				words.push_back(static_cast<uint32_t>(one.size()));
				words.insert(words.end(), one.begin(), one.end());
			}
			return copy_words(words, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // extern "C"
