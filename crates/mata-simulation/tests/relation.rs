//! Operations of relations given by a bit per pair.

use mata_simulation::{BinaryRelation, EquivalenceClasses, Lts, Relation, Simulation};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

/// Sizes around the borders of 64-bit words.
const SIZES: [usize; 8] = [0, 1, 5, 63, 64, 65, 128, 131];

fn random(rng: &mut Xoshiro256PlusPlus, size: usize) -> (BinaryRelation, Vec<Vec<bool>>) {
    let rows: Vec<Vec<bool>> = (0..size)
        .map(|_| (0..size).map(|_| rng.random_ratio(1, 3)).collect())
        .collect();

    let mut relation = BinaryRelation::new(size, rng.random_ratio(1, 2));

    for (row, columns) in rows.iter().enumerate() {
        for (column, &value) in columns.iter().enumerate() {
            relation.set(row, column, value);
        }
    }

    (relation, rows)
}

fn rows(relation: &BinaryRelation) -> Vec<Vec<bool>> {
    (0..relation.num_elements())
        .map(|row| {
            (0..relation.num_elements())
                .map(|column| relation.get(row, column))
                .collect()
        })
        .collect()
}

#[test]
fn all_pairs_or_none() {
    for size in SIZES {
        let all = BinaryRelation::new(size, true);
        assert_eq!(rows(&all), vec![vec![true; size]; size]);
        assert_eq!(all.iter().count(), size * size);

        let none = BinaryRelation::new(size, false);
        assert_eq!(rows(&none), vec![vec![false; size]; size]);
        assert_eq!(none.iter().count(), 0);
    }

    assert_eq!(BinaryRelation::default(), BinaryRelation::new(0, false));
}

#[test]
fn set_get_and_iterate() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(5);

    for size in SIZES {
        let (relation, expected) = random(&mut rng, size);
        assert_eq!(rows(&relation), expected);

        let pairs: Vec<(usize, usize)> = (0..size)
            .flat_map(|row| (0..size).map(move |column| (row, column)))
            .filter(|&(row, column)| expected[row][column])
            .collect();

        assert_eq!(relation.iter().collect::<Vec<_>>(), pairs);

        for (row, columns) in expected.iter().enumerate() {
            let is_related = relation.is_related_to(row);
            assert!((0..size).all(|column| is_related(column) == columns[column]));

            let columns: Vec<usize> = (0..size).filter(|&column| columns[column]).collect();
            assert_eq!(relation.row(row).collect::<Vec<_>>(), columns);
        }
    }
}

#[test]
fn numbers_that_are_no_elements() {
    let bits = BinaryRelation::new(3, true);
    let no_transitions: [(u16, u8, u16); 0] = [];
    let blocks = Lts::new(3, no_transitions).block_simulation(|_| ());
    assert_eq!(BinaryRelation::from(&blocks), bits);

    for relation in [
        Simulation::States(bits.clone()),
        Simulation::Blocks(blocks.clone()),
    ] {
        assert!(relation.get(2, 2));
        // The column 64 has the first bit in a word that the relation does not have.
        for (row, column) in [
            (1, 3),
            (3, 1),
            (3, 3),
            (1, 64),
            (64, 1),
            (usize::MAX, 1),
            (usize::MAX, usize::MAX),
        ] {
            assert!(!relation.get(row, column));
            assert!(!relation.is_related_to(row)(column));
            assert!(!bits.is_related_to(row)(column));
        }
    }

    assert_eq!(bits.row(3).count(), 0);
    assert!(!bits.is_symmetric_at(1, 3));
    assert_eq!(
        [2, 3].map(|element| blocks.block_of(element)),
        [Some(0), None]
    );
}

#[test]
fn transposed_and_symmetric() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(8);

    for size in SIZES {
        let (relation, expected) = random(&mut rng, size);
        let transposed = relation.transposed();
        let symmetric: Vec<Vec<bool>> = (0..size)
            .map(|row| {
                (0..size)
                    .map(|column| relation.is_symmetric_at(row, column))
                    .collect()
            })
            .collect();

        for row in 0..size {
            for column in 0..size {
                assert_eq!(transposed.get(column, row), expected[row][column]);
                assert_eq!(
                    symmetric[row][column],
                    expected[row][column] && expected[column][row]
                );
            }
        }
    }
}

#[test]
fn equivalence_classes() {
    let relation = BinaryRelation::new(3, true);
    let all = EquivalenceClasses {
        class_of: vec![0, 0, 0],
        heads: vec![0],
    };
    assert_eq!(relation.equivalence_classes(), all);

    // An element is its own head even if it is not related to itself.
    let mut relation = BinaryRelation::new(4, false);
    let none = EquivalenceClasses {
        class_of: vec![0, 1, 2, 3],
        heads: vec![0, 1, 2, 3],
    };
    assert_eq!(relation.equivalence_classes(), none);

    // 1 is related to 3 in both directions, and 0 to 2 only in one.
    for (row, column) in [(1, 3), (3, 1), (0, 2)] {
        relation.set(row, column, true);
    }

    let one_pair = EquivalenceClasses {
        class_of: vec![0, 1, 2, 1],
        heads: vec![0, 1, 2],
    };
    assert_eq!(relation.equivalence_classes(), one_pair);
    assert_eq!(relation.symmetric_quotient_projection(), [0, 1, 2, 1]);
}

#[test]
fn projections_of_random_equivalences() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(9);

    for size in SIZES {
        let class_of: Vec<usize> = (0..size).map(|_| rng.random_range(0..=size / 4)).collect();
        let mut relation = BinaryRelation::new(size, false);

        for row in 0..size {
            for column in 0..size {
                relation.set(row, column, class_of[row] == class_of[column]);
            }
        }

        let least: Vec<usize> = (0..size)
            .map(|element| {
                (0..size)
                    .find(|&other| class_of[other] == class_of[element])
                    .unwrap()
            })
            .collect();

        assert_eq!(relation.symmetric_quotient_projection(), least);

        let classes = relation.equivalence_classes();
        let heads: Vec<usize> = classes
            .class_of
            .iter()
            .map(|&class| classes.heads[class])
            .collect();

        assert_eq!(heads, least);
    }
}
