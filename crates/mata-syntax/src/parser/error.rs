//! The error of reading the `.mata` format.

use mata_types::alphabet::AlphabetError;
use mata_types::{Level, LevelError};

use super::{AutomatonKind, LabelError};

/// Error from reading the `.mata` format.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ParseError {
    /// A section does not start with a type line.
    #[error("expecting automaton type (@TYPE), got \"{line}\" instead")]
    MissingType {
        /// The line found in place of the type line.
        line: String,
    },
    /// A type line goes on after the type.
    #[error("invalid trailing characters \"{rest}\" on the line \"{line}\"")]
    AfterType {
        /// The text after the type.
        rest: String,
        /// The whole line.
        line: String,
    },
    /// A quoted token without its closing quote.
    #[error("missing ending quotes: {token}")]
    UnclosedQuotes {
        /// The token.
        token: String,
    },
    /// A quote inside a token or right before one.
    #[error("misplaced quotes: {before}_\"_{after}")]
    MisplacedQuotes {
        /// The token up to the quote.
        before: String,
        /// The rest of the line.
        after: String,
    },
    /// The character `@` or `%` inside a token.
    #[error("misplaced character '{character}' in string \"{text}\"")]
    MisplacedCharacter {
        /// The character.
        character: char,
        /// The line from the start of the token on.
        text: String,
    },
    /// A token that starts with `@` after the first token of a line.
    #[error("invalid position of @TYPE: {line}")]
    MisplacedType {
        /// The line.
        line: String,
    },
    /// A token that starts with `%` after the first token of a line.
    #[error("invalid position of %KEY: {line}")]
    MisplacedKey {
        /// The line.
        line: String,
    },
    /// The character `%` without a key after it.
    #[error("%KEY name missing: {line}")]
    EmptyKey {
        /// The line.
        line: String,
    },
    /// A line that ends with a backslash, without another line in its section that goes on with it.
    #[error("missing the line that continues \"{line}\"")]
    MissingContinuation {
        /// The line, without the backslash.
        line: String,
    },
    /// A section whose type is not that of an automaton.
    #[error("Unknown automaton type '{kind}'; expected type to contain one of: NFA, NFT")]
    UnknownKind {
        /// The type.
        kind: String,
    },
    /// An unknown suffix of the type of an automaton.
    #[error("Unknown alphabet type '{suffix}'; expected one of: bits, explicit, intervals")]
    UnknownAlphabet {
        /// The suffix.
        suffix: String,
    },
    /// A known key with a wrong ending. Other unknown keys are ignored.
    #[error("Unknown key '%{key}'; expected '%{known}'")]
    MisspelledKey {
        /// The key.
        key: String,
        /// The known key that it starts with.
        known: &'static str,
    },
    /// An unknown suffix of a key such as `%States-auto`.
    #[error("Unknown naming type '{suffix}'; expected one of: auto, enum, marked, chars, utf")]
    UnknownNaming {
        /// The suffix.
        suffix: String,
    },
    /// The names of states are recognized automatically together with other names.
    #[error("Only one of nodes, symbols and states could be specified automatically")]
    AmbiguousNaming,
    /// A token that is not a state, a node or a symbol.
    #[error("Unknown token {token}")]
    UnknownToken {
        /// The token.
        token: String,
    },
    /// A transition of a single token.
    #[error("Malformed transition {line}: expected at least 2 tokens, got {num_tokens}")]
    ShortTransition {
        /// The tokens of the transition.
        line: String,
        /// Their number.
        num_tokens: usize,
    },
    /// A transition that is not a source, a symbol and a target.
    #[error(
        "Malformed explicit {kind} transition {line}: expected exactly 3 tokens (state, symbol, state), got {num_tokens}"
    )]
    ExplicitTransition {
        /// The kind of the automaton.
        kind: AutomatonKind,
        /// The tokens of the transition.
        line: String,
        /// Their number.
        num_tokens: usize,
    },
    /// A transition that is not a source, a formula over symbols and a target.
    #[error("Malformed transition from '{state}': expected a symbol formula and a target state")]
    MalformedTransition {
        /// The source of the transition.
        state: String,
    },
    /// An operator in place of the source or the symbol of a transition.
    #[error(
        "Malformed explicit {kind} transition {line}: '{operator}' is an operator, not a state or a symbol"
    )]
    OperatorInTransition {
        /// The kind of the automaton.
        kind: AutomatonKind,
        /// The tokens of the transition.
        line: String,
        /// The operator.
        operator: String,
    },
    /// A closing parenthesis too many.
    #[error("Unbalanced parentheses: ')' without a matching '('")]
    UnmatchedClosing,
    /// An opening parenthesis too many.
    #[error("Unbalanced parentheses: '(' without a matching ')'")]
    UnmatchedOpening,
    /// A negation of nothing.
    #[error("Malformed formula: '!' without an operand")]
    MissingOperand,
    /// A binary operator without two operands.
    #[error("Malformed formula: '{operator}' needs two operands")]
    MissingOperands {
        /// The operator.
        operator: String,
    },
    /// A parenthesis in place of the target of a transition.
    #[error("Malformed formula: unexpected '{token}'")]
    UnexpectedToken {
        /// The parenthesis.
        token: String,
    },
    /// Two operands next to each other.
    #[error("Malformed formula: operands without an operator between them")]
    MissingOperator,
    /// A formula of the final states that is of no supported form.
    #[error(
        "Unsupported formula of the final states '{formula}'; expected a list of states, a conjunction of negated states, or a constant"
    )]
    UnsupportedFinal {
        /// The formula.
        formula: String,
    },
    /// A text that has to be one automaton but has another number of sections.
    #[error("The number of sections in the input file is '{num_sections}'. Required is '1'.")]
    SectionCount {
        /// The number of sections.
        num_sections: usize,
    },
    /// A section of another type where an automaton of a kind has to be.
    #[error("The type of input automaton is '{kind}'. Required is '{required}'")]
    WrongKind {
        /// The type.
        kind: String,
        /// The type, or the start of it, that has to be there.
        required: &'static str,
    },
    /// A transducer whose symbols are not names, such as `NFT-bits`.
    #[error("construct: expecting type \"NFT\"")]
    UnsupportedNft,
    /// A transition of a transducer without a symbol.
    #[error("Epsilon transitions not supported: {line}")]
    MissingSymbol {
        /// The tokens of the transition.
        line: String,
    },
    /// A transition of a transducer that is not a source, a symbol and a target.
    #[error("Invalid transition: {line}")]
    InvalidTransition {
        /// The tokens of the transition.
        line: String,
    },
    /// An operator in place of a label of a transition over intervals.
    #[error("Invalid transition, an operator is no label: {line}")]
    OperatorAsLabel {
        /// The tokens of the transition.
        line: String,
    },
    /// Labels of a transition over intervals with something else than `|` between them.
    #[error("Invalid transition, labels are joined by '|': {line}")]
    LabelSeparator {
        /// The tokens of the transition.
        line: String,
    },
    /// A malformed label of a transition over intervals.
    #[error(transparent)]
    Label(#[from] LabelError),
    /// A value of the key `%Levels` with more than one colon.
    #[error("Bad format of levels: too many colons in {value}")]
    LevelColons {
        /// The value.
        value: String,
    },
    /// A level that is not a number.
    #[error("Bad format of levels: unsupported level {level}")]
    NotALevel {
        /// The text in place of the level.
        level: String,
    },
    /// A level that no transducer can have.
    #[error("Bad format of levels: level {level} is out of range.")]
    LevelOutOfRange {
        /// The level.
        level: String,
    },
    /// A state with two different levels.
    #[error("Bad format of levels: state {state} has the levels {} and {}", .levels[0], .levels[1])]
    SeveralLevels {
        /// The name of the state.
        state: String,
        /// The two levels.
        levels: [Level; 2],
    },
    /// The key `%LevelsNum` without a value.
    #[error("LevelsNum has to be specified.")]
    MissingLevelsNum,
    /// The key `%LevelsNum` with several values.
    #[error("Only one LevelsNum can be specified.")]
    SeveralLevelsNum,
    /// The key `%LevelsNum` with something else than a number of levels that a transducer can have.
    #[error(
        "LevelsNum has to be a number from 1 to {}, not {value}.",
        Level::MAX_LEVELS
    )]
    WrongLevelsNum {
        /// The value.
        value: String,
    },
    /// The levels of a transducer break a rule.
    #[error(transparent)]
    Level(#[from] LevelError),
    /// The states do not fit the type that numbers them.
    #[error("the automaton has more states than the state type can number")]
    TooManyStates,
    /// The alphabet has no symbol for a name.
    #[error(transparent)]
    Alphabet(#[from] AlphabetError),
    /// The formulas over bits need larger diagrams than the reader may make.
    #[error("the Boolean functions need more than {max_nodes} BDD nodes")]
    TooManyNodes {
        /// The largest number of nodes of all diagrams together.
        max_nodes: usize,
    },
    /// The formulas over bits split the vectors into more minterms than the reader may make.
    #[error("the Boolean functions have more than {max_minterms} minterms in total")]
    TooManyMinterms {
        /// The largest number of minterms of all formulas, where a minterm counts once for each of its formulas.
        max_minterms: usize,
    },
}
