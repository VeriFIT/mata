from libcpp cimport bool
from libcpp.optional cimport optional
from libcpp.set cimport set as cset
from libcpp.unordered_set cimport unordered_set as uset
from libcpp.unordered_map cimport unordered_map as umap
from libcpp.vector cimport vector
from libcpp.memory cimport shared_ptr
from libcpp.string cimport string
from libcpp.list cimport list as clist
from libcpp.pair cimport pair
from libc.stdint cimport uint8_t, uint64_t

from libmata.utils cimport CSparseSet, COrdVector, CBoolVector, CBinaryRelation, CPairHash
from libmata.alphabets cimport CAlphabet, CConstAlphabet, CLazyWordGenerator, Symbol

cdef extern from "<iostream>" namespace "std":
    cdef cppclass ostream:
        ostream& write(const char*, int) except +

cdef extern from "<fstream>" namespace "std":
    cdef cppclass ofstream(ostream):
        ofstream(const char*) except +

cdef extern from "<sstream>" namespace "std":
    cdef cppclass stringstream(ostream):
        stringstream(string) except +
        string str()

cdef extern from "mata/nfa/nfa.hh" namespace "mata::nfa":
    # Typedefs
    # The real width is MATA_STATE_BITS (32 unless configured otherwise). Declared over a plain C integer, Cython
    #  converts through `mata::nfa::State` itself, so out-of-range values raise OverflowError at either width. Over a
    #  typedef such as `uint32_t`, it would convert through that typedef instead and truncate 64-bit states.
    ctypedef unsigned int State
    ctypedef COrdVector[State] StateSet
    ctypedef uset[State] UnorderedStateSet
    ctypedef umap[Symbol, StateSet] PostSymb
    ctypedef umap[State, PostSymb] StateToPostMap
    ctypedef umap[string, State] StringSubsetMap
    ctypedef umap[State, string] StateNameMap
    ctypedef umap[State, State] StateRenaming
    ctypedef umap[string, string] ParameterMap

    cdef extern from "mata/core/post-workspace.hh" namespace "mata":
        cdef enum CEpsilonClosureOpt "mata::EpsilonClosureOpt":
            CEpsilonClosureOpt_None "mata::EpsilonClosureOpt::None"
            CEpsilonClosureOpt_Before "mata::EpsilonClosureOpt::Before"
            CEpsilonClosureOpt_After "mata::EpsilonClosureOpt::After"
            CEpsilonClosureOpt_BeforeAndAfter "mata::EpsilonClosureOpt::BeforeAndAfter"

        cdef cppclass CPostWorkspace "mata::PostWorkspace":
            CPostWorkspace() except +

    cdef const Symbol CEPSILON "mata::nfa::EPSILON"
    cdef const State CMAX_STATE "mata::nfa::Limits::max_state"

    cdef cppclass CStatePost "mata::nfa::StatePost":
        # Its own iterator, not OrdVector[SymbolPost]'s: StatePost stores its symbol posts with Mata's Delta allocator.
        cppclass const_iterator:
            bool operator==(const_iterator&)
            bool operator!=(const_iterator&)
            CSymbolPost& operator*()
            const_iterator& operator++()
        void insert(CSymbolPost&)
        CSymbolPost& operator[](Symbol)
        CSymbolPost& back()
        void push_back(CSymbolPost&)
        void remove(CSymbolPost&)
        bool empty()
        vector[CSymbolPost] to_vector()
        const_iterator cbegin()
        const_iterator cend()

    cdef cppclass CTransitions "mata::nfa::Delta::Transitions":
        cppclass const_iterator:
            bool operator==(const_iterator&)
            bool operator!=(const_iterator&)
            CTrans operator*()
            const_iterator& operator++()
        const_iterator begin()
        const_iterator end()
        CTransitions()


    cdef cppclass CDelta "mata::nfa::Delta":
        vector[CStatePost] state_posts

        bool operator==(CDelta&)
        void reserve(size_t)
        CStatePost& state_post(State)
        CStatePost& operator[](State)
        void clear()
        bool empty()
        bool uses_state(State)
        size_t num_of_transitions()
        size_t num_of_states()
        void add(CTrans) except +
        void add(State, Symbol, State) except +
        void add_targets "add" (State, Symbol, StateSet) except +
        void remove(CTrans) except +
        void remove(State, Symbol, State) except +
        bool contains(State, Symbol, State)
        bool contains(CTrans)
        CTransitions transitions()
        vector[CTrans] get_transitions_to(State) except +
        vector[CTrans] get_transitions_between(State, State) except +
        CStatePost.const_iterator epsilon_symbol_posts(State state, Symbol epsilon)
        CStatePost.const_iterator epsilon_symbol_posts(CStatePost& post, Symbol epsilon)
        void add(vector[CTrans]&) except +
        COrdVector[Symbol] get_used_symbols()
        Symbol get_max_symbol()
        StateSet epsilon_closure(StateSet&, vector[Symbol]&, CPostWorkspace&) except +
        StateSet post(StateSet&, Symbol, CEpsilonClosureOpt, vector[Symbol]&, CPostWorkspace&) except +


    cdef cppclass CRun "mata::nfa::Run":
        # Public Attributes
        vector[Symbol] word
        vector[State] path

        # Constructor
        CRun() except +

    cdef cppclass CTrans "mata::nfa::Transition":
        # Public Attributes
        State source
        Symbol symbol
        State target

        # Constructor
        CTrans() except +
        CTrans(State, Symbol, State) except +

        # Public Functions
        bool operator==(CTrans)
        bool operator!=(CTrans)

    # Target states of a symbol post; small sets are stored inline.
    cdef cppclass CSmallStateSet "mata::nfa::SmallStateSet":
        CSmallStateSet() except +
        CSmallStateSet(StateSet&) except +
        size_t size() const
        bint empty() const
        const State* data() const

    cdef cppclass CSymbolPost "mata::nfa::SymbolPost":
        # Public Attributes
        Symbol symbol
        CSmallStateSet targets

        # Constructors
        CSymbolPost() except +
        CSymbolPost(Symbol) except +
        CSymbolPost(Symbol, State) except +
        CSymbolPost(Symbol, StateSet) except +

        bool operator<(CSymbolPost)
        bool operator<=(CSymbolPost)
        bool operator>(CSymbolPost)
        bool operator>=(CSymbolPost)

        const State* cbegin() const
        const State* cend() const

    cdef enum CRegexPrintMode "mata::nfa::RegexPrintMode":
        RegexPrintModeFast "mata::nfa::RegexPrintMode::Fast"
        RegexPrintModeReadable "mata::nfa::RegexPrintMode::Readable"

    # Structural base shared by mata::nfa::Nfa and mata::nft::Nft.
    cdef cppclass CAutomaton "mata::Automaton":
        CSparseSet[State] initial
        CSparseSet[State] final
        CDelta delta

    cdef cppclass CNfa "mata::nfa::Nfa":
        # Public Attributes
        CSparseSet[State] initial
        CSparseSet[State] final
        CDelta delta
        umap[string, void*] attributes
        shared_ptr[CAlphabet] alphabet

        # Constructor
        CNfa() except +
        CNfa(size_t) except +
        CNfa(size_t, CSparseSet[State], CSparseSet[State], shared_ptr[CAlphabet]) except +
        CNfa(const CNfa&)

        # Public Functions
        void unify_initial(bool)
        void unify_final(bool)
        bool is_state(State)
        StateSet post(StateSet&, Symbol)
        State add_state() except +
        State add_state(State) except +
        void print_to_dot(ostream, bool, bool, int)
        CNfa& trim(StateRenaming*)
        CNfa& concatenate(CNfa&) except +
        CNfa& unite_nondet_with(CNfa&) except +
        bool is_acyclic()
        bool is_identical(CNfa&)
        void get_one_letter_aut(CNfa&)
        bool is_epsilon(Symbol)
        CBoolVector get_useful_states()
        StateSet get_reachable_states()
        StateSet get_terminating_states()
        CNfa& remove_epsilon(Symbol) except +
        void clear()
        size_t num_of_states()
        bool is_lang_empty(CRun*)
        bool is_deterministic()
        bool is_minimal()
        bool is_complete(CAlphabet*) except +
        bool is_complete() except +
        bool is_universal(CAlphabet&, ParameterMap&) except +
        bool is_in_lang(CRun&)
        bool is_in_lang(CRun&, bool)
        bool is_in_lang(CRun&, bool, bool)
        StateSet read_word(CRun&)
        StateSet read_word(CRun&, bool)
        optional[State] read_word_det(CRun&)
        pair[CRun, bool] get_word_for_path(CRun&)
        cset[vector[Symbol]] get_words(size_t) except +
        bool make_complete(CAlphabet*, optional[State]) except +
        shared_ptr[CConstAlphabet] resolve_alphabet(CAlphabet*) except +
        COrdVector[Symbol] get_symbols_to_work_with(CAlphabet*) except +
        string print_to_mata(const CAlphabet*) except +
        string print_to_regex(CRegexPrintMode, const CAlphabet*) except +
        string print_to_smtlib_regex(CRegexPrintMode, const CAlphabet*) except +

    # Automata tests
    cdef bool c_is_included "mata::nfa::is_included" (CNfa&, CNfa&, CAlphabet*, ParameterMap&) except + nogil
    cdef bool c_is_included "mata::nfa::is_included" (CNfa&, CNfa&, CRun*, CAlphabet*, ParameterMap&) except + nogil
    cdef bool c_are_equivalent "mata::nfa::are_equivalent" (CNfa&, CNfa&, CAlphabet*, ParameterMap&) except + nogil
    cdef bool c_are_equivalent "mata::nfa::are_equivalent" (CNfa&, CNfa&, ParameterMap&) except + nogil

    # Automata operations
    cdef void compute_fw_direct_simulation(const CNfa&) except +

    # Helper functions
    cdef CRun c_encode_word "mata::nfa::encode_word" (CAlphabet*, vector[string]) except +

cdef extern from "mata/nfa/algorithms.hh" namespace "mata::nfa::algorithms":
    cdef CBinaryRelation c_compute_relation "mata::nfa::algorithms::compute_relation" (CNfa&, ParameterMap&) except + nogil

    cdef enum CDeterminizationReduction "mata::nfa::algorithms::DeterminizationReduction":
        DeterminizationReductionNone "mata::nfa::algorithms::DeterminizationReduction::None"
        DeterminizationReductionBisimulation "mata::nfa::algorithms::DeterminizationReduction::Bisimulation"
        DeterminizationReductionSimulation "mata::nfa::algorithms::DeterminizationReduction::Simulation"
        DeterminizationReductionAdaptive "mata::nfa::algorithms::DeterminizationReduction::Adaptive"

    cdef cppclass CFourRussiansOptions "mata::nfa::algorithms::FourRussiansOptions":
        unsigned block_size
        CDeterminizationReduction reduction

cdef extern from "mata/subset-map.hh" namespace "mata":
    cdef cppclass CSubsetMap "mata::SubsetMap":
        cppclass const_iterator:
            const pair[StateSet, State]& operator*()
            const_iterator operator++()
            bint operator!=(const_iterator)
        const_iterator begin() const
        const_iterator end() const

cdef dict subset_map_to_dictionary(const CSubsetMap&)

# Translate the C++ exception being handled into a Python one; defined in nfa.pyx.
cdef void translate_mata_exception() except *

# The long-running entry points are declared `except + nogil` so that the callers can run them without the GIL.
# The C++ library does not synchronise anything: concurrent calls may only read the automata and alphabets they
# are given, and no other thread may mutate them meanwhile (`OnTheFlyAlphabet::translate_symb` mutates).
cdef extern from "mata/nfa/plumbing.hh" namespace "mata::nfa::plumbing":
    cdef void get_elements(StateSet*, CBoolVector) except +
    cdef void c_determinize "mata::nfa::plumbing::determinize" (CNfa*, CNfa&, CSubsetMap*, ParameterMap&) except + nogil
    cdef void c_determinize_four_russians "mata::nfa::plumbing::determinize_four_russians" (CNfa*, CNfa&, CFourRussiansOptions&, CSubsetMap*) except + nogil
    cdef void c_union_nondet "mata::nfa::plumbing::union_nondet" (CNfa*, CNfa&, CNfa&) except + nogil
    cdef void c_intersection "mata::nfa::plumbing::intersection" (CNfa*, CNfa&, CNfa&, Symbol, umap[pair[State, State], State, CPairHash[State, State]]*) except + nogil
    cdef void c_concatenate "mata::nfa::plumbing::concatenate" (CNfa*, CNfa&, CNfa&, bool, StateRenaming*, StateRenaming*) except + nogil
    cdef void c_complement "mata::nfa::plumbing::complement" (CNfa*, CNfa&, CAlphabet&, ParameterMap&) except + nogil
    cdef void c_revert "mata::nfa::plumbing::revert" (CNfa*, CNfa&) except + nogil
    cdef void c_remove_epsilon "mata::nfa::plumbing::remove_epsilon" (CNfa*, CNfa&, Symbol) except + nogil
    cdef void c_minimize "mata::nfa::plumbing::minimize" (CNfa*, CNfa&, ParameterMap&) except + nogil
    cdef void c_reduce "mata::nfa::plumbing::reduce" (CNfa*, CNfa&, StateRenaming*, ParameterMap&) except +translate_mata_exception nogil
    cdef void c_reduce_residual_with "mata::nfa::plumbing::reduce_residual_with" (CNfa*, CNfa&) except + nogil
    cdef void c_reduce_residual_after "mata::nfa::plumbing::reduce_residual_after" (CNfa*, CNfa&) except + nogil
    cdef CLazyWordGenerator* c_get_words_lazy_ptr "mata::nfa::plumbing::get_words_lazy_ptr" (CNfa&, size_t) except +



# Forward declarations of classes
#
# This is needed in order for these classes to be used in other packages.
cdef class _Version:
    """Number of binding calls that modified an automaton, shared by the automaton and its `Delta` views.

    The transition generators read live from the automaton: they record the value when they start and raise once it
    moves, as their iterators may be dangling then. Every binding method that modifies the automaton bumps it.
    """
    cdef uint64_t value

cdef class Nfa:
    """Wrapper over NFA automaton.
    
    Ownership model:
    - Nfa owns the automaton via shared_ptr[CNfa]; the C++ object lives as long as any Python or C++ reference exists.
    - Delta views obtained from Nfa.delta hold an aliasing shared_ptr to the same automaton, keeping it alive.
    - Iteration generators (iterate(), iter_transitions_from()) hold self alive, so the automaton outlives them.
    - Transition holds its value inline; SymbolPost/Run own a raw heap object individually (not shared).
    """
    # TODO: Shared pointers bring atomic-count overhead; measure in a loop (create/drop views, call methods) to decide if real.
    cdef shared_ptr[CNfa] thisptr
    cdef label
    cdef _Version _version

cdef class Transition:
    """Wrapper over a transition: (source, symbol, target).

    Ownership: the value is stored inline, so a Transition is independent of any automaton and needs no heap
    allocation of its own.
    """
    cdef CTrans thisptr
    cdef copy_from(self, const CTrans& trans)

cdef class Delta:
    """View over the transition relation (Delta) of an automaton.
    
    Ownership: holds an aliasing shared_ptr to the owning automaton, keeping it alive. The Delta view
    stays valid even if all other Python references to the automaton are dropped.
    """
    cdef shared_ptr[CAutomaton] automaton_ptr
    # The modification count of the automaton, shared with it.
    cdef _Version _version

cdef object wrap_delta(shared_ptr[CAutomaton] automaton_ptr, _Version version)

cdef extern from "mata/config.hh":
    cdef int CSTATE_BITS "MATA_STATE_BITS"

cdef umap[string, string] encode_params(params) except *
