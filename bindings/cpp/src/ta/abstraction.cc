/** @file
 * @brief Residual predicate and bounded-context abstractions of ranked tree automata.
 */

#include "mata/ta/abstraction.hh"

#include "trees.hh"

#include <stdexcept>
#include <vector>

using mata::ffi::TreeSink;
using mata::ffi::TreeSource;

namespace mata::ta {

Ta intersection(const Ta& lhs, const Ta& rhs) {
	TreeSink<Ta> result{lhs.delta.alphabet()};
	return result.take(ffi::ta_intersection(TreeSource{lhs}, TreeSource{rhs}, result));
}

Ta collapse_by_predicates(
	const Ta& subject, const std::initializer_list<const Ta*> predicates, const bool whole_languages
) {
	return collapse_by_predicates(
		subject, std::span<const Ta* const>{predicates.begin(), predicates.size()}, whole_languages
	);
}

Ta collapse_by_predicates(const Ta& subject, const std::vector<Ta>& predicates, const bool whole_languages) {
	std::vector<const Ta*> view{};
	view.reserve(predicates.size());
	for (const Ta& predicate : predicates) { view.push_back(&predicate); }
	return collapse_by_predicates(subject, std::span<const Ta* const>{view.data(), view.size()}, whole_languages);
}

Ta collapse_by_predicates(const Ta& subject, const std::span<const Ta* const> predicates, const bool whole_languages) {
	std::vector<TreeSource<Ta>> sources{};
	for (const Ta* predicate : predicates) {
		if (predicate == nullptr) { throw std::invalid_argument("collapse_by_predicates: null predicate"); }
		sources.emplace_back(*predicate);
	}
	const std::vector<ffi::TreeParts> arguments{sources.begin(), sources.end()};

	TreeSink<Ta> result{subject.delta.alphabet()};
	return result.take(ffi::ta_collapse_by_predicates(TreeSource{subject}, arguments, whole_languages, result));
}

Ta collapse_by_height(const Ta& subject, const size_t height) {
	TreeSink<Ta> result{subject.delta.alphabet()};
	return result.take(ffi::ta_collapse_by_height(TreeSource{subject}, height, result));
}

} // namespace mata::ta
