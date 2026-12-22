// Automata across the C interface: construction from and export to the flat encoding of mata-core's `flat`
// module, copies, input preparation, and loading .mata files with mintermization, as automata-lib-bench does.
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iterator>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>

#include "glue.hh"
#include "mata/nfa/builder.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"

using mata::nfa::State;
using mata::nfa::StatePost;
using mata::nfa::SymbolPost;

// Preparation predicate of cpp/ops/simulation.cc.
extern "C" int mcb_skips_bit_row_simulation(const Nfa* aut);

namespace {

Nfa from_flat(std::span<const uint32_t> words) {
	const auto take = [&]() {
		if (words.empty()) { throw std::invalid_argument("truncated flat NFA"); }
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
	Nfa aut{n};
	for (uint32_t k = take(); k > 0; --k) { aut.initial.insert(state()); }
	for (uint32_t k = take(); k > 0; --k) { aut.final.insert(state()); }
	for (State q = 0; q < n; ++q) {
		for (uint32_t posts = take(); posts > 0; --posts) {
			const mata::Symbol symbol = take();
			for (uint32_t targets = take(); targets > 0; --targets) { aut.delta.add(q, symbol, state()); }
		}
	}
	if (!words.empty()) { throw std::invalid_argument("trailing flat NFA data"); }
	return aut;
}

void to_flat(const Nfa& aut, std::vector<uint32_t>& out) {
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
}

/// The automaton of a .mata file in the general format, through the intermediate automaton.
Nfa load_general(const std::string& path, mata::OnTheFlyAlphabet& alphabet) {
	std::ifstream file{path};
	const mata::parser::Parsed parsed = mata::parser::parse_mf(file, true);
	if (parsed.size() != 1) { throw std::runtime_error("the number of sections in the input file is not 1"); }
	if (!parsed[0].type.starts_with(mata::nfa::TYPE_NFA)) { throw std::runtime_error("the input is not an NFA"); }
	return mata::nfa::builder::construct(mata::IntermediateAut::parse_from_mf(parsed)[0], &alphabet);
}

uint32_t* copy_words(const std::vector<uint32_t>& words, size_t* len) {
	auto* out = new uint32_t[words.size()];
	std::memcpy(out, words.data(), words.size() * sizeof(uint32_t));
	*len = words.size();
	return out;
}

} // namespace

extern "C" {

Nfa* mcb_nfa_from_flat(const uint32_t* words, size_t len) {
	return boxed([&] { return from_flat({words, len}); });
}

Nfa* mcb_nfa_clone(const Nfa* aut) {
	return boxed([&] { return *aut; });
}

void mcb_nfa_free(Nfa* aut) { delete aut; }

uint32_t* mcb_nfa_to_flat(const Nfa* aut, size_t* len) {
	return guarded(
		[&] {
			std::vector<uint32_t> words;
			to_flat(*aut, words);
			return copy_words(words, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

void mcb_words_free(uint32_t* words) { delete[] words; }

/// Prepares @p aut for an operation by the step @p step:
/// - "trim", "remove_epsilon", "determinize" (libmata's default algorithm), "minimize" (libmata's default),
///   "make_complete" (over the automaton's own symbols, to a new sink): replace @p aut by the result;
/// - "skip_deterministic", "skip_nondeterministic", "skip_empty_language": skip the input if it is so;
/// - "skip_no_bit_row_simulation": skip the input if libmata does not compute its simulation on bit rows.
/// Returns 0 to go on, 1 to skip the input, -1 for an error.
int mcb_prepare(Nfa* aut, const char* step) {
	return guarded(
		[&] {
			const std::string name{step};
			if (name == "trim") {
				aut->trim();
			} else if (name == "remove_epsilon") {
				aut->remove_epsilon();
			} else if (name == "determinize") {
				*aut = mata::nfa::determinize(*aut);
			} else if (name == "minimize") {
				*aut = mata::nfa::minimize(*aut);
			} else if (name == "make_complete") {
				aut->make_complete();
			} else if (name == "skip_deterministic") {
				return aut->is_deterministic() ? 1 : 0;
			} else if (name == "skip_nondeterministic") {
				return aut->is_deterministic() ? 0 : 1;
			} else if (name == "skip_empty_language") {
				return aut->is_lang_empty() ? 1 : 0;
			} else if (name == "skip_no_bit_row_simulation") {
				return mcb_skips_bit_row_simulation(aut);
			} else {
				std::cerr << "unknown preparation step " << name << "\n";
				return -1;
			}
			return 0;
		},
		-1
	);
}

/// Loads the .mata files @p paths over one alphabet, mintermized together, as a flat group.
/// Returns the group, or null on an error.
uint32_t* mcb_load_group(const char* const* paths, size_t num_paths, size_t* len) {
	return guarded(
		[&]() -> uint32_t* {
			mata::OnTheFlyAlphabet alphabet;
			std::vector<std::optional<Nfa>> loaded;
			mata::nfa::builder::BitvectorNfaReader bitvector_reader;
			bool has_bitvector = false;
			for (size_t i = 0; i < num_paths; ++i) {
				std::ifstream file{paths[i]};
				if (!file) { throw std::runtime_error(std::string{"cannot open "} + paths[i]); }
				const std::string input{std::istreambuf_iterator<char>{file}, std::istreambuf_iterator<char>{}};
				loaded.push_back(mata::nfa::builder::parse_explicit_from_mata(input, &alphabet, nullptr, true));
				if (loaded.back().has_value()) { continue; }
				if (bitvector_reader.add(input, true) != mata::nfa::builder::BitvectorNfaReader::Read::Rejected) {
					has_bitvector = true;
					continue;
				}
				loaded.back() = load_general(paths[i], alphabet);
			}
			std::vector<Nfa> mintermized;
			if (has_bitvector) { mintermized = bitvector_reader.build(&alphabet); }
			auto next_mintermized = mintermized.begin();
			std::vector<uint32_t> words{static_cast<uint32_t>(loaded.size())};
			std::vector<uint32_t> one;
			for (std::optional<Nfa>& aut : loaded) {
				one.clear();
				to_flat(aut.has_value() ? *aut : *next_mintermized++, one);
				words.push_back(static_cast<uint32_t>(one.size()));
				words.insert(words.end(), one.begin(), one.end());
			}
			return copy_words(words, len);
		},
		static_cast<uint32_t*>(nullptr)
	);
}

} // extern "C"
