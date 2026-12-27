// The C interface between the benchmark and libmata. An automaton crosses it as an owning `Nfa*`.
// Operations live in cpp/ops/<name>.cc, one file per Rust module of src/ops/, and return null when libmata threw.
#ifndef MATA_CORE_BENCH_GLUE_HH
#define MATA_CORE_BENCH_GLUE_HH

#include <cstddef>
#include <cstdint>
#include <exception>
#include <iostream>
#include <utility>

#include "mata/nfa/nfa.hh"

using mata::nfa::Nfa;

/// Runs @p f, returning its result, or @p failed (after printing the message) if it threw.
template <typename F, typename R> R guarded(F&& f, R failed) noexcept {
	try {
		return std::forward<F>(f)();
	} catch (const std::exception& ex) {
		std::cerr << "libmata threw: " << ex.what() << "\n";
		return failed;
	}
}

/// A heap copy of @p aut for the Rust side to own, or null if libmata threw.
template <typename F> Nfa* boxed(F&& f) noexcept {
	return guarded([&]() -> Nfa* { return new Nfa(std::forward<F>(f)()); }, static_cast<Nfa*>(nullptr));
}

#endif
