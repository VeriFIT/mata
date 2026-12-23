from array import array
from collections.abc import Iterable, Iterator
from enum import IntEnum
from typing import Any, Literal, Required, Self, TypedDict, overload

import networkx
import pandas

import libmata.alphabets as alph
from libmata.alphabets import Symbol
from libmata.utils import BinaryRelation

State = int

STATE_BITS: int
"""Width of a state in bits that Mata was built with (CMake option MATA_STATE_BITS)."""
MAX_STATE: State
"""The "no state" sentinel; states are 0 to MAX_STATE - 1."""

def epsilon() -> Symbol: ...

class Run:
    """Wrapper over the run in NFA."""
    def __init__(self, *args, **kwargs) -> None:
        """Constructor of the transition

        :param State source: source state
        :param Symbol s: symbol
        :param State target: target state
        """
    @property
    def word(self) -> list[Symbol]: ...
    @word.setter
    def word(self, value: list[Symbol]) -> None: ...
    @property
    def path(self) -> list[State]: ...
    @path.setter
    def path(self, value: list[State]) -> None: ...

class Transition:
    """Wrapper over the transitions in NFA."""
    @property
    def source(self) -> State:
        """
        :return: source state of the transition
        """
    @property
    def symbol(self) -> Symbol:
        """
        :return: symbol for the transition
        """
    @property
    def target(self) -> State:
        """
        :return: target state of the transition
        """
    def __init__(self, source: State = 0, s: Symbol = 0, target: State = 0) -> None:
        """Constructor of the transition

        :param State source: source state
        :param Symbol s: symbol
        :param State target: target state
        """
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

class SymbolPost:
    """Wrapper over pair of symbol and states for transitions"""
    @property
    def symbol(self) -> Symbol: ...
    @symbol.setter
    def symbol(self, value: Symbol) -> None: ...
    @property
    def targets(self) -> list[State]: ...
    @targets.setter
    def targets(self, value) -> None: ...
    def __init__(self, symbol: Symbol, states: list[State]) -> None: ...
    def __lt__(self, other: object) -> bool: ...
    def __gt__(self, other: object) -> bool: ...
    def __le__(self, other: object) -> bool: ...
    def __ge__(self, other: object) -> bool: ...
    def __eq__(self, other: object) -> bool: ...

class Delta:
    """Wrapper over the transition relation (`Delta`) of an automaton, allowing operations on transitions similar
    to the C++ interface, e.g. `nfa.delta.add(source, symbol, target)`.

    Obtained through `Nfa.delta`/`Nft.delta`; not meant to be instantiated directly. It holds a shared pointer to
    the owning automaton, so it stays valid even if the `Nfa`/`Nft` it was obtained from is garbage collected while
    a reference to its `.delta` is still kept.
    """
    @overload
    def add(self, source: Transition) -> None: ...
    @overload
    def add(
        self,
        source: State,
        symbol: Symbol | str,
        target: State,
        alphabet: alph.Alphabet = None,
    ) -> None: ...
    @overload
    def add(
        self,
        source: State,
        symbol: Symbol | str,
        target: Iterable[State],
        alphabet: alph.Alphabet = None,
    ) -> None: ...
    def add_transitions(
        self,
        sources: Iterable[State],
        symbols: Iterable[Symbol],
        targets: Iterable[State],
    ) -> None:
        """Add multiple transitions from sequences of sources, symbols, and targets.

        All three sequences must have equal length. Invalid input raises without modifying the automaton.
        """
    def add_transitions_from(self, triples: Iterable[tuple[State, Symbol, State]]) -> None:
        """Add multiple transitions from an iterable of (source, symbol, target) triples.

        Equivalent to add_transitions() but accepting a single iterable. Invalid input raises without modifying.
        """
    @overload
    def remove(self, source: Transition) -> None: ...
    @overload
    def remove(self, source: State, symbol: Symbol, target: State) -> None: ...
    @overload
    def contains(self, source: Transition) -> bool: ...
    @overload
    def contains(self, source: State, symbol: Symbol, target: State) -> bool: ...
    def __contains__(self, item: Transition | tuple[State, Symbol, State]) -> bool: ...
    def clear(self) -> None:
        """Remove all transitions from Delta."""
    def empty(self) -> bool:
        """Check whether Delta contains no transitions."""
    def num_of_transitions(self) -> int:
        """Get the number of transitions in Delta."""
    def __len__(self) -> int: ...
    def num_of_states(self) -> int:
        """Get the number of states for which Delta has allocated a state post."""
    def uses_state(self, state: State) -> bool:
        """Check whether `state` is used in Delta."""
    def state_post(self, state: State) -> list[SymbolPost]:
        """Get the outgoing transitions from `state`, grouped by symbol."""
    def __getitem__(self, state: State) -> list[SymbolPost]: ...
    def transitions(self) -> Iterable[Transition]:
        """Iterate over all transitions in Delta."""
    def __iter__(self) -> Iterator[Transition]: ...
    def get_transitions_from(self, source: State) -> list[Transition]:
        """Get the transitions leading from `source`."""
    def iter_transitions_from(self, source: State) -> Iterator[Transition]:
        """Iterate over transitions from a source state (streaming form).

        For a list, use get_transitions_from().
        """
    def get_transitions_to(self, target: State) -> list[Transition]:
        """Get the transitions leading to `target`."""
    def get_transitions_between(self, source: State, target: State) -> list[Transition]:
        """Get the transitions leading from `source` to `target`."""
    def get_used_symbols(self) -> set[Symbol]:
        """Get the set of symbols used on the transitions in Delta."""
    def get_max_symbol(self) -> Symbol:
        """Get the greatest symbol used on the transitions, epsilons included."""
    def epsilon_closure(self, states: Iterable[State], epsilons: Iterable[Symbol] | None = None) -> set[State]:
        """Compute the epsilon closure of `states` over `epsilons`.

        :param states: Iterable of source states to close.
        :param epsilons: Epsilon symbols to close over; `None` means the default epsilon symbol.
        """
    def post(
        self,
        states: Iterable[State],
        symbol: Symbol,
        epsilon_closure_opt: str = "none",
        epsilons: Iterable[Symbol] | None = None,
    ) -> set[State]:
        """Get the successors of `states` over `symbol`, with epsilon closures applied as requested.

        :param states: Iterable of source states to step from.
        :param symbol: Symbol to step over.
        :param epsilon_closure_opt: One of 'none', 'before', 'after', 'before-and-after'.
        :param epsilons: Epsilon symbols to close over; `None` means the default epsilon symbol.
        """
    def __eq__(self, other: Self) -> bool: ...

class RegexPrintMode(IntEnum):
    """What `Nfa.to_regex_str()` optimizes for."""

    Fast = 0
    Readable = 1

class Nfa:
    """Wrapper over NFA

    Note: In order to add more properties to Nfa, see `nfa.pxd`, where there is forward declaration
    """
    def __init__(self, state_number: int = 0, alphabet: alph.Alphabet = None, label: Any = None) -> None:
        """Constructor of the NFA.

        :param int state_number: number of states in automaton
        :param alph.Alphabet alphabet: alphabet corresponding to the automaton
        """
    def deepcopy(self) -> Self:
        """Deepcopy Nfa using C++ copy constructor."""
    def __copy__(self) -> Self:
        """Copy the automaton with the C++ copy constructor; the copy shares the label and the alphabet."""
    def __deepcopy__(self, memo: dict[int, Any]) -> Self:
        """Copy the automaton with the C++ copy constructor and deep-copy the label; the alphabet stays shared."""
    @property
    def label(self) -> Any: ...
    @label.setter
    def label(self, value: Any) -> None: ...
    def __reduce__(self) -> tuple:
        """Pickle support: rebuild from the states, initial and final states and `transitions_as_arrays()`.

        The alphabet and the label are pickled with the automaton, so they must be picklable themselves.
        The label is pickled as state after the automaton, so it may refer back to the automaton.
        """
    def __setstate__(self, label: Any) -> None:
        """Restore the label pickled by `__reduce__`."""
    @property
    def initial_states(self) -> list[State]: ...
    @initial_states.setter
    def initial_states(self, value: list[State]) -> None: ...
    @property
    def final_states(self) -> list[State]: ...
    @final_states.setter
    def final_states(self, value: list[State]) -> None: ...
    @property
    def delta(self) -> Delta:
        """The transition relation of the automaton.

        Returns a live view over the automaton's transitions, allowing operations similar to the C++ interface,
        e.g. `nfa.delta.add(source, symbol, target)`, `nfa.delta.contains(...)`, or iterating `for t in nfa.delta`.
        """
    def is_state(self, state: State) -> bool:
        """Tests if state is in the automaton

        :param int state: tested state
        :return: true if state is in the automaton
        """
    def add_new_state(self) -> State:
        """Adds new state to automaton

        :return: number of the state
        """
    def add_state(self, state: State) -> State:
        """Adds passed state to the automaton.

        :return: number of the state
        """
    def make_initial_state(self, state: State) -> None:
        """Makes specified state from the automaton initial.

        :param State state: State to be made initial.
        """
    def make_initial_states(self, states: list[State]) -> None:
        """Makes specified states from the automaton initial.

        :param list states: List of states to be made initial.
        """
    def has_initial_state(self, st: State) -> bool:
        """Tests if automaton contains given state

        :param State st: tested state
        :return: true if automaton contains given state
        """
    def remove_initial_state(self, state: State) -> None:
        """Removes state from initial state set of the automaton.

        :param State state: State to be removed from initial states.
        """
    def clear_initial(self) -> None:
        """Clears initial state set of the automaton."""
    def make_final_state(self, state: State) -> None:
        """Makes specified state from the automaton final.

        :param State state: State to be made final.
        """
    def make_final_states(self, states: list[State]) -> None:
        """Makes specified states from the automaton final.

        :param vector[State] states: List of states to be made final.
        """
    def has_final_state(self, st: State) -> bool:
        """Tests if automaton contains given state

        :param State st: tested state
        :return: true if automaton contains given state
        """
    def remove_final_state(self, state: State) -> None:
        """Removes state from final state set of the automaton.

        :param State state: State to be removed from final states.
        """
    def clear_final(self) -> Self:
        """Clears final state set of the automaton."""
    def unify_initial(self, force_new_state: bool = False) -> Self:
        """Unify initial states into a single new initial state."""
    def unify_final(self, force_new_state: bool = False) -> Self:
        """Unify final states into a single new final state."""
    def add_transition_object(self, tr: Transition) -> None:
        """Adds transition to automaton

        :param Transition tr: added transition
        """
    @overload
    def add_transition(
        self,
        source: State,
        symbol: Symbol,
        target: State,
        alphabet: alph.Alphabet = None,
    ) -> None:
        """Constructs transition and adds it to automaton

        :param State source: source state
        :param Symbol symbol: symbol
        :param State target: target state
        :param alph.Alphabet alphabet: alphabet of the transition
        """
    @overload
    def add_transition(self, source: State, symbol: str, target: State, alphabet: alph.Alphabet) -> None:
        """Constructs transition and adds it to automaton

        :param State source: source state
        :param Symbol symbol: symbol
        :param State target: target state
        :param alph.Alphabet alphabet: alphabet of the transition
        """
    def remove_trans(self, tr: Transition) -> None:
        """Removes transition from the automaton.

        :param Transition tr: Transition to be removed.
        """
    def remove_trans_raw(self, source: State, symbol: Symbol, target: State) -> None:
        """Constructs transition and removes it from the automaton.

        :param State source: Source state of the transition to be removed.
        :param Symbol symbol: Symbol of the transition to be removed.
        :param State target: Target state of the transition to be removed.
        """
    def has_transition(self, source: State, symbol: Symbol, target: State) -> bool:
        """Tests if automaton contains transition

        :param State source: source state
        :param Symbol symbol: symbol
        :param State target: target state
        :return: true if automaton contains transition
        """
    def get_num_of_transitions(self) -> int:
        """Returns number of transitions in automaton

        :return: number of transitions in automaton
        """
    def clear(self) -> None:
        """Clears all of the internals in the automaton"""
    def num_of_states(self) -> int:
        """Get the current number of states in the whole automaton.
        :return: The number of states.
        """
    def iterate(self) -> Iterator[Transition]:
        """Iterate over all transitions (streaming form).

        For a list, use get_trans_as_sequence().
        """
    def get_transitions_from_state(self, state: State) -> list[SymbolPost]:
        """Returns list of SymbolPost for the given state

        :param State state: state for which we are getting the transitions
        :return: SymbolPost
        """
    def get_transitions_to_state(self, state_to: State) -> list[Transition]:
        """Get transitions leading to state_to (state_to is their target state).

        :return: List mata_nfa.CTrans: List of transitions leading to state_to.
        """
    def get_trans_as_sequence(self) -> list[Transition]:
        """Get automaton transitions as a sequence (materializes iterate()).

        For streaming, use iterate().

        :return: List of automaton transitions.
        """
    def iter_transitions_from(self, state: State) -> Iterator[Transition]:
        """Iterate over transitions from a source state (streaming form).

        For a list, use get_trans_from_state_as_sequence().
        """
    def get_trans_from_state_as_sequence(self, source: State) -> list[Transition]:
        """Get automaton transitions from source as a sequence (materializes iter_transitions_from()).

        For streaming, use iter_transitions_from().

        :return: List of automaton transitions.
        """
    def get_useful_states(self) -> set[State]:
        """Get useful states (states which are reachable and terminating at the same time).

        :return: A set of useful states.
        """
    def get_reachable_states(self) -> set[State]:
        """Get reachable states.

        :return: A set of reachable states.
        """
    def get_terminating_states(self) -> set[State]:
        """Get terminating states (states with a path from them leading to any final state).

        :return: A set of terminating states.
        """
    def trim(self) -> Self:
        """Remove inaccessible (unreachable) and not co-accessible (non-terminating) states.

        Remove states which are not accessible (unreachable; state is accessible when the state is the endpoint of a path
         starting from an initial state) or not co-accessible (non-terminating; state is co-accessible when the state is
         the starting point of a path ending in a final state).
        :return: Self.
        """
    def trim_with_state_map(self) -> tuple[Self, dict[State, State]]:
        """Remove inaccessible (unreachable) and not co-accessible (non-terminating) states.

        Remove states which are not accessible (unreachable; state is accessible when the state is the endpoint of a path
         starting from an initial state) or not co-accessible (non-terminating; state is co-accessible when the state is
         the starting point of a path ending in a final state).

        :return: Self, State map of original to new states.
        """
    def concatenate(self, other: Self) -> Self:
        """Concatenate 'self' with 'other' in-place.

        :return: Self
        """
    def union(self, other: Self) -> Self:
        """Make union of 'self' with 'other' in-place.

        :return: Self
        """
    def is_lang_empty(self, run: Run = None) -> bool:
        """Check if language of automaton is empty.

        :return: true if the language of NFA is empty; path of states as a counter example if not.
        """
    def is_deterministic(self) -> bool:
        """Tests if the NFA is determinstic.

        :return: true if the NFA is deterministic.
        """
    def is_acyclic(self) -> bool:
        """Check whether the part of the automaton graph reachable from the initial states is acyclic."""
    def is_identical(self, other: Nfa) -> bool:
        """Check whether this automaton and `other` have the same states and transitions."""
    def is_minimal(self) -> bool:
        """Tests if the NFA is a minimal deterministic automaton of its language, as returned by minimize().

        :return: true if the NFA is minimal.
        """
    def is_complete(self, alphabet: alph.Alphabet = None) -> bool:
        """Test if automaton is complete.

        :param alph.Alphabet alphabet: Alphabet to check completeness againts. If 'None', self.alphabet is used. If
          self.alphabet is empty, throws an exception.
        :return: true if the automaton is complete.
        """
    def get_one_letter_aut(self) -> Self:
        """Unify transitions to create a directed graph with at most a single transition between two states (using only
         one letter for all transitions).

        :return: mata_nfa.Nfa: One letter automaton representing a directed graph.
        """
    def is_epsilon(self, symbol: Symbol) -> bool:
        """Check whether passed symbol is epsilon symbol or not.

        :param Symbol symbol: The symbol to check.
        :return: True if the passed symbol is epsilon symbol, False otherwise.
        """
    def to_regex_str(
        self,
        mode: RegexPrintMode = RegexPrintMode.Fast,
        alphabet: alph.Alphabet | None = None,
    ) -> str:
        """Transforms the language of the automaton to a regular expression string.

        :param RegexPrintMode mode: `Fast` to optimize conversion speed, `Readable` to optimize readability.
        :param alph.Alphabet alphabet: Alphabet to name the symbols with; the automaton's own alphabet when `None`.
        :return: The language of the automaton as an RE2 regular expression.
        """
    def to_smtlib_regex_str(
        self,
        mode: RegexPrintMode = RegexPrintMode.Fast,
        alphabet: alph.Alphabet | None = None,
    ) -> str:
        """Return the automaton's language as an SMT-LIB regular expression term."""
    def to_mata_str(self, alphabet: alph.Alphabet | None = None, encoding: str = "utf-8") -> str:
        """Transforms the automaton to a mata-format string.

        :param alph.Alphabet alphabet: Alphabet to name the symbols with; the automaton's own alphabet when `None`.
        :param str encoding: Encoding of the produced string.
        :return: The automaton in the mata format.
        """
    def to_dot_file(
        self,
        output_file: str = "aut.dot",
        output_format: str = "pdf",
        decode_ascii_chars: bool = False,
        use_intervals: bool = False,
        max_label_length: int = -1,
    ) -> None:
        """Transforms the automaton to dot format.

        By default, the result is saved to `aut.dot`, and further to `aut.dot.pdf`.

        One can choose other format that is supported by graphviz format (e.g. pdf or png).

        :param str output_file: name of the output file where the automaton will be stored
        :param str output_format: format of the output file (pdf/png/etc)
        :param bool decode_ascii_chars: whether to decode ascii codes
        :param bool use_intervals: whether to use intervals ([1-3] instead of [1,2,3])
        :param int max_label_lenght: maximum label length (-1 means no limit, 0 means no label)
        """
    def to_dot_str(
        self,
        encoding: str = "utf-8",
        decode_ascii_chars: bool = False,
        use_intervals: bool = False,
        max_label_lenght: int = -1,
    ) -> str:
        """Transforms the automaton to dot format string

        :param str encoding: encoding of the dot string
        :param bool decode_ascii_chars: whether to decode ascii codes
        :param bool use_intervals: whether to use intervals ([1-3] instead of [1,2,3])
        :param int max_label_lenght: maximum label length (-1 means no limit, 0 means no label)
        :return: string with dot representation of the automaton
        """
    def transitions_as_arrays(self) -> tuple[array, array, array]:
        """Export all transitions as three parallel `array('q')` arrays: sources, symbols, targets.

        One C++ pass fills typed int64 buffers instead of building one Python object per transition.
        The order matches `iterate()` (source state, then symbol, then target).

        :return: Tuple `(sources, symbols, targets)` of `array.array` with typecode 'q'.
        """
    def to_dataframe(self) -> pandas.DataFrame:
        """Transforms the automaton to DataFrame format.

        Transforms the automaton into pandas.DataFrame format,
        that is suitable for further (statistical) analysis.
        The resulting DataFrame is in tabular format, with
        'source', 'symbol' and 'target' as the columns

        :return: automaton represented as a pandas dataframe
        """
    def to_networkx_graph(self) -> networkx.Graph:
        """Transforms the automaton into networkx.Graph

        Transforms the automaton into networkx.Graph format,
        that is represented as graph with edges (source, target) with
        additional properties.

        Each symbol is added as a property to each edge. If multiple symbols
        exist on the same edge, they are accumulated into a sorted 'symbols' list.
        Single-symbol edges retain the scalar 'symbol' attribute for compatibility.

        :return:
        """
    def post_map_of(self, st: State, alphabet: alph.Alphabet) -> dict[Symbol, set[State]]:
        """Returns mapping of symbols to set of states.

        :param State st: source state
        :param alph.Alphabet alphabet: alphabet of the post
        :return: dictionary mapping symbols to set of reachable states from the symbol
        """
    def post_of(self, states: list[State], symbol: Symbol) -> set[State]:
        """Returns sets of reachable states from set of states through a symbol

        :param StateSet states: set of states
        :param Symbol symbol: source symbol
        :return: set of reachable states
        """
    def remove_epsilon_inplace(self, epsilon: Symbol = ...) -> Self:
        """Removes transitions which contain epsilon symbol.

        TODO: Possibly there may be issue with setting the size of the automaton beforehand?

        :param Symbol epsilon: Symbol representing the epsilon symbol.
        """
    def epsilon_symbol_posts(self, state: State, epsilon: Symbol = ...) -> SymbolPost | None:
        """Get epsilon transitions for a state.

        :param state: State to get epsilon transitions for.
        :param epsilon: Epsilon symbol.
        :return: Epsilon transitions if there are any epsilon transitions for the passed state. None otherwise.
        """
    def is_universal(
        self,
        alphabet: alph.Alphabet,
        params: dict[Literal["algorithm"], str] | None = None,
    ) -> bool:
        """Tests if NFA is universal with regard to the given alphabet.

        :param OnTheFlyAlphabet alphabet: on the fly alphabet.
        :param dict params: additional params to the function, currently supports key 'algorithm',
            which determines used universality test.

        Epsilon transitions are removed from a copy of the automaton before the check, and epsilon in the alphabet
        is ignored.

        :return: true if NFA is universal.
        """
    def is_in_lang(self, word: list[Symbol], use_epsilon: bool = False, match_prefix: bool = False) -> bool:
        """Tests if word is in language.

        :param vector[Symbol] word: tested word.
        :param bool use_epsilon: whether the automaton uses epsilon transitions.
        :param bool match_prefix: whether to match prefix of the word.
        :return: true if word is in language of the NFA.
        """
    def read_word(self, word: list[Symbol], use_epsilon: bool = False) -> set[State]:
        """Read word and return the set of states the automaton ends up in.

        :param word: word to read.
        :param use_epsilon: whether the automaton uses epsilon transitions.
        :return: set of all reachable states after reading the word.
                 If the word cannot be read, the returned set is empty.
                 Note: Returns all reachable states, not just final states.
                 Use is_in_lang() if you need to check language membership.

        """
    def read_word_det(self, word: list[Symbol]) -> State:
        """Read word and return the state the deterministic automaton ends up in.

        The automaton must be deterministic, otherwise the result is undefined.

        :param word: word to read.
        :return: The reached state or -1 if the word cannot be read.
        """
    def get_word_for_path(self, path: list[State]) -> tuple[list[Symbol], bool]:
        """For a given path (set of states) returns a corresponding word

        >>> lhs.get_word_for_path([0, 1, 2])
        ([1, 1], True)

        :param Nfa lhs: source automaton
        :param list path: list of states
        :return: pair of word (list of symbols) and true or false, whether the search was successful
        """
    def get_words(self, max_length: int) -> set[tuple[Symbol, ...]]:
        """Get the set of all words in the language of the automaton whose length is <= `max_length`."""
    def get_words_lazy(self, max_length: int | None = None) -> Iterator[tuple[Symbol, ...]]:
        """Lazily enumerate the words in the language of the automaton whose length is <= `max_length`."""
    def make_complete(self, sink_state: State, alphabet: alph.Alphabet) -> bool:
        """Makes NFA complete.

        :param Symbol sink_state: sink state of the automaton
        :param OnTheFlyAlphabet alphabet: alphabet to make complete against.
        :return: True if the automaton was modified, False if already complete.
        """
    def get_symbols(self) -> set[Symbol]:
        """Return a set of symbols used on the transitions in NFA.

        :return: Set of symbols.
        """
    @property
    def alphabet(self) -> alph.Alphabet | None:
        """The alphabet used by the automaton, or `None` if it has none."""
    def resolve_alphabet(self, alphabet: alph.Alphabet = None) -> alph.Alphabet:
        """Resolve which alphabet to use for the current operation.

        Priority order: `alphabet`, when given; `self.alphabet`, when set; otherwise an alphabet built on the fly
        from the symbols used on the NFA's transitions.

        :param alph.Alphabet alphabet: Explicit alphabet to use, taking precedence over `self.alphabet`.
        :return: The resolved alphabet.
        """
    def get_symbols_to_work_with(self, alphabet: alph.Alphabet = None) -> set[Symbol]:
        """Get the set of symbols to work with for the current operation.

        :param alph.Alphabet alphabet: Explicit alphabet to use, taking precedence over `self.alphabet`.
        :return: Symbols of the alphabet resolved via `resolve_alphabet(alphabet)`.
        """

# Operations
class _DeterminizeParams(TypedDict, total=False):
    algorithm: Required[Literal["four_russians", "classical"]]
    reduction: Literal["none", "bisimulation", "simulation", "adaptive"]

def determinize_with_subset_map(
    lhs: Nfa, params: _DeterminizeParams | None = None
) -> tuple[Nfa, dict[tuple[State], State]]:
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

def determinize(lhs: Nfa, params: _DeterminizeParams | None = None) -> Nfa:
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

class DeterminizationReduction(IntEnum):
    """Reduction of a determinized automaton: a smaller DFA for the same language, not always minimal."""

    Bisimulation = 1
    Simulation = 2
    Adaptive = 3

def determinize_four_russians(lhs: Nfa, block_size: int = 0, reduction: DeterminizationReduction | None = None) -> Nfa:
    """Determinize the lhs automaton by the "Four Russians" subset construction.

    The same construction as the default of `determinize()`, with its options. With a reduction, gives a smaller DFA
    for the same language.

    :param Nfa lhs: non-deterministic finite automaton
    :param int block_size: NFA states per block: 1 (no tables), 2, 4, ..., 64, or 0 to choose automatically
    :param DeterminizationReduction reduction: reduction of the result, or None for no reduction
    :return: deterministic finite automaton
    """

def determinize_four_russians_with_subset_map(
    lhs: Nfa, block_size: int = 0, reduction: DeterminizationReduction | None = None
) -> tuple[Nfa, dict[tuple[State], State]]:
    """Determinize the lhs automaton by the "Four Russians" subset construction, see `determinize_four_russians()`.

    :param Nfa lhs: non-deterministic finite automaton
    :param int block_size: NFA states per block: 1 (no tables), 2, 4, ..., 64, or 0 to choose automatically
    :param DeterminizationReduction reduction: reduction of the result, or None for no reduction
    :return: deterministic finite automaton, subset map (with a reduction, merged states appear as one of them)
    """

def union(lhs: Nfa, rhs: Nfa) -> Nfa:
    """Performs union of lhs and rhs

    :param Nfa lhs: first automaton
    :param Nfa rhs: second automaton
    :return: union of lhs and rhs
    """

def intersection(lhs: Nfa, rhs: Nfa, first_epsilon: Symbol = ...) -> Nfa:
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

def intersection_with_product_map(
    lhs: Nfa, rhs: Nfa, first_epsilon: Symbol = ...
) -> tuple[Nfa, dict[tuple[State, State], State]]:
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

def concatenate(lhs: Nfa, rhs: Nfa, use_epsilon: bool = False) -> Nfa:
    """Concatenate two NFAs.

    Supports epsilon symbols when @p use_epsilon is set to true.
    :param Nfa lhs: First automaton to concatenate.
    :param Nfa rhs: Second automaton to concatenate.
    :param use_epsilon: Whether to concatenate over an epsilon symbol.
    :return: Nfa: Concatenated automaton.
    """

def concatenate_with_result_state_maps(
    lhs: Nfa, rhs: Nfa, use_epsilon: bool = False
) -> tuple[Nfa, dict[str, str], dict[str, str]]:
    """Concatenate two NFAs.

    :param Nfa lhs: First automaton to concatenate.
    :param Nfa rhs: Second automaton to concatenate.
    :param use_epsilon: Whether to concatenate over an epsilon symbol.
    :return: Nfa: Concatenated automaton.
    """

def complement(
    nfa: Nfa,
    alphabet: alph.Alphabet,
    params: dict[Literal["algorithm"], Literal["classical", "brzozowski"]] | None = None,
) -> Nfa:
    """Computes the complement of the nfa.

    :param Nfa nfa: The automaton to complement.
    :param OnTheFlyAlphabet alphabet: The alphabet of the nfa.
    :param dict params: Additional parameters.
      - "algorithm":
        - "classical": The classical algorithm determinizes the automaton, makes it complete and swaps final and
                        non-final states.
        - "brzozowski": The Brzozowski algorithm determinizes the automaton using Brzozowski minimization, makes it
                         complete, and swaps final and non-final states.
    :return: The complemented automaton.
    """

def revert(lhs: Nfa) -> Nfa:
    """Reverses transitions in the lhs

    :param Nfa lhs: source automaton
    :return: automaton with reversed transitions
    """

def remove_epsilon(lhs: Nfa, epsilon: Symbol = ...) -> Nfa:
    """Removes transitions that contain epsilon symbol.

    :param Nfa lhs: Automaton, where epsilon transitions will be removed.
    :param Symbol epsilon: Symbol representing the epsilon.
    :return: Nfa: Automaton with epsilon transitions removed.
    """

def minimize(
    lhs: Nfa,
    params: dict[Literal["algorithm"], Literal["brzozowski", "hopcroft"]] | None = None,
) -> Nfa:
    """Minimizes the automaton lhs

    :param Nfa lhs: automaton to be minimized
    :param Dict params: Additional parameters for the minimization operation:
      - "algorithm":
        - "brzozowski": The Brzozowski minimization algorithm.
        - "hopcroft": The Hopcroft minimization algorithm, only works on trimmed (no useless states) DFAs as input.
    :return: minimized automaton
    """

def reduce_with_state_map(
    aut: Nfa, params: dict[Literal["algorithm"], Literal["simulation"]] | None = None
) -> tuple[Nfa, dict[State, State]]:
    """Reduce the automaton.

    :param Nfa aut: Original automaton to reduce.
    :param Dict params: Additional parameters for the reduction algorithm:
        - "algorithm":
          - "simulation": Reduce size by simulation.
    :return: (Reduced automaton, state map of original to new states)
    """

class _ResidualReduceParams(TypedDict):
    algorithm: Literal["residual"]
    type: Literal["after", "with"]
    direction: Literal["forward", "backward"]

class _SatReduceParams(TypedDict, total=False):
    algorithm: Required[Literal["sat"]]
    type: Literal["nfa", "dfa"]
    solver: str

class _QbfReduceParams(TypedDict, total=False):
    algorithm: Required[Literal["qbf"]]
    type: Literal["nfa"]
    solver: str

class ExternalSolverNotFound(RuntimeError):
    """Raised when no external SAT or QBF solver can be found or run for reduce() with "sat" or "qbf"."""

def reduce(
    aut: Nfa,
    params: dict[Literal["algorithm"], Literal["simulation"]]
    | _ResidualReduceParams
    | _SatReduceParams
    | _QbfReduceParams
    | None = None,
) -> Nfa:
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
          - "forward": (Only for "algorithm": "residual") Forward residual construction.
          - "backward": (Only for "algorithm": "residual") Backward residual construction.
        Experimental, for small automata: "algorithm": "sat" or "qbf" computes an automaton with the minimum number of
        states using an external SAT or QBF solver, optionally with:
        - "type":
          - "nfa": (Only for "algorithm": "sat" or "qbf", default) Minimal NFA.
          - "dfa": (Only for "algorithm": "sat") Minimal deterministic automaton.
        - "solver": (Only for "algorithm": "sat" or "qbf") Command running the solver. Defaults to the environment
          variable MATA_SAT_SOLVER or MATA_QBF_SOLVER, then to a solver found in PATH (cadical, kissat,
          cryptominisat5, picosat; depqbf, caqe).
    :return: Reduced automaton.
    :raises ExternalSolverNotFound: If no solver can be found or run for "algorithm": "sat" or "qbf".
    :raises RuntimeError: If the reduction fails otherwise.
    """

def reduce_residual_after(aut: Nfa) -> Nfa:
    """Reduce the automaton by residual construction after the last determinization.

    :param Nfa aut: Original automaton to reduce.
    :return: Reduced automaton.
    """

def reduce_residual_with(aut: Nfa) -> Nfa:
    """Reduce the automaton by residual construction during the last determinization.

    :param Nfa aut: Original automaton to reduce.
    :return: Reduced automaton.
    """

def compute_relation(lhs: Nfa, params: dict[str, str] | None = None) -> BinaryRelation:
    """Computes the relation for the automaton

    :param Nfa lhs: automaton
    :param Dict params: parameters of the computed relation
    :return: computd relation
    """

# Tests
def is_included_with_cex(
    lhs: Nfa,
    rhs: Nfa,
    alphabet: alph.Alphabet = None,
    params: dict[str, str] | None = None,
) -> tuple[bool, Run]:
    """Test inclusion between two automata

    :param Nfa lhs: smaller automaton
    :param Nfa rhs: bigger automaton
    :param alph.Alphabet alphabet: alpabet shared by two automata
    :param dict params: additional params

    Epsilon transitions are removed from copies of the operands that have them, so the counterexample
    refers to the states of those epsilon-free copies.

    :return: true if lhs is included by rhs, counter example word if not
    """

def is_included(
    lhs: Nfa,
    rhs: Nfa,
    alphabet: alph.Alphabet = None,
    params: dict[str, str] | None = None,
) -> bool:
    """Test inclusion between two automata

    :param Nfa lhs: smaller automaton
    :param Nfa rhs: bigger automaton
    :param alph.Alphabet alphabet: alpabet shared by two automata
    :param dict params: additional params

    Epsilon transitions are removed from copies of the operands that have them.

    :return: true if lhs is included by rhs, counter example word if not
    """

def equivalence_check(
    lhs: Nfa,
    rhs: Nfa,
    alphabet: alph.Alphabet = None,
    params: dict[str, str] | None = None,
) -> bool:
    """Test equivalence of two automata.

    :param Nfa lhs: Smaller automaton.
    :param Nfa rhs: Bigger automaton.
    :param alph.Alphabet alphabet: Alphabet shared by two automata.
    :param dict params: Additional params:
    - "algorithm": "antichains"

    Epsilon transitions are removed from copies of the operands that have them.

    :return: True if lhs is equivalent to rhs, False otherwise.
    """

def accepts_epsilon(lhs: Nfa) -> bool:
    """Tests if automaton accepts epsilon

    :param Nfa lhs: tested automaton
    :return: true if automaton accepts epsilon
    """

# Helper functions
def encode_word(alphabet: alph.Alphabet, word: Iterable[str]) -> list[Symbol]:
    """Encodes word based on a passed alphabet

    >>> mata_nfa.Nfa.encode_word(OnTheFlyAlphabet.from_symbol_map({'a': 1, 'b': 2, "c": 0}), "abca")
    [1, 2, 0, 1]

    :param alph.Alphabet alphabet: Alphabet to encode the word with.
    :param word: list of strings representing an encoded word.
    :return: Encoded word.
    """

# Temporary for testing
def divisible_by(k: int) -> Nfa:
    """Constructs automaton accepting strings containing ones divisible by "k"."""

def run_safely_external_command(
    cmd: str,
    check_results: bool = True,
    quiet: bool = True,
    timeout: int | None = None,
    **kwargs,
) -> tuple[str, str] | tuple[bytes, bytes]:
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

def get_elements_from_bool_vec(bool_vec: list[int]) -> set[State]: ...
def store() -> dict[str, None | dict[str, str]]: ...
