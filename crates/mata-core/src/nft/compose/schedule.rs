//! The order in which a composition reads the levels of its operands.
//!
//! In a round, the levels of both operands are put into one list, the [`Schedule`]. The ways to compose follow it step
//! by step, and [`aligned_levels`] gives it to callers.

use std::iter;

use super::{Composition, CompositionError, check_levels};
use crate::Level;

/// One of the two transducers of a composition, or both of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operands {
    /// Both of them.
    Both,
    /// The left one.
    Left,
    /// The right one.
    Right,
}

impl Operands {
    pub(super) const ALL: [Operands; 3] = [Operands::Both, Operands::Left, Operands::Right];

    #[inline]
    pub(super) fn has_left(self) -> bool {
        self != Operands::Right
    }

    #[inline]
    pub(super) fn has_right(self) -> bool {
        self != Operands::Left
    }
}

/// A step of a round in which a composition reads all levels of both transducers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AlignedLevel {
    /// The transducers that read a symbol here.
    pub readers: Operands,
    /// The level of the left transducer here, which is the next one that it reads, or 0 after its last one.
    pub left: Level,
    /// The same for the right transducer.
    pub right: Level,
}

/// A step of a round through all levels of both operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    /// The operands that read a symbol here.
    pub(super) readers: Operands,
    /// The level of the left operand here, which is the next one that it reads, or 0 after its last one.
    pub(super) left: Level,
    /// The same for the right operand.
    pub(super) right: Level,
    /// The level of the result, unless this one is projected out.
    pub(super) result: Option<Level>,
    /// Whether the operands read a level together here or later.
    pub(super) is_common_ahead: bool,
    /// Whether the left operand reads a level here or later.
    pub(super) is_left_ahead: bool,
    /// The same for the right operand.
    pub(super) is_right_ahead: bool,
}

/// All steps of a round.
///
/// Before each pair of levels that the operands read together, the left operand reads its levels up to there and then
/// the right one does. After the last pair, they read the rest in the same order.
#[derive(Clone, Debug)]
pub(super) struct Schedule {
    pub(super) positions: Vec<Position>,
    /// For each level of the result its position.
    pub(super) kept: Vec<usize>,
    /// For each position and then for the end, the next one from there on that each of the [`Operands`] read.
    next: Vec<[usize; 3]>,
}

impl Schedule {
    /// The schedule of a composition that has been checked, for operands with these numbers of levels.
    pub(super) fn new([num_left, num_right]: [usize; 2], composition: Composition<'_>) -> Schedule {
        let mut schedule = Schedule {
            positions: Vec::with_capacity(num_left + (num_right - composition.left_levels.len())),
            kept: Vec::new(),
            next: Vec::new(),
        };

        let mut next_left = 0;
        let mut next_right = 0;

        let pairs = iter::zip(composition.left_levels, composition.right_levels)
            .map(|(left, right)| (left.index(), right.index()));

        for (left_end, right_end) in pairs.chain(iter::once((num_left, num_right))) {
            let alone = iter::repeat_n(Operands::Left, left_end - next_left)
                .chain(iter::repeat_n(Operands::Right, right_end - next_right));

            let is_common_ahead = left_end < num_left;
            let together = is_common_ahead.then_some(Operands::Both);

            for readers in alone.chain(together) {
                let is_kept = composition.keeps_levels || readers != Operands::Both;

                let result = is_kept.then(|| {
                    schedule.kept.push(schedule.positions.len());
                    Level::from_index(schedule.kept.len() - 1)
                });

                schedule.positions.push(Position {
                    readers,
                    left: Level::from_index(next_left % num_left),
                    right: Level::from_index(next_right % num_right),
                    result,
                    is_common_ahead,
                    is_left_ahead: next_left < num_left,
                    is_right_ahead: next_right < num_right,
                });

                next_left += usize::from(readers.has_left());
                next_right += usize::from(readers.has_right());
            }
        }

        schedule.next = vec![[schedule.positions.len(); 3]; schedule.positions.len() + 1];

        for (index, position) in schedule.positions.iter().enumerate().rev() {
            schedule.next[index] = schedule.next[index + 1];
            schedule.next[index][position.readers as usize] = index;
        }

        schedule
    }

    /// The number of positions.
    #[inline]
    pub(super) fn len(&self) -> usize {
        self.positions.len()
    }

    #[inline]
    pub(super) fn is_kept(&self, position: usize) -> bool {
        self.positions[position].result.is_some()
    }

    /// The first position from `position` on that exactly the given operands read, or the end.
    #[inline]
    pub(super) fn next_read_by(&self, readers: Operands, position: usize) -> usize {
        self.next[position][readers as usize]
    }

    /// The first position from `position` on that the result has too, or the end.
    pub(super) fn next_kept(&self, position: usize) -> usize {
        (position..self.len())
            .find(|&position| self.is_kept(position))
            .unwrap_or(self.len())
    }
}

/// The steps in which a [composition](crate::Nft::compose_with) reads the levels of its two transducers in one round.
///
/// The transducers have the given numbers of levels and read `left_levels` and `right_levels` together.
///
/// ```
/// use mata_core::nft::{aligned_levels, CompositionError, Operands};
/// use mata_core::Level;
///
/// let [first, second] = [0, 1].map(Level::new);
/// let steps = aligned_levels([2, 2], &[second], &[first])?;
/// let readers = steps.iter().map(|step| step.readers);
/// assert!(readers.eq([Operands::Left, Operands::Both, Operands::Right]));
/// # Ok::<(), CompositionError>(())
/// ```
///
/// # Errors
///
/// A [`CompositionError`] if there are no common levels or not equally many of both transducers, if they are not in
/// increasing order, if a transducer does not have one of them, or if there are more than
/// [`MAX_LEVELS`](Level::MAX_LEVELS) levels.
pub fn aligned_levels(
    num_levels: [usize; 2],
    left_levels: &[Level],
    right_levels: &[Level],
) -> Result<Vec<AlignedLevel>, CompositionError> {
    let composition = Composition {
        keeps_levels: true,
        ..Composition::new(left_levels, right_levels)
    };

    check_levels(num_levels, composition)?;
    let schedule = Schedule::new(num_levels, composition);
    let steps = schedule.positions.iter().map(|position| AlignedLevel {
        readers: position.readers,
        left: position.left,
        right: position.right,
    });

    Ok(steps.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels<const N: usize>(levels: [u32; N]) -> Vec<Level> {
        levels.map(Level::new).to_vec()
    }

    /// The operands, their levels and the level of the result at each position.
    fn positions(schedule: &Schedule) -> Vec<(Operands, u32, u32, Option<u32>)> {
        schedule
            .positions
            .iter()
            .map(|position| {
                (
                    position.readers,
                    position.left.into(),
                    position.right.into(),
                    position.result.map(u32::from),
                )
            })
            .collect()
    }

    fn schedule(num_levels: [usize; 2], left: &[Level], right: &[Level], keeps: bool) -> Schedule {
        let composition = Composition {
            keeps_levels: keeps,
            ..Composition::new(left, right)
        };

        Schedule::new(num_levels, composition)
    }

    #[test]
    fn order_of_levels() {
        use Operands::{Both, Left, Right};

        let (left, right) = (levels([2, 4]), levels([1, 2]));

        assert_eq!(
            positions(&schedule([5, 4], &left, &right, true)),
            [
                (Left, 0, 0, Some(0)),
                (Left, 1, 0, Some(1)),
                (Right, 2, 0, Some(2)),
                (Both, 2, 1, Some(3)),
                (Left, 3, 2, Some(4)),
                (Both, 4, 2, Some(5)),
                (Right, 0, 3, Some(6)),
            ]
        );

        let projected = schedule([5, 4], &left, &right, false);
        assert_eq!(projected.kept, [0, 1, 2, 4, 6]);

        assert_eq!(
            positions(&projected),
            [
                (Left, 0, 0, Some(0)),
                (Left, 1, 0, Some(1)),
                (Right, 2, 0, Some(2)),
                (Both, 2, 1, None),
                (Left, 3, 2, Some(3)),
                (Both, 4, 2, None),
                (Right, 0, 3, Some(4)),
            ]
        );

        assert_eq!(
            positions(&schedule([1, 1], &levels([0]), &levels([0]), true)),
            [(Both, 0, 0, Some(0))]
        );
    }

    #[test]
    fn what_lies_ahead() {
        for (num_left, num_right, left, right) in [
            (5, 4, levels([2, 4]), levels([1, 2])),
            (3, 3, levels([0]), levels([0])),
            (3, 3, levels([2]), levels([2])),
            (2, 2, levels([0, 1]), levels([0, 1])),
            (1, 4, levels([0]), levels([2])),
        ] {
            for keeps_levels in [false, true] {
                let schedule = schedule([num_left, num_right], &left, &right, keeps_levels);
                let len = schedule.len();
                assert_eq!(len, num_left + num_right - left.len());

                for (index, position) in schedule.positions.iter().enumerate() {
                    let next = |is_wanted: &dyn Fn(&Position) -> bool| {
                        (index..len)
                            .find(|&other| is_wanted(&schedule.positions[other]))
                            .unwrap_or(len)
                    };

                    for operands in Operands::ALL {
                        assert_eq!(
                            schedule.next_read_by(operands, index),
                            next(&|other| other.readers == operands)
                        );
                    }

                    assert_eq!(
                        schedule.next_kept(index),
                        next(&|other| other.result.is_some())
                    );

                    assert_eq!(
                        position.is_common_ahead,
                        next(&|other| other.readers == Operands::Both) < len
                    );
                    assert_eq!(
                        position.is_left_ahead,
                        next(&|other| other.readers.has_left()) < len
                    );
                    assert_eq!(
                        position.is_right_ahead,
                        next(&|other| other.readers.has_right()) < len
                    );
                }

                assert_eq!(schedule.next_kept(len), len);
            }
        }
    }
}
