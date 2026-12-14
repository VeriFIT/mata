import copy
from enum import IntEnum
import shlex
import subprocess

from cpython.array cimport array, clone as array_clone
from libc.stdint cimport int64_t, uint8_t, uint64_t
from libcpp cimport bool
from libcpp.optional cimport make_optional
from libcpp.list cimport list as clist
from libcpp.memory cimport shared_ptr, make_shared, const_pointer_cast, static_pointer_cast
from libcpp.set cimport set as cset
from libcpp.string cimport string
from libcpp.unordered_map cimport unordered_map as umap
from libcpp.utility cimport pair
from libcpp.vector cimport vector

from cython.operator import dereference, postincrement as postinc, preincrement as preinc

cdef extern from *:
    """
    #include <utility>
    void __pyx_add_transitions_batch(mata::nfa::Delta& delta, std::vector<mata::nfa::Transition>& trans) {
        delta.add(std::move(trans));
    }
    """
    void __pyx_add_transitions_batch(CDelta&, vector[CTrans]&) except +

cdef extern from *:
    """
    #include <cstdint>
    static void __pyx_fill_transition_arrays(
        const mata::nfa::Delta& delta, int64_t* sources, int64_t* symbols, int64_t* targets
    ) {
        size_t i = 0;
        for (const mata::nfa::Transition& trans : delta.transitions()) {
            sources[i] = static_cast<int64_t>(trans.source);
            symbols[i] = static_cast<int64_t>(trans.symbol);
            targets[i] = static_cast<int64_t>(trans.target);
            ++i;
        }
    }
    """
    void __pyx_fill_transition_arrays(const CDelta&, int64_t*, int64_t*, int64_t*) noexcept

cimport libmata.nfa.nfa as mata_nfa
cimport libmata.alphabets as alph

from libmata.nfa.nfa cimport \
    Symbol, State, StateSet, StateRenaming, \
    CDelta, CRun, CTrans, CNfa, CSymbolPost, CSmallStateSet, CEPSILON, CMAX_STATE, CSTATE_BITS

from libmata.alphabets cimport CAlphabet, CConstAlphabet, CLazyWordGenerator
from libmata.utils cimport COrdVector, CBinaryRelation, BinaryRelation, CPairHash


cdef Symbol EPSILON = CEPSILON

#: Width of a state in bits that Mata was built with (CMake option MATA_STATE_BITS).
STATE_BITS = CSTATE_BITS
#: The "no state" sentinel; states are 0 to MAX_STATE - 1. Creating MAX_STATE or above raises OverflowError.
MAX_STATE = CMAX_STATE


def epsilon():
    return EPSILON


cdef list _targets_list(const CSmallStateSet& targets):
    """Copy the targets of a symbol post into a list."""
    cdef const State* data = targets.data()
    return [data[i] for i in range(targets.size())]


cdef list _symbol_posts_list(const CStatePost& state_post):
    """Copy the symbol posts of a state post, read in place, into a list of `SymbolPost`."""
    cdef CStatePost.const_iterator it = state_post.cbegin()
    symbol_posts = []
    while it != state_post.cend():
        symbol_posts.append(SymbolPost(dereference(it).symbol, _targets_list(dereference(it).targets)))
        preinc(it)
    return symbol_posts


cdef extern from *:
    """
    #include "mata/nfa/algorithms.hh"

    /* Cython emits __Pyx_CppExn2PyErr() for the declarations using the plain "except +". */
    static void __Pyx_CppExn2PyErr();

    /* Called while a C++ exception is being handled: return the message of an ExternalSolverNotFound, or nullptr
       after translating any other exception the way Cython translates it by default. The message is not copied, so
       nothing here can throw: what() stays valid while the exception is handled, which spans the whole translator. */
    static const char* mata_external_solver_not_found_message() {
        try {
            throw;
        } catch (const mata::nfa::algorithms::ExternalSolverNotFound& error) {
            return error.what();
        } catch (...) {
            __Pyx_CppExn2PyErr();
            return nullptr;
        }
    }
    """
    const char* mata_external_solver_not_found_message()


class ExternalSolverNotFound(RuntimeError):
    """Raised when no external SAT or QBF solver can be found or run for reduce() with "sat" or "qbf"."""


cdef void translate_mata_exception() except *:
    """Translate the C++ exception being handled into a Python one."""
    cdef const char* message = mata_external_solver_not_found_message()
    if message != NULL:
        raise ExternalSolverNotFound(message.decode("utf-8", "replace"))


cdef class _Version:
    # Declared in nfa.pxd.
    pass


cdef inline int _check_not_modified(_Version version, uint64_t start) except -1:
    """Raise if the automaton was modified since `start` was read: iterators and posts pointing into it may dangle."""
    if version.value != start:
        raise RuntimeError(
            "The automaton was modified during iteration; its transitions iterator is no longer valid."
        )
    return 0


cdef class Run:
    """Wrapper over the run in NFA."""
    cdef mata_nfa.CRun *thisptr

    def __cinit__(self):
        """Constructor of the transition

        :param State source: source state
        :param Symbol s: symbol
        :param State target: target state
        """
        self.thisptr = new mata_nfa.CRun()

    def __dealloc__(self):
        """Destructor"""
        if self.thisptr != NULL:
            del self.thisptr

    @property
    def word(self):
        return self.thisptr.word

    @word.setter
    def word(self, value):
        self.thisptr.word = value

    @property
    def path(self):
        return self.thisptr.path

    @path.setter
    def path(self, value):
        self.thisptr.path = value

cdef class Transition:
    """Wrapper over the transitions in NFA."""

    @property
    def source(self):
        """
        :return: source state of the transition
        """
        return self.thisptr.source

    @property
    def symbol(self):
        """
        :return: symbol for the transition
        """
        return self.thisptr.symbol

    @property
    def target(self):
        """
        :return: target state of the transition
        """
        return self.thisptr.target

    def __cinit__(self, State source=0, Symbol s=0, State target=0):
        """Constructor of the transition

        :param State source: source state
        :param Symbol s: symbol
        :param State target: target state
        """
        self.thisptr = CTrans(source, s, target)

    cdef copy_from(self, const CTrans& trans):
        """Copies the internals of trans into this transition

        :param CTrans trans: copied transition
        """
        self.thisptr.source = trans.source
        self.thisptr.symbol = trans.symbol
        self.thisptr.target = trans.target

    def __eq__(self, other):
        # Untyped: with `allow_none_for_extension_args` off, a typed parameter turns `trans == None`
        #  and `trans in [None, trans]` into a TypeError instead of False.
        if not isinstance(other, Transition):
            return NotImplemented
        return self.thisptr == (<Transition>other).thisptr

    def __hash__(self):
        return hash((self.source, self.symbol, self.target))

    def __str__(self):
        return f"{self.thisptr.source}-[{self.thisptr.symbol}]\u2192{self.thisptr.target}"

    def __repr__(self):
        return str(self)


cdef class SymbolPost:
    """Wrapper over pair of symbol and states for transitions"""
    cdef mata_nfa.CSymbolPost *thisptr

    @property
    def symbol(self):
        return self.thisptr.symbol

    @symbol.setter
    def symbol(self, value):
        self.thisptr.symbol = value

    @property
    def targets(self):
        return _targets_list(self.thisptr.targets)

    @targets.setter
    def targets(self, value):
        cdef StateSet targets = StateSet(value)
        self.thisptr.targets = CSmallStateSet(targets)

    def __cinit__(self, Symbol symbol, vector[State] states):
        cdef StateSet targets = StateSet(states)
        self.thisptr = new mata_nfa.CSymbolPost(symbol, targets)

    def __dealloc__(self):
        if self.thisptr != NULL:
            del self.thisptr

    def __lt__(self, other):
        if not isinstance(other, SymbolPost):
            return NotImplemented
        return dereference(self.thisptr) < dereference((<SymbolPost>other).thisptr)

    def __gt__(self, other):
        if not isinstance(other, SymbolPost):
            return NotImplemented
        return dereference(self.thisptr) > dereference((<SymbolPost>other).thisptr)

    def __le__(self, other):
        if not isinstance(other, SymbolPost):
            return NotImplemented
        return dereference(self.thisptr) <= dereference((<SymbolPost>other).thisptr)

    def __ge__(self, other):
        if not isinstance(other, SymbolPost):
            return NotImplemented
        return dereference(self.thisptr) >= dereference((<SymbolPost>other).thisptr)

    def __eq__(self, other):
        if not isinstance(other, SymbolPost):
            return NotImplemented
        return self.symbol == other.symbol and self.targets == other.targets

    # `SymbolPost` stays unhashable: its `symbol`/`targets` setters make instances mutable.

    def __str__(self):
        trans = "{" + ",".join(map(str, self.targets)) + "}"
        return f"[{self.symbol}]\u2192{trans}"

    def __repr__(self):
        return str(self)


cdef object wrap_delta(shared_ptr[CAutomaton] automaton_ptr, _Version version):
    """Wrap the `delta` member of the automaton behind `automaton_ptr` as a Python `Delta` object.

    `version` is the modification count of that automaton, so that the view and the automaton share it.
    """
    result = Delta.__new__(Delta)
    (<Delta>result).automaton_ptr = automaton_ptr
    (<Delta>result)._version = version
    return result


cdef class Delta:
    """Wrapper over the transition relation (`Delta`) of an automaton, allowing operations on transitions similar
    to the C++ interface, e.g. `nfa.delta.add(source, symbol, target)`.

    Obtained through `Nfa.delta`/`Nft.delta`; not meant to be instantiated directly. It holds a shared pointer to
    the owning automaton, so it stays valid even if the `Nfa`/`Nft` it was obtained from is garbage collected while
    a reference to its `.delta` is still kept.
    """

    def __cinit__(self):
        pass

    def add(self, source, symbol=None, target=None, alph.Alphabet alphabet = None):
        """Add a transition to Delta.

        :param source: Either a `Transition` object to add (in which case `symbol` and `target` are ignored), or
          the source state of the transition to add.
        :param symbol: Symbol of the transition. Can be a string, in which case it is translated using `alphabet`.
        :param target: Target state of the transition, or an iterable of target states to add multiple transitions
          from `source` over `symbol` at once.
        :param alph.Alphabet alphabet: Alphabet used to translate a string `symbol`.
        """
        cdef StateSet targets
        if isinstance(source, Transition):
            self._version.value += 1
            self.automaton_ptr.get().delta.add((<Transition>source).thisptr)
            return
        if isinstance(symbol, str):
            alphabet = alphabet or store().get('alphabet')
            if not alphabet:
                raise Exception(f"Cannot translate symbol '{symbol}' without specified alphabet")
            symbol = alphabet.translate_symbol(symbol)
        self._version.value += 1
        if isinstance(target, (set, frozenset, list, tuple)):
            targets = StateSet(target)
            self.automaton_ptr.get().delta.add_targets(<State>source, <Symbol>symbol, targets)
        else:
            self.automaton_ptr.get().delta.add(<State>source, <Symbol>symbol, <State>target)
    def add_transitions(self, sources, symbols, targets):
        """Add multiple transitions from sequences of sources, symbols, and targets.
        
        All three sequences must have equal length. States and symbols are converted to their C++ types
        (State and Symbol), and if any conversion fails, the automaton remains unmodified.
        
        Duplicates are automatically collapsed, and states up to the largest mentioned ID are allocated,
        exactly as with repeated add().
        
        :param sources: Sequence (list, tuple, or buffer-protocol object) of source states.
        :param symbols: Sequence (list, tuple, or buffer-protocol object) of symbols.
        :param targets: Sequence (list, tuple, or buffer-protocol object) of target states.
        """
        cdef vector[CTrans] transitions
        cdef size_t n = len(sources)
        cdef CTrans trans
        cdef State src
        cdef Symbol sym
        cdef State tgt
        
        # Validate: all same length
        if len(symbols) != n or len(targets) != n:
            raise ValueError(f"sources, symbols, targets must have equal length: got {n}, {len(symbols)}, {len(targets)}")
        
        # Validate and convert all inputs before modifying the automaton
        transitions.reserve(n)
        for i in range(n):
            try:
                src = <State>sources[i]
                sym = <Symbol>symbols[i]
                tgt = <State>targets[i]
            except (TypeError, OverflowError) as e:
                raise type(e)(f"Invalid value at index {i}: {e}") from e
            trans.source = src
            trans.symbol = sym
            trans.target = tgt
            transitions.push_back(trans)
        
        
        # Call the C++ batched import through a helper that uses std::move
        self._version.value += 1
        __pyx_add_transitions_batch(self.automaton_ptr.get().delta, transitions)
    
    def add_transitions_from(self, triples):
        """Add multiple transitions from an iterable of (source, symbol, target) triples.
        
        Equivalent to add_transitions(sources, symbols, targets) but accepting a single iterable.
        
        :param triples: Iterable of (source, symbol, target) tuples.
        """
        cdef vector[CTrans] transitions
        cdef CTrans trans
        cdef State src
        cdef Symbol sym
        cdef State tgt
        items = list(triples)  # Materialize so we can validate length upfront
        
        # Validate arity and convert all inputs
        transitions.reserve(len(items))
        for i, item in enumerate(items):
            try:
                if not isinstance(item, (tuple, list)) or len(item) != 3:
                    raise ValueError(f"Expected (source, symbol, target) at index {i}, got {item}")
                src = <State>item[0]
                sym = <Symbol>item[1]
                tgt = <State>item[2]
            except (TypeError, OverflowError, ValueError) as e:
                raise type(e)(f"Invalid triple at index {i}: {e}") from e
            trans.source = src
            trans.symbol = sym
            trans.target = tgt
            transitions.push_back(trans)
        
        
        # Call the C++ batched import through a helper that uses std::move
        self._version.value += 1
        __pyx_add_transitions_batch(self.automaton_ptr.get().delta, transitions)

    def remove(self, source, symbol=None, target=None):
        """Remove a transition from Delta.

        :param source: Either a `Transition` object to remove (in which case `symbol` and `target` are ignored), or
          the source state of the transition to remove.
        :param symbol: Symbol of the transition to remove.
        :param target: Target state of the transition to remove.
        """
        self._version.value += 1
        if isinstance(source, Transition):
            self.automaton_ptr.get().delta.remove((<Transition>source).thisptr)
            return
        self.automaton_ptr.get().delta.remove(<State>source, <Symbol>symbol, <State>target)

    def contains(self, source, symbol=None, target=None) -> bool:
        """Check whether Delta contains the given transition.

        :param source: Either a `Transition` object (in which case `symbol` and `target` are ignored), or the
          source state of the transition to check.
        :param symbol: Symbol of the transition to check.
        :param target: Target state of the transition to check.
        :return: True if Delta contains the transition, False otherwise.
        """
        if isinstance(source, Transition):
            return self.automaton_ptr.get().delta.contains((<Transition>source).thisptr)
        return self.automaton_ptr.get().delta.contains(<State>source, <Symbol>symbol, <State>target)

    def __contains__(self, item) -> bool:
        if isinstance(item, Transition):
            return self.contains(item)
        source, symbol, target = item
        return self.contains(source, symbol, target)

    def clear(self) -> None:
        """Remove all transitions from Delta."""
        self._version.value += 1
        self.automaton_ptr.get().delta.clear()

    def empty(self) -> bool:
        """Check whether Delta contains no transitions.

        :return: True if Delta contains no transitions, False otherwise.
        """
        return self.automaton_ptr.get().delta.empty()

    def num_of_transitions(self) -> int:
        """Get the number of transitions in Delta.

        :return: Number of transitions in Delta.
        """
        return self.automaton_ptr.get().delta.num_of_transitions()

    def __len__(self) -> int:
        return self.num_of_transitions()

    def num_of_states(self) -> int:
        """Get the number of states for which Delta has allocated a state post.

        :return: Number of states in Delta.
        """
        return self.automaton_ptr.get().delta.num_of_states()

    def uses_state(self, State state) -> bool:
        """Check whether `state` is used in Delta.

        :param State state: State to check.
        :return: True if `state` is used in Delta, False otherwise.
        """
        return self.automaton_ptr.get().delta.uses_state(state)

    def state_post(self, State state) -> list[SymbolPost]:
        """Get the outgoing transitions from `state`, grouped by symbol.

        :param State state: Source state to get the outgoing transitions of.
        :return: List of `SymbolPost` for `state`.
        """
        return _symbol_posts_list(self.automaton_ptr.get().delta[state])

    def __getitem__(self, State state) -> list[SymbolPost]:
        return self.state_post(state)

    def transitions(self):
        """Iterate over all transitions in Delta.

        The transitions are read live: modifying the automaton while the generator runs invalidates the iterator,
        and the next advance raises `RuntimeError`.

        :return: Generator of `Transition` instances.
        """
        cdef CDelta* c_delta = &self.automaton_ptr.get().delta
        cdef _Version version = self._version
        cdef uint64_t start = version.value
        cdef CTransitions c_transitions = c_delta.transitions()
        cdef CTransitions.const_iterator iterator = c_transitions.begin()
        cdef CTransitions.const_iterator end = c_transitions.end()
        while iterator != end:
            trans = Transition.__new__(Transition)
            (<Transition>trans).copy_from(dereference(iterator))
            preinc(iterator)
            yield trans
            _check_not_modified(version, start)

    def __iter__(self):
        return self.transitions()
    def iter_transitions_from(self, State source):
        """Iterate over transitions from a source state, reading the state post by reference (streaming form).

        For a list, use get_transitions_from(). The automaton is read live: modifying it while the generator runs
        invalidates the iterator, and the next advance raises `RuntimeError`.

        :param State source: Source state to iterate transitions from.
        :return: Generator of Transition instances.
        """
        cdef CDelta* c_delta = &self.automaton_ptr.get().delta
        cdef _Version version = self._version
        cdef uint64_t start = version.value
        cdef const CStatePost* c_state_post = &c_delta[0][source]
        cdef CStatePost.const_iterator c_state_post_it = c_state_post.cbegin()
        cdef const CSymbolPost* c_symbol_post
        cdef const State* c_symbol_post_it
        cdef const State* c_symbol_post_end
        cdef Symbol symbol
        cdef State target
        while c_state_post_it != c_state_post.cend():
            c_symbol_post = &dereference(c_state_post_it)
            symbol = c_symbol_post.symbol
            c_symbol_post_it = c_symbol_post.cbegin()
            c_symbol_post_end = c_symbol_post.cend()
            while c_symbol_post_it != c_symbol_post_end:
                target = dereference(c_symbol_post_it)
                preinc(c_symbol_post_it)
                yield Transition(source, symbol, target)
                _check_not_modified(version, start)
            preinc(c_state_post_it)

    def get_transitions_from(self, State source) -> list[Transition]:
        """Get the transitions leading from `source`.

        :param State source: Source state to get the transitions of.
        :return: List of `Transition` instances leading from `source`.
        """
        transitions = []
        cdef const CStatePost* c_state_post = &self.automaton_ptr.get().delta[source]
        cdef CStatePost.const_iterator c_state_post_it = c_state_post.cbegin()
        cdef const State* c_targets
        cdef size_t i
        while c_state_post_it != c_state_post.cend():
            c_targets = dereference(c_state_post_it).targets.data()
            for i in range(dereference(c_state_post_it).targets.size()):
                transitions.append(Transition(source, dereference(c_state_post_it).symbol, c_targets[i]))
            preinc(c_state_post_it)
        return transitions

    def get_transitions_to(self, State target) -> list[Transition]:
        """Get the transitions leading to `target`.

        Operation is slow, traverses over all symbol posts.

        :param State target: Target state to get the transitions of.
        :return: List of `Transition` instances leading to `target`.
        """
        cdef vector[CTrans] c_transitions = self.automaton_ptr.get().delta.get_transitions_to(target)
        return [Transition(t.source, t.symbol, t.target) for t in c_transitions]

    def get_transitions_between(self, State source, State target) -> list[Transition]:
        """Get the transitions leading from `source` to `target`.

        Operation is slow, traverses over all symbol posts.

        :param State source: Source state to get the transitions of.
        :param State target: Target state to get the transitions of.
        :return: List of `Transition` instances leading from `source` to `target`.
        """
        cdef vector[CTrans] c_transitions = self.automaton_ptr.get().delta.get_transitions_between(source, target)
        return [Transition(t.source, t.symbol, t.target) for t in c_transitions]

    def get_used_symbols(self) -> set[Symbol]:
        """Get the set of symbols used on the transitions in Delta.

        :return: Set of symbols used on the transitions.
        """
        cdef COrdVector[Symbol] symbols = self.automaton_ptr.get().delta.get_used_symbols()
        return {s for s in symbols}

    def get_max_symbol(self) -> Symbol:
        """Get the greatest symbol used on the transitions, epsilons included.

        :return: The greatest symbol used, or zero when there are no transitions.
        """
        return self.automaton_ptr.get().delta.get_max_symbol()

    def epsilon_closure(self, states, epsilons=None) -> set[State]:
        """Compute the epsilon closure of `states` over `epsilons`.

        :param states: Iterable of source states to close.
        :param epsilons: Epsilon symbols to close over; `None` means the default epsilon symbol.
        :return: Set of states reachable from `states` over the epsilon transitions only.
        """
        cdef CPostWorkspace workspace
        cdef StateSet c_states = StateSet(states)
        cdef vector[Symbol] c_epsilons
        if epsilons is not None:
            c_epsilons = epsilons
        return {v for v in self.automaton_ptr.get().delta.epsilon_closure(c_states, c_epsilons, workspace)}

    def post(self, states, Symbol symbol, str epsilon_closure_opt = "none", epsilons=None) -> set[State]:
        """Get the successors of `states` over `symbol`, with epsilon closures applied as requested.

        :param states: Iterable of source states to step from.
        :param Symbol symbol: Symbol to step over.
        :param str epsilon_closure_opt: One of 'none', 'before', 'after', 'before-and-after'.
        :param epsilons: Epsilon symbols to close over; `None` means the default epsilon symbol.
        :return: Set of successor states.
        """
        cdef CEpsilonClosureOpt c_opt
        if epsilon_closure_opt == "none":
            c_opt = CEpsilonClosureOpt_None
        elif epsilon_closure_opt == "before":
            c_opt = CEpsilonClosureOpt_Before
        elif epsilon_closure_opt == "after":
            c_opt = CEpsilonClosureOpt_After
        elif epsilon_closure_opt == "before-and-after":
            c_opt = CEpsilonClosureOpt_BeforeAndAfter
        else:
            raise ValueError(f"Unknown epsilon closure option: '{epsilon_closure_opt}'")
        cdef CPostWorkspace workspace
        cdef StateSet c_states = StateSet(states)
        cdef vector[Symbol] c_epsilons
        if epsilons is not None:
            c_epsilons = epsilons
        return {
            v for v in self.automaton_ptr.get().delta.post(c_states, symbol, c_opt, c_epsilons, workspace)
        }

    def __eq__(self, other) -> bool:
        if not isinstance(other, Delta):
            return NotImplemented
        return self.automaton_ptr.get().delta == (<Delta>other).automaton_ptr.get().delta

    def __str__(self):
        return f"Delta({self.num_of_transitions()} transitions)"

    def __repr__(self):
        return str(self)


class RegexPrintMode(IntEnum):
    """What `Nfa.to_regex_str()` optimizes for."""
    Fast = <int>mata_nfa.RegexPrintModeFast
    Readable = <int>mata_nfa.RegexPrintModeReadable


def _rebuild_nfa(num_of_states, initial_states, final_states, sources, symbols, targets, alphabet):
    """Rebuild an `Nfa` from the state pickled by `Nfa.__reduce__`; the label follows via `Nfa.__setstate__`."""
    aut = Nfa(num_of_states, alphabet=alphabet)
    aut.make_initial_states(initial_states)
    aut.make_final_states(final_states)
    aut.delta.add_transitions(sources, symbols, targets)
    return aut


cdef class Nfa:
    """Wrapper over NFA

    Note: In order to add more properties to Nfa, see `nfa.pxd`, where there is forward declaration

    Concurrency: the long-running operations release the GIL, but the C++ library does not synchronize anything.
    The automaton and its alphabet may be read from several threads at once, but must not be modified meanwhile
    (translating a symbol through an `OnTheFlyAlphabet` modifies the alphabet).
    """

    def __cinit__(self, state_number = 0, alph.Alphabet alphabet = None, label=None):
        """Constructor of the NFA.

        :param int state_number: number of states in automaton
        :param alph.Alphabet alphabet: alphabet corresponding to the automaton
        """
        cdef shared_ptr[CAlphabet] c_alphabet
        cdef CSparseSet[State] empty_default_sparse_set
        if alphabet:
            c_alphabet = alphabet.as_base()
        self.thisptr = make_shared[CNfa](
            mata_nfa.CNfa(state_number, empty_default_sparse_set, empty_default_sparse_set, c_alphabet)
        )
        self.label = label
        self._version = _Version()

    def deepcopy(self):
        """Deepcopy Nfa using C++ copy constructor."""
        new = Nfa()
        cdef CNfa* orig = self.thisptr.get()
        new.thisptr = make_shared[CNfa](mata_nfa.CNfa(dereference(orig)))
        return new

    def __copy__(self):
        """Copy the automaton with the C++ copy constructor; the copy shares the label and the alphabet."""
        cdef Nfa result = Nfa.__new__(Nfa)
        result.thisptr = make_shared[CNfa](dereference(self.thisptr.get()))
        result.label = self.label
        return result

    def __deepcopy__(self, memo):
        """Copy the automaton with the C++ copy constructor and deep-copy the label; the alphabet stays shared."""
        cdef Nfa result = self.__copy__()
        memo[id(self)] = result
        result.label = copy.deepcopy(self.label, memo)
        return result

    @property
    def label(self):
        return self.label

    @label.setter
    def label(self, value):
        self.label = value

    def __reduce__(self):
        """Pickle the states, the initial and final states, the columnar transitions and the alphabet.

        The label is pickled as state after the automaton is memoized, so it may refer back to the automaton.
        """
        return (
            _rebuild_nfa,
            (
                self.thisptr.get().num_of_states(), self.initial_states, self.final_states,
                *self.transitions_as_arrays(), self.alphabet,
            ),
            self.label,
        )

    def __setstate__(self, label):
        """Restore the label pickled by `__reduce__`."""
        self.label = label

    @property
    def initial_states(self):
        return [initial_state for initial_state in self.thisptr.get().initial]

    @initial_states.setter
    def initial_states(self, vector[State] value):
        self.thisptr.get().initial.clear()
        for state in value:
            self.thisptr.get().initial.insert(state)

    @property
    def final_states(self):
        return [final_state for final_state in self.thisptr.get().final]

    @final_states.setter
    def final_states(self, vector[State] value):
        self.thisptr.get().final.clear()
        for state in value:
            self.thisptr.get().final.insert(state)

    @property
    def delta(self) -> Delta:
        """The transition relation of the automaton.

        Returns a live view over the automaton's transitions, allowing operations similar to the C++ interface,
        e.g. `nfa.delta.add(source, symbol, target)`, `nfa.delta.contains(...)`, or iterating `for t in nfa.delta`.
        """
        return wrap_delta(static_pointer_cast[CAutomaton, CNfa](self.thisptr), self._version)

    def is_state(self, state):
        """Tests if state is in the automaton

        :param int state: tested state
        :return: true if state is in the automaton
        """
        return self.thisptr.get().is_state(state)

    def add_new_state(self):
        """Adds new state to automaton

        :return: number of the state
        """
        self._version.value += 1
        return self.thisptr.get().add_state()

    def add_state(self, State state):
        """Adds passed state to the automaton.

        :return: number of the state
        """
        self._version.value += 1
        return self.thisptr.get().add_state(state)

    def make_initial_state(self, State state):
        """Makes specified state from the automaton initial.

        :param State state: State to be made initial.
        """
        self.thisptr.get().initial.insert(state)

    def make_initial_states(self, vector[State] states):
        """Makes specified states from the automaton initial.

        :param list states: List of states to be made initial.
        """
        for state in states:
            self.thisptr.get().initial.insert(state)

    def has_initial_state(self, State st):
        """Tests if automaton contains given state

        :param State st: tested state
        :return: true if automaton contains given state
        """
        return self.thisptr.get().initial[st]

    def remove_initial_state(self, State state):
        """Removes state from initial state set of the automaton.

        :param State state: State to be removed from initial states.
        """
        self.thisptr.get().initial.erase(state)

    def clear_initial(self):
        """Clears initial state set of the automaton."""
        self.thisptr.get().initial.clear()

    def make_final_state(self, State state):
        """Makes specified state from the automaton final.

        :param State state: State to be made final.
        """
        self.thisptr.get().final.insert(state)

    def make_final_states(self, vector[State] states):
        """Makes specified states from the automaton final.

        :param vector[State] states: List of states to be made final.
        """
        for state in states:
            self.thisptr.get().final.insert(state)

    def has_final_state(self, State st):
        """Tests if automaton contains given state

        :param State st: tested state
        :return: true if automaton contains given state
        """
        return self.thisptr.get().final[st]

    def remove_final_state(self, State state):
        """Removes state from final state set of the automaton.

        :param State state: State to be removed from final states.
        """
        self.thisptr.get().final.erase(state)

    def clear_final(self) -> Nfa:
        """Clears final state set of the automaton."""
        self.thisptr.get().final.clear()
        return self

    def unify_initial(self, bool force_new_state = False) -> Nfa:
        """Unify initial states into a single new initial state."""
        self._version.value += 1
        self.thisptr.get().unify_initial(force_new_state)
        return self

    def unify_final(self, bool force_new_state = False) -> Nfa:
        """Unify final states into a single new final state."""
        self._version.value += 1
        self.thisptr.get().unify_final(force_new_state)
        return self

    def add_transition_object(self, Transition tr):
        """Adds transition to automaton

        :param Transition tr: added transition
        """
        self._version.value += 1
        self.thisptr.get().delta.add(tr.thisptr)

    def add_transition(self, State source, symbol, State target, alph.Alphabet alphabet = None):
        """Constructs transition and adds it to automaton

        :param State source: source state
        :param Symbol symbol: symbol
        :param State target: target state
        :param alph.Alphabet alphabet: alphabet of the transition
        """
        if isinstance(symbol, str):
            alphabet = alphabet or store().get('alphabet')
            if not alphabet:
                raise Exception(f"Cannot translate symbol '{symbol}' without specified alphabet")
            self._version.value += 1
            self.thisptr.get().delta.add(source, alphabet.translate_symbol(symbol), target)
        else:
            self._version.value += 1
            self.thisptr.get().delta.add(source, symbol, target)

    def remove_trans(self, Transition tr):
        """Removes transition from the automaton.

        :param Transition tr: Transition to be removed.
        """
        self._version.value += 1
        self.thisptr.get().delta.remove(tr.thisptr)

    def remove_trans_raw(self, State source, Symbol symbol, State target):
        """Constructs transition and removes it from the automaton.

        :param State source: Source state of the transition to be removed.
        :param Symbol symbol: Symbol of the transition to be removed.
        :param State target: Target state of the transition to be removed.
        """
        self._version.value += 1
        self.thisptr.get().delta.remove(source, symbol, target)

    def has_transition(self, State source, Symbol symbol, State target):
        """Tests if automaton contains transition

        :param State source: source state
        :param Symbol symbol: symbol
        :param State target: target state
        :return: true if automaton contains transition
        """
        return self.thisptr.get().delta.contains(source, symbol, target)

    def get_num_of_transitions(self):
        """Returns number of transitions in automaton

        :return: number of transitions in automaton
        """
        return self.thisptr.get().delta.num_of_transitions()

    def clear(self):
        """Clears all of the internals in the automaton"""
        self._version.value += 1
        self.thisptr.get().clear()

    def num_of_states(self) -> int:
        """Get the current number of states in the whole automaton.
        :return: The number of states.
        """
        return self.thisptr.get().num_of_states()

    def iterate(self):
        """Iterate over all transitions (streaming form).

        This is a generator; for a list, use get_trans_as_sequence(). The transitions are read live: modifying the
        automaton while the generator runs invalidates the iterator, and the next advance raises `RuntimeError`.

        :return: Generator of transitions
        """
        cdef CDelta* c_delta = &self.thisptr.get().delta
        cdef _Version version = self._version
        cdef uint64_t start = version.value
        cdef CTransitions transitions = c_delta.transitions()
        cdef CTransitions.const_iterator iterator = transitions.begin()
        cdef CTransitions.const_iterator end = transitions.end()
        while iterator != end:
            trans = Transition.__new__(Transition)
            (<Transition>trans).copy_from(dereference(iterator))
            preinc(iterator)
            yield trans
            _check_not_modified(version, start)

    def get_transitions_from_state(self, State state):
        """Returns list of SymbolPost for the given state

        :param State state: state for which we are getting the transitions
        :return: SymbolPost
        """
        return _symbol_posts_list(self.thisptr.get().delta[state])

    def get_transitions_to_state(self, State state_to):
        """Get transitions leading to state_to (state_to is their target state).

        :return: List mata_nfa.CTrans: List of transitions leading to state_to.
        """
        cdef vector[CTrans] c_transitions = self.thisptr.get().delta.get_transitions_to(state_to)
        trans = []
        for c_transition in c_transitions:
            trans.append(Transition(c_transition.source, c_transition.symbol, c_transition.target))
        return trans
    def iter_transitions_from(self, State source):
        """Iterate over transitions from a source state, reading the state post by reference.

        This is a streaming/generator form; for a list, use get_trans_from_state_as_sequence(). The automaton is
        read live: modifying it while the generator runs invalidates the iterator, and the next advance raises
        `RuntimeError`.

        :param State source: Source state to iterate transitions from.
        :return: Generator of Transition instances.
        """
        cdef CDelta* c_delta = &self.thisptr.get().delta
        cdef _Version version = self._version
        cdef uint64_t start = version.value
        cdef const CStatePost* c_state_post = &c_delta[0][source]
        cdef CStatePost.const_iterator c_state_post_it = c_state_post.cbegin()
        cdef const CSymbolPost* c_symbol_post
        cdef const State* c_symbol_post_it
        cdef const State* c_symbol_post_end
        cdef Symbol symbol
        cdef State target
        while c_state_post_it != c_state_post.cend():
            c_symbol_post = &dereference(c_state_post_it)
            symbol = c_symbol_post.symbol
            c_symbol_post_it = c_symbol_post.cbegin()
            c_symbol_post_end = c_symbol_post.cend()
            while c_symbol_post_it != c_symbol_post_end:
                target = dereference(c_symbol_post_it)
                preinc(c_symbol_post_it)
                yield Transition(source, symbol, target)
                _check_not_modified(version, start)
            preinc(c_state_post_it)

    def get_trans_as_sequence(self):
        """Get automaton transitions as a sequence.

        The list is filled in one C++ pass, without materialising the generator. For streaming, use iterate().

        :return: List of automaton transitions.
        """
        cdef CDelta* c_delta = &self.thisptr.get().delta
        cdef CTransitions transitions = c_delta.transitions()
        cdef CTransitions.const_iterator iterator = transitions.begin()
        cdef CTransitions.const_iterator end = transitions.end()
        cdef Transition trans
        result = []
        while iterator != end:
            trans = Transition.__new__(Transition)
            trans.copy_from(dereference(iterator))
            result.append(trans)
            preinc(iterator)
        return result

    def get_trans_from_state_as_sequence(self, State source) -> list[Transition]:
        """Get automaton transitions from source as a sequence.
        
        This materializes iter_transitions_from(source) into a list. For streaming, use iter_transitions_from().

        :return: List of automaton transitions.
        """
        return list(self.iter_transitions_from(source))

    def get_useful_states(self):
        """Get useful states (states which are reachable and terminating at the same time).

        :return: A set of useful states.
        """
        cdef CBoolVector useful_states_bool_vec = self.thisptr.get().get_useful_states()
        cdef StateSet useful_states
        mata_nfa.get_elements(&useful_states, useful_states_bool_vec)
        return { state for state in useful_states }

    def get_reachable_states(self):
        """Get reachable states.

        :return: A set of reachable states.
        """
        cdef vector[State] return_value = self.thisptr.get().get_reachable_states().to_vector()
        return {state for state in return_value}

    def get_terminating_states(self):
        """Get terminating states (states with a path from them leading to any final state).

        :return: A set of terminating states.
        """
        cdef vector[State] return_value = self.thisptr.get().get_terminating_states().to_vector()
        return {state for state in return_value}

    def trim(self):
        """Remove inaccessible (unreachable) and not co-accessible (non-terminating) states.

        Remove states which are not accessible (unreachable; state is accessible when the state is the endpoint of a path
        starting from an initial state) or not co-accessible (non-terminating; state is co-accessible when the state is
        the starting point of a path ending in a final state).

        :return: Nfa.
        """
        self._version.value += 1
        self.thisptr.get().trim(NULL)
        return self

    def trim_with_state_map(self):
        """Remove inaccessible (unreachable) and not co-accessible (non-terminating) states.

        Remove states which are not accessible (unreachable; state is accessible when the state is the endpoint of a path
         starting from an initial state) or not co-accessible (non-terminating; state is co-accessible when the state is
         the starting point of a path ending in a final state).

        :return: Nfa, State map of original to new states.
        """
        cdef StateRenaming state_map
        self._version.value += 1
        self.thisptr.get().trim(&state_map)
        return self, {k: v for k, v in state_map}

    def concatenate(self, Nfa other) -> Nfa:
        """Concatenate 'self' with 'other' in-place.

        :return: Nfa
        """
        self._version.value += 1
        self.thisptr.get().concatenate(dereference(other.thisptr.get()))
        return self

    def union(self, Nfa other) -> Nfa:
        """Make union of 'self' with 'other' in-place.

        :return: Nfa
        """
        self._version.value += 1
        self.thisptr.get().unite_nondet_with(dereference(other.thisptr.get()))
        return self

    def is_lang_empty(self, Run run = None):
        """Check if language of automaton is empty.

        :return: true if the language of NFA is empty; path of states as a counter example if not.
        """
        if run:
            return self.thisptr.get().is_lang_empty(run.thisptr)
        else:
            return self.thisptr.get().is_lang_empty(NULL)

    def is_deterministic(self):
        """Tests if the NFA is determinstic.

        :return: true if the NFA is deterministic.
        """
        return self.thisptr.get().is_deterministic()

    def is_acyclic(self) -> bool:
        """Check whether the part of the automaton graph reachable from the initial states is acyclic.

        A cycle no initial state reaches does not count.

        :return: True if no cycle is reachable from an initial state, False otherwise.
        """
        return self.thisptr.get().is_acyclic()

    def is_identical(self, Nfa other) -> bool:
        """Check whether this automaton and `other` have the same states and transitions.

        Initial and final states and the transition relation are compared exactly; names and attributes are not.

        :param Nfa other: Automaton to compare with.
        :return: True if the two automata are identical, False otherwise.
        """
        return self.thisptr.get().is_identical(dereference(other.thisptr.get()))

    def is_minimal(self):
        """Tests if the NFA is a minimal deterministic automaton of its language, as returned by minimize().

        Deterministic, trimmed (a sink state counts as redundant) and without equivalent states. The empty language is
          minimal only as a single non-final initial state without transitions.

        :return: true if the NFA is minimal.
        """
        return self.thisptr.get().is_minimal()

    def is_complete(self, alph.Alphabet alphabet = None):
        """Test if automaton is complete.

        :param alph.Alphabet alphabet: Alphabet to check completeness againts. If 'None', self.alphabet is used. If
          self.alphabet is empty, throws an exception.
        :return: true if the automaton is complete.
        """
        if alphabet:
            return self.thisptr.get().is_complete(alphabet.as_base().get())
        else:
            return self.thisptr.get().is_complete()

    def get_one_letter_aut(self) -> Nfa:
        """Unify transitions to create a directed graph with at most a single transition between two states (using only
         one letter for all transitions).

        :return: mata_nfa.Nfa: One letter automaton representing a directed graph.
        """
        cdef Nfa one_letter_aut = mata_nfa.Nfa()
        self.thisptr.get().get_one_letter_aut(dereference(one_letter_aut.thisptr.get()))
        return one_letter_aut

    def is_epsilon(self, Symbol symbol) -> bool:
        """Check whether passed symbol is epsilon symbol or not.

        :param Symbol symbol: The symbol to check.
        :return: True if the passed symbol is epsilon symbol, False otherwise.
        """
        return self.thisptr.get().is_epsilon(symbol)

    def __str__(self):
        """String representation of the automaton displays states, and transitions

        :return: string representation of the automaton
        """
        result = "initial_states: {}\n".format([s for s in self.thisptr.get().initial])
        result += "final_states: {}\n".format([s for s in self.thisptr.get().final])
        result += "transitions:\n"
        for trans in self.iterate():
            if self.thisptr.get().alphabet.get() == NULL:
                symbol = trans.symbol
            else:
                symbol = self.thisptr.get().alphabet.get().reverse_translate_symbol(trans.symbol).decode('utf-8')
            result += f"{trans.source}-[{symbol}]\u2192{trans.target}\n"
        return result

    def __repr__(self):
        return str(self)

    def to_regex_str(self, mode=RegexPrintMode.Fast, alph.Alphabet alphabet = None) -> str:
        """Transforms the language of the automaton to a regular expression string.

        :param RegexPrintMode mode: `Fast` to optimize conversion speed, `Readable` to optimize readability.
        :param alph.Alphabet alphabet: Alphabet to name the symbols with; the automaton's own alphabet when `None`.
        :return: The language of the automaton as an RE2 regular expression.
        """
        cdef mata_nfa.CRegexPrintMode c_mode = <mata_nfa.CRegexPrintMode><int>RegexPrintMode(mode)
        cdef string result = self.thisptr.get().print_to_regex(c_mode, alph.unwrap_alphabet_or_null(alphabet))
        return result.decode('utf-8')

    def to_smtlib_regex_str(self, mode=RegexPrintMode.Fast, alph.Alphabet alphabet = None) -> str:
        """Return the automaton's language as an SMT-LIB regular expression term.

        :param RegexPrintMode mode: `Fast` to optimize conversion speed, `Readable` to optimize readability.
        :param alph.Alphabet alphabet: Alphabet to name symbols with; the automaton's own alphabet when `None`.
        """
        cdef mata_nfa.CRegexPrintMode c_mode = <mata_nfa.CRegexPrintMode><int>RegexPrintMode(mode)
        cdef string result = self.thisptr.get().print_to_smtlib_regex(c_mode, alph.unwrap_alphabet_or_null(alphabet))
        return result.decode('utf-8')

    def to_mata_str(self, alph.Alphabet alphabet = None, encoding='utf-8') -> str:
        """Transforms the automaton to a mata-format string.

        :param alph.Alphabet alphabet: Alphabet to name the symbols with; the automaton's own alphabet when `None`.
        :param str encoding: Encoding of the produced string.
        :return: The automaton in the mata format.
        """
        cdef string result = self.thisptr.get().print_to_mata(alph.unwrap_alphabet_or_null(alphabet))
        return result.decode(encoding)

    def to_dot_file(self, output_file='aut.dot', output_format='pdf', decode_ascii_chars=False, use_intervals=False, max_label_length=-1):
        """Transforms the automaton to dot format.

        By default, the result is saved to `aut.dot`, and further to `aut.dot.pdf`.

        One can choose other format that is supported by graphviz format (e.g. pdf or png).

        :param str output_file: name of the output file where the automaton will be stored
        :param str output_format: format of the output file (pdf/png/etc)
        :param bool decode_ascii_chars: whether to decode ascii codes
        :param bool use_intervals: whether to use intervals ([1-3] instead of [1,2,3])
        :param int max_label_lenght: maximum label length (-1 means no limit, 0 means no label)
        """
        cdef mata_nfa.ofstream* output
        output = new mata_nfa.ofstream(output_file.encode('utf-8'))
        try:
            self.thisptr.get().print_to_dot(dereference(output), decode_ascii_chars, use_intervals, max_label_length)
        finally:
            del output

        graphviz_command = f"dot -O -T{output_format} {output_file}"
        _, err = run_safely_external_command(graphviz_command)
        if err:
            print(f"error while dot file: {err}")

    def to_dot_str(self, encoding='utf-8', decode_ascii_chars=False, use_intervals=False, max_label_lenght=-1):
        """Transforms the automaton to dot format string

        :param str encoding: encoding of the dot string
        :param bool decode_ascii_chars: whether to decode ascii codes
        :param bool use_intervals: whether to use intervals ([1-3] instead of [1,2,3])
        :param int max_label_lenght: maximum label length (-1 means no limit, 0 means no label)
        :return: string with dot representation of the automaton
        """
        cdef mata_nfa.stringstream* output_stream
        output_stream = new mata_nfa.stringstream("".encode('ascii'))
        cdef string result
        try:
            self.thisptr.get().print_to_dot(dereference(output_stream), decode_ascii_chars, use_intervals, max_label_lenght)
            result = output_stream.str()
        finally:
            del output_stream
        return result.decode(encoding)

    def transitions_as_arrays(self):
        """Export all transitions as three parallel `array('q')` arrays: sources, symbols, targets.

        One C++ pass fills typed int64 buffers instead of building one Python object per transition.
        The order matches `iterate()` (source state, then symbol, then target).

        :return: Tuple `(sources, symbols, targets)` of `array.array` with typecode 'q'.
        """
        cdef CDelta* c_delta = &self.thisptr.get().delta
        cdef Py_ssize_t num_of_transitions = c_delta.num_of_transitions()
        cdef array int64_template = array('q')
        cdef array sources = array_clone(int64_template, num_of_transitions, zero=False)
        cdef array symbols = array_clone(int64_template, num_of_transitions, zero=False)
        cdef array targets = array_clone(int64_template, num_of_transitions, zero=False)
        cdef int64_t* c_sources = <int64_t*>sources.data.as_voidptr
        cdef int64_t* c_symbols = <int64_t*>symbols.data.as_voidptr
        cdef int64_t* c_targets = <int64_t*>targets.data.as_voidptr
        # Keeps the GIL: a thread mutating the delta mid-pass would invalidate the iterators and overrun the buffers.
        __pyx_fill_transition_arrays(dereference(c_delta), c_sources, c_symbols, c_targets)
        return sources, symbols, targets

    def to_dataframe(self):
        """Transforms the automaton to DataFrame format.

        Transforms the automaton into pandas.DataFrame format,
        that is suitable for further (statistical) analysis.
        The resulting DataFrame is in tabular format, with
        'source', 'symbol' and 'target' as the columns

        :return: automaton represented as a pandas dataframe
        """
        try:
            import pandas
        except ImportError as error:
            raise ImportError(
                "Nfa.to_dataframe() needs pandas: install it with \"pip install libmata[pandas]\"."
            ) from error
        # numpy comes with pandas. pandas copies an `array.array` element by element, an ndarray in one go.
        import numpy

        columns = zip(('source', 'symbol', 'target'), self.transitions_as_arrays())
        return pandas.DataFrame({name: numpy.frombuffer(column, dtype=numpy.int64) for name, column in columns})

    def to_networkx_graph(self):
        """Transforms the automaton to networkx.Graph

        Transforms the automaton into networkx.Graph format,
        that is represented as graph with edges (source, target) with
        additional properties.

        Each symbol is added as a property to each edge. If multiple symbols
        exist on the same edge, they are accumulated into a sorted 'symbols' list.
        Single-symbol edges retain the scalar 'symbol' attribute for compatibility.

        :return:
        """
        try:
            import networkx as nx
        except ImportError as error:
            raise ImportError(
                "Nfa.to_networkx_graph() needs networkx: install it with \"pip install libmata[plotting]\"."
            ) from error
        # Accumulate symbols per (source, target) pair.
        edge_symbols = {}
        sources, symbols, targets = self.transitions_as_arrays()
        for source, symbol, target in zip(sources, symbols, targets):
            key = (source, target)
            if key not in edge_symbols:
                edge_symbols[key] = []
            edge_symbols[key].append(symbol)

        G = nx.DiGraph()
        # Add edges with sorted symbols list, and scalar symbol for single-symbol edges.
        edges_to_add = []
        for (source, target), symbols in edge_symbols.items():
            symbols_sorted = sorted(set(symbols))
            attrs = {"symbols": symbols_sorted}
            if len(symbols_sorted) == 1:
                attrs["symbol"] = symbols_sorted[0]
            edges_to_add.append((source, target, attrs))
        G.add_edges_from(edges_to_add)
        return G

    def post_map_of(self, State st, alph.Alphabet alphabet):
        """Returns mapping of symbols to set of states.

        :param State st: source state
        :param alph.Alphabet alphabet: alphabet of the post
        :return: dictionary mapping symbols to set of reachable states from the symbol
        """
        symbol_map = {}
        for symbol in alphabet.get_alphabet_symbols():
            symbol_map[symbol] = self.post_of({st}, symbol)
        return symbol_map

    def post_of(self, vector[State] states, Symbol symbol):
        """Returns sets of reachable states from set of states through a symbol

        :param StateSet states: set of states
        :param Symbol symbol: source symbol
        :return: set of reachable states
        """
        cdef vector[State] return_value
        cdef StateSet input_states = StateSet(states)
        return_value = self.thisptr.get().post(input_states, symbol).to_vector()
        return {v for v in return_value}

    def remove_epsilon_inplace(self, Symbol epsilon = CEPSILON):
        """Removes transitions which contain epsilon symbol.

        TODO: Possibly there may be issue with setting the size of the automaton beforehand?

        :param Symbol epsilon: Symbol representing the epsilon symbol.
        :return: self, to allow chaining.
        """
        self._version.value += 1
        self.thisptr.get().remove_epsilon(epsilon)
        return self

    def epsilon_symbol_posts(self, State state, Symbol epsilon = CEPSILON) -> SymbolPost | None:
        """Get epsilon transitions for a state.

        :param state: State to get epsilon transitions for.
        :param epsilon: Epsilon symbol.
        :return: Epsilon transitions if there are any epsilon transitions for the passed state. None otherwise.
        """
        cdef CStatePost.const_iterator c_epsilon_symbol_posts_iter = self.thisptr.get().delta.epsilon_symbol_posts(
            state, epsilon
        )
        if c_epsilon_symbol_posts_iter == self.thisptr.get().delta.state_post(state).cend():
            return None

        cdef CSymbolPost epsilon_transitions = dereference(c_epsilon_symbol_posts_iter)
        return SymbolPost(epsilon_transitions.symbol, _targets_list(epsilon_transitions.targets))

    def is_universal(self, alph.Alphabet alphabet, params = None):
        """Tests if NFA is universal with regard to the given alphabet.

        :param OnTheFlyAlphabet alphabet: on the fly alphabet.
        :param dict params: additional params to the function, currently supports key 'algorithm',
            which determines used universality test.

        Epsilon transitions are removed from a copy of the automaton before the check, and epsilon in the alphabet
        is ignored.

        :return: true if NFA is universal.
        """
        params = params or {'algorithm': 'antichains'}
        return self.thisptr.get().is_universal(
            <CAlphabet&>dereference(alphabet.as_base()),
            {
                k.encode('utf-8'): v.encode('utf-8') if isinstance(v, str) else v
                for k, v in params.items()
            }
        )

    def is_in_lang(self, vector[Symbol] word, use_epsilon = False, match_prefix = False):
        """Tests if word is in language.

        :param vector[Symbol] word: tested word.
        :param bool use_epsilon: whether the automaton uses epsilon transitions.
        :param bool match_prefix: whether to match prefix of the word.
        :return: true if word is in language of the NFA.
        """
        run = Run()
        run.thisptr.word = word
        return self.thisptr.get().is_in_lang(dereference(run.thisptr), use_epsilon, match_prefix)

    def read_word(self, vector[Symbol] word, use_epsilon = False):
        """Read word and return the set of states the automaton ends up in.

        :param word: word to read.
        :param use_epsilon: whether the automaton uses epsilon transitions.
        :return: set of all reachable states after reading the word.
                 If the word cannot be read, the returned set is empty.
                 Note: Returns all reachable states, not just final states.
                 Use is_in_lang() if you need to check language membership.

        """
        run = Run()
        run.word = word
        cdef StateSet result = self.thisptr.get().read_word(dereference(run.thisptr), use_epsilon)
        cdef vector[State] result_vec = result.to_vector()
        return set(result_vec)

    def read_word_det(self, vector[Symbol] word):
        """Read word and return the state the deterministic automaton ends up in.

        The automaton must be deterministic, otherwise the result is undefined.

        :param word: word to read.
        :return: The reached state or None if the word cannot be read.
        """
        run = Run()
        run.word = word
        cdef optional[State] result = self.thisptr.get().read_word_det(dereference(run.thisptr))
        return result.value() if result.has_value() else None

    def get_word_for_path(self, path):
        """For a given path (set of states) returns a corresponding word

        >>> lhs.get_word_for_path([0, 1, 2])
        ([1, 1], True)

        :param Nfa lhs: source automaton
        :param list path: list of states
        :return: pair of word (list of symbols) and true or false, whether the search was successful
        """
        input = Run()
        input.path = path
        cdef pair[CRun, bool] result = self.thisptr.get().get_word_for_path(dereference(input.thisptr))
        return result.first.word, result.second

    def get_words(self, max_length) -> set[tuple[int, ...]]:
        """Get the set of all words in the language of the automaton whose length is <= `max_length`."""
        cdef cset[vector[Symbol]] result = self.thisptr.get().get_words(<size_t>max_length)
        return {tuple(word) for word in result}

    def get_words_lazy(self, max_length = None):
        """Lazily enumerate the words in the language of the automaton whose length is <= `max_length`.

        Unlike `get_words()`, this does not compute the whole set before returning anything: words are
        produced one at a time, so the caller can stop early, or work with a language that would otherwise
        be too large (or, with `max_length` left unbounded, infinite) to enumerate up front.

        Raises `RuntimeError` when mata was built with a standard library that does not implement
        `std::generator` (some, like Apple's system libc++ on macOS, do not, even under C++23).

        :return: Generator of words, each as a tuple of symbols.
        """
        cdef size_t c_max_length = max_length if max_length is not None else <size_t>(-1)
        cdef CLazyWordGenerator* it = c_get_words_lazy_ptr(dereference(self.thisptr.get()), c_max_length)
        try:
            while not it.done():
                yield tuple(it.next())
        finally:
            del it

    def make_complete(self, State sink_state, alph.Alphabet alphabet) -> bool:
        """Makes NFA complete.

        :param Symbol sink_state: sink state of the automaton
        :param OnTheFlyAlphabet alphabet: alphabet to make complete against.
        :return: True if the automaton was modified, False if already complete.
        """
        self._version.value += 1
        return self.thisptr.get().make_complete(alphabet.as_base().get(), make_optional[State](sink_state))

    def get_symbols(self):
        """Return a set of symbols used on the transitions in NFA.

        :return: Set of symbols.
        """
        cdef COrdVector[Symbol] symbols = self.thisptr.get().delta.get_used_symbols()
        return {s for s in symbols}

    @property
    def alphabet(self) -> alph.Alphabet | None:
        """The alphabet used by the automaton, or `None` if it has none."""
        return alph.wrap_alphabet(self.thisptr.get().alphabet)

    def resolve_alphabet(self, alph.Alphabet alphabet = None) -> alph.Alphabet:
        """Resolve which alphabet to use for the current operation.

        Priority order: `alphabet`, when given; `self.alphabet`, when set; otherwise an alphabet built on the fly
        from the symbols used on the NFA's transitions.

        :warning: When `self.alphabet` is used (no explicit `alphabet` given), the returned object is the automaton's
          own live alphabet, not a copy — the same instance may be shared with other automata (see `AlphabetLevels`).
          Treat it as read-only: mutating it (e.g. `.clear()`, `.add_new_symbol(...)`) mutates it for everyone sharing
          it. Prefer `get_symbols_to_work_with()` if you only need the symbol set.
        :param alph.Alphabet alphabet: Explicit alphabet to use, taking precedence over `self.alphabet`.
        :return: The resolved alphabet.
        """
        cdef CAlphabet* c_alphabet = alph.unwrap_alphabet_or_null(alphabet)
        cdef shared_ptr[CConstAlphabet] resolved = self.thisptr.get().resolve_alphabet(c_alphabet)
        return alph.wrap_alphabet(const_pointer_cast[CAlphabet, CConstAlphabet](resolved))

    def get_symbols_to_work_with(self, alph.Alphabet alphabet = None):
        """Get the set of symbols to work with for the current operation.

        :param alph.Alphabet alphabet: Explicit alphabet to use, taking precedence over `self.alphabet`.
        :return: Symbols of the alphabet resolved via `resolve_alphabet(alphabet)`.
        """
        cdef CAlphabet* c_alphabet = alph.unwrap_alphabet_or_null(alphabet)
        cdef COrdVector[Symbol] symbols = self.thisptr.get().get_symbols_to_work_with(c_alphabet)
        return {s for s in symbols}


# Operations
cdef umap[string, string] encode_params(params) except *:
    """Encode a parameter dictionary into the C++ `ParameterMap`.

    The heavy operations release the GIL, so the dictionary has to be converted before the call, not inside it.

    :param params: Dictionary of `str`/`bytes` keys and values.
    :return: The parameters as a C++ `ParameterMap`.
    """
    cdef umap[string, string] c_params
    for key, value in params.items():
        c_params[key.encode('utf-8') if isinstance(key, str) else key] = \
            value.encode('utf-8') if isinstance(value, str) else value
    return c_params


def determinize_with_subset_map(Nfa lhs, params = None):
    """Determinize the lhs automaton

    :param Nfa lhs: non-deterministic finite automaton
    :param Dict params: Additional parameters for the determinization:

        - "algorithm":

          - "four_russians": The "Four Russians" subset construction, see `determinize_four_russians()`. This is the
            default when params is None or empty; in other params, the key "algorithm" is required.
          - "classical": The classical subset construction.

          With the same reduction, both give the same DFA, but they may number its states differently.
        - "reduction":

          - "none": No reduction. This is the default, also when the key is absent.
          - "bisimulation", "simulation", "adaptive": A smaller DFA for the same language, not always minimal, see
            `DeterminizationReduction`. In the subset map, merged states then appear as one of them.

    :return: deterministic finite automaton, subset map
    """
    params = params or {"algorithm": "four_russians"}
    cdef Nfa result = Nfa()
    cdef umap[StateSet, State] subset_map
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_determinize(c_result, dereference(c_lhs), &subset_map, c_params)
    return result, subset_map_to_dictionary(subset_map)

def determinize(Nfa lhs, params = None):
    """Determinize the lhs automaton

    :param Nfa lhs: non-deterministic finite automaton
    :param Dict params: Additional parameters for the determinization:

        - "algorithm":

          - "four_russians": The "Four Russians" subset construction, see `determinize_four_russians()`. This is the
            default when params is None or empty; in other params, the key "algorithm" is required.
          - "classical": The classical subset construction.

          With the same reduction, both give the same DFA, but they may number its states differently.
        - "reduction":

          - "none": No reduction. This is the default, also when the key is absent.
          - "bisimulation", "simulation", "adaptive": A smaller DFA for the same language, not always minimal, see
            `DeterminizationReduction`. In the subset map, merged states then appear as one of them.

    :return: deterministic finite automaton
    """
    params = params or {"algorithm": "four_russians"}
    cdef Nfa result = Nfa()
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_determinize(c_result, dereference(c_lhs), NULL, c_params)
    return result

class DeterminizationReduction(IntEnum):
    """Reduction of a determinized automaton: a smaller DFA for the same language, not always minimal."""
    Bisimulation = <int>mata_nfa.DeterminizationReductionBisimulation
    Simulation = <int>mata_nfa.DeterminizationReductionSimulation
    Adaptive = <int>mata_nfa.DeterminizationReductionAdaptive


cdef mata_nfa.CFourRussiansOptions _c_four_russians_options(unsigned block_size, reduction):
    cdef mata_nfa.CFourRussiansOptions options
    options.block_size = block_size
    if reduction is None:
        options.reduction = mata_nfa.DeterminizationReductionNone
    else:
        options.reduction = <mata_nfa.CDeterminizationReduction><int>DeterminizationReduction(reduction)
    return options

def determinize_four_russians(Nfa lhs, unsigned block_size = 0, reduction = None):
    """Determinize the lhs automaton by the "Four Russians" subset construction.

    The same construction as the default of `determinize()`, with its options. With a reduction, gives a smaller DFA
    for the same language.

    :param Nfa lhs: non-deterministic finite automaton
    :param int block_size: NFA states per block: 1 (no tables), 2, 4, ..., 64, or 0 to choose automatically
    :param DeterminizationReduction reduction: reduction of the result, or None for no reduction
    :return: deterministic finite automaton
    """
    cdef Nfa result = Nfa()
    cdef mata_nfa.CFourRussiansOptions options = _c_four_russians_options(block_size, reduction)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_determinize_four_russians(c_result, dereference(c_lhs), options, NULL)
    return result

def determinize_four_russians_with_subset_map(Nfa lhs, unsigned block_size = 0, reduction = None):
    """Determinize the lhs automaton by the "Four Russians" subset construction, see `determinize_four_russians()`.

    :param Nfa lhs: non-deterministic finite automaton
    :param int block_size: NFA states per block: 1 (no tables), 2, 4, ..., 64, or 0 to choose automatically
    :param DeterminizationReduction reduction: reduction of the result, or None for no reduction
    :return: deterministic finite automaton, subset map (with a reduction, merged states appear as one of them)
    """
    cdef Nfa result = Nfa()
    cdef umap[StateSet, State] subset_map
    cdef mata_nfa.CFourRussiansOptions options = _c_four_russians_options(block_size, reduction)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_determinize_four_russians(c_result, dereference(c_lhs), options, &subset_map)
    return result, subset_map_to_dictionary(subset_map)

def union(Nfa lhs, Nfa rhs):
    """Performs union of lhs and rhs

    :param Nfa lhs: first automaton
    :param Nfa rhs: second automaton
    :return: union of lhs and rhs
    """
    cdef Nfa result = Nfa()
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    with nogil:
        mata_nfa.c_union_nondet(c_result, dereference(c_lhs), dereference(c_rhs))
    return result

def intersection(Nfa lhs, Nfa rhs, Symbol first_epsilon = CEPSILON):
    """Performs intersection of lhs and rhs.

    Supports epsilon symbols when preserve_epsilon is set to True.

    When computing intersection preserving epsilon transitions, create product of two NFAs, where both automata can contain ε-transitions. The product preserves the ε-transitions
     of both automata. This means that for each ε-transition of the form `s-ε->p` and each product state `(s,a)`,
     an ε-transition `(s,a)-ε->(p,a)` is created. Furthermore, for each ε-transition `s-ε->p` and `a-ε->b`,
     a product state `(s,a)-ε->(p,b)` is created.

    Automata must share alphabets.

    :param Nfa lhs: First automaton.
    :param Nfa rhs: Second automaton.
    :param Symbol first_epsilon: the smallest epsilon.
    :return: Intersection of lhs and rhs.
    """
    cdef Nfa result = Nfa()
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    with nogil:
        mata_nfa.c_intersection(c_result, dereference(c_lhs), dereference(c_rhs), first_epsilon, NULL)
    return result

def intersection_with_product_map(Nfa lhs, Nfa rhs, Symbol first_epsilon = CEPSILON):
    """Performs intersection of lhs and rhs.

    Supports epsilon symbols when preserve_epsilon is set to True.

    When computing intersection preserving epsilon transitions, create product of two NFAs, where both automata can contain ε-transitions. The product preserves the ε-transitions
     of both automata. This means that for each ε-transition of the form `s-ε->p` and each product state `(s,a)`,
     an ε-transition `(s,a)-ε->(p,a)` is created. Furthermore, for each ε-transition `s-ε->p` and `a-ε->b`,
     a product state `(s,a)-ε->(p,b)` is created.

    Automata must share alphabets.

    :param preserve_epsilon: Whether to compute intersection preserving epsilon transitions.
    :param Nfa lhs: First automaton.
    :param Nfa rhs: Second automaton.
    :return: Intersection of lhs and rhs, product map of original pairs of states to new states.
    """
    cdef Nfa result = Nfa()
    cdef umap[pair[State, State], State, CPairHash[State, State]] c_product_map
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    with nogil:
        mata_nfa.c_intersection(
            c_result, dereference(c_lhs), dereference(c_rhs), first_epsilon, &c_product_map
        )
    return result, {tuple(k): v for k, v in c_product_map}

def concatenate(Nfa lhs, Nfa rhs, use_epsilon: bool = False) -> Nfa:
    """Concatenate two NFAs.

    Supports epsilon symbols when @p use_epsilon is set to true.
    :param Nfa lhs: First automaton to concatenate.
    :param Nfa rhs: Second automaton to concatenate.
    :param use_epsilon: Whether to concatenate over an epsilon symbol.
    :return: Nfa: Concatenated automaton.
    """
    cdef Nfa result = Nfa()
    cdef bool c_use_epsilon = use_epsilon
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    with nogil:
        mata_nfa.c_concatenate(c_result, dereference(c_lhs), dereference(c_rhs), c_use_epsilon, NULL, NULL)
    return result

def concatenate_with_result_state_maps(Nfa lhs, Nfa rhs, use_epsilon: bool = False) \
        -> tuple[Nfa, dict[str, str], dict[str, str]]:
    """Concatenate two NFAs.

    :param Nfa lhs: First automaton to concatenate.
    :param Nfa rhs: Second automaton to concatenate.
    :param use_epsilon: Whether to concatenate over an epsilon symbol.
    :return: Nfa: Concatenated automaton.
    """
    cdef Nfa result = Nfa()
    cdef StateRenaming c_lhs_map
    cdef StateRenaming c_rhs_map
    cdef bool c_use_epsilon = use_epsilon
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    with nogil:
        mata_nfa.c_concatenate(
            c_result, dereference(c_lhs), dereference(c_rhs), c_use_epsilon, &c_lhs_map, &c_rhs_map
        )
    lhs_map = {}
    for key, value in c_lhs_map:
        lhs_map[key] = value
    rhs_map = {}
    for key, value in c_rhs_map:
        rhs_map[key] = value

    return result, lhs_map, rhs_map


def complement(Nfa nfa, alph.Alphabet alphabet, params = None):
    """Computes the complement of the nfa.

    :param Nfa nfa: The automaton to complement.
    :param OnTheFlyAlphabet alphabet: The alphabet of the nfa.
    :param dict params: Additional parameters:

        - "algorithm":

          - "classical": The classical algorithm determinizes the automaton, makes it complete and swaps final and
            non-final states.
          - "brzozowski": The Brzozowski algorithm determinizes the automaton using Brzozowski minimization, makes it
            complete, and swaps final and non-final states.

    :return: The complemented automaton.
    """
    cdef Nfa result = Nfa()
    # A bare `Alphabet()` is a generic wrapper around a null pointer; dereferencing it segfaulted.
    alphabet._check_initialized()
    params = params or {'algorithm': 'classical'}
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_nfa = nfa.thisptr.get()
    cdef CAlphabet* c_alphabet = alphabet.as_base().get()
    with nogil:
        mata_nfa.c_complement(c_result, dereference(c_nfa), dereference(c_alphabet), c_params)
    return result

def revert(Nfa lhs):
    """Reverses transitions in the lhs

    :param Nfa lhs: source automaton
    :return: automaton with reversed transitions
    """
    cdef Nfa result = Nfa()
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_revert(c_result, dereference(c_lhs))
    return result

def remove_epsilon(Nfa lhs, Symbol epsilon = CEPSILON):
    """Removes transitions that contain epsilon symbol.

    :param Nfa lhs: Automaton, where epsilon transitions will be removed.
    :param Symbol epsilon: Symbol representing the epsilon.
    :return: Nfa: Automaton with epsilon transitions removed.
    """
    cdef Nfa result = Nfa()
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_remove_epsilon(c_result, dereference(c_lhs), epsilon)
    return result

def minimize(Nfa lhs, params = None):
    """Minimizes the automaton lhs

    :param Nfa lhs: automaton to be minimized
    :param Dict params: Additional parameters for the minimization operation:

        - "algorithm":

          - "auto": Determinize the automaton if it is not deterministic, trim it, and minimize it with Hopcroft.
            An automaton with an empty language is returned as a single non-final initial state. This is the default.
          - "hopcroft": Run Hopcroft directly on a trimmed DFA. Raises an error for a nondeterministic input
            (except a transition-free automaton without initial states); trimming is not checked, but is required
            for minimality.
          - "hopcroft_nondet": The same normalization as "auto", followed by the Hopcroft minimization algorithm.
            Accepts any automaton.
          - "brzozowski": The Brzozowski minimization algorithm. Accepts any automaton, but determinizes twice and
            can blow up exponentially even on an input that already is a trimmed DFA.

    :return: minimized automaton
    """
    params = params or {"algorithm": "auto"}
    cdef Nfa result = Nfa()
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_lhs = lhs.thisptr.get()
    with nogil:
        mata_nfa.c_minimize(c_result, dereference(c_lhs), c_params)
    return result

def reduce_with_state_map(Nfa aut, params = None):
    """Reduce the automaton.

    :param Nfa aut: Original automaton to reduce.
    :param Dict params: Additional parameters for the reduction algorithm:

        - "algorithm":

          - "simulation": Reduce size by simulation.

    :return: (Reduced automaton, state map of original to new states)
    """
    params = params or {"algorithm": "simulation"}
    cdef StateRenaming state_map
    cdef Nfa result = Nfa()
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_aut = aut.thisptr.get()
    with nogil:
        mata_nfa.c_reduce(c_result, dereference(c_aut), &state_map, c_params)
    return result, {k: v for k, v in state_map}

def reduce(Nfa aut, params = None):
    """Reduce the automaton.

    :param Nfa aut: Original automaton to reduce.
    :param Dict params: Additional parameters for the reduction algorithm:

        - "algorithm":

          - "simulation": Reduce size by simulation.
          - "residual": Reduce size by residual construction.
        - "type":

          - "after": (Only for "algorithm": "residual") Residual construction after the last determinization.
          - "with": (Only for "algorithm": "residual") Residual construction during the last determinization.
        - "direction":

          - "forward": (Only for "algorithm": "simulation" or "residual", default) Forward simulation or residual
            construction.
          - "backward": (Only for "algorithm": "simulation" or "residual") Backward simulation or residual
            construction.

        Experimental, for small automata: "algorithm": "sat" or "qbf" computes an automaton with the minimum number of
        states using an external SAT or QBF solver, optionally with:

        - "type":

          - "nfa": (Only for "algorithm": "sat" or "qbf", default) Minimal NFA.
          - "dfa": (Only for "algorithm": "sat") Minimal deterministic automaton.
        - "solver": (Only for "algorithm": "sat" or "qbf") Command running the solver. Defaults to the environment
          variable MATA_SAT_SOLVER or MATA_QBF_SOLVER, then to a solver found in PATH (cadical, kissat,
          cryptominisat5, picosat; depqbf, caqe).
        - "epsilon": (Only for "algorithm": "sat" or "qbf") "letter" (default) treats EPSILON as an ordinary letter,
          as in simulation and residual reduction. "empty" removes EPSILON before minimizing.

    :return: Reduced automaton.
    :raises ExternalSolverNotFound: If no solver can be found or run for "algorithm": "sat" or "qbf".
    :raises RuntimeError: If the reduction fails otherwise.
    """
    params = params or {"algorithm": "simulation"}
    cdef Nfa result = Nfa()
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_aut = aut.thisptr.get()
    with nogil:
        mata_nfa.c_reduce(c_result, dereference(c_aut), NULL, c_params)
    return result

def reduce_residual_after(Nfa aut):
    """Reduce the automaton by residual construction after the last determinization.

    :param Nfa aut: Original automaton to reduce.
    :return: Reduced automaton.
    """
    cdef Nfa result = Nfa()
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_aut = aut.thisptr.get()
    with nogil:
        mata_nfa.c_reduce_residual_after(c_result, dereference(c_aut))
    return result

def reduce_residual_with(Nfa aut):
    """Reduce the automaton by residual construction during the last determinization.

    :param Nfa aut: Original automaton to reduce.
    :return: Reduced automaton.
    """
    cdef Nfa result = Nfa()
    cdef CNfa* c_result = result.thisptr.get()
    cdef CNfa* c_aut = aut.thisptr.get()
    with nogil:
        mata_nfa.c_reduce_residual_with(c_result, dereference(c_aut))
    return result

def compute_relation(Nfa lhs, params = None):
    """Computes the relation for the automaton

    :param Nfa lhs: automaton
    :param Dict params: parameters of the computed relation
    :return: computd relation
    """
    params = params or {'relation': 'simulation', 'direction': 'forward'}
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef BinaryRelation result = BinaryRelation()
    cdef CBinaryRelation* c_result = result.thisptr
    with nogil:
        c_result[0] = mata_nfa.c_compute_relation(dereference(c_lhs), c_params)
    return result

# Tests
def is_included_with_cex(Nfa lhs, Nfa rhs, alph.Alphabet alphabet = None, params = None):
    """Test inclusion between two automata

    :param Nfa lhs: smaller automaton
    :param Nfa rhs: bigger automaton
    :param alph.Alphabet alphabet: alpabet shared by two automata
    :param dict params: additional params

    Epsilon transitions are removed from copies of the operands that have them, so the counterexample
    refers to the states of those epsilon-free copies.

    :return: true if lhs is included by rhs, counter example word if not
    """
    cdef Run run = Run()
    cdef CAlphabet* c_alphabet = alph.unwrap_alphabet_or_null(alphabet)
    params = params or {'algorithm': 'antichains'}
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    cdef CRun* c_run = run.thisptr
    cdef bool result
    with nogil:
        result = mata_nfa.c_is_included(dereference(c_lhs), dereference(c_rhs), c_run, c_alphabet, c_params)
    return result, run

def is_included(Nfa lhs, Nfa rhs, alph.Alphabet alphabet = None, params = None):
    """Test inclusion between two automata

    :param Nfa lhs: smaller automaton
    :param Nfa rhs: bigger automaton
    :param alph.Alphabet alphabet: alpabet shared by two automata
    :param dict params: additional params

    Epsilon transitions are removed from copies of the operands that have them.

    :return: true if lhs is included by rhs, counter example word if not
    """
    cdef CAlphabet* c_alphabet = alph.unwrap_alphabet_or_null(alphabet)
    params = params or {'algorithm': 'antichains'}
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    cdef bool result
    with nogil:
        result = mata_nfa.c_is_included(dereference(c_lhs), dereference(c_rhs), NULL, c_alphabet, c_params)
    return result

def equivalence_check(Nfa lhs, Nfa rhs, alph.Alphabet alphabet = None, params = None) -> bool:
    """Test equivalence of two automata.

    :param Nfa lhs: Smaller automaton.
    :param Nfa rhs: Bigger automaton.
    :param alph.Alphabet alphabet: Alphabet shared by two automata.
    :param dict params: Additional params:

        - "algorithm": "naive", "antichains" or "hkc" (bisimulation up to congruence). Default: "antichains".

    Epsilon transitions are removed from copies of the operands that have them.

    :return: True if lhs is equivalent to rhs, False otherwise.
    """
    params = params or {'algorithm': 'antichains'}
    cdef umap[string, string] c_params = encode_params(params)
    cdef CNfa* c_lhs = lhs.thisptr.get()
    cdef CNfa* c_rhs = rhs.thisptr.get()
    cdef CAlphabet* c_alphabet = NULL
    cdef bool result
    if alphabet:
        c_alphabet = alphabet.as_base().get()
        with nogil:
            result = mata_nfa.c_are_equivalent(dereference(c_lhs), dereference(c_rhs), c_alphabet, c_params)
    else:
        with nogil:
            result = mata_nfa.c_are_equivalent(dereference(c_lhs), dereference(c_rhs), c_params)
    return result

def accepts_epsilon(Nfa lhs):
    """Tests if automaton accepts epsilon

    :param Nfa lhs: tested automaton
    :return: true if automaton accepts epsilon
    """
    for state in lhs.thisptr.get().initial:
        if lhs.has_final_state(state):
            return True
    return False

# Helper functions
def encode_word(alph.Alphabet alphabet, word):
    """Encodes word based on a passed alphabet

    >>> mata_nfa.Nfa.encode_word(OnTheFlyAlphabet.from_symbol_map({'a': 1, 'b': 2, "c": 0}), "abca")
    [1, 2, 0, 1]

    :param alph.Alphabet alphabet: Alphabet to encode the word with.
    :param word: list of strings representing an encoded word.
    :return: Encoded word.
    """
    cdef CAlphabet* c_alphabet = alphabet.as_base().get()
    result = mata_nfa.c_encode_word(
        c_alphabet,
        [s.encode('utf-8') for s in word]
    )
    return result.word

cdef subset_map_to_dictionary(umap[StateSet, State] subset_map):
    """Helper function that translates the unordered map to dictionary

    :param umap[StateSet, State]: map of state sets to states
    :return: subset_map as dictionary
    """
    result = {}
    cdef umap[StateSet, State].iterator it = subset_map.begin()
    while it != subset_map.end():
        key = dereference(it).first.to_vector()
        value = dereference(it).second
        result[tuple(sorted(key))] = value
        postinc(it)
    return result


# Temporary for testing
def divisible_by(k: int):
    """Constructs automaton accepting strings containing ones divisible by "k"."""
    assert k > 1
    lhs = Nfa(k+1)
    lhs.make_initial_state(0)
    lhs.add_transition(0, 0, 0)
    for i in range(1, k + 1):
        lhs.add_transition(i - 1, 1, i)
        lhs.add_transition(i, 0, i)
    lhs.add_transition(k, 1, 1)
    lhs.make_final_state(k)
    return lhs


def run_safely_external_command(cmd: str, check_results=True, quiet=True, timeout=None, **kwargs):
    """Safely runs the piped command, without executing of the shell

    Courtesy of: https://blog.avinetworks.com/tech/python-best-practices

    :param str cmd: string with command that we are executing
    :param bool check_results: check correct command exit code and raise exception in case of fail
    :param bool quiet: if set to False, then it will print the output of the command
    :param int timeout: timeout of the command
    :param dict kwargs: additional args to subprocess call
    :return: returned standard output and error
    :raises subprocess.CalledProcessError: when any of the piped commands fails
    """
    # Split
    unpiped_commands = list(map(str.strip, cmd.split(" | ")))
    cmd_no = len(unpiped_commands)

    # Run the command through pipes
    objects: List[subprocess.Popen] = []
    for i in range(cmd_no):
        executed_command = shlex.split(unpiped_commands[i])

        # set streams
        stdin = None if i == 0 else objects[i-1].stdout
        stderr = subprocess.STDOUT if i < (cmd_no - 1) else subprocess.PIPE

        # run the piped command and close the previous one
        piped_command = subprocess.Popen(
            executed_command,
            shell=False, stdin=stdin, stdout=subprocess.PIPE, stderr=stderr, **kwargs
        )
        if i != 0:
            objects[i-1].stdout.close()  # type: ignore
        objects.append(piped_command)

    try:
        # communicate with the last piped object
        cmdout, cmderr = objects[-1].communicate(timeout=timeout)

        for i in range(len(objects) - 1):
            objects[i].wait(timeout=timeout)

    except subprocess.TimeoutExpired:
        for process in objects:
            process.terminate()
        raise

    # collect the return codes
    if check_results:
        for i in range(cmd_no):
            if objects[i].returncode:
                if not quiet and (cmdout or cmderr):
                    print(f"captured stdout: {cmdout.decode('utf-8')}", 'red')
                    print(f"captured stderr: {cmderr.decode('utf-8')}", 'red')
                raise subprocess.CalledProcessError(
                    objects[i].returncode, unpiped_commands[i]
                )

    return cmdout, cmderr


def get_elements_from_bool_vec(bool_vec: list[int]):
    cdef CBoolVector c_bool_vec = CBoolVector(bool_vec)
    cdef StateSet c_states
    mata_nfa.get_elements(&c_states, c_bool_vec)
    return { state for state in c_states }

# On the fly configuration of the library
_store = {
    'node_style': {
        "style": "filled",
        "color": "darkblue",
        "fillcolor": "lightsteelblue",
        "fontname": "Courier-Bold",
        "width": "0.3",
        "height": "0.3",
        "fontsize": "12",
        "fixedsize": "true",
        "penwidth": "1.5",
    },
    'edge_style': {
        "penwidth": "1.5",
        "color": "midnightblue",
    },
    'alphabet': None,
}


def store():
    """
    Returns the configuration of the library
    """
    return _store
