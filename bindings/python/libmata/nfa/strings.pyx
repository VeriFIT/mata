from enum import IntEnum

cimport libmata.nfa.nfa as mata_nfa
cimport libmata.nft.nft as mata_nft
cimport libmata.nfa.strings as mata_strings
cimport libmata.alphabets as alph

from libcpp.map cimport map as cmap
from libcpp.memory cimport shared_ptr, make_shared, unique_ptr
from libcpp.optional cimport optional
from libcpp.pair cimport pair
from libcpp.string cimport string
from libcpp.unordered_map cimport unordered_map as umap

from cython.operator import dereference, postincrement as postinc

from libmata.nfa.strings cimport CSegmentation, CShortestWordsMap
from libmata.nfa.nfa cimport CTrans, CNfa, State, StateSet
from libmata.nft.nft cimport CNft
from libmata.alphabets cimport CAlphabet

cdef class Segmentation:
    """Wrapper over Segmentation."""

    cdef CSegmentation* thisptr
    # `CSegmentation` stores `const SegNfa&` and reads it lazily in `get_segments()`. Holding the Python
    #  `Nfa` alive would not be enough either, because it can still be mutated in between, so the
    #  segmentation works on its own copy.
    cdef shared_ptr[CNfa] owned_automaton

    def __cinit__(self, mata_nfa.Nfa aut, cset[Symbol] symbols):
        """Compute segmentation.

        :param aut: Segment automaton to compute epsilon depths for.
        :param symbol: Symbol to execute segmentation for.
        """
        self.owned_automaton = make_shared[CNfa](dereference(aut.thisptr))
        self.thisptr = new CSegmentation(dereference(self.owned_automaton), symbols)

    def __dealloc__(self):
        del self.thisptr

    def get_epsilon_depths(self):
        """Get segmentation depths for ε-transitions.

        :return: Map of depths to lists of ε-transitions.
        """
        cdef umap[size_t, vector[CTrans]] c_epsilon_transitions = self.thisptr.get_epsilon_depths()
        result = {}
        for epsilon_depth_pair in c_epsilon_transitions:
            for trans in epsilon_depth_pair.second:
                if epsilon_depth_pair.first not in result:
                    result[epsilon_depth_pair.first] = []

                result[epsilon_depth_pair.first].append(mata_nfa.Transition(trans.source, trans.symbol, trans.target))

        return result

    def get_segments(self):
        """Get segment automata.

        :return: A vector of segments for the segment automaton in the order from the left (initial state in segment
                 automaton) to the right (final states of segment automaton).
        """
        return _wrap_segments(self.thisptr.get_segments())

    def get_untrimmed_segments(self):
        """Get raw (untrimmed) segment automata.

        :return: A vector of segments for the segment automaton in the order from the left (initial state in segment
                 automaton) to the right (final states of segment automaton) without trimming (the states are the
                 same as in the original automaton).
        """
        return _wrap_segments(self.thisptr.get_untrimmed_segments())


cdef list _wrap_segments(const vector[CNfa]& c_segments):
    """Wrap each segment in an `Nfa` holding one copy of it, with its alphabet."""
    cdef const CNfa* c_segment_data = c_segments.const_data()
    cdef size_t i
    segments = []
    for i in range(c_segments.size()):
        segment = mata_nfa.Nfa.__new__(mata_nfa.Nfa)
        (<mata_nfa.Nfa>segment).thisptr = make_shared[CNfa](c_segment_data[i])
        segments.append(segment)
    return segments


cdef class ShortestWordsMap:
    """Class mapping states to the shortest words accepted by languages of the states."""

    cdef CShortestWordsMap* thisptr

    def __cinit__(self, mata_nfa.Nfa aut):
        """Maps states in `aut` to shortest words accepted by languages of the states.

        :param aut: Automaton to compute shortest words for.
        """
        self.thisptr = new CShortestWordsMap(dereference(aut.thisptr.get()))

    def __dealloc__(self):
        del self.thisptr

    def get_shortest_words_from(self, states):
        """Gets shortest words for the given `states` (a single state, or an iterable of states).

        :return: Set of shortest words.
        """
        cdef cset[vector[Symbol]] result
        cdef vector[State] c_states_vec
        if isinstance(states, int):
            result = self.thisptr.get_shortest_words_from(<State>states)
        else:
            c_states_vec = sorted(states)
            result = self.thisptr.get_shortest_words_from(StateSet(c_states_vec))
        return {tuple(word) for word in result}

cdef _wrap_noodle_segment(mata_strings.CNoodleSegment& c_segment, dict wrapped, dict previous = None):
    """Wrap a trimmed copy of `c_segment`, once per (automaton, initial state) in `wrapped`.

    Noodles share segments: the copy is made once per call and the same `Nfa` returned for every occurrence. A lazy
    noodlification passes the wrappers of the previous noodle as `previous` instead of keeping those of all noodles.
    """
    key = (<size_t>c_segment.automaton.get(), c_segment.initial)
    segment = wrapped.get(key)
    if segment is None and previous is not None:
        segment = previous.get(key)
        if segment is not None:
            wrapped[key] = segment
    if segment is None:
        segment = mata_nfa.Nfa()
        (<mata_nfa.Nfa>segment).thisptr = make_shared[CNfa](c_segment.to_nfa())
        wrapped[key] = segment
    return segment


def noodlify(mata_nfa.Nfa aut, Symbol symbol, include_empty = False):
    """Create noodles from segment automaton.

    Segment automaton is a chain of finite automata (segments) connected via ε-transitions.
    A noodle is a copy of the segment automaton with exactly one ε-transition between each two consecutive segments.

    :param: mata_nfa.Nfa aut: Segment automaton to noodlify.
    :param: Symbol epsilon: Epsilon symbol to noodlify for.
    :param: bool include_empty: Whether to also include empty noodles.
    :return: List of automata: A list of all (non-empty) noodles.
    """
    noodle_segments = []
    wrapped = {}
    cdef CNfa* c_aut = aut.thisptr.get()
    cdef Symbol c_symbol = symbol
    cdef bool c_include_empty = include_empty
    cdef vector[mata_strings.CNoodle] c_noodle_segments
    with nogil:
        c_noodle_segments = mata_strings.c_noodlify(dereference(c_aut), c_symbol, c_include_empty)
    for c_noodle in c_noodle_segments:
        noodle = []
        for c_noodle_segment in c_noodle:
            noodle.append(_wrap_noodle_segment(c_noodle_segment, wrapped))

        noodle_segments.append(noodle)

    return noodle_segments

def get_shortest_words(mata_nfa.Nfa nfa):
    """Returns set of the shortest words accepted by the automaton."""
    cdef cset[vector[Symbol]] shortest
    shortest = mata_strings.c_get_shortest_words(dereference(nfa.thisptr.get()))
    result = []
    cdef cset[vector[Symbol]].iterator it = shortest.begin()
    cdef cset[vector[Symbol]].iterator end = shortest.end()
    while it != end:
        short = dereference(it)
        result.append(short)
        postinc(it)
    return result

def noodlify_for_equation(left_side_automata: list, mata_nfa.Nfa right_side_automaton, include_empty = False, params = None):
    """Create noodles for equation.

    Segment automaton is a chain of finite automata (segments) connected via ε-transitions.
    A noodle is a copy of the segment automaton with exactly one ε-transition between each two consecutive segments.

    Mata cannot work with equations, queries etc. Hence, we compute the noodles for the equation, but represent
     the equation in a way that libMata understands. The left side automata represent the left side of the equation
     and the right automaton represents the right side of the equation. To create noodles, we need a segment automaton
     representing the intersection. That can be achieved by computing a product of both sides. First, the left side
     has to be concatenated over an epsilon transition into a single automaton to compute the intersection on, though.

    :param: list[mata_nfa.Nfa] aut: Segment automata representing the left side of the equation to noodlify.
    :param: mata_nfa.Nfa aut: Segment automaton representing the right side of the equation to noodlify.
    :param: bool include_empty: Whether to also include empty noodles.
    :param: dict params: Additional parameters for the noodlification:

        - "reduce": "false", "forward", "backward", "bidirectional"; Execute forward, backward or bidirectional simulation
          minimization before noodlification. When "reduce" is set, the caller's left-side automata are not mutated.

    :return: List of automata: A list of all (non-empty) noodles.
    """
    cdef umap[string, string] c_params = mata_nfa.encode_params(params or {})
    # When reducing, the C++ side unifies the initial and final states of the left side automata in place; pass it
    #  copies instead. `lhs_copies` keeps the copies alive while C++ holds their raw pointers. The casts are checked
    #  (`<Nfa?>`): an unchecked one turned any foreign element of the list, `None` included, into a wild pointer.
    copy_lhs = _unifies_left_side(c_params)
    lhs_copies = []
    cdef vector[CNfa*] c_left_side_automata
    for lhs_aut in left_side_automata:
        if not isinstance(lhs_aut, mata_nfa.Nfa):
            raise TypeError("left_side_automata must contain only Nfa objects")
        if copy_lhs:
            lhs_aut = (<mata_nfa.Nfa?>lhs_aut).__copy__()
            lhs_copies.append(lhs_aut)
        c_left_side_automata.push_back((<mata_nfa.Nfa?>lhs_aut).thisptr.get())

    noodle_segments = []
    wrapped = {}
    cdef vector[mata_strings.CNoodle] c_noodle_segments = mata_strings.c_noodlify_for_equation(
        c_left_side_automata, dereference(right_side_automaton.thisptr.get()), include_empty, c_params
    )
    for c_noodle in c_noodle_segments:
        noodle = []
        for c_noodle_segment in c_noodle:
            noodle.append(_wrap_noodle_segment(c_noodle_segment, wrapped))

        noodle_segments.append(noodle)

    return noodle_segments

cdef bool _unifies_left_side(const umap[string, string]& c_params):
    """Whether `noodlify_for_equation()` unifies the left side automata in place for these encoded parameters.

    Decided on the map passed to C++, with the C++ rule (`unify_left_side()`), so `str` and `bytes` keys and values
    are treated alike.
    """
    cdef string reduce_key = b"reduce"
    if c_params.count(reduce_key) == 0:
        return False
    cdef string value = c_params.at(reduce_key)
    return value == b"forward" or value == b"backward" or value == b"bidirectional"


cdef list _wrap_noodle_with_epsilons_counter(
    mata_strings.CNoodleWithEpsilonsCounter& c_noodle, dict wrapped, dict previous = None
):
    return [
        (_wrap_noodle_segment(c_segment_with_counter.first, wrapped, previous), list(c_segment_with_counter.second))
        for c_segment_with_counter in c_noodle
    ]


cdef _wrap_noodles_with_epsilons_counter(vector[mata_strings.CNoodleWithEpsilonsCounter]& c_noodles):
    wrapped = {}
    return [_wrap_noodle_with_epsilons_counter(c_noodle, wrapped) for c_noodle in c_noodles]


def noodlify_mult_eps(mata_nfa.Nfa aut, epsilons, include_empty = False):
    """Create noodles from segment automaton `aut`, for multiple epsilon symbols `epsilons`.

    :param mata_nfa.Nfa aut: Segment automaton to noodlify.
    :param epsilons: Epsilon symbols to noodlify for.
    :param bool include_empty: Whether to also include empty noodles.
    :return: A list of noodles, each a list of (segment, visited-epsilons-counter-vector) pairs.
    """
    cdef cset[Symbol] c_epsilons = epsilons
    cdef CNfa* c_aut = aut.thisptr.get()
    cdef bool c_include_empty = include_empty
    cdef vector[mata_strings.CNoodleWithEpsilonsCounter] c_noodles
    with nogil:
        c_noodles = mata_strings.c_noodlify_mult_eps(dereference(c_aut), c_epsilons, c_include_empty)
    return _wrap_noodles_with_epsilons_counter(c_noodles)


cdef shared_ptr[CNfa] _unification_input(mata_nfa.Nfa aut):
    """Return `aut` for a C++ noodlification that unifies the initial and final states of its inputs in place.

    Automata that the unification would change are copied, so that the call, which runs without the GIL, never writes
    an automaton shared with the caller or with concurrent calls.
    """
    cdef CNfa* c_aut = aut.thisptr.get()
    if c_aut.initial.size() > 1 or c_aut.final.size() > 1:
        return make_shared[CNfa](dereference(c_aut))
    return aut.thisptr


def noodlify_for_equation_sides(left_side_automata, right_side_automata, include_empty = False, params = None):
    """Create noodles for an equation given as sequences of automata on both sides.

    :param left_side_automata: Segment automata representing the left side of the equation to noodlify.
    :param right_side_automata: Segment automata representing the right side of the equation to noodlify.
    :param bool include_empty: Whether to also include empty noodles.
    :param dict params: Additional parameters for the noodlification (see `noodlify_for_equation`).
    :return: A list of noodles, each a list of (segment, visited-epsilons-counter-vector) pairs.
    """
    cdef vector[shared_ptr[CNfa]] c_left_side_automata
    cdef vector[shared_ptr[CNfa]] c_right_side_automata
    for lhs_aut in left_side_automata:
        c_left_side_automata.push_back(_unification_input(lhs_aut))
    for rhs_aut in right_side_automata:
        c_right_side_automata.push_back(_unification_input(rhs_aut))
    params = params or {}
    cdef umap[string, string] c_params = mata_nfa.encode_params(params)
    cdef bool c_include_empty = include_empty
    cdef vector[mata_strings.CNoodleWithEpsilonsCounter] c_noodles
    with nogil:
        c_noodles = mata_strings.c_noodlify_for_equation_sides(
            c_left_side_automata, c_right_side_automata, c_include_empty, c_params
        )
    return _wrap_noodles_with_epsilons_counter(c_noodles)


def noodlify_for_transducer(
    mata_nft.Nft nft, input_automata, output_automata, reduce_intersection = True, use_homomorphic_heuristic = True
):
    """Create noodles for a transducer applied between `input_automata` and `output_automata`.

    :param mata_nft.Nft nft: Transducer to noodlify.
    :param input_automata: Sequence of automata for the input tapes.
    :param output_automata: Sequence of automata for the output tapes.
    :return: A list of noodles, each a list of (transducer, input_aut, input_index, output_aut, output_index) tuples.
    """
    cdef shared_ptr[CNft] c_nft = (<mata_nft.Nft>nft).thisptr
    cdef vector[shared_ptr[CNfa]] c_input_automata
    cdef vector[shared_ptr[CNfa]] c_output_automata
    for input_aut in input_automata:
        c_input_automata.push_back(_unification_input(input_aut))
    for output_aut in output_automata:
        c_output_automata.push_back(_unification_input(output_aut))
    cdef bool c_reduce_intersection = reduce_intersection
    cdef bool c_use_homomorphic_heuristic = use_homomorphic_heuristic
    cdef vector[mata_strings.CTransducerNoodle] c_noodles
    with nogil:
        c_noodles = mata_strings.c_noodlify_for_transducer(
            c_nft, c_input_automata, c_output_automata, c_reduce_intersection, c_use_homomorphic_heuristic
        )
    return [_wrap_transducer_noodle(c_noodle) for c_noodle in c_noodles]


cdef list _wrap_transducer_noodle(mata_strings.CTransducerNoodle& c_noodle):
    noodle = []
    cdef size_t i
    for i in range(c_noodle.size()):
        transducer = mata_nft.Nft.__new__(mata_nft.Nft)
        (<mata_nft.Nft>transducer).thisptr = c_noodle[i].transducer
        input_aut = mata_nfa.Nfa()
        (<mata_nfa.Nfa>input_aut).thisptr = c_noodle[i].input_aut
        output_aut = mata_nfa.Nfa()
        (<mata_nfa.Nfa>output_aut).thisptr = c_noodle[i].output_aut
        noodle.append((transducer, input_aut, c_noodle[i].input_index, output_aut, c_noodle[i].output_index))
    return noodle


class NoodleOrder(IntEnum):
    """The order in which the `noodlify_*_lazy()` functions emit the noodles.

    The search is depth-first over the segments and orders the candidates for the next segment at every node, so the
    size orders are greedy: the candidate ranked first leads to the next noodle, not necessarily to the best one.
    """
    Forward = <int>mata_strings.NoodleOrderForward
    """The order of the list-returning functions."""
    Reverse = <int>mata_strings.NoodleOrderReverse
    """The reverse of the `Forward` search order. A noodle finished more than once can differ in position from the reverse of `Forward`."""
    SmallestFirst = <int>mata_strings.NoodleOrderSmallestFirst
    """The candidate whose segment has the fewest states first, ties in the forward order."""
    LargestFirst = <int>mata_strings.NoodleOrderLargestFirst
    """The candidate whose segment has the most states first, ties in the forward order."""
    Random = <int>mata_strings.NoodleOrderRandom
    """The candidates of every node shuffled by a generator seeded with `seed`."""


cdef mata_strings.CNoodleOrder _c_noodle_order(order, seed):
    cdef mata_strings.CNoodleOrder c_order
    c_order.kind = <mata_strings.CNoodleOrderKind><int>NoodleOrder(order)
    c_order.seed = seed
    return c_order


cdef class _LazyNoodles:
    """Iterator over the noodles of `noodlify_lazy()` and `noodlify_for_equation_lazy()`.

    Consecutive noodles share the `Nfa` of a segment they share; the wrappers of older noodles are not kept, so the
    memory is bounded by the current noodle and the search instead of all noodles. The search runs without the GIL;
    `next()` from a second thread while it runs raises `RuntimeError`.
    """
    cdef mata_strings.CLazyNoodleGenerator* it
    cdef dict previous
    cdef bint busy

    def __dealloc__(self):
        del self.it

    def __iter__(self):
        return self

    def __next__(self):
        cdef mata_strings.CNoodle c_noodle
        cdef bint exhausted
        if self.busy:
            raise RuntimeError("a noodlify_*_lazy() iterator cannot be advanced from two threads at once")
        self.busy = True
        try:
            with nogil:
                exhausted = self.it.done()
                if not exhausted:
                    c_noodle = self.it.next()
        finally:
            self.busy = False
        if exhausted:
            raise StopIteration
        wrapped = {}
        noodle = [_wrap_noodle_segment(c_segment, wrapped, self.previous) for c_segment in c_noodle]
        self.previous = wrapped
        return noodle


cdef _LazyNoodles _lazy_noodles(mata_strings.CLazyNoodleGenerator* it):
    cdef unique_ptr[mata_strings.CLazyNoodleGenerator] owned_it = unique_ptr[mata_strings.CLazyNoodleGenerator](it)
    cdef _LazyNoodles noodles = _LazyNoodles.__new__(_LazyNoodles)
    noodles.previous = {}
    noodles.busy = False
    noodles.it = owned_it.release()
    return noodles


cdef class _LazyNoodlesWithEpsilonsCounter:
    """Iterator over the noodles of `noodlify_mult_eps_lazy()` and `noodlify_for_equation_sides_lazy()`; see
    `_LazyNoodles`."""
    cdef mata_strings.CLazyNoodleWithEpsilonsCounterGenerator* it
    cdef dict previous
    cdef bint busy
    cdef object before_advance

    def _before_advance_for_tests(self, hook):
        self.before_advance = hook

    def __dealloc__(self):
        del self.it

    def __iter__(self):
        return self

    def __next__(self):
        cdef mata_strings.CNoodleWithEpsilonsCounter c_noodle
        cdef bint exhausted
        if self.busy:
            raise RuntimeError("a noodlify_*_lazy() iterator cannot be advanced from two threads at once")
        self.busy = True
        try:
            if self.before_advance is not None:
                self.before_advance()
            with nogil:
                exhausted = self.it.done()
                if not exhausted:
                    c_noodle = self.it.next()
        finally:
            self.busy = False
        if exhausted:
            raise StopIteration
        wrapped = {}
        noodle = _wrap_noodle_with_epsilons_counter(c_noodle, wrapped, self.previous)
        self.previous = wrapped
        return noodle


cdef _LazyNoodlesWithEpsilonsCounter _lazy_noodles_with_epsilons_counter(
    mata_strings.CLazyNoodleWithEpsilonsCounterGenerator* it
):
    cdef unique_ptr[mata_strings.CLazyNoodleWithEpsilonsCounterGenerator] owned_it = unique_ptr[
        mata_strings.CLazyNoodleWithEpsilonsCounterGenerator
    ](it)
    cdef _LazyNoodlesWithEpsilonsCounter noodles = _LazyNoodlesWithEpsilonsCounter.__new__(
        _LazyNoodlesWithEpsilonsCounter
    )
    noodles.previous = {}
    noodles.busy = False
    noodles.it = owned_it.release()
    return noodles


cdef class _LazyTransducerNoodles:
    """Iterator over the noodles of `noodlify_for_transducer_lazy()`; see `_LazyNoodles`."""
    cdef mata_strings.CLazyTransducerNoodleGenerator* it
    cdef bint busy

    def __dealloc__(self):
        del self.it

    def __iter__(self):
        return self

    def __next__(self):
        cdef mata_strings.CTransducerNoodle c_noodle
        cdef bint exhausted
        if self.busy:
            raise RuntimeError("a noodlify_*_lazy() iterator cannot be advanced from two threads at once")
        self.busy = True
        try:
            with nogil:
                exhausted = self.it.done()
                if not exhausted:
                    c_noodle = self.it.next()
        finally:
            self.busy = False
        if exhausted:
            raise StopIteration
        return _wrap_transducer_noodle(c_noodle)


def noodlify_lazy(mata_nfa.Nfa aut, Symbol symbol, include_empty = False, order = NoodleOrder.Forward, seed = 0):
    """Emit the noodles of `noodlify()` one at a time.

    Construction prepares the first noodle, even if the caller never calls `next()`; later pulls search for subsequent
    noodles. Equation-product and transducer-composition variants also perform that work during construction. Only the
    current noodle and the search are kept in memory instead of all noodles. The automaton is copied in the call, so it
    may be released right after it.

    Raises `RuntimeError` when mata was built with a standard library that does not implement `std::generator`.

    :param mata_nfa.Nfa aut: Segment automaton to noodlify.
    :param Symbol symbol: Epsilon symbol to noodlify for.
    :param bool include_empty: Whether to also include empty noodles.
    :param NoodleOrder order: The order of the noodles.
    :param int seed: The seed of `NoodleOrder.Random`.
    :return: Iterator over the noodles, each a list of segment automata.
    """
    cdef CNfa* c_aut = aut.thisptr.get()
    cdef bool c_include_empty = include_empty
    cdef mata_strings.CNoodleOrder c_order = _c_noodle_order(order, seed)
    cdef mata_strings.CLazyNoodleGenerator* it
    with nogil:
        it = mata_strings.c_noodlify_lazy_ptr(dereference(c_aut), symbol, c_include_empty, c_order)
    return _lazy_noodles(it)


def noodlify_mult_eps_lazy(mata_nfa.Nfa aut, epsilons, include_empty = False, order = NoodleOrder.Forward, seed = 0):
    """Emit the noodles of `noodlify_mult_eps()` one at a time; see `noodlify_lazy()`.

    Deduplication retains a key for each distinct emitted noodle that omits an epsilon-only segment, so memory can
    grow with the number of results.

    :return: Iterator over the noodles, each a list of (segment, visited-epsilons-counter-vector) pairs.
    """
    cdef cset[Symbol] c_epsilons = epsilons
    cdef CNfa* c_aut = aut.thisptr.get()
    cdef bool c_include_empty = include_empty
    cdef mata_strings.CNoodleOrder c_order = _c_noodle_order(order, seed)
    cdef mata_strings.CLazyNoodleWithEpsilonsCounterGenerator* it
    with nogil:
        it = mata_strings.c_noodlify_mult_eps_lazy_ptr(dereference(c_aut), c_epsilons, c_include_empty, c_order)
    return _lazy_noodles_with_epsilons_counter(it)


def noodlify_for_equation_lazy(
    left_side_automata: list,
    mata_nfa.Nfa right_side_automaton,
    include_empty = False,
    params = None,
    order = NoodleOrder.Forward,
    seed = 0,
):
    """Emit the noodles of `noodlify_for_equation()` one at a time; see `noodlify_lazy()`.

    The automata of the sides are kept alive by the iterator and read as the noodles are taken. As
    `noodlify_for_equation()`, the call unifies the initial and final states of the left side automata in place when
    reducing, so the left side automata are copied then.

    :return: Iterator over the noodles, each a list of segment automata.
    """
    cdef umap[string, string] c_params = mata_nfa.encode_params(params or {})
    # As noodlify_for_equation(): the C++ side unifies the left side automata in place when reducing, so pass it
    #  copies then. Decided on the encoded map, so `bytes` parameters are treated as `str` ones.
    copy_lhs = _unifies_left_side(c_params)
    cdef vector[shared_ptr[CNfa]] c_left_side_automata
    for lhs_aut in left_side_automata:
        if not isinstance(lhs_aut, mata_nfa.Nfa):
            raise TypeError("left_side_automata must contain only Nfa objects")
        if copy_lhs:
            c_left_side_automata.push_back(make_shared[CNfa](dereference((<mata_nfa.Nfa>lhs_aut).thisptr)))
        else:
            c_left_side_automata.push_back((<mata_nfa.Nfa>lhs_aut).thisptr)
    cdef bool c_include_empty = include_empty
    cdef mata_strings.CNoodleOrder c_order = _c_noodle_order(order, seed)
    cdef mata_strings.CLazyNoodleGenerator* it
    with nogil:
        it = mata_strings.c_noodlify_for_equation_lazy_ptr(
            c_left_side_automata, (<mata_nfa.Nfa>right_side_automaton).thisptr, c_include_empty, c_params, c_order
        )
    return _lazy_noodles(it)


def noodlify_for_equation_sides_lazy(
    left_side_automata, right_side_automata, include_empty = False, params = None, order = NoodleOrder.Forward, seed = 0
):
    """Emit the noodles of `noodlify_for_equation_sides()` one at a time; see `noodlify_lazy()`.

    The automata of the sides are kept alive by the iterator and read as the noodles are taken; they are not
    modified. Deduplication retains a key for each distinct emitted noodle that omits an epsilon-only segment, so
    memory can grow with the number of results.

    :return: Iterator over the noodles, each a list of (segment, visited-epsilons-counter-vector) pairs.
    """
    cdef vector[shared_ptr[CNfa]] c_left_side_automata
    cdef vector[shared_ptr[CNfa]] c_right_side_automata
    for lhs_aut in left_side_automata:
        c_left_side_automata.push_back(_unification_input(lhs_aut))
    for rhs_aut in right_side_automata:
        c_right_side_automata.push_back(_unification_input(rhs_aut))
    params = params or {}
    cdef umap[string, string] c_params = mata_nfa.encode_params(params)
    cdef bool c_include_empty = include_empty
    cdef mata_strings.CNoodleOrder c_order = _c_noodle_order(order, seed)
    cdef mata_strings.CLazyNoodleWithEpsilonsCounterGenerator* it
    with nogil:
        it = mata_strings.c_noodlify_for_equation_sides_lazy_ptr(
            c_left_side_automata, c_right_side_automata, c_include_empty, c_params, c_order
        )
    return _lazy_noodles_with_epsilons_counter(it)


def noodlify_for_transducer_lazy(
    mata_nft.Nft nft,
    input_automata,
    output_automata,
    reduce_intersection = True,
    use_homomorphic_heuristic = True,
    order = NoodleOrder.Forward,
    seed = 0,
):
    """Emit the noodles of `noodlify_for_transducer()` one at a time; see `noodlify_lazy()`.

    The composition with the transducer is computed during construction; the inputs are kept alive by the iterator
    and not modified. Deduplication retains a key for each distinct emitted noodle that omits an epsilon-only segment,
    so memory can grow with the number of results.

    :return: Iterator over the noodles, each a list of (transducer, input_aut, input_index, output_aut, output_index)
        tuples.
    """
    cdef shared_ptr[CNft] c_nft = (<mata_nft.Nft>nft).thisptr
    cdef vector[shared_ptr[CNfa]] c_input_automata
    cdef vector[shared_ptr[CNfa]] c_output_automata
    for input_aut in input_automata:
        c_input_automata.push_back(_unification_input(input_aut))
    for output_aut in output_automata:
        c_output_automata.push_back(_unification_input(output_aut))
    cdef bool c_reduce_intersection = reduce_intersection
    cdef bool c_use_homomorphic_heuristic = use_homomorphic_heuristic
    cdef mata_strings.CNoodleOrder c_order = _c_noodle_order(order, seed)
    cdef mata_strings.CLazyTransducerNoodleGenerator* it
    with nogil:
        it = mata_strings.c_noodlify_for_transducer_lazy_ptr(
            c_nft, c_input_automata, c_output_automata, c_reduce_intersection, c_use_homomorphic_heuristic, c_order
        )
    cdef unique_ptr[mata_strings.CLazyTransducerNoodleGenerator] owned_it = unique_ptr[
        mata_strings.CLazyTransducerNoodleGenerator
    ](it)
    cdef _LazyTransducerNoodles noodles = _LazyTransducerNoodles.__new__(_LazyTransducerNoodles)
    noodles.it = owned_it.release()
    return noodles


def process_eps_map(eps_cnt: dict[int, int]) -> list[int]:
    """Process an epsilon count map to a sequence of values (sorted by key, descending)."""
    cdef cmap[Symbol, unsigned] c_eps_cnt = eps_cnt
    cdef vector[unsigned] result = mata_strings.c_process_eps_map(c_eps_cnt)
    return list(result)


def get_words_of_lengths(mata_nft.Nft nft, lengths: list[int]) -> list[list[Symbol]] | None:
    """Get the accepting words for each tape of `nft` with the specific `lengths`.

    :param mata_nft.Nft nft: Transducer whose accepting words we are looking for.
    :param lengths: The lengths of the words of each tape (size of `lengths` == number of levels of `nft`).
    :return: Either the resulting words of tapes, or `None` if such words of specific lengths do not exist.
    """
    cdef vector[unsigned] c_lengths = lengths
    cdef optional[vector[vector[Symbol]]] result = mata_strings.c_get_words_of_lengths(
        dereference((<mata_nft.Nft>nft).thisptr.get()), c_lengths
    )
    if not result.has_value():
        return None
    return [list(word) for word in result.value()]


def get_accepted_symbols(mata_nfa.Nfa nfa) -> set[Symbol]:
    """Get all the one-symbol words accepted by `nfa`."""
    cdef cset[Symbol] result = mata_strings.c_get_accepted_symbols(dereference(nfa.thisptr.get()))
    return {s for s in result}


def get_word_lengths(mata_nfa.Nfa aut) -> set[tuple[int, int]]:
    """Get the lengths of all words in `aut`.

    :return: Set of pairs `<u,v>`, where for each such a pair there is a word with length `u+k*v` for all `k`.
    """
    cdef cset[pair[int, int]] result = mata_strings.c_get_word_lengths(dereference(aut.thisptr.get()))
    return {(p.first, p.second) for p in result}


def is_lang_eps(mata_nfa.Nfa nfa) -> bool:
    """Checks if `nfa` accepts only the empty word."""
    return mata_strings.c_is_lang_eps(dereference(nfa.thisptr.get()))


class ReplaceMode(IntEnum):
    """How many occurrences of the regex/literal/symbol to replace, in order from left to right."""
    Single = <int>mata_strings.ReplaceModeSingle
    All = <int>mata_strings.ReplaceModeAll


cdef mata_strings.CReplaceMode _c_replace_mode(replace_mode):
    return <mata_strings.CReplaceMode><int>replace_mode


cdef mata_nft.Nft _wrap_nft(mata_nft.CNft c_nft):
    result = mata_nft.Nft.__new__(mata_nft.Nft)
    (<mata_nft.Nft>result).thisptr = make_shared[CNft](c_nft)
    return result


def reluctant_nfa(mata_nfa.Nfa nfa) -> mata_nfa.Nfa:
    """Modify a copy of `nfa` to remove outgoing transitions from final states.

    If `nfa` accepts the empty string, the returned NFA will accept only the empty string.
    """
    result = mata_nfa.Nfa()
    (<mata_nfa.Nfa>result).thisptr = make_shared[CNfa](
        mata_strings.c_reluctant_nfa(dereference(nfa.thisptr.get()))
    )
    return result


def create_identity(alph.Alphabet alphabet, num_of_levels: int = 2) -> mata_nft.Nft:
    """Create an identity transducer over `alphabet` with `num_of_levels` levels."""
    return _wrap_nft(mata_strings.c_create_identity(alphabet.as_base().get(), <size_t>num_of_levels))


def create_identity_with_single_symbol_replace(
    alph.Alphabet alphabet, Symbol from_symbol, replacement, replace_mode = ReplaceMode.All
) -> mata_nft.Nft:
    """Create an identity input/output transducer over `alphabet` with `from_symbol` replaced with `replacement`.

    :param replacement: Either a single symbol, or a word (list of symbols) to replace `from_symbol` with.
    :raises RuntimeError: If `alphabet` does not contain `from_symbol`.
    """
    cdef CAlphabet* c_alphabet = alphabet.as_base().get()
    cdef vector[Symbol] c_word
    if isinstance(replacement, int):
        return _wrap_nft(
            mata_strings.c_create_identity_with_single_symbol_replace_symbol(
                c_alphabet, from_symbol, <Symbol>replacement, _c_replace_mode(replace_mode)
            )
        )
    c_word = replacement
    return _wrap_nft(
        mata_strings.c_create_identity_with_single_symbol_replace_word(
            c_alphabet, from_symbol, c_word, _c_replace_mode(replace_mode)
        )
    )


def replace_reluctant_regex(
    regex_or_aut, replacement, alph.Alphabet alphabet, replace_mode = ReplaceMode.All, begin_marker = None
) -> mata_nft.Nft:
    """Create an NFT modelling a reluctant leftmost replace of `regex_or_aut` with `replacement`.

    :param regex_or_aut: Either a regex string, or a `mata_nfa.Nfa` for the words to replace. The automaton need not be
        deterministic, and its transitions under epsilon read nothing.
    :param replacement: The word (list of symbols) to replace with.
    :param alph.Alphabet alphabet: Alphabet over which to create the NFT.
    :param replace_mode: Whether to replace all, or just the leftmost, occurrence of `regex_or_aut`.
    :param begin_marker: Symbol to use internally as a begin marker. Defaults to `replace.BEGIN_MARKER`.
    """
    cdef CAlphabet* c_alphabet = alphabet.as_base().get()
    cdef vector[Symbol] c_replacement = replacement
    cdef Symbol c_begin_marker = mata_strings.CBEGIN_MARKER if begin_marker is None else <Symbol>begin_marker
    if isinstance(regex_or_aut, str):
        return _wrap_nft(
            mata_strings.c_replace_reluctant_regex_str(
                regex_or_aut.encode('utf-8'), c_replacement, c_alphabet, _c_replace_mode(replace_mode), c_begin_marker
            )
        )
    return _wrap_nft(
        mata_strings.c_replace_reluctant_regex_nfa(
            dereference((<mata_nfa.Nfa>regex_or_aut).thisptr.get()), c_replacement, c_alphabet,
            _c_replace_mode(replace_mode), c_begin_marker
        )
    )


def replace_reluctant_literal(
    literal, replacement, alph.Alphabet alphabet, replace_mode = ReplaceMode.All, end_marker = None
) -> mata_nft.Nft:
    """Create an NFT modelling a reluctant leftmost replace of `literal` with `replacement`."""
    cdef vector[Symbol] c_literal = literal
    cdef vector[Symbol] c_replacement = replacement
    cdef Symbol c_end_marker = mata_strings.CEND_MARKER if end_marker is None else <Symbol>end_marker
    return _wrap_nft(
        mata_strings.c_replace_reluctant_literal(
            c_literal, c_replacement, alphabet.as_base().get(), _c_replace_mode(replace_mode), c_end_marker
        )
    )


def replace_reluctant_single_symbol(
    Symbol from_symbol, replacement, alph.Alphabet alphabet, replace_mode = ReplaceMode.All
) -> mata_nft.Nft:
    """Create an NFT modelling a reluctant leftmost replace of `from_symbol` with `replacement`.

    :param replacement: Either a single symbol, or a word (list of symbols) to replace `from_symbol` with.
    :raises RuntimeError: If `alphabet` does not contain `from_symbol`.
    """
    cdef CAlphabet* c_alphabet = alphabet.as_base().get()
    cdef vector[Symbol] c_word
    if isinstance(replacement, int):
        return _wrap_nft(
            mata_strings.c_replace_reluctant_single_symbol_symbol(
                from_symbol, <Symbol>replacement, c_alphabet, _c_replace_mode(replace_mode)
            )
        )
    c_word = replacement
    return _wrap_nft(
        mata_strings.c_replace_reluctant_single_symbol_word(
            from_symbol, c_word, c_alphabet, _c_replace_mode(replace_mode)
        )
    )
