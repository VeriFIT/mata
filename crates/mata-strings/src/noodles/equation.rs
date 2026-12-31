//! The segment automata of word equations.
//!
//! The automata of each side are concatenated with a delimiter between them. The product of the two sides reads letters
//! together, and each side reads its delimiter alone while the other one waits. So the delimiters of both sides are
//! read in every order where they meet between two letters.
//!
//! All these orders stand for the same split of a word. To save noodles, the delimiters can be sorted. Neither side is
//! always the better one to come first, so both ways are tried. The product with the fewest ways through its delimiters
//! is taken, since these ways are the noodles.

use indexmap::IndexMap;
use mata_core::delta::Entry;
use mata_core::nfa::{Direction, Epsilon};
use mata_core::{Automaton, Key, SparseSet, State, Symbol};
use rustc_hash::FxBuildHasher;

use super::NoodleKey;

/// The delimiter between the automata of the left side of an equation, which is [`EPSILON`](Symbol::EPSILON).
pub const LEFT_DELIMITER: Symbol = Symbol::EPSILON;

/// The delimiter between the automata of the right side of an equation, which is [`DONT_CARE`](Symbol::DONT_CARE).
pub const RIGHT_DELIMITER: Symbol = Symbol::DONT_CARE;

/// In which order the delimiters of the two sides are read where they meet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DelimiterOrder {
    /// In every order. Then one split of a word can give several noodles. This is the default.
    #[default]
    Any,
    /// In the one order that leaves the fewest noodles, or in every order if that leaves fewer. If the orders leave the
    /// same number, the left delimiter comes first.
    FewestNoodles,
}

/// The segment automaton for the words that a concatenation of the `left` automata and the one on the `right` accept.
///
/// This does the same as [`equation_product`] for a single right automaton, which has no delimiter.
///
/// # Panics
///
/// If the result has more than [`MAX_STATES`](mata_core::State::MAX_STATES) states.
#[must_use]
pub fn left_side_product<'a, K: NoodleKey>(
    left: impl IntoIterator<Item = &'a Automaton<K>>,
    right: &Automaton<K>,
    reductions: &[Direction],
) -> Option<Automaton<K>> {
    let left = concatenate(left, LEFT_DELIMITER)?;
    let product = common_words(&left, right, LEFT_DELIMITER)?;

    Some(reduce(product, reductions))
}

/// The segment automaton for the words that a concatenation of the `left` automata and one of the `right` automata
/// accept.
///
/// [`LEFT_DELIMITER`] stands where a word leaves one of the left automata and enters the next one, and
/// [`RIGHT_DELIMITER`] does so for the right automata. The result is `None` if one of the sides has no automata or if
/// the two sides have no word in common. Without a reduction, it has no useless states.
///
/// In [`counted_noodles`](super::counted_noodles) with both delimiters, a segment has the counts `[r, l]` if it belongs
/// to the right automaton `r` and to the left automaton `l`, both counted from 0. The right one comes first, as its
/// delimiter has the lower number.
///
/// The automata may have transitions under [`EPSILON`](Symbol::EPSILON), but these count as delimiters too.
/// [`remove_epsilon`](Automaton::remove_epsilon) takes them away.
///
/// Each automaton should have only one initial and one final state, as this leaves fewer noodles.
/// [`unify_initial`](Automaton::unify_initial) and [`unify_final`](Automaton::unify_final) merge them, but if an
/// automaton accepts the empty word, the second one can undo what the first one did.
///
/// The result is reduced by the simulation in each of the directions `reductions`, one after the other, which can leave
/// states that no run reaches any more.
///
/// ```
/// use mata_core::nfa::Direction;
/// use mata_strings::noodles::{DelimiterOrder, LEFT_DELIMITER, RIGHT_DELIMITER, counted_noodles, equation_product};
/// use mata_core::Nfa;
///
/// // The equation xy = zw, where x is ab, y is c, z is a, and w is bc.
/// let [x, y, z, w] = ["ab", "c", "a", "bc"].map(|word| Nfa::from_word(word.chars()));
/// let product = equation_product([&x, &y], [&z, &w], DelimiterOrder::Any, &[Direction::Forward]).unwrap();
/// let noodles = counted_noodles(&product, [RIGHT_DELIMITER, LEFT_DELIMITER], Default::default());
///
/// // The words a, b and c. The first one belongs to x and z, the second one to x and w, and the last one to y and w.
/// let positions = noodles.map(|noodle| {
///     let counts = noodle.into_iter().map(|counted| counted.counts);
///     counts.collect::<Vec<_>>()
/// });
/// assert!(positions.eq([[[0, 0], [1, 0], [1, 1]]]));
/// ```
///
/// # Panics
///
/// If the result has more than [`MAX_STATES`](mata_core::State::MAX_STATES) states.
#[must_use]
pub fn equation_product<'a, K: NoodleKey>(
    left: impl IntoIterator<Item = &'a Automaton<K>>,
    right: impl IntoIterator<Item = &'a Automaton<K>>,
    order: DelimiterOrder,
    reductions: &[Direction],
) -> Option<Automaton<K>> {
    let left = concatenate(left, LEFT_DELIMITER)?;
    let right = concatenate(right, RIGHT_DELIMITER)?;
    let product = common_words(&left, &right, RIGHT_DELIMITER)?;

    match order {
        DelimiterOrder::Any => Some(reduce(product, reductions)),
        DelimiterOrder::FewestNoodles => with_fewest_noodles(product, reductions),
    }
}

/// The concatenation of `parts` with `delimiter` between them, or nothing if there are none or one of them is empty.
pub(super) fn concatenate<'a, K: Key>(
    parts: impl IntoIterator<Item = &'a Automaton<K>>,
    delimiter: Symbol,
) -> Option<Automaton<K>> {
    let parts = parts.into_iter().collect::<Vec<_>>();
    let (&first, others) = parts.split_first()?;

    if parts
        .iter()
        .any(|part| part.initial.is_empty() || part.finals.is_empty())
    {
        return None;
    }

    let mut result = first.clone();

    for &part in others {
        result.append_over(part.clone(), delimiter);
    }

    Some(result)
}

/// The automaton after the reductions by the simulation in all the `directions`.
fn reduce<K: NoodleKey>(automaton: Automaton<K>, directions: &[Direction]) -> Automaton<K> {
    directions.iter().fold(automaton, |automaton, &direction| {
        K::reduce_by_simulation(&automaton, direction).0
    })
}

/// The words of both sides without useless states, if there are any. The symbols from `first_delimiter` on belong to one
/// side only.
fn common_words<K: Key>(
    left: &Automaton<K>,
    right: &Automaton<K>,
    first_delimiter: Symbol,
) -> Option<Automaton<K>> {
    let mut product = left
        .intersection_with(right, Epsilon::NothingFrom(first_delimiter))
        .automaton;

    product.trim();

    (!product.initial.is_empty()).then_some(product)
}

/// Orders the delimiters of `product` as [`FewestNoodles`](DelimiterOrder::FewestNoodles) says.
fn with_fewest_noodles<K: NoodleKey>(
    product: Automaton<K>,
    reductions: &[Direction],
) -> Option<Automaton<K>> {
    // The automata of an equation can have delimiters of their own, so there may be no word in one of the orders.
    let ordered = |delimiters: [Symbol; 2]| {
        let ordered = product.order_adjacent_markers(delimiters);
        (!ordered.initial.is_empty()).then(|| reduce(ordered, reductions))
    };

    let left_first = ordered([LEFT_DELIMITER, RIGHT_DELIMITER]);

    if !has_adjacent_delimiters(&product) {
        return left_first;
    }

    let right_first = ordered([RIGHT_DELIMITER, LEFT_DELIMITER]);
    let any_order = reduce(product, reductions);

    // The first one of the best is taken.
    [left_first, right_first, Some(any_order)]
        .into_iter()
        .flatten()
        .map(|product| (count_delimiter_chains(&product), product))
        .min_by(|(count, _), (other, _)| count.total_cmp(other))
        .map(|(_, product)| product)
}

/// Whether a transition under one delimiter leads to a state with one under the other delimiter.
fn has_adjacent_delimiters<K: Key>(automaton: &Automaton<K>) -> bool {
    let leads_to = |entry: &Entry<K>, delimiter| {
        let mut targets = entry.targets().iter();
        targets.any(|&target| automaton.delta[target].entry(delimiter).is_some())
    };

    automaton.states().any(|state| {
        automaton.delta[state]
            .iter()
            .any(|entry| match entry.key().last_symbol() {
                LEFT_DELIMITER => leads_to(entry, RIGHT_DELIMITER),
                RIGHT_DELIMITER => leads_to(entry, LEFT_DELIMITER),
                _ => false,
            })
    })
}

/// The numbers of ways to some of the states, those in front that were found first.
type Weights = IndexMap<State, f64, FxBuildHasher>;

/// The number of ways to choose delimiter transitions one after the other from an initial state to a final one.
///
/// It is the number of noodles, except for those that differ only by segments with the empty word alone. The numbers
/// grow exponentially, so they are rounded when they are large.
fn count_delimiter_chains<K: Key>(automaton: &Automaton<K>) -> f64 {
    // The numbers of ways to the states, before and after the letters that follow a delimiter.
    let mut entered = automaton
        .initial
        .iter()
        .map(|&state| (state, 1.0))
        .collect::<Weights>();

    let mut reached = Weights::default();
    let mut is_seen = SparseSet::new();
    let mut stack = Vec::new();
    let mut num_chains = 0.0;

    // A run reads a bounded number of delimiters if the automata of the equation have none of their own.
    for _ in 0..=automaton.num_states() {
        if entered.is_empty() {
            break;
        }

        for (first, weight) in entered.drain(..) {
            stack.push(first);
            is_seen.clear();
            is_seen.insert(first);

            while let Some(state) = stack.pop() {
                *reached.entry(state).or_default() += weight;

                let letters = automaton.delta[state]
                    .iter()
                    .filter(|entry| has_letter(entry));

                let targets = letters.flat_map(Entry::targets).copied();
                stack.extend(targets.filter(|&target| is_seen.insert(target)));
            }
        }

        for (state, weight) in reached.drain(..) {
            if automaton.finals.contains(state) {
                num_chains += weight;
            }

            let delimiters = automaton.delta[state]
                .iter()
                .filter(|entry| has_delimiter(entry));

            for &target in delimiters.flat_map(Entry::targets) {
                *entered.entry(target).or_default() += weight;
            }
        }
    }

    num_chains
}

/// Whether the entry has a symbol that is no delimiter. The delimiters are the two greatest symbols.
fn has_letter<K: Key>(entry: &Entry<K>) -> bool {
    entry.key().first_symbol() < RIGHT_DELIMITER
}

/// Whether the entry has a delimiter. No entry has both delimiters, as `EPSILON` shares no interval.
fn has_delimiter<K: Key>(entry: &Entry<K>) -> bool {
    entry.key().last_symbol() >= RIGHT_DELIMITER
}

#[cfg(test)]
mod tests {
    use mata_core::{Interval, IntervalNfa, Nfa};
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn unsorted_delimiters() {
        let [start, left, right, end] = [0, 1, 2, 3].map(State::from);
        let mut product = Nfa::with_states(4);
        product.initial.insert(start);
        product.finals.insert(end);
        product.delta.insert(start, LEFT_DELIMITER, left);
        product.delta.insert(start, RIGHT_DELIMITER, right);

        for state in [left, right] {
            product.delta.insert(state, 0_u32, state);
            product.delta.insert(state, LEFT_DELIMITER, end);
            product.delta.insert(state, RIGHT_DELIMITER, end);
        }

        // Either order needs one of the inner states twice, which gives one more noodle.
        let fewest = with_fewest_noodles(product.clone(), &[]).unwrap();
        assert!(fewest.is_identical(&product));

        let reduced = with_fewest_noodles(product, &[Direction::Forward]).unwrap();
        assert_eq!(reduced.num_states(), 3);
    }

    /// Transitions that lead to states with larger numbers, or to the same state under a letter.
    fn random_nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
        const NUM_STATES: usize = 7;
        let symbols = [
            Symbol::new(0),
            Symbol::new(1),
            LEFT_DELIMITER,
            RIGHT_DELIMITER,
        ];
        let mut nfa = Nfa::with_states(NUM_STATES);

        for _ in 0..12 {
            let source = rng.random_range(0..NUM_STATES - 1);
            let target = rng.random_range(source + 1..NUM_STATES);
            let symbol = symbols[rng.random_range(0..4)];
            nfa.delta
                .insert(State::from_index(source), symbol, State::from_index(target));
        }

        for _ in 0..2 {
            let state = State::from_index(rng.random_range(0..NUM_STATES));
            nfa.delta.insert(state, symbols[0], state);
            nfa.initial
                .insert(State::from_index(rng.random_range(0..3)));

            nfa.finals
                .insert(State::from_index(rng.random_range(3..NUM_STATES)));
        }

        nfa
    }

    /// The states that letters lead to from `state`.
    fn reached_by_letters(nfa: &Nfa, state: State) -> SparseSet {
        let mut reached = SparseSet::from([state]);
        let mut num_done = 0;

        while let Some(&state) = reached.get(num_done) {
            num_done += 1;
            let letters = nfa.delta[state].iter().filter(|entry| has_letter(entry));
            reached.extend(letters.flat_map(Entry::targets).copied());
        }

        reached
    }

    fn count_from(nfa: &Nfa, entered: State) -> u32 {
        let reached = reached_by_letters(nfa, entered);

        reached
            .iter()
            .map(|&state| {
                let delimiters = nfa.delta[state].iter().filter(|entry| has_delimiter(entry));
                let targets = delimiters.flat_map(Entry::targets);

                u32::from(nfa.finals.contains(state))
                    + targets.map(|&target| count_from(nfa, target)).sum::<u32>()
            })
            .sum()
    }

    #[test]
    fn chains_of_random_automata() {
        for seed in 0..500 {
            let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
            let initial = nfa.initial.iter();
            let expected = initial.map(|&state| count_from(&nfa, state)).sum::<u32>();
            let count = count_delimiter_chains(&nfa);
            assert!((count - f64::from(expected)).abs() < 0.5);

            let are_adjacent = nfa.delta.transitions().any(|first| {
                nfa.delta.transitions().any(|second| {
                    let mut symbols = [first.symbol, second.symbol];
                    symbols.sort_unstable();

                    first.target == second.source && symbols == [RIGHT_DELIMITER, LEFT_DELIMITER]
                })
            });
            assert_eq!(has_adjacent_delimiters(&nfa), are_adjacent);
        }
    }

    #[test]
    fn delimiters_in_wide_intervals() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
        let first_letter = Symbol::new(RIGHT_DELIMITER.value() - 2);
        let mixed = Interval::new(first_letter, RIGHT_DELIMITER).unwrap();

        for _ in 0..500 {
            let mut nfa = IntervalNfa::from(&random_nfa(&mut rng));

            for _ in 0..3 {
                let source = rng.random_range(0..nfa.num_states() - 1);
                let target = rng.random_range(source + 1..nfa.num_states());
                nfa.delta
                    .insert(State::from_index(source), mixed, State::from_index(target));
            }

            let expanded = nfa.to_nfa();
            let difference = count_delimiter_chains(&nfa) - count_delimiter_chains(&expanded);
            assert!(difference.abs() < 0.5);
            assert_eq!(
                has_adjacent_delimiters(&nfa),
                has_adjacent_delimiters(&expanded)
            );
        }
    }

    #[test]
    fn delimiter_loop() {
        let state = State::from(0);
        let mut nfa = Nfa::with_states(1);
        nfa.initial.insert(state);
        nfa.finals.insert(state);
        nfa.delta.insert(state, LEFT_DELIMITER, state);
        assert!(count_delimiter_chains(&nfa) >= 1.0);
        assert!(!has_adjacent_delimiters(&nfa));
    }
}
