//! Formulas, the intermediate automata that have them on their transitions, and their Boolean functions, which are
//! binary decision diagrams.

use std::pin::Pin;

use ffi::{
	AlphabetType, AutomatonHeader, AutomatonType, Bdd, BddBuffer, BddList, BoolList, FormulaNode,
	FormulaNodeKind, FormulaNodeList, IntermediateStore, ListedNames, MintermPartition, Naming,
	SectionBody, SectionHeader, SizeList, Status, Text, TextList, assign_bdds,
};
use mata_core::mintermization::{Checkpoint, Mintermization};
use mata_syntax::parser::{
	self, AlphabetKind, AutomatonKind, Formula, IntermediateAutomaton, NamingScheme, Namings, Node,
	Operand, OperandKind, Operator, ParseError, TransitionBlock,
};

use crate::status::{Failure, report, stored, try_report};

/// Owns the nodes of diagrams, creates their variables and knows the variables of symbols.
#[derive(Debug, Default)]
pub struct Bdds(Mintermization);

impl Bdds {
	fn new_var(&mut self, variable: &mut Bdd) -> Status {
		try_report(|| {
			**variable = self.0.bdds_mut().new_var()?;
			Ok(())
		})
	}

	fn conjunction(&mut self, lhs: Bdd, rhs: Bdd, conjunction: &mut Bdd) -> Status {
		try_report(|| {
			**conjunction = self.0.bdds_mut().and(*lhs, *rhs)?;
			Ok(())
		})
	}

	fn is_subset(&mut self, lhs: Bdd, rhs: Bdd, is_subset: &mut bool) -> Status {
		report(|| *is_subset = self.0.bdds_mut().is_subset(*lhs, *rhs))
	}

	fn num_nodes(&mut self, bdd: Bdd, num_nodes: &mut usize) -> Status {
		report(|| *num_nodes = self.0.bdds_mut().num_nodes(*bdd))
	}

	fn is_satisfied(
		&mut self,
		bdd: Bdd,
		assignment: BoolList<'_>,
		is_satisfied: &mut bool,
	) -> Status {
		report(|| *is_satisfied = self.0.bdds_mut().is_satisfied(*bdd, &assignment))
	}

	fn partition(
		&mut self,
		sources: BddList<'_>,
		mut result: Pin<&mut MintermPartition>,
	) -> Status {
		try_report(|| {
			let partition = self.0.partition(&sources)?;
			result
				.as_mut()
				.set_minterms(partition.minterms.as_slice().into());

			for minterms in &partition.minterms_of_source {
				result.as_mut().add_source(minterms.as_slice().into());
			}

			Ok(())
		})
	}

	fn symbol(&mut self, name: Text<'_>, variable: &mut Bdd) -> Status {
		try_report(|| {
			**variable = self.0.symbol(name.str()?)?;
			Ok(())
		})
	}

	fn formulas(
		&mut self,
		nodes: FormulaNodeList<'_>,
		ends: SizeList<'_>,
		result: Pin<&mut BddBuffer>,
	) -> Status {
		try_report(|| {
			let mut functions = Vec::with_capacity(ends.len());
			let mut start = 0;

			for &end in ends.items() {
				let nodes = nodes
					.get(start..end)
					.ok_or_else(|| Failure::invalid("the formulas overlap or have no end"))?;

				functions.push(match FormulaNodeList::from(nodes).formula()? {
					Some(formula) => self.0.formula(formula.view())?,
					None => mata_core::bdd::Bdd::ONE,
				});

				start = end;
			}

			assign_bdds(result, functions.as_slice().into());

			Ok(())
		})
	}

	fn checkpoint(&self, num_symbols: &mut usize, num_formulas: &mut usize) {
		let checkpoint = self.0.checkpoint();
		*num_symbols = checkpoint.num_symbols;
		*num_formulas = checkpoint.num_formulas;
	}

	fn rollback(&mut self, num_symbols: usize, num_formulas: usize) {
		self.0.rollback(Checkpoint {
			num_symbols,
			num_formulas,
		});
	}
}

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// What a node of a formula in postfix order is.
	#[derive(Debug)]
	enum FormulaNodeKind {
		/// A state.
		State,
		/// A node of an alternating automaton.
		Node,
		/// A symbol.
		Symbol,
		/// The constant that is always true.
		True,
		/// The constant that is always false.
		False,
		/// The negation of the formula before the node.
		Not,
		/// The conjunction of the two formulas before the node.
		And,
		/// The disjunction of the two formulas before the node.
		Or,
		/// An opening parenthesis. It is a part of no formula, but it can stand where the source of a transition should
		/// be.
		Opening,
		/// A closing parenthesis, which can stand there too.
		Closing,
	}

	/// A node of a formula.
	#[derive(Clone, Copy, Debug)]
	struct FormulaNode<'a> {
		/// The name of a state, a node or a symbol with its marker, otherwise anything.
		name: Text<'a>,
		/// What the node is.
		kind: FormulaNodeKind,
		/// Whether the name has a marker, which is its first character.
		is_marked: bool,
	}

	/// The kind of an automaton.
	#[repr(u8)]
	#[derive(Debug)]
	enum AutomatonType {
		/// A nondeterministic finite automaton.
		Nfa,
		/// A nondeterministic finite transducer.
		Nft,
	}

	/// What the symbols of an automaton are.
	#[repr(u8)]
	#[derive(Debug)]
	enum AlphabetType {
		/// Names.
		Explicit,
		/// Vectors of bits.
		Bitvector,
		/// Classes of characters.
		Class,
		/// Intervals of numbers.
		Intervals,
	}

	/// How names of one kind are recognized.
	#[repr(u8)]
	#[derive(Debug)]
	enum Naming {
		/// Any name that is of no other kind.
		Auto,
		/// Names that start with a marker.
		Marked,
		/// Listed names.
		Enum,
		/// Characters.
		Chars,
		/// Characters in UTF-8.
		Utf,
	}

	/// What an automaton is and how its names are recognized.
	#[derive(Clone, Copy, Debug)]
	struct AutomatonHeader {
		/// The kind of the automaton.
		kind: AutomatonType,
		/// What the symbols are.
		alphabet: AlphabetType,
		/// How the names of states are recognized.
		states: Naming,
		/// How the names of symbols are recognized.
		symbols: Naming,
		/// How the names of nodes are recognized.
		nodes: Naming,
	}

	/// The names that are listed as those of states, symbols and nodes.
	#[derive(Clone, Copy, Debug)]
	struct ListedNames<'a> {
		/// The states.
		states: TextList<'a>,
		/// The symbols.
		symbols: TextList<'a>,
		/// The nodes.
		nodes: TextList<'a>,
	}

	extern "C++" {
		include!("../formulas.hh");
		include!("../parser.hh");

		type Bdd = crate::bridge::Shared<mata_core::bdd::Bdd>;
		type BddList<'a> = crate::bridge::Items<'a, mata_core::bdd::Bdd>;
		type BoolList<'a> = crate::bridge::Items<'a, bool>;
		type FormulaNodeList<'a> = crate::bridge::Items<'a, crate::formulas::ffi::FormulaNode<'a>>;
		type SectionBody = crate::parser::ffi::SectionBody;
		type SectionHeader = crate::parser::ffi::SectionHeader;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type Status = crate::Status;
		type Text<'a> = crate::bridge::Text<'a>;
		type TextList<'a> = crate::bridge::Items<'a, crate::bridge::Text<'a>>;
	}

	unsafe extern "C++" {
		type AlphabetType;
		type AutomatonType;
		type Naming;

		/// Stores what is read into an intermediate automaton. The methods return `false` after an exception, which
		/// C++ code throws later.
		type IntermediateStore;
		fn set_header(self: Pin<&mut IntermediateStore>, header: AutomatonHeader);
		fn set_initial(self: Pin<&mut IntermediateStore>, formula: FormulaNodeList) -> bool;
		fn set_final(self: Pin<&mut IntermediateStore>, formula: FormulaNodeList) -> bool;
		/// Adds the level of a state of a transducer, such as `1:0` for the state 1 on level 0.
		fn add_level(self: Pin<&mut IntermediateStore>, level: Text) -> bool;
		/// Adds transitions. The nodes of each up to its end are the source and then the formula.
		fn add_transitions(
			self: Pin<&mut IntermediateStore>,
			nodes: FormulaNodeList,
			ends: SizeList,
		) -> bool;

		/// Where a list of functions goes.
		type BddBuffer;
		fn assign_bdds(buffer: Pin<&mut BddBuffer>, bdds: BddList);

		/// Where the minterms of functions go.
		type MintermPartition;
		fn set_minterms(self: Pin<&mut MintermPartition>, minterms: BddList);
		/// Adds the indices of the minterms of the next function.
		fn add_source(self: Pin<&mut MintermPartition>, minterms: SizeList);
	}

	extern "Rust" {
		/// Reads what is in the type and the keys of a section into an automaton.
		fn read_automaton_header(
			section: &SectionHeader,
			automaton: Pin<&mut IntermediateStore>,
		) -> Status;

		/// Reads the transitions on the lines of a section into an automaton.
		fn read_transitions(
			header: AutomatonHeader,
			listed: ListedNames,
			lines: Pin<&mut SectionBody>,
			automaton: Pin<&mut IntermediateStore>,
		) -> Status;

		/// Owns the nodes of diagrams, creates their variables and knows the variables of symbols.
		type Bdds;

		/// Makes a manager without variables.
		fn new_bdds() -> Box<Bdds>;

		/// Stores a new variable, ordered below all others.
		fn new_var(self: &mut Bdds, variable: &mut Bdd) -> Status;

		/// Stores the conjunction of two functions.
		fn conjunction(self: &mut Bdds, lhs: Bdd, rhs: Bdd, conjunction: &mut Bdd) -> Status;

		/// Stores whether the function `lhs` implies `rhs`.
		fn is_subset(self: &mut Bdds, lhs: Bdd, rhs: Bdd, is_subset: &mut bool) -> Status;

		/// Stores the number of nodes of a diagram, the constant one included.
		fn num_nodes(self: &mut Bdds, bdd: Bdd, num_nodes: &mut usize) -> Status;

		/// Stores the value of a function for the values of the variables in `assignment`.
		fn is_satisfied(
			self: &mut Bdds,
			bdd: Bdd,
			assignment: BoolList,
			is_satisfied: &mut bool,
		) -> Status;

		/// Splits all vectors into the minterms of the functions `sources`.
		fn partition(
			self: &mut Bdds,
			sources: BddList,
			partition: Pin<&mut MintermPartition>,
		) -> Status;

		/// Stores the variable of the symbol `name`, a new one if the name is new.
		fn symbol(self: &mut Bdds, name: Text, variable: &mut Bdd) -> Status;

		/// Stores the functions of formulas, whose nodes in postfix order stand one after another in `nodes` up to their
		/// `ends`. Their names are those of symbols, and new ones get variables from left to right.
		fn formulas(
			self: &mut Bdds,
			nodes: FormulaNodeList,
			ends: SizeList,
			functions: Pin<&mut BddBuffer>,
		) -> Status;

		/// Stores how many symbols and formulas are known.
		fn checkpoint(self: &Bdds, num_symbols: &mut usize, num_formulas: &mut usize);

		/// Forgets all symbols and formulas but the first ones. The names of these symbols get new variables later.
		fn rollback(self: &mut Bdds, num_symbols: usize, num_formulas: usize);
	}
}

impl<'a> FormulaNode<'a> {
	/// The node, unless it is a part of no formula.
	fn node(&self) -> Result<Node<'a>, Failure> {
		let kind = match self.kind {
			FormulaNodeKind::State => OperandKind::State,
			FormulaNodeKind::Node => OperandKind::Node,
			FormulaNodeKind::Symbol => OperandKind::Symbol,
			FormulaNodeKind::True => {
				return Ok(Node::Operand(Operand::new("\\true", OperandKind::True)));
			}
			FormulaNodeKind::False => {
				return Ok(Node::Operand(Operand::new("\\false", OperandKind::False)));
			}
			FormulaNodeKind::Not => return Ok(Node::Operator(Operator::Not)),
			FormulaNodeKind::And => return Ok(Node::Operator(Operator::And)),
			FormulaNodeKind::Or => return Ok(Node::Operator(Operator::Or)),
			FormulaNodeKind::Opening => return Err(unexpected("(")),
			_ => return Err(unexpected(")")),
		};

		let name = &self.name.str()?[usize::from(self.is_marked)..];

		Ok(Node::Operand(Operand::new(name, kind)))
	}
}

impl From<FormulaNodeKind> for FormulaNode<'_> {
	/// A node without a name.
	fn from(kind: FormulaNodeKind) -> Self {
		FormulaNode {
			name: "".into(),
			kind,
			is_marked: false,
		}
	}
}

/// The node borrows the name of the operand.
impl<'a> From<&'a Operand<'_>> for FormulaNode<'a> {
	fn from(operand: &'a Operand<'_>) -> FormulaNode<'a> {
		let token = operand.token();

		let kind = match operand.kind() {
			OperandKind::State => FormulaNodeKind::State,
			OperandKind::Node => FormulaNodeKind::Node,
			OperandKind::Symbol => FormulaNodeKind::Symbol,
			OperandKind::True => FormulaNodeKind::True,
			OperandKind::False => FormulaNodeKind::False,
			OperandKind::Syntax => match token.as_bytes() {
				[b'!', ..] => FormulaNodeKind::Not,
				[b'&', ..] => FormulaNodeKind::And,
				[b'|', ..] => FormulaNodeKind::Or,
				b"(" => FormulaNodeKind::Opening,
				_ => FormulaNodeKind::Closing,
			},
		};

		FormulaNode {
			name: token.into(),
			kind,
			is_marked: operand.name().len() < token.len(),
		}
	}
}

/// The node borrows the name of an operand.
impl<'a> From<&'a Node<'_>> for FormulaNode<'a> {
	fn from(node: &'a Node<'_>) -> FormulaNode<'a> {
		match node {
			Node::Operand(operand) => operand.into(),
			Node::Operator(Operator::Not) => FormulaNodeKind::Not.into(),
			Node::Operator(Operator::And) => FormulaNodeKind::And.into(),
			Node::Operator(Operator::Or) => FormulaNodeKind::Or.into(),
		}
	}
}

impl<'a> FormulaNodeList<'a> {
	/// The formula with these nodes. `None` if there are none.
	pub(crate) fn formula(&self) -> Result<Option<Formula<'a>>, Failure> {
		let nodes = self
			.items()
			.iter()
			.map(FormulaNode::node)
			.collect::<Result<Vec<_>, _>>()?;

		Ok(Formula::from_postfix(nodes)?)
	}
}

fn unexpected(token: &str) -> Failure {
	let token = token.to_owned();
	ParseError::UnexpectedToken { token }.into()
}

impl From<AutomatonKind> for AutomatonType {
	fn from(kind: AutomatonKind) -> AutomatonType {
		match kind {
			AutomatonKind::Nfa => AutomatonType::Nfa,
			AutomatonKind::Nft => AutomatonType::Nft,
		}
	}
}

impl From<AutomatonType> for AutomatonKind {
	fn from(kind: AutomatonType) -> AutomatonKind {
		match kind {
			AutomatonType::Nfa => AutomatonKind::Nfa,
			_ => AutomatonKind::Nft,
		}
	}
}

impl From<AlphabetKind> for AlphabetType {
	fn from(alphabet: AlphabetKind) -> AlphabetType {
		match alphabet {
			AlphabetKind::Explicit => AlphabetType::Explicit,
			AlphabetKind::Bitvector => AlphabetType::Bitvector,
			AlphabetKind::Intervals => AlphabetType::Intervals,
		}
	}
}

/// Transitions are read in the same way for all alphabets but the vectors of bits.
impl From<AlphabetType> for AlphabetKind {
	fn from(alphabet: AlphabetType) -> AlphabetKind {
		match alphabet {
			AlphabetType::Bitvector => AlphabetKind::Bitvector,
			_ => AlphabetKind::Explicit,
		}
	}
}

impl From<NamingScheme> for Naming {
	fn from(scheme: NamingScheme) -> Naming {
		match scheme {
			NamingScheme::Auto => Naming::Auto,
			NamingScheme::Marked => Naming::Marked,
			NamingScheme::Enumerated => Naming::Enum,
			NamingScheme::Chars => Naming::Chars,
			NamingScheme::Utf8 => Naming::Utf,
		}
	}
}

impl From<Naming> for NamingScheme {
	fn from(naming: Naming) -> NamingScheme {
		match naming {
			Naming::Auto => NamingScheme::Auto,
			Naming::Marked => NamingScheme::Marked,
			Naming::Enum => NamingScheme::Enumerated,
			Naming::Chars => NamingScheme::Chars,
			_ => NamingScheme::Utf8,
		}
	}
}

fn read_automaton_header(
	section: &SectionHeader,
	mut automaton: Pin<&mut IntermediateStore>,
) -> Status {
	try_report(|| {
		let keys = section.to_keys()?;
		let kind_text = section.kind();
		let kind_text = kind_text.str()?;
		let kind = kind_text.parse::<AutomatonKind>()?;
		let alphabet = kind_text.parse()?;
		// The namings have to cover the states of a transducer too, as if it was an NFA.
		let read = IntermediateAutomaton::from_keys(AutomatonKind::Nfa, alphabet, &keys)?;

		if kind == AutomatonKind::Nft {
			for value in keys.get("Levels").into_iter().flatten() {
				let level = read.namings.unmarked_level(value)?;
				stored(automaton.as_mut().add_level(level.into()))?;
			}
		}

		let header = AutomatonHeader {
			kind: kind.into(),
			alphabet: alphabet.into(),
			states: read.namings.states.scheme.into(),
			symbols: read.namings.symbols.scheme.into(),
			nodes: read.namings.nodes.scheme.into(),
		};
		automaton.as_mut().set_header(header);

		if let Some(formula) = &read.initial_formula {
			stored(
				automaton
					.as_mut()
					.set_initial(nodes(formula).as_slice().into()),
			)?;
		}

		if let Some(formula) = &read.final_formula {
			stored(automaton.set_final(nodes(formula).as_slice().into()))?;
		}

		Ok(())
	})
}

fn nodes<'a>(formula: &'a Formula<'_>) -> Vec<FormulaNode<'a>> {
	formula.view().postfix().map(FormulaNode::from).collect()
}

fn read_transitions(
	header: AutomatonHeader,
	listed: ListedNames<'_>,
	lines: Pin<&mut SectionBody>,
	mut automaton: Pin<&mut IntermediateStore>,
) -> Status {
	try_report(|| {
		let reader = IntermediateAutomaton {
			kind: AutomatonKind::Nfa,
			alphabet: header.alphabet.into(),
			namings: Namings {
				states: naming(header.states, listed.states)?,
				symbols: naming(header.symbols, listed.symbols)?,
				nodes: naming(header.nodes, listed.nodes)?,
			},
			initial_formula: None,
			final_formula: None,
			transitions: Vec::new(),
		};

		lines.for_each_block(|block| {
			let mut transitions =
				TransitionBlock::with_capacity(&reader, block.ends.len(), block.tokens.len());

			block.for_each_line(|line| {
				transitions
					.read(line)
					.map_err(|error| of_kind(error, header.kind.into()).into())
			})?;

			let mut nodes = Vec::with_capacity(block.tokens.len() + block.ends.len());
			let mut ends = Vec::with_capacity(block.ends.len());

			for (source, formula) in transitions.iter() {
				nodes.push(FormulaNode::from(source));
				nodes.extend(formula.postfix().map(FormulaNode::from));
				ends.push(nodes.len());
			}

			stored(
				automaton
					.as_mut()
					.add_transitions(nodes.as_slice().into(), ends.as_slice().into()),
			)
		})
	})
}

fn naming(scheme: Naming, names: TextList<'_>) -> Result<parser::Naming<'_>, Failure> {
	Ok(parser::Naming {
		scheme: scheme.into(),
		names: names.strs()?.into_iter().map(Into::into).collect(),
	})
}

/// The error for an automaton of kind `kind`.
fn of_kind(mut error: ParseError, automaton_kind: AutomatonKind) -> ParseError {
	if let ParseError::ExplicitTransition { kind, .. }
	| ParseError::OperatorInTransition { kind, .. } = &mut error
	{
		*kind = automaton_kind;
	}

	error
}

fn new_bdds() -> Box<Bdds> {
	Box::default()
}
