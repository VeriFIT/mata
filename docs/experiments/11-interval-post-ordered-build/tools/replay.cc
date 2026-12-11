#include "mata/applications/strings.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nftintv/builder.hh"
#include "mata/nftintv/operations.hh"

#include <chrono>
#include <filesystem>
#include <iostream>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

namespace fs = std::filesystem;
using mata::State;
using mata::nfaintv::NfaIntv;
using mata::nftintv::NftIntv;
using Clock = std::chrono::steady_clock;

struct Digest {
	uint64_t value = 14'695'981'039'346'656'037ull;
	void add(uint64_t x) { value = (value ^ x) * 1'099'511'628'211ull; }
	template <typename Aut> void automaton(const Aut& aut) {
		add(aut.num_of_states());
		if constexpr (requires { aut.levels; }) { add(aut.levels.num_of_levels); }
		add(aut.initial.size());
		for (auto q : aut.initial) { add(q); }
		add(aut.final.size());
		for (auto q : aut.final) { add(q); }
		for (State q = 0; q < aut.num_of_states(); ++q) {
			if constexpr (requires { aut.levels; }) { add(aut.levels[q]); }
			add(aut.delta[q].size());
			for (const auto& entry : aut.delta[q]) {
				add(entry.lo);
				add(entry.hi);
				add(entry.targets.size());
				for (auto t : entry.targets) { add(t); }
			}
		}
	}
};

std::vector<std::shared_ptr<NfaIntv>> load(const std::string& base, const std::string& kind) {
	std::vector<std::shared_ptr<NfaIntv>> result;
	for (size_t i = 0;; ++i) {
		const fs::path path{base + "-" + kind + std::to_string(i) + ".mata"};
		if (!fs::exists(path)) { return result; }
		result.push_back(std::make_shared<NfaIntv>(mata::nfaintv::builder::parse_from_mata(path)));
	}
}

int main(int argc, char** argv) {
	const bool direct = argc > 1 && std::string{argv[1]} == "--direct";
	for (int i = direct ? 2 : 1; i < argc; ++i) {
		const std::string base{argv[i]};
		Digest digest;
		if (direct) {
			NftIntv nft{mata::nftintv::builder::parse_from_mata(fs::path{base})};
			mata::nftintv::StateRenaming renaming;
			const auto start = Clock::now();
			const auto reduced = mata::nftintv::reduce(nft, &renaming);
			const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
			digest.automaton(reduced);
			for (State q = 0; q < nft.num_of_states(); ++q) { digest.add(renaming.at(q)); }
			std::cout << base << ',' << reduced.num_of_states() << ',' << digest.value << ',' << ns << '\n';
			continue;
		}
		const auto nft =
			std::make_shared<NftIntv>(mata::nftintv::builder::parse_from_mata(fs::path{base + "-nft.mata"}));
		auto inputs = load(base, "in");
		auto outputs = load(base, "out");
		const auto start = Clock::now();
		const auto noodles = mata::applications::strings::seg_nfaintv::noodlify_for_transducer(nft, inputs, outputs);
		const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
		std::unordered_map<const void*, uint64_t> aut_digest;
		const auto hash_automaton = [&](const auto& ptr) {
			const auto [it, inserted] = aut_digest.try_emplace(ptr.get());
			if (inserted) {
				Digest element;
				element.automaton(*ptr);
				it->second = element.value;
			}
			digest.add(it->second);
		};
		for (const auto& noodle : noodles) {
			digest.add(noodle.size());
			for (const auto& element : noodle) {
				digest.add(element.input_index);
				digest.add(element.output_index);
				hash_automaton(element.transducer);
				hash_automaton(element.input_aut);
				hash_automaton(element.output_aut);
			}
		}
		std::cout << base << ',' << noodles.size() << ',' << digest.value << ',' << ns << '\n';
	}
}
