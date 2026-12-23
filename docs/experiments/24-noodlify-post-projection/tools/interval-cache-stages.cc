// Stage times of the interval projection() on dumped explicit segment transducers, converted with NftIntv::from_nft.
// Usage: stages <list, in call order>; one ProjectionCache per instance directory, as one per Noodler process.
#include "mata/nft/builder.hh"
#include "noodlification-intv.cc"
#include <chrono>
#include <cstdio>
#include <fstream>

namespace mata::applications::strings::seg_nfaintv {
namespace {
using Clock = std::chrono::steady_clock;
double t_scan{}, t_key{}, t_find{}, t_reduce{}, t_insert{}, t_copy{};
size_t hits{}, misses{};
double since(Clock::time_point& s) {
	const auto n{Clock::now()};
	const double d{std::chrono::duration<double>(n - s).count()};
	s = n;
	return d;
}
NfaIntv projection_timed(ProjectionCache& cache, const NftIntv& transducer, const Level level) {
	auto s{Clock::now()};
	NfaIntv projected{transducer.num_of_states(), transducer.initial, transducer.final};
	nfaintv::IntervalPostBuilder builder{};
	bool has_epsilon{false};
	for (State source{0}, num_of_states{static_cast<State>(transducer.num_of_states())}; source < num_of_states;
		 ++source) {
		if (transducer.levels[source] != nft::DEFAULT_LEVEL) { continue; }
		for (const IntervalPost::Entry& first : transducer.delta[source]) {
			for (const State target : first.targets) {
				if (transducer.levels[target] == nft::DEFAULT_LEVEL) {
					has_epsilon = has_epsilon || first.interval().is_epsilon();
					builder.add(first.interval(), target);
					continue;
				}
				for (const IntervalPost::Entry& second : transducer.delta[target]) {
					const Interval label{level == 0 ? first.interval() : second.interval()};
					has_epsilon = has_epsilon || label.is_epsilon();
					builder.add(label, second.targets);
				}
			}
		}
		if (!builder.empty()) { projected.delta.mutable_post(source) = builder.build(); }
	}
	projected.trim();
	t_scan += since(s);
	ProjectionCache::Key key{ProjectionCache::key(projected, has_epsilon)};
	t_key += since(s);
	if (const NfaIntv* const cached{cache.find(key)}) {
		t_find += since(s);
		++hits;
		NfaIntv r{*cached};
		t_copy += since(s);
		return r;
	}
	t_find += since(s);
	++misses;
	NfaIntv reduced{reduced_projection(std::move(projected), has_epsilon)};
	t_reduce += since(s);
	cache.insert(std::move(key), reduced);
	t_insert += since(s);
	return reduced;
}
} // namespace
int main_(char** argv) {
	std::ifstream list{argv[1]};
	std::string file, dir;
	auto cache{std::make_unique<ProjectionCache>()};
	while (std::getline(list, file)) {
		const std::string d{std::filesystem::path{file}.parent_path().string()};
		if (d != dir) {
			dir = d;
			cache = std::make_unique<ProjectionCache>();
		}
		nft::Nft t;
		try {
			t = nft::builder::parse_from_mata(std::filesystem::path{file});
		} catch (...) { continue; }
		const NftIntv ti{NftIntv::from_nft(t)};
		for (Level l{0}; l < 2; ++l) {
			volatile size_t n{projection_timed(*cache, ti, l).num_of_states()};
			(void) n;
		}
	}
	std::printf(
		"hits %zu misses %zu scan %.3f key %.3f find %.3f copy %.3f reduce %.3f insert %.3f\n", hits, misses, t_scan,
		t_key, t_find, t_copy, t_reduce, t_insert
	);
	return 0;
}
} // namespace mata::applications::strings::seg_nfaintv
int main(int, char** argv) { return mata::applications::strings::seg_nfaintv::main_(argv); }
