//! Smaller automata and transducers with the same language, and abstractions that merge states with similar languages.

use std::collections::BTreeMap;
use std::iter;
use std::pin::Pin;

use ffi::{
	Automaton, AutomatonList, BinaryRelation, BitBuffer, BoundedWords, ByteList, CoverRemoval,
	LevelList, Nft, PartitionRelation, ReductionDirection, ReductionGoal, SizeBuffer, SizeList,
	StateBuffer, Status, Text,
};
use mata_core::nfa::{
	Direction, Epsilon, Granularity, LengthCollapse, PredicateCollapse, ResidualOptions,
};
use mata_core::nft::Rounds;
use mata_core::{Key, Symbol};
use mata_sat_minimization::{Formula, Goal, Logic, MinimizationError, Model};
use mata_simulation::Relation;
use mata_types::collections::partition::Block;
use mata_types::{LevelError, Renaming};

// The bridge needs a name of its own for each type that a function works on.
use self::{
	identical_successor_classes as interval_identical_successor_classes,
	quotient_by_simulation as quotient_by_binary_relation,
	quotient_by_simulation as quotient_by_partition_relation,
};
use crate::State;
use crate::bridge::{assign_bits, assign_new_states, assign_sizes};
use crate::status::{Failure, report, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// Which part of a run through a state is compared.
	#[namespace = "mata::nfa"]
	#[repr(u8)]
	#[derive(Debug)]
	enum ReductionDirection {
		/// The words from the state to a final one.
		Forward,
		/// The words from an initial state to the state.
		Backward,
	}

	/// When a subset construction gives up the states that others cover.
	#[derive(Debug)]
	enum CoverRemoval {
		/// When the construction has ended.
		After,
		/// As soon as they are covered.
		During,
	}

	/// What to look for, and with what.
	#[derive(Debug)]
	enum ReductionGoal {
		/// A nondeterministic automaton, with a SAT solver.
		NfaBySat,
		/// A deterministic automaton, with a SAT solver.
		DfaBySat,
		/// A nondeterministic automaton, with a QBF solver.
		NfaByQbf,
	}

	/// Which words of bounded length are compared.
	#[derive(Debug)]
	enum BoundedWords {
		/// The accepted ones.
		Accepted,
		/// All that can be read.
		Readable,
	}

	extern "C++" {
		include!("../bridge.hh");
		include!("mata/simlib/util/binary_relation.hh");
		include!("mata/simlib/util/partition_relation.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type AutomatonList<'a> =
			crate::bridge::Items<'a, &'a crate::bridge::Shared<crate::Automaton>>;
		type BitBuffer = crate::bridge::BitBuffer;
		type ByteList<'a> = crate::bridge::Items<'a, u8>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type LevelList<'a> = crate::bridge::Items<'a, mata_types::Level>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type SizeBuffer = crate::bridge::SizeBuffer;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type StateBuffer = crate::bridge::StateBuffer;
		type Status = crate::Status;
		type Text<'a> = crate::bridge::Text<'a>;
	}

	unsafe extern "C++" {
		#[namespace = "mata::nfa"]
		type ReductionDirection;

		/// A relation with a bit for every pair.
		#[namespace = "Simlib::Util"]
		type BinaryRelation;
		fn size(self: &BinaryRelation) -> usize;
		fn get(self: &BinaryRelation, row: usize, column: usize) -> bool;

		/// A relation on the blocks of a partition.
		#[namespace = "Simlib::Util"]
		type PartitionRelation;
		fn size(self: &PartitionRelation) -> usize;
		fn get(self: &PartitionRelation, row: usize, column: usize) -> bool;
	}

	extern "Rust" {
		/// Stores for every state its class among the states with the same finality, the same level and, under every
		/// symbol, transitions to the same classes. The classes are numbered by their smallest states.
		///
		/// States without an item in `levels` have level 0.
		fn identical_successor_classes(
			automaton: &Automaton,
			num_states: usize,
			levels: LevelList,
			class_of: Pin<&mut StateBuffer>,
		) -> Status;
		/// Does the same over intervals.
		#[cxx_name = "identical_successor_classes"]
		fn interval_identical_successor_classes(
			automaton: &IntervalNfa,
			num_states: usize,
			levels: LevelList,
			class_of: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the forward simulation as blocks of states and a relation on them.
		///
		/// Block `b` is related to the blocks at the positions from `first_related[b]` to `first_related[b + 1]` of
		/// `related`.
		fn block_simulation(
			automaton: &Automaton,
			block_of: Pin<&mut SizeBuffer>,
			first_related: Pin<&mut SizeBuffer>,
			related: Pin<&mut SizeBuffer>,
		) -> Status;

		/// Stores the automaton reduced by its simulation in the given direction and the new number of every state.
		fn reduce_by_simulation(
			automaton: &Automaton,
			direction: ReductionDirection,
			reduced: &mut Automaton,
			new_states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the quotient of a part of the automaton by the forward simulation `relation` and the new number of every
		/// state, which is the largest number for a state outside of the part.
		///
		/// The states with the same item in `projection` are merged. The part has the states whose item in `is_kept` is not
		/// 0, or all states if there are no items. No transition leaves the part.
		#[cxx_name = "quotient_by_simulation"]
		fn quotient_by_binary_relation(
			automaton: &Automaton,
			relation: &BinaryRelation,
			projection: SizeList,
			is_kept: ByteList,
			quotient: &mut Automaton,
			new_states: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "quotient_by_simulation"]
		fn quotient_by_partition_relation(
			automaton: &Automaton,
			relation: &PartitionRelation,
			projection: SizeList,
			is_kept: ByteList,
			quotient: &mut Automaton,
			new_states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the residual automaton for the language of the automaton.
		fn residual_automaton(
			automaton: &Automaton,
			direction: ReductionDirection,
			removal: CoverRemoval,
			residual: &mut Automaton,
		) -> Status;

		/// Stores the subset construction of the automaton without the states that others cover.
		fn residual_subset_construction(
			automaton: &Automaton,
			removal: CoverRemoval,
			residual: &mut Automaton,
		) -> Status;

		/// Stores the forward simulation as a row of bits per state, one after the other. Bit `q` of row `p` is set if `q`
		/// simulates `p`. Only states on the same level are related.
		fn nft_simulation(nft: &Nft, rows: Pin<&mut BitBuffer>) -> Status;

		/// Stores the transducer reduced by its forward simulation and the new number of every state.
		fn nft_reduce_by_simulation(
			nft: &Nft,
			reduced: &mut Nft,
			new_states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the transducer with bisimilar states merged and the new number of every state.
		///
		/// With `once`, states are merged backward and then forward. Otherwise this goes on until no two states are
		/// bisimilar in either direction. The call fails if a state has no level or one that is not below their number.
		fn nft_reduce_by_bisimulation(
			nft: &Nft,
			once: bool,
			reduced: &mut Nft,
			new_states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores an automaton of the same language with as few states as possible. The symbol EPSILON is like the others.
		///
		/// The text is the program of the solver with its arguments. If it is empty, the solver comes from the environment.
		fn reduce_exactly(
			automaton: &Automaton,
			goal: ReductionGoal,
			solver: Text,
			result: &mut Automaton,
		) -> Status;
	}

	// States are compared by the words that lead to a final state, or, backward, by those from an initial state.
	extern "Rust" {
		/// Stores `automaton` with the states merged that agree on all words with at most `length` symbols.
		fn collapse_by_length(
			automaton: &Automaton,
			length: usize,
			words: BoundedWords,
			direction: ReductionDirection,
			collapsed: &mut Automaton,
		) -> Status;

		/// Stores `automaton` with the states merged that have words in common with the same states of the predicates, or,
		/// with `whole_languages`, with the same predicates.
		fn collapse_by_predicates(
			automaton: &Automaton,
			predicates: AutomatonList,
			whole_languages: bool,
			direction: ReductionDirection,
			collapsed: &mut Automaton,
		) -> Status;
	}
}

impl ReductionDirection {
	pub(crate) fn to_core(self) -> Result<Direction, Failure> {
		match self {
			ReductionDirection::Forward => Ok(Direction::Forward),
			ReductionDirection::Backward => Ok(Direction::Backward),
			_ => Err(Failure::invalid("unknown direction")),
		}
	}
}

impl CoverRemoval {
	fn to_core(self) -> Result<mata_core::nfa::ResidualConstruction, Failure> {
		match self {
			CoverRemoval::After => Ok(mata_core::nfa::ResidualConstruction::After),
			CoverRemoval::During => Ok(mata_core::nfa::ResidualConstruction::During),
			_ => Err(Failure::invalid("unknown removal of covered states")),
		}
	}
}

impl Relation for BinaryRelation {
	fn num_elements(&self) -> usize {
		self.size()
	}

	fn get(&self, row: usize, column: usize) -> bool {
		check_pair(row, column, self.size());
		self.get(row, column)
	}
}

impl Relation for PartitionRelation {
	fn num_elements(&self) -> usize {
		self.size()
	}

	fn get(&self, row: usize, column: usize) -> bool {
		check_pair(row, column, self.size());
		self.get(row, column)
	}
}

fn identical_successor_classes<K: Key>(
	automaton: &mata_core::Automaton<K>,
	num_states: usize,
	levels: LevelList,
	class_of: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let classes = automaton.identical_successor_classes((0..num_states).map(|state| {
			let level = levels.get(state).copied().unwrap_or_default();
			let is_final = State::new(state).is_ok_and(|state| automaton.finals.contains(state));

			(is_final, level)
		}));

		assign_new_states(class_of, &classes);
	})
}

fn block_simulation(
	automaton: &Automaton,
	block_of: Pin<&mut SizeBuffer>,
	first_related: Pin<&mut SizeBuffer>,
	related: Pin<&mut SizeBuffer>,
) -> Status {
	report(|| {
		let simulation = automaton.block_simulation();

		let rows = || {
			(0..simulation.num_blocks())
				.map(Block::from)
				.map(|block| simulation.related_blocks(block))
		};

		let ends = rows().scan(0, |end, row| {
			*end += row.len();
			Some(*end)
		});

		let blocks = (0..simulation.num_elements())
			.filter_map(|state| simulation.block_of(state))
			.collect::<Vec<_>>();

		assign_sizes(block_of, blocks.as_slice().into());

		let starts = iter::once(0).chain(ends).collect::<Vec<_>>();
		assign_sizes(first_related, starts.as_slice().into());

		let related_blocks = rows()
			.flatten()
			.map(|block| block.index())
			.collect::<Vec<_>>();

		assign_sizes(related, related_blocks.as_slice().into());
	})
}

fn reduce_by_simulation(
	automaton: &Automaton,
	direction: ReductionDirection,
	reduced: &mut Automaton,
	new_states: Pin<&mut StateBuffer>,
) -> Status {
	try_report(|| {
		let (result, renaming) = automaton.reduce_by_simulation(direction.to_core()?);
		**reduced = result;
		assign_new_states(new_states, &renaming);

		Ok(())
	})
}

/// The C++ code looks a pair up without a check.
fn check_pair(row: usize, column: usize, size: usize) {
	assert!(
		row < size && column < size,
		"the relation is on the states of the automaton"
	);
}

fn quotient_by_simulation(
	automaton: &Automaton,
	relation: &impl Relation,
	projection: SizeList,
	is_kept: ByteList,
	quotient: &mut Automaton,
	new_states: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let num_states = automaton.num_states();
		let labels = projection
			.iter()
			.enumerate()
			.take(num_states)
			.map(|(state, &label)| (is_kept.get(state) != Some(&0)).then_some(label));

		let classes = Renaming::merging(num_states, labels);
		**quotient = automaton.quotient_by_simulation(relation, &classes);
		assign_new_states(new_states, &classes);
	})
}

fn residual_automaton(
	automaton: &Automaton,
	direction: ReductionDirection,
	removal: CoverRemoval,
	residual: &mut Automaton,
) -> Status {
	try_report(|| {
		**residual = automaton.residual_automaton_with(ResidualOptions {
			direction: direction.to_core()?,
			construction: removal.to_core()?,
			epsilon: Epsilon::Symbol,
		});

		Ok(())
	})
}

fn residual_subset_construction(
	automaton: &Automaton,
	removal: CoverRemoval,
	residual: &mut Automaton,
) -> Status {
	try_report(|| {
		**residual = automaton.residual_subset_construction(removal.to_core()?);
		Ok(())
	})
}

fn nft_simulation(nft: &Nft, rows: Pin<&mut BitBuffer>) -> Status {
	report(|| {
		let simulation = mata_simulation::BinaryRelation::from(nft.simulation());
		assign_bits(rows, simulation.words().into());
	})
}

fn nft_reduce_by_simulation(
	nft: &Nft,
	reduced: &mut Nft,
	new_states: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let (result, renaming) = nft.reduce_by_simulation();
		**reduced = result;
		assign_new_states(new_states, &renaming);
	})
}

fn nft_reduce_by_bisimulation(
	nft: &Nft,
	once: bool,
	reduced: &mut Nft,
	new_states: Pin<&mut StateBuffer>,
) -> Status {
	try_report(|| {
		check_state_levels(nft)
			.map_err(|error| Failure::invalid(format_args!("bisimulation: {error}")))?;

		let rounds = if once {
			Rounds::Both
		} else {
			Rounds::UntilStable
		};

		let (result, renaming) = nft.reduce_by_bisimulation_with(rounds);
		**reduced = result;
		assign_new_states(new_states, &renaming);

		Ok(())
	})
}

fn check_state_levels(nft: &Nft) -> Result<(), LevelError> {
	let num_entries = nft.levels().len();
	let num_states = nft.num_states();

	if num_entries < num_states {
		return Err(LevelError::Count {
			num_entries,
			num_states,
		});
	}

	nft.levels().check_range()
}

impl ReductionGoal {
	fn to_core(self) -> Result<Goal, Failure> {
		match self {
			ReductionGoal::NfaBySat => Ok(Goal::NfaBySat),
			ReductionGoal::DfaBySat => Ok(Goal::DfaBySat),
			ReductionGoal::NfaByQbf => Ok(Goal::NfaByQbf),
			_ => Err(Failure::invalid("unknown goal of a reduction")),
		}
	}
}

impl From<MinimizationError> for Failure {
	fn from(error: MinimizationError) -> Failure {
		match error {
			MinimizationError::TooManyVariables => Failure::new(Status::LengthError, error),
			#[cfg(all(unix, not(target_os = "emscripten")))]
			MinimizationError::Solver(error) => Failure::from(error),
			#[cfg(not(all(unix, not(target_os = "emscripten"))))]
			MinimizationError::NoSolver(_) => Failure::new(Status::ExternalSolverNotFound, error),
			_ => Failure::runtime(error),
		}
	}
}

#[cfg(all(unix, not(target_os = "emscripten")))]
impl From<mata_sat_minimization::SolverError> for Failure {
	fn from(error: mata_sat_minimization::SolverError) -> Failure {
		let status = if error.is_missing_solver() {
			Status::ExternalSolverNotFound
		} else {
			Status::RuntimeError
		};

		Failure::new(status, error)
	}
}

fn reduce_exactly(
	automaton: &Automaton,
	goal: ReductionGoal,
	solver: Text,
	result: &mut Automaton,
) -> Status {
	try_report(|| {
		let goal = goal.to_core()?;

		// EPSILON is a letter here. Without the numbers, its transitions would read nothing.
		let letters = automaton.used_symbols();
		let numbers = (0..).map(Symbol::new);
		let number_of = letters
			.iter()
			.copied()
			.zip(numbers)
			.collect::<BTreeMap<_, _>>();

		let numbered = automaton.map_symbols(|letter| number_of[&letter]);

		let smallest =
			mata_sat_minimization::minimize(&numbered, goal, solver_of(goal.logic(), &solver))?;
		**result = smallest.map_symbols(|number| letters[number.value() as usize]);

		Ok(())
	})
}

/// Runs the external solver, which has to exist only if there is something to solve.
#[cfg(all(unix, not(target_os = "emscripten")))]
fn solver_of(
	logic: Logic,
	command: &[u8],
) -> impl FnMut(&Formula) -> Result<Option<Model>, MinimizationError> {
	use std::ffi::OsStr;
	use std::os::unix::ffi::OsStrExt as _;

	use mata_sat_minimization::ExternalSolver;

	let mut solver = None;

	move |formula| {
		let solver = match &mut solver {
			Some(solver) => solver,
			None if command.is_empty() => {
				solver.insert(ExternalSolver::from_environment(logic, None)?)
			}
			None => solver.insert(ExternalSolver::from_command(
				logic,
				OsStr::from_bytes(command),
				None,
			)?),
		};

		Ok(solver.solve(formula)?)
	}
}

#[cfg(not(all(unix, not(target_os = "emscripten"))))]
fn solver_of(
	logic: Logic,
	_: &[u8],
) -> impl FnMut(&Formula) -> Result<Option<Model>, MinimizationError> {
	move |_| Err(MinimizationError::NoSolver(logic))
}

impl BoundedWords {
	fn to_core(self) -> Result<mata_core::nfa::BoundedWords, Failure> {
		match self {
			BoundedWords::Accepted => Ok(mata_core::nfa::BoundedWords::Accepted),
			BoundedWords::Readable => Ok(mata_core::nfa::BoundedWords::Readable),
			_ => Err(Failure::invalid("unknown kind of words")),
		}
	}
}

fn collapse_by_length(
	automaton: &Automaton,
	length: usize,
	words: BoundedWords,
	direction: ReductionDirection,
	collapsed: &mut Automaton,
) -> Status {
	try_report(|| {
		let options = LengthCollapse {
			words: words.to_core()?,
			direction: direction.to_core()?,
			epsilon: Epsilon::Symbol,
		};

		**collapsed = automaton.collapse_by_length_with(length, options);

		Ok(())
	})
}

/// Which languages of a predicate count, only the whole ones or those of all states.
pub(crate) fn granularity(whole_languages: bool) -> Granularity {
	if whole_languages {
		Granularity::Languages
	} else {
		Granularity::States
	}
}

fn collapse_by_predicates(
	automaton: &Automaton,
	predicates: AutomatonList,
	whole_languages: bool,
	direction: ReductionDirection,
	collapsed: &mut Automaton,
) -> Status {
	try_report(|| {
		let options = PredicateCollapse {
			granularity: granularity(whole_languages),
			direction: direction.to_core()?,
			epsilon: Epsilon::Symbol,
		};

		**collapsed = automaton.collapse_by_predicates_with(predicates.objects(), options);

		Ok(())
	})
}
