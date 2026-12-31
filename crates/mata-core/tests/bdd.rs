//! Binary decision diagrams.

use mata_core::bdd::{Bdd, BddError, BddManager};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

#[test]
fn constants() -> Result<(), BddError> {
    let mut bdds = BddManager::new();
    let x = bdds.new_var()?;
    assert!(Bdd::ONE.is_one() && !Bdd::ONE.is_zero());
    assert!(Bdd::ZERO.is_zero() && !Bdd::ZERO.is_one());
    assert_eq!(!Bdd::ONE, Bdd::ZERO);
    assert_eq!(bdds.and(Bdd::ONE, x)?, x);
    assert_eq!(bdds.and(x, Bdd::ZERO)?, Bdd::ZERO);
    assert_eq!(bdds.or(x, Bdd::ZERO)?, x);
    assert_eq!(bdds.or(Bdd::ONE, x)?, Bdd::ONE);

    Ok(())
}

#[test]
fn equal_functions() -> Result<(), BddError> {
    let mut bdds = BddManager::new();
    let x = bdds.new_var()?;
    let y = bdds.new_var()?;
    let z = bdds.new_var()?;
    let xy = bdds.and(x, y)?;
    let xz = bdds.and(x, z)?;
    let y_or_z = bdds.or(y, z)?;

    assert_ne!(x, y);
    assert_eq!(bdds.and(y, x)?, xy);
    assert_eq!(bdds.or(!x, !y)?, !xy);
    assert_eq!(bdds.or(xy, xz)?, bdds.and(x, y_or_z)?);
    assert_eq!(!!x, x);

    Ok(())
}

#[test]
fn values_and_size() -> Result<(), BddError> {
    let mut bdds = BddManager::new();
    let x = bdds.new_var()?;
    let y = bdds.new_var()?;
    let xy = bdds.and(x, y)?;
    assert!(bdds.is_satisfied(xy, &[true, true]));
    assert!(!bdds.is_satisfied(xy, &[true, false]));
    assert!(!bdds.is_satisfied(xy, &[true]));
    assert!(bdds.is_satisfied(!xy, &[]));
    assert_eq!(bdds.num_nodes(Bdd::ZERO), 1);
    assert_eq!(bdds.num_nodes(x), 2);
    assert_eq!(bdds.num_nodes(!xy), 3);

    Ok(())
}

#[test]
fn too_many_nodes() -> Result<(), BddError> {
    let too_many = BddError::TooManyNodes { max_nodes: 4 };
    let mut bdds = BddManager::new().with_max_nodes(4);
    assert_eq!(bdds.max_nodes(), 4);

    let x = bdds.new_var()?;
    let y = bdds.new_var()?;
    let both = bdds.and(x, y)?;

    // Functions that are there need no new node.
    assert_eq!(bdds.or(x, y), Err(too_many));
    assert_eq!(bdds.or(x, y), Err(too_many));
    assert_eq!(bdds.new_var(), Err(too_many));
    assert_eq!(bdds.and(y, x), Ok(both));
    assert_eq!(bdds.or(!x, !y), Ok(!both));
    assert_eq!(bdds.and(both, !y), Ok(Bdd::ZERO));
    assert!(bdds.is_subset(both, x));

    // The variables that found no room do not count.
    let mut bdds = bdds.with_max_nodes(5);
    let z = bdds.new_var()?;
    assert!(bdds.is_satisfied(z, &[false, false, true]));

    assert_eq!(
        too_many.to_string(),
        "the Boolean functions need more than 4 BDD nodes"
    );

    Ok(())
}

/// Compares the operations with those on truth tables, which have a bit for each assignment. An operation that needs
/// too many nodes changes nothing for the next ones.
#[test]
fn random_functions() -> Result<(), BddError> {
    const NUM_VARIABLES: u32 = 6;

    for seed in 0..50 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut bdds = BddManager::new().with_max_nodes(rng.random_range(10..200));
        let mut functions = vec![(Bdd::ONE, u64::MAX)];

        for variable in 0..NUM_VARIABLES {
            let table = (0..64)
                .filter(|assignment| assignment >> variable & 1 == 1)
                .fold(0, |table, assignment| table | 1 << assignment);

            functions.push((bdds.new_var()?, table));
        }

        for _ in 0..100 {
            let (lhs, lhs_table) = functions[rng.random_range(0..functions.len())];
            let (rhs, rhs_table) = functions[rng.random_range(0..functions.len())];
            assert_eq!(bdds.is_subset(lhs, rhs), lhs_table & !rhs_table == 0);
            assert_eq!(bdds.is_disjoint(lhs, rhs), lhs_table & rhs_table == 0);
            assert_eq!(lhs == rhs, lhs_table == rhs_table);

            let (result, table) = match rng.random_range(0..3) {
                0 => (bdds.and(lhs, rhs), lhs_table & rhs_table),
                1 => (bdds.or(lhs, rhs), lhs_table | rhs_table),
                _ => (Ok(!lhs), !lhs_table),
            };

            functions.extend(result.map(|bdd| (bdd, table)));
        }

        for (bdd, table) in functions {
            for assignment in 0..64 {
                let values = std::array::from_fn::<_, { NUM_VARIABLES as usize }, _>(|variable| {
                    assignment >> variable & 1 == 1
                });
                assert_eq!(
                    bdds.is_satisfied(bdd, &values),
                    table >> assignment & 1 == 1
                );
            }
        }
    }

    Ok(())
}

#[test]
fn many_variables() -> Result<(), BddError> {
    const NUM_VARIABLES: usize = 200_000;

    let mut bdds = BddManager::new();
    let mut variables = Vec::new();
    for _ in 0..NUM_VARIABLES {
        variables.push(bdds.new_var()?);
    }

    let conjunction = |bdds: &mut BddManager, variables: &[Bdd]| {
        let mut variables = variables.iter().rev();
        variables.try_fold(Bdd::ONE, |rest, &variable| bdds.and(variable, rest))
    };
    let evens = variables.iter().copied().step_by(2).collect::<Vec<_>>();
    let odds = variables
        .iter()
        .copied()
        .skip(1)
        .step_by(2)
        .collect::<Vec<_>>();

    let evens = conjunction(&mut bdds, &evens)?;
    let odds = conjunction(&mut bdds, &odds)?;
    let all = conjunction(&mut bdds, &variables)?;

    assert!(!bdds.is_disjoint(evens, odds));
    assert_eq!(bdds.and(evens, odds)?, all);
    assert_eq!(bdds.num_nodes(all), NUM_VARIABLES + 1);

    Ok(())
}
