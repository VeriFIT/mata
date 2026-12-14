#include "mata/ta/builder.hh"

#include <catch2/catch_test_macros.hpp>

#include <sstream>
#include <string>
#include <vector>

using mata::IntAlphabet;
using mata::OnTheFlyAlphabet;
using namespace mata::ta;

TEST_CASE("mata::ta::builder parses @TA-explicit protocol hyperedges") {
	const std::string input{R"mata(@TA-explicit
%Alphabet-auto
%Final qok
# Nullary rules and hyperedges are data, not formulas.
a -> qa
b->qb
f(qa, qb,qa) -> qok
g( qok , qok ) -> qok
)mata"};
	OnTheFlyAlphabet alphabet{};
	builder::NameStateMap state_map{};
	const Ta aut{builder::parse_from_mata(input, &alphabet, &state_map)};

	const Symbol a{alphabet.translate_symb("a")};
	const Symbol b{alphabet.translate_symb("b")};
	const Symbol f{alphabet.translate_symb("f")};
	const Symbol g{alphabet.translate_symb("g")};
	const Tree accepted{f, {Tree{a}, Tree{b}, Tree{a}}};
	CHECK(aut.accepts(accepted));
	CHECK(aut.accepts(Tree{g, {accepted, accepted}}));
	CHECK_FALSE(aut.accepts(Tree{f, {Tree{b}, Tree{a}, Tree{a}}}));
	CHECK(state_map.at("qok") != state_map.at("qa"));
	CHECK(state_map.at("qa") != state_map.at("qb"));
	CHECK(aut.final.contains(state_map.at("qok")));
	CHECK(aut.is_deterministic());
}

TEST_CASE("mata::ta::builder maps numeric symbols and repeated numeric state names consistently") {
	const std::string input{R"mata(@TA-explicit
%Final 10
0 -> 2
1(2,2)->10
)mata"};
	IntAlphabet alphabet{};
	const Ta aut{builder::parse_from_mata(input, &alphabet)};
	CHECK(aut.accepts(Tree{1, {Tree{0}, Tree{0}}}));
	CHECK_FALSE(aut.accepts(Tree{0}));
	CHECK_FALSE(aut.accepts(Tree{1, {Tree{0}}}));
}

TEST_CASE("mata::ta::builder accepts streams and ParsedSection input") {
	const std::string input{"@TA-explicit\n%Final r\na -> r\n"};
	std::istringstream stream{input};
	OnTheFlyAlphabet alphabet{};
	const Ta from_stream{builder::parse_from_mata(stream, &alphabet)};
	const Ta from_section{builder::construct(mata::parser::parse_mf(input).front(), &alphabet)};
	const Tree tree{alphabet.translate_symb("a")};
	CHECK(from_stream.accepts(tree));
	CHECK(from_section.accepts(tree));
	const Ta from_literal{builder::parse_from_mata("@TA-explicit\n%Final r\na -> r\n")};
	CHECK(from_literal.final.size() == 1);
}

TEST_CASE("mata::ta::builder rejects inconsistent ranked symbols") {
	CHECK_THROWS_AS(
		builder::parse_from_mata(std::string{"@TA-explicit\n%Final q\nf(a)->q\nf(a,a)->q\na->a\n"}),
		std::invalid_argument
	);
	CHECK_THROWS_AS(
		builder::parse_from_mata(std::string{"@TA-explicit\n%Final q\nf->q\nf(a)->q\na->a\n"}), std::invalid_argument
	);
}

TEST_CASE("mata::ta::builder rejects malformed protocol inputs") {
	const std::vector<std::string> malformed{
		"",
		"@NFA-explicit\n%Final q\na -> q\n",
		"@TA-explicit\n%Initial q\na -> q\n",
		"@TA-explicit\n%Alphabet-auto a\na -> q\n",
		"@TA-explicit\n%Unknown q\na -> q\n",
		"@TA-explicit\n%Final q\na q\n",
		"@TA-explicit\n%Final q\na -> q r\n",
		"@TA-explicit\n%Final q\nf(q q) -> q\n",
		"@TA-explicit\n%Final q\nf(q) ->\n",
		"@TA-explicit\n%Final q\nf(q,,q) -> q\n",
		"@TA-explicit\n%Final q\nf(q,) -> q\n",
		"@TA-explicit\n%Final q\nf() -> q\n",
		"@TA-explicit\n%Final q\na -> q -> q\n",
		"@TA-explicit\n%Final q\na -> q\n@TA-explicit\nb -> q\n",
	};
	for (const std::string& input : malformed) {
		INFO(input);
		CHECK_THROWS_AS(builder::parse_from_mata(input), std::runtime_error);
	}
}

TEST_CASE("mata::ta::builder reads quoted syntax characters as plain names") {
	const std::string input{R"mata(@TA-explicit
%Final "!"
"!" -> "("
"&" -> "->"
f( "(" , "->" ) -> "!"
)mata"};
	OnTheFlyAlphabet alphabet{};
	builder::NameStateMap state_map{};
	const Ta aut{builder::parse_from_mata(input, &alphabet, &state_map)};
	REQUIRE(state_map.size() == 3);
	CHECK(aut.final.contains(state_map.at("!")));
	const Tree accepted{
		alphabet.translate_symb("f"), {Tree{alphabet.translate_symb("!")}, Tree{alphabet.translate_symb("&")}}
	};
	CHECK(aut.accepts(accepted));

	for (const std::string source : {
			 "@TA-explicit\n%Final q\n! -> q\n",
			 "@TA-explicit\n%Final q\na -> (\n",
			 "@TA-explicit\n%Final q\na -> |\n",
			 "@TA-explicit\n%Final q\nf( & ) -> q\n",
			 "@TA-explicit\n%Final q\n\"\" -> q\n",
			 "@TA-explicit\n%Final q\na -> \"\"\n",
			 "@TA-explicit\n%Final q\nf( \"\" ) -> q\n",
		 }) {
		INFO(source);
		CHECK_THROWS_AS(builder::parse_from_mata(source), std::runtime_error);
	}
}

TEST_CASE("mata::ta::builder keeps exact duplicate rules deterministic") {
	const Ta aut{
		builder::parse_from_mata(std::string{"@TA-explicit\n%Final q\na -> q\na -> q\nf(q,q)->q\nf(q,q)->q\n"})
	};
	CHECK(aut.is_deterministic());
	CHECK(aut.determinize().is_deterministic());
}

TEST_CASE("mata::ta::builder consumes token-passing ARTmc initial-tree automata") {
	const std::string input{R"mata(@TA-explicit
%Alphabet-auto
%Final marked
nil -> idle
token -> marked
node(idle,idle) -> idle
node(marked,idle) -> marked
node(idle,marked) -> marked
)mata"};
	OnTheFlyAlphabet alphabet{};
	const Ta aut{builder::parse_from_mata(input, &alphabet)};
	const Symbol nil{alphabet.translate_symb("nil")};
	const Symbol token{alphabet.translate_symb("token")};
	const Symbol node_symbol{alphabet.translate_symb("node")};
	const auto node{[&](Tree left, Tree right) { return Tree{node_symbol, {std::move(left), std::move(right)}}; }};

	CHECK(aut.accepts(node(Tree{token}, Tree{nil})));
	CHECK(aut.accepts(node(node(Tree{nil}, Tree{token}), node(Tree{nil}, Tree{nil}))));
	CHECK_FALSE(aut.accepts(node(Tree{nil}, node(Tree{nil}, Tree{nil}))));
	CHECK_FALSE(aut.accepts(node(Tree{token}, Tree{token})));
	Tree witness{nil};
	REQUIRE_FALSE(aut.is_lang_empty(&witness));
	CHECK(aut.accepts(witness));

	const Ta deterministic{aut.determinize()};
	CHECK(deterministic.accepts(node(Tree{token}, Tree{nil})));
	CHECK_FALSE(deterministic.accepts(node(Tree{token}, Tree{token})));
}

TEST_CASE("mata::ta::Ta::print_to_mata reads back to the same automaton") {
	const std::string input{R"mata(@TA-explicit
%Alphabet-auto
%Final marked
nil -> idle
token -> marked
node(idle,idle) -> idle
node(marked,idle) -> marked
node(idle,marked) -> marked
"a,b" -> idle
"x->y" (idle) -> idle
"p:q" -> other
)mata"};
	OnTheFlyAlphabet alphabet{};
	const Ta aut{builder::parse_from_mata(input, &alphabet)};
	const std::string printed{aut.print_to_mata(&alphabet)};
	// The printer names state s as qs; prefilling those names makes the reader keep the numbering.
	builder::NameStateMap names{};
	for (State state{0}; state < aut.num_of_states(); ++state) { names.emplace("q" + std::to_string(state), state); }
	OnTheFlyAlphabet reread_alphabet{};
	builder::NameStateMap reread_names{names};
	const Ta reread{builder::parse_from_mata(printed, &reread_alphabet, &reread_names)};
	CHECK(reread.print_to_mata(&reread_alphabet) == printed);
	CHECK(reread.delta.size() == aut.delta.size());
	CHECK(reread.final.size() == aut.final.size());

	const auto tree{[&](OnTheFlyAlphabet& names) {
		const Symbol node{names.translate_symb("node")};
		return Tree{
			node,
			{Tree{names.translate_symb("x->y"), {Tree{names.translate_symb("a,b")}}},
			 Tree{names.translate_symb("token")}}
		};
	}};
	CHECK(aut.accepts(tree(alphabet)));
	CHECK(reread.accepts(tree(reread_alphabet)));

	// Without an alphabet, symbols are numbers, which an IntAlphabet reads back unchanged.
	IntAlphabet numbers{};
	builder::NameStateMap numeric_names{names};
	const Ta numeric{builder::parse_from_mata(aut.print_to_mata(), &numbers, &numeric_names)};
	CHECK(numeric.print_to_mata() == aut.print_to_mata());
	CHECK(numeric.accepts(tree(alphabet)));
	std::ostringstream stream{};
	aut.print_to_mata(stream, &alphabet);
	CHECK(stream.str() == printed);
}
