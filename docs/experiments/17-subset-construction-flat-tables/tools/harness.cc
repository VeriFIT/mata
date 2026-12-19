// Probe harness: dump a (mintermized) .mata NFA to a flat binary file, or time Mata's classical
// subset construction on such a file. The Rust port reads the same binary file.
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <iostream>
#include <string>
#include <unordered_set>
#include <vector>

#include <ankerl/unordered_dense.h>
#include <boost/unordered/unordered_flat_set.hpp>

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "utils.hh"

using namespace mata::nfa;

namespace {

void put(std::ofstream& out, uint32_t v) { out.write(reinterpret_cast<const char*>(&v), 4); }

int dump(const std::string& in, const std::string& out_path) {
	Nfa aut;
	mata::OnTheFlyAlphabet alphabet;
	if (load_automaton(in, aut, alphabet, true) != EXIT_SUCCESS) { return 2; }
	aut.trim();
	if (aut.is_deterministic()) {
		std::cout << "RESULT det\n";
		return 0;
	}
	std::ofstream out{out_path, std::ios::binary};
	if (!out) {
		std::cerr << "cannot open output file " << out_path << "\n";
		return 2;
	}
	const uint32_t n = static_cast<uint32_t>(aut.num_of_states());
	put(out, n);
	std::vector<State> init(aut.initial.begin(), aut.initial.end());
	std::ranges::sort(init);
	put(out, static_cast<uint32_t>(init.size()));
	for (State q : init) { put(out, q); }
	std::vector<State> fin(aut.final.begin(), aut.final.end());
	std::ranges::sort(fin);
	put(out, static_cast<uint32_t>(fin.size()));
	for (State q : fin) { put(out, q); }
	for (State q = 0; q < n; ++q) {
		if (q >= aut.delta.num_of_states()) {
			put(out, 0);
			continue;
		}
		const StatePost& sp = aut.delta[q];
		put(out, static_cast<uint32_t>(sp.size()));
		for (const SymbolPost& p : sp) {
			put(out, p.symbol);
			put(out, static_cast<uint32_t>(p.targets.size()));
			for (State t : p.targets) { put(out, t); }
		}
	}
	if (!out) {
		std::cerr << "cannot write output file " << out_path << "\n";
		return 2;
	}
	out.close();
	if (!out) {
		std::cerr << "cannot close output file " << out_path << "\n";
		return 2;
	}
	std::cout << "RESULT ok " << n << " " << aut.delta.num_of_transitions() << "\n";
	return 0;
}

Nfa load_flat(const std::string& path) {
	std::ifstream in{path, std::ios::binary};
	std::vector<uint32_t> w;
	uint32_t v;
	while (in.read(reinterpret_cast<char*>(&v), 4)) { w.push_back(v); }
	size_t i = 0;
	const uint32_t n = w[i++];
	Nfa aut{n};
	for (uint32_t k = w[i++]; k > 0; --k) { aut.initial.insert(w[i++]); }
	for (uint32_t k = w[i++]; k > 0; --k) { aut.final.insert(w[i++]); }
	for (State q = 0; q < n; ++q) {
		for (uint32_t np = w[i++]; np > 0; --np) {
			const mata::Symbol s = w[i++];
			for (uint32_t nt = w[i++]; nt > 0; --nt) { aut.delta.add(q, s, w[i++]); }
		}
	}
	return aut;
}

uint64_t checksum(const Nfa& dfa) {
	uint64_t h = 1'469'598'103'934'665'603ULL;
	auto mix = [&](uint64_t x) { h = (h ^ x) * 1'099'511'628'211ULL; };
	mix(dfa.num_of_states());
	for (State q : dfa.initial) { mix(q); }
	for (State q = 0; q < dfa.num_of_states(); ++q) {
		mix(dfa.final.contains(q) ? 1 : 0);
		if (q >= dfa.delta.num_of_states()) { continue; }
		for (const SymbolPost& p : dfa.delta[q]) {
			mix(p.symbol);
			for (State t : p.targets) { mix(t); }
		}
	}
	return h;
}

// Mirror of the Rust port's design in C++: macrostate arena, open-addressing (id, hash) table, plain
// vector-of-vectors result. Uses Mata's own input Delta and SynchronizedExistentialSymbolPostIterator.
struct Dfa {
	std::vector<std::vector<SymbolPost>> delta;
	mata::utils::SparseSet<State> final;
	State initial = 0;
};

struct LinTable {
	struct Slot {
		uint32_t id;
		uint64_t hash;
	};
	static constexpr uint32_t EMPTY = UINT32_MAX;
	std::vector<Slot> slots = std::vector<Slot>(16, Slot{EMPTY, 0});
	size_t size = 0;
	template <class Eq> uint32_t find(uint64_t h, Eq eq) const {
		const size_t mask = slots.size() - 1;
		for (size_t i = h & mask;; i = (i + 1) & mask) {
			const Slot& s = slots[i];
			if (s.id == EMPTY) { return EMPTY; }
			if (s.hash == h && eq(s.id)) { return s.id; }
		}
	}
	void insert(uint64_t h, uint32_t id) {
		if (2 * (size + 1) > slots.size()) {
			std::vector<Slot> old(slots.size() * 2, Slot{EMPTY, 0});
			old.swap(slots);
			for (const Slot& s : old) {
				if (s.id != EMPTY) { place(s.hash, s.id); }
			}
		}
		place(h, id);
		++size;
	}
	void place(uint64_t h, uint32_t id) {
		const size_t mask = slots.size() - 1;
		size_t i = h & mask;
		while (slots[i].id != EMPTY) { i = (i + 1) & mask; }
		slots[i] = Slot{id, h};
	}
};

Dfa determinize_mirror(const Nfa& aut) {
	Dfa res;
	std::vector<StateSet> sets;
	LinTable table;
	std::vector<State> worklist;
	StateSet init{aut.initial};
	res.delta.emplace_back();
	const uint64_t h0 = std::hash<StateSet>{}(init);
	if (aut.final.intersects_with(init)) { res.final.insert(0); }
	sets.push_back(std::move(init));
	table.insert(h0, 0);
	worklist.push_back(0);
	if (aut.delta.empty()) { return res; }
	mata::SynchronizedExistentialSymbolPostIterator it;
	while (!worklist.empty()) {
		const State s_res = worklist.back();
		worklist.pop_back();
		if (sets[s_res].empty()) { break; }
		it.reset();
		for (State q : sets[s_res]) { push_back(it, aut.delta[q]); }
		while (it.advance()) {
			const mata::Symbol symbol = (*it.get_current().begin())->symbol;
			StateSet target = it.unify_targets();
			const uint64_t h = std::hash<StateSet>{}(target);
			uint32_t t = table.find(h, [&](uint32_t id) { return sets[id] == target; });
			if (t == LinTable::EMPTY) {
				t = static_cast<uint32_t>(res.delta.size());
				res.delta.emplace_back();
				if (aut.final.intersects_with(target)) { res.final.insert(t); }
				sets.push_back(std::move(target));
				table.insert(h, t);
				worklist.push_back(t);
			}
			res.delta[s_res].emplace_back(symbol, t);
		}
	}
	return res;
}

// ---- Arena + pluggable table, Nfa result (what a Mata implementation must produce).
struct Probe {
	const StateSet* set;
	uint64_t hash;
	uint32_t id; ///< Id to insert under if the set is new.
};
struct Slot {
	uint32_t id;
	uint64_t hash;
	Slot(uint32_t i, uint64_t h) : id(i), hash(h) {}
	explicit Slot(const Probe& p) : id(p.id), hash(p.hash) {}
};
struct SlotHash {
	using is_transparent = void;
	using is_avalanching = void;
	size_t operator()(const Slot& s) const noexcept { return s.hash; }
	size_t operator()(const Probe& p) const noexcept { return p.hash; }
};
struct SlotEq {
	using is_transparent = void;
	const std::vector<StateSet>* sets;
	bool operator()(const Slot& a, const Slot& b) const noexcept { return a.id == b.id; }
	bool operator()(const Slot& a, const Probe& p) const noexcept {
		return a.hash == p.hash && (*sets)[a.id] == *p.set;
	}
	bool operator()(const Probe& p, const Slot& a) const noexcept { return (*this)(a, p); }
};

/// find-then-insert over a set of Slots; `Set` is any container with transparent find.
template <class Set> struct SetTable {
	Set set;
	explicit SetTable(const std::vector<StateSet>& sets) : set(0, SlotHash{}, SlotEq{&sets}) {}
	std::pair<uint32_t, bool> find_or_insert(uint64_t h, const StateSet& s, uint32_t id) {
		auto it = set.find(Probe{&s, h, id});
		if (it != set.end()) { return {it->id, false}; }
		set.insert(Slot{id, h});
		return {id, true};
	}
};
/// Boost.Unordered heterogeneous insert: one probe for hit and miss.
struct BoostTable1 {
	boost::unordered_flat_set<Slot, SlotHash, SlotEq> set;
	explicit BoostTable1(const std::vector<StateSet>& sets) : set(0, SlotHash{}, SlotEq{&sets}) {}
	std::pair<uint32_t, bool> find_or_insert(uint64_t h, const StateSet& s, uint32_t id) {
		auto [it, inserted] = set.insert(Probe{&s, h, id});
		return {it->id, inserted};
	}
};
struct LinAdapter {
	LinTable t;
	const std::vector<StateSet>& sets;
	explicit LinAdapter(const std::vector<StateSet>& s) : sets(s) {}
	std::pair<uint32_t, bool> find_or_insert(uint64_t h, const StateSet& s, uint32_t id) {
		const uint32_t found = t.find(h, [&](uint32_t i) { return sets[i] == s; });
		if (found != LinTable::EMPTY) { return {found, false}; }
		t.insert(h, id);
		return {id, true};
	}
};
using StdTable = SetTable<std::unordered_set<Slot, SlotHash, SlotEq>>;
using BoostTable = SetTable<boost::unordered_flat_set<Slot, SlotHash, SlotEq>>;
using AnkerlTable = SetTable<ankerl::unordered_dense::set<Slot, SlotHash, SlotEq>>;

template <class Table, bool BUFFER> Nfa determinize_arena(const Nfa& aut) {
	Nfa res;
	std::vector<StateSet> sets;
	Table table{sets};
	std::vector<State> worklist;
	StateSet init{aut.initial};
	const State init_res = res.add_state();
	res.initial.insert(init_res);
	const uint64_t h0 = std::hash<StateSet>{}(init);
	if (aut.final.intersects_with(init)) { res.final.insert(init_res); }
	sets.push_back(std::move(init));
	table.find_or_insert(h0, sets.back(), init_res);
	worklist.push_back(init_res);
	if (aut.delta.empty()) { return res; }
	mata::SynchronizedExistentialSymbolPostIterator it;
	StatePost buffer;
	while (!worklist.empty()) {
		const State s_res = worklist.back();
		worklist.pop_back();
		if (sets[s_res].empty()) { break; }
		it.reset();
		for (State q : sets[s_res]) { push_back(it, aut.delta[q]); }
		while (it.advance()) {
			const mata::Symbol symbol = (*it.get_current().begin())->symbol;
			StateSet target = it.unify_targets();
			const uint64_t h = std::hash<StateSet>{}(target);
			const auto [t, inserted] = table.find_or_insert(h, target, static_cast<uint32_t>(res.num_of_states()));
			if (inserted) {
				res.add_state();
				if (aut.final.intersects_with(target)) { res.final.insert(t); }
				sets.push_back(std::move(target));
				worklist.push_back(t);
			}
			if constexpr (BUFFER) {
				buffer.emplace_back(symbol, t);
			} else {
				res.delta.mutable_state_post(s_res).emplace_back(symbol, t);
			}
		}
		if constexpr (BUFFER) {
			StatePost& post = res.delta.mutable_state_post(s_res);
			post = std::move(buffer);
			buffer = StatePost{};
		}
	}
	return res;
}

uint64_t checksum(const Dfa& dfa, size_t& trans) {
	uint64_t h = 1'469'598'103'934'665'603ULL;
	auto mix = [&](uint64_t x) { h = (h ^ x) * 1'099'511'628'211ULL; };
	trans = 0;
	mix(dfa.delta.size());
	mix(dfa.initial);
	for (State q = 0; q < dfa.delta.size(); ++q) {
		mix(dfa.final.contains(q) ? 1 : 0);
		for (const SymbolPost& p : dfa.delta[q]) {
			mix(p.symbol);
			for (State t : p.targets) {
				mix(t);
				++trans;
			}
		}
	}
	return h;
}

template <class Run> int bench(const std::string& path, int reps, double budget_s, Run run, bool as_dfa = false) {
	const Nfa aut = as_dfa ? mata::nfa::determinize(load_flat(path)) : load_flat(path);
	std::vector<double> times;
	uint64_t sum = 0;
	size_t states = 0, trans = 0;
	const auto start_all = std::chrono::steady_clock::now();
	for (int r = 0; r < reps + 1; ++r) {
		const auto t0 = std::chrono::steady_clock::now();
		auto dfa = run(aut);
		const auto t1 = std::chrono::steady_clock::now();
		if (r == 0) {
			if constexpr (std::is_same_v<decltype(dfa), Nfa>) {
				sum = checksum(dfa);
				states = dfa.num_of_states();
				trans = dfa.delta.num_of_transitions();
			} else {
				sum = checksum(dfa, trans);
				states = dfa.delta.size();
			}
		} else {
			times.push_back(std::chrono::duration<double>(t1 - t0).count());
		}
		if (std::chrono::duration<double>(t1 - start_all).count() > budget_s && !times.empty()) { break; }
	}
	std::ranges::sort(times);
	std::printf(
		"RESULT %zu %zu %016llx %.9f %.9f %zu\n", states, trans, static_cast<unsigned long long>(sum), times.front(),
		times[times.size() / 2], times.size()
	);
	return 0;
}

} // namespace

int main(int argc, char** argv) {
	const std::string mode = argv[1];
	if (mode == "dump") { return dump(argv[2], argv[3]); }
	const int reps = std::stoi(argv[3]);
	const double budget = std::stod(argv[4]);
	if (mode == "mirror") { return bench(argv[2], reps, budget, determinize_mirror); }
	if (mode == "a_std") { return bench(argv[2], reps, budget, determinize_arena<StdTable, true>); }
	if (mode == "a_lin") { return bench(argv[2], reps, budget, determinize_arena<LinAdapter, false>); }
	if (mode == "a_lin_buf") { return bench(argv[2], reps, budget, determinize_arena<LinAdapter, true>); }
	if (mode == "a_boost") { return bench(argv[2], reps, budget, determinize_arena<BoostTable, true>); }
	if (mode == "a_boost1") { return bench(argv[2], reps, budget, determinize_arena<BoostTable1, true>); }
	if (mode == "a_ankerl") { return bench(argv[2], reps, budget, determinize_arena<AnkerlTable, true>); }
	if (mode == "dfa") {
		return bench(argv[2], reps, budget, [](const Nfa& a) { return algorithms::determinize_classical(a); }, true);
	}
	return bench(argv[2], reps, budget, [](const Nfa& a) { return algorithms::determinize_classical(a); });
}
