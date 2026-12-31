//! Calls with numbers, letters, texts and lists as callers have them.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::error::Error;
use std::sync::Arc;

use mata::strings::replace::{ReplaceMode, Replacer};
use mata::tree::{RankedAlphabet, Rule, SymbolPair, Ta, Tree, TreeTransducer};
use mata::{
    Alphabet, Delta, Interval, IntervalNfa, Levels, Nfa, Nft, State, StateSet, Symbol, Word,
};

fn word(text: &str) -> Word {
    text.chars().map(Symbol::from).collect()
}

#[test]
fn states_and_symbols() {
    let [p, q] = [0, 1].map(State::from);
    let a = Symbol::from('a');

    let mut delta = Delta::new();
    assert!(delta.insert(p, a, q));
    assert!(!delta.insert(0, b'a', 1));
    assert!(!delta.insert(p, 'a', 1));
    assert!(!delta.insert(0, 97_u32, q));
    assert_eq!(delta, [(0, 'a', 1)].into());
    assert_eq!(delta[0], delta[p]);

    // References, as the loops over sets and words have them.
    let states = StateSet::from([0, 1]);
    let targets = states.iter().map(|state| delta[state].targets(b'a'));
    assert!(targets.eq([&[q][..], &[]]));
    assert!(word("a").iter().all(|symbol| delta.contains(0, symbol, 1)));

    delta.extend([(1, 'b', 0), (1, 'c', 0)]);
    assert_eq!(delta.num_transitions(), 3);
}

#[test]
fn words() {
    let ab = word("ab");
    let alphabet = Alphabet::from_names(["a", "b"]).unwrap();

    for nfa in [
        Nfa::from_word(b"ab"),
        Nfa::from_word("ab".chars()),
        Nfa::from_word('a'..='b'),
        Nfa::from_word([97_u32, 98]),
        Nfa::from_word(&ab),
        Nfa::from_word(ab.clone()),
    ] {
        assert!(nfa.is_identical(&Nfa::from_word(ab.iter().copied())));
        assert!(nfa.accepts(b"ab"));
        assert!(nfa.accepts("ab".bytes()));
        assert!(nfa.accepts(&ab));
        assert!(!nfa.accepts(b""));
        assert!(!nfa.accepts(alphabet.symbols()));
    }
}

#[test]
fn alphabets() {
    let nfa = Nfa::from_word(b"ab");
    let complement = nfa.complement([Symbol::from('a'), Symbol::from('b')]);

    assert!(complement.is_identical(&nfa.complement(b"ab")));
    assert!(complement.is_identical(&nfa.complement(b"bab")));
    assert!(complement.is_identical(&nfa.complement(('a'..='b').rev())));

    // Sets that are used again later are borrowed.
    let letters = BTreeSet::from(['a', 'b']);
    let numbers = letters
        .iter()
        .copied()
        .map(u32::from)
        .collect::<BTreeSet<_>>();
    assert!(complement.is_identical(&nfa.complement(&letters)));
    assert!(complement.is_identical(&nfa.complement(&numbers)));
    assert_eq!(letters.len(), numbers.len());

    let intervals = IntervalNfa::from(&nfa);
    let letters = [Interval::try_from('a'..='b').unwrap()].into();
    let expected = intervals.complement(&letters);

    for symbols in [['a', 'b'].into(), ['b', 'a'].into()] {
        assert!(intervals.complement(&symbols).is_identical(&expected));
    }
}

#[test]
fn texts() -> Result<(), Box<dyn Error>> {
    let text = "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a q1\n";
    let owned = String::from(text);
    let expected = Nfa::parse(text, &mut Alphabet::new())?;

    for nfa in [
        Nfa::parse(&owned, &mut Alphabet::new())?,
        Nfa::parse(owned, &mut Alphabet::new())?,
        Nfa::parse(Cow::from(text), &mut Alphabet::new())?,
        Nfa::parse(Arc::<str>::from(text), &mut Alphabet::new())?,
    ] {
        assert!(nfa.is_identical(&expected));
    }

    let pattern = String::from("a+b");
    assert!(mata::regex::parse(&pattern)?.accepts(b"aab"));

    Ok(())
}

#[test]
fn transducers() -> Result<(), Box<dyn Error>> {
    let mut nft = Nft::empty_word(2)?;
    nft.insert_transition(0, b"ab", 0)?;
    assert_eq!(nft.levels(), &Levels::new(2, [0, 1]));
    assert_eq!(nft.project_to([1])?.automaton().used_symbols(), word("b"));

    // Words as they are and as another function returns them.
    let joined = nft.join_words([b"aa", b"bb"]).unwrap();
    assert_eq!(joined, word("abab"));
    let split = nft.split_word(&joined).unwrap();
    assert_eq!(nft.join_words(&split), Some(joined));

    Ok(())
}

#[test]
fn replacements() -> Result<(), Box<dyn Error>> {
    let replacer = Replacer::new('a'..='c', ReplaceMode::All);
    let expected = replacer.replace(Symbol::from('a'), b"b")?;

    assert!(expected.is_identical(&replacer.replace('a', "b".chars())?));
    assert!(expected.is_identical(&replacer.replace(b'a', [98_u32])?));
    assert!(expected.is_identical(&replacer.replace(97_u32, word("b"))?));
    assert!(expected.is_identical(&replacer.replace(b"a", b"b")?));
    assert!(expected.is_identical(&replacer.replace(&word("a"), b"b")?));

    Ok(())
}

#[test]
fn trees() -> Result<(), Box<dyn Error>> {
    let mut automaton = Ta::new();
    automaton.insert(Rule::leaf('a', 0))?;
    automaton.insert(Rule::new('f', &[State::from(0)], 1))?;
    automaton.insert_final(1);

    let tree = Tree::from_postorder([('a', 0), ('f', 1)])?;
    assert!(automaton.accepts(&tree));
    assert_eq!(
        automaton.alphabet(),
        &RankedAlphabet::from_symbols([('f', 1), ('a', 0)])?
    );
    assert!((&automaton & &automaton).accepts(&tree));

    let mut transducer = TreeTransducer::new();
    transducer.insert(Rule::leaf(('a', 'b'), 0))?;
    assert!(transducer.contains(Rule::leaf(SymbolPair::new(b'a', b'b'), 0)));

    Ok(())
}
