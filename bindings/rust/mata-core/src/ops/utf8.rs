//! UTF-8 decoding of byte automata (libmata's `Nfa::decode_utf8`).

use crate::{Delta, Nfa, SmallStateSet, State, StatePost, Symbol, SymbolPost};

fn push_states(states: &[State], used: &mut [bool], worklist: &mut Vec<State>) {
	for &state in states {
		if used[state as usize] {
			continue;
		}
		used[state as usize] = true;
		worklist.push(state);
	}
}

fn add_post(post: &mut StatePost, symbol: Symbol, targets: &SmallStateSet, nondet: bool) {
	if nondet {
		let existing = post.find_or_insert(symbol);
		for &target in targets {
			existing.targets.insert(target);
		}
	} else {
		post.0.push(SymbolPost {
			symbol,
			targets: targets.clone(),
		});
	}
}

impl Nfa {
	/// Decodes transitions from UTF-8 bytes to Unicode code points, removing unreachable transitions
	/// (libmata's `Nfa::decode_utf8`). As in libmata, overlong encodings and code points above U+10FFFF
	/// are discarded; the input is expected to have continuation bytes in their respective positions.
	#[must_use]
	pub fn decode_utf8(&self) -> Self {
		let num_states = self.num_states();
		let mut result = Nfa {
			delta: Delta::with_states(num_states),
			initial: self.initial.clone(),
			final_: self.final_.clone(),
		};
		let mut used = vec![false; num_states];
		let mut worklist = Vec::new();
		push_states(self.initial.as_slice(), &mut used, &mut worklist);

		while let Some(q1) = worklist.pop() {
			let q1_post = result.delta.mutable_state_post(q1);
			for sp1 in self.delta.state_post(q1).iter() {
				let s1 = sp1.symbol;
				if s1 & 0x80 == 0 {
					q1_post.0.push(SymbolPost {
						symbol: s1,
						targets: sp1.targets.clone(),
					});
					push_states(sp1.targets.as_slice(), &mut used, &mut worklist);
					continue;
				}

				let nondet1 = sp1.targets.len() > 1;
				for &q2 in &sp1.targets {
					for sp2 in self.delta.state_post(q2).iter() {
						let s2 = sp2.symbol;
						if s1 & 0xe0 == 0xc0 {
							debug_assert_eq!(s2 & 0xc0, 0x80);
							let symbol = ((s1 & 0x1f) << 6) | (s2 & 0x3f);
							if symbol < 0x80 {
								continue;
							}
							debug_assert!(symbol <= 0x7ff);
							add_post(q1_post, symbol, &sp2.targets, nondet1);
							push_states(sp2.targets.as_slice(), &mut used, &mut worklist);
							continue;
						}

						let nondet2 = nondet1 || sp2.targets.len() > 1;
						for &q3 in &sp2.targets {
							for sp3 in self.delta.state_post(q3).iter() {
								let s3 = sp3.symbol;
								if s1 & 0xf0 == 0xe0 {
									debug_assert_eq!(s3 & 0xc0, 0x80);
									let symbol =
										((s1 & 0x0f) << 12) | ((s2 & 0x3f) << 6) | (s3 & 0x3f);
									if symbol < 0x800 {
										continue;
									}
									debug_assert!(symbol <= 0xffff);
									add_post(q1_post, symbol, &sp3.targets, nondet2);
									push_states(sp3.targets.as_slice(), &mut used, &mut worklist);
									continue;
								}

								let nondet3 = nondet2 || sp3.targets.len() > 1;
								for &q4 in &sp3.targets {
									for sp4 in self.delta.state_post(q4).iter() {
										let s4 = sp4.symbol;
										debug_assert_eq!(s1 & 0xf8, 0xf0);
										debug_assert_eq!(s4 & 0xc0, 0x80);
										let symbol = ((s1 & 0x07) << 18)
											| ((s2 & 0x3f) << 12)
											| ((s3 & 0x3f) << 6)
											| (s4 & 0x3f);
										if !(0x1_0000..=0x10_ffff).contains(&symbol) {
											continue;
										}
										add_post(q1_post, symbol, &sp4.targets, nondet3);
										push_states(
											sp4.targets.as_slice(),
											&mut used,
											&mut worklist,
										);
									}
								}
							}
						}
					}
				}
			}
		}
		result
	}
}

#[cfg(test)]
mod tests {
	use crate::{EPSILON, Nfa};

	#[test]
	fn ascii_and_empty_automata() {
		let empty = Nfa::new();
		assert!(empty.decode_utf8().delta.is_empty());

		let aut = Nfa::from_word(&[0x00, u32::from(b'a'), 0x7f]);
		let decoded = aut.decode_utf8();
		assert_eq!(decoded.delta, aut.delta);
		assert!(decoded.is_in_lang(&[0x00, u32::from(b'a'), 0x7f], false));
		assert!(!decoded.is_in_lang(&[u32::from(b'a')], false));
	}

	#[test]
	fn multibyte_boundaries_and_mixed_word() {
		let encoded = [
			0xc2, 0x80, // U+0080.
			0xdf, 0xbf, // U+07FF.
			0xe0, 0xa0, 0x80, // U+0800.
			0xef, 0xbf, 0xbf, // U+FFFF.
			0xf0, 0x90, 0x80, 0x80, // U+10000.
			0xf4, 0x8f, 0xbf, 0xbf, // U+10FFFF.
		];
		let expected = [0x80, 0x7ff, 0x800, 0xffff, 0x1_0000, 0x10_ffff];
		let decoded = Nfa::from_word(&encoded).decode_utf8();
		assert_eq!(decoded.delta.num_transitions(), expected.len());
		for (source, target, symbol) in [
			(0, 2, 0x80),
			(2, 4, 0x7ff),
			(4, 7, 0x800),
			(7, 10, 0xffff),
			(10, 14, 0x1_0000),
			(14, 18, 0x10_ffff),
		] {
			assert!(decoded.delta.contains(source, symbol, target));
		}
		assert!(decoded.is_in_lang(&expected, false));
		assert!(!decoded.is_in_lang(&encoded, false));

		let mixed = Nfa::from_word(&[0x01, 0xc2, 0x90, 0xe0, 0xa2, 0xac, 0xf0, 0x90, 0x83, 0x8c]);
		assert!(
			mixed
				.decode_utf8()
				.is_in_lang(&[0x01, 0x90, 0x8ac, 0x1_00cc], false)
		);
	}

	#[test]
	fn nondeterministic_paths_merge_decoded_targets() {
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.add_transition(0, 0xc8, 1);
		aut.add_transition(0, 0xc8, 2);
		aut.add_transition(1, 0x80, 3);
		aut.add_transition(2, 0x80, 4);
		aut.add_transition(3, u32::from(b'a'), 5);
		aut.add_transition(4, u32::from(b'b'), 5);
		aut.final_.insert(5);

		let decoded = aut.decode_utf8();
		assert_eq!(decoded.delta.num_transitions(), 4);
		assert!(decoded.delta.contains(0, 0x200, 3));
		assert!(decoded.delta.contains(0, 0x200, 4));
		assert!(decoded.is_in_lang(&[0x200, u32::from(b'a')], false));
		assert!(decoded.is_in_lang(&[0x200, u32::from(b'b')], false));
	}

	#[test]
	fn invalid_and_reserved_encodings_are_discarded() {
		for encoded in [
			&[0x80][..],
			&[0xc0, 0x80][..],             // Overlong U+0000.
			&[0xc1, 0xbf][..],             // Overlong U+007F.
			&[0xe0, 0x80, 0x80][..],       // Overlong U+0000.
			&[0xf0, 0x80, 0x80, 0x80][..], // Overlong U+0000.
			&[0xf4, 0x90, 0x80, 0x80][..], // Above U+10FFFF.
			&[0xf5, 0x80, 0x80, 0x80][..], // Reserved lead byte and above U+10FFFF.
			&[EPSILON][..],
		] {
			let decoded = Nfa::from_word(encoded).decode_utf8();
			assert!(decoded.delta.is_empty(), "encoding {encoded:x?}");
			assert!(!decoded.is_in_lang(&[0], false));
		}
	}

	#[test]
	fn unreachable_transitions_are_removed() {
		let mut aut = Nfa::from_word(&[0xc2, 0x80]);
		aut.add_transition(4, u32::from(b'x'), 5);
		let decoded = aut.decode_utf8();
		assert!(!decoded.delta.contains(4, u32::from(b'x'), 5));
		assert!(decoded.is_in_lang(&[0x80], false));
	}
}
