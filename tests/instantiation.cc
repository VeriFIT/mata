/* instantiation.cc -- instantiates the container templates in full (#769).
 *
 * A member of a class template that nothing calls is never compiled, so one that cannot compile goes unnoticed. The
 * explicit instantiations compile every ordinary member, and the test calls the member templates they leave out.
 */

#include <catch2/catch_test_macros.hpp>

#include "mata/nfa/nfa.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/sparse-set.hh"

template class mata::utils::OrdVector<unsigned long>;
template class mata::utils::SparseSet<unsigned long>;

TEST_CASE("Container member templates compile with a named predicate - issue #769") {
	const auto is_odd = [](const auto value) { return value % 2 == 1; };

	mata::utils::OrdVector<unsigned long> by_value{1, 2, 3};
	by_value.filter(is_odd);
	CHECK(by_value == mata::utils::OrdVector<unsigned long>{1, 3});

	mata::utils::OrdVector<unsigned long> by_index{10, 20, 30};
	by_index.filter_indexes(is_odd);
	CHECK(by_index == mata::utils::OrdVector<unsigned long>{20});

	mata::utils::SparseSet<unsigned long> sparse_set{1, 2, 3};
	sparse_set.filter(is_odd);
	CHECK(sparse_set == mata::utils::SparseSet<unsigned long>{1, 3});

	mata::nfa::StatePost state_post{};
	state_post.insert(mata::nfa::SymbolPost{1, 0});
	state_post.insert(mata::nfa::SymbolPost{2, 0});
	const auto has_odd_symbol = [](const mata::nfa::SymbolPost& symbol_post) { return symbol_post.symbol % 2 == 1; };
	state_post.filter(has_odd_symbol);
	REQUIRE(state_post.size() == 1);
	CHECK(state_post.front().symbol == 1);
}
