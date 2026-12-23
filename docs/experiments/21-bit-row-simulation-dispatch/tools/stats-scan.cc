// Prints name, states, transitions, symbols and the largest out-degree per symbol of each .mata file on stdin.
#include <algorithm>
#include <filesystem>
#include <iostream>
#include <string>

#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"

using namespace mata;

int main() {
	std::string path{};
	while (std::getline(std::cin, path)) {
		nfa::Nfa aut{};
		try {
			aut = nfa::builder::parse_from_mata(std::filesystem::path{path});
		} catch (const std::exception&) { continue; }
		size_t max_targets{0};
		size_t symbol_posts{0};
		for (State q{0}; q < aut.delta.num_of_states(); ++q) {
			for (const auto& post : aut.delta[q]) {
				max_targets = std::max(max_targets, post.targets.size());
				++symbol_posts;
			}
		}
		std::cout << std::filesystem::path{path}.filename().string() << ' ' << aut.num_of_states() << ' '
				  << aut.delta.num_of_transitions() << ' ' << aut.delta.get_used_symbols().size() << ' ' << symbol_posts
				  << ' ' << max_targets << '\n';
	}
}
