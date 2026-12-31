//! Builds the minimal DFA of a regular expression and prints it in the DOT format of Graphviz.
//!
//! ```text
//! cargo run --example regex_to_dot -- '(a|b)*abb' | dot -Tsvg > dfa.svg
//! ```

use std::{env, process};

use mata::alphabet::Ascii;
use mata::nfa::DotOptions;
use mata::regex;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(pattern) = env::args().nth(1) else {
        eprintln!("usage: regex_to_dot PATTERN");
        process::exit(2);
    };

    let dfa = regex::parse(&pattern)?.minimize();
    let options = DotOptions {
        uses_intervals: true,
        ..DotOptions::default()
    };

    let mut dot = String::new();
    dfa.write_dot(&Ascii, options, &mut dot)?;
    print!("{dot}");

    Ok(())
}
