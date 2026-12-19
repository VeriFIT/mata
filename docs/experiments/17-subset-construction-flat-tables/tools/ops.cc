// Times the subset constructions moved to mata::utils::InternTable (EXP-17 follow-up) on one input.
// usage: ops <mode> <reps> <budget_s> <input> [<input2>]
// Prints: RESULT <size> <checksum> <min_s> <median_s> <runs>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <functional>
#include <iostream>
#include <iterator>
#include <random>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <vector>

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/ta/builder.hh"
#include "mata/ta/ta.hh"
#include "utils.hh"

using mata::nfa::Nfa;
using mata::nfa::State;

namespace {

Nfa load_flat(const std::string& path) {
	std::ifstream in{path, std::ios::binary};
	if (!in) { throw std::runtime_error{"cannot open flat NFA " + path}; }
	std::vector<uint32_t> w;
	uint32_t v;
	while (in.read(reinterpret_cast<char*>(&v), 4)) { w.push_back(v); }
	if (!in.eof()) { throw std::runtime_error{"cannot read flat NFA " + path}; }
	if (in.gcount() != 0) { throw std::runtime_error{"truncated word in flat NFA " + path}; }
	size_t i = 0;
	auto next = [&]() -> uint32_t {
		if (i == w.size()) { throw std::runtime_error{"truncated flat NFA " + path}; }
		return w[i++];
	};
	const uint32_t n = next();
	auto state = [&](const uint32_t value) -> State {
		if (value >= n) { throw std::runtime_error{"invalid state in flat NFA " + path}; }
		return static_cast<State>(value);
	};
	Nfa aut{n};
	for (uint32_t k = next(); k > 0; --k) { aut.initial.insert(state(next())); }
	for (uint32_t k = next(); k > 0; --k) { aut.final.insert(state(next())); }
	for (State q = 0; q < n; ++q) {
		for (uint32_t np = next(); np > 0; --np) {
			const mata::Symbol s = next();
			for (uint32_t nt = next(); nt > 0; --nt) { aut.delta.add(q, s, state(next())); }
		}
	}
	if (i != w.size()) { throw std::runtime_error{"trailing data in flat NFA " + path}; }
	return aut;
}

struct Hasher {
	uint64_t h = 1'469'598'103'934'665'603ULL;
	void mix(uint64_t x) { h = (h ^ x) * 1'099'511'628'211ULL; }
};

template <class Aut> uint64_t checksum(const Aut& aut) {
	Hasher h;
	h.mix(aut.num_of_states());
	if constexpr (std::is_same_v<Aut, mata::nft::Nft>) { h.mix(aut.levels.num_of_levels); }
	for (State q : aut.initial) { h.mix(q); }
	for (State q = 0; q < aut.num_of_states(); ++q) {
		h.mix(aut.final.contains(q) ? 1 : 0);
		if constexpr (std::is_same_v<Aut, mata::nft::Nft>) { h.mix(aut.levels[q]); }
		if (q >= aut.delta.num_of_states()) { continue; }
		for (const auto& p : aut.delta[q]) {
			h.mix(p.symbol);
			for (State t : p.targets) { h.mix(t); }
		}
	}
	return h.h;
}

uint64_t word_checksum(const std::optional<mata::Word>& word) {
	Hasher h;
	h.mix(word.has_value());
	if (word) {
		for (const mata::Symbol s : *word) { h.mix(s); }
	}
	return h.h;
}

// Returns (size, checksum) of one run.
using Run = std::function<std::pair<size_t, uint64_t>()>;

int time_runs(const int reps, const double budget_s, const Run& run) {
	std::vector<double> times;
	std::pair<size_t, uint64_t> first{};
	const auto start_all = std::chrono::steady_clock::now();
	for (int r = 0; r < reps + 1; ++r) {
		const auto t0 = std::chrono::steady_clock::now();
		const auto out = run();
		const auto t1 = std::chrono::steady_clock::now();
		if (r == 0) {
			first = out;
		} else {
			times.push_back(std::chrono::duration<double>(t1 - t0).count());
		}
		if (std::chrono::duration<double>(t1 - start_all).count() > budget_s && !times.empty()) { break; }
	}
	std::ranges::sort(times);
	std::printf(
		"RESULT %zu %016llx %.9f %.9f %zu\n", first.first, static_cast<unsigned long long>(first.second), times.front(),
		times[times.size() / 2], times.size()
	);
	return 0;
}

} // namespace

int run(int argc, char** argv) {
	const std::string mode = argv[1];
	const int reps = std::stoi(argv[2]);
	const double budget = std::stod(argv[3]);
	const std::string input = argv[4];
	// Universal over its symbols (every state final, completed by a final sink): the complement word search then
	//  explores the whole subset construction.
	const auto universal{[&] {
		Nfa aut{load_flat(input)};
		const mata::utils::OrdVector<mata::Symbol> symbols{aut.delta.get_used_symbols()};
		for (State q = 0; q < aut.num_of_states(); ++q) { aut.final.insert(q); }
		const State sink{static_cast<State>(aut.num_of_states())};
		aut.make_complete(symbols, sink);
		aut.final.insert(sink);
		return aut;
	}};
	if (mode == "intv_det" || mode == "intv_word") {
		const mata::nfaintv::NfaIntv aut{
			mata::nfaintv::NfaIntv::from_nfa(mode == "intv_det" ? load_flat(input) : universal())
		};
		if (mode == "intv_det") {
			return time_runs(reps, budget, [&] {
				const mata::nfaintv::NfaIntv dfa{mata::nfaintv::determinize(aut)};
				Hasher h;
				h.mix(dfa.num_of_states());
				for (State q = 0; q < dfa.num_of_states(); ++q) {
					h.mix(dfa.final.contains(q) ? 1 : 0);
					for (const auto& entry : dfa.delta[q].entries()) {
						h.mix(entry.lo);
						h.mix(entry.hi);
						for (const State t : entry.targets) { h.mix(t); }
					}
				}
				return std::pair{dfa.num_of_states(), h.h};
			});
		}
		return time_runs(reps, budget, [&] {
			const auto word{aut.get_word_from_complement()};
			return std::pair{word ? word->size() : 0, word_checksum(word)};
		});
	}
	if (mode == "compl_word") {
		const Nfa aut{universal()};
		return time_runs(reps, budget, [&] {
			const auto word{aut.get_word_from_complement()};
			return std::pair{word ? word->size() : 0, word_checksum(word)};
		});
	}
	if (mode == "lang_diff") {
		std::vector<std::string> files{input, argv[5]};
		std::vector<Nfa> auts;
		mata::OnTheFlyAlphabet alphabet;
		if (load_automata(files, auts, alphabet, true) != EXIT_SUCCESS) { return 2; }
		auts[0].trim();
		auts[1].trim();
		return time_runs(reps, budget, [&] {
			const Nfa diff{mata::nfa::lang_difference(auts[0], auts[1])};
			return std::pair{diff.num_of_states(), checksum(diff)};
		});
	}
	if (mode == "det") {
		const Nfa aut{load_flat(input)};
		return time_runs(reps, budget, [&] {
			const Nfa dfa{mata::nfa::algorithms::determinize_classical(aut)};
			return std::pair{dfa.num_of_states(), checksum(dfa)};
		});
	}
	if (mode == "compose" || mode == "compose_nj") {
		// Every section of the file, composed from the left as ALB's nft-compose does.
		std::ifstream in{input};
		const std::string text{std::istreambuf_iterator<char>{in}, {}};
		std::vector<mata::nft::Nft> nfts;
		for (size_t begin = 0; begin < text.size();) {
			const size_t end = std::min(text.find("\n@", begin), text.size());
			nfts.push_back(mata::nft::builder::parse_from_mata(text.substr(begin, end - begin + 1)));
			begin = end + 1;
		}
		const auto jump{mode == "compose" ? mata::nft::JumpMode::RepeatSymbol : mata::nft::JumpMode::NoJump};
		return time_runs(reps, budget, [&] {
			mata::nft::Nft result{nfts[0]};
			for (size_t i = 1; i < nfts.size(); ++i) { result = mata::nft::compose(result, nfts[i], 1, 0, true, jump); }
			return std::pair{result.num_of_states(), checksum(result)};
		});
	}
	if (mode == "nft_det" || mode == "nft_compl") {
		const mata::nft::Nft aut{mata::nft::builder::parse_from_mata(std::filesystem::path{input})};
		if (mode == "nft_det") {
			return time_runs(reps, budget, [&] {
				const mata::nft::Nft dfa{mata::nft::determinize(aut)};
				return std::pair{dfa.num_of_states(), checksum(dfa)};
			});
		}
		mata::EnumAlphabet alphabet{aut.delta.get_used_symbols()};
		return time_runs(reps, budget, [&] {
			const mata::nft::Nft compl_aut{mata::nft::complement(aut, alphabet)};
			return std::pair{compl_aut.num_of_states(), checksum(compl_aut)};
		});
	}
	if (mode == "ta_det") {
		// input = "<states>:<seed>": a random TA over a: 0, b: 1, f: 2 with 2 rules per state and symbol.
		const size_t num_of_states{std::stoul(input.substr(0, input.find(':')))};
		std::mt19937 rng{static_cast<unsigned>(std::stoul(input.substr(input.find(':') + 1)))};
		mata::ta::Ta aut{num_of_states, mata::ta::RankedAlphabet{{0, 0}, {1, 1}, {2, 2}}};
		std::uniform_int_distribution<State> pick{0, static_cast<State>(num_of_states - 1)};
		for (State q = 0; q < num_of_states; ++q) {
			if (q % 3 == 0) { aut.final.insert(q); }
			if (q < 2) { aut.add_transition(0, q); }
			for (int k = 0; k < 2; ++k) {
				aut.add_transition(1, {pick(rng)}, q);
				aut.add_transition(2, {pick(rng), pick(rng)}, q);
			}
		}
		return time_runs(reps, budget, [&] {
			const mata::ta::Ta dta{aut.determinize()};
			Hasher h;
			h.mix(dta.num_of_states());
			for (const State q : dta.final) { h.mix(q); }
			for (State q = 0; q < dta.num_of_states(); ++q) {
				const auto& transitions = dta.delta[q];
				h.mix(transitions.size());
				for (const auto& transition : transitions) {
					h.mix(transition.symbol);
					h.mix(transition.children.size());
					for (const State child : transition.children) { h.mix(child); }
					h.mix(transition.target);
				}
			}
			return std::pair{dta.num_of_states(), h.h};
		});
	}
	std::cerr << "unknown mode " << mode << "\n";
	return 2;
}

int main(int argc, char** argv) {
	try {
		return run(argc, argv);
	} catch (const std::exception& e) {
		std::cerr << "ops: " << e.what() << "\n";
		return 2;
	}
}
