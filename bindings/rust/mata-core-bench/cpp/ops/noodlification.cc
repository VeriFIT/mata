#include <algorithm>
#include <array>
#include <functional>
#include <memory>
#include <set>
#include <stdexcept>
#include <vector>

#include "glue.hh"
#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"

namespace {
using mata::EPSILON;
using mata::State;
using mata::Symbol;
using mata::Word;
using mata::nfaintv::NfaIntv;
using mata::nft::Nft;
using mata::nftintv::NftIntv;
namespace seg = mata::applications::strings::seg_nfa;
namespace seg_intv = mata::applications::strings::seg_nfaintv;
constexpr Symbol MARK{EPSILON - 20};
constexpr Symbol MARK2{EPSILON - 21};

seg::NoodleOrder order(uint32_t kind, uint64_t seed) {
	return {
		.kind = kind == 0 ? seg::NoodleOrder::Kind::Forward : static_cast<seg::NoodleOrder::Kind>(kind - 1),
		.seed = seed
	};
}

void canonical(std::vector<uint32_t>& out, const Nfa& aut) {
	Nfa dfa{mata::nfa::algorithms::determinize_classical(aut)};
	dfa.trim();
	if (dfa.initial.empty()) {
		out.push_back(0);
		return;
	}
	dfa = mata::nfa::algorithms::minimize_hopcroft(dfa);
	out.push_back(static_cast<uint32_t>(dfa.num_of_states()));
	const State unused{mata::nfa::Limits::max_state};
	std::vector<State> renaming(dfa.num_of_states(), unused);
	std::vector<State> states{*dfa.initial.begin()};
	renaming[states[0]] = 0;
	for (size_t cursor = 0; cursor < states.size(); ++cursor) {
		const State state{states[cursor]};
		const auto& post{dfa.delta[state]};
		out.insert(out.end(), {dfa.final.contains(state), static_cast<uint32_t>(post.size())});
		for (const auto& edge : post) {
			const State target{*edge.targets.begin()};
			State& renamed{renaming[target]};
			if (renamed == unused) {
				renamed = static_cast<State>(states.size());
				states.push_back(target);
			}
			out.insert(out.end(), {edge.symbol, renamed});
		}
	}
}

void canonical(std::vector<uint32_t>& out, const NfaIntv& aut) { canonical(out, aut.to_nfa()); }
void canonical(std::vector<uint32_t>& out, const Nft& aut) { canonical(out, aut.unwind_jumps().to_nfa_move()); }
void canonical(std::vector<uint32_t>& out, const NftIntv& aut) { canonical(out, aut.to_nft()); }

template <class Range> std::vector<uint32_t> noodle_words(Range&& noodles) {
	std::vector<uint32_t> out{0};
	for (const auto& noodle : noodles) {
		++out[0];
		out.push_back(static_cast<uint32_t>(noodle.size()));
		for (const auto& segment : noodle) { canonical(out, segment.to_nfa()); }
	}
	return out;
}

template <class Range> std::vector<uint32_t> counted_words(Range&& noodles) {
	std::vector<uint32_t> out{0};
	for (const auto& noodle : noodles) {
		++out[0];
		out.push_back(static_cast<uint32_t>(noodle.size()));
		for (const auto& [segment, counters] : noodle) {
			out.push_back(static_cast<uint32_t>(counters.size()));
			out.insert(out.end(), counters.begin(), counters.end());
			canonical(out, segment.to_nfa());
		}
	}
	return out;
}

template <class Range> std::vector<uint32_t> transducer_words(Range&& noodles) {
	std::vector<uint32_t> out{0};
	for (const auto& noodle : noodles) {
		++out[0];
		out.push_back(static_cast<uint32_t>(noodle.size()));
		for (const auto& element : noodle) {
			out.insert(out.end(), {element.input_index, element.output_index});
			canonical(out, *element.transducer);
			canonical(out, *element.input_aut);
			canonical(out, *element.output_aut);
		}
	}
	return out;
}

Nfa word(const Word& symbols) {
	Nfa aut(symbols.size() + 1);
	aut.initial.insert(0);
	aut.final.insert(static_cast<State>(symbols.size()));
	for (size_t i = 0; i < symbols.size(); ++i) {
		aut.delta.add(static_cast<State>(i), symbols[i], static_cast<State>(i + 1));
	}
	return aut;
}

Nfa word_choices() {
	Nfa aut(4, {0, 1}, {2, 3});
	aut.delta.add(0, 1, 2);
	aut.delta.add(1, 2, 3);
	return aut;
}

Nfa marked(const Nfa& aut, Symbol second) {
	Nfa head(7, {0}, {0, 1, 3, 6});
	for (const auto& [s, a, t] :
		 std::array<mata::nfa::Transition, 6>{{{0, 1, 1}, {0, 2, 2}, {2, 3, 3}, {0, 4, 4}, {4, 5, 5}, {5, 6, 6}}}) {
		head.delta.add(s, a, t);
	}
	Nfa tail(3, {0, 1}, {2});
	tail.delta.add(0, 7, 2);
	Nfa part{aut};
	part.remove_epsilon(MARK);
	part.remove_epsilon(MARK2);
	return mata::nfa::algorithms::concatenate_eps(
		mata::nfa::algorithms::concatenate_eps(std::move(head), std::move(part), MARK, true), std::move(tail), second,
		true
	);
}

std::vector<uint32_t> segmentation_words(const Nfa& aut) {
	const Nfa fixture{marked(aut, MARK2)};
	seg::Segmentation segmentation{fixture, {MARK, MARK2}};
	const auto& depths{segmentation.get_epsilon_transitions_by_depth()};
	std::vector<uint32_t> out{static_cast<uint32_t>(depths.size())};
	for (const auto& edges : depths) {
		out.push_back(static_cast<uint32_t>(edges.size()));
		for (const auto& edge : edges) { out.insert(out.end(), {edge.source, edge.symbol, edge.target}); }
	}
	const auto& visited{segmentation.get_visited_eps()};
	out.push_back(static_cast<uint32_t>(visited.size()));
	for (const auto& [state, counts] : visited) {
		out.push_back(state);
		const auto vector{seg::process_eps_map(counts)};
		out.insert(out.end(), vector.begin(), vector.end());
	}
	for (const Nfa& segment : segmentation.get_untrimmed_segments()) { canonical(out, segment); }
	return out;
}

template <class A> void endpoint_counts(std::vector<uint32_t>& out, const A& aut) {
	out.insert(out.end(), {static_cast<uint32_t>(aut.initial.size()), static_cast<uint32_t>(aut.final.size())});
}

std::vector<uint32_t> results(const Nfa& aut, uint32_t kind, uint32_t order_id, uint64_t seed) {
	if (kind == 0) { return segmentation_words(aut); }
	const auto ordering{order(order_id, seed)};
	if (kind == 1 || kind == 2) {
		Nfa fixture{marked(aut, MARK)};
		if (order_id == 0) { return noodle_words(seg::noodlify(fixture, MARK, kind == 2)); }
#if MATA_HAS_GENERATOR_SUPPORT
		return noodle_words(seg::noodlify_lazy(std::move(fixture), MARK, kind == 2, ordering));
#endif
	}
	if (kind == 3) {
		Nfa fixture{marked(aut, MARK2)};
		const std::set<Symbol> eps{MARK, MARK2};
		if (order_id == 0) { return counted_words(seg::noodlify_mult_eps(fixture, eps)); }
#if MATA_HAS_GENERATOR_SUPPORT
		return counted_words(seg::noodlify_mult_eps_lazy(std::move(fixture), eps, false, ordering));
#endif
	}
	if (kind == 4 || kind == 5) {
		Nfa first{word_choices()};
		Nfa second{word({2})};
		std::vector<uint32_t> out;
		if (kind == 4 && order_id == 0) {
			out =
				noodle_words(seg::noodlify_for_equation(std::vector<std::reference_wrapper<Nfa>>{first, second}, aut));
		} else if (kind == 5 && order_id == 0) {
			out = noodle_words(seg::noodlify_for_equation(std::vector<Nfa*>{&first, &second}, aut));
#if MATA_HAS_GENERATOR_SUPPORT
		} else if (kind == 4) {
			out = noodle_words(
				seg::noodlify_for_equation_lazy(
					std::vector<std::reference_wrapper<Nfa>>{first, second}, aut, false, {{"reduce", "false"}}, ordering
				)
			);
		} else {
			out = noodle_words(
				seg::noodlify_for_equation_lazy(
					std::vector<Nfa*>{&first, &second}, aut, false, {{"reduce", "false"}}, ordering
				)
			);
#endif
		}
		endpoint_counts(out, first);
		return out;
	}
	if (kind == 6) {
		const std::vector lhs{std::make_shared<Nfa>(word_choices()), std::make_shared<Nfa>(word({2}))};
		const std::vector rhs{std::make_shared<Nfa>(aut), std::make_shared<Nfa>(word({}))};
		std::vector<uint32_t> out;
		if (order_id == 0) {
			out = counted_words(seg::noodlify_for_equation(lhs, rhs));
#if MATA_HAS_GENERATOR_SUPPORT
		} else {
			out = counted_words(seg::noodlify_for_equation_lazy(lhs, rhs, false, {{"reduce", "false"}}, ordering));
#endif
		}
		endpoint_counts(out, *lhs[0]);
		endpoint_counts(out, *rhs[0]);
		return out;
	}
	if (kind == 7) {
		NfaIntv first{NfaIntv::from_nfa(word_choices())};
		NfaIntv second{NfaIntv::from_nfa(word({2}))};
		auto out{noodle_words(seg_intv::noodlify_for_equation({first, second}, NfaIntv::from_nfa(aut)))};
		endpoint_counts(out, first);
		return out;
	}
	if (kind == 8) {
		const std::vector lhs{
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(word_choices())),
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(word({2})))
		};
		const std::vector rhs{
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(aut)), std::make_shared<NfaIntv>(NfaIntv::from_nfa(word({})))
		};
		auto out{counted_words(seg_intv::noodlify_for_equation(lhs, rhs))};
		endpoint_counts(out, *lhs[0]);
		endpoint_counts(out, *rhs[0]);
		return out;
	}
	throw std::invalid_argument("Unsupported noodlification fixture or order");
}

std::vector<uint32_t> results(const Nft& nft, uint32_t kind, uint32_t order_id, uint64_t seed) {
	if (kind >= 2) {
		const auto transducer{std::make_shared<NftIntv>(NftIntv::from_nft(nft))};
		const std::vector input{
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(word({1}))),
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(word({2})))
		};
		const std::vector output{
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(word({1, 2}))),
			std::make_shared<NfaIntv>(NfaIntv::from_nfa(word({})))
		};
		return transducer_words(seg_intv::noodlify_for_transducer(transducer, input, output, kind != 3, kind != 4));
	}
	const auto transducer{std::make_shared<Nft>(nft)};
	const std::vector input{std::make_shared<Nfa>(word({1})), std::make_shared<Nfa>(word({2}))};
	const std::vector output{std::make_shared<Nfa>(word({1, 2})), std::make_shared<Nfa>(word({}))};
	if (order_id == 0) {
		return transducer_words(seg::noodlify_for_transducer(transducer, input, output, true, kind == 0));
	}
#if MATA_HAS_GENERATOR_SUPPORT
	return transducer_words(
		seg::noodlify_for_transducer_lazy(transducer, input, output, true, kind == 0, order(order_id, seed))
	);
#else
	throw std::invalid_argument("The reference libmata has no generator support");
#endif
}

uint32_t* copy_words(const std::vector<uint32_t>& words, size_t* len) {
	*len = words.size();
	auto* result = new uint32_t[*len];
	std::ranges::copy(words, result);
	return result;
}
} // namespace

extern "C" uint32_t* mcb_noodlification(const Nfa* aut, uint32_t kind, uint32_t order, uint64_t seed, size_t* len) {
	return guarded([&] { return copy_words(results(*aut, kind, order, seed), len); }, static_cast<uint32_t*>(nullptr));
}

extern "C" uint32_t*
	mcb_transducer_noodlification(const Nft* aut, uint32_t kind, uint32_t order, uint64_t seed, size_t* len) {
	return guarded([&] { return copy_words(results(*aut, kind, order, seed), len); }, static_cast<uint32_t*>(nullptr));
}
