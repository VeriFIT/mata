// EXP-22: the interval projections of noodlification-intv.cc, projection(t, 0) and projection(t, 1) vs projections(t).
// Build it in a tree with interval-fusion.patch applied. The private functions live in an anonymous namespace, so this
// file includes the patched translation unit and the base projection() from base-projection.inc, which the README's
// command extracts from the unpatched file. The cache is warmed first: every timed call is a ProjectionCache hit, as
// most calls in Noodler are.
#include "noodlification-intv.cc"
#include <chrono>
#include <cstdio>
#include <random>

namespace mata::applications::strings::seg_nfaintv {
namespace {
#include "base-projection.inc"
} // namespace

int bench_main() {
	using nfaintv::Interval;
	struct Case {
		State pairs;
		size_t degree;
		Symbol width;
		double eps;
		int reps;
	};
	for (const Case c :
		 {Case{20, 2, 50, 0.0, 2'000}, Case{20, 2, 50, 0.2, 2'000}, Case{200, 2, 200, 0.0, 200},
		  Case{200, 2, 200, 0.2, 200}}) {
		std::mt19937 rng{7};
		NftIntv t{2 * c.pairs};
		t.levels = nft::Levels{2, std::vector<Level>(2 * c.pairs)};
		for (State p{0}; p < c.pairs; ++p) { t.levels[2 * p + 1] = 1; }
		std::uniform_int_distribution<State> pick{0, c.pairs - 1};
		std::uniform_int_distribution<Symbol> lo{0, 1'000};
		std::bernoulli_distribution is_eps{c.eps};
		auto label = [&] {
			if (is_eps(rng)) { return Interval{EPSILON}; }
			const Symbol l{lo(rng)};
			return Interval{l, l + c.width};
		};
		for (State p{0}; p < c.pairs; ++p) {
			for (size_t k{0}; k < c.degree; ++k) {
				t.delta.add(2 * p, label(), 2 * pick(rng) + 1);
				t.delta.add(2 * p + 1, label(), 2 * pick(rng));
			}
			if (p % 7 == 0) { t.final.insert(2 * p); }
		}
		t.initial.insert(0);
		const NfaIntv base0{projection(t, 0)}, base1{projection(t, 1)};
		const auto [cand0, cand1]{projections(t)};
		const bool same{
			nfaintv::are_equivalent(base0, cand0) && nfaintv::are_equivalent(base1, cand1) &&
			base0.num_of_states() == cand0.num_of_states() && base1.num_of_states() == cand1.num_of_states()
		};
		double base_ms{0}, candidate_ms{0};
		for (int round{0}; round < 5; ++round) {
			auto start{std::chrono::steady_clock::now()};
			for (int r{0}; r < c.reps; ++r) {
				volatile size_t s{projection(t, 0).num_of_states() + projection(t, 1).num_of_states()};
				(void) s;
			}
			base_ms += std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
			start = std::chrono::steady_clock::now();
			for (int r{0}; r < c.reps; ++r) {
				auto [a, b]{projections(t)};
				volatile size_t s{a.num_of_states() + b.num_of_states()};
				(void) s;
			}
			candidate_ms += std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
		}
		std::printf(
			"pairs=%u deg=%zu eps=%.1f same=%d base=%.5fms candidate=%.5fms ratio=%.3f\n", c.pairs, c.degree, c.eps,
			same, base_ms / 5 / c.reps, candidate_ms / 5 / c.reps, candidate_ms / base_ms
		);
	}
	return 0;
}
} // namespace mata::applications::strings::seg_nfaintv

int main() { return mata::applications::strings::seg_nfaintv::bench_main(); }
