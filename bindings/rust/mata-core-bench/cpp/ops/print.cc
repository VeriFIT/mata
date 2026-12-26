#include <algorithm>
#include <exception>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "mata/alphabet.hh"
#include "nft-glue.hh"

using mata::AlphabetLevels;
using mata::EnumAlphabet;
using mata::IntAlphabet;
using mata::Level;
using mata::OnTheFlyAlphabet;
using mata::Symbol;
using mata::nft::DONT_CARE;

namespace {

template <typename Aut> std::vector<Symbol> ordinary_used(const Aut& aut) {
	const auto used{aut.delta.get_used_symbols()};
	std::vector<Symbol> symbols{used.begin(), used.end()};
	symbols.erase(
		std::remove_if(symbols.begin(), symbols.end(), [](const Symbol symbol) { return symbol >= DONT_CARE; }),
		symbols.end()
	);
	return symbols;
}

std::string name_of(const Symbol symbol) {
	switch (symbol) {
		case 0:
			return "";
		case 1:
			return "foo bar";
		case 2:
			return "#";
		case 3:
			return "a|b";
		case 4:
			return "(x)";
		case 5:
			return "x\"y";
		case 6:
			return "@at";
		case 7:
			return "%p";
		case 8:
			return "!";
		case 9:
			return "&";
		case 10:
			return "|";
		case 11:
			return "a@b";
		case 12:
			return "a%b";
		case 13:
			return "q5";
		case 14:
			return "n5";
		case 15:
			return "trailing\\";
		case 16:
			return "back\\slash";
		case 17:
			return "line\nbreak";
		case 18:
			return "vertical\vtab";
		default:
			return "s" + std::to_string(symbol);
	}
}

template <typename Aut> OnTheFlyAlphabet make_alphabet(const Aut& aut) {
	OnTheFlyAlphabet alphabet{};
	for (const Symbol symbol : ordinary_used(aut)) { alphabet.add_new_symbol(name_of(symbol), symbol); }
	return alphabet;
}

template <typename Aut> EnumAlphabet make_enum(const Aut& aut, const bool complete) {
	std::vector<Symbol> symbols{ordinary_used(aut)};
	if (!complete && !symbols.empty()) { symbols.pop_back(); }
	return EnumAlphabet{mata::utils::OrdVector<Symbol>{symbols}};
}

std::shared_ptr<AlphabetLevels> make_levels(const Nft& aut) {
	auto outer{std::make_shared<OnTheFlyAlphabet>()};
	auto middle{std::make_shared<OnTheFlyAlphabet>(5)};
	for (const Symbol symbol : ordinary_used(aut)) { outer->add_new_symbol(name_of(symbol), symbol); }
	outer->add_new_symbol("unused0");
	outer->add_new_symbol("unused1");
	for (const Symbol symbol : ordinary_used(aut)) { middle->add_new_symbol(name_of(symbol), symbol); }
	std::vector<std::shared_ptr<mata::Alphabet>> slots;
	for (Level level{0}; level < aut.levels.num_of_levels; ++level) { slots.push_back(level == 1 ? middle : outer); }
	return std::make_shared<AlphabetLevels>(std::move(slots));
}

template <typename F> std::string* text_or_error(F&& f, int* const failed) noexcept {
	*failed = 0;
	try {
		return new std::string(std::forward<F>(f)());
	} catch (const std::exception& error) {
		*failed = 1;
		return new std::string(error.what());
	}
}

template <typename F>
std::string nfa_dot_with(
	const Nfa* const aut,
	F&& make_alphabet,
	const int decode_ascii_chars,
	const int use_intervals,
	const int max_label_length
) {
	auto alphabet{std::forward<F>(make_alphabet)()};
	std::ostringstream output;
	aut->print_to_dot(output, decode_ascii_chars != 0, use_intervals != 0, max_label_length, &alphabet);
	return output.str();
}

template <typename F> std::string nfa_mata_with(const Nfa* const aut, F&& make_alphabet) {
	auto alphabet{std::forward<F>(make_alphabet)()};
	std::ostringstream output;
	aut->print_to_mata(output, &alphabet);
	return output.str();
}

} // namespace

extern "C" {

// Without an alphabet: the automata of the flat encoding have none, so symbols print as numbers.
std::string* mcb_print_to_dot(
	const Nfa* aut, const int decode_ascii_chars, const int use_intervals, const int max_label_length
) {
	return guarded(
		[&] {
			return new std::string(aut->print_to_dot(decode_ascii_chars != 0, use_intervals != 0, max_label_length));
		},
		static_cast<std::string*>(nullptr)
	);
}

std::string* mcb_print_to_mata(const Nfa* aut) {
	return guarded([&] { return new std::string(aut->print_to_mata()); }, static_cast<std::string*>(nullptr));
}

std::string* mcb_print_to_dot_alphabet(
	const Nfa* const aut,
	const int kind,
	const int decode_ascii_chars,
	const int use_intervals,
	const int max_label_length,
	int* const failed
) {
	return text_or_error(
		[&] {
			switch (kind) {
				case 0:
					return nfa_dot_with(
						aut, [&] { return make_alphabet(*aut); }, decode_ascii_chars, use_intervals, max_label_length
					);
				case 1:
					return nfa_dot_with(
						aut, [&] { return make_enum(*aut, true); }, decode_ascii_chars, use_intervals, max_label_length
					);
				case 2:
					return nfa_dot_with(
						aut, [&] { return make_enum(*aut, false); }, decode_ascii_chars, use_intervals, max_label_length
					);
				default:
					return nfa_dot_with(
						aut, [] { return IntAlphabet{}; }, decode_ascii_chars, use_intervals, max_label_length
					);
			}
		},
		failed
	);
}

std::string* mcb_print_to_mata_alphabet(const Nfa* const aut, const int kind, int* const failed) {
	return text_or_error(
		[&] {
			switch (kind) {
				case 0:
					return nfa_mata_with(aut, [&] { return make_alphabet(*aut); });
				case 1:
					return nfa_mata_with(aut, [&] { return make_enum(*aut, true); });
				case 2:
					return nfa_mata_with(aut, [&] { return make_enum(*aut, false); });
				default:
					return nfa_mata_with(aut, [] { return IntAlphabet{}; });
			}
		},
		failed
	);
}

std::string* mcb_nft_print_to_dot(
	const Nft* aut, const int decode_ascii_chars, const int use_intervals, const int max_label_length
) {
	return guarded(
		[&] {
			return new std::string(aut->print_to_dot(decode_ascii_chars != 0, use_intervals != 0, max_label_length));
		},
		static_cast<std::string*>(nullptr)
	);
}

std::string* mcb_nft_print_to_mata(const Nft* aut) {
	return guarded([&] { return new std::string(aut->print_to_mata()); }, static_cast<std::string*>(nullptr));
}

std::string* mcb_nft_print_to_dot_alphabet(
	const Nft* const aut,
	const int kind,
	const int decode_ascii_chars,
	const int use_intervals,
	const int max_label_length,
	int* const failed
) {
	return text_or_error(
		[&] {
			Nft copy{*aut};
			copy.alphabets = make_levels(copy);
			auto print = [&](mata::Alphabet* const explicit_alphabet) {
				std::ostringstream output;
				copy.print_to_dot(
					output, decode_ascii_chars != 0, use_intervals != 0, max_label_length, explicit_alphabet
				);
				return output.str();
			};
			switch (kind) {
				case 1: {
					OnTheFlyAlphabet alphabet{make_alphabet(copy)};
					return print(&alphabet);
				}
				case 2: {
					EnumAlphabet alphabet{make_enum(copy, true)};
					return print(&alphabet);
				}
				case 3: {
					EnumAlphabet alphabet{make_enum(copy, false)};
					return print(&alphabet);
				}
				case 4: {
					IntAlphabet alphabet{};
					return print(&alphabet);
				}
				default:
					return print(nullptr);
			}
		},
		failed
	);
}

std::string* mcb_nft_print_to_mata_alphabet(const Nft* const aut, const int kind, int* const failed) {
	return text_or_error(
		[&] {
			Nft copy{*aut};
			if (kind == 0) {
				copy.alphabets = make_levels(copy);
			} else {
				std::shared_ptr<mata::Alphabet> alphabet;
				if (kind == 1) {
					alphabet = std::make_shared<EnumAlphabet>(make_enum(copy, true));
				} else if (kind == 2) {
					alphabet = std::make_shared<EnumAlphabet>(make_enum(copy, false));
				} else {
					alphabet = std::make_shared<IntAlphabet>();
				}
				copy.alphabets = std::make_shared<AlphabetLevels>(alphabet);
			}
			std::ostringstream output;
			copy.print_to_mata(output);
			return output.str();
		},
		failed
	);
}

} // extern "C"
