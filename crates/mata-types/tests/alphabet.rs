//! Alphabets, the translation of names, and words in UTF-8.

use mata_types::alphabet::{
    Ascii, NameToSymbol, Numbers, SymbolToName, Utf8Error, decode_utf8, encode_utf8,
};
use mata_types::{Alphabet, AlphabetError, Symbol, Word};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

fn numeric_name(name: &str) -> AlphabetError {
    AlphabetError::NumericName { name: name.into() }
}

fn symbols(values: impl IntoIterator<Item = u32>) -> Word {
    values.into_iter().map(Symbol::new).collect()
}

#[test]
fn collection() -> Result<(), AlphabetError> {
    let mut sigma = Alphabet::from_names(["a", "<eps>", "b", "a"])?;
    assert_eq!(sigma.len(), 2);
    assert_eq!(sigma.symbol("b"), Some(Symbol::new(1)));
    assert_eq!(sigma.symbol("<eps>"), Some(Symbol::EPSILON));
    assert_eq!(sigma.symbol("c"), None);

    assert_eq!(sigma.insert(5_u32), Ok(true));
    assert_eq!(sigma.insert(5_u32), Ok(false));
    assert!(sigma.contains(5_u32) && !sigma.is_empty());
    assert_eq!(sigma.name(0_u32), Some("a"));
    assert_eq!(sigma.name(5_u32), None);

    assert_eq!(sigma.symbols().rev().collect::<Word>(), symbols([5, 1, 0]));
    assert_eq!(sigma.iter().len(), 3);
    assert!(
        (&sigma)
            .into_iter()
            .map(|(_, name)| name)
            .eq([Some("a"), Some("b"), None])
    );
    assert!(Alphabet::new().is_empty());

    Ok(())
}

#[test]
fn epsilon_and_reserved_names() {
    let mut sigma = Alphabet::new();
    assert_eq!(sigma.insert(Symbol::EPSILON), Err(AlphabetError::Epsilon));
    assert_eq!(
        Alphabet::from_symbols([Symbol::EPSILON]),
        Err(AlphabetError::Epsilon)
    );
    assert_eq!(
        sigma.insert_named("<eps>", 5_u32),
        Err(AlphabetError::Epsilon)
    );
    assert_eq!(
        sigma.insert_named("a", Symbol::EPSILON),
        Err(AlphabetError::Epsilon)
    );
    assert_eq!(sigma.insert_name("<eps>"), Ok(Symbol::EPSILON));
    assert_eq!(
        sigma.insert_name("<dntcr>"),
        Err(AlphabetError::ReservedName)
    );
    assert_eq!(
        sigma.insert_named("<dntcr>", 5_u32),
        Err(AlphabetError::ReservedName)
    );
    assert_eq!(sigma.symbol_of("<eps>"), Ok(Symbol::EPSILON));
    assert_eq!(sigma.symbol_of("<dntcr>"), Ok(Symbol::DONT_CARE));
    assert!(sigma.is_empty());
}

#[test]
fn numeric_names() -> Result<(), AlphabetError> {
    let mut sigma = Alphabet::from_symbols(symbols([1, 42]))?;
    assert_eq!(sigma.insert_name("42"), Err(numeric_name("42")));
    assert_eq!(sigma.insert_name("007"), Err(numeric_name("007")));
    assert_eq!(Alphabet::from_names(["7"]), Err(numeric_name("7")));
    assert_eq!(sigma.insert_name(""), Ok(Symbol::new(43)));

    assert_eq!(sigma.insert_named("1", 49_u32), Err(numeric_name("1")));
    assert_eq!(sigma.insert_named("7", 7_u32), Ok(()));
    assert_eq!(sigma.insert_name("7"), Ok(Symbol::new(7)));

    let mut bytes = Alphabet::new();
    bytes.insert_named("1", b'1')?;
    assert_eq!(bytes.insert_name("1"), Ok(Symbol::from(b'1')));
    assert_eq!(bytes.insert(1_u32), Err(numeric_name("1")));

    let mut top = Alphabet::from_symbols([Symbol::DONT_CARE])?;
    assert_eq!(
        top.insert_named("4294967294", 0_u32),
        Err(numeric_name("4294967294"))
    );
    assert_eq!(top.symbol_of("4294967294"), Ok(Symbol::DONT_CARE));

    Ok(())
}

#[test]
fn repeated_names() -> Result<(), AlphabetError> {
    let mut sigma = Alphabet::new();
    sigma.insert_named("a", 3_u32)?;
    sigma.insert_named("a", 4_u32)?;
    sigma.insert_named("b", 3_u32)?;
    assert!(sigma.iter().eq([(Symbol::new(3), Some("a"))]));

    Ok(())
}

#[test]
fn full() -> Result<(), AlphabetError> {
    let last = Symbol::new(u32::MAX - 2);
    let mut sigma = Alphabet::from_symbols([last])?;
    assert_eq!(sigma.insert_name("x"), Err(AlphabetError::Full));
    assert_eq!(sigma.symbol_of("x"), Err(AlphabetError::Full));
    assert_eq!(
        sigma.insert_named("x", Symbol::DONT_CARE),
        Err(AlphabetError::Full)
    );
    assert!(sigma.symbols().eq([last]));
    assert_eq!(sigma.symbol_of("5"), Ok(Symbol::new(5)));

    Ok(())
}

#[test]
fn encode_and_display() -> Result<(), AlphabetError> {
    let mut sigma = Alphabet::from_names(["a", "b"])?;
    sigma.insert(9_u32)?;

    let word = sigma.encode(["b", "<eps>", "a"]).unwrap();
    assert_eq!(sigma.display_word(&word).to_string(), "b <eps> a");
    assert_eq!(sigma.display_word(&symbols([9, 0])).to_string(), "9 a");
    assert_eq!(sigma.display_word(&[]).to_string(), "ε");
    assert_eq!(sigma.encode(["a", "c"]), None);

    Ok(())
}

#[test]
fn numbers() {
    assert_eq!(Numbers.symbol_of("0"), Ok(Symbol::new(0)));
    assert_eq!(Numbers.symbol_of("007"), Ok(Symbol::new(7)));
    assert_eq!(Numbers.symbol_of("4294967295"), Ok(Symbol::EPSILON));
    assert_eq!(Numbers.name_of(Symbol::new(12)).as_deref(), Ok("12"));

    for name in [
        "",
        "-1",
        "+5",
        " 5",
        "5 ",
        "abc",
        "5a",
        "4294967296",
        "<eps>",
    ] {
        let error = Numbers.symbol_of(name).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("Cannot translate string '{name}' to symbol.")
        );
    }
}

#[test]
fn ascii() {
    let last = Symbol::EPSILON.value();
    for symbol in (0..0x200).chain([last - 1, last]).map(Symbol::new) {
        let name = Ascii.name_of(symbol).unwrap();
        assert_eq!(Ascii.symbol_of(&name), Ok(symbol), "{name}");
    }

    for (name, symbol) in [("<", b'<'), ("7", b'7'), ("<97>", b'a')] {
        assert_eq!(Ascii.symbol_of(name), Ok(symbol.into()));
    }

    for name in [
        "",
        " ",
        "ab",
        "10",
        "\u{E9}",
        "<>",
        "<010>",
        "<+1>",
        "<a>",
        "<1",
        "1>",
        "<4294967296>",
    ] {
        let error = AlphabetError::NotAscii { name: name.into() };
        assert_eq!(Ascii.symbol_of(name), Err(error));
    }
}

#[test]
fn numbers_in_an_alphabet_with_names() -> Result<(), AlphabetError> {
    let mut sigma = Alphabet::from_names(["a", "b", "c"])?;
    assert_eq!(sigma.symbol_of("7"), Ok(Symbol::new(7)));
    assert_eq!(sigma.name(7_u32), None);
    assert_eq!(sigma.symbol_of("2"), Ok(Symbol::new(8)));
    assert_eq!(sigma.name(8_u32), Some("2"));
    assert_eq!(sigma.symbol_of("2"), Ok(Symbol::new(8)));
    assert_eq!(sigma.symbol_of("07"), Ok(Symbol::new(9)));
    assert_eq!(sigma.symbol_of("7"), Ok(Symbol::new(7)));
    assert_eq!(sigma.symbol_of("4294967295"), Ok(Symbol::new(10)));

    Ok(())
}

#[test]
fn printed_names() -> Result<(), AlphabetError> {
    let names = ["a", "b", "0", "1", "5", "12", "05", "x y", "4294967294"];

    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut sigma = Alphabet::new();
        let mut translated = Vec::<(&str, Symbol)>::new();

        for _ in 0..rng.random_range(1..20) {
            if rng.random_ratio(1, 4) {
                let symbol = Symbol::new(rng.random_range(0..15));
                if sigma.insert(symbol) == Ok(true) {
                    assert_eq!(sigma.name(symbol), None);
                }
            } else {
                let name = names[rng.random_range(0..names.len())];
                translated.push((name, sigma.symbol_of(name)?));
            }
        }

        for (name, symbol) in translated {
            assert_eq!(sigma.symbol_of(name), Ok(symbol), "seed {seed}");
        }

        let printed = sigma
            .symbols()
            .map(|symbol| Ok((sigma.name_of(symbol)?.into_owned(), symbol)))
            .collect::<Result<Vec<_>, AlphabetError>>()?;

        let size = sigma.len();
        for (name, symbol) in printed {
            assert_eq!(sigma.symbol_of(&name), Ok(symbol), "seed {seed}");
        }

        assert_eq!(sigma.len(), size, "seed {seed}");
    }

    Ok(())
}

#[test]
fn other_implementations() {
    struct Shifted(u32);

    impl NameToSymbol for Shifted {
        fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
            let value = name.parse::<u32>().map_err(|_| AlphabetError::Other {
                message: format!("{name} is no number"),
            })?;

            Ok(Symbol::new(value + self.0))
        }
    }

    let mut shifted = Shifted(10);
    let readers: [(&mut dyn NameToSymbol, _); 3] = [
        (&mut Numbers, Symbol::new(3)),
        (&mut Alphabet::new(), Symbol::new(3)),
        (&mut shifted, Symbol::new(13)),
    ];
    for (reader, expected) in readers {
        assert_eq!(reader.symbol_of("3"), Ok(expected));
    }

    assert_eq!(
        shifted.symbol_of("x").unwrap_err().to_string(),
        "x is no number"
    );
}

#[test]
fn utf8() -> Result<(), Utf8Error> {
    let code_points = symbols([
        0x00, 0x10, 0x7F, 0x80, 0x100, 0x7FF, 0x800, 0x1000, 0xD800, 0xFFFF, 0x1_0000, 0x5_0004,
        0x10_FFFF,
    ]);
    let bytes = encode_utf8(&code_points)?;
    assert_eq!(decode_utf8(&bytes)?, code_points);

    let text = "a\u{e9}\u{20ac}\u{1f600}";
    let word = text.chars().map(Symbol::from).collect::<Word>();
    let bytes = text.bytes().map(Symbol::from).collect::<Word>();
    assert_eq!(encode_utf8(&word)?, bytes);
    assert_eq!(decode_utf8(&bytes)?, word);

    let symbol = Symbol::new(0x11_0000);
    assert_eq!(encode_utf8([symbol]), Err(Utf8Error::OutOfRange { symbol }));
    for invalid in [
        vec![0x80],
        vec![0xC3],
        vec![0xC3, 0x41],
        vec![0xE2, 0x82],
        vec![0xF5, 0x80, 0x80, 0x80],
        vec![0x100],
        // Longer than the code point needs.
        vec![0xC0, 0x80],
        vec![0xC1, 0xBF],
        vec![0xE0, 0x80, 0x80],
        vec![0xE0, 0x9F, 0xBF],
        vec![0xF0, 0x8F, 0xBF, 0xBF],
        // Above U+10FFFF.
        vec![0xF4, 0x90, 0x80, 0x80],
    ] {
        assert_eq!(decode_utf8(symbols(invalid)), Err(Utf8Error::Invalid));
    }

    Ok(())
}

#[cfg(feature = "serde")]
#[test]
fn serde() -> Result<(), Box<dyn std::error::Error>> {
    let mut sigma = Alphabet::from_names(["a", "b"])?;
    sigma.insert(4_u32)?;
    sigma.insert_named("1", 49_u32)?;

    let json = serde_json::to_string(&sigma)?;
    assert_eq!(json, r#"[[0,"a"],[1,"b"],[4,null],[49,"1"]]"#);
    assert_eq!(serde_json::from_str::<Alphabet>(&json)?, sigma);

    for invalid in [
        r"[[4294967295,null]]",
        r#"[[0,"<eps>"]]"#,
        r#"[[0,"<dntcr>"]]"#,
        r#"[[0,"a"],[1,"a"]]"#,
        r#"[[0,"a"],[0,"b"]]"#,
        r#"[[49,"1"],[1,null]]"#,
    ] {
        assert!(serde_json::from_str::<Alphabet>(invalid).is_err());
    }

    Ok(())
}
