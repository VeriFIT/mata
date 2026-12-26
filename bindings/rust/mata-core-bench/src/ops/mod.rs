//! The measured operations: one module per `mata_core::ops` module, each with its glue in `cpp/ops/`.

use mata_core::{JumpMode, Nfa, Nft};

use crate::cpp::{CppNfa, CppNft, CppText};

mod abstraction;
mod builder;
mod composite;
mod determinize;
mod four_russians;
mod graph;
mod inclusion;
mod lang_difference;
mod minimize;
mod misc;
mod nft_alphabet;
mod nft_builder;
mod nft_chain;
mod nft_compose;
mod nft_compose_fast;
mod nft_compose_general;
mod nft_composition;

pub(crate) use nft_compose_general::relations_equal;
mod nft_determinize;
mod nft_inclusion;
pub(crate) use nft_inclusion::NftAnswer;
mod nfaintv;
pub(crate) use nfaintv::NfaIntvAnswer;
mod nft_parser;
mod nft_product;
mod nft_projection;
mod nft_reduce;
mod nftintv;
pub(crate) use nft_reduce::{CppSimulation, simulation_words};
#[cfg(test)]
mod mata_parser_stages;
mod nft_structural;
mod nft_word;
mod noodlification;
mod print;
mod product;
mod quotient;
mod reduction;
mod regex;
pub(crate) mod regex_parse;
mod simulation;
mod strings;
mod structural;
mod ta;
mod utf8;
mod utils;
mod word;

/// What a libmata operation returned.
#[derive(Debug)]
pub(crate) enum CppOut {
	/// An automaton.
	Nfa(CppNfa),
	/// An NFA, absent when a construction's limit was exceeded.
	OptionalNfa(Option<CppNfa>),
	/// An automaton and its state maps encoded as words.
	NfaWithMap(CppNfa, Vec<u32>),
	/// A transducer.
	Nft(CppNft),
	/// A transducer and its state map encoded as words, or a map for the first input after an in-place operation.
	NftWithMap(Option<CppNft>, Vec<u32>),
	/// A transducer compared by relation equality rather than state numbering.
	NftRelation(CppNft, JumpMode),
	/// An exact simulation relation, packed for comparison after timing.
	Simulation(CppSimulation),
	/// A decision.
	Bool(bool),
	/// An NFT language decision and a counterexample to validate after timing.
	NftAnswer(NftAnswer),
	/// An interval-NFA language decision and a counterexample to validate after timing.
	NfaIntvAnswer(NfaIntvAnswer),
	/// A number.
	Num(u64),
	/// States, a word, or words, as a sequence compared exactly.
	Words(Vec<u32>),
	/// Text compared exactly, or the kind and the message of the exception libmata threw instead.
	Text(Result<CppText, CppText>),
	/// Words as in `Words`, with the seconds the operation proper took: the run reports them instead of
	/// the whole call, whose setup of the operation's arguments is not measured.
	TimedWords(f64, Vec<u32>),
	/// Nothing: the operation changed its first input, which is the result.
	InPlace,
}

/// What a mata-core operation returned.
#[derive(Debug)]
pub(crate) enum RustOut {
	/// An automaton.
	Nfa(Nfa),
	/// An NFA, absent when a construction's limit was exceeded.
	OptionalNfa(Option<Nfa>),
	/// An automaton and its state maps encoded as words.
	NfaWithMap(Nfa, Vec<u32>),
	/// A transducer.
	Nft(Nft),
	/// A transducer and its state map encoded as words, or a map for the first input after an in-place operation.
	NftWithMap(Option<Nft>, Vec<u32>),
	/// A transducer compared by relation equality rather than state numbering.
	NftRelation(Nft, JumpMode),
	/// An exact simulation relation, packed for comparison after timing.
	Simulation(mata_core::ops::simulation::BinaryRelation),
	/// An NFT language decision and a counterexample to validate after timing.
	NftAnswer(NftAnswer),
	/// An interval-NFA language decision and a counterexample to validate after timing.
	NfaIntvAnswer(NfaIntvAnswer),
	/// A decision.
	Bool(bool),
	/// A number.
	Num(u64),
	/// States, a word, or words, as a sequence compared exactly.
	Words(Vec<u32>),
	/// Text compared exactly, or the kind and the message of the exception libmata would throw instead.
	Text(Result<String, String>),
	/// Words as in `Words`, with the seconds the operation proper took (see `CppOut::TimedWords`).
	TimedWords(f64, Vec<u32>),
	/// Nothing: the operation changed its first input, which is the result.
	InPlace,
}

/// An operand-group preparation step, not passed to either native fixture builder.
pub(crate) const REQUIRE_EQUAL_LEVELS: &str = "require_equal_levels";

/// An operation on automata of one kind, on both sides.
#[derive(Debug)]
pub(crate) struct Spec<C: 'static, R: 'static> {
	/// The name on the command line.
	pub(crate) name: &'static str,
	/// The number of input automata: the first ones of a group; 0 for all of them.
	pub(crate) arity: usize,
	/// Whether the operation changes its first input in place (documentation: every run gets fresh copies).
	pub(crate) mutates: bool,
	/// Preparation steps, by name. `REQUIRE_EQUAL_LEVELS` checks the group; libmata applies the others
	/// to each input before both sides get it.
	pub(crate) prepare: &'static [&'static str],
	/// The libmata operation.
	pub(crate) cpp: fn(&mut [C]) -> CppOut,
	/// The mata-core operation.
	pub(crate) rust: fn(&mut [R]) -> RustOut,
}

impl<C, R> Clone for Spec<C, R> {
	fn clone(&self) -> Self {
		*self
	}
}

impl<C, R> Copy for Spec<C, R> {}

/// An NFA operation.
pub(crate) type OpSpec = Spec<CppNfa, Nfa>;
/// An NFT operation.
pub(crate) type NftSpec = Spec<CppNft, Nft>;

/// Runs a spec on a small explicit fixture and compares its canonical outputs exactly.
#[cfg(test)]
pub(crate) fn check_nft_fixture(spec: NftSpec, aut: &Nft) {
	check_nft_fixtures(spec, std::slice::from_ref(aut));
}

/// [`check_nft_fixture`] for an operation on several transducers.
#[cfg(test)]
pub(crate) fn check_nft_fixtures(spec: NftSpec, auts: &[Nft]) {
	let mut cpp: Vec<CppNft> = auts
		.iter()
		.map(|aut| CppNft::from_flat(&mata_core::flat::encode_nft(aut)).expect("valid fixture"))
		.collect();
	let mut rust = auts.to_vec();
	let cpp_out = (spec.cpp)(&mut cpp);
	let cpp_canon = crate::canon_cpp(cpp_out, &cpp, &rust);
	let rust_out = (spec.rust)(&mut rust);
	let rust_canon = crate::canon_rust(rust_out, &rust);
	assert_eq!(cpp_canon, rust_canon, "{}", spec.name);
}

/// An operation of either kind.
#[derive(Debug, Clone, Copy)]
pub(crate) enum AnySpec {
	Nfa(OpSpec),
	Nft(NftSpec),
}

impl AnySpec {
	pub(crate) fn name(&self) -> &'static str {
		match self {
			AnySpec::Nfa(spec) => spec.name,
			AnySpec::Nft(spec) => spec.name,
		}
	}

	pub(crate) fn arity(&self) -> usize {
		match self {
			AnySpec::Nfa(spec) => spec.arity,
			AnySpec::Nft(spec) => spec.arity,
		}
	}

	/// The kind of input: "nfa" or "nft".
	pub(crate) fn kind(&self) -> &'static str {
		match self {
			AnySpec::Nfa(_) => "nfa",
			AnySpec::Nft(_) => "nft",
		}
	}
}

/// Every operation.
#[must_use]
pub(crate) fn all() -> Vec<AnySpec> {
	let nfa = [
		abstraction::specs(),
		builder::specs(),
		composite::specs(),
		determinize::specs(),
		four_russians::specs(),
		graph::specs(),
		inclusion::specs(),
		lang_difference::specs(),
		minimize::specs(),
		misc::specs(),
		nfaintv::specs(),
		print::specs(),
		nft_builder::nfa_specs(),
		noodlification::specs(),
		product::specs(),
		quotient::specs(),
		reduction::specs(),
		regex::specs(),
		simulation::specs(),
		strings::specs(),
		structural::specs(),
		ta::specs(),
		utf8::specs(),
		utils::specs(),
		word::specs(),
	]
	.concat()
	.into_iter()
	.map(AnySpec::Nfa);
	let nft = [
		graph::nft_specs(),
		nft_alphabet::specs(),
		nft_builder::nft_specs(),
		nft_chain::specs(),
		nft_compose_fast::specs(),
		nft_compose_general::specs(),
		nft_compose::specs(),
		nft_composition::specs(),
		nft_determinize::specs(),
		nft_inclusion::specs(),
		nft_parser::specs(),
		nftintv::specs(),
		nft_product::specs(),
		print::nft_specs(),
		nft_projection::specs(),
		nft_reduce::specs(),
		nft_structural::specs(),
		nft_word::specs(),
		strings::nft_specs(),
		noodlification::nft_specs(),
	]
	.concat()
	.into_iter()
	.map(AnySpec::Nft);
	nfa.chain(nft).collect()
}
