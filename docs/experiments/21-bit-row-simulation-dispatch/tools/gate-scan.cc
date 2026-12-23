// For each .mata file on stdin: whether the class-row pruning of the simulation quotient can apply, by the sum of the
//  squared widths of posts of at least 16 targets against four times the squared number of states (an upper bound on
//  the classes, so a file that fails here never takes it).
#include <filesystem>
#include <iostream>
#include <string>

#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"

using namespace mata;

int main() {
	std::string path{};
	size_t files{0};
	size_t wide_posts_files{0};
	size_t gate_files{0};
	while (std::getline(std::cin, path)) {
		nfa::Nfa aut{};
		try {
			aut = nfa::builder::parse_from_mata(std::filesystem::path{path});
		} catch (const std::exception&) { continue; }
		++files;
		size_t pairwise{0};
		size_t wide{0};
		for (State q{0}; q < aut.num_of_states(); ++q) {
			for (const auto& post : aut.delta[q]) {
				if (post.targets.size() >= 16) {
					pairwise += post.targets.size() * post.targets.size();
					++wide;
				}
			}
		}
		const size_t n{aut.num_of_states()};
		if (wide > 0) { ++wide_posts_files; }
		if (wide > 0 && pairwise >= 4 * n * n) {
			++gate_files;
			std::cout << "gate " << path << " states=" << n << " wide_posts=" << wide << '\n';
		}
	}
	std::cout << "files=" << files << " with_wide_posts=" << wide_posts_files << " passing_upper_bound=" << gate_files
			  << '\n';
}
