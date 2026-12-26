#include <cstdint>
#include <cstring>
#include <optional>
#include <string>
#include <vector>

#include "glue.hh"
#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/builder.hh"

using mata::EPSILON;
using mata::Symbol;
using mata::Word;
using mata::nfaintv::Interval;
using mata::nfaintv::NfaIntv;

namespace {

template <typename F> std::string* text(F&& f) noexcept {
	return guarded([&] { return new std::string(std::forward<F>(f)()); }, static_cast<std::string*>(nullptr));
}

template <typename F> std::string* unary(const Nfa* aut, F&& f) noexcept {
	return text([&] { return mata::nfaintv::print_to_mata(f(NfaIntv::from_nfa(*aut))); });
}

template <typename F> std::string* binary(const Nfa* lhs, const Nfa* rhs, F&& f) noexcept {
	return text([&] { return mata::nfaintv::print_to_mata(f(NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs))); });
}

template <typename F> int32_t decision(F&& f) noexcept {
	return guarded([&] { return f() ? 1 : 0; }, -1);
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

std::vector<uint32_t> optional_word(const std::optional<Word>& word) {
	if (!word.has_value()) { return {0}; }
	std::vector<uint32_t> out{1};
	out.insert(out.end(), word->begin(), word->end());
	return out;
}

std::string words_text(const NfaIntv& aut) {
	std::string result{};
	for (const auto& word : aut.get_words(3)) {
		for (const Interval interval : word) {
			result += std::to_string(interval.lo) + ":" + std::to_string(interval.hi) + " ";
		}
		result += "\n";
	}
	return result;
}

constexpr std::string_view PARSE_FIXTURE{R"(@NFA-intervals
%Alphabet-utf
%Initial q0
%Final q2
q0 [a-c] | <eps> q1
q1 [^a-c] q2
)"};

} // namespace

extern "C" {

std::string* mcb_nfaintv_print(const Nfa* aut) {
	return text([&] { return mata::nfaintv::print_to_mata(NfaIntv::from_nfa(*aut)); });
}

std::string* mcb_nfaintv_parse(const Nfa*) {
	return text([&] {
		return mata::nfaintv::print_to_mata(mata::nfaintv::builder::parse_from_mata(std::string{PARSE_FIXTURE}));
	});
}

std::string* mcb_nfaintv_random(const Nfa*) {
	return text([&] {
		return mata::nfaintv::print_to_mata(
			mata::nfaintv::builder::create_random_nfa_tabakov_vardi(12, 3, 0.4, 0.25, 19)
		);
	});
}

std::string* mcb_nfaintv_dot(const Nfa* aut) {
	return text([&] { return NfaIntv::from_nfa(*aut).print_to_dot(true, true, -1); });
}

std::string* mcb_nfaintv_regex(const Nfa* aut, int32_t* failed) {
	try {
		*failed = 0;
		return new std::string(NfaIntv::from_nfa(*aut).print_to_regex());
	} catch (const std::exception& error) {
		*failed = 1;
		return new std::string(error.what());
	}
}

std::string* mcb_nfaintv_determinize(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::determinize(a); });
}

std::string* mcb_nfaintv_minimize(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::algorithms::minimize_brzozowski(a); });
}

std::string* mcb_nfaintv_minimize_auto(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::minimize(a); });
}

std::string* mcb_nfaintv_reduce(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::reduce(a); });
}

static std::string* residual(const Nfa* aut, const char* type, const char* direction) {
	return unary(aut, [&](const NfaIntv& a) {
		return mata::nfaintv::reduce(
			a, nullptr, mata::ParameterMap{{"algorithm", "residual"}, {"type", type}, {"direction", direction}}
		);
	});
}

std::string* mcb_nfaintv_reduce_residual_after_forward(const Nfa* aut) { return residual(aut, "after", "forward"); }

std::string* mcb_nfaintv_reduce_residual_after_backward(const Nfa* aut) { return residual(aut, "after", "backward"); }

std::string* mcb_nfaintv_reduce_residual_with_forward(const Nfa* aut) { return residual(aut, "with", "forward"); }

std::string* mcb_nfaintv_reduce_residual_with_backward(const Nfa* aut) { return residual(aut, "with", "backward"); }

std::string* mcb_nfaintv_minimize_hopcroft(const Nfa* aut, int32_t* failed) noexcept {
	try {
		*failed = 0;
		return new std::string(
			mata::nfaintv::print_to_mata(mata::nfaintv::algorithms::minimize_hopcroft(NfaIntv::from_nfa(*aut)))
		);
	} catch (const std::exception& ex) {
		*failed = 1;
		return new std::string(ex.what());
	}
}

std::string* mcb_nfaintv_complement(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::complement(a, std::vector<Interval>{{0, 4}}); });
}

std::string* mcb_nfaintv_complete(const Nfa* aut) {
	return unary(aut, [](NfaIntv a) {
		a.make_complete(std::vector<Interval>{{0, 4}});
		return a;
	});
}

std::string* mcb_nfaintv_revert(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::revert(a); });
}

std::string* mcb_nfaintv_trim(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::trim(a); });
}

std::string* mcb_nfaintv_remove_epsilon(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::remove_epsilon(a); });
}

std::string* mcb_nfaintv_power(const Nfa* aut) {
	return unary(aut, [](const NfaIntv& a) { return mata::nfaintv::concatenate_nth_power(a, 3); });
}

std::string* mcb_nfaintv_words(const Nfa* aut) {
	return text([&] { return words_text(NfaIntv::from_nfa(*aut)); });
}

uint32_t* mcb_nfaintv_get_word(const Nfa* aut, size_t* len) {
	return words_out([&] { return optional_word(NfaIntv::from_nfa(*aut).get_word()); }, len);
}

uint32_t* mcb_nfaintv_get_shortest_word(const Nfa* aut, size_t* len) {
	return words_out([&] { return optional_word(NfaIntv::from_nfa(*aut).get_shortest_word()); }, len);
}

uint32_t* mcb_nfaintv_complement_word(const Nfa* aut, size_t* len) {
	return words_out(
		[&] { return optional_word(NfaIntv::from_nfa(*aut).get_word_from_complement(std::vector<Interval>{{0, 4}})); },
		len
	);
}

uint32_t* mcb_nfaintv_read_word(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			const auto states = NfaIntv::from_nfa(*aut).read_word(Word{1}, true);
			return std::vector<uint32_t>{states.begin(), states.end()};
		},
		len
	);
}

int32_t mcb_nfaintv_member(const Nfa* aut) {
	return decision([&] { return NfaIntv::from_nfa(*aut).is_in_lang(Word{1}, true); });
}

int32_t mcb_nfaintv_minimal(const Nfa* aut) {
	return decision([&] { return NfaIntv::from_nfa(*aut).is_minimal(); });
}

int32_t mcb_nfaintv_prefix(const Nfa* aut) {
	return decision([&] { return NfaIntv::from_nfa(*aut).is_in_lang_prefix(Word{1, 2}, true); });
}

int32_t mcb_nfaintv_universal(const Nfa* aut) {
	return decision([&] { return NfaIntv::from_nfa(*aut).is_universal(std::vector<Interval>{{0, 4}}); });
}

int32_t mcb_nfaintv_universal_naive(const Nfa* aut) {
	return decision([&] {
		return NfaIntv::from_nfa(*aut).is_universal(std::vector<Interval>{{0, 4}}, nullptr, {{"algorithm", "naive"}});
	});
}

uint32_t* mcb_nfaintv_universal_cex(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			auto a = NfaIntv::from_nfa(*aut);
			mata::Run cex;
			const bool universal = a.is_universal(std::vector<Interval>{{0, 4}}, &cex, {{"algorithm", "antichains"}});
			std::vector<uint32_t> out{static_cast<uint32_t>(universal)};
			if (!universal) { out.insert(out.end(), cex.word.begin(), cex.word.end()); }
			return out;
		},
		len
	);
}

uint32_t* mcb_nfaintv_universal_naive_cex(const Nfa* aut, size_t* len) {
	return words_out(
		[&] {
			auto a = NfaIntv::from_nfa(*aut);
			mata::Run cex;
			const bool universal = a.is_universal(std::vector<Interval>{{0, 4}}, &cex, {{"algorithm", "naive"}});
			std::vector<uint32_t> out{static_cast<uint32_t>(universal)};
			if (!universal) { out.insert(out.end(), cex.word.begin(), cex.word.end()); }
			return out;
		},
		len
	);
}

uint64_t mcb_nfaintv_num_transitions(const Nfa* aut) {
	return guarded([&] { return NfaIntv::from_nfa(*aut).delta.num_of_transitions(); }, uint64_t{0});
}

std::string* mcb_nfaintv_union(const Nfa* lhs, const Nfa* rhs) {
	return binary(lhs, rhs, [](const NfaIntv& a, const NfaIntv& b) { return mata::nfaintv::union_nondet(a, b); });
}

std::string* mcb_nfaintv_concatenate(const Nfa* lhs, const Nfa* rhs) {
	return binary(lhs, rhs, [](const NfaIntv& a, const NfaIntv& b) { return mata::nfaintv::concatenate(a, b); });
}

std::string* mcb_nfaintv_intersection(const Nfa* lhs, const Nfa* rhs) {
	return binary(lhs, rhs, [](const NfaIntv& a, const NfaIntv& b) { return mata::nfaintv::intersection(a, b); });
}

std::string* mcb_nfaintv_difference(const Nfa* lhs, const Nfa* rhs) {
	return binary(lhs, rhs, [](const NfaIntv& a, const NfaIntv& b) { return mata::nfaintv::lang_difference(a, b); });
}

std::string* mcb_nfaintv_left_quotient(const Nfa* lhs, const Nfa* rhs) {
	return binary(lhs, rhs, [](const NfaIntv& a, const NfaIntv& b) { return mata::nfaintv::left_quotient(a, b); });
}

std::string* mcb_nfaintv_right_quotient(const Nfa* lhs, const Nfa* rhs) {
	return binary(lhs, rhs, [](const NfaIntv& a, const NfaIntv& b) { return mata::nfaintv::right_quotient(a, b); });
}

int32_t mcb_nfaintv_included(const Nfa* lhs, const Nfa* rhs) {
	return decision([&] { return mata::nfaintv::is_included(NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs)); });
}

int32_t mcb_nfaintv_included_naive(const Nfa* lhs, const Nfa* rhs) {
	return decision([&] {
		return mata::nfaintv::algorithms::is_included_naive(NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs), {});
	});
}

int32_t mcb_nfaintv_included_hkc(const Nfa* lhs, const Nfa* rhs) {
	return decision([&] {
		return mata::nfaintv::algorithms::is_included_hkc(NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs), {});
	});
}

int32_t mcb_nfaintv_equivalent(const Nfa* lhs, const Nfa* rhs) {
	return decision([&] { return mata::nfaintv::are_equivalent(NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs)); });
}

int32_t mcb_nfaintv_equivalent_hkc(const Nfa* lhs, const Nfa* rhs) {
	return decision([&] {
		return mata::nfaintv::are_equivalent(NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs), {{"algorithm", "hkc"}});
	});
}

int32_t mcb_nfaintv_equivalent_naive(const Nfa* lhs, const Nfa* rhs) {
	return decision([&] {
		return mata::nfaintv::are_equivalent(
			NfaIntv::from_nfa(*lhs), NfaIntv::from_nfa(*rhs), {{"algorithm", "naive"}}
		);
	});
}

uint32_t* mcb_nfaintv_included_cex(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return words_out(
		[&] {
			auto smaller = NfaIntv::from_nfa(*lhs);
			auto bigger = NfaIntv::from_nfa(*rhs);
			mata::Run cex;
			const bool included = mata::nfaintv::algorithms::is_included_antichains(smaller, bigger, {}, &cex);
			std::vector<uint32_t> out{static_cast<uint32_t>(included), 0};
			if (!included) {
				out[1] = static_cast<uint32_t>(cex.word.size());
				out.insert(out.end(), cex.word.begin(), cex.word.end());
				out.push_back(static_cast<uint32_t>(cex.path.size()));
				out.insert(out.end(), cex.path.begin(), cex.path.end());
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nfaintv_included_naive_cex(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return words_out(
		[&] {
			auto smaller = NfaIntv::from_nfa(*lhs);
			auto bigger = NfaIntv::from_nfa(*rhs);
			mata::Run cex;
			const bool included = mata::nfaintv::algorithms::is_included_naive(smaller, bigger, {}, &cex);
			std::vector<uint32_t> out{static_cast<uint32_t>(included), 0};
			if (!included) {
				out[1] = static_cast<uint32_t>(cex.word.size());
				out.insert(out.end(), cex.word.begin(), cex.word.end());
				out.push_back(static_cast<uint32_t>(cex.path.size()));
				out.insert(out.end(), cex.path.begin(), cex.path.end());
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nfaintv_included_hkc_cex(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return words_out(
		[&] {
			auto smaller = NfaIntv::from_nfa(*lhs);
			auto bigger = NfaIntv::from_nfa(*rhs);
			mata::Run cex;
			const bool included = mata::nfaintv::algorithms::is_included_hkc(smaller, bigger, {}, &cex);
			std::vector<uint32_t> out{static_cast<uint32_t>(included), 0};
			if (!included) {
				out[1] = static_cast<uint32_t>(cex.word.size());
				out.insert(out.end(), cex.word.begin(), cex.word.end());
				out.push_back(static_cast<uint32_t>(cex.path.size()));
				out.insert(out.end(), cex.path.begin(), cex.path.end());
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nfaintv_equivalent_hkc_cex(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return words_out(
		[&] {
			auto a = NfaIntv::from_nfa(*lhs);
			auto b = NfaIntv::from_nfa(*rhs);
			mata::Run cex;
			const bool equivalent = mata::nfaintv::are_equivalent(a, b, {{"algorithm", "hkc"}}, &cex);
			std::vector<uint32_t> out{static_cast<uint32_t>(equivalent), 0};
			if (!equivalent) {
				out[1] = static_cast<uint32_t>(cex.word.size());
				out.insert(out.end(), cex.word.begin(), cex.word.end());
				out.push_back(static_cast<uint32_t>(cex.path.size()));
				out.insert(out.end(), cex.path.begin(), cex.path.end());
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nfaintv_equivalent_naive_cex(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return words_out(
		[&] {
			auto a = NfaIntv::from_nfa(*lhs);
			auto b = NfaIntv::from_nfa(*rhs);
			mata::Run cex;
			const bool equivalent = mata::nfaintv::are_equivalent(a, b, {{"algorithm", "naive"}}, &cex);
			std::vector<uint32_t> out{static_cast<uint32_t>(equivalent), 0};
			if (!equivalent) {
				out[1] = static_cast<uint32_t>(cex.word.size());
				out.insert(out.end(), cex.word.begin(), cex.word.end());
				out.push_back(static_cast<uint32_t>(cex.path.size()));
				out.insert(out.end(), cex.path.begin(), cex.path.end());
			}
			return out;
		},
		len
	);
}

uint32_t* mcb_nfaintv_equivalent_cex(const Nfa* lhs, const Nfa* rhs, size_t* len) {
	return words_out(
		[&] {
			auto a = NfaIntv::from_nfa(*lhs);
			auto b = NfaIntv::from_nfa(*rhs);
			mata::Run cex;
			const bool equivalent =
				mata::nfaintv::are_equivalent(a, b, std::vector<Interval>{}, {{"algorithm", "antichains"}}, &cex);
			std::vector<uint32_t> out{static_cast<uint32_t>(equivalent), 0};
			if (!equivalent) {
				out[1] = static_cast<uint32_t>(cex.word.size());
				out.insert(out.end(), cex.word.begin(), cex.word.end());
				out.push_back(static_cast<uint32_t>(cex.path.size()));
				out.insert(out.end(), cex.path.begin(), cex.path.end());
			}
			return out;
		},
		len
	);
}

} // extern "C"
