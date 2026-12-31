/** @file
 * @brief Antichain-based language inclusion for ranked bottom-up tree automata.
 */

#include "mata/ta/inclusion.hh"

#include "../ffi/check.hh"
#include "trees.hh"

using mata::ffi::TreeSource;

bool mata::ta::is_included(const Ta& smaller, const Ta& bigger, Tree* counterexample) {
	bool result{};
	ffi::FoundTree rejected{counterexample};
	ffi::check(ffi::ta_is_included(TreeSource{smaller}, TreeSource{bigger}, result, rejected));
	return result;
}
