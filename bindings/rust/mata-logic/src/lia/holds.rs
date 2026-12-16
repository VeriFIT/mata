//! Whether a formula holds, where that may not be known.

use std::ops::Not;

/// Whether a formula holds, or `Unknown` where that cannot be had, as when a
/// variable has no value or a sum overflows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holds {
	No,
	Yes,
	Unknown,
}

impl Holds {
	/// Whether all of `values` hold, no if one does not, else unknown if one is
	/// unknown.
	pub(crate) fn all(values: impl IntoIterator<Item = Holds>) -> Holds {
		junction(values, Holds::No)
	}

	/// Whether one of `values` holds, yes if one does, else unknown if one is
	/// unknown.
	pub(crate) fn any(values: impl IntoIterator<Item = Holds>) -> Holds {
		junction(values, Holds::Yes)
	}

	/// Whether `self` and `other` are equal, if both are known.
	pub(crate) fn iff(self, other: Holds) -> Holds {
		if self == Holds::Unknown || other == Holds::Unknown {
			Holds::Unknown
		} else {
			Holds::from(self == other)
		}
	}

	/// The value, or that of `fallback` if it is unknown.
	pub(crate) fn or_else(self, fallback: impl FnOnce() -> Holds) -> Holds {
		match self {
			Holds::Unknown => fallback(),
			known => known,
		}
	}

	/// The value, if it is known.
	pub(crate) fn known(self) -> Option<bool> {
		match self {
			Holds::No => Some(false),
			Holds::Yes => Some(true),
			Holds::Unknown => None,
		}
	}
}

impl From<bool> for Holds {
	fn from(value: bool) -> Holds {
		if value { Holds::Yes } else { Holds::No }
	}
}

impl From<Option<bool>> for Holds {
	fn from(value: Option<bool>) -> Holds {
		value.map_or(Holds::Unknown, Holds::from)
	}
}

impl Not for Holds {
	type Output = Holds;

	fn not(self) -> Holds {
		match self {
			Holds::No => Holds::Yes,
			Holds::Yes => Holds::No,
			Holds::Unknown => Holds::Unknown,
		}
	}
}

/// The junction of `values` that its `absorbing` value decides.
fn junction(values: impl IntoIterator<Item = Holds>, absorbing: Holds) -> Holds {
	let mut value = !absorbing;

	for operand in values {
		if operand == absorbing {
			return absorbing;
		}

		if operand == Holds::Unknown {
			value = Holds::Unknown;
		}
	}

	value
}
