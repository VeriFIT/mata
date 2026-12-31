//! The segment automata of equations.

use std::collections::BTreeSet;

use mata_core::nfa::{Direction, Epsilon, WordsOptions};
use mata_core::{Nfa, SparseSet, State, Symbol, Word};
use mata_strings::noodles::{
    DelimiterOrder, LEFT_DELIMITER, NoodleOptions, RIGHT_DELIMITER, counted_noodles,
    equation_product, left_side_product,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::{naive, nth_state};

const SEEDS: u64 = 200;
pub(crate) const LETTERS: [Symbol; 2] = [Symbol::new(0), Symbol::new(1)];
const REDUCTIONS: [&[Direction]; 4] = [
    &[],
    &[Direction::Forward],
    &[Direction::Backward],
    &[Direction::Forward, Direction::Backward],
];

/// An automaton over the letters, sometimes with two initial or final states.
fn operand(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    let num_states = rng.random_range(1..4);
    let pick = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..num_states));
    let mut nfa = Nfa::with_states(num_states);

    for states in [&mut nfa.initial, &mut nfa.finals] {
        states.insert(pick(rng));

        if rng.random_ratio(1, 4) {
            states.insert(pick(rng));
        }
    }

    for _ in 0..rng.random_range(0..6) {
        let source = pick(rng);
        nfa.delta
            .insert(source, LETTERS[rng.random_range(0..2)], pick(rng));
    }

    nfa
}

fn operands(rng: &mut Xoshiro256PlusPlus) -> Vec<Nfa> {
    (0..rng.random_range(1..4)).map(|_| operand(rng)).collect()
}

/// Whether `word`, without `other`, is a word of each of the `automata` with `delimiter` between them.
fn is_split(word: &[Symbol], automata: &[Nfa], delimiter: Symbol, other: Symbol) -> bool {
    let own = word
        .iter()
        .copied()
        .filter(|&symbol| symbol != other)
        .collect::<Vec<_>>();

    let parts = own.split(|&symbol| symbol == delimiter);

    parts.clone().count() == automata.len()
        && parts
            .zip(automata)
            .all(|(part, nfa)| naive::accepts(nfa, part, Epsilon::Symbol))
}

/// The words of a product, of which the delimiters are a part.
fn words(product: Option<&Nfa>, max_len: usize) -> BTreeSet<Word> {
    let options = WordsOptions {
        max_len,
        epsilon: Epsilon::Symbol,
        ..WordsOptions::default()
    };

    product
        .into_iter()
        .flat_map(|product| product.words_with(options))
        .collect()
}

#[test]
fn products_with_one_right_side() {
    const MAX_LEN: usize = 5;
    let candidates = naive::all_words(&[LETTERS[0], LETTERS[1], LEFT_DELIMITER], MAX_LEN);

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let left = operands(&mut rng);
        let right = operand(&mut rng);

        let expected = candidates.iter().filter(|word| {
            let letters = word.iter().filter(|&&symbol| symbol != LEFT_DELIMITER);
            let letters = letters.copied().collect::<Vec<_>>();

            naive::accepts(&right, &letters, Epsilon::Symbol)
                && is_split(word, &left, LEFT_DELIMITER, RIGHT_DELIMITER)
        });
        let expected = expected.cloned().collect::<BTreeSet<_>>();

        for reductions in REDUCTIONS {
            let product = left_side_product(&left, &right, reductions);
            assert_eq!(words(product.as_ref(), MAX_LEN), expected);
            assert!(product.is_none_or(|mut product| {
                let num_states = product.num_states();
                product.trim();
                let num_useful = product.num_states();

                0 < num_useful && (num_useful == num_states || !reductions.is_empty())
            }));
        }
    }
}

/// Puts the left delimiters first wherever delimiters are adjacent.
fn with_left_first(word: &Word) -> Word {
    let mut word = word.clone();
    let is_letter = |symbol: &Symbol| LETTERS.contains(symbol);

    for block in word.chunk_by_mut(|first, second| !is_letter(first) && !is_letter(second)) {
        block.sort_unstable_by(|first, second| second.cmp(first));
    }

    word
}

#[test]
fn products_of_both_sides() {
    const MAX_LEN: usize = 5;
    let symbols = [LETTERS[0], LETTERS[1], LEFT_DELIMITER, RIGHT_DELIMITER];
    let candidates = naive::all_words(&symbols, MAX_LEN);

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let left = operands(&mut rng);
        let right = operands(&mut rng);

        let expected = candidates.iter().filter(|word| {
            is_split(word, &left, LEFT_DELIMITER, RIGHT_DELIMITER)
                && is_split(word, &right, RIGHT_DELIMITER, LEFT_DELIMITER)
        });
        let expected = expected.cloned().collect::<BTreeSet<_>>();
        let expected_ordered = expected.iter().map(with_left_first).collect();

        for reductions in REDUCTIONS {
            let product = equation_product(&left, &right, DelimiterOrder::Any, reductions);
            assert_eq!(words(product.as_ref(), MAX_LEN), expected);

            let ordered =
                equation_product(&left, &right, DelimiterOrder::FewestNoodles, reductions);
            let ordered_words = words(ordered.as_ref(), MAX_LEN);
            assert!(ordered_words.is_subset(&expected));

            let ordered_words = ordered_words.iter().map(with_left_first);
            assert_eq!(ordered_words.collect::<BTreeSet<_>>(), expected_ordered);
        }
    }
}

pub(crate) fn all_letters() -> Nfa {
    let state = State::from(0);
    let mut nfa = Nfa::with_states(1);
    nfa.initial.insert(state);
    nfa.finals.insert(state);

    for letter in LETTERS {
        nfa.delta.insert(state, letter, state);
    }

    nfa
}

#[test]
fn reductions_merge_states() {
    let [a, b] = LETTERS;
    let mut right = Nfa::with_states(9);
    right.initial.insert(0);
    right.finals.insert(8);

    // The same words lead to the states 1 and 2. The states 4 and 5 accept the same words, and so do 6 and 7.
    for (source, symbol, target) in [
        (0, a, 1),
        (0, a, 2),
        (1, a, 3),
        (2, b, 3),
        (3, a, 4),
        (3, b, 5),
        (4, a, 6),
        (5, a, 7),
        (6, a, 8),
        (7, a, 8),
    ] {
        right.delta.insert(source, symbol, target);
    }

    let any = all_letters();

    for (reductions, num_states) in REDUCTIONS.into_iter().zip([9, 7, 8, 6]) {
        let one_side = left_side_product([&any], &right, reductions).unwrap();
        assert_eq!(one_side.num_states(), num_states);

        for order in [DelimiterOrder::Any, DelimiterOrder::FewestNoodles] {
            let product = equation_product([&any], [&right], order, reductions).unwrap();
            assert_eq!(product.num_states(), num_states);
        }
    }
}

#[test]
fn products_without_operands() {
    let any = all_letters();
    let nothing = Nfa::with_states(1);
    let order = DelimiterOrder::Any;
    let reductions = &[];

    assert!(left_side_product([], &any, reductions).is_none());
    assert!(left_side_product([&any, &nothing], &any, reductions).is_none());
    assert!(left_side_product([&any], &nothing, reductions).is_none());
    assert!(equation_product([], [&any], order, reductions).is_none());
    assert!(equation_product([&any], [], order, reductions).is_none());
    assert!(equation_product([&any], [&nothing, &any], order, reductions).is_none());
    assert!(equation_product([&any], [&any], order, reductions).is_some());
}

#[test]
fn fewest_noodles() {
    let any = all_letters();
    let mut starts_with_letter = all_letters();
    let start = starts_with_letter.add_state();
    starts_with_letter.initial = SparseSet::from([start]);
    starts_with_letter.delta.insert(start, LETTERS[0], 0);

    let count = |left: [&Nfa; 2], right: [&Nfa; 2], order| {
        let product = equation_product(left, right, order, &[Direction::Forward]).unwrap();

        counted_noodles(
            &product,
            [LEFT_DELIMITER, RIGHT_DELIMITER],
            NoodleOptions::default(),
        )
        .count()
    };

    let sides = [[&any, &any], [&any, &starts_with_letter]];

    for [left, right] in [sides, [sides[1], sides[0]]] {
        let fewest = count(left, right, DelimiterOrder::FewestNoodles);
        assert!(fewest > 0);
        assert!(fewest < count(left, right, DelimiterOrder::Any));
    }
}

#[test]
fn left_delimiter_first() {
    // Both orders of the delimiters leave the same number of noodles here.
    let any = all_letters();
    let sides = [&any, &any];
    let order = DelimiterOrder::FewestNoodles;
    let product = equation_product(sides, sides, order, &[]);
    let first_words = words(product.as_ref(), 2);
    assert!(first_words.iter().eq([&[LEFT_DELIMITER, RIGHT_DELIMITER]]));
}

#[test]
fn delimiters_inside_of_the_automata() {
    // The left automaton reads a right delimiter and a left one, and the order of the two cannot change.
    let word = [RIGHT_DELIMITER, LEFT_DELIMITER];

    for word in [word, [word[1], word[0]]] {
        let own = Nfa::from_word(word);
        let empty_word = Nfa::from_word(b"");
        let order = DelimiterOrder::FewestNoodles;
        let product = equation_product([&own], [&empty_word], order, &[]);
        assert_eq!(words(product.as_ref(), 3), BTreeSet::from([word.to_vec()]));
    }
}
