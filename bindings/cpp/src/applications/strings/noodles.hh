/** @file
 * @brief The noodles that Rust code finds, for automata over symbols and over intervals.
 */

#ifndef MATA_APPLICATIONS_STRINGS_NOODLES_HH
#define MATA_APPLICATIONS_STRINGS_NOODLES_HH

#include "mata/applications/strings.hh"

#include "../../ffi/bridge/noodles.hh"
#include "../../ffi/check.hh"
#include "../../ffi/noodles.hh"

#include <cstddef>
#include <map>
#include <memory>
#include <optional>
#include <ranges>
#include <set>
#include <span>
#include <string>
#include <type_traits>
#include <unordered_set>
#include <utility>
#include <vector>

namespace mata::applications::strings::internal {

/// Pointers to @p automata of type @p Nfa, as Rust code takes them.
template <class Nfa, class Item> std::vector<const ffi::Raw<Nfa>*> addresses(const std::vector<Item>& automata) {
	std::vector<const ffi::Raw<Nfa>*> addresses{};
	addresses.reserve(automata.size());
	for (const Item& automaton : automata) {
		if constexpr (requires { *automaton; }) {
			addresses.push_back(&*automaton);
		} else {
			// Braces would make a copy here.
			const Nfa& nfa = automaton;
			addresses.push_back(&nfa);
		}
	}
	return addresses;
}

inline ffi::NoodleOptions options_of(const seg_nfa::NoodleOrder order, const bool include_empty) {
	return {.order = order.kind, .seed = order.seed, .keeps_empty = include_empty};
}

/// A walk over the noodles of a segment automaton, one noodle per call of next() or next_segments().
/// @tparam Segment Has a shared pointer @c automaton and the state @c initial where the segment starts.
template <class Segment> class NoodleWalk {
  public:
	using Automaton = std::remove_const_t<typename decltype(Segment::automaton)::element_type>;
	using Noodle = std::vector<Segment>;
	using CountedNoodle = std::vector<std::pair<Segment, seg_nfa::VisitedEpsilonsCounterVector>>;

	/// The noodles of noodlify(), which have one segment per segment of @p aut and no counters.
	/// @param aut Has to outlive the walk.
	NoodleWalk(
		const Automaton& aut,
		const Symbol epsilon,
		const bool include_empty,
		const seg_nfa::NoodleOrder order = seg_nfa::NoodleOrder{}
	)
		: aut_{aut} {
		ffi::check(ffi::noodles(aut, epsilon, options_of(order, include_empty), automata_, walk_, num_of_segments_));
	}

	/// The noodles of noodlify_mult_eps(), without the segments with the language {ε}.
	/// @param aut Has to outlive the walk.
	NoodleWalk(
		const Automaton& aut,
		const std::set<Symbol>& epsilons,
		const bool include_empty,
		const seg_nfa::NoodleOrder order = seg_nfa::NoodleOrder{}
	)
		: aut_{aut},
		  num_of_epsilons_{epsilons.size()} {
		const std::vector<Symbol> delimiters(epsilons.begin(), epsilons.end());
		ffi::check(
			ffi::counted_noodles(aut, delimiters, options_of(order, include_empty), automata_, walk_, num_of_segments_)
		);
	}

	/// The next noodle, or std::nullopt if there is none left.
	std::optional<CountedNoodle> next() {
		return advance().transform([this](const std::span<const ffi::NoodleStep> steps) {
			CountedNoodle noodle{};
			noodle.reserve(steps.size());
			for (const auto& [automaton, initial, counts] : steps) {
				const std::span ascending{counts, num_of_epsilons_};
				noodle.emplace_back(
					Segment{.automaton = automata_[automaton], .initial = initial},
					seg_nfa::VisitedEpsilonsCounterVector{ascending.rbegin(), ascending.rend()}
				);
			}
			return noodle;
		});
	}

	/// The segments of the next noodle, or std::nullopt if there is none left.
	std::optional<Noodle> next_segments() {
		return advance().transform([this](const std::span<const ffi::NoodleStep> steps) {
			Noodle noodle{};
			noodle.reserve(steps.size());
			for (const ffi::NoodleStep& step : steps) {
				noodle.push_back({.automaton = automata_[step.automaton], .initial = step.initial});
			}
			return noodle;
		});
	}

	/// All noodles that are left.
	std::vector<CountedNoodle> collect() {
		std::vector<CountedNoodle> noodles{};
		while (auto noodle{next()}) { noodles.push_back(std::move(*noodle)); }
		return noodles;
	}

	/// The segments of all noodles that are left.
	std::vector<Noodle> collect_segments() {
		std::vector<Noodle> noodles{};
		while (auto noodle{next_segments()}) { noodles.push_back(std::move(*noodle)); }
		return noodles;
	}

  private:
	std::optional<std::span<const ffi::NoodleStep>> advance() {
		ffi::StepBlock steps{};
		bool is_found{false};
		ffi::check(walk_->next(steps, is_found));
		if (!is_found) { return std::nullopt; }
		if constexpr (requires { aut_.alphabet; }) {
			// The only segment is the trimmed `aut_`, unless its language is empty.
			if (num_of_segments_ == 1) {
				Automaton& automaton{*automata_[steps.start->automaton]};
				if (!automaton.final.empty()) {
					automaton.alphabet = aut_.alphabet;
					automaton.attributes = aut_.attributes;
				}
			}
		}
		return std::span{steps.start, steps.size};
	}

	const Automaton& aut_;
	const size_t num_of_epsilons_{0};
	size_t num_of_segments_{0};
	ffi::SegmentStore<Automaton> automata_{};
	ffi::NoodleWalkOwner walk_{};
};

/// The reduction that the parameter "reduce" of noodlify_for_equation() stands for.
inline ffi::ProductReduction reduction_of(const ParameterMap& params) {
	const auto reduce{params.find("reduce")};
	if (reduce == params.end()) { return ffi::ProductReduction::None; }
	if (reduce->second == "forward") { return ffi::ProductReduction::Forward; }
	if (reduce->second == "backward") { return ffi::ProductReduction::Backward; }
	if (reduce->second == "bidirectional") { return ffi::ProductReduction::Both; }
	return ffi::ProductReduction::None;
}

/// Whether @p params sets @p key to "true".
inline bool is_enabled(const ParameterMap& params, const std::string& key) {
	const auto value{params.find(key)};
	return value != params.end() && value->second == "true";
}

/// Unify (as best as possible) the initial states and the final states of @p nfa.
template <class Nfa> void unify_ends(Nfa& nfa) {
	nfa.unify_initial();
	nfa.unify_final();
}

/// Calls unify_ends() for the automata of both sides, once for each automaton even if it occurs several times.
template <class Nfa>
void unify_ends(const std::vector<std::shared_ptr<Nfa>>& lhs, const std::vector<std::shared_ptr<Nfa>>& rhs) {
	std::unordered_set<Nfa*> unified_nfas{};
	for (const auto* const side : {&lhs, &rhs}) {
		for (const std::shared_ptr<Nfa>& nfa : *side) {
			if (unified_nfas.insert(nfa.get()).second) { unify_ends(*nfa); }
		}
	}
}

/// The automaton that @p find stores with Rust code, or std::nullopt if it says that there is none.
template <class Automaton, class Find> std::optional<Automaton> find_automaton(const Find& find) {
	Automaton found{};
	bool is_found{false};
	ffi::check(find(found, is_found));
	return is_found ? std::optional{std::move(found)} : std::nullopt;
}

/// The segment automaton for the words that a concatenation of the @p left automata and the one on the @p right accept,
///  or std::nullopt if there are none.
template <class Nfa, class Item>
std::optional<Nfa>
	left_side_product(const std::vector<Item>& left, const Nfa& right, const ffi::ProductReduction reduction) {
	return find_automaton<Nfa>([&](Nfa& product, bool& is_found) {
		return ffi::left_side_product(addresses<Nfa>(left), right, reduction, product, is_found);
	});
}

/// The segment automaton for the words that a concatenation of the @p left automata and one of the @p right automata
///  accept, or std::nullopt if there are none. Calls unify_ends() for them first.
/// @param params The parameters of noodlify_for_equation().
template <class Nfa>
std::optional<Nfa> equation_product(
	const std::vector<std::shared_ptr<Nfa>>& left,
	const std::vector<std::shared_ptr<Nfa>>& right,
	const ParameterMap& params
) {
	if (left.empty() || right.empty()) { return std::nullopt; }
	unify_ends(left, right);
	return find_automaton<Nfa>([&](Nfa& product, bool& is_found) {
		return ffi::equation_product(
			addresses<Nfa>(left), addresses<Nfa>(right), is_enabled(params, "order_delimiters"), reduction_of(params),
			product, is_found
		);
	});
}

/// The segment automaton of class @p Product for @p nft between a concatenation of the @p inputs and one of the
///  @p outputs, or std::nullopt if it relates no words of them. Calls unify_ends() for the automata first, since fewer
///  initial and final states mean fewer noodles.
template <class Product, class Nft, class Nfa>
std::optional<Product> transducer_product(
	const std::shared_ptr<Nft>& nft,
	const std::vector<std::shared_ptr<Nfa>>& inputs,
	const std::vector<std::shared_ptr<Nfa>>& outputs,
	const ffi::TransducerProductOptions options
) {
	if (inputs.empty() || outputs.empty()) { return std::nullopt; }
	unify_ends(inputs, outputs);
	return find_automaton<Product>([&](Product& product, bool& is_found) {
		return ffi::transducer_product(
			*nft, addresses<Nfa>(inputs), addresses<Nfa>(outputs), options, product, is_found
		);
	});
}

/// Leaves out noodles of which another one accepts all words.
template <class CountedNoodle> std::vector<CountedNoodle> merge_noodles(std::vector<CountedNoodle> noodles) {
	using Segment = typename CountedNoodle::value_type::first_type;
	std::vector<const ffi::Raw<typename NoodleWalk<Segment>::Automaton>*> automata{};
	std::vector<State> initials{};
	std::vector<ffi::Items<unsigned>> counts{};
	std::vector<size_t> nums_of_segments{};
	nums_of_segments.reserve(noodles.size());
	for (const CountedNoodle& noodle : noodles) {
		for (const auto& [segment, counts_of_segment] : noodle) {
			automata.push_back(segment.automaton.get());
			initials.push_back(segment.initial);
			counts.emplace_back(counts_of_segment);
		}
		nums_of_segments.push_back(noodle.size());
	}
	std::vector<size_t> kept{};
	ffi::check(ffi::merge_noodles(automata, initials, counts, nums_of_segments, kept));
	std::vector<CountedNoodle> result{};
	result.reserve(kept.size());
	for (const size_t noodle : kept) { result.push_back(std::move(noodles[noodle])); }
	return result;
}

/// The delimiters between the input and the output automata of a transducer. EPSILON is a normal label of transducers,
///  and the symbol before it is DONT_CARE.
constexpr Symbol INPUT_DELIMITER{EPSILON - 2};
constexpr Symbol OUTPUT_DELIMITER{EPSILON - 3};

/// Turns noodles of the product for noodlify_for_transducer() into transducer noodles. The transducer and the
///  projections of a segment are built once while any of them is held, so the noodles that are alive at once share
///  them.
template <class TransducerNoodleElement, class Segment> class TransducerElements {
  public:
	using TransducerNoodle = std::vector<TransducerNoodleElement>;

	TransducerNoodle make(const typename NoodleWalk<Segment>::CountedNoodle& noodle) {
		TransducerNoodle result;
		result.reserve(noodle.size());
		for (const auto& [segment, indices] : noodle) {
			// indices keep the index of the input/output automaton the segment is connected with
			std::weak_ptr<Element>& cached{elements_[{segment.automaton.get(), segment.initial}]};
			std::shared_ptr<Element> element{cached.lock()};
			if (element == nullptr) {
				element = std::make_shared<Element>();
				ffi::check(
					ffi::transducer_segment(
						*segment.automaton, segment.initial, element->transducer, element->input_aut,
						element->output_aut
					)
				);
				cached = element;
			}
			// The three share the lifetime of `element`, which `cached` observes.
			result.push_back(
				TransducerNoodleElement{
					{element, &element->transducer},
					{element, &element->input_aut},
					indices[0],
					{element, &element->output_aut},
					indices[1]
				}
			);
		}
		return result;
	}

	/// The transducer noodles for all noodles of @p product.
	std::vector<TransducerNoodle> make_all(const typename NoodleWalk<Segment>::Automaton& product) {
		NoodleWalk<Segment> noodles{product, {INPUT_DELIMITER, OUTPUT_DELIMITER}, false};
		std::vector<TransducerNoodle> result;
		while (auto noodle{noodles.next()}) { result.push_back(make(*noodle)); }
		return result;
	}

  private:
	struct Element {
		typename decltype(TransducerNoodleElement::transducer)::element_type transducer{};
		typename decltype(TransducerNoodleElement::input_aut)::element_type input_aut{};
		typename decltype(TransducerNoodleElement::output_aut)::element_type output_aut{};
	};
	/// Segments of different pairs may share their automaton and state, and with them the element.
	std::map<std::pair<const void*, State>, std::weak_ptr<Element>> elements_{};
};

} // namespace mata::applications::strings::internal

#endif // MATA_APPLICATIONS_STRINGS_NOODLES_HH
