#include <algorithm>
#include <cstdint>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using mata::Alphabet;
using mata::AlphabetLevels;
using mata::EnumAlphabet;
using mata::Level;
using mata::OnTheFlyAlphabet;
using mata::Symbol;
using mata::nft::DONT_CARE;
using mata::nft::JumpMode;
using mata::nft::Nft;
using mata::nft::State;

namespace {

JumpMode jump_mode(const unsigned char mode) {
	if (mode == 0) { return JumpMode::RepeatSymbol; }
	if (mode == 1) { return JumpMode::AppendDontCares; }
	return JumpMode::NoJump;
}

/// The ordinary symbols used on transitions, sorted and distinct.
std::vector<Symbol> ordinary_used(const Nft& aut) {
	const auto used{aut.delta.get_used_symbols()};
	std::vector<Symbol> symbols{used.begin(), used.end()};
	symbols.erase(
		std::remove_if(symbols.begin(), symbols.end(), [](const Symbol symbol) { return symbol >= DONT_CARE; }),
		symbols.end()
	);
	return symbols;
}

std::vector<Symbol> ordinary_used(const Nft& lhs, const Nft& rhs) {
	std::vector<Symbol> symbols{ordinary_used(lhs)};
	const std::vector<Symbol> other{ordinary_used(rhs)};
	symbols.insert(symbols.end(), other.begin(), other.end());
	std::ranges::sort(symbols);
	symbols.erase(std::ranges::unique(symbols).begin(), symbols.end());
	return symbols;
}

std::string name_of(const Symbol symbol) {
	if (symbol == mata::EPSILON) { return "<eps>"; }
	if (symbol == DONT_CARE) { return "<dntcr>"; }
	return "s" + std::to_string(symbol);
}

/// Deterministic per-level alphabets: level 1 has its own alphabet starting at 5, every other level shares
/// one starting at 0. Both name every used symbol; the shared one also names two unused symbols.
std::shared_ptr<AlphabetLevels> make_levels(const Nft& aut) {
	auto outer{std::make_shared<OnTheFlyAlphabet>()};
	auto middle{std::make_shared<OnTheFlyAlphabet>(5)};
	for (const Symbol symbol : ordinary_used(aut)) { outer->add_new_symbol(name_of(symbol)); }
	outer->add_new_symbol("unused0");
	outer->add_new_symbol("unused1");
	for (const Symbol symbol : ordinary_used(aut)) { middle->add_new_symbol(name_of(symbol)); }
	std::vector<std::shared_ptr<Alphabet>> slots;
	for (Level level{0}; level < aut.levels.num_of_levels; ++level) {
		slots.push_back(
			level == 1 ? std::static_pointer_cast<Alphabet>(middle) : std::static_pointer_cast<Alphabet>(outer)
		);
	}
	return std::make_shared<AlphabetLevels>(std::move(slots));
}

/// The explicit alphabet of kind 1 (used symbols plus two unused ones) or kind 2 (used symbols without the
/// largest), empty when kind is 2 and nothing is used.
EnumAlphabet decision_alphabet(const Nft& lhs, const Nft& rhs, const unsigned char kind) {
	std::vector<Symbol> symbols{ordinary_used(lhs, rhs)};
	if (kind == 1) {
		const Symbol base{symbols.empty() ? 0 : symbols.back() + 1};
		symbols.push_back(base);
		symbols.push_back(base + 1);
	} else if (kind == 2 && !symbols.empty()) {
		symbols.pop_back();
	}
	return EnumAlphabet{mata::utils::OrdVector<Symbol>{symbols}};
}

void push_symbols(std::vector<uint32_t>& out, const mata::utils::OrdVector<Symbol>& symbols) {
	out.push_back(static_cast<uint32_t>(symbols.size()));
	out.insert(out.end(), symbols.begin(), symbols.end());
}

} // namespace

extern "C" {

uint32_t* mcb_nft_encode_word(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			OnTheFlyAlphabet alphabet;
			mata::WordName names;
			for (const Symbol symbol : ordinary_used(*aut)) {
				names.push_back(name_of(symbol));
				alphabet.translate_symb(names.back());
			}
			names.push_back(name_of(mata::EPSILON));
			names.push_back(name_of(DONT_CARE));
			const auto run{mata::nft::encode_word(&alphabet, names)};
			*len = run.word.size();
			auto* words = new uint32_t[*len];
			std::ranges::copy(run.word, words);
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

std::string* mcb_nft_alphabet_mutations() {
	return guarded(
		[] {
			std::ostringstream out;
			out << mata::quote_symbol_name("") << ' ' << mata::quote_symbol_name("a b") << ' '
				<< mata::quote_symbol_name("a\vb") << ' ' << mata::quote_symbol_name("plain") << '\n';
			EnumAlphabet finite{mata::utils::OrdVector<Symbol>{4, 2, 4}};
			out << finite.get_next_value() << '\n';
			finite.add_new_symbol(7);
			out << finite.get_next_value() << ' ' << finite.get_complement({2, 7}).at(0) << ' '
				<< finite.reverse_translate_symbol(4) << '\n';
			finite.erase(7);
			out << finite.get_next_value() << '\n';
			finite.clear();
			out << finite.empty() << ' ' << finite.get_next_value() << '\n';
			finite.update_next_symbol_value(7);
			out << finite.erase(7) << ' ' << finite.get_next_value() << ' '
				<< EnumAlphabet{mata::utils::OrdVector<Symbol>{2}}.get_complement({2, 0, 1}).size() << '\n';

			OnTheFlyAlphabet named{3};
			named.add_new_symbol("first");
			named.add_new_symbol("alias", 3);
			named.add_new_symbol("last", 5);
			out << named.reverse_translate_symbol(3) << ' ' << named.get_complement({3}).at(0) << '\n';
			named.erase(3);
			out << named.reverse_translate_symbol(3) << ' ' << named.get_next_value() << '\n';
			named.erase(3);
			named.erase(5);
			out << named.get_next_value() << ' ' << named << '\n';
			Nft source{mata::nfa::Nfa{2}, 2};
			source.delta.add(0, 7, 1);
			auto created{mata::nft::create_alphabet(source)};
			out << created.reverse_translate_symbol(7) << ' ' << created.erase(7) << '\n';

			auto zero{std::make_shared<OnTheFlyAlphabet>()};
			zero->translate_symb("zero");
			std::vector<std::shared_ptr<Alphabet>> slots{
				zero, nullptr, std::make_shared<EnumAlphabet>(mata::utils::OrdVector<Symbol>{2})
			};
			AlphabetLevels levels{slots};
			out << levels.empty(std::nullopt) << ' ' << levels.reverse_translate_symbol(0, 0) << ' '
				<< levels.get_complement({}, 2).at(0) << '\n';
			levels.set_global_mode(2);
			levels.clear(std::nullopt);
			out << levels.size() << ' ' << levels.empty(std::nullopt) << '\n';
			levels.set_multi_level_mode();
			try {
				levels.for_level(1);
			} catch (const std::runtime_error& error) { out << error.what() << '\n'; }
			AlphabetLevels empty_global;
			empty_global.set_global_mode();
			try {
				empty_global.for_level();
			} catch (const std::runtime_error& error) { out << error.what() << '\n'; }
			return new std::string(out.str());
		},
		static_cast<std::string*>(nullptr)
	);
}

Nft* mcb_nft_add_transition_named(const Nft* aut, const bool explicit_alphabet) {
	return boxed_nft([&] {
		const auto alphabets{make_levels(*aut)};
		Nft result{aut->delta.num_of_states(), aut->initial, aut->final, aut->levels, alphabets};
		OnTheFlyAlphabet explicit_{7};
		for (State source{0}; source < aut->delta.num_of_states(); ++source) {
			for (const auto& post : aut->delta[source]) {
				for (const State target : post.targets) {
					result.add_transition(
						source, name_of(post.symbol), target, explicit_alphabet ? &explicit_ : nullptr
					);
				}
			}
		}
		return result;
	});
}

uint32_t* mcb_nft_symbols_to_work_with(const Nft* aut, size_t* len) {
	return guarded(
		[&] {
			Nft copy{*aut};
			copy.alphabets = make_levels(*aut);
			std::vector<uint32_t> out;
			for (Level level{0}; level < aut->levels.num_of_levels; ++level) {
				push_symbols(out, copy.get_symbols_to_work_with(nullptr, level));
			}
			auto global{std::make_shared<OnTheFlyAlphabet>()};
			for (const Symbol symbol : ordinary_used(*aut)) { global->add_new_symbol(name_of(symbol)); }
			copy.alphabets = std::make_shared<AlphabetLevels>(global);
			push_symbols(out, copy.get_symbols_to_work_with(nullptr, std::nullopt));
			const EnumAlphabet explicit_{decision_alphabet(*aut, *aut, 1)};
			push_symbols(out, copy.get_symbols_to_work_with(&explicit_, 0));
			copy.alphabets = nullptr;
			push_symbols(out, copy.get_symbols_to_work_with(nullptr, std::nullopt));
			const OnTheFlyAlphabet created{mata::nft::create_alphabet(*aut)};
			push_symbols(out, created.get_alphabet_symbols());
			auto* words = new uint32_t[out.size()];
			std::ranges::copy(out, words);
			*len = out.size();
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

uint32_t* mcb_nft_create_alphabet(const Nft* lhs, const Nft* rhs, size_t* len) {
	return guarded(
		[&] {
			const OnTheFlyAlphabet created{mata::nft::create_alphabet(*lhs, *rhs)};
			const auto symbols{created.get_alphabet_symbols()};
			std::vector<uint32_t> out{static_cast<uint32_t>(symbols.size())};
			out.insert(out.end(), symbols.begin(), symbols.end());
			auto* words = new uint32_t[out.size()];
			std::ranges::copy(out, words);
			*len = out.size();
			return words;
		},
		static_cast<uint32_t*>(nullptr)
	);
}

int mcb_nft_is_included_alphabet(
	const Nft* lhs, const Nft* rhs, const unsigned char mode, const bool naive, const unsigned char alphabet
) {
	return guarded(
		[&] {
			const EnumAlphabet explicit_{decision_alphabet(*lhs, *rhs, alphabet)};
			const mata::ParameterMap params{{"algorithm", naive ? "naive" : "antichains"}};
			return mata::nft::is_included(
					   *lhs, *rhs, nullptr, alphabet == 0 ? nullptr : &explicit_, jump_mode(mode), params
				   )
					   ? 1
					   : 0;
		},
		-1
	);
}

int mcb_nft_are_equivalent_alphabet(
	const Nft* lhs, const Nft* rhs, const unsigned char mode, const bool naive, const unsigned char alphabet
) {
	return guarded(
		[&] {
			const EnumAlphabet explicit_{decision_alphabet(*lhs, *rhs, alphabet)};
			const mata::ParameterMap params{{"algorithm", naive ? "naive" : "antichains"}};
			return mata::nft::are_equivalent(*lhs, *rhs, alphabet == 0 ? nullptr : &explicit_, jump_mode(mode), params)
					   ? 1
					   : 0;
		},
		-1
	);
}

} // extern "C"
