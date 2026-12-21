#include "mata/ta/inclusion.hh"

#include <catch2/catch_test_macros.hpp>

#include <utility>
#include <vector>

using namespace mata::ta;

namespace {

void check_counterexample(const Ta& smaller, const Ta& bigger, const Tree& counterexample) {
	CHECK(smaller.accepts(counterexample));
	CHECK_FALSE(bigger.accepts(counterexample));
}

Ta token_initial() {
	Ta aut{};
	const State idle{aut.add_state()};
	const State marked{aut.add_state()};
	aut.final.insert(marked);
	aut.add_transition(0, idle);
	aut.add_transition(1, marked);
	aut.add_transition(2, {idle, idle}, idle);
	aut.add_transition(2, {marked, idle}, marked);
	aut.add_transition(2, {idle, marked}, marked);
	return aut;
}

Ta token_bad() {
	Ta aut{};
	const State idle{aut.add_state()};
	const State marked{aut.add_state()};
	const State bad{aut.add_state()};
	aut.final.insert(bad);
	aut.add_transition(0, idle);
	aut.add_transition(1, marked);
	aut.add_transition(2, {idle, idle}, idle);
	aut.add_transition(3, {idle, idle}, marked);
	aut.add_transition(2, {marked, idle}, marked);
	aut.add_transition(2, {idle, marked}, marked);
	aut.add_transition(3, {marked, idle}, bad);
	aut.add_transition(3, {idle, marked}, bad);
	aut.add_transition(2, {marked, marked}, bad);
	aut.add_transition(3, {marked, marked}, bad);
	for (const State left : {idle, marked, bad}) {
		aut.add_transition(2, {bad, left}, bad);
		aut.add_transition(2, {left, bad}, bad);
		aut.add_transition(3, {bad, left}, bad);
		aut.add_transition(3, {left, bad}, bad);
	}
	return aut;
}

} // namespace

TEST_CASE("mata::ta::is_included accepts inclusion and returns a valid tree counterexample") {
	Ta smaller{};
	const State small_leaf{smaller.add_state()};
	const State small_root{smaller.add_state()};
	smaller.final.insert(small_root);
	smaller.add_transition(0, small_leaf);
	smaller.add_transition(1, {small_leaf}, small_root);

	Ta bigger{};
	const State big_leaf{bigger.add_state()};
	const State big_root{bigger.add_state()};
	const State other_leaf{bigger.add_state()};
	bigger.final = {big_root, other_leaf};
	bigger.add_transition(0, big_leaf);
	bigger.add_transition(1, {big_leaf}, big_root);
	bigger.add_transition(2, other_leaf);

	Tree unchanged{99};
	CHECK(is_included(smaller, bigger, &unchanged));
	CHECK(unchanged == Tree{99});

	Ta missing_root{};
	const State missing_leaf{missing_root.add_state()};
	missing_root.final.insert(missing_leaf);
	missing_root.add_transition(0, missing_leaf);
	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, missing_root, &counterexample));
	check_counterexample(smaller, missing_root, counterexample);
	CHECK(counterexample == Tree{1, {Tree{0}}});
}

TEST_CASE("mata::ta::is_included bootstraps nullary-only languages and handles empty languages") {
	Ta single{};
	const State single_root{single.add_state()};
	single.final.insert(single_root);
	single.add_transition(0, single_root);

	Ta two_leaves{};
	const State first{two_leaves.add_state()};
	const State second{two_leaves.add_state()};
	two_leaves.final = {first, second};
	two_leaves.add_transition(0, first);
	two_leaves.add_transition(1, second);

	CHECK(is_included(single, two_leaves));
	Tree counterexample{99};
	REQUIRE_FALSE(is_included(two_leaves, single, &counterexample));
	CHECK(counterexample == Tree{1});
	check_counterexample(two_leaves, single, counterexample);

	Ta empty{};
	Ta no_bootstrap{};
	const State unreachable{no_bootstrap.add_state()};
	no_bootstrap.final.insert(unreachable);
	no_bootstrap.add_transition(2, {unreachable}, unreachable);
	CHECK(is_included(empty, single));
	CHECK(is_included(no_bootstrap, empty));
	CHECK(is_included(empty, empty));
}

TEST_CASE("mata::ta::is_included respects repeated ordered children") {
	Ta smaller{};
	const State small_leaf{smaller.add_state()};
	const State small_root{smaller.add_state()};
	smaller.final.insert(small_root);
	smaller.add_transition(0, small_leaf);
	smaller.add_transition(1, {small_leaf, small_leaf}, small_root);

	Ta matching{};
	const State matching_leaf{matching.add_state()};
	const State matching_root{matching.add_state()};
	matching.final.insert(matching_root);
	matching.add_transition(0, matching_leaf);
	matching.add_transition(1, {matching_leaf, matching_leaf}, matching_root);
	CHECK(is_included(smaller, matching));

	Ta swapped{};
	const State left{swapped.add_state()};
	const State right{swapped.add_state()};
	const State swapped_root{swapped.add_state()};
	swapped.final.insert(swapped_root);
	swapped.add_transition(0, left);
	swapped.add_transition(2, right);
	swapped.add_transition(1, {left, right}, swapped_root);

	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, swapped, &counterexample));
	CHECK(counterexample == Tree{1, {Tree{0}, Tree{0}}});
	check_counterexample(smaller, swapped, counterexample);
}

TEST_CASE("mata::ta::is_included unions nondeterministic bigger post-images") {
	Ta smaller{};
	const State small_leaf{smaller.add_state()};
	const State small_root{smaller.add_state()};
	smaller.final.insert(small_root);
	smaller.add_transition(0, small_leaf);
	smaller.add_transition(1, {small_leaf, small_leaf}, small_root);

	Ta bigger{};
	const State first_leaf{bigger.add_state()};
	const State second_leaf{bigger.add_state()};
	const State first_root{bigger.add_state()};
	const State second_root{bigger.add_state()};
	const State nonaccepting{bigger.add_state()};
	bigger.final.insert(second_root);
	bigger.add_transition(0, first_leaf);
	bigger.add_transition(0, second_leaf);
	bigger.add_transition(1, {first_leaf, first_leaf}, first_root);
	bigger.add_transition(1, {second_leaf, second_leaf}, second_root);

	CHECK(is_included(smaller, bigger));
	bigger.final = {nonaccepting};
	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, bigger, &counterexample));
	check_counterexample(smaller, bigger, counterexample);
}

TEST_CASE("mata::ta::is_included keeps dense post-image states across machine words") {
	constexpr State states{70};
	Ta smaller{};
	const State small_leaf{smaller.add_state()};
	const State small_root{smaller.add_state()};
	smaller.final.insert(small_root);
	smaller.add_transition(0, small_leaf);
	smaller.add_transition(1, {small_leaf, small_leaf}, small_root);

	Ta bigger{states};
	bigger.final.insert(states - 1);
	for (State state{0}; state < states; ++state) { bigger.add_transition(0, state); }
	for (State left{0}; left < states; ++left) {
		for (State right{0}; right < states; ++right) {
			for (State copy{0}; copy < 2; ++copy) { bigger.add_transition(1, {left, right}, (right + copy) % states); }
		}
	}
	CHECK(is_included(smaller, bigger));
}

TEST_CASE("mata::ta::is_included treats missing larger rules as an empty post-image") {
	Ta smaller{};
	const State leaf{smaller.add_state()};
	const State root{smaller.add_state()};
	smaller.final.insert(root);
	smaller.add_transition(0, leaf);
	smaller.add_transition(1, {leaf}, root);

	Ta bigger{};
	const State big_leaf{bigger.add_state()};
	bigger.final.insert(big_leaf);
	bigger.add_transition(0, big_leaf);

	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, bigger, &counterexample));
	CHECK(counterexample == Tree{1, {Tree{0}}});
	check_counterexample(smaller, bigger, counterexample);
}

TEST_CASE("mata::ta::is_included checks bad roots before subsumption and survives pruning") {
	Ta leaves{};
	const State leaf_target{leaves.add_state()};
	leaves.final.insert(leaf_target);
	leaves.add_transition(0, leaf_target);
	leaves.add_transition(1, leaf_target);

	Ta one_good_leaf{};
	const State good{one_good_leaf.add_state()};
	one_good_leaf.final.insert(good);
	one_good_leaf.add_transition(0, good);
	Tree leaf_counterexample{99};
	REQUIRE_FALSE(is_included(leaves, one_good_leaf, &leaf_counterexample));
	CHECK(leaf_counterexample == Tree{1});

	Ta smaller{};
	const State child{smaller.add_state()};
	const State root{smaller.add_state()};
	smaller.final.insert(root);
	smaller.add_transition(0, child);
	smaller.add_transition(1, child);
	smaller.add_transition(2, {child}, root);

	Ta bigger{};
	const State big_child{bigger.add_state()};
	const State big_root{bigger.add_state()};
	bigger.final.insert(big_root);
	bigger.add_transition(0, big_child);
	bigger.add_transition(2, {big_child}, big_root);

	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, bigger, &counterexample));
	CHECK(counterexample == Tree{2, {Tree{1}}});
	check_counterexample(smaller, bigger, counterexample);
}

TEST_CASE("mata::ta::is_included handles token bad states and a concrete transducer post tree") {
	const Ta initial{token_initial()};
	const Ta bad{token_bad()};
	Tree counterexample{99};
	REQUIRE_FALSE(is_included(initial, bad, &counterexample));
	check_counterexample(initial, bad, counterexample);

	// nn(t,n) is mapped by ta-token-step.mata to this concrete output tree.
	const Tree post_tree{3, {Tree{0}, Tree{0}}};
	REQUIRE(initial.accepts(Tree{2, {Tree{1}, Tree{0}}}));
	REQUIRE_FALSE(initial.accepts(post_tree));
	REQUIRE_FALSE(bad.accepts(post_tree));

	Ta singleton_post{};
	const State idle{singleton_post.add_state()};
	const State root{singleton_post.add_state()};
	singleton_post.final.insert(root);
	singleton_post.add_transition(0, idle);
	singleton_post.add_transition(3, {idle, idle}, root);
	REQUIRE(singleton_post.accepts(post_tree));
	Tree bad_counterexample{99};
	REQUIRE_FALSE(is_included(singleton_post, bad, &bad_counterexample));
	CHECK(bad_counterexample == post_tree);
	Tree initial_counterexample{99};
	REQUIRE_FALSE(is_included(singleton_post, initial, &initial_counterexample));
	CHECK(initial_counterexample == post_tree);
}

TEST_CASE("mata::ta::is_included instantiates every tuple over repeated child states") {
	constexpr Symbol a{0};
	constexpr Symbol b{1};
	constexpr Symbol f{2};
	constexpr unsigned arity{3};
	constexpr unsigned combinations{1U << arity};
	Ta smaller{};
	const State leaf{smaller.add_state()};
	const State root{smaller.add_state()};
	smaller.final.insert(root);
	smaller.add_transition(a, leaf);
	smaller.add_transition(b, leaf);
	smaller.add_transition(f, {leaf, leaf, leaf}, root);

	// Bit i of a combination selects leaf b at child i. The two leaves give one smaller state two incomparable
	// bigger macrostates, so each mixed tuple of them needs its own visit. Passing @c combinations drops no rule.
	const auto bigger_without{[&](const unsigned missing) {
		Ta bigger{};
		const State big_a{bigger.add_state()};
		const State big_b{bigger.add_state()};
		const State big_root{bigger.add_state()};
		bigger.final.insert(big_root);
		bigger.add_transition(a, big_a);
		bigger.add_transition(b, big_b);
		for (unsigned combination{0}; combination < combinations; ++combination) {
			if (combination == missing) { continue; }
			std::vector<State> children{};
			for (unsigned position{0}; position < arity; ++position) {
				children.push_back(((combination >> position) & 1U) != 0 ? big_b : big_a);
			}
			bigger.add_transition(f, std::move(children), big_root);
		}
		return bigger;
	}};

	CHECK(is_included(smaller, bigger_without(combinations)));
	for (unsigned missing{0}; missing < combinations; ++missing) {
		INFO("missing combination " << missing);
		std::vector<Tree> children{};
		for (unsigned position{0}; position < arity; ++position) {
			children.emplace_back(((missing >> position) & 1U) != 0 ? b : a);
		}
		Tree counterexample{99};
		REQUIRE_FALSE(is_included(smaller, bigger_without(missing), &counterexample));
		CHECK(counterexample == Tree{f, std::move(children)});
	}
}

TEST_CASE("mata::ta::is_included matches complete child tuples in large rule buckets") {
	constexpr State leaves{12};
	constexpr Symbol f{leaves};
	constexpr State good{leaves};
	constexpr State bad{leaves + 1};
	Ta smaller{2};
	Ta bigger{leaves + 2};
	smaller.final.insert(1);
	bigger.final.insert(good);
	for (State i{0}; i < leaves; ++i) {
		smaller.add_transition(i, 0);
		bigger.add_transition(i, i);
	}
	smaller.add_transition(f, {0, 0}, 1);
	for (State left{0}; left < leaves; ++left) {
		for (State right{0}; right < leaves; ++right) {
			if (left != 8 || right != 3) { bigger.add_transition(f, {left, right}, good); }
			bigger.add_transition(f, {left, right}, bad);
		}
	}

	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, bigger, &counterexample));
	CHECK(counterexample == Tree{f, {Tree{8}, Tree{3}}});
	check_counterexample(smaller, bigger, counterexample);

	bigger.add_transition(f, {8, 3}, good);
	CHECK(is_included(smaller, bigger));
}

TEST_CASE("mata::ta::is_included replaces a node dominated after its expansion") {
	constexpr Symbol a{0};
	constexpr Symbol g{1};
	constexpr Symbol f{2};
	Ta smaller{};
	const State leaf{smaller.add_state()};
	const State root{smaller.add_state()};
	smaller.final.insert(root);
	smaller.add_transition(a, leaf);
	smaller.add_transition(g, {leaf}, leaf);
	smaller.add_transition(f, {leaf, leaf}, root);

	// a yields {p1,p2}; expanding it yields g(a) with {p1}, which prunes the expanded node. Only f(p1,p1) is bad.
	Ta bigger{};
	const State p1{bigger.add_state()};
	const State p2{bigger.add_state()};
	const State good{bigger.add_state()};
	const State bad{bigger.add_state()};
	bigger.final.insert(good);
	bigger.add_transition(a, p1);
	bigger.add_transition(a, p2);
	bigger.add_transition(g, {p1}, p1);
	bigger.add_transition(g, {p2}, p1);
	bigger.add_transition(f, {p1, p2}, good);
	bigger.add_transition(f, {p2, p1}, good);
	bigger.add_transition(f, {p2, p2}, good);
	bigger.add_transition(f, {p1, p1}, bad);

	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, bigger, &counterexample));
	const Tree g_leaf{g, {Tree{a}}};
	CHECK(counterexample == Tree{f, {g_leaf, g_leaf}});
	check_counterexample(smaller, bigger, counterexample);

	bigger.add_transition(f, {p1, p1}, good);
	CHECK(is_included(smaller, bigger));
}

TEST_CASE("mata::ta::is_included stops expanding a node its own expansion prunes") {
	constexpr Symbol a{0};
	constexpr Symbol b{1};
	constexpr Symbol f{2};
	constexpr Symbol g{3};
	constexpr size_t arity{40};
	Ta smaller{};
	const State leaf{smaller.add_state()};
	const State root{smaller.add_state()};
	smaller.final.insert(root);
	smaller.add_transition(a, leaf);
	smaller.add_transition(b, leaf);
	smaller.add_transition(f, std::vector<State>(arity, leaf), leaf);
	smaller.add_transition(g, {leaf}, root);

	// b's node {p2} is expanded first and f(p2,...,p2) is subsumed. Expanding a's node {p1}, the first mixed tuple
	// has an empty post-image, which prunes {p1} itself. Walking the remaining 2^40 tuples, which all contain the
	// pruned node, would not finish.
	Ta bigger{};
	const State p1{bigger.add_state()};
	const State p2{bigger.add_state()};
	const State ok{bigger.add_state()};
	bigger.final.insert(ok);
	bigger.add_transition(a, p1);
	bigger.add_transition(b, p2);
	bigger.add_transition(f, std::vector<State>(arity, p2), p2);
	bigger.add_transition(g, {p1}, ok);
	bigger.add_transition(g, {p2}, ok);

	Tree counterexample{99};
	REQUIRE_FALSE(is_included(smaller, bigger, &counterexample));
	check_counterexample(smaller, bigger, counterexample);
}

TEST_CASE("mata::ta::is_included prunes a selected child before expanding the tuple suffix") {
	constexpr Symbol c{0};
	constexpr Symbol a{1};
	constexpr Symbol b{2};
	constexpr Symbol f{3};
	constexpr size_t arity{40};
	Ta smaller{};
	const State q{smaller.add_state()};
	const State r{smaller.add_state()};
	smaller.final.insert(r);
	smaller.add_transition(a, q);
	smaller.add_transition(b, q);
	smaller.add_transition(c, r);
	std::vector<State> f_children{r};
	f_children.insert(f_children.end(), arity - 1, q);
	smaller.add_transition(f, std::move(f_children), q);

	// The worklist expands both incomparable q nodes before r. With no larger f rule, the first f tuple creates
	// an empty q macrostate and dominates both q nodes, although the active r node remains live. A stale dominated
	// choice must not be enumerated through the remaining 39 positions.
	Ta bigger{};
	const State p1{bigger.add_state()};
	const State p2{bigger.add_state()};
	const State big_r{bigger.add_state()};
	bigger.final.insert(big_r);
	bigger.add_transition(c, big_r);
	bigger.add_transition(a, p1);
	bigger.add_transition(b, p2);

	CHECK(is_included(smaller, bigger));
}

TEST_CASE("mata::ta::is_included releases bitmap membership of pruned suffixes") {
	constexpr State last{511};
	Ta smaller{last + 1};
	for (State state{0}; state <= last; ++state) {
		if (state == 0) {
			smaller.add_transition(0, state);
		} else {
			smaller.add_transition(1, {state - 1}, state);
		}
	}
	smaller.final.insert(last);

	Ta bigger{last + 1};
	for (State state{0}; state <= last; ++state) {
		bigger.add_transition(0, state);
		bigger.add_transition(1, {state}, state == last ? last : state + 1);
	}
	bigger.final.insert(last);
	CHECK(is_included(smaller, bigger));
}
