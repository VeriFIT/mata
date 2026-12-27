//! Interval-NFA variants of the string word queries.

use std::collections::BTreeSet;

use crate::Symbol;
use crate::nfaintv::NfaIntv;

use super::get_word_lengths;

/// Every concrete symbol accepted directly from an initial state to a final state.
#[must_use]
pub fn get_accepted_symbols_intv(nfa: &NfaIntv) -> BTreeSet<Symbol> {
	let mut accepted = BTreeSet::new();
	for initial in &nfa.initial {
		for entry in nfa.delta.state_post(initial) {
			if !entry
				.targets
				.iter()
				.any(|&target| nfa.final_.contains(target))
			{
				continue;
			}
			for symbol in u64::from(entry.interval.lo)..=u64::from(entry.interval.hi) {
				accepted.insert(symbol as Symbol);
			}
		}
	}
	accepted
}

/// Accepted word lengths, abstracting intervals without enumerating them.
#[must_use]
pub fn get_word_lengths_intv(aut: &NfaIntv) -> BTreeSet<(i32, i32)> {
	get_word_lengths(&aut.get_one_letter_aut(Symbol::from(b'x')).to_nfa())
}

/// Whether the interval NFA accepts exactly the empty word.
#[must_use]
pub fn is_lang_eps_intv(nfa: &NfaIntv) -> bool {
	let mut trimmed = nfa.clone();
	trimmed.trim();
	!trimmed.initial.is_empty()
		&& trimmed.initial.iter().all(|initial| {
			trimmed.delta.state_post(initial).is_empty() && trimmed.final_.contains(initial)
		})
}
