#include <algorithm>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

#include "glue.hh"
#include "mata/nft/builder.hh"
#include "mata/parser/parser.hh"

using mata::nft::Nft;

namespace {

void append_flat(const Nft& aut, std::vector<uint32_t>& out) {
	const size_t n{aut.num_of_states()};
	out.push_back(n);
	out.push_back(aut.initial.size());
	for (const mata::State q : aut.initial) { out.push_back(q); }
	out.push_back(aut.final.size());
	for (const mata::State q : aut.final) { out.push_back(q); }
	for (mata::State q = 0; q < n; ++q) {
		const auto& post{aut.delta[q]};
		out.push_back(post.size());
		for (const auto& symbol_post : post) {
			out.push_back(symbol_post.symbol);
			out.push_back(symbol_post.targets.size());
			for (const mata::State target : symbol_post.targets) { out.push_back(target); }
		}
	}
	out.push_back(aut.levels.num_of_levels);
	out.push_back(aut.levels.size());
	for (const mata::Level level : aut.levels) { out.push_back(level); }
}

void append_map(const mata::nft::builder::NameStateMap& map, std::vector<uint32_t>& out) {
	std::vector<std::pair<std::string, mata::State>> entries;
	entries.reserve(map.size());
	for (const auto& [name, state] : map) { entries.emplace_back(name, state); }
	std::ranges::sort(entries);
	out.push_back(entries.size());
	for (const auto& [name, state] : entries) {
		out.push_back(name.size());
		for (const unsigned char byte : name) { out.push_back(byte); }
		out.push_back(state);
	}
}

} // namespace

extern "C" {

/// Raw ParsedSection construction, retaining %Levels. Each section starts with a copy of the prebound map.
/// Returns length-prefixed flat NFTs followed by name-sorted state maps, or null and the exception as `error`.
uint32_t* mcb_nft_parse_with_state_maps(
	const char* text,
	const char* const* prebound_names,
	const uint32_t* prebound_states,
	size_t prebound_count,
	size_t* len,
	std::string** error
) noexcept {
	try {
		mata::OnTheFlyAlphabet alphabet;
		mata::nft::builder::NameStateMap state_map;
		for (size_t i = 0; i < prebound_count; ++i) { state_map.emplace(prebound_names[i], prebound_states[i]); }
		const mata::parser::Parsed parsed{mata::parser::parse_mf(std::string{text})};
		std::vector<uint32_t> out;
		for (const auto& section : parsed) {
			auto local_map{state_map};
			const Nft aut{mata::nft::builder::construct(section, &alphabet, &local_map)};
			std::vector<uint32_t> flat;
			append_flat(aut, flat);
			out.push_back(flat.size());
			out.insert(out.end(), flat.begin(), flat.end());
			append_map(local_map, out);
		}
		auto* words{new uint32_t[out.size()]};
		std::copy(out.begin(), out.end(), words);
		*len = out.size();
		return words;
	} catch (const std::exception& ex) {
		*error = new std::string{ex.what()};
		return nullptr;
	}
}

} // extern "C"
