//! Tree automata and tree transducers, whose rules cross the interface as a list, with their text in the `.mata` format.

use std::fmt::Write;
use std::pin::Pin;

use ffi::{
	FoundTree, Output, SectionBody, SectionHeader, SimulationDirection, SimulationRelation,
	StateBuffer, StateNames, Status, SymbolNamer, SymbolReader, Text, TreeNodeList, TreeParts,
	TreePartsList, TreeRule, TreeStore, TreeSubsets, relate,
};
use mata_syntax::parser::{self, Named, ParseError};
use mata_tree::{
	Label, NotATree, RankError, Rule, SymbolPair, Tree, TreeAutomaton, TreeBuilder, TreeFormat,
	TreeParseError, TreeReader,
};
use mata_types::{Limits, Symbol};

use crate::State;
use crate::bridge::{Shared, assign_old_states, store_states};
use crate::parser::PlainSymbols;
use crate::printing::{SymbolNames, write};
use crate::reduce::granularity;
use crate::status::{Failure, report, stored, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// A rule of a tree automaton or a transducer.
	#[derive(Clone, Copy, Debug)]
	struct TreeRule<'a> {
		/// The symbol that it reads.
		input: u32,
		/// The symbol that a transducer writes. An automaton has `input` here.
		output: u32,
		/// The state that the node gets.
		target: State,
		/// The states of the children.
		children: StateList<'a>,
	}

	/// A tree automaton or a transducer.
	#[derive(Clone, Copy, Debug)]
	struct TreeParts<'a> {
		num_states: usize,
		/// The final states, sorted.
		finals: StateList<'a>,
		/// The rules, all of them different.
		rules: TreeRuleList<'a>,
	}

	/// A node of a tree, which is a list of its nodes in postorder.
	#[derive(Clone, Copy, Debug)]
	struct TreeNode {
		/// The symbol.
		symbol: u32,
		/// The number of children.
		rank: usize,
	}

	/// The simulations of a tree automaton.
	#[namespace = "mata::ta"]
	#[repr(i32)]
	enum SimulationDirection {
		/// The one that compares the trees below two states.
		Downward,
		/// The one that compares the contexts around two states.
		Upward,
	}

	extern "C++" {
		include!("../parser.hh");
		include!("../text.hh");
		include!("../trees.hh");

		type Output = crate::printing::Output;
		type SectionBody = crate::parser::ffi::SectionBody;
		type SectionHeader = crate::parser::ffi::SectionHeader;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type State = crate::bridge::Shared<crate::State>;
		type StateBuffer = crate::bridge::StateBuffer;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type StateNames = crate::parser::ffi::StateNames;
		type Status = crate::Status;
		type SymbolNamer = crate::printing::SymbolNamer;
		type SymbolReader = crate::parser::ffi::SymbolReader;
		type Text<'a> = crate::bridge::Text<'a>;
		type TreeNodeList<'a> = crate::bridge::Items<'a, crate::trees::ffi::TreeNode>;
		type TreePartsList<'a> = crate::bridge::Items<'a, crate::trees::ffi::TreeParts<'a>>;
		type TreeRuleList<'a> = crate::bridge::Items<'a, crate::trees::ffi::TreeRule<'a>>;
	}

	unsafe extern "C++" {
		#[namespace = "mata::ta"]
		type SimulationDirection;

		/// Where a tree automaton or a transducer goes.
		type TreeStore;
		/// Returns `false` if C++ code threw an exception.
		fn store(self: Pin<&mut TreeStore>, automaton: &TreeParts) -> bool;

		/// Where the sets of states go that the states of a deterministic automaton stand for.
		type TreeSubsets;
		/// Takes the states of all sets one after another and where each set ends.
		fn assign(self: Pin<&mut TreeSubsets>, states: StateList, ends: SizeList);

		/// Where a tree goes, if anybody wants one.
		type FoundTree;
		fn is_wanted(self: &FoundTree) -> bool;
		/// Takes the next node in postorder.
		fn push(self: Pin<&mut FoundTree>, symbol: u32, rank: usize);
		/// Ends the tree.
		fn store(self: Pin<&mut FoundTree>);

		/// The C++ class `Simlib::Util::BinaryRelation`.
		type SimulationRelation;
		fn relate(relation: Pin<&mut SimulationRelation>, row: usize, column: usize);
	}

	extern "Rust" {
		/// Checks that a tree automaton has all states of its rules and all its final states.
		fn ta_validate(automaton: &TreeParts) -> Status;

		/// Checks that a transducer has all states of its rules and all its final states.
		fn tt_validate(transducer: &TreeParts) -> Status;

		/// Stores the states that the root of a tree can get, sorted.
		fn ta_evaluate(
			automaton: &TreeParts,
			tree: TreeNodeList,
			states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores whether a tree automaton accepts no tree. If it accepts one, it is stored too.
		fn ta_is_lang_empty(
			automaton: &TreeParts,
			is_empty: &mut bool,
			accepted: Pin<&mut FoundTree>,
		) -> Status;

		/// Stores whether no two rules differ only in their targets.
		fn ta_is_deterministic(automaton: &TreeParts, is_deterministic: &mut bool) -> Status;

		/// Stores a deterministic automaton for the same trees and the sets of states that its states stand for.
		fn ta_determinize(
			automaton: &TreeParts,
			dfa: Pin<&mut TreeStore>,
			map: Pin<&mut TreeSubsets>,
		) -> Status;

		/// Stores the part of a tree automaton that is on accepting runs, and the states that are left with their old
		/// numbers.
		fn ta_trim(
			automaton: &TreeParts,
			trimmed: Pin<&mut TreeStore>,
			kept: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores a tree automaton for the trees that both automata accept.
		fn ta_intersection(
			left: &TreeParts,
			right: &TreeParts,
			intersection: Pin<&mut TreeStore>,
		) -> Status;

		/// Stores whether `bigger` accepts all trees of `smaller`. If it does not, such a tree is stored too.
		fn ta_is_included(
			smaller: &TreeParts,
			bigger: &TreeParts,
			is_included: &mut bool,
			rejected: Pin<&mut FoundTree>,
		) -> Status;

		/// Relates each state to the states that simulate it. The relation is empty and has the size of the automaton.
		fn ta_simulation(
			automaton: &TreeParts,
			direction: SimulationDirection,
			simulation: Pin<&mut SimulationRelation>,
		) -> Status;

		/// Stores a tree automaton for the same trees in which the states are merged that simulate each other downward.
		fn ta_reduce_downward(automaton: &TreeParts, reduced: Pin<&mut TreeStore>) -> Status;

		/// Does the same with the composition of the downward and the upward simulation.
		fn ta_reduce_composed(automaton: &TreeParts, reduced: Pin<&mut TreeStore>) -> Status;

		/// Stores a tree automaton with the states merged that have trees in common with the same states of the
		/// predicates, or with the same whole predicates if `whole_languages`.
		fn ta_collapse_by_predicates(
			automaton: &TreeParts,
			predicates: TreePartsList,
			whole_languages: bool,
			collapsed: Pin<&mut TreeStore>,
		) -> Status;

		/// Stores a tree automaton with the states merged that agree on all contexts of depth at most `height`.
		fn ta_collapse_by_height(
			automaton: &TreeParts,
			height: usize,
			collapsed: Pin<&mut TreeStore>,
		) -> Status;

		/// Stores the transducer that writes what `transducer` reads and reads what it writes.
		fn tt_invert(transducer: &TreeParts, inverted: Pin<&mut TreeStore>) -> Status;

		/// Stores a tree automaton for the trees that a transducer writes when it reads those of `input`.
		fn tt_apply(
			transducer: &TreeParts,
			input: &TreeParts,
			output: Pin<&mut TreeStore>,
		) -> Status;
	}

	// The functions with the prefix `ta` are for tree automata, those with `tt` for tree transducers.
	extern "Rust" {
		/// Reads the only tree automaton in a text and hands the names of its states over.
		fn ta_read_mata(
			text: Text,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: Pin<&mut TreeStore>,
		) -> Status;

		/// Reads the only tree transducer in a text in the same way.
		fn tt_read_mata(
			text: Text,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			transducer: Pin<&mut TreeStore>,
		) -> Status;

		/// Builds a tree automaton from a section and hands the names of its states over.
		fn ta_build_from_section(
			header: &SectionHeader,
			body: Pin<&mut SectionBody>,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: Pin<&mut TreeStore>,
		) -> Status;

		/// Builds a tree transducer from a section in the same way.
		fn tt_build_from_section(
			header: &SectionHeader,
			body: Pin<&mut SectionBody>,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			transducer: Pin<&mut TreeStore>,
		) -> Status;

		/// Writes a tree automaton in the `.mata` format. Without an alphabet, symbols are numbers and the text does not
		/// say that they have names.
		fn ta_write_mata(
			automaton: &TreeParts,
			names: Pin<&mut SymbolNamer>,
			output: Pin<&mut Output>,
		) -> Status;

		/// Writes a tree transducer in the same way.
		fn tt_write_mata(
			transducer: &TreeParts,
			names: Pin<&mut SymbolNamer>,
			output: Pin<&mut Output>,
		) -> Status;
	}
}

/// The largest trees that a search returns.
const TREE_LIMITS: Limits = Limits::new().max_nodes(1 << 24);

impl TreeParts<'_> {
	/// Reads the automaton, which can have states only below its number of states.
	fn read<L: Label>(&self) -> Result<TreeAutomaton<L>, Failure> {
		self.read_below(self.num_states)
	}

	/// Reads the automaton with as many states as its rules and final states need.
	fn read_any<L: Label>(&self) -> Result<TreeAutomaton<L>, Failure> {
		self.read_below(State::MAX_STATES)
	}

	fn read_below<L: Label>(&self, max_states: usize) -> Result<TreeAutomaton<L>, Failure> {
		let mut automaton = TreeAutomaton::new();
		let finals = self.finals_below(max_states, L::FORMAT)?;

		let last = self.num_states.saturating_sub(1);
		State::new(last).map_err(|_| ParseError::TooManyStates)?;

		automaton.reserve_states(self.num_states);
		automaton.reserve_rules(self.rules.len());

		for &state in finals {
			automaton.insert_final(state);
		}

		for rule in self.rules() {
			check_states(&rule, max_states)?;
			automaton.insert_distinct(rule)?;
		}

		Ok(automaton)
	}

	/// Checks the states of the rules and the final states.
	fn validate<L: Label>(&self) -> Result<(), Failure> {
		self.finals_below(self.num_states, L::FORMAT)?;

		self.rules::<L>()
			.try_for_each(|rule| check_states(&rule, self.num_states))
	}

	/// The final states if they are all below `max_states`.
	fn finals_below(&self, max_states: usize, format: TreeFormat) -> Result<&[State], Failure> {
		let finals = self.finals.items();

		if finals.iter().all(|state| state.index() < max_states) {
			Ok(finals)
		} else {
			Err(outside("final state", format))
		}
	}

	/// The rules, whose states nobody has checked.
	fn rules<L: Label>(&self) -> impl Iterator<Item = Rule<'_, L>> {
		self.rules.iter().map(|rule| {
			let label = L::from_symbols(Symbol::new(rule.input), Symbol::new(rule.output));
			Rule::new(label, rule.children.items(), rule.target.0)
		})
	}
}

impl FoundTree {
	/// Hands a tree over.
	fn set(mut self: Pin<&mut FoundTree>, tree: &Tree) {
		for node in tree.nodes() {
			self.as_mut().push(node.symbol.value(), node.rank);
		}

		self.store();
	}
}

impl From<RankError> for Failure {
	fn from(error: RankError) -> Failure {
		Failure::invalid(error)
	}
}

impl From<NotATree> for Failure {
	fn from(error: NotATree) -> Failure {
		Failure::invalid(error)
	}
}

/// Checks that all states of a rule are below `max_states`.
#[inline]
fn check_states<L: Label>(rule: &Rule<'_, L>, max_states: usize) -> Result<(), Failure> {
	let is_outside = |state: &State| state.index() >= max_states;

	if is_outside(&rule.target) {
		Err(outside("target", L::FORMAT))
	} else if rule.children.iter().any(is_outside) {
		Err(outside("child", L::FORMAT))
	} else {
		Ok(())
	}
}

/// The error for a state that is not below the number of states.
#[cold]
fn outside(role: &str, format: TreeFormat) -> Failure {
	let owner = match format {
		TreeFormat::Automaton if role == "final state" => "TA",
		TreeFormat::Automaton => "TA transition",
		TreeFormat::Transducer => "tree transducer",
	};

	Failure::new(
		Status::LogicError,
		format_args!("{owner} {role} is outside the state set"),
	)
}

/// Hands an automaton over.
fn store(automaton: &TreeAutomaton<impl Label>, sink: Pin<&mut TreeStore>) -> Result<(), Failure> {
	let finals = automaton.finals().iter().copied().collect::<Vec<_>>();

	let rules = automaton
		.rules()
		.map(|rule| TreeRule {
			input: rule.label.read().value(),
			output: rule.label.written().value(),
			target: Shared(rule.target),
			children: rule.children.into(),
		})
		.collect::<Vec<_>>();

	stored(sink.store(&TreeParts {
		num_states: automaton.num_states(),
		finals: finals.as_slice().into(),
		rules: rules.as_slice().into(),
	}))
}

fn ta_validate(automaton: &TreeParts) -> Status {
	try_report(|| automaton.validate::<Symbol>())
}

fn tt_validate(transducer: &TreeParts) -> Status {
	try_report(|| transducer.validate::<SymbolPair>())
}

fn ta_evaluate(
	automaton: &TreeParts,
	tree: TreeNodeList<'_>,
	states: Pin<&mut StateBuffer>,
) -> Status {
	try_report(|| {
		let automaton = automaton.read::<Symbol>()?;
		let nodes = tree.iter().map(|node| (node.symbol, node.rank));
		let tree = Tree::from_postorder(nodes)?;
		store_states(states, &automaton.evaluate(&tree));

		Ok(())
	})
}

fn ta_is_lang_empty(
	automaton: &TreeParts,
	is_empty: &mut bool,
	accepted: Pin<&mut FoundTree>,
) -> Status {
	try_report(|| {
		let automaton = automaton.read::<Symbol>()?;

		if accepted.is_wanted() {
			let tree = automaton.find_tree_within(&TREE_LIMITS)?;
			*is_empty = tree.is_none();

			if let Some(tree) = tree {
				accepted.set(&tree);
			}
		} else {
			*is_empty = automaton.is_lang_empty();
		}

		Ok(())
	})
}

fn ta_is_deterministic(automaton: &TreeParts, is_deterministic: &mut bool) -> Status {
	report(|| {
		let rules = automaton.rules::<Symbol>();
		*is_deterministic = mata_tree::have_distinct_left_sides(rules);
	})
}

fn ta_determinize(
	automaton: &TreeParts,
	dfa: Pin<&mut TreeStore>,
	map: Pin<&mut TreeSubsets>,
) -> Status {
	try_report(|| {
		let automaton = automaton.read::<Symbol>()?;
		let (result, subsets) = automaton.determinize_with_subsets();
		drop(automaton);

		store(&result, dfa)?;

		let (states, ends) = subsets.into_parts();
		map.assign(states.as_slice().into(), ends.as_slice().into());

		Ok(())
	})
}

fn ta_trim(
	automaton: &TreeParts,
	trimmed: Pin<&mut TreeStore>,
	kept: Pin<&mut StateBuffer>,
) -> Status {
	try_report(|| {
		let mut automaton = automaton.read::<Symbol>()?;
		assign_old_states(kept, &automaton.trim());

		store(&automaton, trimmed)
	})
}

fn ta_intersection(
	left: &TreeParts,
	right: &TreeParts,
	intersection: Pin<&mut TreeStore>,
) -> Status {
	try_report(|| {
		let left = left.read::<Symbol>()?;
		let right = right.read()?;

		store(&left.intersection(&right), intersection)
	})
}

fn ta_is_included(
	smaller: &TreeParts,
	bigger: &TreeParts,
	is_included: &mut bool,
	rejected: Pin<&mut FoundTree>,
) -> Status {
	try_report(|| {
		let smaller = smaller.read::<Symbol>()?;
		let bigger = bigger.read()?;

		if rejected.is_wanted() {
			let tree = smaller.find_tree_not_in_within(&bigger, &TREE_LIMITS)?;
			*is_included = tree.is_none();

			if let Some(tree) = tree {
				rejected.set(&tree);
			}
		} else {
			*is_included = smaller.is_included_in(&bigger);
		}

		Ok(())
	})
}

fn ta_simulation(
	automaton: &TreeParts,
	direction: SimulationDirection,
	mut simulation: Pin<&mut SimulationRelation>,
) -> Status {
	try_report(|| {
		let simulate = match direction {
			SimulationDirection::Downward => TreeAutomaton::downward_simulation,
			SimulationDirection::Upward => TreeAutomaton::upward_simulation,
			_ => {
				return Err(Failure::invalid("unknown tree simulation direction"));
			}
		};

		for (state, simulating) in simulate(&automaton.read()?).iter() {
			relate(simulation.as_mut(), state, simulating);
		}

		Ok(())
	})
}

fn ta_reduce_downward(automaton: &TreeParts, reduced: Pin<&mut TreeStore>) -> Status {
	try_report(|| {
		let automaton = automaton.read::<Symbol>()?;
		store(&automaton.reduce_by_downward_simulation().0, reduced)
	})
}

fn ta_reduce_composed(automaton: &TreeParts, reduced: Pin<&mut TreeStore>) -> Status {
	try_report(|| {
		let automaton = automaton.read::<Symbol>()?;
		store(&automaton.reduce_by_composed_simulation().0, reduced)
	})
}

fn ta_collapse_by_predicates(
	automaton: &TreeParts,
	predicates: TreePartsList<'_>,
	whole_languages: bool,
	collapsed: Pin<&mut TreeStore>,
) -> Status {
	try_report(|| {
		let predicates = predicates
			.iter()
			.map(TreeParts::read::<Symbol>)
			.collect::<Result<Vec<_>, _>>()?;

		let automaton = automaton.read::<Symbol>()?;

		store(
			&automaton.collapse_by_predicates(&predicates, granularity(whole_languages)),
			collapsed,
		)
	})
}

fn ta_collapse_by_height(
	automaton: &TreeParts,
	height: usize,
	collapsed: Pin<&mut TreeStore>,
) -> Status {
	try_report(|| {
		let automaton = automaton.read::<Symbol>()?;
		store(&automaton.collapse_by_height(height), collapsed)
	})
}

fn tt_invert(transducer: &TreeParts, inverted: Pin<&mut TreeStore>) -> Status {
	try_report(|| {
		let transducer = transducer.read::<SymbolPair>()?;
		store(&transducer.inverted(), inverted)
	})
}

fn tt_apply(transducer: &TreeParts, input: &TreeParts, output: Pin<&mut TreeStore>) -> Status {
	try_report(|| {
		let transducer = transducer.read::<SymbolPair>()?;
		let input = input.read()?;

		store(&transducer.apply(&input), output)
	})
}

impl From<TreeParseError> for Failure {
	fn from(error: TreeParseError) -> Failure {
		match error {
			TreeParseError::Parse(error) => error.into(),
			TreeParseError::Rank(error) => error.into(),
			_ => Failure::runtime(error),
		}
	}
}

fn ta_read_mata(
	text: Text<'_>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: Pin<&mut TreeStore>,
) -> Status {
	read::<Symbol>(text, names, symbols, automaton)
}

fn tt_read_mata(
	text: Text<'_>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	transducer: Pin<&mut TreeStore>,
) -> Status {
	read::<SymbolPair>(text, names, symbols, transducer)
}

fn read<L: Label>(
	text: Text<'_>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: Pin<&mut TreeStore>,
) -> Status {
	try_report(|| {
		let read = TreeReader::new()
			.with_names(&names.given()?)
			.read::<L>(text.str()?, &mut PlainSymbols::from(symbols))?;

		store_named(&read, names, automaton)
	})
}

fn ta_build_from_section(
	header: &SectionHeader,
	body: Pin<&mut SectionBody>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: Pin<&mut TreeStore>,
) -> Status {
	build::<Symbol>(header, body, names, symbols, automaton)
}

fn tt_build_from_section(
	header: &SectionHeader,
	body: Pin<&mut SectionBody>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	transducer: Pin<&mut TreeStore>,
) -> Status {
	build::<SymbolPair>(header, body, names, symbols, transducer)
}

fn build<L: Label>(
	header: &SectionHeader,
	body: Pin<&mut SectionBody>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: Pin<&mut TreeStore>,
) -> Status {
	try_report(|| {
		let given = parser::StateNames::with_max_number(names.given()?, 2 * body.num_lines());
		let kind = header.kind();
		let keys = header.to_keys()?;
		let mut alphabet = PlainSymbols::from(symbols);
		let mut builder = TreeBuilder::<_, L>::new(kind.str()?, &keys, given, &mut alphabet)?;

		body.for_each_block(|block| {
			block.for_each_line(|line| Ok(builder.add_rule(line.iter().cloned())?))
		})?;

		store_named(&builder.build(), names, automaton)
	})
}

fn store_named(
	read: &Named<TreeAutomaton<impl Label>>,
	names: Pin<&mut StateNames>,
	automaton: Pin<&mut TreeStore>,
) -> Result<(), Failure> {
	store(&read.automaton, automaton)?;
	names.store(&read.names);

	Ok(())
}

fn ta_write_mata(
	automaton: &TreeParts,
	names: Pin<&mut SymbolNamer>,
	output: Pin<&mut Output>,
) -> Status {
	print::<Symbol>(automaton, names, output)
}

fn tt_write_mata(
	transducer: &TreeParts,
	names: Pin<&mut SymbolNamer>,
	output: Pin<&mut Output>,
) -> Status {
	print::<SymbolPair>(transducer, names, output)
}

fn print<L: Label>(
	automaton: &TreeParts,
	names: Pin<&mut SymbolNamer>,
	output: Pin<&mut Output>,
) -> Status {
	write(output, |chunks| {
		let automaton = automaton.read_any::<L>()?;

		if names.has_alphabet() {
			automaton.write_mata(&SymbolNames::from(names), chunks)?;
		} else {
			write!(chunks, "{automaton}")?;
		}

		Ok::<_, Failure>(())
	})
}
