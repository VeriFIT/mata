//! Graph queries of libmata's `AutomatonBase` on NFAs and NFTs (reachability with and without a filter,
//! termination, distances, Tarjan's SCC events with stops and other start states), and posts and epsilon
//! closures with and without a reused `PostWorkspace`. The glue is `cpp/ops/graph.cc`.

use mata_core::ops::structural::{TarjanCallbacks, TarjanVisitor};
use mata_core::ops::word::{EpsilonClosureOpt, PostWorkspace};
use mata_core::{EPSILON, Nfa, Nft, SparseSet, State, Symbol};

use super::{CppOut, NftSpec, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppNft, RawNfa, RawNft, take_words};

unsafe extern "C" {
	fn mcb_graph_query(aut: *const RawNfa, which: u32, len: *mut usize) -> *mut u32;
	fn mcb_graph_tarjan_trace(aut: *const RawNfa, mode: u32, len: *mut usize) -> *mut u32;
	fn mcb_graph_nft_query(aut: *const RawNft, which: u32, len: *mut usize) -> *mut u32;
	fn mcb_graph_nft_tarjan_trace(aut: *const RawNft, mode: u32, len: *mut usize) -> *mut u32;
}

/// Separates the parts of one result, as in the glue.
const MARK: u32 = u32::MAX;
/// The number of steps of the subset walk.
const WALK_LENGTH: usize = 1000;
/// The number of states whose epsilon closures are taken.
const CLOSURE_STATES: usize = 1024;

/// The queries of the glue's `query`, by number.
const REACHABLE: u32 = 0;
const REACHABLE_FILTER: u32 = 1;
const TERMINATING: u32 = 2;
const DISTANCES_FROM_INITIAL: u32 = 3;
const DISTANCES_TO_FINAL: u32 = 4;
const TARJAN_SCCS: u32 = 5;
const SUBSET_WALK_WORKSPACE: u32 = 6;
const SUBSET_WALK: u32 = 7;
const CLOSURES_WORKSPACE: u32 = 8;
const CLOSURES: u32 = 9;
/// [`TARJAN_SCCS`] through a [`TarjanVisitor`] on the Rust side; libmata runs [`TARJAN_SCCS`].
const TARJAN_SCCS_VISITOR: u32 = 10;

/// The Tarjan traces of the glue's `tarjan_trace`, by mode.
const TRACE: u32 = 0;
const TRACE_STOP_STATE: u32 = 1;
const TRACE_STOP_SCC: u32 = 2;
const TRACE_FROM_FINAL: u32 = 3;

/// The same API on both kinds of automata.
trait Queried {
	fn nfa(&self) -> &Nfa;
	fn reachable(&self) -> Vec<State>;
	fn reachable_filtered(&self, filter: impl FnMut(State) -> bool) -> Vec<State>;
	fn terminating(&self) -> Vec<State>;
	fn initial_distances(&self) -> Vec<State>;
	fn final_distances(&self) -> Vec<State>;
	fn tarjan<V: TarjanVisitor>(&self, visitor: &mut V, initial: Option<&SparseSet>);
	fn tarjan_callbacks(&self, callbacks: &mut TarjanCallbacks<'_>);
	fn post(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		workspace: Option<&mut PostWorkspace>,
	) -> Vec<State>;
	fn closure(&self, states: &[State], workspace: Option<&mut PostWorkspace>) -> Vec<State>;
}

impl Queried for Nfa {
	fn nfa(&self) -> &Nfa {
		self
	}

	fn reachable(&self) -> Vec<State> {
		self.get_reachable_states()
	}

	fn reachable_filtered(&self, filter: impl FnMut(State) -> bool) -> Vec<State> {
		self.get_reachable_states_filtered(filter)
	}

	fn terminating(&self) -> Vec<State> {
		self.get_terminating_states()
	}

	fn initial_distances(&self) -> Vec<State> {
		self.distances_from_initial()
	}

	fn final_distances(&self) -> Vec<State> {
		self.distances_to_final()
	}

	fn tarjan<V: TarjanVisitor>(&self, visitor: &mut V, initial: Option<&SparseSet>) {
		self.tarjan_scc_discover(visitor, initial);
	}

	fn tarjan_callbacks(&self, callbacks: &mut TarjanCallbacks<'_>) {
		self.tarjan_scc_discover_callbacks(callbacks, None);
	}

	fn post(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		workspace: Option<&mut PostWorkspace>,
	) -> Vec<State> {
		match workspace {
			Some(workspace) => self.post_with_workspace(states, symbol, opt, workspace),
			None => Nfa::post(self, states, symbol, opt),
		}
	}

	fn closure(&self, states: &[State], workspace: Option<&mut PostWorkspace>) -> Vec<State> {
		match workspace {
			Some(workspace) => self.epsilon_closure_with_workspace(states, &[EPSILON], workspace),
			None => self.epsilon_closure(states, &[EPSILON]),
		}
	}
}

impl Queried for Nft {
	fn nfa(&self) -> &Nfa {
		&self.aut
	}

	fn reachable(&self) -> Vec<State> {
		self.get_reachable_states()
	}

	fn reachable_filtered(&self, filter: impl FnMut(State) -> bool) -> Vec<State> {
		self.get_reachable_states_filtered(filter)
	}

	fn terminating(&self) -> Vec<State> {
		self.get_terminating_states()
	}

	fn initial_distances(&self) -> Vec<State> {
		self.distances_from_initial()
	}

	fn final_distances(&self) -> Vec<State> {
		self.distances_to_final()
	}

	fn tarjan<V: TarjanVisitor>(&self, visitor: &mut V, initial: Option<&SparseSet>) {
		self.tarjan_scc_discover(visitor, initial);
	}

	fn tarjan_callbacks(&self, callbacks: &mut TarjanCallbacks<'_>) {
		self.tarjan_scc_discover_callbacks(callbacks, None);
	}

	fn post(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		workspace: Option<&mut PostWorkspace>,
	) -> Vec<State> {
		match workspace {
			Some(workspace) => self.post_with_workspace(states, symbol, opt, workspace),
			None => Nft::post(self, states, symbol, opt),
		}
	}

	fn closure(&self, states: &[State], workspace: Option<&mut PostWorkspace>) -> Vec<State> {
		match workspace {
			Some(workspace) => self.epsilon_closure_with_workspace(states, &[EPSILON], workspace),
			None => self.epsilon_closure(states, &[EPSILON]),
		}
	}
}

/// The events of the glue's `tarjan_trace`; the SCC is written in pop order.
struct Trace {
	out: Vec<u32>,
	mode: u32,
	stop_state: usize,
	discovered: usize,
	closed: usize,
}

impl TarjanVisitor for Trace {
	fn state_discover(&mut self, state: State) -> bool {
		self.out.extend([0, state]);
		self.discovered += 1;
		self.mode == TRACE_STOP_STATE && self.discovered == self.stop_state
	}

	fn succ_state_discover(&mut self, source: State, target: State) {
		self.out.extend([1, source, target]);
	}

	fn scc_state_discover(&mut self, state: State) {
		self.out.extend([2, state]);
	}

	fn scc_discover(&mut self, scc: &[State], remaining_stack: &[State]) -> bool {
		self.out.extend([3, scc.len() as u32]);
		self.out.extend(scc.iter().rev());
		self.out.push(remaining_stack.len() as u32);
		self.out.extend_from_slice(remaining_stack);
		self.closed += 1;
		self.mode == TRACE_STOP_SCC && self.closed == 2
	}
}

fn tarjan_trace<A: Queried>(aut: &A, mode: u32) -> Vec<u32> {
	let mut trace = Trace {
		out: Vec::new(),
		mode,
		stop_state: aut.nfa().num_states().div_ceil(2),
		discovered: 0,
		closed: 0,
	};
	let initial = (mode == TRACE_FROM_FINAL).then_some(&aut.nfa().final_);
	aut.tarjan(&mut trace, initial);
	trace.out
}

/// Each SCC as its size and its members in pop order, through the reversing visitor.
struct Sccs(Vec<u32>);

impl TarjanVisitor for Sccs {
	fn scc_discover(&mut self, scc: &[State], _remaining_stack: &[State]) -> bool {
		self.0.push(scc.len() as u32);
		self.0.extend(scc.iter().rev());
		false
	}
}

fn tarjan_sccs<A: Queried>(aut: &A) -> Vec<u32> {
	let mut out = Vec::new();
	let mut on_scc = |scc: &[State], _: &[State]| {
		out.push(scc.len() as u32);
		out.extend_from_slice(scc);
		false
	};
	aut.tarjan_callbacks(&mut TarjanCallbacks {
		scc_discover: Some(&mut on_scc),
		..TarjanCallbacks::default()
	});
	out
}

/// The glue's `subset_walk`.
fn subset_walk<A: Queried>(aut: &A, mut workspace: Option<&mut PostWorkspace>) -> Vec<u32> {
	const OPTS: [EpsilonClosureOpt; 4] = [
		EpsilonClosureOpt::None,
		EpsilonClosureOpt::Before,
		EpsilonClosureOpt::After,
		EpsilonClosureOpt::BeforeAndAfter,
	];
	let mut current = aut.nfa().initial.as_slice().to_vec();
	current.sort_unstable();
	let mut out = Vec::new();
	for step in 0..WALK_LENGTH {
		let Some(&least) = current.first() else {
			break;
		};
		let post = aut.nfa().delta.state_post(least);
		let num_symbols =
			post.len() - usize::from(post.last().is_some_and(|p| p.symbol == EPSILON));
		if num_symbols == 0 {
			break;
		}
		let symbol = post[(step * 7919) % num_symbols].symbol;
		current = aut.post(&current, symbol, OPTS[step % 4], workspace.as_deref_mut());
		out.push(current.len() as u32);
	}
	out.extend(current);
	out
}

/// The glue's `closures`.
fn closures<A: Queried>(aut: &A, mut workspace: Option<&mut PostWorkspace>) -> Vec<u32> {
	let mut out = Vec::new();
	for state in 0..aut.nfa().num_states().min(CLOSURE_STATES) as State {
		let closure = aut.closure(&[state], workspace.as_deref_mut());
		out.push(closure.len() as u32);
		out.extend(closure);
	}
	out
}

fn query<A: Queried>(aut: &A, which: u32) -> Vec<u32> {
	match which {
		REACHABLE => aut.reachable(),
		REACHABLE_FILTER => {
			let mut out = Vec::new();
			let states = aut.reachable_filtered(|state| {
				out.push(state);
				state % 3 != 0
			});
			out.push(MARK);
			out.extend(states);
			out
		}
		TERMINATING => aut.terminating(),
		DISTANCES_FROM_INITIAL => aut.initial_distances(),
		DISTANCES_TO_FINAL => aut.final_distances(),
		TARJAN_SCCS => tarjan_sccs(aut),
		TARJAN_SCCS_VISITOR => {
			let mut sccs = Sccs(Vec::new());
			aut.tarjan(&mut sccs, None);
			sccs.0
		}
		SUBSET_WALK_WORKSPACE => subset_walk(aut, Some(&mut PostWorkspace::new())),
		SUBSET_WALK => subset_walk(aut, None),
		CLOSURES_WORKSPACE => closures(aut, Some(&mut PostWorkspace::new())),
		_ => closures(aut, None),
	}
}

fn cpp_query(aut: &CppNfa, which: u32) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: the automaton is alive; the glue sets `len` and returns an owned word array.
	take_words(
		unsafe { mcb_graph_query(aut.as_ptr(), which, &raw mut len) },
		len,
	)
}

fn cpp_trace(aut: &CppNfa, mode: u32) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: the automaton is alive; the glue sets `len` and returns an owned word array.
	take_words(
		unsafe { mcb_graph_tarjan_trace(aut.as_ptr(), mode, &raw mut len) },
		len,
	)
}

fn cpp_nft_query(aut: &CppNft, which: u32) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: the transducer is alive; the glue sets `len` and returns an owned word array.
	take_words(
		unsafe { mcb_graph_nft_query(aut.as_ptr(), which, &raw mut len) },
		len,
	)
}

fn cpp_nft_trace(aut: &CppNft, mode: u32) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: the transducer is alive; the glue sets `len` and returns an owned word array.
	take_words(
		unsafe { mcb_graph_nft_tarjan_trace(aut.as_ptr(), mode, &raw mut len) },
		len,
	)
}

/// A query spec: libmata runs query `$cpp`, mata-core query `$rust`.
macro_rules! query_spec {
	(Nfa, $name:literal, $cpp:expr, $rust:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_query(&auts[0], $cpp)),
			rust: |auts| RustOut::Words(query(&auts[0], $rust)),
		}
	};
	(Nft, $name:literal, $cpp:expr, $rust:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_nft_query(&auts[0], $cpp)),
			rust: |auts| RustOut::Words(query(&auts[0], $rust)),
		}
	};
}

/// A Tarjan trace spec in mode `$mode`.
macro_rules! trace_spec {
	(Nfa, $name:literal, $mode:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_trace(&auts[0], $mode)),
			rust: |auts| RustOut::Words(tarjan_trace(&auts[0], $mode)),
		}
	};
	(Nft, $name:literal, $mode:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_nft_trace(&auts[0], $mode)),
			rust: |auts| RustOut::Words(tarjan_trace(&auts[0], $mode)),
		}
	};
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		query_spec!(Nfa, "get_reachable_states", REACHABLE, REACHABLE),
		query_spec!(
			Nfa,
			"get_reachable_states_filter",
			REACHABLE_FILTER,
			REACHABLE_FILTER
		),
		query_spec!(Nfa, "get_terminating_states", TERMINATING, TERMINATING),
		query_spec!(
			Nfa,
			"distances_from_initial",
			DISTANCES_FROM_INITIAL,
			DISTANCES_FROM_INITIAL
		),
		query_spec!(
			Nfa,
			"distances_to_final",
			DISTANCES_TO_FINAL,
			DISTANCES_TO_FINAL
		),
		query_spec!(Nfa, "tarjan_sccs", TARJAN_SCCS, TARJAN_SCCS),
		query_spec!(Nfa, "tarjan_sccs_visitor", TARJAN_SCCS, TARJAN_SCCS_VISITOR),
		query_spec!(Nfa, "post_subset_walk", SUBSET_WALK, SUBSET_WALK),
		query_spec!(
			Nfa,
			"post_subset_walk_workspace",
			SUBSET_WALK_WORKSPACE,
			SUBSET_WALK_WORKSPACE
		),
		query_spec!(Nfa, "epsilon_closures", CLOSURES, CLOSURES),
		query_spec!(
			Nfa,
			"epsilon_closures_workspace",
			CLOSURES_WORKSPACE,
			CLOSURES_WORKSPACE
		),
		trace_spec!(Nfa, "tarjan_trace", TRACE),
		trace_spec!(Nfa, "tarjan_trace_stop_state", TRACE_STOP_STATE),
		trace_spec!(Nfa, "tarjan_trace_stop_scc", TRACE_STOP_SCC),
		trace_spec!(Nfa, "tarjan_trace_from_final", TRACE_FROM_FINAL),
	]
}

pub(super) fn nft_specs() -> Vec<NftSpec> {
	vec![
		query_spec!(Nft, "nft_get_reachable_states", REACHABLE, REACHABLE),
		query_spec!(
			Nft,
			"nft_get_reachable_states_filter",
			REACHABLE_FILTER,
			REACHABLE_FILTER
		),
		query_spec!(Nft, "nft_get_terminating_states", TERMINATING, TERMINATING),
		query_spec!(
			Nft,
			"nft_distances_from_initial",
			DISTANCES_FROM_INITIAL,
			DISTANCES_FROM_INITIAL
		),
		query_spec!(
			Nft,
			"nft_distances_to_final",
			DISTANCES_TO_FINAL,
			DISTANCES_TO_FINAL
		),
		query_spec!(Nft, "nft_tarjan_sccs", TARJAN_SCCS, TARJAN_SCCS),
		query_spec!(
			Nft,
			"nft_tarjan_sccs_visitor",
			TARJAN_SCCS,
			TARJAN_SCCS_VISITOR
		),
		query_spec!(Nft, "nft_post_subset_walk", SUBSET_WALK, SUBSET_WALK),
		query_spec!(
			Nft,
			"nft_post_subset_walk_workspace",
			SUBSET_WALK_WORKSPACE,
			SUBSET_WALK_WORKSPACE
		),
		query_spec!(Nft, "nft_epsilon_closures", CLOSURES, CLOSURES),
		query_spec!(
			Nft,
			"nft_epsilon_closures_workspace",
			CLOSURES_WORKSPACE,
			CLOSURES_WORKSPACE
		),
		trace_spec!(Nft, "nft_tarjan_trace", TRACE),
		trace_spec!(Nft, "nft_tarjan_trace_stop_state", TRACE_STOP_STATE),
		trace_spec!(Nft, "nft_tarjan_trace_stop_scc", TRACE_STOP_SCC),
		trace_spec!(Nft, "nft_tarjan_trace_from_final", TRACE_FROM_FINAL),
	]
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::check_nft_fixture;

	/// 0 -> 1 -> 2 -> 0 and 1 -> 3 -> 3 with ε 3 -> 4, 4 -> 0 unreached from 0, 5 isolated; 2 and 4 final,
	/// initial in the dense order 0, 5.
	fn fixture() -> Nfa {
		let mut aut = Nfa::with_states(6);
		for (source, symbol, target) in [
			(0, 1, 1),
			(1, 1, 2),
			(2, 1, 0),
			(1, 2, 3),
			(1, 2, 0),
			(3, 1, 3),
			(3, EPSILON, 4),
			(4, 1, 0),
		] {
			aut.add_transition(source, symbol, target);
		}
		aut.initial = [0, 5].into_iter().collect();
		aut.final_ = [4, 2].into_iter().collect();
		aut
	}

	fn check_nfa_fixture(spec: OpSpec, aut: &Nfa) {
		let mut cpp =
			vec![CppNfa::from_flat(&mata_core::flat::encode(aut)).expect("valid fixture")];
		let mut rust = vec![aut.clone()];
		let cpp_out = (spec.cpp)(&mut cpp);
		let cpp_canon = crate::canon_cpp(cpp_out, &cpp, &rust);
		let rust_out = (spec.rust)(&mut rust);
		let rust_canon = crate::canon_rust(rust_out, &rust);
		assert_eq!(cpp_canon, rust_canon, "{}", spec.name);
	}

	#[test]
	fn fixture_matches_libmata() {
		let aut = fixture();
		for spec in specs() {
			check_nfa_fixture(spec, &aut);
		}
		let nft = Nft::from_nfa(aut, 2, 0);
		for spec in nft_specs() {
			check_nft_fixture(spec, &nft);
		}
	}

	/// Small pseudo-random automata: dense and sparse, with epsilon transitions, several initial states in
	/// arbitrary order and no or many final states, so that the event orders meet every branch.
	#[test]
	fn random_fixtures_match_libmata() {
		let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
		let mut next = |bound: u64| {
			seed = seed
				.wrapping_mul(6_364_136_223_846_793_005)
				.wrapping_add(1_442_695_040_888_963_407);
			(seed >> 33) % bound
		};
		for round in 0..40 {
			let num_states = 1 + next(24) as usize;
			let mut aut = Nfa::with_states(num_states);
			let num_transitions = next(4 * num_states as u64 + 1);
			for _ in 0..num_transitions {
				let symbol = if next(5) == 0 {
					EPSILON
				} else {
					next(3) as Symbol
				};
				aut.add_transition(
					next(num_states as u64) as State,
					symbol,
					next(num_states as u64) as State,
				);
			}
			for _ in 0..next(4) {
				aut.initial.insert(next(num_states as u64) as State);
			}
			for _ in 0..next(if round % 4 == 0 { 1 } else { 6 }) {
				aut.final_.insert(next(num_states as u64) as State);
			}
			for spec in specs() {
				check_nfa_fixture(spec, &aut);
			}
			let nft = Nft::from_nfa(aut, 1, 0);
			for spec in nft_specs() {
				check_nft_fixture(spec, &nft);
			}
		}
	}
}
