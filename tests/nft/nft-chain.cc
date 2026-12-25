#include <catch2/catch_test_macros.hpp>

#include <array>
#include <memory>
#include <random>
#include <stdexcept>
#include <vector>

#include "mata/alphabet.hh"
#include "mata/nft/chain.hh"
#include "mata/nft/nft.hh"

using namespace mata::nft;
using mata::Word;

namespace {

size_t draw(std::mt19937& rng, const size_t bound) { return static_cast<size_t>(rng()) % bound; }

/// A random chain operand over {0, 1}: every level-0 state reads 0, 1 or EPSILON on the input tape into a level-1
///  state, which writes 0, 1 or EPSILON on the output tape. Some have two initial states.
Nft random_operand(std::mt19937& rng, const size_t num_of_states) {
	Nft nft{Nft::with_levels(2)};
	std::vector<State> inputs{};
	std::vector<State> outputs{};
	for (size_t index{0}; index < num_of_states; ++index) {
		inputs.push_back(nft.add_state_with_level(0));
		outputs.push_back(nft.add_state_with_level(1));
	}
	nft.initial.insert(inputs[draw(rng, num_of_states)]);
	if (draw(rng, 4) == 0) { nft.initial.insert(inputs[draw(rng, num_of_states)]); }
	for (const State state : inputs) {
		if (draw(rng, 3) == 0) { nft.final.insert(state); }
	}
	for (const auto& [sources, targets] : {std::pair{&inputs, &outputs}, std::pair{&outputs, &inputs}}) {
		for (const State source : *sources) {
			for (const mata::Symbol symbol : {mata::Symbol{0}, mata::Symbol{1}, EPSILON}) {
				for (size_t transition{0}, transitions{draw(rng, symbol == EPSILON ? 2 : 3)}; transition < transitions;
					 ++transition) {
					nft.delta.add(source, symbol, (*targets)[draw(rng, num_of_states)]);
				}
			}
		}
	}
	return nft;
}

/// Every word over {0, 1} of length at most 3.
std::vector<Word> short_words() {
	std::vector<Word> words{Word{}};
	for (size_t begin{0}, end{1}; end < 15; begin = end, end = words.size()) {
		for (size_t index{begin}; index < end; ++index) {
			for (const mata::Symbol symbol : std::initializer_list<mata::Symbol>{0, 1}) {
				Word word{words[index]};
				word.push_back(symbol);
				words.push_back(std::move(word));
			}
		}
	}
	return words;
}

/// The identity on {a, b}* restricted to words whose @p n-th symbol from the end is a: its subset construction has
///  2^n macrostates.
Nft nth_from_end_identity(const size_t n) {
	Nft nft{Nft::with_levels(2, 1, {0}, {})};
	for (const mata::Symbol symbol : std::initializer_list<mata::Symbol>{'a', 'b'}) {
		nft.insert_word(0, {symbol, symbol}, 0);
	}
	State last{nft.insert_word(0, {'a', 'a'})};
	for (size_t index{1}; index < n; ++index) {
		const State next{nft.add_state_with_level(0)};
		for (const mata::Symbol symbol : std::initializer_list<mata::Symbol>{'a', 'b'}) {
			nft.insert_word(last, {symbol, symbol}, next);
		}
		last = next;
	}
	nft.final.insert(last);
	return nft;
}

} // namespace

TEST_CASE("Mata::nft::compose_chain and apply_chain agree with eager composition on bounded tuples") {
	std::array chain{
		Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 1, {0}, {0})
	};
	chain[0].insert_word(0, {0, 'a'}, 0);
	chain[0].insert_word(0, {0, 'b'}, 0);
	chain[0].insert_word(0, {1, EPSILON}, 0);
	chain[0].insert_word(0, {EPSILON, 'c'}, 0);
	chain[1].insert_word(0, {'a', 'x'}, 0);
	chain[1].insert_word(0, {'b', 'y'}, 0);
	chain[1].insert_word(0, {'c', EPSILON}, 0); // Invisible cycle after projection.
	chain[1].insert_word(0, {EPSILON, 'z'}, 0);
	chain[2].insert_word(0, {'x', 0}, 0);
	chain[2].insert_word(0, {'y', 1}, 0);
	chain[2].insert_word(0, {'z', 1}, 0);

	const Nft eager{compose(compose(chain[0], chain[1]), chain[2])};
	const Nft composed{compose_chain(chain)};
	REQUIRE(composed.levels.num_of_levels == 2);
	const std::array words{Word{}, Word{0}, Word{1}, Word{0, 0}, Word{0, 1}, Word{1, 0}, Word{1, 1}};
	for (const Word& input : words) {
		CAPTURE(input);
		const Nft image{apply_chain(chain, input)};
		const Nft eager_image{eager.apply(input)};
		REQUIRE(image.levels.num_of_levels == 1);
		for (const Word& output : words) {
			CAPTURE(output);
			const bool accepted{eager.is_in_lang_by_levels({input, output})};
			CHECK(composed.is_in_lang_by_levels({input, output}) == accepted);
			CHECK(image.is_in_lang_by_levels({output}) == eager_image.is_in_lang_by_levels({output}));
		}
	}
}

TEST_CASE("Mata::nft::compose_chain preserves tape order across independent epsilon moves") {
	std::array chain{
		Nft::with_levels(2, 2, {0}, {1}), Nft::with_levels(2, 2, {0}, {1}), Nft::with_levels(2, 2, {0}, {1})
	};
	chain[0].insert_word(0, {'a', EPSILON, 'b', 'x', EPSILON, 'y', 'c', EPSILON}, 1);
	chain[1].insert_word(0, {EPSILON, 'p', 'x', 'q', 'y', EPSILON, EPSILON, 'r'}, 1);
	chain[2].insert_word(0, {'p', 'u', EPSILON, 'v', 'q', EPSILON, 'r', 'w', EPSILON, 'z'}, 1);

	const Word input{'a', 'b', 'c'};
	const Word output{'u', 'v', 'w', 'z'};
	const Nft composed{compose_chain(chain)};
	CHECK(composed.is_in_lang_by_levels({input, output}));
	CHECK_FALSE(composed.is_in_lang_by_levels({input, {'v', 'u', 'w', 'z'}}));
	const Nft image{apply_chain(chain, input)};
	CHECK(image.is_in_lang_by_levels({output}));
	CHECK_FALSE(image.is_in_lang_by_levels({{'u', 'v', 'w'}}));
	CHECK(apply_chain(chain, {'a', 'b'}).is_lang_empty());
	CHECK(apply_chain(chain, {'a', 'b', 'c', 'd'}).is_lang_empty());
}

TEST_CASE("Mata::nft::compose_chain and apply_chain trim singleton chains without losing alternatives") {
	std::array chain{Nft::with_levels(2, 5, {0, 1}, {2, 3})};
	chain[0].insert_word(0, {EPSILON, 'x'}, 2);
	chain[0].insert_word(1, {EPSILON, 'y'}, 3);
	chain[0].insert_word(1, {EPSILON, 'z'}, 4);

	const Nft composed{compose_chain(chain)};
	CHECK(composed.get_useful_states().count() == composed.num_of_states());
	CHECK(composed.is_in_lang_by_levels({{}, {'x'}}));
	CHECK(composed.is_in_lang_by_levels({{}, {'y'}}));
	const Nft image{apply_chain(chain, {})};
	CHECK(image.get_useful_states().count() == image.num_of_states());
	CHECK(image.is_in_lang_by_levels({{'x'}}));
	CHECK(image.is_in_lang_by_levels({{'y'}}));
	CHECK_FALSE(image.is_in_lang_by_levels({{'z'}}));
	CHECK(apply_chain(chain, {'a'}).is_lang_empty());
}

TEST_CASE("Mata::nft::compose_chain and apply_chain retain the external alphabets") {
	const auto input{std::make_shared<mata::EnumAlphabet>()};
	const auto middle{std::make_shared<mata::EnumAlphabet>()};
	const auto output{std::make_shared<mata::EnumAlphabet>()};
	input->add_new_symbol('a');
	middle->add_new_symbol('b');
	output->add_new_symbol('c');
	std::array chain{Nft::with_levels(2, 2, {0}, {1}), Nft::with_levels(2, 2, {0}, {1})};
	chain[0].alphabets =
		std::make_shared<mata::AlphabetLevels>(mata::AlphabetLevels::multi_level_mode({input, middle}));
	chain[1].alphabets =
		std::make_shared<mata::AlphabetLevels>(mata::AlphabetLevels::multi_level_mode({middle, output}));
	chain[0].insert_word(0, {'a', 'b'}, 1);
	chain[1].insert_word(0, {'b', 'c'}, 1);

	const Nft composed{compose_chain(chain)};
	REQUIRE(composed.alphabets);
	CHECK(composed.alphabets->for_level(0) == input);
	CHECK(composed.alphabets->for_level(1) == output);
	const Nft image{apply_chain(chain, {'a'})};
	REQUIRE(image.alphabets);
	CHECK(image.alphabets->for_level(0) == output);
}

TEST_CASE("Mata::nft::compose_chain and apply_chain require a match at every shared tape") {
	std::array chain{
		Nft::with_levels(2, 2, {0}, {1}), Nft::with_levels(2, 2, {0}, {1}), Nft::with_levels(2, 2, {0}, {1})
	};
	chain[0].insert_word(0, {'a', 'b'}, 1);
	chain[1].insert_word(0, {'b', 'c'}, 1);
	chain[2].insert_word(0, {'b', 'd'}, 1);

	const Nft composed{compose_chain(chain)};
	CHECK(composed.levels.num_of_levels == 2);
	CHECK(composed.is_lang_empty());
	CHECK(composed.get_useful_states().count() == composed.num_of_states());
	const Nft image{apply_chain(chain, {'a'})};
	CHECK(image.levels.num_of_levels == 1);
	CHECK(image.is_lang_empty());
	CHECK(image.get_useful_states().count() == image.num_of_states());
}

TEST_CASE("Mata::nft::apply_chain keeps the word instead of composing its language") {
	std::array chain{Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 1, {0}, {0})};
	chain[0].insert_word(0, {'a', 'b'}, 0);
	chain[0].insert_word(0, {'c', 'd'}, 0);
	chain[1].insert_word(0, {'b', 'x'}, 0);
	chain[1].insert_word(0, {'b', 'y'}, 0);
	chain[1].insert_word(0, {'d', 'z'}, 0);
	const Nft image{apply_chain(chain, {'c'})};
	CHECK(image.is_in_lang_by_levels({{'z'}}));
	CHECK_FALSE(image.is_in_lang_by_levels({{'x'}}));
	CHECK_FALSE(image.is_in_lang_by_levels({{'y'}}));
	CHECK(image.get_useful_states().count() == image.num_of_states());
}

TEST_CASE("Mata::nft::apply_chain accepts epsilon word elements and final epsilon moves") {
	std::array chain{Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 1, {0}, {0})};
	chain[0].insert_word(0, {'a', EPSILON}, 0);
	chain[1].insert_word(0, {EPSILON, 'x'}, 0);
	const Nft image{apply_chain(chain, {EPSILON, 'a', EPSILON, EPSILON})};
	CHECK(image.is_in_lang_by_levels({{'x'}}));
	CHECK(image.is_in_lang_by_levels({{'x', 'x'}}));
	CHECK_FALSE(image.is_in_lang_by_levels({{'y'}}));
}

TEST_CASE("Mata::nft::compose_chain retains a move after a final epsilon cycle") {
	std::array chain{Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 1, {0}, {0})};
	chain[0].insert_word(0, {EPSILON, 'b'}, 0);
	chain[1].insert_word(0, {'b', 'x'}, 0);
	chain[1].insert_word(0, {EPSILON, 'y'}, 0);
	const Nft composed{compose_chain(chain)};
	const Nft eager{compose(chain[0], chain[1], 1, 0, true, JumpMode::NoJump)};
	for (const Word& output : {Word{'x'}, Word{'y'}, Word{'x', 'y'}, Word{'y', 'x'}, Word{'y', 'y', 'x'}}) {
		CAPTURE(output);
		CHECK(composed.is_in_lang_by_levels({{}, output}) == eager.is_in_lang_by_levels({{}, output}));
	}
}

TEST_CASE("Mata::nft::compose_chain and apply_chain reject a missing alphabet slot") {
	std::array chain{Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 1, {0}, {0})};
	chain[0].insert_word(0, {'a', 'b'}, 0);
	chain[1].insert_word(0, {'b', 'c'}, 0);
	SECTION("Empty Global storage") {
		chain[1].alphabets = std::make_shared<mata::AlphabetLevels>();
		chain[1].alphabets->set_global_mode();
	}
	SECTION("Empty MultiLevel storage") { chain[1].alphabets = std::make_shared<mata::AlphabetLevels>(); }
	SECTION("Short MultiLevel storage") {
		chain[1].alphabets = std::make_shared<mata::AlphabetLevels>(
			mata::AlphabetLevels::multi_level_mode({std::make_shared<mata::EnumAlphabet>()})
		);
	}
	CHECK_THROWS_AS(compose_chain(chain), std::invalid_argument);
	CHECK_THROWS_AS(apply_chain(chain, {'a'}), std::invalid_argument);
}

TEST_CASE("Mata::nft::compose_chain and apply_chain reject an empty chain") {
	CHECK_THROWS_AS(compose_chain({}), std::invalid_argument);
	CHECK_THROWS_AS(apply_chain({}, {}), std::invalid_argument);
}

TEST_CASE("Mata::nft::compose_chain and apply_chain reject invalid operands") {
	std::array chain{Nft::with_levels(2, 1, {0}, {0}), Nft::with_levels(2, 2, {0}, {1})};
	Nft& invalid{chain[1]};
	SECTION("One tape") { invalid = Nft::with_levels(1); }
	SECTION("Three tapes") { invalid = Nft::with_levels(3); }
	SECTION("Input wildcard") { invalid.insert_word(0, {DONT_CARE, 'a'}, 1); }
	SECTION("Output wildcard") { invalid.insert_word(0, {'a', DONT_CARE}, 1); }
	SECTION("Initial state above level zero") { invalid.levels[0] = 1; }
	SECTION("Final state above level zero") { invalid.levels[1] = 1; }
	CHECK_THROWS_AS(compose_chain(chain), std::invalid_argument);
	CHECK_THROWS_AS(apply_chain(chain, {}), std::invalid_argument);
}

TEST_CASE("Mata::nft::compose_chain, is_compose_chain_lang_empty and apply_chain read jumps as repeated symbols") {
	std::array chain{Nft::with_levels(2, 2, {0}, {1}), Nft::with_levels(2, 2, {0}, {1})};
	chain[0].delta.add(0, 'a', 1);
	chain[1].delta.add(0, EPSILON, 0);
	chain[1].insert_word(0, {'a', 'b'}, 1);
	const Nft composed{compose_chain(chain)};
	const Nft eager{compose(chain[0], chain[1], 1, 0, true, JumpMode::RepeatSymbol)};
	CHECK(are_equivalent(composed, eager));
	CHECK(composed.is_in_lang_by_levels({{'a'}, {'b'}}));
	CHECK(!is_compose_chain_lang_empty(chain));
	CHECK(compose_chain(chain, ChainMinimization::Auto).is_in_lang_by_levels({{'a'}, {'b'}}));
	CHECK(apply_chain(chain, {'a'}).is_in_lang({'b'}));
	chain[1] = Nft::with_levels(2, 2, {0}, {1});
	chain[1].delta.add(0, 'b', 1);
	CHECK(is_compose_chain_lang_empty(chain));
	CHECK(compose_chain(chain).is_lang_empty());
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty bounds a move that branches in every operand") {
	// Every operand reads 'a' to a final state x or to a state y, from which only a symbol of its own leads on, which
	//  its successor never reads. The pairwise fold drops every y at once; the search tries y first in every operand,
	//  so one move of the first operand branches into 2^33 tuples before the accepting one of all x.
	std::vector<Nft> chain{};
	for (mata::Symbol index{0}; index < 33; ++index) {
		Nft& nft{chain.emplace_back(Nft::with_levels(2, 1, {0}, {}))};
		const State y{nft.add_state_with_level(0)};
		const State x{nft.add_state_with_level(0)};
		const State end{nft.add_state_with_level(0)};
		nft.final.insert(x);
		nft.final.insert(end);
		nft.insert_word(0, {'a', 'a'}, y);
		nft.insert_word(0, {'a', 'a'}, x);
		nft.insert_word(y, {1'000 + index, 1'000 + index}, end);
	}
	CHECK(!is_compose_chain_lang_empty(chain));
}

TEST_CASE("Mata::nft::compose_chain gives the same relation under every minimization") {
	const std::vector<Word> words{short_words()};
	for (unsigned seed{0}; seed < 60; ++seed) {
		std::mt19937 rng{seed};
		std::vector<Nft> chain{};
		for (size_t index{0}, length{1 + seed % 4}; index < length; ++index) {
			chain.push_back(random_operand(rng, 1 + draw(rng, 3)));
		}
		CAPTURE(seed);
		const Nft plain{compose_chain(chain, ChainMinimization::None)};
		for (const ChainMinimization minimization : {ChainMinimization::Auto, ChainMinimization::Always}) {
			CAPTURE(static_cast<int>(minimization));
			const Nft composed{compose_chain(chain, minimization)};
			CHECK(composed.levels.num_of_levels == 2);
			// Only the tape relation is specified, not the placement of EPSILON, so compare the tuples.
			for (const Word& input : words) {
				for (const Word& output : words) {
					if (composed.is_in_lang_by_levels({input, output}) != plain.is_in_lang_by_levels({input, output})) {
						FAIL_CHECK("tuples differ: " << input.size() << " " << output.size());
					}
				}
			}
		}
	}
}

TEST_CASE("Mata::nft::compose_chain minimizes operands whose product outgrows them") {
	// Copies of the identity on {a, b}* composed with the identity on the words of length divisible by n: the copies
	//  multiply the product, which then outgrows the operands, so automatic minimization has to step in.
	constexpr size_t n{20};
	Nft copies{Nft::with_levels(2)};
	Nft counter{Nft::with_levels(2, 1, {0}, {0})};
	std::vector<State> steps{0};
	while (steps.size() < n) { steps.push_back(counter.add_state_with_level(0)); }
	for (size_t index{0}; index < n; ++index) {
		const State copy{copies.add_state_with_level(0)};
		copies.initial.insert(copy);
		copies.final.insert(copy);
		for (const mata::Symbol symbol : std::initializer_list<mata::Symbol>{'a', 'b'}) {
			copies.insert_word(copy, {symbol, symbol}, copy);
			counter.insert_word(steps[index], {symbol, symbol}, steps[(index + 1) % n]);
		}
	}
	const std::array chain{copies, counter};
	const Nft composed{compose_chain(chain, ChainMinimization::Auto)};
	// The relation alone cannot tell whether Auto minimized: without it the result keeps a counter per copy.
	const Nft unminimized{compose_chain(chain, ChainMinimization::None)};
	CHECK(composed.num_of_states() < unminimized.num_of_states());
	CHECK(composed.is_in_lang_by_levels({{}, {}}));
	const Word word(n, 'a');
	CHECK(composed.is_in_lang_by_levels({word, word}));
	Word mixed(2 * n, 'b');
	mixed[n] = 'a';
	CHECK(composed.is_in_lang_by_levels({mixed, mixed}));
	CHECK_FALSE(composed.is_in_lang_by_levels({Word(n - 1, 'a'), Word(n - 1, 'a')}));
	CHECK_FALSE(composed.is_in_lang_by_levels({Word(n + 1, 'b'), Word(n + 1, 'b')}));
	CHECK_FALSE(composed.is_in_lang_by_levels({word, mixed}));
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty agrees with composition on random chains") {
	size_t num_nonempty{0};
	size_t num_empty{0};
	for (unsigned seed{0}; seed < 150; ++seed) {
		std::mt19937 rng{seed};
		std::vector<Nft> chain{};
		for (size_t index{0}, length{1 + seed % 4}; index < length; ++index) {
			chain.push_back(random_operand(rng, 1 + draw(rng, 3)));
		}
		CAPTURE(seed);
		const bool empty{is_compose_chain_lang_empty(chain)};
		CHECK(empty == compose_chain(chain).is_lang_empty());
		(empty ? ++num_empty : ++num_nonempty);
	}
	CHECK(num_empty > 20);
	CHECK(num_nonempty > 20);
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty agrees with composition on chains it searches deeply") {
	// Larger operands with a single final state let the search find many tuples before it ends, so the visited
	//  tuples move to the bitmap during the search.
	size_t num_nonempty{0};
	size_t num_empty{0};
	for (unsigned seed{0}; seed < 60; ++seed) {
		std::mt19937 rng{seed};
		std::vector<Nft> chain{};
		for (size_t index{0}, length{2 + seed % 2}; index < length; ++index) {
			Nft operand{random_operand(rng, 8 + draw(rng, 17))};
			const State final{operand.final.empty() ? State{0} : *operand.final.begin()};
			operand.final.clear();
			if (index + 1 < length || draw(rng, 4) != 0) { operand.final.insert(final); }
			chain.push_back(std::move(operand));
		}
		CAPTURE(seed);
		const bool empty{is_compose_chain_lang_empty(chain)};
		CHECK(empty == compose_chain(chain).is_lang_empty());
		(empty ? ++num_empty : ++num_nonempty);
	}
	CHECK(num_empty > 5);
	CHECK(num_nonempty > 5);
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty handles epsilon tapes and singleton chains") {
	Nft first{Nft::with_levels(2, 2, {0}, {1})};
	Nft second{Nft::with_levels(2, 2, {0}, {1})};
	first.insert_word(0, {EPSILON, 'a'}, 1);
	second.insert_word(0, {'a', 'x'}, 1);
	second.insert_word(0, {EPSILON, 'y'}, 1);
	const std::vector<Nft> chain{first, second};
	CHECK_FALSE(is_compose_chain_lang_empty(chain));
	const std::vector<Nft> singleton{first};
	const Nft singleton_result{compose_chain(singleton)};
	CHECK(singleton_result.is_in_lang_by_levels({{}, {'a'}}));
	CHECK_FALSE(is_compose_chain_lang_empty(singleton));
	CHECK_FALSE(is_compose_chain_lang_empty(std::array{Nft::with_levels(2, 1, {0}, {0})}));
	CHECK(is_compose_chain_lang_empty(std::array{Nft::with_levels(2, 1, {0}, {})}));
	CHECK_THROWS_AS(is_compose_chain_lang_empty({}), std::invalid_argument);
	CHECK_THROWS_AS(is_compose_chain_lang_empty(std::array{Nft::with_levels(1)}), std::invalid_argument);
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty decides chains with more tuples than its first search visits") {
	// The identity on the words a^n with n % period == remainder.
	const auto cycle = [](const size_t period, const State remainder) {
		Nft nft{Nft::with_levels(2, period, {0}, {remainder})};
		for (State state{0}; state < period; ++state) {
			nft.insert_word(state, {'a', 'a'}, static_cast<State>((state + 1) % period));
		}
		return nft;
	};
	const Nft identity{cycle(1, 0)};
	// The composition of two cycles visits the least common multiple of their periods, over 20,000 tuples.
	const Nft even{cycle(202, 0)};
	const Nft odd{cycle(204, 1)};
	const Nft long_cycle{cycle(12'000, 11'999)};
	const Nft no_final_reached{[&] {
		Nft nft{long_cycle};
		nft.final.clear();
		nft.final.insert(nft.add_state_with_level(0));
		return nft;
	}()};

	const std::vector<std::vector<Nft>> empty_chains{
		{even, odd}, {identity, even, odd}, {even, odd, identity}, {even, identity, odd}, {identity, no_final_reached}
	};
	const std::vector<std::vector<Nft>> nonempty_chains{
		{long_cycle},
		{long_cycle, identity},
		{identity, long_cycle},
		{identity, identity, long_cycle},
		{cycle(201, 200), cycle(203, 202)},
		{cycle(201, 200), identity, cycle(203, 202)}
	};
	for (size_t index{0}; index < empty_chains.size(); ++index) {
		CAPTURE(index);
		CHECK(is_compose_chain_lang_empty(empty_chains[index]));
		CHECK(compose_chain(empty_chains[index]).is_lang_empty());
	}
	for (size_t index{0}; index < nonempty_chains.size(); ++index) {
		CAPTURE(index);
		CHECK_FALSE(is_compose_chain_lang_empty(nonempty_chains[index]));
		CHECK_FALSE(compose_chain(nonempty_chains[index]).is_lang_empty());
	}
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty lets an operand move alone before its left side") {
	// Reads any word over a and b, and writes any word over them of the same length.
	Nft any{Nft::with_levels(2, 1, {0}, {0})};
	for (const mata::Symbol input : std::array<mata::Symbol, 2>{'a', 'b'}) {
		for (const mata::Symbol output : std::array<mata::Symbol, 2>{'a', 'b'}) {
			any.insert_word(0, {input, output}, 0);
		}
	}
	// Writes `count` symbols `written` without reading, then reads `read` without writing.
	const auto delayed = [](const size_t count, const mata::Symbol written, const mata::Symbol read) {
		Nft nft{Nft::with_levels(2, count + 2, {0}, {static_cast<State>(count + 1)})};
		for (State state{0}; state < count; ++state) { nft.insert_word(state, {EPSILON, written}, state + 1); }
		nft.insert_word(static_cast<State>(count), {read, EPSILON}, static_cast<State>(count + 1));
		return nft;
	};
	// More tuples than the first search visits, and a chain that it decides.
	for (const size_t count : {size_t{3}, size_t{12'000}}) {
		CAPTURE(count);
		const std::vector<std::vector<Nft>> empty_chains{
			{any, delayed(count, 'a', 'c')},
			{any, delayed(count, 'c', 'a'), any},
			{any, delayed(count, 'a', 'c'), any},
			{any, delayed(1, 'a', 'a'), delayed(count, 'a', 'c')}
		};
		for (size_t index{0}; index < empty_chains.size(); ++index) {
			CAPTURE(index);
			CHECK(is_compose_chain_lang_empty(empty_chains[index]));
		}
		CHECK_FALSE(is_compose_chain_lang_empty(std::array{any, delayed(count, 'a', 'b')}));
		CHECK_FALSE(is_compose_chain_lang_empty(std::array{any, any, delayed(count, 'a', 'b')}));
		// The middle operand has to write what the last one reads: both have to move alone first.
		CHECK_FALSE(is_compose_chain_lang_empty(std::array{any, delayed(1, 'a', 'b'), delayed(count, 'x', 'a')}));
	}
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty ignores useless states in short and long searches") {
	// The identity on the words a^n with n % period == remainder, after @p unused states without moves. Each state also
	//  leads to a dead end by the same symbol, and an unreachable state to the final one.
	const auto cycle = [](const State unused, const size_t period, const State remainder) {
		const State dead{unused};
		const State first{unused + 1};
		Nft nft{Nft::with_levels(2, first + period, {first}, {first + remainder})};
		const State unreachable{nft.add_state_with_level(0)};
		for (State state{0}; state < period; ++state) {
			nft.insert_word(first + state, {'a', 'a'}, dead);
			nft.insert_word(first + state, {'a', 'a'}, static_cast<State>(first + (state + 1) % period));
		}
		nft.insert_word(unreachable, {'c', 'c'}, first + remainder);
		return nft;
	};
	// Many unused states make the pairs of all states too many for a bitmap, but not the pairs of the useful states.
	for (const State unused : {State{0}, State{1'000}}) {
		// The searches visit the least common multiple of the periods, or period^2 tuples up to the first common word.
		for (const size_t period : {size_t{4}, size_t{50}}) {
			CAPTURE(unused, period);
			const Nft even{cycle(unused, period, 0)};
			const Nft odd{cycle(unused, period + 2, 1)};
			const Nft coprime{cycle(unused, period + 1, 1)};
			CHECK(is_compose_chain_lang_empty(std::array{even, odd}));
			CHECK(is_compose_chain_lang_empty(std::array{even, coprime, odd}));
			CHECK_FALSE(is_compose_chain_lang_empty(std::array{even, coprime}));
			CHECK_FALSE(is_compose_chain_lang_empty(std::array{coprime, even}));
		}
	}
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty finds many useless tuples of large operands") {
	// So many states that the search finds more tuples than its budget before it looks for useless states.
	constexpr State unused{200'000};
	constexpr State num_of_dead_ends{12'000};
	constexpr State initial{unused + num_of_dead_ends};
	Nft first{Nft::with_levels(2, initial + 1, {initial}, {})};
	for (State dead_end{unused}; dead_end < initial; ++dead_end) { first.insert_word(initial, {'a', 'a'}, dead_end); }
	Nft second{Nft::with_levels(2, 1, {0}, {0})};
	second.insert_word(0, {'a', 'a'}, 0);
	CHECK(is_compose_chain_lang_empty(std::array{first, second}));
	CHECK(is_compose_chain_lang_empty(std::array{second, first, second}));

	// The only way to the final state starts after the dead ends.
	const State middle{first.add_state_with_level(0)};
	const State last{first.add_state_with_level(0)};
	first.insert_word(initial, {'a', 'a'}, middle);
	first.insert_word(middle, {'a', 'b'}, last);
	first.final.insert(last);
	CHECK(is_compose_chain_lang_empty(std::array{first, second}));
	CHECK(is_compose_chain_lang_empty(std::array{second, first, second}));
	second.insert_word(0, {'b', 'b'}, 0);
	CHECK_FALSE(is_compose_chain_lang_empty(std::array{first, second}));
	CHECK_FALSE(is_compose_chain_lang_empty(std::array{second, first, second}));
}

TEST_CASE("Mata::nft::is_compose_chain_lang_empty explores all initial tuples") {
	Nft first{Nft::with_levels(2, 3, {0, 1}, {2})};
	Nft second{Nft::with_levels(2, 2, {0, 1}, {0, 1})};
	first.insert_word(0, {'a', 'b'}, 2);
	first.insert_word(1, {'c', 'd'}, 2);
	second.insert_word(0, {'a', 'x'}, 0);
	second.insert_word(1, {'d', 'y'}, 1);
	const std::array chain{first, second};
	CHECK_FALSE(is_compose_chain_lang_empty(chain));
	first.delta.clear();
	second.delta.clear();
	const std::array empty_chain{first, second};
	CHECK(is_compose_chain_lang_empty(empty_chain));
}

TEST_CASE("Mata::nft::compose_chain gives up minimizing operands whose determinization blows up") {
	constexpr size_t n{18};
	const std::array chain{nth_from_end_identity(n), nth_from_end_identity(n), nth_from_end_identity(n)};
	const Nft composed{compose_chain(chain, ChainMinimization::Auto)};
	Word accepted(n, 'b');
	accepted.front() = 'a';
	CHECK(composed.is_in_lang_by_levels({accepted, accepted}));
	accepted.insert(accepted.begin(), 'b');
	CHECK(composed.is_in_lang_by_levels({accepted, accepted}));
	const Word rejected(n, 'b');
	CHECK_FALSE(composed.is_in_lang_by_levels({rejected, rejected}));
	CHECK_FALSE(composed.is_in_lang_by_levels({accepted, rejected}));
}
