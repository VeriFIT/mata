//! Automata in the data model of [`serde`].

use serde::de::Error;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Automaton, Delta, Key, State, TooManyStates, Transition};

/// What the serialized form of an automaton has.
#[derive(Deserialize)]
#[serde(rename = "Nfa")]
struct Parts<K> {
    num_states: usize,
    initial: Vec<State>,
    #[serde(rename = "final")]
    finals: Vec<State>,
    transitions: Vec<Transition<K>>,
}

struct Transitions<'a, K: Key>(&'a Delta<K>);

impl<K: Key + Serialize> Serialize for Transitions<'_, K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.transitions())
    }
}

/// Serializes the number of states, the initial and the final states in increasing order, and the transitions ordered
/// by their sources.
impl<K: Key + Serialize> Serialize for Automaton<K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut parts = serializer.serialize_struct("Nfa", 4)?;
        parts.serialize_field("num_states", &self.num_states())?;
        parts.serialize_field("initial", &self.initial.to_sorted())?;
        parts.serialize_field("final", &self.finals.to_sorted())?;
        parts.serialize_field("transitions", &Transitions(&self.delta))?;

        parts.end()
    }
}

/// A state that is not below the number of states is an error, and so is a number of states that the memory has no room
/// for.
impl<'de, K: Key + Deserialize<'de>> Deserialize<'de> for Automaton<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Automaton<K>, D::Error> {
        let parts = Parts::<K>::deserialize(deserializer)?;
        let num_states = parts.num_states;

        let ends = parts
            .transitions
            .iter()
            .flat_map(|transition| [transition.source, transition.target]);

        let unknown = [&parts.initial, &parts.finals]
            .into_iter()
            .flatten()
            .copied()
            .chain(ends)
            .find(|state| state.index() >= num_states);

        if let Some(state) = unknown {
            return Err(D::Error::custom(format!(
                "state {state} is not below num_states = {num_states}"
            )));
        }

        if !State::can_number(num_states) {
            return Err(D::Error::custom(TooManyStates));
        }

        let mut delta = Delta::default();
        delta.try_reserve(num_states).map_err(D::Error::custom)?;
        delta.allocate(num_states);
        delta.extend(parts.transitions);

        Ok(Automaton {
            delta,
            initial: parts.initial.into_iter().collect(),
            finals: parts.finals.into_iter().collect(),
        })
    }
}
