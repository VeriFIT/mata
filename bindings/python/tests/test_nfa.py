"""Basic tests for utility package and sanity checks"""

import os
import shutil
import threading

import libmata.nfa.nfa as mata_nfa
import libmata.nfa.strings as mata_strings
import libmata.utils as mata_utils
import pytest
from libmata import alphabets, parser

__author__ = "Tomas Fiedor"


def test_adding_states():
    """Test nfa"""
    lhs = mata_nfa.Nfa(5)

    # Test adding states
    assert lhs.num_of_states() == 5
    assert not lhs.has_initial_state(0)
    assert not lhs.has_final_state(0)
    lhs.make_initial_state(0)
    assert lhs.has_initial_state(0)
    assert not lhs.has_final_state(0)

    # Test adding range of states
    for i in range(1, 5):
        assert not lhs.has_initial_state(i)
        assert not lhs.has_final_state(i)

    lhs.make_initial_states([1, 2, 3, 4])
    for i in range(5):
        assert lhs.has_initial_state(i)
        assert not lhs.has_final_state(i)

    # Test adding final states
    lhs.make_final_state(0)
    assert lhs.has_final_state(0)

    rhs = mata_nfa.Nfa()
    assert rhs.num_of_states() == 0
    state = rhs.add_new_state()
    assert state == 0
    assert rhs.num_of_states() == 1
    state = rhs.add_new_state()
    assert state == 1
    assert rhs.num_of_states() == 2

    rhs.add_state(9)
    assert rhs.num_of_states() == 10
    for i in range(10):
        assert rhs.is_state(i)

    assert rhs.num_of_states() == 10
    rhs.clear()
    assert rhs.num_of_states() == 0

    rhs.add_state(0)
    assert rhs.num_of_states() == 1
    assert rhs.is_state(0)
    assert not rhs.is_state(1)

    with pytest.raises(OverflowError):
        rhs.add_state(-10)

    rhs.add_state(11)
    assert rhs.num_of_states() == 12
    assert rhs.is_state(11)
    assert not rhs.is_state(12)

    with pytest.raises(OverflowError):
        rhs.add_state(-10)


def test_state_width():
    """States are limited by the width Mata was built with; out-of-range values raise OverflowError."""
    assert mata_nfa.STATE_BITS in (32, 64)
    # The width requested from the build (the Makefile reads the same variable): a wide CI job must not test a narrow build.
    if "MATA_STATE_BITS" in os.environ:
        assert mata_nfa.STATE_BITS == int(os.environ["MATA_STATE_BITS"])
    assert mata_nfa.MAX_STATE == 2**mata_nfa.STATE_BITS - 1

    nfa = mata_nfa.Nfa()
    # The largest state converts into the C++ type at the full width.
    assert not nfa.has_final_state(mata_nfa.MAX_STATE - 1)
    # Too large for the C++ type: rejected by the conversion, before any C++ code runs.
    with pytest.raises(OverflowError):
        nfa.add_state(mata_nfa.MAX_STATE + 1)
    with pytest.raises(OverflowError):
        nfa.delta.add(0, 0, 2**mata_nfa.STATE_BITS)
    # The "no state" sentinel fits into the type, but Mata refuses to create it.
    with pytest.raises(OverflowError):
        nfa.add_state(mata_nfa.MAX_STATE)
    assert nfa.num_of_states() == 0


def test_making_initial_and_final_states():
    """Test making states in the automaton initial and final."""
    nfa = mata_nfa.Nfa(10)
    assert len(nfa.initial_states) == 0
    assert len(nfa.final_states) == 0

    nfa.make_initial_state(0)
    assert len(nfa.initial_states) == 1
    assert nfa.has_initial_state(0)
    assert len(nfa.final_states) == 0

    nfa.make_final_state(0)
    assert len(nfa.initial_states) == 1
    assert nfa.has_initial_state(0)
    assert len(nfa.final_states) == 1
    assert nfa.has_final_state(0)

    nfa.make_initial_states([1, 2, 3])
    assert len(nfa.initial_states) == 4
    assert nfa.has_initial_state(0)
    assert nfa.has_initial_state(1)
    assert nfa.has_initial_state(2)
    assert nfa.has_initial_state(3)
    assert len(nfa.final_states) == 1
    assert nfa.has_final_state(0)

    nfa.make_final_states([1, 2, 3])
    assert len(nfa.initial_states) == 4
    assert nfa.has_initial_state(0)
    assert nfa.has_initial_state(1)
    assert nfa.has_initial_state(2)
    assert nfa.has_initial_state(3)
    assert len(nfa.final_states) == 4
    assert nfa.has_final_state(0)
    assert nfa.has_final_state(1)
    assert nfa.has_final_state(2)
    assert nfa.has_final_state(3)

    nfa.remove_initial_state(0)
    assert len(nfa.initial_states) == 3
    assert not nfa.has_initial_state(0)
    assert nfa.has_initial_state(1)
    assert nfa.has_initial_state(2)
    assert nfa.has_initial_state(3)
    assert len(nfa.final_states) == 4
    assert nfa.has_final_state(0)
    assert nfa.has_final_state(1)
    assert nfa.has_final_state(2)
    assert nfa.has_final_state(3)

    nfa.remove_final_state(0)
    assert len(nfa.initial_states) == 3
    assert not nfa.has_initial_state(0)
    assert nfa.has_initial_state(1)
    assert nfa.has_initial_state(2)
    assert nfa.has_initial_state(3)
    assert len(nfa.final_states) == 3
    assert not nfa.has_final_state(0)
    assert nfa.has_final_state(1)
    assert nfa.has_final_state(2)
    assert nfa.has_final_state(3)

    nfa.remove_initial_state(1)
    nfa.remove_initial_state(2)
    assert len(nfa.initial_states) == 1
    assert nfa.has_initial_state(3)
    assert len(nfa.final_states) == 3
    assert not nfa.has_final_state(0)
    assert nfa.has_final_state(1)
    assert nfa.has_final_state(2)
    assert nfa.has_final_state(3)

    nfa.remove_final_state(1)
    nfa.remove_final_state(2)
    assert len(nfa.initial_states) == 1
    assert nfa.has_initial_state(3)
    assert len(nfa.final_states) == 1
    assert nfa.has_final_state(3)

    nfa.clear_initial()
    assert len(nfa.initial_states) == 0
    assert len(nfa.final_states) == 1

    nfa.clear_final()
    assert len(nfa.initial_states) == 0
    assert len(nfa.final_states) == 0


def test_post(binary_alphabet):
    """Test various cases of getting post of the states
    :return:
    """
    lhs = mata_nfa.Nfa(3)
    lhs.make_initial_state(0)
    lhs.add_transition(0, 0, 1)
    lhs.add_transition(1, 1, 2)
    lhs.add_transition(0, 1, 2)
    lhs.add_transition(1, 0, 0)
    lhs.add_transition(2, 1, 2)
    lhs.add_transition(2, 0, 2)
    lhs.make_final_state(2)

    assert lhs.post_of({0}, 0) == {1}
    assert lhs.post_of({0, 1}, 0) == {0, 1}
    assert lhs.post_of({0, 1, 2}, 1) == {2}
    assert lhs.post_of({0, 1, 2}, 0) == {0, 1, 2}

    assert lhs.post_map_of(0, binary_alphabet) == {0: {1}, 1: {2}}
    assert lhs.post_map_of(1, binary_alphabet) == {0: {0}, 1: {2}}
    assert lhs.post_map_of(2, binary_alphabet) == {0: {2}, 1: {2}}


def test_delta_post_and_epsilon_closure():
    """Delta.post() and Delta.epsilon_closure() forward the C++ relation members."""
    aut = mata_nfa.Nfa(4)
    aut.make_initial_state(0)
    aut.delta.add(0, mata_nfa.epsilon(), 1)
    aut.delta.add(1, ord("a"), 2)
    aut.delta.add(2, mata_nfa.epsilon(), 3)

    delta = aut.delta
    assert delta.epsilon_closure({0}) == {0, 1}
    assert delta.epsilon_closure({0}, [mata_nfa.epsilon()]) == {0, 1}
    # An empty list means the relation's own default epsilon, same as None: the automaton-level
    #  "empty selects no epsilon" contract of mk_epsilon_closure() is not exposed to Python.
    assert delta.epsilon_closure({0}, []) == {0, 1}
    assert delta.post({0}, ord("a")) == set()
    assert delta.post({0}, ord("a"), "before") == {2}
    assert delta.post({0}, ord("a"), "before-and-after") == {2, 3}
    assert delta.post({1}, ord("a"), "none", [mata_nfa.epsilon()]) == {2}
    assert delta.get_max_symbol() == max(ord("a"), mata_nfa.epsilon())

    with pytest.raises(ValueError):
        delta.post({0}, ord("a"), "bogus")


def test_is_acyclic_and_is_identical():
    """Nfa.is_acyclic() and Nfa.is_identical() forward the C++ automaton members."""
    acyclic = mata_nfa.Nfa(3)
    acyclic.make_initial_state(0)
    acyclic.delta.add(0, ord("a"), 1)
    acyclic.delta.add(1, ord("b"), 2)
    acyclic.make_final_state(2)
    assert acyclic.is_acyclic()

    cyclic = mata_nfa.Nfa(2)
    cyclic.make_initial_state(0)
    cyclic.delta.add(0, ord("a"), 1)
    cyclic.delta.add(1, ord("a"), 0)
    cyclic.make_final_state(1)
    assert not cyclic.is_acyclic()

    other = mata_nfa.Nfa(3)
    other.make_initial_state(0)
    other.delta.add(0, ord("a"), 1)
    other.delta.add(1, ord("b"), 2)
    other.make_final_state(2)
    assert acyclic.is_identical(other)
    assert not acyclic.is_identical(cyclic)


def test_determinisation(nfa_two_states_uni, dfa_one_state_uni):
    """Tests determinisation."""
    lhs = nfa_two_states_uni
    assert not lhs.is_deterministic()
    rhs = dfa_one_state_uni
    assert rhs.is_deterministic()

    chs, sm_map = mata_nfa.determinize_with_subset_map(lhs)
    assert chs.is_deterministic()
    assert sm_map == {(0,): 0, (0, 1): 1}


def _check_subset_map(dfa, subset_map, macrostates):
    """Checks that the subset map has the macrostates, one for each state of the DFA, in any numbering."""
    assert isinstance(subset_map, dict)
    assert set(subset_map) == macrostates
    assert sorted(subset_map.values()) == list(range(dfa.num_of_states()))


def _check_subset_map_languages(nfa, dfa, subset_map):
    """Checks that every macrostate of the subset map has the language of its state of the DFA."""
    for macrostate, state in subset_map.items():
        from_macrostate = nfa.deepcopy()
        from_macrostate.initial_states = list(macrostate)
        from_state = dfa.deepcopy()
        from_state.initial_states = [state]
        assert mata_nfa.equivalence_check(from_macrostate, from_state)


def test_determinize_four_russians(nfa_two_states_uni):
    """Tests the "Four Russians" determinisation against the classical one."""
    for block_size in (0, 1, 2, 64):
        dfa, subset_map = mata_nfa.determinize_four_russians_with_subset_map(nfa_two_states_uni, block_size)
        assert dfa.is_deterministic()
        _check_subset_map(dfa, subset_map, {(0,), (0, 1)})

    nfa = _nth_symbol_from_the_end_nfa(7)
    classic = mata_nfa.determinize(nfa, {"algorithm": "classical"})
    for block_size in (0, 1, 8):
        dfa = mata_nfa.determinize_four_russians(nfa, block_size)
        assert dfa.is_deterministic()
        assert dfa.num_of_states() == classic.num_of_states() == 2**7
        assert mata_nfa.equivalence_check(dfa, nfa)

    for reduction in mata_nfa.DeterminizationReduction:
        dfa = mata_nfa.determinize_four_russians(nfa, reduction=reduction)
        assert dfa.is_deterministic()
        assert mata_nfa.equivalence_check(dfa, nfa)
        # With a reduction, the macrostates may be smaller, but each still has the language of its state.
        dfa, subset_map = mata_nfa.determinize_four_russians_with_subset_map(nfa_two_states_uni, reduction=reduction)
        _check_subset_map_languages(nfa_two_states_uni, dfa, subset_map)
        assert mata_nfa.equivalence_check(dfa, nfa_two_states_uni)

    with pytest.raises(ValueError):
        mata_nfa.determinize_four_russians(nfa, block_size=3)
    with pytest.raises(ValueError):
        mata_nfa.determinize_four_russians(nfa, reduction=7)


def _transitions(nfa):
    return sorted((t.source, t.symbol, t.target) for t in nfa.get_trans_as_sequence())


def test_determinize_algorithm(nfa_two_states_uni):
    """Tests the choice of the algorithm and of the reduction in determinize()."""
    for params in (
        None,
        {"algorithm": "four_russians"},
        {"algorithm": "classical"},
        {"algorithm": "four_russians", "reduction": "none"},
        {"algorithm": "classical", "reduction": "none"},
    ):
        dfa, subset_map = mata_nfa.determinize_with_subset_map(nfa_two_states_uni, params)
        assert dfa.is_deterministic()
        _check_subset_map(dfa, subset_map, {(0,), (0, 1)})

    # The same DFA up to the numbering of its states; the default is the Four Russians one.
    nfa = _nth_symbol_from_the_end_nfa(7)
    classical = mata_nfa.determinize(nfa, {"algorithm": "classical"})
    four_russians = mata_nfa.determinize(nfa, {"algorithm": "four_russians"})
    for dfa in (classical, four_russians):
        assert dfa.is_deterministic()
        assert dfa.num_of_states() == 2**7
        assert mata_nfa.equivalence_check(dfa, nfa)
    assert _transitions(mata_nfa.determinize(nfa)) == _transitions(four_russians)
    # With every reduction too.
    for reduction in mata_nfa.DeterminizationReduction:
        params = {"reduction": reduction.name.lower()}
        classical = mata_nfa.determinize(nfa, {"algorithm": "classical"} | params)
        four_russians = mata_nfa.determinize(nfa, {"algorithm": "four_russians"} | params)
        for dfa in (classical, four_russians):
            assert dfa.is_deterministic()
            assert mata_nfa.equivalence_check(dfa, nfa)
        assert _transitions(four_russians) == _transitions(mata_nfa.determinize_four_russians(nfa, reduction=reduction))

    # L(1) = a* is a subset of L(2) = (a|b)* (a = 0, b = 1, c = 2): the simulation prunes the state 1 from {1, 2};
    #  there are no bisimilar states, and Adaptive keeps the cheap reduction far below its budget.
    pruned = mata_nfa.Nfa(3)
    pruned.make_initial_state(0)
    pruned.make_final_state(1)
    pruned.make_final_state(2)
    for source, symbol, target in (
        (0, 0, 1),
        (0, 0, 2),
        (0, 1, 1),
        (0, 2, 0),
        (1, 0, 1),
        (2, 0, 2),
        (2, 1, 2),
    ):
        pruned.add_transition(source, symbol, target)
    expected_states = {"none": 4, "bisimulation": 4, "simulation": 3, "adaptive": 4}
    for reduction, num_of_states in expected_states.items():
        for algorithm in ("four_russians", "classical"):
            dfa, subset_map = mata_nfa.determinize_with_subset_map(
                pruned, {"algorithm": algorithm, "reduction": reduction}
            )
            assert dfa.num_of_states() == num_of_states
            assert mata_nfa.equivalence_check(dfa, pruned)
            _check_subset_map_languages(pruned, dfa, subset_map)
            if algorithm == "four_russians" and reduction != "none":
                _, expected_map = mata_nfa.determinize_four_russians_with_subset_map(
                    pruned,
                    reduction=mata_nfa.DeterminizationReduction[reduction.capitalize()],
                )
                assert subset_map == expected_map

    with pytest.raises(RuntimeError):
        mata_nfa.determinize(nfa, {"algorithm": "subset"})
    with pytest.raises(RuntimeError):
        mata_nfa.determinize_with_subset_map(nfa, {"type": "classical"})
    with pytest.raises(RuntimeError):
        mata_nfa.determinize(nfa, {"algorithm": "classical", "reduction": "minimal"})
    with pytest.raises(RuntimeError):
        mata_nfa.determinize(nfa, {"reduction": "simulation"})


def test_forward_reach_states(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    assert fa_one_divisible_by_two.get_reachable_states() == set(range(3))
    assert fa_one_divisible_by_four.get_reachable_states() == set(range(5))
    assert fa_one_divisible_by_eight.get_reachable_states() == set(range(9))


def test_get_word_for_path(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    assert fa_one_divisible_by_two.get_word_for_path([0, 1, 2]) == ([1, 1], True)
    assert fa_one_divisible_by_two.get_word_for_path([0, 1, 2, 0]) == ([], False)
    assert fa_one_divisible_by_two.get_word_for_path([0, 1, 2, 2]) == ([1, 1, 0], True)
    assert fa_one_divisible_by_four.get_word_for_path([0, 1, 2, 3, 4]) == (
        [1, 1, 1, 1],
        True,
    )
    assert fa_one_divisible_by_eight.get_word_for_path([0, 1, 2, 3, 4, 5, 6, 7, 8]) == (
        [1, 1, 1, 1, 1, 1, 1, 1],
        True,
    )


def test_encode_word():
    assert mata_nfa.encode_word(alphabets.OnTheFlyAlphabet.from_symbol_map({"a": 1, "b": 2, "c": 0}), "abca") == [
        1,
        2,
        0,
        1,
    ]


def test_operation_errors_raise():
    """A C++ exception thrown inside an operation must surface as a Python exception, not terminate the process.

    All of these calls go through a `cdef extern` declaration: without `except +`, a C++ throw would call
    `std::terminate` under Cython 3 and kill the interpreter instead of raising.
    """
    nfa = mata_nfa.Nfa(2)
    nfa.make_initial_state(0)
    nfa.make_final_state(1)
    nfa.add_transition(0, 0, 1)

    # encode_word -> translate_word throws on a symbol missing from the alphabet.
    with pytest.raises(RuntimeError, match="Unknown symbol"):
        mata_nfa.encode_word(alphabets.OnTheFlyAlphabet.from_symbol_map({"a": 1}), "b")

    # minimize throws on an unknown algorithm.
    with pytest.raises(RuntimeError, match="unknown value of the .algorithm. key"):
        mata_nfa.minimize(nfa, {"algorithm": "unknown"})

    # compute_relation throws on an unknown relation type.
    with pytest.raises(RuntimeError, match="unknown value of the .relation. key"):
        mata_nfa.compute_relation(nfa, {"relation": "unknown", "direction": "forward"})


def test_language_emptiness(fa_one_divisible_by_two):
    cex = mata_nfa.Run()
    assert not fa_one_divisible_by_two.is_lang_empty(cex)
    assert cex.path == [0, 1, 2]
    assert cex.word == [1, 1]

    lhs = mata_nfa.Nfa(4)
    lhs.make_initial_state(0)
    lhs.add_transition(0, 0, 1)
    lhs.add_transition(1, 0, 2)
    lhs.add_transition(2, 0, 3)
    cex = mata_nfa.Run()
    assert lhs.is_lang_empty(cex)
    assert cex.word == []
    assert cex.path == []


def test_universality(fa_one_divisible_by_two):
    alph = alphabets.OnTheFlyAlphabet()
    alph.translate_symbol("a")
    alph.translate_symbol("b")
    assert fa_one_divisible_by_two.is_universal(alph) == False

    l = mata_nfa.Nfa(1)
    l.make_initial_state(0)
    l.add_transition(0, 0, 0)
    l.add_transition(0, 1, 0)
    l.make_final_state(0)
    assert l.is_universal(alph) == True


def test_inclusion(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    alph = alphabets.OnTheFlyAlphabet()
    alph.translate_symbol("a")
    alph.translate_symbol("b")
    result, cex = mata_nfa.is_included_with_cex(fa_one_divisible_by_two, fa_one_divisible_by_four, alph)
    assert not result
    # FIXME: These two cex examples were broken by a length heuristics. The cex generation will be fixed in futue PRs.
    # assert cex.word == [1, 1]
    result, cex = mata_nfa.is_included_with_cex(fa_one_divisible_by_two, fa_one_divisible_by_four)
    assert not result
    # assert cex.word == [1, 1]

    result, cex = mata_nfa.is_included_with_cex(fa_one_divisible_by_four, fa_one_divisible_by_two, alph)
    assert result
    assert cex.word == []
    result, cex = mata_nfa.is_included_with_cex(fa_one_divisible_by_four, fa_one_divisible_by_two)
    assert result
    assert cex.word == []

    assert mata_nfa.is_included(fa_one_divisible_by_eight, fa_one_divisible_by_two, alph)
    assert mata_nfa.is_included(fa_one_divisible_by_eight, fa_one_divisible_by_four, alph)
    assert not mata_nfa.is_included(fa_one_divisible_by_two, fa_one_divisible_by_eight, alph)
    assert not mata_nfa.is_included(fa_one_divisible_by_four, fa_one_divisible_by_eight, alph)
    assert mata_nfa.is_included(fa_one_divisible_by_eight, fa_one_divisible_by_two)
    assert mata_nfa.is_included(fa_one_divisible_by_eight, fa_one_divisible_by_four)
    assert not mata_nfa.is_included(fa_one_divisible_by_two, fa_one_divisible_by_eight)
    assert not mata_nfa.is_included(fa_one_divisible_by_four, fa_one_divisible_by_eight)

    # Test equivalence of two NFAs.
    smaller = mata_nfa.Nfa(10)
    bigger = mata_nfa.Nfa(16)
    symbol_map = {"a": ord("a"), "b": ord("b")}
    smaller.make_initial_state(1)
    smaller.make_final_state(1)
    smaller.add_transition(1, ord("a"), 1)
    smaller.add_transition(1, ord("b"), 1)

    bigger.make_initial_state(11)
    bigger.make_final_states([11, 12, 13, 14, 15])

    bigger.add_transition(11, ord("a"), 12)
    bigger.add_transition(11, ord("b"), 12)
    bigger.add_transition(12, ord("a"), 13)
    bigger.add_transition(12, ord("b"), 13)

    bigger.add_transition(13, ord("a"), 14)
    bigger.add_transition(14, ord("a"), 14)

    bigger.add_transition(13, ord("b"), 15)
    bigger.add_transition(15, ord("b"), 15)

    assert not mata_nfa.equivalence_check(smaller, bigger, alphabets.OnTheFlyAlphabet.from_symbol_map(symbol_map))
    assert not mata_nfa.equivalence_check(smaller, bigger)
    assert not mata_nfa.equivalence_check(bigger, smaller, alphabets.OnTheFlyAlphabet.from_symbol_map(symbol_map))
    assert not mata_nfa.equivalence_check(bigger, smaller)

    smaller = mata_nfa.Nfa(10)
    bigger = mata_nfa.Nfa(16)
    symbol_map = {}
    smaller.initial_states = [1]
    smaller.final_states = [1]
    bigger.initial_states = [11]
    bigger.final_states = [11]

    assert mata_nfa.equivalence_check(smaller, bigger, alphabets.OnTheFlyAlphabet.from_symbol_map(symbol_map))
    assert mata_nfa.equivalence_check(smaller, bigger)
    assert mata_nfa.equivalence_check(bigger, smaller, alphabets.OnTheFlyAlphabet.from_symbol_map(symbol_map))
    assert mata_nfa.equivalence_check(bigger, smaller)


def test_concatenate():
    lhs = mata_nfa.Nfa(2)
    lhs.make_initial_state(0)
    lhs.make_final_state(1)
    lhs.add_transition(0, ord("b"), 1)

    rhs = mata_nfa.Nfa(2)
    rhs.make_initial_state(0)
    rhs.make_final_state(1)
    rhs.add_transition(0, ord("a"), 1)

    result = mata_nfa.concatenate(lhs, rhs)

    assert not result.is_lang_empty()
    shortest_words = mata_strings.get_shortest_words(result)
    assert len(shortest_words) == 1
    assert [ord("b"), ord("a")] in shortest_words

    lhs_in_place = lhs.deepcopy()
    result_in_place = lhs_in_place.concatenate(rhs)
    assert mata_nfa.equivalence_check(result, result_in_place)

    result = mata_nfa.concatenate(lhs, rhs, True)
    assert result.has_initial_state(0)
    assert result.has_final_state(3)
    assert result.num_of_states() == 4
    assert result.has_transition(0, ord("b"), 1)
    assert result.has_transition(1, mata_nfa.epsilon(), 2)
    assert result.has_transition(2, ord("a"), 3)

    lhs_in_place = lhs.deepcopy()
    result_in_place = lhs_in_place.concatenate(rhs)
    result.remove_epsilon_inplace()
    assert mata_nfa.equivalence_check(result, result_in_place)

    result, _, _rhs_map = mata_nfa.concatenate_with_result_state_maps(lhs, rhs, True)
    assert result.has_initial_state(0)
    assert result.has_final_state(3)
    assert result.num_of_states() == 4
    assert result.has_transition(0, ord("b"), 1)
    assert result.has_transition(1, mata_nfa.epsilon(), 2)
    assert result.has_transition(2, ord("a"), 3)

    lhs_in_place = lhs.deepcopy()
    result_in_place = lhs_in_place.concatenate(rhs)
    result.remove_epsilon_inplace()
    assert mata_nfa.equivalence_check(result, result_in_place)


def test_completeness(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    alph = alphabets.OnTheFlyAlphabet()
    alph.translate_symbol("a")
    alph.translate_symbol("b")
    assert fa_one_divisible_by_two.is_complete(alph)
    assert fa_one_divisible_by_four.is_complete(alph)
    assert fa_one_divisible_by_eight.is_complete(alph)

    l = mata_nfa.Nfa(1)
    l.make_initial_state(0)
    l.add_transition(0, 0, 0)
    assert not l.is_complete(alph)
    l.add_transition(0, 1, 0)
    assert l.is_complete(alph)

    r = mata_nfa.Nfa(1)
    r.make_initial_state(0)
    r.add_transition(0, 0, 0)
    assert not r.is_complete(alph)
    r.make_complete(1, alph)
    assert r.is_complete(alph)


def test_in_language(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    assert fa_one_divisible_by_two.is_in_lang([1, 1])
    assert not fa_one_divisible_by_two.is_in_lang([1, 1, 1])

    assert fa_one_divisible_by_four.is_in_lang([1, 1, 1, 1, 0], match_prefix=True)
    assert not fa_one_divisible_by_four.is_in_lang([1, 1, 1, 0, 0], match_prefix=True)
    assert not mata_nfa.accepts_epsilon(fa_one_divisible_by_four)

    lhs = mata_nfa.Nfa(2)
    lhs.make_initial_state(0)
    lhs.add_transition(0, 0, 0)
    lhs.add_transition(0, 1, 1)
    assert not mata_nfa.accepts_epsilon(lhs)
    lhs.make_final_state(1)
    assert not mata_nfa.accepts_epsilon(lhs)
    lhs.make_final_state(0)
    assert mata_nfa.accepts_epsilon(lhs)


def test_read_word():
    """Test the read_word function."""
    lhs = mata_nfa.Nfa(3)
    lhs.make_initial_state(0)
    lhs.make_final_state(0)
    lhs.add_transition(0, 0, 0)
    lhs.add_transition(0, 1, 1)
    lhs.add_transition(0, 1, 2)
    lhs.add_transition(2, 0, 0)

    lhs_det, lhs_map = mata_nfa.determinize_with_subset_map(lhs)

    states = lhs.read_word([])
    state = lhs_det.read_word_det([])
    assert states == {0}  # Empty word returns initial state 0 (which happens to be final)
    assert state == lhs_map[(0,)]

    states = lhs.read_word([0])
    state = lhs_det.read_word_det([0])
    assert states == {0}  # Should stay in state 0 (which happens to be final)
    assert state == lhs_map[(0,)]

    states = lhs.read_word([1])
    state = lhs_det.read_word_det([1])
    assert states == {1, 2}  # Should end up in state 1 (which is not final)
    assert state == lhs_map[(1, 2)]

    states = lhs.read_word([1, 1])
    state = lhs_det.read_word_det([1, 1])
    assert states == set()  # Empty set, because one cannot get anywhere from {1, 2} via 1
    assert state is None

    states = lhs.read_word([1, 0])
    state = lhs_det.read_word_det([1, 0])
    assert states == {0}
    assert state == lhs_map[(0,)]


def test_read_word_epsilon():
    lhs = mata_nfa.Nfa(4)
    lhs.make_initial_state(0)
    lhs.make_final_state(0)
    lhs.add_transition(0, mata_nfa.epsilon(), 1)
    lhs.add_transition(1, 0, 2)
    lhs.add_transition(2, mata_nfa.epsilon(), 3)

    states = lhs.read_word([], use_epsilon=True)
    assert states == {0, 1}
    states = lhs.read_word([])  # Here, epsilon is considered as a common symbol
    assert states == {0}

    states = lhs.read_word([0], use_epsilon=True)
    assert states == {2, 3}
    states = lhs.read_word([0])
    assert states == set()
    states = lhs.read_word([mata_nfa.epsilon(), 0, mata_nfa.epsilon()])
    assert states == {3}


def test_union(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    alph = alphabets.OnTheFlyAlphabet()
    alph.translate_symbol("a")
    alph.translate_symbol("b")

    assert fa_one_divisible_by_two.is_in_lang([1, 1])
    assert not fa_one_divisible_by_four.is_in_lang([1, 1])
    uni = mata_nfa.union(fa_one_divisible_by_two, fa_one_divisible_by_four)
    assert uni.is_in_lang([1, 1])
    assert uni.is_in_lang([1, 1, 1, 1])
    assert uni.is_in_lang([1, 1, 1, 1, 1, 1])
    assert uni.is_in_lang(
        [
            1,
            1,
            1,
            1,
            1,
            1,
            1,
            1,
        ]
    )
    assert mata_nfa.is_included(fa_one_divisible_by_two, uni, alph)
    assert mata_nfa.is_included(fa_one_divisible_by_four, uni, alph)

    assert mata_nfa.is_included(fa_one_divisible_by_two, uni)
    assert mata_nfa.is_included(fa_one_divisible_by_four, uni)

    fa_one_divisible_by_two_in_lace = fa_one_divisible_by_two.deepcopy()
    uni_in_place = fa_one_divisible_by_two_in_lace.union(fa_one_divisible_by_four)
    assert mata_nfa.equivalence_check(uni, uni_in_place)


def test_intersection(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    alph = alphabets.OnTheFlyAlphabet()
    alph.translate_symbol("a")
    alph.translate_symbol("b")

    inter, product_map = mata_nfa.intersection_with_product_map(fa_one_divisible_by_two, fa_one_divisible_by_four)

    assert not inter.is_in_lang([1, 1])
    assert inter.is_in_lang([1, 1, 1, 1])
    assert not inter.is_in_lang([1, 1, 1, 1, 1, 1])
    assert inter.is_in_lang(
        [
            1,
            1,
            1,
            1,
            1,
            1,
            1,
            1,
        ]
    )
    assert mata_nfa.is_included(inter, fa_one_divisible_by_two, alph)
    assert mata_nfa.is_included(inter, fa_one_divisible_by_four, alph)
    assert mata_nfa.is_included(inter, fa_one_divisible_by_two)
    assert mata_nfa.is_included(inter, fa_one_divisible_by_four)
    assert product_map == {(0, 0): 0, (1, 1): 1, (1, 3): 3, (2, 2): 2, (2, 4): 4}


def test_intersection_preserving_epsilon_transitions():
    a = mata_nfa.Nfa(6)
    a.make_initial_state(0)
    a.make_final_states([1, 4, 5])
    a.add_transition(0, mata_nfa.epsilon(), 1)
    a.add_transition(1, ord("a"), 1)
    a.add_transition(1, ord("b"), 1)
    a.add_transition(1, ord("c"), 2)
    a.add_transition(2, ord("b"), 4)
    a.add_transition(2, mata_nfa.epsilon(), 3)
    a.add_transition(3, ord("a"), 5)

    b = mata_nfa.Nfa(10)
    b.make_initial_state(0)
    b.make_final_states([2, 4, 8, 7])
    b.add_transition(0, ord("b"), 1)
    b.add_transition(0, ord("a"), 2)
    b.add_transition(2, ord("a"), 4)
    b.add_transition(2, mata_nfa.epsilon(), 3)
    b.add_transition(3, ord("b"), 4)
    b.add_transition(0, ord("c"), 5)
    b.add_transition(5, ord("a"), 8)
    b.add_transition(5, mata_nfa.epsilon(), 6)
    b.add_transition(6, ord("a"), 9)
    b.add_transition(6, ord("b"), 7)

    result, product_map = mata_nfa.intersection_with_product_map(a, b)

    # Check states.
    assert result.num_of_states() == 13
    assert result.is_state(product_map[(0, 0)])
    assert result.is_state(product_map[(1, 0)])
    assert result.is_state(product_map[(1, 1)])
    assert result.is_state(product_map[(1, 2)])
    assert result.is_state(product_map[(1, 3)])
    assert result.is_state(product_map[(1, 4)])
    assert result.is_state(product_map[(2, 5)])
    assert result.is_state(product_map[(3, 5)])
    assert result.is_state(product_map[(2, 6)])
    assert result.is_state(product_map[(3, 6)])
    assert result.is_state(product_map[(4, 7)])
    assert result.is_state(product_map[(5, 9)])
    assert result.is_state(product_map[(5, 8)])

    assert result.has_initial_state(product_map[(0, 0)])
    assert len(result.initial_states) == 1
    assert result.has_final_state(product_map[(1, 2)])
    assert result.has_final_state(product_map[(1, 4)])
    assert result.has_final_state(product_map[(4, 7)])
    assert result.has_final_state(product_map[(5, 8)])
    assert len(result.final_states) == 4

    # Check transitions.
    assert result.get_num_of_transitions() == 14

    assert result.has_transition(product_map[(0, 0)], mata_nfa.epsilon(), product_map[(1, 0)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(0, 0)])) == 1

    assert result.has_transition(product_map[(1, 0)], ord("b"), product_map[(1, 1)])
    assert result.has_transition(product_map[(1, 0)], ord("a"), product_map[(1, 2)])
    assert result.has_transition(product_map[(1, 0)], ord("c"), product_map[(2, 5)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(1, 0)])) == 3

    assert len(result.get_trans_from_state_as_sequence(product_map[(1, 1)])) == 0

    assert result.has_transition(product_map[(1, 2)], mata_nfa.epsilon(), product_map[(1, 3)])
    assert result.has_transition(product_map[(1, 2)], ord("a"), product_map[(1, 4)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(1, 2)])) == 2

    assert result.has_transition(product_map[(1, 3)], ord("b"), product_map[(1, 4)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(1, 3)])) == 1

    assert len(result.get_trans_from_state_as_sequence(product_map[(1, 4)])) == 0

    assert result.has_transition(product_map[(2, 5)], mata_nfa.epsilon(), product_map[(3, 5)])
    assert result.has_transition(product_map[(2, 5)], mata_nfa.epsilon(), product_map[(2, 6)])
    assert not result.has_transition(product_map[(2, 5)], mata_nfa.epsilon(), product_map[(3, 6)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(2, 5)])) == 2

    assert result.has_transition(product_map[(3, 5)], ord("a"), product_map[(5, 8)])
    assert result.has_transition(product_map[(3, 5)], mata_nfa.epsilon(), product_map[(3, 6)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(3, 5)])) == 2

    assert result.has_transition(product_map[(2, 6)], ord("b"), product_map[(4, 7)])
    assert result.has_transition(product_map[(2, 6)], mata_nfa.epsilon(), product_map[(3, 6)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(2, 6)])) == 2

    assert result.has_transition(product_map[(3, 6)], ord("a"), product_map[(5, 9)])
    assert len(result.get_trans_from_state_as_sequence(product_map[(3, 6)])) == 1

    assert len(result.get_trans_from_state_as_sequence(product_map[(4, 7)])) == 0

    assert len(result.get_trans_from_state_as_sequence(product_map[(5, 9)])) == 0

    assert len(result.get_trans_from_state_as_sequence(product_map[(5, 8)])) == 0


def test_complement(fa_one_divisible_by_two):
    alph = alphabets.OnTheFlyAlphabet()
    alph.translate_symbol("a")
    alph.translate_symbol("b")

    res = mata_nfa.complement(fa_one_divisible_by_two, alph)
    assert not res.is_in_lang([1, 1])
    assert res.is_in_lang([1, 1, 1])
    assert not res.is_in_lang([1, 1, 1, 1])


def test_revert():
    lhs = mata_nfa.Nfa(3)
    lhs.make_initial_state(0)
    lhs.add_transition(0, 0, 1)
    lhs.add_transition(1, 1, 2)
    lhs.make_final_state(2)
    assert lhs.is_in_lang([0, 1])
    assert not lhs.is_in_lang([1, 0])

    rhs = mata_nfa.revert(lhs)
    assert not rhs.is_in_lang([0, 1])
    assert rhs.is_in_lang([1, 0])


def test_removing_epsilon():
    lhs = mata_nfa.Nfa(3)
    lhs.make_initial_state(0)
    lhs.add_transition(0, 0, 1)
    lhs.add_transition(1, 1, 2)
    lhs.add_transition(0, 2, 2)
    lhs.make_final_state(2)

    rhs = mata_nfa.remove_epsilon(lhs, 2)
    assert rhs.has_transition(0, 0, 1)
    assert rhs.has_transition(1, 1, 2)
    assert not rhs.has_transition(0, 2, 2)


def test_minimize(fa_one_divisible_by_two, fa_one_divisible_by_four, fa_one_divisible_by_eight):
    minimized = mata_nfa.minimize(fa_one_divisible_by_two)
    assert minimized.get_num_of_transitions() <= fa_one_divisible_by_two.get_num_of_transitions()
    minimized = mata_nfa.minimize(fa_one_divisible_by_four)
    assert minimized.get_num_of_transitions() <= fa_one_divisible_by_four.get_num_of_transitions()
    minimized = mata_nfa.minimize(fa_one_divisible_by_eight)
    assert minimized.get_num_of_transitions() <= fa_one_divisible_by_eight.get_num_of_transitions()

    lhs = mata_nfa.Nfa(11)
    lhs.make_initial_state(0)
    for i in range(10):
        lhs.add_transition(i, 0, i + 1)
        lhs.make_final_state(i)
    lhs.add_transition(10, 0, 10)
    lhs.make_final_state(10)
    assert lhs.get_num_of_transitions() == 11

    assert not lhs.is_minimal()
    minimized = mata_nfa.minimize(lhs)
    assert minimized.get_num_of_transitions() == 1
    assert minimized.is_minimal()

    lhs.trim()
    minimized_hopcroft = mata_nfa.minimize(lhs, {"algorithm": "hopcroft"})
    assert minimized_hopcroft.get_num_of_transitions() == 1


EXPECTED_DOT = 'digraph finiteAutomaton {\nnode [shape=circle];\nnode [shape=none, label=""];\n}\n'


def test_to_dot_str():
    """String serialization needs no graphviz installation."""
    lhs = mata_nfa.Nfa()
    assert lhs.to_dot_str() == EXPECTED_DOT


def test_to_dot_file(tmp_path, monkeypatch):
    if shutil.which("dot") is None:
        pytest.skip("graphviz 'dot' is not installed")
    monkeypatch.chdir(tmp_path)
    lhs = mata_nfa.Nfa()
    lhs.to_dot_file("test.dot")
    assert "test.dot.pdf" in os.listdir(".")
    assert "test.dot" in os.listdir(".")
    with open("test.dot", "r") as test_handle:
        lines = test_handle.read()
    assert lines == EXPECTED_DOT


def test_to_str():
    lhs = mata_nfa.Nfa(2)
    lhs.make_initial_state(0)
    lhs.make_final_state(1)
    lhs.add_transition(0, 0, 0)
    lhs.add_transition(0, 1, 1)
    expected = "initial_states: [0]\nfinal_states: [1]\ntransitions:\n0-[0]→0\n0-[1]→1\n"
    assert str(lhs) == expected


def test_to_mata_str():
    lhs = mata_nfa.Nfa(2)
    lhs.make_initial_state(0)
    lhs.make_final_state(1)
    lhs.add_transition(0, 0, 0)
    lhs.add_transition(0, 1, 1)
    header = "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\n"
    assert lhs.to_mata_str() == header + "q0 0 q0\nq0 1 q1\n"

    alphabet = alphabets.OnTheFlyAlphabet.from_symbol_map({"a": 0, "b": 1})
    assert lhs.to_mata_str(alphabet) == header + "q0 a q0\nq0 b q1\n"
    named = mata_nfa.Nfa(2, alphabet=alphabet)
    named.make_initial_state(0)
    named.make_final_state(1)
    named.add_transition(0, 1, 1)
    assert named.to_mata_str() == header + "q0 b q1\n"


def test_to_mata_str_quotes_symbol_names(tmp_path):
    """A symbol name the reader would not read as one token prints quoted and reads back (#1021)."""
    alphabet = alphabets.OnTheFlyAlphabet.for_symbol_names(["foo bar"])
    named = mata_nfa.Nfa(2, alphabet=alphabet)
    named.make_initial_state(0)
    named.make_final_state(1)
    named.add_transition(0, alphabet.translate_symbol("foo bar"), 1)

    mata_str = named.to_mata_str()
    assert 'q0 "foo bar" q1' in mata_str
    # `from_mata` reads with `keep_quotes`, so the names come back in their quoted form.
    mata_file = tmp_path / "quoted.mata"
    mata_file.write_text(mata_str, encoding="utf-8")
    read_alphabet = alphabets.OnTheFlyAlphabet()
    read_back = parser.from_mata(str(mata_file), read_alphabet)
    assert read_alphabet.get_symbol_map() == {'"foo bar"': alphabet.translate_symbol("foo bar")}
    assert read_back.get_num_of_transitions() == named.get_num_of_transitions()
    assert read_back.has_transition(0, alphabet.translate_symbol("foo bar"), 1)


def test_copy_and_deepcopy(prepare_automaton_a):
    """`copy.copy` and `copy.deepcopy` copy the automaton; only `deepcopy` copies the label as well."""
    import copy

    aut = prepare_automaton_a()
    aut.label = ["original"]
    shallow = copy.copy(aut)
    deep = copy.deepcopy(aut)
    for copied in (shallow, deep):
        assert copied.num_of_states() == aut.num_of_states()
        assert copied.initial_states == aut.initial_states
        assert copied.final_states == aut.final_states
        assert copied.delta == aut.delta
    assert shallow.label is aut.label
    assert deep.label == aut.label and deep.label is not aut.label

    aut.add_transition(0, ord("z"), 0)
    assert not shallow.has_transition(0, ord("z"), 0)
    assert not deep.has_transition(0, ord("z"), 0)

    # A label referring back to its automaton resolves to the copy through the memo.
    aut.label = {"automaton": aut}
    deep = copy.deepcopy(aut)
    assert deep.label["automaton"] is deep


def test_shortest(fa_one_divisible_by_two):
    lhs = fa_one_divisible_by_two
    shortest = mata_strings.get_shortest_words(lhs)
    assert shortest == [[1, 1]]


def test_get_trans(fa_one_divisible_by_two):
    lhs = fa_one_divisible_by_two
    t = lhs.get_transitions_from_state(0)
    assert sorted(t) == sorted([mata_nfa.SymbolPost(0, [0]), mata_nfa.SymbolPost(1, [1])])
    tt = lhs.get_transitions_from_state(1)
    assert sorted(tt) == sorted([mata_nfa.SymbolPost(0, [1]), mata_nfa.SymbolPost(1, [2])])


def test_trim(prepare_automaton_a):
    """Test trimming the automaton."""
    nfa = prepare_automaton_a()
    nfa.remove_trans_raw(1, ord("a"), 10)

    old_nfa = prepare_automaton_a()
    old_nfa.remove_trans_raw(1, ord("a"), 10)

    nfa.trim()

    assert len(nfa.initial_states) == len(old_nfa.initial_states)
    assert len(nfa.final_states) == len(old_nfa.final_states)

    for word in mata_strings.get_shortest_words(old_nfa):
        assert nfa.is_in_lang(word)

    nfa.remove_final_state(2)  # '2' is the new final state in the earlier trimmed automaton.
    nfa.trim()
    assert nfa.get_num_of_transitions() == 0
    assert nfa.num_of_states() == 0


def test_get_one_letter_automaton(prepare_automaton_a):
    """Test creating one letter automaton from an input automaton."""
    abstract_symbol = ord("x")
    nfa = prepare_automaton_a()

    one_letter_automaton = nfa.get_one_letter_aut()

    assert one_letter_automaton.num_of_states() == nfa.num_of_states()
    assert one_letter_automaton.get_num_of_transitions() == 12
    assert one_letter_automaton.has_transition(1, abstract_symbol, 10)
    assert one_letter_automaton.has_transition(10, abstract_symbol, 7)
    assert not one_letter_automaton.has_transition(10, ord("a"), 7)
    assert not one_letter_automaton.has_transition(10, ord("b"), 7)
    assert not one_letter_automaton.has_transition(10, ord("c"), 7)


def test_simulation(fa_one_divisible_by_four):
    lhs = fa_one_divisible_by_four
    rel = mata_nfa.compute_relation(lhs)
    assert rel.size() == 5
    assert rel.to_matrix() == [
        [True, False, False, False, True],
        [False, True, False, False, False],
        [False, False, True, False, False],
        [False, False, False, True, False],
        [False, False, False, False, True],
    ]

    # Test reseting the relation
    rel.reset()
    assert rel.to_matrix() == [
        [False for _ in range(5)],
        [False for _ in range(5)],
        [False for _ in range(5)],
        [False for _ in range(5)],
        [False for _ in range(5)],
    ]

    rel.reset(defValue=True)
    assert rel.to_matrix() == [
        [True for _ in range(5)],
        [True for _ in range(5)],
        [True for _ in range(5)],
        [True for _ in range(5)],
        [True for _ in range(5)],
    ]


def test_simulation_other_features(fa_one_divisible_by_two):
    lhs = fa_one_divisible_by_two
    rel = mata_nfa.compute_relation(lhs)
    assert rel.to_matrix() == [
        [True, False, True],
        [False, True, False],
        [False, False, True],
    ]

    # Testing transposition
    trans_rel = rel.transpose()
    assert trans_rel.to_matrix() == [
        [True, False, False],
        [False, True, False],
        [True, False, True],
    ]

    assert not rel.is_symmetric_at(0, 2)
    assert not rel.is_symmetric_at(1, 2)
    rel.split(0)
    assert rel.to_matrix() == [
        [True, False, True, True],
        [False, True, False, False],
        [False, False, True, False],
        [True, False, True, True],
    ]
    rel.alloc()
    assert rel.to_matrix() == [
        [True, False, True, True, False],
        [False, True, False, False, False],
        [False, False, True, False, False],
        [True, False, True, True, False],
        [False, False, False, False, False],
    ]

    projection = rel.get_quotient_projection()
    assert projection == [0, 1, 0, 0, 4]

    rel.restrict_to_symmetric()
    for i in range(rel.size()):
        for j in range(rel.size()):
            if rel.get(i, j) or rel.get(j, i):
                assert rel.is_symmetric_at(i, j)


def _build_threaded_nfa(seed=42, num_states=60, num_transitions=240, num_symbols=2):
    """A fixed-seed automaton on which the operations below run long enough to interleave."""
    import random

    rng = random.Random(seed)
    aut = mata_nfa.Nfa(num_states)
    for _ in range(num_transitions):
        aut.add_transition(
            rng.randrange(num_states),
            rng.randrange(num_symbols),
            rng.randrange(num_states),
        )
    aut.make_initial_state(0)
    aut.make_final_state(num_states - 1)
    aut.make_final_state(num_states // 2)
    return aut


def test_threaded_determinize_matches_single_threaded_results():
    """The GIL is released during determinize; concurrent results must not depend on interleaving."""
    import concurrent.futures
    import threading

    aut = _build_threaded_nfa()
    expected_result, expected_subset_map = mata_nfa.determinize_with_subset_map(aut)
    expected_transitions = sorted((t.source, t.symbol, t.target) for t in expected_result.get_trans_as_sequence())

    barrier = threading.Barrier(3)

    def run():
        barrier.wait()
        result, subset_map = mata_nfa.determinize_with_subset_map(aut)
        return sorted((t.source, t.symbol, t.target) for t in result.get_trans_as_sequence()), subset_map

    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as executor:
        results = [future.result() for future in [executor.submit(run) for _ in range(3)]]
    for transitions, subset_map in results:
        assert transitions == expected_transitions
        assert subset_map == expected_subset_map


def test_threaded_heavy_operations_match_single_threaded_results():
    """Intersection, minimize and reduce agree with their single-threaded results when run concurrently."""
    import concurrent.futures
    import threading

    lhs = _build_threaded_nfa(seed=1)
    rhs = _build_threaded_nfa(seed=2, num_states=30)

    expected_intersection = mata_nfa.intersection(lhs, rhs).get_trans_as_sequence()
    expected_minimized = mata_nfa.minimize(lhs).get_trans_as_sequence()
    expected_reduced = mata_nfa.reduce(lhs).get_trans_as_sequence()

    barrier = threading.Barrier(3)

    def run():
        barrier.wait()
        return (
            mata_nfa.intersection(lhs, rhs).get_trans_as_sequence(),
            mata_nfa.minimize(lhs).get_trans_as_sequence(),
            mata_nfa.reduce(lhs).get_trans_as_sequence(),
        )

    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as executor:
        results = [future.result() for future in [executor.submit(run) for _ in range(3)]]
    for intersection_result, minimized, reduced in results:
        assert intersection_result == expected_intersection
        assert minimized == expected_minimized
        assert reduced == expected_reduced


def _nth_symbol_from_the_end_nfa(n):
    """Accepts the words over {0, 1} with 0 at the n-th position from the end; its minimal DFA has 2^n states."""
    aut = mata_nfa.Nfa(n + 1)
    aut.make_initial_state(0)
    aut.make_final_state(n)
    aut.add_transition(0, 0, 0)
    aut.add_transition(0, 1, 0)
    aut.add_transition(0, 0, 1)
    for state in range(1, n):
        aut.add_transition(state, 0, state + 1)
        aut.add_transition(state, 1, state + 1)
    return aut


# On macOS the shorter input sometimes completes before the observing thread is scheduled.
GIL_OBSERVATION_NFA_STATES = 16
# The reduction takes less than a millisecond on the automaton that is large enough for the other operations.
GIL_OBSERVATION_REDUCED_STATES = 4800


@pytest.mark.parametrize(
    ("operation", "num_states"),
    [
        (lambda aut, other, alphabet: mata_nfa.determinize(aut), 600),
        (lambda aut, other, alphabet: mata_nfa.determinize_with_subset_map(aut), 600),
        (lambda aut, other, alphabet: mata_nfa.determinize_four_russians(aut), 600),
        (lambda aut, other, alphabet: mata_nfa.minimize(aut), 600),
        (lambda aut, other, alphabet: mata_nfa.complement(aut, alphabet), 600),
        (lambda aut, other, alphabet: mata_nfa.reduce(other), GIL_OBSERVATION_REDUCED_STATES),
        (lambda aut, other, alphabet: mata_nfa.compute_relation(other), 600),
        (lambda aut, other, alphabet: mata_nfa.intersection(other, other), 600),
    ],
    ids=[
        "determinize",
        "determinize_with_subset_map",
        "determinize_four_russians",
        "minimize",
        "complement",
        "reduce",
        "compute_relation",
        "intersection",
    ],
)
def test_heavy_operations_let_other_threads_run(operation, num_states, runs_without_the_gil):
    aut = _nth_symbol_from_the_end_nfa(GIL_OBSERVATION_NFA_STATES)
    other = _build_threaded_nfa(num_states=num_states, num_transitions=4 * num_states)
    alphabet = alphabets.OnTheFlyAlphabet()
    alphabet.translate_symbol("a")
    alphabet.translate_symbol("b")
    assert runs_without_the_gil(lambda: operation(aut, other, alphabet))


def test_gil_observation_has_a_negative_control(runs_without_the_gil):
    """Do not report a GIL release before an operation has had a chance to run at all."""
    assert not runs_without_the_gil(lambda: None)
    assert not runs_without_the_gil(lambda: sum(range(100000)))
    # Blocks until observed, so no scheduling delay can let it finish first.
    gate = threading.Event()
    assert runs_without_the_gil(gate.wait, release=gate.set)


def test_simulation_equivalence():
    r = mata_utils.BinaryRelation(3, True, 3)
    classes, heads = r.build_equivalence_classes()
    assert classes == [0, 0, 0]
    assert heads == [0]
    r.reset(False)
    classes, heads = r.build_equivalence_classes()
    assert classes == [0, 1, 2]
    assert heads == [0, 1, 2]


def test_simulation_indexes(fa_one_divisible_by_two):
    lhs = fa_one_divisible_by_two
    rel = mata_nfa.compute_relation(lhs)
    index = rel.build_index()
    assert sorted(index) == [[0, 2], [1], [2]]
    inv_index = rel.build_inverse_index()
    assert sorted(inv_index) == [[0], [0, 2], [1]]
    index, inv_index = rel.build_indexes()
    assert sorted(index) == [[0, 2], [1], [2]]
    assert sorted(inv_index) == [[0], [0, 2], [1]]


def test_get_states(prepare_automaton_a, prepare_automaton_b):
    nfa = prepare_automaton_a()

    nfa.remove_trans_raw(3, ord("b"), 9)
    nfa.remove_trans_raw(5, ord("c"), 9)
    nfa.remove_trans_raw(1, ord("a"), 10)

    reachable = nfa.get_reachable_states()

    assert 0 not in reachable
    assert 1 in reachable
    assert 2 not in reachable
    assert 3 in reachable
    assert 4 not in reachable
    assert 5 in reachable
    assert 6 not in reachable
    assert 7 in reachable
    assert 8 not in reachable
    assert 9 not in reachable
    assert 10 not in reachable

    nfa.remove_initial_state(1)
    nfa.remove_initial_state(3)

    reachable = nfa.get_reachable_states()
    assert len(reachable) == 0

    nfa = prepare_automaton_b()

    nfa.remove_trans_raw(2, ord("c"), 12)
    nfa.remove_trans_raw(4, ord("c"), 8)
    nfa.remove_trans_raw(4, ord("a"), 8)

    reachable = nfa.get_reachable_states()
    assert 0 in reachable
    assert 1 not in reachable
    assert 2 in reachable
    assert 3 not in reachable
    assert 4 in reachable
    assert 5 not in reachable
    assert 6 in reachable
    assert 7 not in reachable
    assert 8 not in reachable
    assert 9 not in reachable
    assert 10 not in reachable
    assert 11 not in reachable
    assert 12 not in reachable
    assert 13 not in reachable
    assert 14 not in reachable

    nfa.remove_final_state(2)
    reachable = nfa.get_reachable_states()
    assert len(reachable) == 4
    assert 0 in reachable
    assert 2 in reachable
    assert 4 in reachable
    assert 6 in reachable

    useful_states = nfa.get_useful_states()
    assert len(useful_states) == 0

    nfa.make_final_state(4)
    useful_states = nfa.get_useful_states()
    assert len(useful_states) == 1
    assert 4 in useful_states


def test_segmentation(prepare_automaton_a):
    nfa = prepare_automaton_a()
    epsilon = ord("c")

    segmentation = mata_strings.Segmentation(nfa, [epsilon])
    epsilon_depths = segmentation.get_epsilon_depths()
    assert len(epsilon_depths) == 1
    assert 0 in epsilon_depths
    assert len(epsilon_depths[0]) == 3
    assert mata_nfa.Transition(10, epsilon, 7) in epsilon_depths[0]
    assert mata_nfa.Transition(7, epsilon, 3) in epsilon_depths[0]
    assert mata_nfa.Transition(5, epsilon, 9) in epsilon_depths[0]

    nfa = mata_nfa.Nfa(ord("q") + 1)
    nfa.make_initial_state(1)
    nfa.make_final_state(8)
    nfa.add_transition(1, epsilon, 2)
    nfa.add_transition(2, ord("a"), 3)
    nfa.add_transition(2, ord("b"), 4)
    nfa.add_transition(3, ord("b"), 6)
    nfa.add_transition(4, ord("a"), 6)
    nfa.add_transition(6, epsilon, 7)
    nfa.add_transition(7, epsilon, 8)

    segmentation = mata_strings.Segmentation(nfa, [epsilon])
    epsilon_depths = segmentation.get_epsilon_depths()
    assert len(epsilon_depths) == 3
    assert 0 in epsilon_depths
    assert 1 in epsilon_depths
    assert 2 in epsilon_depths
    assert len(epsilon_depths[0]) == 1
    assert len(epsilon_depths[1]) == 1
    assert len(epsilon_depths[2]) == 1
    assert mata_nfa.Transition(1, epsilon, 2) in epsilon_depths[0]
    assert mata_nfa.Transition(6, epsilon, 7) in epsilon_depths[1]
    assert mata_nfa.Transition(7, epsilon, 8) in epsilon_depths[2]


def test_reduce():
    """Test reducing the automaton."""
    nfa = mata_nfa.Nfa()

    # Test the reduction of an empty automaton.
    result, state_map = mata_nfa.reduce_with_state_map(nfa)
    assert result.get_num_of_transitions() == 0
    assert len(result.initial_states) == 0
    assert len(result.final_states) == 0

    # Test the reduction of a simple automaton.
    nfa.add_state(2)
    nfa.make_initial_state(1)
    nfa.make_final_state(2)
    result, state_map = mata_nfa.reduce_with_state_map(nfa)
    assert result.get_num_of_transitions() == 0
    assert result.num_of_states() == 2
    assert result.has_initial_state(state_map[1])
    assert result.has_final_state(state_map[2])
    assert state_map[1] == state_map[0]
    assert state_map[2] != state_map[0]

    result, state_map = mata_nfa.reduce_with_state_map(nfa.trim())
    assert result.get_num_of_transitions() == 0
    assert result.num_of_states() == 0

    # Test the reduction of a bigger automaton.
    nfa.add_state(9)
    nfa.initial_states = {1, 2}
    nfa.final_states = {3, 9}
    nfa.add_transition(1, ord("a"), 2)
    nfa.add_transition(1, ord("a"), 3)
    nfa.add_transition(1, ord("b"), 4)
    nfa.add_transition(2, ord("a"), 2)
    nfa.add_transition(2, ord("b"), 2)
    nfa.add_transition(2, ord("a"), 3)
    nfa.add_transition(2, ord("b"), 4)
    nfa.add_transition(3, ord("b"), 4)
    nfa.add_transition(3, ord("c"), 7)
    nfa.add_transition(3, ord("b"), 2)
    nfa.add_transition(5, ord("c"), 3)
    nfa.add_transition(7, ord("a"), 8)
    nfa.add_transition(9, ord("b"), 2)
    nfa.add_transition(9, ord("c"), 0)
    nfa.add_transition(0, ord("a"), 4)

    result = mata_nfa.reduce(nfa, params={"algorithm": "residual", "type": "after", "direction": "forward"})
    assert result.num_of_states() < nfa.num_of_states()

    result = mata_nfa.reduce(nfa, params={"algorithm": "residual", "type": "after", "direction": "backward"})
    assert result.num_of_states() < nfa.num_of_states()

    result = mata_nfa.reduce_residual_after(mata_nfa.determinize(nfa))
    assert result.num_of_states() < nfa.num_of_states()

    result = mata_nfa.reduce_residual_with(mata_nfa.determinize(nfa))
    assert result.num_of_states() < nfa.num_of_states()

    result, state_map = mata_nfa.reduce_with_state_map(nfa)
    assert result.num_of_states() == 6
    assert result.has_initial_state(state_map[1])
    assert result.has_initial_state(state_map[2])
    assert result.has_final_state(state_map[9])
    assert result.has_final_state(state_map[3])
    assert result.has_transition(state_map[9], ord("c"), state_map[0])
    assert result.has_transition(state_map[9], ord("c"), state_map[7])
    assert result.has_transition(state_map[3], ord("c"), state_map[0])
    assert result.has_transition(state_map[0], ord("a"), state_map[8])
    assert result.has_transition(state_map[7], ord("a"), state_map[4])
    assert result.has_transition(state_map[1], ord("a"), state_map[3])
    assert not result.has_transition(state_map[3], ord("b"), state_map[4])
    assert result.has_transition(state_map[2], ord("a"), state_map[2])

    backward = mata_nfa.reduce(nfa, params={"algorithm": "simulation", "direction": "backward"})
    assert mata_nfa.equivalence_check(backward, nfa)
    assert backward.num_of_states() <= nfa.num_of_states()
    forward = mata_nfa.reduce(nfa, params={"algorithm": "simulation"})
    assert mata_nfa.equivalence_check(forward, nfa)


def test_reduce_errors():
    """Errors of the reduction raise exceptions."""
    nfa = mata_nfa.Nfa(2)
    nfa.make_initial_state(0)
    nfa.make_final_state(1)
    nfa.add_transition(0, 0, 1)
    with pytest.raises(RuntimeError, match="unknown value"):
        mata_nfa.reduce(nfa, {"algorithm": "unknown"})
    for params in (
        {"algorithm": "sat", "type": "after"},
        {"algorithm": "qbf", "type": "after"},
        {"algorithm": "qbf", "type": "dfa"},
    ):
        with pytest.raises(RuntimeError, match="unknown type") as error:
            mata_nfa.reduce(nfa, params)
        assert not isinstance(error.value, mata_nfa.ExternalSolverNotFound)
    with pytest.raises(RuntimeError, match="does not support state_renaming"):
        mata_nfa.reduce_with_state_map(nfa, {"algorithm": "residual", "type": "after", "direction": "forward"})
    with pytest.raises(RuntimeError, match="unknown value of the .direction. key"):
        mata_nfa.reduce(nfa, {"algorithm": "simulation", "direction": "sideways"})

    # A solver that cannot be found is reported by its own exception, a RuntimeError for callers not knowing it.
    assert issubclass(mata_nfa.ExternalSolverNotFound, RuntimeError)
    for params in (
        {"algorithm": "sat", "solver": "/nonexistent/sat-solver"},
        {"algorithm": "sat", "solver": "nonexistent-sat-solver"},
        {"algorithm": "sat", "solver": "'unterminated"},
        {"algorithm": "qbf", "solver": "/nonexistent/qbf-solver"},
    ):
        with pytest.raises(mata_nfa.ExternalSolverNotFound):
            mata_nfa.reduce(nfa, params)
    # Errors other than a missing solver stay plain RuntimeErrors.
    with pytest.raises(RuntimeError) as error:
        mata_nfa.reduce(nfa, {"algorithm": "unknown"})
    assert not isinstance(error.value, mata_nfa.ExternalSolverNotFound)


def test_reduce_sat():
    """Test reducing the automaton to a minimal one with a SAT solver."""
    # The second last symbol is 1, determinized to 4 states. The minimal NFA has 3 states.
    nfa = mata_nfa.Nfa(3)
    nfa.make_initial_state(0)
    nfa.make_final_state(2)
    nfa.add_transition(0, 0, 0)
    nfa.add_transition(0, 1, 0)
    nfa.add_transition(0, 1, 1)
    nfa.add_transition(1, 0, 2)
    nfa.add_transition(1, 1, 2)
    nfa = mata_nfa.determinize(nfa)
    assert nfa.num_of_states() == 4

    try:
        result = mata_nfa.reduce(nfa, {"algorithm": "sat"})
    except mata_nfa.ExternalSolverNotFound as error:
        if "MATA_TESTS_REQUIRE_SOLVERS" in os.environ:
            raise
        pytest.skip(str(error))
    assert result.num_of_states() == 3
    assert mata_nfa.equivalence_check(result, nfa)

    result = mata_nfa.reduce(nfa, {"algorithm": "sat", "type": "dfa"})
    assert result.num_of_states() == 4
    assert result.is_deterministic()
    assert mata_nfa.equivalence_check(result, nfa)


def test_noodlify():
    """Test noodlification."""
    left1 = mata_nfa.Nfa(3)
    left1.make_initial_state(0)
    left1.make_final_states([1, 2])
    left1.add_transition(0, ord("a"), 1)
    left1.add_transition(0, ord("b"), 2)

    left2 = mata_nfa.Nfa(2)
    left2.make_initial_state(0)
    left2.make_final_state(1)
    left2.add_transition(0, ord("a"), 1)

    left3 = mata_nfa.Nfa(2)
    left3.make_initial_state(0)
    left3.make_final_state(1)
    left3.add_transition(0, ord("b"), 1)

    noodle1_segment1 = mata_nfa.Nfa(2)
    noodle1_segment1.make_initial_state(0)
    noodle1_segment1.make_final_state(1)
    noodle1_segment1.add_transition(0, ord("a"), 1)

    noodle1_segment2 = mata_nfa.Nfa(2)
    noodle1_segment2.make_initial_state(0)
    noodle1_segment2.make_final_state(1)
    noodle1_segment2.add_transition(0, ord("a"), 1)

    noodle1_segment3 = mata_nfa.Nfa(2)
    noodle1_segment3.make_initial_state(0)
    noodle1_segment3.make_final_state(1)
    noodle1_segment3.add_transition(0, ord("b"), 1)

    noodle2_segment1 = mata_nfa.Nfa(2)
    noodle2_segment1.make_initial_state(0)
    noodle2_segment1.make_final_state(1)
    noodle2_segment1.add_transition(0, ord("b"), 1)

    noodle2_segment2 = mata_nfa.Nfa(2)
    noodle2_segment2.make_initial_state(0)
    noodle2_segment2.make_final_state(1)
    noodle2_segment2.add_transition(0, ord("a"), 1)

    noodle2_segment3 = mata_nfa.Nfa(2)
    noodle2_segment3.make_initial_state(0)
    noodle2_segment3.make_final_state(1)
    noodle2_segment3.add_transition(0, ord("b"), 1)

    right_side = mata_nfa.Nfa(7)
    right_side.make_initial_state(0)
    right_side.add_transition(0, ord("a"), 1)
    right_side.add_transition(1, ord("a"), 2)
    right_side.add_transition(2, ord("b"), 3)
    right_side.add_transition(0, ord("b"), 4)
    right_side.add_transition(4, ord("a"), 5)
    right_side.add_transition(5, ord("b"), 6)
    right_side.make_final_states([3, 6])

    left_side: list[mata_nfa.Nfa] = [left1, left2, left3]
    result = mata_strings.noodlify_for_equation(left_side, right_side)
    assert len(result) == 2
    assert mata_nfa.equivalence_check(result[0][0], noodle1_segment1)
    assert mata_nfa.equivalence_check(result[0][1], noodle1_segment2)
    assert mata_nfa.equivalence_check(result[0][2], noodle1_segment3)

    assert mata_nfa.equivalence_check(result[1][0], noodle2_segment1)
    assert mata_nfa.equivalence_check(result[1][1], noodle2_segment2)
    assert mata_nfa.equivalence_check(result[1][2], noodle2_segment3)


def test_unify():
    nfa = mata_nfa.Nfa(10)
    nfa.make_initial_state(0)
    nfa.make_initial_state(1)
    nfa.add_transition(0, 1, 2)
    nfa.unify_initial()
    assert nfa.has_initial_state(10)
    assert nfa.has_transition(10, 1, 2)


def test_epsilon_symbol_posts():
    nfa = mata_nfa.Nfa(10)
    nfa.make_initial_state(0)
    nfa.make_final_state(1)

    nfa.add_transition(1, 1, 2)
    nfa.add_transition(1, 2, 2)
    nfa.add_transition(1, mata_nfa.epsilon(), 2)
    nfa.add_transition(1, mata_nfa.epsilon(), 3)
    epsilon_symbol_posts = nfa.epsilon_symbol_posts(1)
    assert epsilon_symbol_posts.symbol == mata_nfa.epsilon()
    assert epsilon_symbol_posts.targets == [2, 3]

    nfa.add_transition(0, 1, 2)
    nfa.add_transition(0, 2, 2)
    nfa.add_transition(0, 8, 5)
    nfa.add_transition(0, 8, 6)
    epsilon_symbol_posts = nfa.epsilon_symbol_posts(0, 8)
    assert epsilon_symbol_posts.symbol == 8
    assert epsilon_symbol_posts.targets == [5, 6]

    assert nfa.epsilon_symbol_posts(5) is None


def test_is_epsilon():
    nfa = mata_nfa.Nfa()
    assert nfa.is_epsilon(mata_nfa.epsilon())
    assert not nfa.is_epsilon(0)

    # TODO: Add checks for user-specified epsilons when user-specified epsilons are implemented.


def test_alphabet_property():
    nfa = mata_nfa.Nfa(3)
    assert nfa.alphabet is None

    alphabet = alphabets.OnTheFlyAlphabet.for_symbol_names(["a", "b"])
    nfa_with_alphabet = mata_nfa.Nfa(3, alphabet)
    assert nfa_with_alphabet.alphabet.get_alphabet_symbols() == alphabet.get_alphabet_symbols()


def test_resolve_alphabet():
    nfa = mata_nfa.Nfa(3)
    nfa.add_transition(0, 1, 1)
    nfa.add_transition(1, 2, 2)

    # No explicit alphabet, no self.alphabet: falls back to the symbols used on the transitions.
    resolved = nfa.resolve_alphabet()
    assert resolved.get_alphabet_symbols() == {1, 2}

    # self.alphabet takes over once set.
    alphabet = alphabets.OnTheFlyAlphabet.for_symbol_names(["a", "b"])
    nfa_with_alphabet = mata_nfa.Nfa(3, alphabet)
    assert nfa_with_alphabet.resolve_alphabet().get_alphabet_symbols() == alphabet.get_alphabet_symbols()

    # An explicit alphabet takes precedence over self.alphabet.
    explicit_alphabet = alphabets.IntAlphabet()
    assert isinstance(nfa_with_alphabet.resolve_alphabet(explicit_alphabet), alphabets.IntAlphabet)


def test_get_symbols_to_work_with():
    nfa = mata_nfa.Nfa(3)
    nfa.add_transition(0, 1, 1)
    nfa.add_transition(1, 2, 2)
    assert nfa.get_symbols_to_work_with() == {1, 2}

    explicit_alphabet = alphabets.EnumAlphabet({5, 6, 7})
    assert nfa.get_symbols_to_work_with(explicit_alphabet) == {5, 6, 7}


def test_get_words():
    nfa = mata_nfa.Nfa(3)
    nfa.make_initial_state(0)
    nfa.make_final_state(2)
    nfa.add_transition(0, 1, 1)
    nfa.add_transition(1, 2, 2)
    assert nfa.get_words(5) == {(1, 2)}


@pytest.mark.skipif(
    not mata_utils.HAS_GENERATOR_SUPPORT,
    reason="get_words_lazy() needs a standard library implementing std::generator",
)
def test_get_words_lazy():
    nfa = mata_nfa.Nfa(3)
    nfa.make_initial_state(0)
    nfa.make_final_state(2)
    nfa.add_transition(0, 1, 1)
    nfa.add_transition(1, 2, 2)
    assert set(nfa.get_words_lazy(5)) == nfa.get_words(5)

    # get_words_lazy() must stay usable (not hang) on an infinite language with the default unbounded max_length,
    #  unlike get_words() with an unbounded max_length would.
    cyclic = mata_nfa.Nfa(1)
    cyclic.make_initial_state(0)
    cyclic.make_final_state(0)
    cyclic.add_transition(0, 0, 0)
    first_words = []
    for word in cyclic.get_words_lazy():
        first_words.append(word)
        if len(first_words) == 3:
            break
    assert first_words == [(), (0,), (0, 0)]


@pytest.mark.skipif(
    mata_utils.HAS_GENERATOR_SUPPORT,
    reason="get_words_lazy() only fails without a standard library implementing std::generator",
)
def test_get_words_lazy_without_generator_support():
    nfa = mata_nfa.Nfa(3)
    nfa.make_initial_state(0)
    nfa.make_final_state(2)
    nfa.add_transition(0, 1, 1)
    nfa.add_transition(1, 2, 2)
    with pytest.raises(RuntimeError):
        next(iter(nfa.get_words_lazy(5)))


def test_transition_hashing():
    """Tests that transitions can be used in sets and as dictionary keys."""
    first = mata_nfa.Transition(1, 2, 3)
    second = mata_nfa.Transition(1, 2, 3)
    other = mata_nfa.Transition(1, 2, 4)

    assert first == second
    assert hash(first) == hash(second)
    assert first != other
    # Spelled out rather than as `first == second`: this checks the `__ne__` derived from `__eq__`.
    assert (first != second) is False

    assert len({first, second, other}) == 2

    mapping = {first: "a", other: "b"}
    mapping[second] = "c"
    assert mapping[first] == "c"
    assert mapping[other] == "b"
    assert len(mapping) == 2


def test_transitions_as_arrays_match_iterate(prepare_automaton_a):
    """The columnar export holds exactly the transitions of `iterate()`, in the same order, as int64 arrays."""
    aut = prepare_automaton_a()
    sources, symbols, targets = aut.transitions_as_arrays()
    assert (sources.typecode, symbols.typecode, targets.typecode) == ("q", "q", "q")
    assert list(zip(sources, symbols, targets)) == [(t.source, t.symbol, t.target) for t in aut.iterate()]

    empty_arrays = mata_nfa.Nfa(3).transitions_as_arrays()
    assert [len(array) for array in empty_arrays] == [0, 0, 0]


def test_to_dataframe_keeps_int64_columns(fa_one_divisible_by_two):
    df = fa_one_divisible_by_two.to_dataframe()
    assert list(df.columns) == ["source", "symbol", "target"]
    assert [str(dtype) for dtype in df.dtypes] == ["int64", "int64", "int64"]


def test_pickle_round_trip(prepare_automaton_a):
    """Pickling keeps the states, the initial and final states, the transitions and the label."""
    import pickle

    aut = prepare_automaton_a()
    aut.add_new_state()  # An isolated state must survive as well.
    aut.label = ["automaton", "a"]
    restored = pickle.loads(pickle.dumps(aut))
    assert restored.num_of_states() == aut.num_of_states()
    assert restored.initial_states == aut.initial_states
    assert restored.final_states == aut.final_states
    assert restored.delta == aut.delta
    assert restored.label == aut.label
    restored.add_transition(0, ord("z"), 0)
    assert not aut.has_transition(0, ord("z"), 0)

    empty = pickle.loads(pickle.dumps(mata_nfa.Nfa()))
    assert empty.num_of_states() == 0 and empty.get_num_of_transitions() == 0


def test_pickle_label_referring_to_the_automaton(prepare_automaton_a):
    """A label that refers back to the automaton round-trips to the restored automaton."""
    import pickle

    aut = prepare_automaton_a()
    aut.label = aut
    restored = pickle.loads(pickle.dumps(aut))
    assert restored.label is restored
    assert restored.delta == aut.delta


def test_pickle_refuses_an_unpicklable_alphabet():
    """An attached alphabet is pickled with the automaton, so an alphabet that cannot be pickled raises."""
    import pickle

    aut = mata_nfa.Nfa(1, alphabet=alphabets.OnTheFlyAlphabet.from_symbol_map({"a": 0}))
    with pytest.raises(TypeError):
        pickle.dumps(aut)


def _summarise_nfa(aut):
    return (
        aut.num_of_states(),
        aut.get_num_of_transitions(),
        aut.initial_states,
        aut.final_states,
    )


def test_nfa_passes_to_a_multiprocessing_worker(prepare_automaton_a):
    """`multiprocessing` pickles the automaton into the worker."""
    import multiprocessing

    aut = prepare_automaton_a()
    with multiprocessing.get_context("spawn").Pool(processes=1) as pool:
        assert pool.apply(_summarise_nfa, (aut,)) == _summarise_nfa(aut)
