//! Transducers with many more levels than states, compared with copies that have a state on each level.

use std::assert_matches;

use mata_core::nft::{Composition, DontCare, JumpMode, TapeWords};
use mata_core::{
    Alphabet, Interval, IntervalNft, Level, LevelError, LimitExceeded, Limits, Nfa, Nft, State,
    Symbol,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::jumps::{assert_alike, nft_with_many_levels, random_levels, short_nft, written_out};
use super::{A, B, C, LETTERS, transducer};

const SEEDS: u64 = 100;

/// The copies of the compositions with a state on each level are large.
const COMPOSITION_SEEDS: u64 = 30;

/// The number of levels of the transducers that no copy with a state on each level fits.
const MOST_LEVELS: usize = Level::MAX_LEVELS;

const MODE: JumpMode = JumpMode::RepeatSymbol;

#[test]
fn compositions() {
    let mut num_nonempty = 0;

    for seed in 0..COMPOSITION_SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let left = nft_with_many_levels(&mut rng);

        let right = if rng.random_bool(0.5) {
            nft_with_many_levels(&mut rng)
        } else {
            let num_levels = rng.random_range(1..4);
            short_nft(&mut rng, num_levels)
        };

        let mut nfts = [left, right];

        if rng.random_bool(0.5) {
            nfts.reverse();
        }

        let mut levels = nfts.each_ref().map(|nft| random_levels(&mut rng, nft, 3));
        let num_common = levels[0].len().min(levels[1].len());

        for levels in &mut levels {
            levels.truncate(num_common);
        }

        let [left, right] = &nfts;

        let composition = Composition {
            keeps_levels: rng.random_bool(0.5),
            ..Composition::new(&levels[0], &levels[1])
        };

        let composed = left.compose_with(right, composition).unwrap();
        let [left, right] = [left, right].map(|nft| written_out(nft, MODE));
        let expected = left.compose_with(&right, composition).unwrap();
        assert_alike(&composed, MODE, &expected);
        num_nonempty += usize::from(!expected.automaton().is_lang_empty());
    }

    assert!(num_nonempty > 2, "{num_nonempty}");
}

#[test]
fn operations_on_one_transducer() {
    for seed in 0..SEEDS {
        let nft = nft_with_many_levels(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let written = written_out(&nft, MODE);

        assert_eq!(nft.is_universal(LETTERS), written.is_universal(LETTERS));
        assert_alike(&nft.determinize(), MODE, &written);
        assert_alike(&nft.complement(LETTERS), MODE, &written.complement(LETTERS));
        assert_alike(&nft.reverted(), MODE, &written.reverted());

        let twice = nft.concat_over(&nft, C).unwrap();
        assert_alike(&twice, MODE, &written.concat_over(&written, C).unwrap());
        assert!(twice.num_states() == 2 * nft.num_states() || nft.levels().is_empty());
    }
}

/// Reads a from the first level and the ones after it up to `inner`, and then b from this and all others.
fn a_then_b(inner: u32) -> Nft {
    transducer(MOST_LEVELS, &[0, inner, 0], &[(0, A, 1), (1, B, 2)], 2)
}

/// The transitions with the levels of their sources.
fn moves(nft: &Nft) -> Vec<(u32, Symbol, u32)> {
    let level = |state| u32::from(nft.levels().level(state));
    let transitions = nft.automaton().delta.transitions();
    let mut moves = transitions
        .map(|t| (level(t.source), t.symbol, level(t.target)))
        .collect::<Vec<_>>();

    moves.sort_unstable();

    moves
}

/// A step or some memory for each of so many levels would not fit into this test.
#[test]
fn most_levels() {
    let last = u32::try_from(MOST_LEVELS - 1).unwrap();
    let inner = last / 2;
    let nft = a_then_b(inner);
    let level = Level::new;

    let kept = nft.project_to([inner - 1, inner].map(level)).unwrap();
    assert_eq!(moves(&kept), [(0, A, 1), (1, B, 0)]);
    let kept = nft.project_to([level(last)]).unwrap();
    assert_eq!(moves(&kept), [(0, B, 0)]);

    let rest = nft.project_out([0, 7, last].map(level)).unwrap();
    assert_eq!(rest.levels().num_levels(), MOST_LEVELS - 3);
    assert_eq!(moves(&rest), [(0, A, inner - 2), (inner - 2, B, 0)]);

    let new_levels = [0, 5, inner, last].map(level);
    let old = nft.project_out(new_levels).unwrap();
    let inserted = old.with_inserted_levels(new_levels).unwrap();

    assert_eq!(inserted.levels().num_levels(), MOST_LEVELS);
    assert!(inserted.num_states() < 20);
    assert_eq!(nft.is_included_in(&inserted), Ok(true));
    assert_eq!(inserted.is_included_in(&nft), Ok(false));
    let old_again = inserted.project_out(new_levels).unwrap();

    assert_eq!(old_again.is_equivalent_to(&old), Ok(true));

    let word = [A];
    let words = TapeWords::new().with_word(level(inner - 1), &word);
    assert!(nft.accepts_with(&words));
    let start = nft.automaton().initial.to_sorted();
    let reached = nft.read_words_until(&start, &words, |_, _| false);
    assert_eq!(
        reached.ends,
        nft.automaton().finals.iter().copied().collect()
    );
    assert!(!nft.accepts_with(&words.with_word(level(inner), &word)));

    let common = nft.intersection(&a_then_b(inner + 1)).unwrap();
    assert!(common.automaton.automaton().is_lang_empty());
    let common = nft.intersection(&nft).unwrap();
    assert_eq!(common.automaton.is_equivalent_to(&nft), Ok(true));

    let intervals = IntervalNft::from(&nft);
    let common = intervals.intersection(&intervals).unwrap().automaton;
    assert_eq!(moves(&common.to_nft()), moves(&nft));

    let twice = nft.concat_over(&nft, C).unwrap();
    assert_eq!(moves(&twice).len(), 5);

    let reversed = nft.inverted();
    assert_eq!(
        moves(&reversed),
        [(0, B, last + 1 - inner), (last + 1 - inner, A, 0)]
    );
    assert_eq!(moves(&nft.reverted()), moves(&reversed));

    assert!(!nft.is_universal([A, B]));
    assert_eq!(nft.words().max_len(1000).count(), 0);
    let short = Limits::new().max_states(1000);
    assert!(
        nft.find_rejected_word_within([A], &short)
            .unwrap()
            .is_some()
    );
}

/// Operations that take each jump in one step.
#[test]
fn jumps_over_most_levels() {
    let last = u32::try_from(MOST_LEVELS - 1).unwrap();
    let nft = a_then_b(last / 2);
    let expected = moves(&nft);

    assert_eq!(moves(&nft.determinize()), expected);
    assert_eq!(moves(&nft.reduce_by_simulation().0), expected);
    assert_eq!(moves(&nft.reduce_by_bisimulation().0), expected);

    let mut changed = nft.clone();
    changed.trim();
    changed.remove_epsilon(Symbol::EPSILON);
    changed.wind_jumps();
    assert_eq!(moves(&changed), expected);
    assert!(changed.has_jumps());
    assert!(!changed.is_lang_empty());

    let twice = nft.concat(&nft).unwrap();
    assert!(twice.num_states() <= 6);
    let union = nft.union(&nft).unwrap();
    assert_eq!(union.is_equivalent_to(&nft), Ok(true));
    assert_eq!(twice.is_included_in(&nft), Ok(false));

    // A letter of the first levels can only be replaced by a state on each of them.
    for max_states in [1000, MOST_LEVELS - 1] {
        let limits = Limits::new().max_states(max_states);
        let too_many = LimitExceeded::States { max_states };
        let complement = nft.complement_within([A, B], &limits);
        assert_eq!(complement.err(), Some(too_many));
        assert_eq!(nft.minimize_within(&limits).err(), Some(too_many));

        let run = nft.find_run_not_in_within(&twice, DontCare::Keep, &limits);
        assert_eq!(run, Err(too_many.into()));
    }

    let text = nft.to_string();
    assert!(text.len() < 1000);
}

/// The alphabet is the same on all levels, so the transition is a jump.
#[test]
fn name_on_most_levels() {
    let mut alphabet = Alphabet::from_names(["a", "b"]).unwrap();
    let mut nft = Nft::empty_word(MOST_LEVELS).unwrap();
    let start = State::from(0);
    nft.insert_named_transition(start, "b", start, &mut alphabet)
        .unwrap();

    assert_eq!(moves(&nft), [(0, B, 0)]);
}

#[test]
fn new_level_after_most_levels() {
    let letter = Nft::from(Nfa::from_word([A]));
    let last = Level::from_index(MOST_LEVELS - 1);
    let inserted = letter.with_inserted_level(last).unwrap();
    assert_eq!(inserted.levels().num_levels(), MOST_LEVELS);
    assert!(inserted.num_states() < 10);

    let projection = inserted.project_to([Level::ZERO]).unwrap();
    assert_eq!(projection.is_equivalent_to(&letter), Ok(true));

    let next = Level::from_index(MOST_LEVELS);
    let error = letter.with_inserted_level(next).unwrap_err();
    assert_matches!(error, LevelError::TooMany { .. });
}

#[test]
fn compositions_with_most_levels() {
    let last = u32::try_from(MOST_LEVELS - 1).unwrap();
    let inner = last / 2;
    let nft = a_then_b(inner);
    let mut identity = Nft::empty_word(2).unwrap();
    identity.insert_identity(0, [A, B]).unwrap();

    // The other tape has the symbol of the common one.
    let common = Level::new(inner);
    let left_levels = [common];
    let right_levels = [Level::ZERO];
    let composition = Composition::new(&left_levels, &right_levels);
    let composed = nft.compose_with(&identity, composition).unwrap();
    assert_eq!(composed.levels().num_levels(), MOST_LEVELS);
    assert!(composed.num_states() < 10);
    assert_eq!(composed.is_equivalent_to(&nft), Ok(true));

    let intervals = [&nft, &identity].map(IntervalNft::from);
    let composed = intervals[0]
        .compose_with(&intervals[1], composition)
        .unwrap();

    assert_eq!(composed.to_nft().is_equivalent_to(&nft), Ok(true));
    let interval = Interval::from(A);
    assert!(composed.automaton().delta.used_keys().contains(&interval));
}
