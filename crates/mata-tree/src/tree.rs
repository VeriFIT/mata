//! Ranked trees and the ranks of their symbols.

use std::fmt;
use std::iter::{self, Map};

use indexmap::{IndexMap, map};
use mata_core::{Alphabet, LimitExceeded, Limits, Symbol};
use rustc_hash::FxBuildHasher;
use thiserror::Error;

/// Error from a list of nodes that is not a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("the nodes are not those of one tree in postorder")]
pub struct NotATree;

/// A symbol with its rank, the number of children of a node that has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RankedSymbol {
    /// The symbol.
    pub symbol: Symbol,
    /// The rank.
    pub rank: usize,
}

impl RankedSymbol {
    /// The symbol `symbol` with the rank `rank`.
    #[inline]
    #[must_use]
    pub fn new(symbol: impl Into<Symbol>, rank: usize) -> RankedSymbol {
        RankedSymbol {
            symbol: symbol.into(),
            rank,
        }
    }
}

/// For symbols written by hand, such as `('f', 2)`.
impl<S: Into<Symbol>> From<(S, usize)> for RankedSymbol {
    fn from((symbol, rank): (S, usize)) -> RankedSymbol {
        RankedSymbol::new(symbol, rank)
    }
}

/// A tree whose nodes have symbols. The order of the children matters.
///
/// The nodes are in one vector, so even a tree with long branches is built, read and dropped without recursion.
///
/// ```
/// use mata_tree::Tree;
///
/// let [f, a, b] = [0_u32, 1, 2];
/// let inner = Tree::new(f, [Tree::leaf(b), Tree::leaf(a)]);
/// let tree = Tree::new(f, [Tree::leaf(a), inner]);
///
/// assert_eq!(tree.to_string(), "0(1, 0(2, 1))");
/// assert_eq!(tree.nodes().len(), 5);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tree {
    /// The nodes in postorder.
    nodes: Vec<RankedSymbol>,
}

impl Tree {
    /// The tree with a root that has the symbol `symbol` and the given children, from left to right.
    #[must_use]
    pub fn new(symbol: impl Into<Symbol>, children: impl IntoIterator<Item = Tree>) -> Tree {
        let mut nodes = Vec::new();
        let mut rank = 0;

        for child in children {
            if nodes.is_empty() {
                nodes = child.nodes;
            } else {
                nodes.extend(child.nodes);
            }

            rank += 1;
        }

        nodes.push(RankedSymbol::new(symbol, rank));

        Tree { nodes }
    }

    /// The tree with a single node.
    #[must_use]
    pub fn leaf(symbol: impl Into<Symbol>) -> Tree {
        Tree::new(symbol, [])
    }

    /// The tree with the given nodes in postorder, where every node comes right after its last child.
    ///
    /// ```
    /// use mata_tree::{NotATree, Tree};
    ///
    /// let [f, a] = [('f', 2), ('a', 0)];
    ///
    /// let tree = Tree::from_postorder([a, a, f])?;
    /// assert_eq!(tree, Tree::new('f', [Tree::leaf('a'), Tree::leaf('a')]));
    /// assert_eq!(Tree::from_postorder([a, f, a]), Err(NotATree));
    /// # Ok::<(), NotATree>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotATree`] if a node has fewer children before it than its rank, or if there is not exactly one root.
    pub fn from_postorder(
        nodes: impl IntoIterator<Item: Into<RankedSymbol>>,
    ) -> Result<Tree, NotATree> {
        let nodes = nodes
            .into_iter()
            .map(Into::into)
            .collect::<Vec<RankedSymbol>>();

        let num_roots = nodes.iter().try_fold(0_usize, |num_roots, node| {
            num_roots.checked_sub(node.rank).map(|rest| rest + 1)
        });

        if num_roots == Some(1) {
            Ok(Tree { nodes })
        } else {
            Err(NotATree)
        }
    }

    /// The tree that unfolds from `root`, unless it has more nodes than `limits` allow.
    ///
    /// `node_of` gives the symbol of a node and the items that its children unfold from.
    pub(crate) fn unfold<'a, T: Copy + 'a>(
        root: T,
        node_of: impl Fn(T) -> (Symbol, &'a [T]),
        limits: &Limits,
    ) -> Result<Tree, LimitExceeded> {
        let mut stack = vec![root];

        // From the last to the first node, where the last child comes right after its parent.
        let nodes = iter::from_fn(|| {
            let (symbol, children) = node_of(stack.pop()?);
            stack.extend_from_slice(children);

            Some(RankedSymbol::new(symbol, children.len()))
        });

        let mut nodes = limits.collect_nodes(nodes)?;
        nodes.reverse();

        Ok(Tree { nodes })
    }

    /// The nodes in postorder, with the root as the last one.
    #[must_use]
    pub fn nodes(&self) -> &[RankedSymbol] {
        &self.nodes
    }

    /// Displays the tree with names where `alphabet` has them and numbers otherwise.
    ///
    /// ```
    /// use mata_tree::Tree;
    /// use mata_core::{Alphabet, AlphabetError};
    ///
    /// let alphabet = Alphabet::from_names(["and", "not", "x"])?;
    /// let [and, not, x] = [0_u32, 1, 2];
    /// let tree = Tree::new(and, [Tree::leaf(x), Tree::new(not, [Tree::leaf(x)])]);
    ///
    /// assert_eq!(tree.display(&alphabet).to_string(), "and(x, not(x))");
    /// assert_eq!(tree.to_string(), "0(2, 1(2))");
    /// # Ok::<(), AlphabetError>(())
    /// ```
    pub fn display<'a>(&'a self, alphabet: &'a Alphabet) -> DisplayTree<'a> {
        DisplayTree {
            tree: self,
            alphabet,
        }
    }
}

/// A piece of a printed tree.
#[derive(Clone, Copy, Debug)]
enum Text {
    Leaf(Symbol),
    Open(Symbol),
    Separator,
    Close,
}

impl Tree {
    /// Writes the tree as a term, with the symbols by `write_symbol`.
    fn write(
        &self,
        f: &mut fmt::Formatter<'_>,
        write_symbol: impl Fn(Symbol, &mut fmt::Formatter<'_>) -> fmt::Result,
    ) -> fmt::Result {
        let mut tokens = Vec::with_capacity(2 * self.nodes.len());
        // The nodes whose children are being read, with the number of children to the left.
        let mut parents = Vec::new();

        // The text from the end to the start, so that every node comes right after the end of its last child.
        for node in self.nodes.iter().rev() {
            if node.rank > 0 {
                tokens.push(Text::Close);
                parents.push(*node);

                continue;
            }

            tokens.push(Text::Leaf(node.symbol));

            while let Some(parent) = parents.last_mut() {
                parent.rank -= 1;

                if parent.rank > 0 {
                    tokens.push(Text::Separator);
                    break;
                }

                tokens.push(Text::Open(parent.symbol));
                parents.pop();
            }
        }

        for token in tokens.iter().rev() {
            match *token {
                Text::Leaf(symbol) => write_symbol(symbol, f)?,
                Text::Open(symbol) => {
                    write_symbol(symbol, f)?;
                    f.write_str("(")?;
                }
                Text::Separator => f.write_str(", ")?,
                Text::Close => f.write_str(")")?,
            }
        }

        Ok(())
    }
}

/// Prints the tree as a term with the numbers of the symbols, such as `0(1, 1)`.
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, |symbol, f| write!(f, "{symbol}"))
    }
}

/// Prints a tree with the names of its symbols. It is made by [`display`](Tree::display).
#[derive(Clone, Copy, Debug)]
#[must_use = "an adapter does nothing until it is formatted"]
pub struct DisplayTree<'a> {
    tree: &'a Tree,
    alphabet: &'a Alphabet,
}

impl fmt::Display for DisplayTree<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.tree
            .write(f, |symbol, f| match self.alphabet.name(symbol) {
                Some(name) => f.write_str(name),
                None => write!(f, "{symbol}"),
            })
    }
}

/// Error from a second rank for a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RankError {
    /// A symbol of an automaton.
    #[error("ranked alphabet: symbol {} has arity {known}, not {}", symbol.symbol.value(), symbol.rank)]
    Symbol {
        /// The symbol with the new rank.
        symbol: RankedSymbol,
        /// The rank that it has already.
        known: usize,
    },
    /// A symbol that a transducer reads or writes.
    #[error("tree transducer rule rank disagrees with its ranked alphabet")]
    Transducer {
        /// The symbol with the new rank.
        symbol: RankedSymbol,
        /// The rank that it has already.
        known: usize,
    },
}

/// Symbols with one rank each.
///
/// ```
/// use mata_tree::{RankError, RankedAlphabet};
///
/// let mut alphabet = RankedAlphabet::from_symbols([('f', 2), ('a', 0)])?;
/// assert_eq!(alphabet.rank('f'), Some(2));
/// assert_eq!(alphabet.insert(('a', 0)), Ok(false));
/// assert!(alphabet.insert(('a', 1)).is_err());
/// # Ok::<(), RankError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RankedAlphabet {
    ranks: IndexMap<Symbol, usize, FxBuildHasher>,
}

impl RankedAlphabet {
    /// An alphabet without symbols.
    #[must_use]
    pub fn new() -> RankedAlphabet {
        RankedAlphabet::default()
    }

    /// The alphabet with the given symbols, each of which may be there several times.
    ///
    /// # Errors
    ///
    /// [`Symbol`](RankError::Symbol) if a symbol has two ranks.
    pub fn from_symbols(
        symbols: impl IntoIterator<Item: Into<RankedSymbol>>,
    ) -> Result<RankedAlphabet, RankError> {
        let mut alphabet = RankedAlphabet::new();

        for symbol in symbols {
            alphabet.insert(symbol)?;
        }

        Ok(alphabet)
    }

    /// Adds a symbol and says whether it is new.
    ///
    /// # Errors
    ///
    /// [`Symbol`](RankError::Symbol) if the symbol has another rank already.
    #[inline]
    pub fn insert(&mut self, symbol: impl Into<RankedSymbol>) -> Result<bool, RankError> {
        let symbol = symbol.into();

        match self.rank(symbol.symbol) {
            Some(known) if known == symbol.rank => Ok(false),
            Some(known) => Err(RankError::Symbol { symbol, known }),
            None => {
                self.ranks.insert(symbol.symbol, symbol.rank);
                Ok(true)
            }
        }
    }

    /// The rank of `symbol` if the alphabet has it.
    #[inline]
    #[must_use]
    pub fn rank(&self, symbol: impl Into<Symbol>) -> Option<usize> {
        self.ranks.get(&symbol.into()).copied()
    }

    /// The number of symbols.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ranks.len()
    }

    /// Whether the alphabet has no symbols.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranks.is_empty()
    }

    /// The symbols in the order in which they were added.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = RankedSymbol> + Clone {
        self.into_iter()
    }
}

impl<'a> IntoIterator for &'a RankedAlphabet {
    type Item = RankedSymbol;
    type IntoIter = Map<map::Iter<'a, Symbol, usize>, fn((&'a Symbol, &'a usize)) -> RankedSymbol>;

    fn into_iter(self) -> Self::IntoIter {
        self.ranks
            .iter()
            .map(|(&symbol, &rank)| RankedSymbol { symbol, rank })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_trees() {
        let [f, g, a] = [0, 1, 2].map(Symbol::new);
        let leaf = Tree::leaf(a);
        let unary = Tree::new(g, [Tree::new(g, [leaf.clone()])]);
        assert_eq!(leaf.to_string(), "2");
        assert_eq!(unary.to_string(), "1(1(2))");

        let tree = Tree::new(f, [unary, leaf.clone(), Tree::new(f, [leaf.clone(), leaf])]);
        assert_eq!(tree.to_string(), "0(1(1(2)), 2, 0(2, 2))");

        // The symbol of the leaves has no name.
        let mut alphabet = Alphabet::from_names(["f", "say \"g\""]).unwrap();
        alphabet.insert(a).unwrap();
        assert_eq!(
            tree.display(&alphabet).to_string(),
            "f(say \"g\"(say \"g\"(2)), 2, f(2, 2))"
        );
    }

    #[test]
    fn postorder() {
        let node = |rank| RankedSymbol::new(0_u32, rank);

        for (ranks, is_tree) in [
            (&[][..], false),
            (&[0], true),
            (&[1], false),
            (&[0, 0], false),
            (&[0, 0, 2], true),
            (&[0, 1, 0, 2], true),
            (&[0, 2, 0], false),
            (&[0, 0, 1], false),
        ] {
            let nodes = ranks.iter().copied().map(node).collect::<Vec<_>>();
            let tree = Tree::from_postorder(nodes.clone());
            assert_eq!(tree.is_ok(), is_tree, "{ranks:?}");

            if let Ok(tree) = tree {
                assert_eq!(tree.nodes(), nodes);
            }
        }
    }
}
