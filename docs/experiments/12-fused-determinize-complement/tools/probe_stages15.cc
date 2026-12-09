// Final attribution: replace the StateSet unordered_map with a bitmap-hashed table like StateSetTable
// (hash over 434-bit bitmap chunks). Time A: unordered_map<StateSet,State>; B: bitmap-hash table.
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/synchronized-symbol-post-iterator.hh"
#include <chrono>
#include <fstream>
#include <iostream>
#include <iterator>
#include <unordered_map>
using namespace mata::nfa;
using mata::Symbol;

// Bitmap-hash macrostate table: like StateSetTable in determinize.cc.
class BitmapTable {
  public:
	size_t size() const { return offsets_.size() - 1; }
	struct Key {
		const std::vector<uint64_t>* words;
		uint32_t hash;
	};
	Key key_of(const std::vector<uint64_t>& words) const {
		uint64_t h = words.size() * 0x9e'37'79'b9'7f'4a'7c'15ULL;
		for (uint64_t w : words) { h = (std::rotl(h, 23) ^ w) * 0x9e'37'79'b9'7f'4a'7c'15ULL; }
		const auto hash = static_cast<uint32_t>(mata::utils::hash_mix(h));
		__builtin_prefetch(&table_[hash & (table_.size() - 1)]);
		return Key{&words, hash};
	}
	std::pair<uint32_t, bool> find_or_insert(const Key& key) {
		const size_t slot_mask = table_.size() - 1;
		size_t slot = key.hash & slot_mask;
		for (; table_[slot].id != NO_ID; slot = (slot + 1) & slot_mask) {
			const Slot found = table_[slot];
			if (found.hash == key.hash && std::ranges::equal(store_[found.id], *key.words)) {
				return {found.id, false};
			}
		}
		const uint32_t id = static_cast<uint32_t>(size());
		store_.push_back(*key.words);
		offsets_.push_back(store_.size());
		table_[slot] = Slot{id, key.hash};
		if (2 * size() > table_.size()) { rehash(2 * table_.size()); }
		return {id, true};
	}
	void rehash(const size_t new_size) {
		std::vector<Slot> new_table{new_size, Slot{NO_ID, 0}};
		for (size_t i = 0; i < table_.size(); ++i) {
			if (table_[i].id != NO_ID) {
				size_t slot = table_[i].hash & (new_size - 1);
				while (new_table[slot].id != NO_ID) { slot = (slot + 1) & (new_size - 1); }
				new_table[slot] = table_[i];
			}
		}
		table_ = std::move(new_table);
	}

  private:
	static constexpr uint32_t NO_ID = std::numeric_limits<uint32_t>::max();

  public:
	struct Slot {
		uint32_t id;
		uint32_t hash;
	};
	std::vector<Slot> table_{1'024, Slot{NO_ID, 0}};
	std::vector<std::vector<uint64_t>> store_{};
	std::vector<size_t> offsets_{0};
};

int main(int argc, char** argv) {
	std::ifstream in{argv[1]};
	const std::string input{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
	mata::OnTheFlyAlphabet alphabet;
	mata::nfa::builder::BitvectorNfaReader reader;
	reader.add(input, true);
	Nfa aut{std::move(reader.build(&alphabet).back())};
	mata::utils::OrdVector<Symbol> symbols{aut.delta.get_used_symbols()};
	const size_t num_words{(aut.num_of_states() + 63) / 64};

	// B: bitmap table. Union = OR of per-state bitmaps. Convert each orig target set to bitmap.
	// Precompute per-state bitmap word.
	std::vector<std::pair<uint64_t, size_t>> state_bit(aut.num_of_states());
	for (State q{0}; q < aut.num_of_states(); ++q) { state_bit[q] = {uint64_t{1} << (q % 64), q / 64}; }

	for (int round{0}; round < 2; ++round) {
		auto t0{std::chrono::steady_clock::now()};
		BitmapTable table{};
		table.store_.reserve(20'000);
		std::vector<uint64_t> scratch(num_words, 0);
		std::vector<uint64_t> scratch2{};
		size_t union_cost{0};
		std::vector<std::pair<uint32_t, const std::vector<uint64_t>*>> worklist{};
		// initial
		scratch.assign(num_words, 0);
		for (State q : aut.initial) { scratch[state_bit[q].second] |= state_bit[q].first; }
		const auto [initial_id, ins]{table.find_or_insert(table.key_of(scratch))};
		worklist.emplace_back(initial_id, table.store_.data() + initial_id);
		// NOTE: store_ grows; pointer taken AFTER find_or_insert from store_ directly, valid until rehash pushes.
		// (Real code would need care; this probe only measures union+hash cost.)
		SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
		while (!worklist.empty()) {
			const auto [id, words_ptr]{worklist.back()};
			worklist.pop_back();
			// materialize macrostate as set of states for the sync iterator
			StateSet states{};
			const auto& ws{*words_ptr};
			for (size_t w{0}; w < ws.size(); ++w) {
				for (uint64_t bits{ws[w]}; bits != 0; bits &= bits - 1) {
					states.push_back(static_cast<State>(w * 64 + std::countr_zero(bits)));
				}
			}
			synchronized_iterator.reset();
			for (State q : states) { mata::utils::push_back(synchronized_iterator, aut.delta[q]); }
			while (synchronized_iterator.advance()) {
				const auto& symbol_posts = synchronized_iterator.get_current();
				Symbol current_symbol = (*symbol_posts.begin())->symbol;
				if (!symbols.contains(current_symbol)) { continue; }
				// Union via bitmaps of the ORIG targets? Not available directly: unify_targets gives StateSet.
				StateSet orig_targets{synchronized_iterator.unify_targets()};
				// Convert to bitmap (this is the cost the bitmap approach pays instead of sorting+hash of vectors).
				scratch.assign(num_words, 0);
				for (State q : orig_targets) { scratch[state_bit[q].second] |= state_bit[q].first; }
				const auto [tid, tins]{table.find_or_insert(table.key_of(scratch))};
				if (tins) { worklist.emplace_back(tid, table.store_.data() + tid); }
				++union_cost;
			}
		}
		auto t1{std::chrono::steady_clock::now()};
		std::cout << "bitmap-table " << std::chrono::duration<double>(t1 - t0).count() << " (" << table.size()
				  << " states, " << union_cost << " lookups)" << std::endl;
	}
	return 0;
}
