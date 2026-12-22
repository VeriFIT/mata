/** @file
 * @brief Methods for NFTs.
 */

#include <algorithm>
#include <array>
#include <cstdint>
#include <fstream>
#include <limits>
#include <map>
#include <optional>
#include <queue>
#include <ranges>
#include <span>
#include <string>
#include <type_traits>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include "../mata-writer.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/detail/flat-table.hh"
#include "mata/utils/sparse-set.hh"
#include "nft-internal.hh"
#include "post-by-words.hh"

using namespace mata::utils;
using namespace mata::nft;
using mata::BoolVector;
using mata::Symbol;
using mata::Word;

using StateBoolArray = std::vector<bool>; ///< Bool array for states in the automaton.

const std::string mata::nft::TYPE_NFT = "NFT";

Levels::Levels(const size_t num_of_levels, const size_t count, const Level value)
	: super(count, value),
	  num_of_levels{num_of_levels} {
	MATA_ASSERT(value < num_of_levels, "Levels::Levels: level is out of range of the set number of levels.");
}

Levels::Levels(const size_t num_of_levels, const std::initializer_list<Level> levels)
	: super{levels},
	  num_of_levels{num_of_levels} {
	MATA_ASSERT(check_levels_in_range_(), "Levels::Levels: level is out of range of the set number of levels.");
}

Levels::Levels(const size_t num_of_levels, const iterator first, const iterator last)
	: super{first, last},
	  num_of_levels{num_of_levels} {
	MATA_ASSERT(check_levels_in_range_(), "Levels::Levels: level is out of range of the set number of levels.");
}

Levels& Levels::operator=(const std::initializer_list<Level> other) {
	super::operator=(other);
	num_of_levels = num_of_levels_used().value_or(DEFAULT_NUM_OF_LEVELS);
	return *this;
}

Levels& Levels::operator=(const std::vector<Level>& levels) {
	if (this != &levels) {
		super::operator=(levels);
		num_of_levels = num_of_levels_used().value_or(DEFAULT_NUM_OF_LEVELS);
	}
	return *this;
}

Levels& Levels::operator=(std::vector<Level>&& levels) {
	if (this != &levels) {
		super::operator=(std::move(levels));
		num_of_levels = num_of_levels_used().value_or(DEFAULT_NUM_OF_LEVELS);
	}
	return *this;
}

Levels& Levels::set(const State state, const Level level) {
	MATA_ASSERT(level < num_of_levels, "Levels::set: level is out of range of the set number of levels.");
	if (state == size()) {
		push_back(level);
		return *this;
	}
	if (size() < state) { resize(nfa::num_of_states_for(state), DEFAULT_LEVEL); }
	(*this)[state] = level;
	return *this;
}

Levels& Levels::set(const std::vector<Level>& levels) {
	assign(levels.begin(), levels.end());
	MATA_ASSERT(check_levels_in_range_(), "Levels::set: level is out of range of the set number of levels.");
	return *this;
}

Levels& Levels::set(std::vector<Level>&& levels) {
	const auto num_of_levels_orig{num_of_levels};
	*this = std::move(levels);
	num_of_levels = num_of_levels_orig;
	MATA_ASSERT(check_levels_in_range_(), "Levels::set: level is out of range of the set number of levels.");
	return *this;
}

void Levels::append(const Levels& levels_vector) {
	reserve(size() + levels_vector.size());
	std::ranges::copy(levels_vector, std::back_inserter(*this));
	MATA_ASSERT(check_levels_in_range_(), "Levels::append: level is out of range of the set number of levels.");
}

std::vector<Level> Levels::get_levels_of(const SparseSet<State>& states) const {
	std::vector<Level> result;
	result.reserve(states.size());
	for (const State state : states) { result.push_back((*this)[state]); }
	return result;
}

std::vector<Level> Levels::get_levels_of(const StateSet& states) const {
	std::vector<Level> result;
	result.reserve(states.size());
	for (const State state : states) { result.push_back((*this)[state]); }
	return result;
}

std::optional<Level> Levels::get_minimal_level_of(const StateSet& states, Ordering::Compare levels_ordering) const {
	if (states.empty()) { return std::nullopt; }
	auto levels = states | std::views::transform([&](const State& state) { return (*this)[state]; });
	return std::ranges::min(levels, std::move(levels_ordering));
}

std::optional<Level> Levels::get_minimal_next_level_of(const StateSet& states) const {
	return get_minimal_level_of(states, Ordering::Next);
}

bool Levels::can_follow(const Level source_level, const Level target_level) {
	return source_level < target_level || target_level == 0;
}

bool Levels::can_follow_for_states(const State source, const State target) const {
	return can_follow((*this)[source], (*this)[target]);
}

size_t Nft::num_of_states_with_level(const Level level) const { return levels.count(level); }

Nft& Nft::trim(StateRenaming* state_renaming) & {
#ifdef _STATIC_STRUCTURES_
	BoolVector useful_states{get_useful_states()};
	useful_states.clear();
	useful_states = get_useful_states();
#else
	const BoolVector useful_states{get_useful_states()};
#endif
	return remove_useless_states(useful_states, state_renaming);
}

Nft& Nft::trim_reachable(StateRenaming* state_renaming) & {
	const size_t num_of_states{this->num_of_states()};
	MATA_ASSERT(get_reachable_states().size() == num_of_states, "trim_reachable(): every state must be reachable");
	const auto predecessors{mata::internal::build_predecessor_index(delta, num_of_states)};
	const BoolVector useful_states{mata::internal::backward_reachable(predecessors, final)};
	return remove_useless_states(useful_states, state_renaming);
}

Nft& Nft::remove_useless_states(const BoolVector& useful_states, StateRenaming* state_renaming) {
	// Drop the levels of the states that are about to be removed.
	// Independent of the structural renaming below, which does not touch `levels`.
	// `levels` may hold more entries than `useful_states` has states, so the bounds check is load-bearing.
	auto is_state_useful = [&](const State q) { return q < useful_states.size() && useful_states[q]; };
	State move_index{0};
	levels.erase(
		std::ranges::remove_if(
			levels,
			[&](Level&) -> bool {
				const State prev{move_index};
				++move_index;
				return not is_state_useful(prev);
			}
		).begin(),
		levels.end()
	);

	return trim_impl(useful_states, state_renaming);
}

Nft& Nft::remove_epsilon(const Symbol epsilon) & {
	*this = internal::remove_epsilon_consuming(std::move(*this), epsilon);
	return *this;
}

std::string Nft::print_to_dot(
	const bool decode_ascii_chars, const bool use_intervals, const int max_label_length, const Alphabet* alphabet
) const {
	std::stringstream output;
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
	return output.str();
}

void Nft::print_to_dot(
	std::ostream& output,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	auto to_ascii = [&](const Symbol symbol) -> std::string {
		// Translate only printable ASCII characters.
		if (symbol < 33 || symbol >= 127) { return "<" + std::to_string(symbol) + ">"; }
		switch (symbol) {
			case '"':
				return "\\\"";
			case '\\':
				return "\\\\";
			default:
				// Not a braced initializer list: '{1, c}' would build the two-character string "\x01c".
				// NOLINTNEXTLINE(modernize-return-braced-init-list)
				return std::string(1, static_cast<char>(symbol));
		}
	};

	std::map<std::pair<Symbol, Level>, std::string> symbol_names{};
	auto translate_symbol = [&](const Symbol symbol, const Level level) -> std::string {
		switch (symbol) {
			case EPSILON:
				return "<eps>";
			case DONT_CARE:
				return "<dntcr>";
			default:
				break;
		}
		if (decode_ascii_chars) { return to_ascii(symbol); }
		// Reverse lookups may scan the whole alphabet; translate each (symbol, level) once.
		if (alphabet != nullptr || this->alphabets != nullptr) {
			const auto key{std::pair{symbol, alphabet != nullptr ? Level{0} : level}};
			if (const auto it{symbol_names.find(key)}; it != symbol_names.end()) { return it->second; }
			return symbol_names
				.emplace(
					key, alphabet != nullptr ? alphabet->reverse_translate_symbol(symbol)
											 : this->alphabets->reverse_translate_symbol(symbol, level)
				)
				.first->second;
		}
		return std::to_string(symbol);
	};

	auto vec_of_symbols_to_string = [&](const std::vector<Symbol>& symbols, const Level level) {
		std::string result;
		for (const Symbol& symbol : symbols) { result += translate_symbol(symbol, level) + ","; }
		result.pop_back(); // Remove last comma
		return result;
	};

	auto vec_of_symbols_to_string_with_intervals = [&](const std::vector<Symbol>& symbols, const Level level) {
		std::string result;

		const auto intervals{[&]() {
			std::vector<std::pair<Symbol, Symbol>> intervals_val;
			auto symbols_it = symbols.begin();
			std::pair<Symbol, Symbol> interval{*symbols_it, *symbols_it};
			++symbols_it;
			for (; symbols_it != symbols.end(); ++symbols_it) {
				if (*symbols_it == interval.second + 1) {
					interval.second = *symbols_it;
				} else {
					intervals_val.push_back(interval);
					interval = {*symbols_it, *symbols_it};
				}
			}
			intervals_val.push_back(interval);
			return intervals_val;
		}()};

		for (const auto& [symbol_from, symbol_to] : intervals) {
			if (const size_t interval_size{symbol_to - symbol_from + 1}; interval_size == 1) {
				result += translate_symbol(symbol_from, level) + ",";
			} else if (interval_size == 2) {
				result += translate_symbol(symbol_from, level) + "," + translate_symbol(symbol_to, level) + ",";
			} else {
				result += "[" + translate_symbol(symbol_from, level) + "-" + translate_symbol(symbol_to, level) + "],";
			}
		}

		result.pop_back(); // Remove last comma
		return result;
	};

	BoolVector is_state_drawn(num_of_states(), false);
	output << "digraph finiteAutomaton {\n" << "node [shape=circle];\n";

	// Double circle for final states
	for (const State final_state : final) {
		is_state_drawn[final_state] = true;
		output << final_state << " [shape=doublecircle];\n";
	}

	// Print transitions
	const size_t delta_size = delta.num_of_states();
	// (target, symbol) moves of the current source, sorted so that its edges print in ascending target order whatever
	// was printed before; a reused hash map instead iterates in bucket order. Both buffers are reused across sources.
	std::vector<std::pair<State, Symbol>> target_symbols{};
	std::vector<Symbol> symbols{};
	for (State source = 0; source != delta_size; ++source) {
		target_symbols.clear();
		for (const SymbolPost& move : delta[source]) {
			is_state_drawn[source] = true;
			for (const State target : move.targets) {
				is_state_drawn[target] = true;
				target_symbols.emplace_back(target, move.symbol);
			}
		}
		std::ranges::sort(target_symbols);
		for (auto move_it{target_symbols.begin()}; move_it != target_symbols.end();) {
			// One edge per target, over the sorted symbols leading to it.
			const State target{move_it->first};
			symbols.clear();
			for (; move_it != target_symbols.end() && move_it->first == target; ++move_it) {
				if (symbols.empty() || symbols.back() != move_it->second) { symbols.push_back(move_it->second); }
			}
			if (max_label_length == 0) {
				output << source << " -> " << target << ";\n";
				continue;
			}

			const Level source_level = source < levels.size() ? levels[source] : 0;
			std::string label = use_intervals ? vec_of_symbols_to_string_with_intervals(symbols, source_level)
											  : vec_of_symbols_to_string(symbols, source_level);
			const std::string on_hover_label = replace_all(replace_all(label, "<", "&lt;"), ">", "&gt;");
			bool is_shortened = false;
			if (max_label_length > 0 && label.length() > static_cast<size_t>(max_label_length)) {
				label.replace(static_cast<size_t>(max_label_length), std::string::npos, "...");
				is_shortened = true;
			}

			if (is_shortened) {
				output << source << " -> " << target << " [label=\"" << label << "\", tooltip=\"" << on_hover_label
					   << "\"];\n";
			} else {
				output << source << " -> " << target << " [label=\"" << label << "\"];\n";
			}
		}
	}

	// Circle for isolated states with no transitions
	for (State state{0}; state < is_state_drawn.size(); ++state) {
		if (!is_state_drawn[state]) { output << state << " [shape=circle];\n"; }
	}

	// Levels for each state
	output << "node [shape=none, label=\"\"];\n";
	output << "forcelabels=true;\n";
	for (State s{0}; s < levels.size(); s++) { output << s << " [label=\"" << s << ":" << levels[s] << "\"];\n"; }

	// Arrow for initial states
	for (const State init_state : initial) { output << "i" << init_state << " -> " << init_state << ";\n"; }

	// Lines end with '\n', not std::endl: flushing per line costs one write() per line. Flush once so the caller's
	//  stream holds the whole transducer when this returns.
	output << "}\n" << std::flush;
}

void Nft::print_to_dot(
	const std::string& filename,
	const bool decode_ascii_chars,
	const bool use_intervals,
	const int max_label_length,
	const Alphabet* alphabet
) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_dot(output, decode_ascii_chars, use_intervals, max_label_length, alphabet);
}

namespace {
/// Writes @p nft as @c Nft::print_to_mata() prints it.
void write_mata(const Nft& nft, mata::parser::MataWriter& writer) {
	writer << "@NFT-explicit\n" << "%Alphabet-auto\n";
	// TODO should be this, but we cannot parse %Alphabet-numbers yet
	//<< "%Alphabet-numbers\n";

	if (!nft.initial.empty()) {
		writer << "%Initial";
		for (const State init_state : nft.initial) { writer << " q" << init_state; }
		writer.end_line();
	}

	if (!nft.final.empty()) {
		writer << "%Final";
		for (const State final_state : nft.final) { writer << " q" << final_state; }
		writer.end_line();
	}

	if (!nft.levels.empty()) {
		const size_t num_of_states{nft.num_of_states()};
		BoolVector live_states(num_of_states, false);
		for (const State& s : nft.initial) { live_states[s] = true; }
		for (const State& s : nft.final) { live_states[s] = true; }
		for (const Transition& trans : nft.delta.transitions()) {
			live_states[trans.source] = true;
			live_states[trans.target] = true;
		}
		writer << "%Levels";
		for (State s{0}; s < num_of_states; s++) {
			if (live_states[s]) { writer << " q" << s << ':' << nft.levels[s]; }
		}
		writer.end_line();
	}
	writer << "%LevelsNum " << nft.levels.num_of_levels;
	writer.end_line();

	// Reverse lookups may scan the whole alphabet; translate each (symbol, level) once.
	std::map<std::pair<Symbol, Level>, std::string> symbol_names{};
	for (const Transition& trans : nft.delta.transitions()) {
		writer << "q" << trans.source << " ";
		// EPSILON and DONT_CARE belong to no alphabet; print the names the parser maps back.
		if (trans.symbol == EPSILON) {
			writer << mata::EPSILON_NAME;
		} else if (trans.symbol == DONT_CARE) {
			writer << mata::DONT_CARE_NAME;
		} else if (nft.alphabets != nullptr) {
			const auto key{std::pair{trans.symbol, nft.levels[trans.source]}};
			auto it{symbol_names.find(key)};
			if (it == symbol_names.end()) {
				it =
					symbol_names
						.emplace(
							key, mata::quote_symbol_name(nft.alphabets->reverse_translate_symbol(key.first, key.second))
						)
						.first;
			}
			writer << it->second;
		} else {
			writer << trans.symbol;
		}
		writer << " q" << trans.target;
		writer.end_line();
	}
}
} // namespace

std::string Nft::print_to_mata() const {
	parser::MataWriter writer;
	write_mata(*this, writer);
	return writer.take();
}

void Nft::print_to_mata(std::ostream& output) const {
	parser::MataWriter writer{output};
	write_mata(*this, writer);
	writer.flush();
}

void Nft::print_to_mata(const std::string& filename) const {
	std::ofstream output(filename);
	if (!output) { throw std::ios_base::failure("Failed to open file: " + filename); }
	print_to_mata(output);
}

Nft Nft::get_one_letter_aut(const std::set<Level>& levels_to_keep, const Symbol abstract_symbol) const {
	Nft one_symbol_transducer{with_levels(levels, num_of_states(), initial, final)};
	std::vector<State> targets{};
	for (State source_state = 0; source_state < delta.num_of_states(); ++source_state) {
		StatePost& state_post_of_new_source_state = one_symbol_transducer.delta.mutable_state_post(source_state);
		if (levels_to_keep.contains(levels[source_state])) {
			state_post_of_new_source_state = delta[source_state];
		} else {
			const StatePost& post{delta[source_state]};
			// EPSILON is the largest symbol, so its symbol post, which is kept, is the last one.
			const bool has_epsilon{!post.empty() && post.back().symbol == EPSILON};
			if (has_epsilon) { state_post_of_new_source_state.insert(post.back()); }
			utils::unite_sorted(
				std::ranges::subrange{post.begin(), has_epsilon ? std::prev(post.end()) : post.end()}, targets,
				&SymbolPost::targets
			);
			if (!targets.empty()) {
				state_post_of_new_source_state.insert(SymbolPost{abstract_symbol, std::span<const State>{targets}});
			}
		}
	}
	return one_symbol_transducer;
}

void Nft::get_one_letter_aut(Nft& result) const { result = get_one_letter_aut(); }

// TODO(nft): Implement for NFTs.
StateSet Nft::post(const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt) const {
	StateSet res{};

	// If the symbol is EPSILON, we can stay in the same state.
	if (symbol == EPSILON && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		res = states;
	}

	if (delta.empty()) { return res; }

	StateSet from_states = states;
	if (epsilon_closure_opt == EpsilonClosureOpt::Before) {
		// Before making the step using the symbol, we compute the epsilon closure.
		from_states = mk_epsilon_closure(states);
	}

	// Now, we can make the step using the symbol.
	for (const State state : from_states) {
		if (symbol == DONT_CARE) {
			for (const SymbolPost& symbol_post : delta[state]) {
				if (symbol_post.symbol == EPSILON) { continue; }
				res.insert(symbol_post.targets);
			}
			continue;
		}

		const StatePost& state_post{delta[state]};
		if (const auto move_it{state_post.find(symbol)}; move_it != state_post.end()) { res.insert(move_it->targets); }

		if (symbol == EPSILON) { continue; }
		if (const auto move_it{state_post.find(DONT_CARE)}; move_it != state_post.end()) {
			res.insert(move_it->targets);
		}
	}

	if (epsilon_closure_opt == EpsilonClosureOpt::After) {
		// We need to compute the epsilon closure of the resulting states.
		res = mk_epsilon_closure(res);
	}

	return res;
}

StateSet Nft::post(
	const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt, PostWorkspace& workspace
) const {
	StateSet res{};

	// If the symbol is EPSILON, we can stay in the same state.
	if (symbol == EPSILON && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		res = states;
	}

	if (delta.empty()) { return res; }

	StateSet from_states = states;
	if (epsilon_closure_opt == EpsilonClosureOpt::Before) {
		// Before making the step using the symbol, we compute the epsilon closure.
		from_states = mk_epsilon_closure(states, {EPSILON}, workspace);
	}

	// Now, we can make the step using the symbol.
	for (const State state : from_states) {
		if (symbol == DONT_CARE) {
			for (const SymbolPost& symbol_post : delta[state]) {
				if (symbol_post.symbol == EPSILON) { continue; }
				res.insert(symbol_post.targets);
			}
			continue;
		}

		const StatePost& state_post{delta[state]};
		if (const auto move_it{state_post.find(symbol)}; move_it != state_post.end()) { res.insert(move_it->targets); }

		if (symbol == EPSILON) { continue; }
		if (const auto move_it{state_post.find(DONT_CARE)}; move_it != state_post.end()) {
			res.insert(move_it->targets);
		}
	}

	if (epsilon_closure_opt == EpsilonClosureOpt::After) {
		// We need to compute the epsilon closure of the resulting states.
		res = mk_epsilon_closure(res, {EPSILON}, workspace);
	}

	return res;
}

void mata::nft::internal::validate_nft_levels(const Nft& nft, const char* const operation) {
	// num_of_states() counts only states used in delta, initial and final; the level vector may legitimately
	//  be longer (e.g. sized by construction or before trimming). Missing levels for used states are the hazard.
	if (nft.levels.size() < nft.num_of_states()) {
		throw std::invalid_argument(
			std::string{operation} + ": the level vector has " + std::to_string(nft.levels.size()) + " entries for " +
			std::to_string(nft.num_of_states()) + " states"
		);
	}
	for (State state{0}; state < nft.levels.size(); ++state) {
		if (nft.levels[state] >= nft.levels.num_of_levels) {
			throw std::invalid_argument(
				std::string{operation} + ": state " + std::to_string(state) + " has level " +
				std::to_string(nft.levels[state]) + " outside [0, " + std::to_string(nft.levels.num_of_levels) + ")"
			);
		}
	}
	const auto require_level_zero = [&](const auto& states, const char* const kind) {
		for (const State state : states) {
			if (nft.levels[state] != 0) {
				throw std::invalid_argument(
					std::string{operation} + ": " + kind + " state " + std::to_string(state) + " has level " +
					std::to_string(nft.levels[state]) + ", expected 0"
				);
			}
		}
	};
	require_level_zero(nft.initial, "initial");
	require_level_zero(nft.final, "final");
	for (State source{0}; source < nft.delta.num_of_states(); ++source) {
		const Level source_level{nft.levels[source]};
		if (source_level == 0) { continue; }
		for (const SymbolPost& symbol_post : nft.delta[source]) {
			for (const State target : symbol_post.targets) {
				if (nft.levels[target] != 0 && nft.levels[target] <= source_level) {
					throw std::invalid_argument(
						std::string{operation} + ": the transition " + std::to_string(source) + " -> " +
						std::to_string(target) + " leads from level " + std::to_string(source_level) + " to level " +
						std::to_string(nft.levels[target]) +
						"; a transition out of an inner state must reach a strictly higher level or level 0"
					);
				}
			}
		}
	}
}

void Nft::unwind_jumps_inplace(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) {
	internal::validate_nft_levels(*this, "unwind_jumps_inplace");
	const bool dont_care_for_dont_care = dont_care_symbol_replacements == utils::OrdVector<Symbol>({DONT_CARE});
	const size_t num_of_delta_states{delta.num_of_states()};
	const auto num_of_levels{static_cast<Level>(levels.num_of_levels)};
	// The number of levels a transition spans; validate_nft_levels() leaves only targets on a higher level or level 0.
	const auto span = [&](const Level src_lvl, const Level trg_lvl) -> Level {
		return (trg_lvl == 0) ? (num_of_levels - src_lvl) : trg_lvl - src_lvl;
	};

	// Fresh states are numbered from num_of_states() in the order of the transitions they unwind, as add_state()
	//  would, one per inner level of a jump. A source keeps its post unless it has a jump or a DONT_CARE to spell out.
	size_t num_of_fresh_states{0};
	std::vector<State> rewritten_sources{};
	for (State source{0}; source < num_of_delta_states; ++source) {
		const Level src_lvl{levels[source]};
		bool rewritten{false};
		for (const SymbolPost& symbol_post : delta[source]) {
			const bool spelled{symbol_post.symbol == DONT_CARE && !dont_care_for_dont_care};
			for (const State target : symbol_post.targets) {
				const Level trg_lvl{levels[target]};
				if (const Level diff_lvl{span(src_lvl, trg_lvl)}; diff_lvl > 1) {
					num_of_fresh_states += diff_lvl - 1;
					rewritten = true;
				} else if (diff_lvl == 1 && spelled) {
					rewritten = true;
				}
			}
		}
		if (rewritten) { rewritten_sources.push_back(source); }
	}
	const size_t first_fresh{num_of_states()};
	if (num_of_fresh_states > 0) {
		delta.allocate(first_fresh + num_of_fresh_states);
		if (levels.size() < first_fresh + num_of_fresh_states) {
			levels.resize(first_fresh + num_of_fresh_states, DEFAULT_LEVEL);
		}
	}
	auto next_fresh{static_cast<State>(first_fresh)};

	// The one link of a chain from the fresh state @p fresh, over every replacement for DONT_CARE. A DONT_CARE among
	//  other replacements stands for any of them and is no letter of its own.
	const auto set_fresh_link = [&](const State fresh, const Symbol symbol, const State target) {
		StatePost& fresh_post{delta.mutable_state_post(fresh)};
		if (symbol == DONT_CARE && !dont_care_for_dont_care) {
			for (const Symbol replace_symbol : dont_care_symbol_replacements) {
				if (replace_symbol != DONT_CARE) { fresh_post.push_back(SymbolPost{replace_symbol, target}); }
			}
		} else {
			fresh_post.push_back(SymbolPost{symbol, target});
		}
	};

	// The moves of a spelled-out DONT_CARE post, merged into the rest of the post once it is complete.
	std::vector<std::pair<Symbol, State>> spelled_moves{};
	std::vector<State> fresh_targets{};
	for (const State source : rewritten_sources) {
		const Level src_lvl{levels[source]};
		StatePost state_post{};
		spelled_moves.clear();
		for (const SymbolPost& symbol_post : delta[source]) {
			const Symbol symbol{symbol_post.symbol};
			const bool spelled{symbol == DONT_CARE && !dont_care_for_dont_care};
			// Targets kept, then the fresh ones, all above the kept ones and numbered in increasing order.
			SymbolPost kept{symbol};
			fresh_targets.clear();
			for (const State target : symbol_post.targets) {
				const Level trg_lvl{levels[target]};
				const Level diff_lvl{span(src_lvl, trg_lvl)};
				if (diff_lvl == 1 && spelled) {
					// A DONT_CARE among other replacements is no letter, as in the chain links below.
					for (const Symbol replace_symbol : dont_care_symbol_replacements) {
						if (replace_symbol != DONT_CARE) { spelled_moves.emplace_back(replace_symbol, target); }
					}
				} else if (diff_lvl > 1) {
					// The first link connecting the original source state with an inner state.
					State inner_src{next_fresh++};
					levels[inner_src] = src_lvl + 1;
					if (spelled) {
						for (const Symbol replace_symbol : dont_care_symbol_replacements) {
							if (replace_symbol != DONT_CARE) { spelled_moves.emplace_back(replace_symbol, inner_src); }
						}
					} else {
						fresh_targets.push_back(inner_src);
					}

					// Links 1 to n-1 connecting inner states.
					// EPSILON reads as EPSILON on every level even under AppendDontCares.
					const Symbol inner_symbol{
						jump_mode == JumpMode::AppendDontCares && symbol != EPSILON ? DONT_CARE : symbol
					};
					for (Level inner_trg_lvl = src_lvl + 2,
							   pre_trg_lvl = (trg_lvl == 0) ? (num_of_levels - 1) : (trg_lvl - 1);
						 inner_trg_lvl - 1 < pre_trg_lvl; ++inner_trg_lvl) {
						const State inner_trg{next_fresh++};
						levels[inner_trg] = inner_trg_lvl;
						set_fresh_link(inner_src, inner_symbol, inner_trg);
						inner_src = inner_trg;
					}

					// The last link connecting the last inner state with the original target state.
					set_fresh_link(inner_src, inner_symbol, target);
				} else {
					kept.push_back(target);
				}
			}
			for (const State fresh : fresh_targets) { kept.push_back(fresh); }
			if (!kept.empty()) { state_post.push_back(std::move(kept)); }
		}

		if (!spelled_moves.empty()) {
			std::ranges::sort(spelled_moves);
			spelled_moves.erase(std::ranges::unique(spelled_moves).begin(), spelled_moves.end());
			StatePost merged{};
			auto post{state_post.begin()};
			for (auto move{spelled_moves.begin()}; move != spelled_moves.end();) {
				const Symbol symbol{move->first};
				for (; post != state_post.end() && post->symbol < symbol; ++post) {
					merged.push_back(std::move(*post));
				}
				SymbolPost spelled_post{symbol};
				for (; move != spelled_moves.end() && move->first == symbol; ++move) {
					spelled_post.push_back(move->second);
				}
				if (post != state_post.end() && post->symbol == symbol) {
					spelled_post.insert(post->target_span());
					++post;
				}
				merged.push_back(std::move(spelled_post));
			}
			for (; post != state_post.end(); ++post) { merged.push_back(std::move(*post)); }
			state_post = std::move(merged);
		}
		delta.mutable_state_post(source) = std::move(state_post);
	}
}

Nft Nft::unwind_jumps(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) const {
	internal::validate_nft_levels(*this, "unwind_jumps");
	Nft result{*this};
	result.unwind_jumps_inplace(dont_care_symbol_replacements, jump_mode);
	return result;
}

void Nft::unwind_jumps(
	Nft& result, const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode
) const {
	result = unwind_jumps(dont_care_symbol_replacements, jump_mode);
}

void Nft::wind_jumps_inplace(const JumpMode jump_mode) {
	internal::validate_nft_levels(*this, "wind_jumps_inplace");
	if (jump_mode == JumpMode::NoJump || levels.num_of_levels <= 1) { return; }
	const size_t num_of_states{this->num_of_states()};
	const size_t num_of_delta_states{delta.num_of_states()};

	// A skipped state is bypassed: a transition into it leads to the states in `bypass` instead.
	BoolVector skipped(num_of_states, false);
	std::vector<Symbol> skipped_symbol(num_of_states);
	std::vector<std::vector<State>> bypass(num_of_states);
	// An EPSILON jump reads nothing on every level it spans, so under AppendDontCares it cannot stand for EPSILON
	//  followed by DONT_CARE.
	const auto skips = [&](const State source, const Symbol symbol, const State target) {
		return skipped[target] && levels[target] > levels[source] &&
			   (jump_mode == JumpMode::AppendDontCares ? symbol != EPSILON : symbol == skipped_symbol[target]);
	};
	const auto resolve = [&](const State source, const SymbolPost& symbol_post) {
		std::vector<State> resolved{};
		for (const State target : symbol_post.targets) {
			if (skips(source, symbol_post.symbol, target)) {
				resolved.insert(resolved.end(), bypass[target].begin(), bypass[target].end());
			} else {
				resolved.push_back(target);
			}
		}
		std::ranges::sort(resolved);
		resolved.erase(std::ranges::unique(resolved).begin(), resolved.end());
		return resolved;
	};

	// From the highest level down, so that the targets of a state (on later levels or on level 0, which is never
	//  skipped) are resolved before the state and whole chains collapse.
	std::vector<State> candidates{};
	for (State state{0}; state < num_of_delta_states; ++state) {
		if (levels[state] != 0 && delta[state].size() == 1) { candidates.push_back(state); }
	}
	std::ranges::stable_sort(candidates, std::greater{}, [&](const State state) { return levels[state]; });
	bool found_skipped{false};
	for (const State state : candidates) {
		const SymbolPost& symbol_post{*delta[state].begin()};
		if (jump_mode == JumpMode::AppendDontCares && symbol_post.symbol != DONT_CARE) { continue; }
		const bool forward{std::ranges::all_of(symbol_post.targets, [&](const State target) {
			return levels[target] == 0 || levels[target] > levels[state];
		})};
		if (!forward) { continue; }
		bypass[state] = resolve(state, symbol_post);
		skipped_symbol[state] = symbol_post.symbol;
		skipped[state] = true;
		found_skipped = true;
	}
	if (!found_skipped) { return; }

	for (State source{0}; source < num_of_delta_states; ++source) {
		const StatePost& state_post{delta[source]};
		const bool rewritten{std::ranges::any_of(state_post, [&](const SymbolPost& symbol_post) {
			return std::ranges::any_of(symbol_post.targets, [&](const State target) {
				return skips(source, symbol_post.symbol, target);
			});
		})};
		if (!rewritten) { continue; }
		StatePost wound{};
		for (const SymbolPost& symbol_post : state_post) {
			const std::vector<State> targets{resolve(source, symbol_post)};
			wound.push_back(SymbolPost{symbol_post.symbol, std::span<const State>{targets}});
		}
		delta.mutable_state_post(source) = std::move(wound);
	}
}

Nft Nft::wind_jumps(const JumpMode jump_mode) const {
	Nft result{*this};
	result.wind_jumps_inplace(jump_mode);
	return result;
}

StateSet Nft::post(
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode
) const {
	MATA_ASSERT(std::ranges::all_of(states, [&](const State state) { return levels[state] == 0; }));

	// Computes the epsilon closure of a set of states.
	auto get_epsilon_closure = [&](const StateSet& states) {
		StateSet closure{states};
		std::queue<State> worklist;
		for (const State state : states) { worklist.push(state); }
		while (!worklist.empty()) {
			const State state = worklist.front();
			worklist.pop();
			for (const State target : post(state, EPSILON, symbol_level, EpsilonClosureOpt::None, jump_mode)) {
				if (!closure.contains(target)) {
					closure.insert(target);
					worklist.push(target);
				}
			}
		}
		return closure;
	};

	StateSet result{};
	// If we want to compute the epsilon cosure and the symbol is EPSILON, we can stay in the same zero states.
	if (symbol == EPSILON && (closes_before(epsilon_closure_opt) || closes_after(epsilon_closure_opt))) {
		result = states;
	}
	if (delta.empty()) { return result; }

	StateSet from_states = states;
	if (epsilon_closure_opt == EpsilonClosureOpt::Before) {
		// Before making the step using the symbol, we compute the epsilon closure.
		from_states = get_epsilon_closure(states);
	}

	StateSet used_nonzero_states; // To avoid cycling.
	std::stack<State> stack;
	for (const State state : from_states) { stack.push(state); }

	// Adds states (with zero level) to the result or enqueues them for further processing.
	auto add_to_result_or_enqueue = [&](const SmallStateSet& targets) {
		for (const State target : targets) {
			if (levels[target] == 0) {
				result.insert(target);
			} else if (!used_nonzero_states.contains(target)) {
				used_nonzero_states.insert(target);
				stack.push(target);
			}
		}
	};

	// The main loop.
	while (!stack.empty()) {
		const State current_state = stack.top();
		const Level current_level = levels[current_state];
		stack.pop();

		for (const SymbolPost& symbol_post : delta[current_state]) {
			// DONT_CARE does not match EPSILON.
			const Symbol transition_symbol = symbol_post.symbol;
			const bool is_one_of_symbols_epsilon = (symbol == EPSILON || transition_symbol == EPSILON);
			const bool is_one_of_symbols_dont_care = (symbol == DONT_CARE || transition_symbol == DONT_CARE);
			const bool is_symbol_match =
				(transition_symbol == symbol || (is_one_of_symbols_dont_care && !is_one_of_symbols_epsilon));
			if (current_level > symbol_level) {
				// The transition is behind us. Just go forward until next zero level state.
				add_to_result_or_enqueue(symbol_post.targets);
			} else if (current_level == symbol_level && is_symbol_match) {
				// We are exactly at the symbol_level and the symbol matches. Proceed.
				add_to_result_or_enqueue(symbol_post.targets);
			} else if (current_level < symbol_level) {
				// We are before the symbol_level. We need to check if we are jumping over the symbol_level or not.
				for (const State target : symbol_post.targets) {
					const Level target_level = levels[target];
					const bool are_we_jumping_over_the_symbol_level =
						(target_level > symbol_level || target_level == 0);
					if (are_we_jumping_over_the_symbol_level) {
						// We need to match the symbol based on the jump_mode.
						// DONT_CARE does not match EPSILON.
						const Symbol crossed_symbol{
							transition_symbol == EPSILON || jump_mode == JumpMode::RepeatSymbol ? transition_symbol
																								: DONT_CARE
						};
						const bool crossed_epsilon{symbol == EPSILON || crossed_symbol == EPSILON};
						const bool crossed_match{
							symbol == crossed_symbol ||
							((symbol == DONT_CARE || crossed_symbol == DONT_CARE) && !crossed_epsilon)
						};
						if (crossed_match) {
							if (target_level == 0) {
								result.insert(target);
							} else if (!used_nonzero_states.contains(target)) {
								used_nonzero_states.insert(target);
								stack.push(target);
							}
						}
					} else {
						// We are not jumping over the symbol_level, just go forward.
						if (!used_nonzero_states.contains(target)) {
							used_nonzero_states.insert(target);
							stack.push(target);
						}
					}
				}
			}
		}
	}

	if (epsilon_closure_opt == EpsilonClosureOpt::After) {
		// We need to compute the epsilon closure of the resulting states.
		return get_epsilon_closure(result);
	}

	return result;
}

namespace {

/// Picks the transitions of a state that @c internal::search_by_words() may fire, by symbol lookups in its post.
struct SymbolPostMoves {
	const Delta& delta;

	template <class Tuple, class Expand>
	void operator()(
		const internal::PostQuery& /*query*/,
		const State state,
		const internal::MoveFilter filter,
		const Tuple& /*positions*/,
		Expand& expand
	) const {
		const StatePost& state_post{delta[state]};
		if (filter.all) {
			for (const SymbolPost& symbol_post : state_post) {
				if (expand(symbol_post.symbol, symbol_post.targets)) { return; }
			}
			return;
		}
		if (const auto it = state_post.find(EPSILON); it != state_post.end() && expand(EPSILON, it->targets)) {
			return;
		}
		if (filter.symbol == EPSILON) { return; }
		if (const auto it = state_post.find(filter.symbol);
			it != state_post.end() && expand(filter.symbol, it->targets)) {
			return;
		}
		if (const auto it = state_post.find(DONT_CARE); it != state_post.end()) { expand(DONT_CARE, it->targets); }
	}
};

} // Anonymous namespace.

StateSet Nft::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const BoolVector& use_level,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode,
	const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config
) const {
	bool stopped{false};
	return internal::post_by_words(
		*this, delta.empty(), states, level_words, use_level, visited_zero_level_states, epsilon_closure_after,
		jump_mode, internal::PostStop{.is_early_exit_config = is_early_exit_config ? &is_early_exit_config : nullptr},
		stopped, SymbolPostMoves{delta}
	);
}

bool Nft::reaches_final_by_levels_(
	const std::vector<Word>& level_words, const bool match_prefix, const JumpMode jump_mode
) const {
	bool stopped{false};
	internal::post_by_words(
		*this, delta.empty(), StateSet{initial.begin(), initial.end()}, level_words,
		BoolVector(level_words.size(), true), nullptr, true, jump_mode,
		internal::PostStop{.at_final = true, .match_prefix = match_prefix}, stopped, SymbolPostMoves{delta}
	);
	return stopped;
}

StateSet Nft::post(
	const StateSet& states,
	const std::vector<Word>& level_words,
	const std::vector<Level>& word_levels,
	StateSet* visited_zero_level_states,
	const bool epsilon_closure_after,
	JumpMode jump_mode
) const {
	MATA_ASSERT(level_words.size() == word_levels.size());
	std::vector<Word> word_per_level(levels.num_of_levels);
	BoolVector use_level(levels.num_of_levels, false);
	for (size_t i = 0; i < level_words.size(); ++i) {
		use_level[word_levels[i]] = true;
		word_per_level[word_levels[i]] = level_words[i];
	}
	return post(states, word_per_level, use_level, visited_zero_level_states, epsilon_closure_after, jump_mode);
}

Nft& Nft::operator=(Nft&& other) noexcept {
	if (this != &other) {
		Automaton::operator=(std::move(other));
		// Only the 'Automaton' base of 'other' has been moved from; its own members are intact.
		// NOLINTNEXTLINE(bugprone-use-after-move)
		levels = std::move(other.levels);
		alphabets = std::exchange(other.alphabets, nullptr);
	}
	return *this;
}

State Nft::add_state() {
	const State state{Automaton::add_state()};
	levels.set(state);
	return state;
}

State Nft::add_state(const State state) {
	// Do not reset the level of a state that is already in this NFT; only newly added states get the default level.
	if (state >= levels.size()) { levels.resize(nfa::num_of_states_for(state), DEFAULT_LEVEL); }
	return Automaton::add_state(state);
}

State Nft::add_state_with_level(const Level level) {
	const State state{Automaton::add_state()};
	levels.set(state, level);
	return state;
}

State Nft::add_state_with_level(const State state, const Level level) {
	levels.set(state, level);
	return Automaton::add_state(state);
}

State Nft::insert_word_impl_(const State source, const Word& word, const State target) {
	MATA_ASSERT(!word.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());

	const size_t word_len = word.size();
	if (word_len == 1) {
		delta.add(source, word[0], target);
		return target;
	}

	// Add transition source --> inner_state.
	State inner_state = Automaton::add_state();
	delta.add(source, word[0], inner_state);

	// Add transitions inner_state --> inner_state
	State prev_state = inner_state;
	for (size_t idx{1}; idx < word_len - 1; idx++) {
		inner_state = Automaton::add_state();
		delta.add(prev_state, word[idx], inner_state);
		prev_state = inner_state;
	}

	// Add transition inner_state --> target
	delta.add(prev_state, word[word_len - 1], target);
	return target;
}

State Nft::insert_word(const State source, const Word& word, const State target) {
	// Ensure both states exist in the NFT.
	add_state(std::max(source, target));
	if (levels[source] != levels[target]) {
		throw std::invalid_argument{"Inserting word between source and target states with different levels."};
	}

	const auto first_new_state{static_cast<State>(num_of_states())};
	const State word_target{insert_word_impl_(source, word, target)};
	const size_t num_of_states_after{num_of_states()};
	const Level source_level{levels[source]};
	Level lvl{levels.next_level_after(source_level)};
	for (State state{first_new_state}; state < num_of_states_after; ++state, lvl = levels.next_level_after(lvl)) {
		add_state_with_level(state, lvl);
	}

	MATA_ASSERT(levels[word_target] == 0 || levels[num_of_states_after - 1] < levels[word_target]);

	return word_target;
}

State Nft::insert_word(const State source, const Word& word) {
	if (num_of_states() <= source) { add_state(source); }
	return insert_word(source, word, add_state_with_level(levels[source]));
}

State Nft::insert_word_by_levels(
	const State source, const std::vector<Word>& word_parts_on_levels, const State target
) {
	MATA_ASSERT(word_parts_on_levels.size() == levels.num_of_levels);
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());
	MATA_ASSERT(source < levels.size());
	MATA_ASSERT(target < levels.size());
	MATA_ASSERT(levels[source] == levels[target]);
	const Level from_to_level{levels[source]};

	if (levels.num_of_levels == 1) { return insert_word(source, word_parts_on_levels[0], target); }

	std::vector<Word::const_iterator> word_part_it_v(levels.num_of_levels);
	for (Level lvl{from_to_level}, i{0}; i < static_cast<Level>(levels.num_of_levels); ++i) {
		word_part_it_v[lvl] = word_parts_on_levels[lvl].begin();
		lvl = levels.next_level_after(lvl);
	}

	// This function retrieves the next symbol from a word part at a specified level and advances the corresponding
	// iterator. Returns EPSILON when the iterator reaches the end of the word part.
	auto get_next_symbol = [&](const Level lvl) {
		if (word_part_it_v[lvl] == word_parts_on_levels[lvl].end()) { return EPSILON; }
		return *(word_part_it_v[lvl]++);
	};

	// Add transition source --> inner_state.
	Level inner_lvl = levels.next_level_after(from_to_level);
	State inner_state = add_state_with_level(inner_lvl);
	delta.add(source, get_next_symbol(from_to_level), inner_state);

	// Add transition inner_state --> inner_state
	State prev_state = inner_state;
	Level prev_lvl = inner_lvl;
	const size_t max_word_part_len{std::ranges::max_element(word_parts_on_levels, [](const Word& a, const Word& b) {
									   return a.size() < b.size();
								   })->size()};
	if (const size_t word_total_len = levels.num_of_levels * max_word_part_len; word_total_len != 0) {
		for (size_t symbol_idx{1}; symbol_idx < word_total_len - 1; symbol_idx++) {
			inner_lvl = levels.next_level_after(prev_lvl);
			inner_state = add_state_with_level(inner_lvl);
			delta.add(prev_state, get_next_symbol(prev_lvl), inner_state);
			prev_state = inner_state;
			prev_lvl = inner_lvl;
		}
	}
	// Add transition inner_state --> target.
	delta.add(prev_state, get_next_symbol(prev_lvl), target);
	return target;
}

State Nft::insert_word_by_levels(const State source, const std::vector<Word>& word_parts_on_levels) {
	MATA_ASSERT(source < levels.size());
	return insert_word_by_levels(source, word_parts_on_levels, add_state_with_level(levels[source]));
}

State Nft::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols, const State target) {
	return insert_word(source, symbols, target);
}

State Nft::add_transition_by_levels(const State source, const std::vector<Symbol>& symbols) {
	return insert_word(source, symbols);
}

State Nft::add_transition_with_length(
	const State source, const Symbol symbol, const size_t length, const JumpMode jump_mode
) {
	MATA_ASSERT(source < num_of_states());

	if (length == 0) { return source; }

	MATA_ASSERT(levels[source] + length <= levels.num_of_levels);
	const auto target_level = static_cast<Level>((levels[source] + length) % levels.num_of_levels);
	const State target = add_state_with_level(target_level);

	if (length == 1 || jump_mode == JumpMode::RepeatSymbol) {
		delta.add(source, symbol, target);
		return target;
	}

	State inner_src = source;
	Level inner_level = levels[inner_src] + 1;
	for (size_t i = 0; i < length - 1; ++i, ++inner_level) {
		MATA_ASSERT(inner_level < levels.num_of_levels);
		const State inner_target = add_state_with_level(inner_level);
		delta.add(inner_src, symbol, inner_target);
		inner_src = inner_target;
	}
	MATA_ASSERT(inner_level == levels[source] + length);
	delta.add(inner_src, symbol, target);

	return target;
}

void Nft::add_transition_with_same_level_targets(
	State source, Symbol symbol, const StateSet& targets, JumpMode jump_mode
) {
	MATA_ASSERT(not targets.empty());
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(std::ranges::all_of(targets, [&](const State target) { return target < num_of_states(); }));

	const Level target_level = levels[targets.front()];
	const size_t trans_len = (target_level == 0 ? levels.num_of_levels : target_level) - levels[source];
	MATA_ASSERT(std::ranges::all_of(targets, [&](const State target) { return levels[target] == target_level; }));
	MATA_ASSERT(target_level == 0 || target_level > levels[source]);
	MATA_ASSERT(trans_len > 0);

	if (trans_len == 1 || jump_mode == JumpMode::RepeatSymbol) {
		StatePost& mutable_state_post = delta.mutable_state_post(source);
		auto mutable_symbol_post_it = mutable_state_post.find(symbol);
		if (mutable_symbol_post_it == mutable_state_post.end()) {
			if (mutable_state_post.empty() || mutable_state_post.back().symbol < symbol) {
				// Optimization: If the new symbol is greater than the last one, we can simply push it back.
				mutable_state_post.push_back({symbol, targets});
			} else {
				// Otherwise, we need to insert it in the correct position to keep the order.
				mutable_state_post.insert({symbol, targets});
			}
		} else {
			mutable_symbol_post_it->targets.insert(targets);
		}
		return;
	}

	State inner_src = source;
	Level inner_level = levels[inner_src] + 1;
	for (size_t i = 0; i < trans_len - 1; ++i, ++inner_level) {
		MATA_ASSERT(inner_level < levels.num_of_levels);
		const State inner_target = add_state_with_level(inner_level);
		delta.add(inner_src, symbol, inner_target);
		inner_src = inner_target;
	}
	MATA_ASSERT(inner_level == levels[source] + trans_len);
	StatePost& mutable_inner_state_post = delta.mutable_state_post(inner_src);
	MATA_ASSERT(mutable_inner_state_post.find(symbol) == mutable_inner_state_post.end());
	mutable_inner_state_post.insert(SymbolPost(symbol, targets));
}

void Nft::add_transition(
	const State source, const std::string& symbol_name, const State target, Alphabet* const alphabet
) {
	MATA_ASSERT(source < num_of_states());
	MATA_ASSERT(target < num_of_states());

	const Level source_level{levels[source]};
	const Level target_level{levels[target]};
	const size_t trans_len{(target_level == 0 ? levels.num_of_levels : target_level) - source_level};
	MATA_ASSERT(target_level == 0 || target_level > source_level);
	MATA_ASSERT(trans_len > 0);

	// Resolve the alphabet for each level the transition spans (source_level, next_level_after(source_level), ...)
	//  and translate symbol_name separately for each of them, since per-level alphabets (this->alphabets in
	//  AlphabetLevels::Mode::MultiLevel) may translate the same name to a different Symbol on different levels.
	auto resolve_level_alphabet{[&](const Level level) -> Alphabet& {
		if (alphabet != nullptr) { return *alphabet; }
		if (this->alphabets != nullptr) { return *this->alphabets->for_level(level); }
		throw std::runtime_error(
			"Nft::add_transition(): no alphabet available to translate symbol '" + symbol_name + "' for level " +
			std::to_string(level)
		);
	}};

	std::vector<Symbol> level_symbols;
	level_symbols.reserve(trans_len);
	Level lvl{source_level};
	for (size_t i{0}; i < trans_len; ++i, lvl = levels.next_level_after(lvl)) {
		level_symbols.push_back(resolve_level_alphabet(lvl).translate_symb(symbol_name));
	}

	if (std::ranges::all_of(level_symbols, [&](const Symbol symb) { return symb == level_symbols.front(); })) {
		// The affected levels agree on the translation of symbol_name: a single jump transition suffices.
		delta.add(source, level_symbols.front(), target);
		return;
	}

	// The affected levels disagree: unwind the jump into a sequence of ordinary, single-level transitions, each
	//  carrying its own level's translation of symbol_name.
	State inner_src{source};
	lvl = levels.next_level_after(source_level);
	for (size_t i{0}; i < trans_len - 1; ++i, lvl = levels.next_level_after(lvl)) {
		const State inner_target{add_state_with_level(lvl)};
		delta.add(inner_src, level_symbols[i], inner_target);
		inner_src = inner_target;
	}
	delta.add(inner_src, level_symbols.back(), target);
}

Nft& Nft::insert_identity(const State state, const std::vector<Symbol>& symbols, const JumpMode jump_mode) {
	for (const Symbol symbol : symbols) { insert_identity(state, symbol, jump_mode); }
	return *this;
}

Nft& Nft::insert_identity(const State state, const Alphabet* alphabet, const JumpMode jump_mode) {
	for (const Symbol symbol : get_symbols_to_work_with(alphabet, levels[state])) {
		insert_identity(state, symbol, jump_mode);
	}
	return *this;
}

Nft& Nft::insert_identity(const State state, const Symbol symbol, const JumpMode jump_mode) {
	add_state(state);
	// A full-span jump must start and end on level 0. AppendDontCares would pad it with DONT_CARE instead of
	//  repeating the symbol, which is no identity, so it keeps the explicit loop like NoJump.
	if (jump_mode == JumpMode::RepeatSymbol && levels[state] == 0) {
		delta.add(state, symbol, state);
	} else {
		insert_word(state, Word(levels.num_of_levels, symbol), state);
	}
	return *this;
}

std::shared_ptr<const mata::Alphabet>
	Nft::resolve_alphabet(const Alphabet* const alphabet, const std::optional<Level> level) const {
	if (alphabet != nullptr) {
		return {alphabet, [](const Alphabet*) {}};
	}
	if (this->alphabets != nullptr) { return this->alphabets->for_level(level); }
	return {std::make_shared<mata::EnumAlphabet>(EnumAlphabet{delta.get_used_symbols()})};
}

OrdVector<Symbol>
	Nft::get_symbols_to_work_with(const Alphabet* const alphabet, const std::optional<Level> level) const {
	return mata::nft::get_symbols_to_work_with(*this, alphabet, level);
}

bool Nft::contains_jump_transitions() const {
	if (levels.num_of_levels == 1) { return false; }

	for (const Transition& transition : delta.transitions()) {
		const Level src_level{levels[transition.source]};
		Level tgt_level{levels[transition.target]};
		if (tgt_level == 0) {
			// we want to check if the difference between src and tgt levels is at most 1 modulo levels.num_of_levels
			tgt_level = tgt_level + static_cast<Level>(levels.num_of_levels);
		}
		if (tgt_level - src_level != 1) { return true; }
	}
	return false;
}

void Nft::clear() {
	Automaton::clear();
	levels.clear();
}

Nft& Nft::unify_initial(const bool force_new_state) & {
	if (!force_new_state && (initial.empty() || initial.size() == 1)) { return *this; }

	const bool unified_state_is_final{initial.intersects_with(final)};
	// Nft::add_state() puts the new state on level 0 and grows `levels` along with `delta`. It also allocates the
	//  delta for the new state, hence 'mutable_state_post()' below cannot reallocate the delta.
	const State new_initial_state{add_state()};

	// Merge the state posts of all the original initial states symbol by symbol. The synchronized iterator yields
	//  the symbols in an increasing order, therefore the new state post stays sorted when appending to it.
	SynchronizedExistentialSymbolPostIterator sync_iterator{};
	sync_iterator.reserve(initial.size());
	for (const State orig_initial_state : initial) {
		const StatePost& state_post{delta.state_post(orig_initial_state)};
		sync_iterator.push_back(state_post.cbegin(), state_post.cend());
	}
	StatePost& new_state_post{delta.mutable_state_post(new_initial_state)};
	while (sync_iterator.advance()) {
		new_state_post.push_back(
			SymbolPost{sync_iterator.get_current_minimum()->symbol, sync_iterator.unify_targets()}
		);
	}

	if (unified_state_is_final) { final.insert(new_initial_state); }
	initial.clear();
	initial.insert(new_initial_state);
	return *this;
}

Nft& Nft::unify_final(const bool force_new_state) & {
	if (!force_new_state && (final.empty() || final.size() == 1)) { return *this; }

	const bool unified_state_is_initial{final.intersects_with(initial)};
	// Nft::add_state() puts the new state on level 0 and grows `levels` along with `delta`. It also allocates the
	//  delta for the new state, hence 'mutable_state_post()' below cannot reallocate the delta.
	const State new_final_state{add_state()};

	// A single pass over the delta: redirect every transition leading to a final state to the new final state, too.
	for (State source{0}; source < delta.num_of_states(); ++source) {
		for (SymbolPost& symbol_post : delta.mutable_state_post(source)) {
			if (std::ranges::any_of(symbol_post.targets, [&](const State target) { return final[target]; })) {
				// The new state is greater than any state in the delta, hence the targets remain sorted.
				symbol_post.targets.push_back(new_final_state);
			}
		}
	}

	if (unified_state_is_initial) { initial.insert(new_final_state); }
	final.clear();
	final.insert(new_final_state);
	return *this;
}

bool Nft::is_deterministic() const {
	if (initial.size() != 1) { return false; }
	if (delta.empty()) { return true; }

	const size_t aut_size{num_of_states()};
	for (State i = 0; i < aut_size; ++i) {
		const StatePost& state_post{delta[i]};
		bool has_dont_care{false};
		State dont_care_target{};
		for (const SymbolPost& symbol_post : state_post) {
			if (symbol_post.num_of_targets() != 1) { return false; }
			if (symbol_post.symbol == DONT_CARE) {
				has_dont_care = true;
				dont_care_target = *symbol_post.targets.begin();
			}
		}

		if (!has_dont_care) { continue; }
		for (const SymbolPost& symbol_post : state_post) {
			// DONT_CARE overlaps every non-epsilon concrete symbol.
			// Overlapping transitions are still deterministic when they lead to the same state.
			if (symbol_post.symbol != DONT_CARE && symbol_post.symbol != EPSILON &&
				*symbol_post.targets.begin() != dont_care_target) {
				return false;
			}
		}
	}
	return true;
}

bool Nft::is_complete(const OrdVector<Symbol>& symbols) const {
	if (initial.empty()) { return true; }
	const size_t states{num_of_states()};
	const bool epsilon_is_in_alphabet{!symbols.empty() && symbols.back() == EPSILON};

	const auto visit = [&](const State state, const auto& discover) {
		size_t num_of_exact_symbols{0};
		bool has_dont_care{false};
		bool has_epsilon{false};
		for (const SymbolPost& symbol_post : delta[state]) {
			if (symbol_post.symbol < DONT_CARE) {
				if (!haskey(symbols, symbol_post.symbol)) {
					throw std::runtime_error("is_complete: encountered a symbol that is not in the provided alphabet");
				}
				++num_of_exact_symbols;
			} else if (symbol_post.symbol == DONT_CARE) {
				has_dont_care = true;
			} else {
				MATA_ASSERT(symbol_post.symbol == EPSILON, "Nft::is_complete: unexpected special symbol.");
				has_epsilon = true;
				if (epsilon_is_in_alphabet) { ++num_of_exact_symbols; }
			}

			for (const State target_state : symbol_post.targets) { discover(target_state); }
		}

		// DONT_CARE covers every non-epsilon symbol. EPSILON only matches itself.
		return has_dont_care ? !epsilon_is_in_alphabet || has_epsilon : num_of_exact_symbols == symbols.size();
	};

	// Keep the dense worklist and its bitmap bounded even when only a few states are reachable.
	constexpr size_t max_bitmap_states{1U << 14};
	if (states <= max_bitmap_states) {
		std::vector<bool> visited(states);
		std::unordered_set<State> visited_out_of_domain{};
		std::vector<State> worklist{};
		const auto discover = [&](const State state) {
			if (state >= states) {
				if (visited_out_of_domain.insert(state).second) { worklist.push_back(state); }
				return;
			}
			if (!visited[state]) {
				visited[state] = true;
				worklist.push_back(state);
			}
		};
		for (const State state : initial) { discover(state); }
		// Breadth-first order is observable: the first offending state may return false or throw.
		for (size_t next{0}; next < worklist.size(); ++next) {
			if (!visit(worklist[next], discover)) { return false; }
		}
	} else {
		struct StateHash {
			size_t operator()(const State state) const { return hash_combine(size_t{0}, state); }
		};
		utils::detail::FlatTable<State, std::identity, StateHash, State> worklist{};
		for (const State state : initial) { worklist.insert(state); }
		const auto discover = [&](const State state) { worklist.insert(state); };
		for (size_t next{0}; next < worklist.size(); ++next) {
			if (!visit(worklist[next], discover)) { return false; }
		}
	}

	return true;
}

StateSet Nft::mk_epsilon_closure(const StateSet& source_states, const std::vector<Symbol>& epsilons) const {
	PostWorkspace workspace{};
	return mk_epsilon_closure(source_states, epsilons, workspace);
}

StateSet Nft::mk_epsilon_closure(
	const StateSet& source_states, const std::vector<Symbol>& epsilons, PostWorkspace& workspace
) const {
	// An empty selection considers no symbols as epsilons; the shared closure would otherwise substitute the
	//  relation's default epsilon and close over it.
	if (epsilons.empty()) { return source_states; }
	// The shared closure of mata::Delta reuses its buffers and keeps the visited states in a hash table sized to
	//  the closure, so the cost follows the closure instead of the number of states of the delta.
	return delta.epsilon_closure(source_states, epsilons, workspace);
}

void Nft::fill_alphabet(OnTheFlyAlphabet& alphabet_to_fill) const {
	// Distinct symbols only: a symbol used by n posts would otherwise be converted and hashed n times. DONT_CARE
	//  and EPSILON sort last and are no letters.
	const OrdVector<Symbol> used_symbols{delta.get_used_symbols()};
	for (const Symbol symbol : used_symbols) {
		if (symbol >= DONT_CARE) { break; }
		alphabet_to_fill.update_next_symbol_value(symbol);
		alphabet_to_fill.try_add_new_symbol(std::to_string(symbol), symbol);
	}
}

bool Nft::is_identical(const Nft& aut) const {
	// Nft's own is_identical() hides Automaton::is_identical() by name, so an unqualified call here
	//  would recurse into this very function instead of reaching the structural comparison.
	return levels.num_of_levels == aut.levels.num_of_levels && levels == aut.levels && Automaton::is_identical(aut);
}

bool mata::nft::internal::unwinding_changes(const Nft& nft, const OrdVector<Symbol>& dont_care_symbol_replacements) {
	if (nft.contains_jump_transitions()) { return true; }
	if (dont_care_symbol_replacements == OrdVector<Symbol>{DONT_CARE}) { return false; }
	return std::ranges::any_of(nft.delta, [](const StatePost& state_post) {
		return state_post.find(DONT_CARE) != state_post.end();
	});
}

OrdVector<Symbol> mata::nft::internal::letters_of(OrdVector<Symbol> symbols) {
	if (symbols.size() > 1) { symbols.erase(DONT_CARE); }
	return symbols;
}

void mata::nft::internal::append_shifted_levels(
	Levels& levels, const size_t num_of_states, const Levels& appended, const size_t appended_num_of_states
) {
	levels.resize(num_of_states);
	// The source range is read only after the last resize, so `appended` may alias `levels`.
	levels.resize(num_of_states + appended_num_of_states, DEFAULT_LEVEL);
	std::copy_n(
		appended.begin(), std::min(appended.size(), appended_num_of_states),
		levels.begin() + static_cast<std::ptrdiff_t>(num_of_states)
	);
}

mata::nfa::Nfa
	Nft::to_nfa_update_copy(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) const {
	internal::validate_nft_levels(*this, "to_nfa_update_copy");
	if (!internal::unwinding_changes(*this, dont_care_symbol_replacements)) { return to_nfa_copy(); }
	// Unwind a private copy and move it out instead of copying the unwound transducer once more.
	Nft unwound{*this};
	unwound.unwind_jumps_inplace(dont_care_symbol_replacements, jump_mode);
	return unwound.to_nfa_move();
}

mata::nfa::Nfa
	Nft::to_nfa_update_move(const OrdVector<Symbol>& dont_care_symbol_replacements, const JumpMode jump_mode) {
	unwind_jumps_inplace(dont_care_symbol_replacements, jump_mode);
	return to_nfa_move();
}

Nft Nft::apply(
	const mata::nfa::Nfa& nfa,
	const Level level_to_apply_on,
	const bool project_out_applied_level,
	const JumpMode jump_mode
) const {
	// A projected image is trimmed anyway; asking for it explicitly lets the composer race both directions, which
	//  matters for applying languages, where the forward composition can build orders of magnitude more dead states.
	return compose(
		Nft{nfa}, *this, 0, level_to_apply_on, project_out_applied_level, jump_mode, CompositionMode::Auto,
		project_out_applied_level ? CompositionNormalization::Trim : CompositionNormalization::Auto
	);
}

namespace {
// Build the projected product with a word directly. A state of the product is a transducer state and a word offset.
// Only non-EPSILON moves on the selected tape change the offset. Compute co-reachability first without allocating
// any product transitions, then emit the reachable part of that graph.
std::optional<Nft> apply_projected_literal(const Nft& nft, const Word& word, const Level tape) {
	const size_t states{nft.num_of_states()};
	// Small products do not amortize the reverse index; cap large ones at 64 MiB of reachability bits.
	constexpr size_t min_cells{size_t{1} << 21};
	constexpr size_t max_cells{size_t{1} << 29};
	if (word.size() < 4'096 || states == 0 || word.size() < states || states < min_cells / word.size() ||
		word.size() >= max_cells / states || nft.levels.size() < states ||
		std::ranges::any_of(word, [](Symbol s) { return s >= DONT_CARE; })) {
		return std::nullopt;
	}
	if (std::ranges::any_of(nft.levels, [](Level l) { return l > 1; }) ||
		std::ranges::any_of(nft.initial, [&](State s) { return nft.levels[s] != 0; }) ||
		std::ranges::any_of(nft.final, [&](State s) { return nft.levels[s] != 0; })) {
		return std::nullopt;
	}
	for (const Transition tr : nft.delta.transitions()) {
		const Level from{nft.levels[tr.source]}, to{nft.levels[tr.target]};
		if (tr.symbol == DONT_CARE || (from == to && !(from == 0 && tr.symbol == EPSILON))) { return std::nullopt; }
	}

	Nft result{Nft::with_levels(size_t{1})};
	if (nft.initial.empty() || nft.final.empty()) { return result; }
	const auto reverse{nft.delta.reverted(states)};
	const size_t end{word.size()};
	std::vector<bool> live((end + 1) * states);
	std::vector<State> current, next;
	const auto mark = [&](const size_t offset, const State state, std::vector<State>& queue) {
		const size_t key{offset * states + state};
		if (!live[key]) {
			live[key] = true;
			queue.push_back(state);
		}
	};
	// With no jumps, every non-EPSILON edge into a state comes from the opposite level.
	const auto visit = [](const StatePost& post, const bool consumes, const Symbol input, const auto& move) {
		if (!consumes) {
			for (const SymbolPost& edge : post) { move(edge, false); }
		} else {
			if (input != EPSILON) {
				if (const auto it{post.find(input)}; it != post.end()) { move(*it, true); }
			}
			if (!post.empty() && post.back().symbol == EPSILON) { move(post.back(), false); }
		}
	};
	for (const State state : nft.final) { mark(end, state, current); }
	for (size_t offset{end};; --offset) {
		for (size_t i{0}; i < current.size(); ++i) {
			const State state{current[i]};
			visit(
				reverse[state], nft.levels[state] != tape, offset == 0 ? EPSILON : word[offset - 1],
				[&](const SymbolPost& edge, const bool advance) {
					for (const State source : edge.targets) {
						if (advance) {
							mark(offset - 1, source, next);
						} else {
							mark(offset, source, current);
						}
					}
				}
			);
		}
		current.clear();
		if (offset == 0 || next.empty()) { break; }
		current.swap(next);
	}

	std::vector<State> ids(states, Limits::max_state), next_ids(states, Limits::max_state);
	const auto intern = [&](const size_t offset, const State state, std::vector<State>& row,
							std::vector<State>& queue) {
		if (!live[offset * states + state]) { return Limits::max_state; }
		State& id{row[state]};
		if (id == Limits::max_state) {
			id = result.add_state();
			queue.push_back(state);
		}
		return id;
	};
	next.clear();
	for (const State state : nft.initial) {
		if (const State id{intern(0, state, ids, current)}; id != Limits::max_state) { result.initial.insert(id); }
	}
	for (size_t offset{0}; !current.empty(); ++offset) {
		for (size_t i{0}; i < current.size(); ++i) {
			const State state{current[i]}, id{ids[state]};
			if (offset == end && nft.final.contains(state)) { result.final.insert(id); }
			const bool projected{nft.levels[state] == tape};
			visit(
				nft.delta[state], projected, offset == end ? EPSILON : word[offset],
				[&](const SymbolPost& edge, const bool advance) {
					const Symbol label{projected ? EPSILON : edge.symbol};
					for (const State target : edge.targets) {
						const State dest{
							advance ? intern(offset + 1, target, next_ids, next) : intern(offset, target, ids, current)
						};
						if (dest != Limits::max_state) { result.delta.add(id, label, dest); }
					}
				}
			);
		}
		for (const State state : current) { ids[state] = Limits::max_state; }
		current.clear();
		current.swap(next);
		ids.swap(next_ids);
	}
	return result;
}
} // namespace

Nft Nft::apply(
	const Word& word, const Level level_to_apply_on, const bool project_out_applied_level, const JumpMode jump_mode
) const {
	if (project_out_applied_level && levels.num_of_levels == 2 && level_to_apply_on < 2) {
		if (auto result{apply_projected_literal(*this, word, level_to_apply_on)}; result.has_value()) {
			return std::move(*result);
		}
	}
	return apply(nfa::builder::create_single_word_nfa(word), level_to_apply_on, project_out_applied_level, jump_mode);
}

bool Nft::make_complete(const Alphabet* const alphabet, const std::optional<std::vector<State>>& sink_states) {
	return make_complete(get_symbols_to_work_with(alphabet), sink_states);
}

bool Nft::make_complete(const OrdVector<Symbol>& symbols, const std::optional<std::vector<State>>& sink_states) {
	const size_t num_of_states_orig{this->num_of_states()};
	if (num_of_states_orig == 0) { return false; }

	const std::vector<State> sinks{[&] {
		auto sinks_val{sink_states.value_or(std::vector<State>{})};
		if (sinks_val.empty()) {
			for (Level level{0}; level < levels.num_of_levels; ++level) {
				sinks_val.push_back(add_state_with_level(level));
			}
		}
		MATA_ASSERT(
			sinks_val.size() == levels.num_of_levels,
			"Nft::make_complete: sink_states size must be equal to num_of_levels."
		);

		MATA_ASSERT( // NOLINT(*-assert-side-effect)
			[&] {
				for (Level level{0}; level < levels.num_of_levels; ++level) {
					const State sink_state{sinks_val[level]};
					if (sink_state >= this->num_of_states() || levels[sink_state] != level) { return false; }
				}
				return true;
			}(),
			"Nft::make_complete: sink_states must have correct levels and exist in the NFT.");
		return sinks_val;
	}()};

	auto next_level = [&](const Level level) {
		return (levels.num_of_levels == 1) ? level : (level + 1) % static_cast<Level>(levels.num_of_levels);
	};

	// Add missing transitions from original states to sink states. Both a state post and @p symbols are sorted, so one
	//  merge finds the missing symbols, and the completed post is built by appending, not by a sorted insert per
	//  missing symbol. A post may hold symbols outside @p symbols (e.g., EPSILON), which complete nothing.
	bool transition_added{false};
	const auto symbols_begin{symbols.begin()};
	const auto symbols_end{symbols.end()};
	StatePost completed_post{}; // Scratch buffer, moved into each rebuilt state post.
	for (State state{0}; state < num_of_states_orig; ++state) {
		// The constant accessor first: 'mutable_state_post()' allocates the posts up to 'state', which a complete
		//  state must not cause.
		const StatePost& post{delta[state]};
		auto symbols_it{symbols_begin};
		auto post_it{post.begin()};
		const auto post_end{post.end()};
		while (symbols_it != symbols_end) {
			while (post_it != post_end && post_it->symbol < *symbols_it) { ++post_it; }
			if (post_it == post_end || post_it->symbol != *symbols_it) { break; } // '*symbols_it' is missing.
			++post_it;
			++symbols_it;
		}
		if (symbols_it == symbols_end) { continue; }
		transition_added = true;
		const size_t num_of_missing_at_most{static_cast<size_t>(symbols_end - symbols_it)};

		const State sink{sinks[next_level(levels[state])]};
		StatePost& state_post{delta.mutable_state_post(state)}; // 'post' dangles from here.
		completed_post.clear(); // Reinitializes the scratch buffer after the move below.
		completed_post.reserve(state_post.size() + num_of_missing_at_most);
		symbols_it = symbols_begin;
		for (SymbolPost& symbol_post : state_post) {
			while (symbols_it != symbols_end && *symbols_it < symbol_post.symbol) {
				completed_post.emplace_back(*symbols_it, sink);
				++symbols_it;
			}
			if (symbols_it != symbols_end && *symbols_it == symbol_post.symbol) { ++symbols_it; }
			completed_post.emplace_back(std::move(symbol_post));
		}
		for (; symbols_it != symbols_end; ++symbols_it) { completed_post.emplace_back(*symbols_it, sink); }
		// A swap would also destroy a temporary for every completed state; the old post's buffer is rarely large enough
		//  for the next completed post anyway.
		state_post = std::move(completed_post);
	}

	// Add loops on sink states (from sink to a sink of the next level). They were created above, after every original
	//  state, so their posts are empty and the sorted @p symbols are appended in order.
	if (transition_added && num_of_states_orig < this->num_of_states()) {
		for (Level level{0}; level < levels.num_of_levels; ++level) {
			StatePost& sink_post{delta.mutable_state_post(sinks[level])};
			MATA_ASSERT(sink_post.empty(), "Nft::make_complete: the post of a fresh sink state must be empty.");
			sink_post.reserve(symbols.size());
			for (const Symbol symbol : symbols) { sink_post.emplace_back(symbol, sinks[next_level(level)]); }
		}
	}

	return transition_added;
}
