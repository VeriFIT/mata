use std::collections::HashSet;

use super::*;

const A: Symbol = b'a' as Symbol;
const B: Symbol = b'b' as Symbol;
const C: Symbol = b'c' as Symbol;
const D: Symbol = b'd' as Symbol;
const X: Symbol = b'x' as Symbol;
const Y: Symbol = b'y' as Symbol;
const Z: Symbol = b'z' as Symbol;

/// A two-tape transducer of `num_states` level-0 states.
fn nft(num_states: usize, initial: &[State], final_: &[State]) -> Nft {
	let mut nft = Nft::with_states(num_states, 2);
	for &state in initial {
		nft.aut.initial.insert(state);
	}
	for &state in final_ {
		nft.aut.final_.insert(state);
	}
	nft
}

fn word(nft: &mut Nft, source: State, symbols: &[Symbol], target: State) {
	nft.insert_word(source, symbols, target)
		.expect("level-0 ends");
}

/// Whether a two-tape transducer without jumps relates `input` to `output`.
fn relates(nft: &Nft, input: &[Symbol], output: &[Symbol]) -> bool {
	let advance = |word: &[Symbol], at: usize, symbol: Symbol| {
		if symbol == EPSILON {
			Some(at)
		} else {
			(word.get(at) == Some(&symbol)).then_some(at + 1)
		}
	};
	let mut seen = HashSet::new();
	let mut work: Vec<(State, usize, usize)> = nft.aut.initial.iter().map(|q| (q, 0, 0)).collect();
	while let Some(config @ (state, i, j)) = work.pop() {
		if !seen.insert(config) {
			continue;
		}
		if nft.aut.final_.contains(state) && i == input.len() && j == output.len() {
			return true;
		}
		for edge in nft.aut.delta.state_post(state).iter() {
			let Some(i) = advance(input, i, edge.symbol) else {
				continue;
			};
			for &mid in &edge.targets {
				assert_eq!(nft.levels.get(mid), 1, "no jumps");
				for out in nft.aut.delta.state_post(mid).iter() {
					if let Some(j) = advance(output, j, out.symbol) {
						work.extend(out.targets.iter().map(|&target| (target, i, j)));
					}
				}
			}
		}
	}
	false
}

/// Whether a one-tape transducer accepts `output`.
fn accepts(image: &Nft, output: &[Symbol]) -> bool {
	assert_eq!(image.levels.num_levels, 1);
	let mut seen = HashSet::new();
	let mut work: Vec<(State, usize)> = image.aut.initial.iter().map(|q| (q, 0)).collect();
	while let Some(config @ (state, at)) = work.pop() {
		if !seen.insert(config) {
			continue;
		}
		if image.aut.final_.contains(state) && at == output.len() {
			return true;
		}
		for edge in image.aut.delta.state_post(state).iter() {
			let next = if edge.symbol == EPSILON {
				at
			} else if output.get(at) == Some(&edge.symbol) {
				at + 1
			} else {
				continue;
			};
			work.extend(edge.targets.iter().map(|&target| (target, next)));
		}
	}
	false
}

fn is_trimmed(nft: &Nft) -> bool {
	nft.aut.get_useful_states().iter().all(|&useful| useful)
}

/// Every word over {0, 1} of length at most 3.
fn short_words() -> Vec<Vec<Symbol>> {
	let mut words = vec![Vec::new()];
	let mut begin = 0;
	while words.len() < 15 {
		let end = words.len();
		for index in begin..end {
			for symbol in [0, 1] {
				let mut next = words[index].clone();
				next.push(symbol);
				words.push(next);
			}
		}
		begin = end;
	}
	words
}

/// A deterministic pseudo-random generator (`SplitMix64`).
struct Rng(u64);

impl Rng {
	fn draw(&mut self, bound: usize) -> usize {
		self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
		let mut z = self.0;
		z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
		z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
		((z ^ (z >> 31)) % bound as u64) as usize
	}
}

/// A random operand over {0, 1}: every level-0 state reads 0, 1 or EPSILON into a level-1 state, which
/// writes 0, 1 or EPSILON; some have two initial states.
fn random_operand(rng: &mut Rng, num_states: usize) -> Nft {
	let mut nft = Nft::new(2);
	let inputs: Vec<State> = (0..num_states)
		.map(|_| nft.add_state_with_level(0))
		.collect();
	let outputs: Vec<State> = (0..num_states)
		.map(|_| nft.add_state_with_level(1))
		.collect();
	nft.aut.initial.insert(inputs[rng.draw(num_states)]);
	if rng.draw(4) == 0 {
		nft.aut.initial.insert(inputs[rng.draw(num_states)]);
	}
	for &state in &inputs {
		if rng.draw(3) == 0 {
			nft.aut.final_.insert(state);
		}
	}
	for (sources, targets) in [(&inputs, &outputs), (&outputs, &inputs)] {
		for &source in sources {
			for symbol in [0, 1, EPSILON] {
				for _ in 0..rng.draw(if symbol == EPSILON { 2 } else { 3 }) {
					nft.aut
						.delta
						.add(source, symbol, targets[rng.draw(num_states)]);
				}
			}
		}
	}
	nft
}

fn random_chain(seed: u64) -> Vec<Nft> {
	let mut rng = Rng(seed);
	(0..=seed % 4)
		.map(|_| {
			let size = 1 + rng.draw(3);
			random_operand(&mut rng, size)
		})
		.collect()
}

#[test]
fn independent_epsilon_moves_keep_the_tape_order() {
	let mut chain = vec![nft(2, &[0], &[1]), nft(2, &[0], &[1]), nft(2, &[0], &[1])];
	word(
		&mut chain[0],
		0,
		&[A, EPSILON, B, X, EPSILON, Y, C, EPSILON],
		1,
	);
	word(
		&mut chain[1],
		0,
		&[EPSILON, 1, X, 2, Y, EPSILON, EPSILON, 3],
		1,
	);
	word(
		&mut chain[2],
		0,
		&[1, Z, EPSILON, Y, 2, EPSILON, 3, X, EPSILON, D],
		1,
	);
	let composed = compose_chain(&chain).unwrap();
	assert!(relates(&composed, &[A, B, C], &[Z, Y, X, D]));
	assert!(!relates(&composed, &[A, B, C], &[Y, Z, X, D]));
	let image = apply_chain(&chain, &[A, B, C]).unwrap();
	assert!(accepts(&image, &[Z, Y, X, D]));
	assert!(!accepts(&image, &[Z, Y, X]));
	assert!(apply_chain(&chain, &[A, B]).unwrap().aut.is_lang_empty());
	assert!(
		apply_chain(&chain, &[A, B, C, D])
			.unwrap()
			.aut
			.is_lang_empty()
	);
	assert!(!is_compose_chain_lang_empty(&chain).unwrap());
}

#[test]
fn minimization_modes_preserve_a_chain_with_redundant_epsilon_paths() {
	let mut lhs = nft(3, &[0], &[1, 2]);
	word(&mut lhs, 0, &[EPSILON, X], 1);
	word(&mut lhs, 0, &[EPSILON, X], 2);
	let mut mid = nft(2, &[0], &[1]);
	word(&mut mid, 0, &[X, Y], 1);
	let mut rhs = nft(2, &[0], &[1]);
	word(&mut rhs, 0, &[Y, Z], 1);
	let chain = [lhs, mid, rhs];
	let plain = compose_chain(&chain).unwrap();
	for mode in [ChainMinimization::Auto, ChainMinimization::Always] {
		let composed = compose_chain_with_minimization(&chain, mode).unwrap();
		assert!(relates(&composed, &[], &[Z]));
		assert!(!relates(&composed, &[X], &[Z]));
		assert!(!relates(&composed, &[], &[Y]));
		// Auto composes deterministic operands without minimizing them unless their product outgrows them.
		if mode == ChainMinimization::Always {
			assert!(composed.num_states() < plain.num_states());
		}
		let single = compose_chain_with_minimization(&chain[..1], mode).unwrap();
		assert!(relates(&single, &[], &[X]));
		assert!(!relates(&single, &[], &[Y]));
	}
}

#[test]
fn auto_minimizes_operands_whose_product_outgrows_them() {
	// Copies of the identity on {a, b}* composed with the identity on the words of length divisible by n: the copies
	// multiply the product, which then outgrows the operands, so automatic minimization has to step in.
	const N: usize = 20;
	let all: Vec<State> = (0..N as State).collect();
	let mut copies = nft(N, &all, &all);
	let mut counter = nft(N, &[0], &[0]);
	for index in 0..N as State {
		for symbol in [A, B] {
			word(&mut copies, index, &[symbol, symbol], index);
			word(
				&mut counter,
				index,
				&[symbol, symbol],
				(index + 1) % N as State,
			);
		}
	}
	let chain = [copies, counter];
	let composed = compose_chain_with_minimization(&chain, ChainMinimization::Auto).unwrap();
	// The relation alone cannot tell whether Auto minimized: without it the result keeps a counter per copy.
	let unminimized = compose_chain_with_minimization(&chain, ChainMinimization::None).unwrap();
	assert!(composed.num_states() < unminimized.num_states());
	assert!(relates(&composed, &[], &[]));
	let word_n = vec![A; N];
	assert!(relates(&composed, &word_n, &word_n));
	let mut mixed = vec![B; 2 * N];
	mixed[N] = A;
	assert!(relates(&composed, &mixed, &mixed));
	assert!(!relates(&composed, &[A; N - 1], &[A; N - 1]));
	assert!(!relates(&composed, &[B; N + 1], &[B; N + 1]));
	assert!(!relates(&composed, &word_n, &mixed));
}

#[test]
fn bounded_minimization_rejects_an_incomplete_dfa() {
	let mut operand = nft(3, &[0], &[1, 2]);
	word(&mut operand, 0, &[A, B], 1);
	word(&mut operand, 0, &[A, B], 2);
	assert!(minimize_within(&operand, 2).is_err());
	let shrunk = minimize_within(&operand, 3).unwrap().unwrap();
	assert!(relates(&shrunk, &[A], &[B]));
	assert!(!relates(&shrunk, &[A], &[]));
}

#[test]
fn epsilon_arcs_retain_a_move_after_a_final_epsilon_cycle() {
	let mut chain = vec![nft(1, &[0], &[0]), nft(1, &[0], &[0])];
	word(&mut chain[0], 0, &[EPSILON, B], 0);
	word(&mut chain[1], 0, &[B, X], 0);
	word(&mut chain[1], 0, &[EPSILON, Y], 0);
	let composed = compose_chain(&chain).unwrap();
	for output in [&[X][..], &[Y], &[X, Y], &[Y, X], &[Y, Y, X]] {
		assert!(relates(&composed, &[], output), "{output:?}");
	}
	assert!(!relates(&composed, &[A], &[X]));
	let image = apply_chain(&chain, &[EPSILON, EPSILON]).unwrap();
	assert!(accepts(&image, &[Y, X, Y]));
}

#[test]
fn apply_chain_skips_epsilon_word_elements() {
	let mut chain = vec![nft(1, &[0], &[0]), nft(1, &[0], &[0])];
	word(&mut chain[0], 0, &[A, EPSILON], 0);
	word(&mut chain[1], 0, &[EPSILON, X], 0);
	let image = apply_chain(&chain, &[EPSILON, A, EPSILON, EPSILON]).unwrap();
	assert!(accepts(&image, &[X]));
	assert!(accepts(&image, &[X, X]));
	assert!(!accepts(&image, &[Y]));
}

#[test]
fn apply_chain_keeps_the_word() {
	let mut chain = vec![nft(1, &[0], &[0]), nft(1, &[0], &[0])];
	word(&mut chain[0], 0, &[A, B], 0);
	word(&mut chain[0], 0, &[C, D], 0);
	word(&mut chain[1], 0, &[B, X], 0);
	word(&mut chain[1], 0, &[B, Y], 0);
	word(&mut chain[1], 0, &[D, Z], 0);
	let image = apply_chain(&chain, &[C]).unwrap();
	assert!(accepts(&image, &[Z]));
	assert!(!accepts(&image, &[X]));
	assert!(!accepts(&image, &[Y]));
	assert!(is_trimmed(&image));
}

#[test]
fn every_shared_tape_must_match() {
	let mut chain = vec![nft(2, &[0], &[1]), nft(2, &[0], &[1]), nft(2, &[0], &[1])];
	word(&mut chain[0], 0, &[A, B], 1);
	word(&mut chain[1], 0, &[B, C], 1);
	word(&mut chain[2], 0, &[B, D], 1);
	let composed = compose_chain(&chain).unwrap();
	assert_eq!(composed.levels.num_levels, 2);
	assert!(composed.aut.is_lang_empty());
	assert!(is_trimmed(&composed));
	let image = apply_chain(&chain, &[A]).unwrap();
	assert_eq!(image.levels.num_levels, 1);
	assert!(image.aut.is_lang_empty());
	assert!(is_compose_chain_lang_empty(&chain).unwrap());
}

#[test]
fn one_operand_is_trimmed_without_losing_alternatives() {
	let mut chain = vec![nft(5, &[0, 1], &[2, 3])];
	word(&mut chain[0], 0, &[EPSILON, X], 2);
	word(&mut chain[0], 1, &[EPSILON, Y], 3);
	word(&mut chain[0], 1, &[EPSILON, Z], 4);
	let composed = compose_chain(&chain).unwrap();
	assert!(is_trimmed(&composed));
	assert!(relates(&composed, &[], &[X]));
	assert!(relates(&composed, &[], &[Y]));
	assert!(!relates(&composed, &[], &[Z]));
	let image = apply_chain(&chain, &[]).unwrap();
	assert!(is_trimmed(&image));
	assert!(accepts(&image, &[X]) && accepts(&image, &[Y]) && !accepts(&image, &[Z]));
	assert!(apply_chain(&chain, &[A]).unwrap().aut.is_lang_empty());
	assert!(!is_compose_chain_lang_empty(&chain).unwrap());
	assert!(!is_compose_chain_lang_empty(&[nft(1, &[0], &[0])]).unwrap());
	assert!(is_compose_chain_lang_empty(&[nft(1, &[0], &[])]).unwrap());
}

#[test]
fn empty_chains_are_rejected() {
	assert_eq!(compose_chain(&[]).unwrap_err(), ChainError::Empty);
	assert_eq!(apply_chain(&[], &[]).unwrap_err(), ChainError::Empty);
	assert_eq!(
		is_compose_chain_lang_empty(&[]).unwrap_err(),
		ChainError::Empty
	);
}

#[test]
fn invalid_operands_and_dont_care_are_rejected() {
	type Expected = fn(&ChainError) -> bool;
	let base = vec![nft(1, &[0], &[0]), nft(2, &[0], &[1])];
	let mut cases: Vec<(Nft, Expected)> = Vec::new();
	cases.push((Nft::new(1), |e| *e == ChainError::NotTwoTapes));
	cases.push((Nft::new(3), |e| *e == ChainError::NotTwoTapes));
	let mut input = base[1].clone();
	word(&mut input, 0, &[DONT_CARE, A], 1);
	cases.push((input, |e| *e == ChainError::DontCare));
	let mut output = base[1].clone();
	word(&mut output, 0, &[A, DONT_CARE], 1);
	cases.push((output, |e| *e == ChainError::DontCare));
	let mut initial = base[1].clone();
	initial.levels.levels[0] = 1;
	cases.push((initial, |e| matches!(e, ChainError::InvalidLevels(_))));
	let mut final_ = base[1].clone();
	final_.levels.levels[1] = 1;
	cases.push((final_, |e| matches!(e, ChainError::InvalidLevels(_))));
	for (invalid, expected) in cases {
		let chain = vec![base[0].clone(), invalid];
		assert!(expected(&compose_chain(&chain).unwrap_err()));
		assert!(expected(&apply_chain(&chain, &[]).unwrap_err()));
		assert!(expected(&is_compose_chain_lang_empty(&chain).unwrap_err()));
	}
	assert_eq!(
		apply_chain(&base, &[DONT_CARE]).unwrap_err(),
		ChainError::DontCareInWord
	);
}

#[test]
fn jumps_are_read_as_repeated_symbols() {
	let mut chain = vec![nft(2, &[0], &[1]), nft(2, &[0], &[1])];
	chain[0].aut.delta.add(0, A, 1);
	chain[1].aut.delta.add(0, EPSILON, 0);
	word(&mut chain[1], 0, &[A, B], 1);
	let composed = compose_chain(&chain).unwrap();
	assert!(relates(&composed, &[A], &[B]));
	assert!(!relates(&composed, &[A], &[]));
	assert!(!relates(&composed, &[], &[B]));
	assert!(!is_compose_chain_lang_empty(&chain).unwrap());
	assert!(accepts(&apply_chain(&chain, &[A]).unwrap(), &[B]));
	chain[1] = nft(2, &[0], &[1]);
	chain[1].aut.delta.add(0, B, 1);
	assert!(is_compose_chain_lang_empty(&chain).unwrap());
	assert!(compose_chain(&chain).unwrap().aut.is_lang_empty());
}

#[test]
fn lazy_emptiness_falls_back_on_a_move_branching_in_every_operand() {
	// Every operand reads 'a' to a final x or to a y, from which only a symbol of its own leads on: the search
	// tries y first everywhere, so one move branches into 2^33 tuples; the bounded search hands it to the fold.
	let chain: Vec<Nft> = (0..33)
		.map(|index| {
			let mut nft = nft(4, &[0], &[2, 3]);
			word(&mut nft, 0, &[A, A], 1);
			word(&mut nft, 0, &[A, A], 2);
			word(&mut nft, 1, &[1_000 + index, 1_000 + index], 3);
			nft
		})
		.collect();
	let pointers: Vec<&Nft> = chain.iter().collect();
	let mut lazy = LazyEmptiness::new(&pointers, SearchBudget::WHOLE_CHAIN);
	assert!(lazy.visit_initial(0).is_ok());
	let number = lazy.work.pop().expect("the initial tuple");
	assert!(lazy.expand(number).is_err());
	assert!(!is_compose_chain_lang_empty(&chain).unwrap());
}

#[test]
fn lazy_emptiness_explores_all_initial_tuples() {
	let mut first = nft(3, &[0, 1], &[2]);
	let mut second = nft(2, &[0, 1], &[0, 1]);
	word(&mut first, 0, &[A, B], 2);
	word(&mut first, 1, &[C, D], 2);
	word(&mut second, 0, &[A, X], 0);
	word(&mut second, 1, &[D, Y], 1);
	assert!(!is_compose_chain_lang_empty(&[first.clone(), second.clone()]).unwrap());
	let empty_first = nft(3, &[0, 1], &[2]);
	let empty_second = nft(2, &[0, 1], &[0, 1]);
	assert!(is_compose_chain_lang_empty(&[empty_first, empty_second]).unwrap());
}

#[test]
fn emptiness_decides_chains_with_more_tuples_than_the_first_search_visits() {
	// The identity on the words a^n with n % period == remainder.
	let cycle = |period: usize, remainder: State| {
		let mut cycle = nft(period, &[0], &[remainder]);
		for state in 0..period {
			word(
				&mut cycle,
				state as State,
				&[A, A],
				((state + 1) % period) as State,
			);
		}
		cycle
	};
	let identity = cycle(1, 0);
	// The composition of two cycles visits the least common multiple of their periods, over 20,000 tuples.
	let (even, odd) = (cycle(202, 0), cycle(204, 1));
	let long_cycle = cycle(12_000, 11_999);
	let mut no_final_reached = long_cycle.clone();
	no_final_reached.aut.final_.clear();
	let unreachable = no_final_reached.add_state();
	no_final_reached.aut.final_.insert(unreachable);

	let check = |chain: &[&Nft], empty: bool| {
		let chain: Vec<Nft> = chain.iter().map(|&nft| nft.clone()).collect();
		assert_eq!(is_compose_chain_lang_empty(&chain).unwrap(), empty);
		assert_eq!(is_folded_chain_empty(&chain).unwrap(), empty);
		assert_eq!(compose_chain(&chain).unwrap().aut.is_lang_empty(), empty);
	};
	check(&[&even, &odd], true);
	check(&[&identity, &even, &odd], true);
	check(&[&even, &odd, &identity], true);
	check(&[&even, &identity, &odd], true);
	check(&[&identity, &no_final_reached], true);
	check(&[&long_cycle], false);
	check(&[&long_cycle, &identity], false);
	check(&[&identity, &long_cycle], false);
	check(&[&identity, &identity, &long_cycle], false);
	let (odd_period, odd_sibling) = (cycle(201, 200), cycle(203, 202));
	check(&[&odd_period, &odd_sibling], false);
	check(&[&odd_period, &identity, &odd_sibling], false);

	// Two nondeterministic operands are minimized before the last search.
	let from_two_states = |period: usize, remainder: State| {
		let mut operand = cycle(period, remainder);
		operand.aut.initial.insert(2);
		operand
	};
	check(&[&from_two_states(202, 0), &from_two_states(204, 1)], true);
	check(&[&from_two_states(202, 0), &from_two_states(204, 2)], false);
}

#[test]
fn emptiness_lets_an_operand_move_alone_before_its_left_side() {
	// Reads any word over A and B, and writes any word over them of the same length.
	let mut any = nft(1, &[0], &[0]);
	for input in [A, B] {
		for output in [A, B] {
			word(&mut any, 0, &[input, output], 0);
		}
	}
	// Writes `count` symbols `written` without reading, then reads `read` without writing.
	let delayed = |count: State, written: Symbol, read: Symbol| {
		let mut operand = nft(count as usize + 2, &[0], &[count + 1]);
		for state in 0..count {
			word(&mut operand, state, &[EPSILON, written], state + 1);
		}
		word(&mut operand, count, &[read, EPSILON], count + 1);
		operand
	};
	let check = |chain: &[Nft], empty: bool| {
		assert_eq!(is_compose_chain_lang_empty(chain).unwrap(), empty);
	};
	// A chain that the first search decides, and more tuples than it visits.
	for count in [3, 12_000] {
		check(&[any.clone(), delayed(count, A, C)], true);
		check(&[any.clone(), delayed(count, C, A), any.clone()], true);
		check(&[any.clone(), delayed(count, A, C), any.clone()], true);
		check(&[any.clone(), delayed(1, A, A), delayed(count, A, C)], true);
		check(&[any.clone(), delayed(count, A, B)], false);
		check(&[any.clone(), any.clone(), delayed(count, A, B)], false);
		// The middle operand has to write what the last one reads: both have to move alone first.
		check(
			&[any.clone(), delayed(1, A, B), delayed(count, X, A)],
			false,
		);
	}
}

#[test]
fn emptiness_ignores_useless_states_in_short_and_long_searches() {
	// The identity on the words a^n with n % period == remainder, after `unused` states without moves. Each state
	// also leads to a dead end by the same symbol, and an unreachable state to the final one.
	let cycle = |unused: State, period: State, remainder: State| {
		let (dead, first) = (unused, unused + 1);
		let unreachable = first + period;
		let mut cycle = nft(unreachable as usize + 1, &[first], &[first + remainder]);
		for state in 0..period {
			word(&mut cycle, first + state, &[A, A], dead);
			word(
				&mut cycle,
				first + state,
				&[A, A],
				first + (state + 1) % period,
			);
		}
		word(&mut cycle, unreachable, &[C, C], first + remainder);
		cycle
	};
	for unused in [0, 1_000] {
		for period in [4, 50] {
			let even = cycle(unused, period, 0);
			let odd = cycle(unused, period + 2, 1);
			let coprime = cycle(unused, period + 1, 1);
			let check = |chain: &[&Nft], empty: bool| {
				let chain: Vec<Nft> = chain.iter().map(|&nft| nft.clone()).collect();
				assert_eq!(is_compose_chain_lang_empty(&chain).unwrap(), empty);
			};
			check(&[&even, &odd], true);
			check(&[&even, &coprime, &odd], true);
			check(&[&even, &coprime], false);
			check(&[&coprime, &even], false);
		}
	}
}

#[test]
fn emptiness_does_not_count_useless_tuples_of_large_operands() {
	// So many states that the search finds more tuples than its budget before it looks for useless states.
	let (unused, dead_ends): (State, State) = (200_000, 12_000);
	let initial = unused + dead_ends;
	let (middle, last) = (initial + 1, initial + 2);
	let mut first = nft(last as usize + 1, &[initial], &[]);
	for dead_end in unused..initial {
		word(&mut first, initial, &[A, A], dead_end);
	}
	let mut second = nft(1, &[0], &[0]);
	word(&mut second, 0, &[A, A], 0);
	// The first search answers, without the fallback.
	let check = |first: &Nft, second: &Nft, empty: bool| {
		for chain in [&[first, second][..], &[second, first, second]] {
			let answer = LazyEmptiness::new(chain, SearchBudget::WHOLE_CHAIN).decide();
			assert_eq!(answer.expect("within the budget"), empty);
		}
	};
	check(&first, &second, true);
	// The only way to the final state starts after the dead ends.
	word(&mut first, initial, &[A, A], middle);
	word(&mut first, middle, &[A, B], last);
	first.aut.final_.insert(last);
	check(&first, &second, true);
	word(&mut second, 0, &[B, B], 0);
	check(&first, &second, false);
}

#[test]
fn a_failed_operand_minimization_lowers_the_budget_of_the_next_operands_only() {
	// The words whose n-th symbol from the end is A: 2^n macrostates.
	let nth_from_end = |n: usize| {
		let mut operand = nft(n + 1, &[0], &[n as State]);
		word(&mut operand, 0, &[A, A], 0);
		word(&mut operand, 0, &[B, B], 0);
		word(&mut operand, 0, &[A, A], 1);
		for state in 1..n as State {
			word(&mut operand, state, &[A, A], state + 1);
			word(&mut operand, state, &[B, B], state + 1);
		}
		operand
	};
	let hard = nth_from_end(10);
	let shrinks = |shrinker: &mut Shrinker, nft: &Nft, operand: bool| {
		let shrunk = shrinker
			.shrink(nft, ChainMinimization::Auto, operand)
			.unwrap();
		matches!(shrunk, Cow::Owned(_))
	};
	let mut shrinker = Shrinker::default();
	assert!(!shrinks(&mut shrinker, &hard, false));
	assert!(!shrinker.operand_budget_failed, "an intermediate");
	assert!(!shrinks(&mut shrinker, &hard, true));
	assert!(shrinker.operand_budget_failed);

	// Copies of one self-loop still shrink within their own number of states.
	let mut copies = nft(20, &[0], &(0..20).collect::<Vec<State>>());
	for target in 0..20 {
		word(&mut copies, 0, &[A, A], target);
		if target != 0 {
			word(&mut copies, target, &[A, A], target);
		}
	}
	assert!(shrinks(&mut shrinker, &copies, true));
}

#[test]
fn random_chains_agree_between_composition_application_and_emptiness() {
	let words = short_words();
	let (mut empty, mut nonempty, mut untrimmed) = (0, 0, 0);
	for seed in 0..150 {
		let chain = random_chain(seed);
		let composed = compose_chain(&chain).unwrap();
		assert!(is_trimmed(&composed), "seed {seed}");
		let is_empty = is_compose_chain_lang_empty(&chain).unwrap();
		assert_eq!(is_empty, composed.aut.is_lang_empty(), "seed {seed}");
		// Chains this small end before the search looks for useless states, so let it look for them earlier.
		let pointers: Vec<&Nft> = chain.iter().collect();
		for step_limit in 0..6 {
			let mut search = LazyEmptiness::new(&pointers, SearchBudget::UNLIMITED);
			search.step_limit = step_limit;
			assert_eq!(
				search.decide().unwrap(),
				is_empty,
				"seed {seed} {step_limit}"
			);
		}
		for tuples in 0..6 {
			let budget = SearchBudget {
				tuples,
				..SearchBudget::UNLIMITED
			};
			if let Ok(answer) = LazyEmptiness::new(&pointers, budget).decide() {
				assert_eq!(answer, is_empty, "seed {seed} {tuples}");
			}
		}
		untrimmed += usize::from(!chain.iter().all(is_trimmed));
		if is_empty {
			empty += 1;
		} else {
			nonempty += 1;
		}
		for input in &words {
			let image = apply_chain(&chain, input).unwrap();
			for output in &words {
				assert_eq!(
					accepts(&image, output),
					relates(&composed, input, output),
					"seed {seed} {input:?} {output:?}"
				);
			}
		}
	}
	assert!(empty > 20 && nonempty > 20, "{empty} {nonempty}");
	assert!(untrimmed > 20, "{untrimmed}");
}
