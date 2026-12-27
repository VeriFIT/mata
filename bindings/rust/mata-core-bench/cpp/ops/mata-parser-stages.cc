#include <string>
#include <vector>

#include "glue.hh"
#include "mata/nfa/builder.hh"
#include "mata/parser/mintermization.hh"
#include "mata/parser/parser.hh"

extern "C" {

/// The general reader with a caller's map from state names to states: parse_mf, IntermediateAut,
/// Mintermization and builder::construct. Returns the flat automata and their state maps as pairs of
/// (name, state) strings, or null and the exception as `error`.
uint32_t* mcb_parse_with_state_maps(
	const char* text,
	const char* const* prebound_names,
	const uint32_t* prebound_states,
	size_t prebound_count,
	size_t* len,
	std::string** error
) noexcept {
	try {
		mata::OnTheFlyAlphabet alphabet;
		mata::nfa::builder::NameStateMap state_map;
		for (size_t i = 0; i < prebound_count; ++i) { state_map.emplace(prebound_names[i], prebound_states[i]); }
		const mata::parser::Parsed parsed{mata::parser::parse_mf(std::string{text}, true)};
		auto inter_automata{mata::IntermediateAut::parse_from_mf(parsed)};
		mata::Mintermization mintermization;
		std::vector<mata::IntermediateAut> mintermized;
		for (auto& inter_aut : inter_automata) {
			mintermized.push_back(inter_aut.is_bitvector() ? mintermization.mintermize(inter_aut) : inter_aut);
		}
		std::vector<uint32_t> out;
		for (auto& inter_aut : mintermized) {
			auto local_map = state_map;
			Nfa aut{mata::nfa::builder::construct(inter_aut, &alphabet, &local_map)};
			const size_t n = aut.num_of_states();
			out.push_back(n);
			out.push_back(aut.initial.size());
			for (const mata::State q : aut.initial) { out.push_back(q); }
			out.push_back(aut.final.size());
			for (const mata::State q : aut.final) { out.push_back(q); }
			for (mata::State q = 0; q < n; ++q) {
				const auto& post = aut.delta[q];
				out.push_back(post.size());
				for (const auto& symbol_post : post) {
					out.push_back(symbol_post.symbol);
					out.push_back(symbol_post.targets.size());
					for (const mata::State t : symbol_post.targets) { out.push_back(t); }
				}
			}
			out.push_back(static_cast<uint32_t>(local_map.size()));
			for (const auto& [name, state] : local_map) {
				out.push_back(name.size());
				for (const char c : name) { out.push_back(static_cast<uint32_t>(c)); }
				out.push_back(state);
			}
		}
		auto* words = new uint32_t[out.size()];
		std::copy(out.begin(), out.end(), words);
		*len = out.size();
		return words;
	} catch (const std::exception& ex) {
		*error = new std::string{ex.what()};
		return nullptr;
	}
}

} // extern "C"
