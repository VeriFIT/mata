//! How the functions of the interface report that they failed, and the version of this crate.

use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::pin::Pin;
use std::str::Utf8Error;

use ffi::TextBuffer;
use mata_core::bdd::BddError;
use mata_core::nfa::PrintError;
use mata_core::nft::{CompositionError, InsertError};
use mata_syntax::parser::ParseError;
use mata_types::{LevelError, LimitExceeded, alphabet};

use crate::bridge::assign_text;

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// What became of a call.
	///
	/// Each value but the first stands for the C++ exception that the caller throws.
	#[repr(u8)]
	#[derive(Debug)]
	enum Status {
		/// The call succeeded.
		Ok,
		/// The exception `std::invalid_argument`.
		InvalidArgument,
		/// The exception `std::runtime_error`.
		RuntimeError,
		/// The exception `std::out_of_range`.
		OutOfRange,
		/// The exception `std::length_error`.
		LengthError,
		/// The exception `std::overflow_error`.
		OverflowError,
		/// The exception `std::logic_error`.
		LogicError,
		/// The exception `ExternalSolverNotFound`.
		ExternalSolverNotFound,
		/// A bug in this library.
		Panic,
	}

	extern "C++" {
		include!("../bridge.hh");

		type TextBuffer = crate::bridge::TextBuffer;
	}

	extern "Rust" {
		/// Stores what was wrong in the last failed call of this thread.
		fn last_message(message: Pin<&mut TextBuffer>);

		/// Stores the version of this crate.
		fn crate_version(version: Pin<&mut TextBuffer>);
	}
}

pub use ffi::Status;

thread_local! {
	static MESSAGE: RefCell<String> = RefCell::default();
}

/// An error on its way to the C++ caller.
#[derive(Debug)]
pub(crate) struct Failure {
	status: Status,
	message: String,
}

impl Failure {
	/// An error with its own text as the message.
	pub(crate) fn new(status: Status, error: impl fmt::Display) -> Failure {
		Failure {
			status,
			message: error.to_string(),
		}
	}

	/// An error in what the caller passed.
	pub(crate) fn invalid(error: impl fmt::Display) -> Failure {
		Failure::new(Status::InvalidArgument, error)
	}

	/// An error that only shows on the way, such as one in a text.
	pub(crate) fn runtime(error: impl fmt::Display) -> Failure {
		Failure::new(Status::RuntimeError, error)
	}

	/// The same error with the name of what the caller used before its message.
	pub(crate) fn within(self, place: &str) -> Failure {
		Failure {
			message: format!("{place}: {}", self.message),
			..self
		}
	}
}

impl From<Utf8Error> for Failure {
	fn from(error: Utf8Error) -> Failure {
		Failure::runtime(format_args!("the text is not in UTF-8, {error}"))
	}
}

impl From<alphabet::Utf8Error> for Failure {
	fn from(error: alphabet::Utf8Error) -> Failure {
		Failure::runtime(error)
	}
}

impl From<BddError> for Failure {
	fn from(error: BddError) -> Failure {
		Failure::new(Status::LengthError, error)
	}
}

impl From<ParseError> for Failure {
	fn from(error: ParseError) -> Failure {
		match error {
			ParseError::TooManyStates => Failure::new(Status::OverflowError, error),
			// The messages of these two end with a new line.
			ParseError::SectionCount { .. } | ParseError::WrongKind { .. } => {
				Failure::runtime(format_args!("{error}\n"))
			}
			_ => Failure::runtime(error),
		}
	}
}

impl From<LevelError> for Failure {
	fn from(error: LevelError) -> Failure {
		match error {
			LevelError::TooLarge(error) => error.into(),
			_ => Failure::invalid(error),
		}
	}
}

impl From<CompositionError> for Failure {
	fn from(error: CompositionError) -> Failure {
		match error {
			CompositionError::TooLarge(error) => error.into(),
			// Only C++ has a name for reading no jumps.
			CompositionError::Jump {
				side,
				source,
				source_level,
				label,
				target,
				target_level,
			} => Failure::invalid(format_args!(
				"the {side} transition {} -{label}-> {} goes from level {source_level} to level {target_level}, \
					 which JumpMode::NoJump does not read: a transition goes to the next level, or is an EPSILON \
					 transition from level 0 to level 0.",
				source.index(),
				target.index()
			)),
			_ => Failure::invalid(error),
		}
	}
}

impl From<LimitExceeded> for Failure {
	fn from(error: LimitExceeded) -> Failure {
		Failure::new(Status::LengthError, error)
	}
}

impl From<InsertError> for Failure {
	fn from(error: InsertError) -> Failure {
		match error {
			InsertError::Alphabet(_) => Failure::runtime(error),
			InsertError::TooLarge(error) => error.into(),
			_ => Failure::invalid(error),
		}
	}
}

impl From<PrintError> for Failure {
	fn from(error: PrintError) -> Failure {
		Failure::runtime(error)
	}
}

impl From<fmt::Error> for Failure {
	fn from(error: fmt::Error) -> Failure {
		Failure::runtime(error)
	}
}

impl From<Box<dyn Any + Send>> for Failure {
	fn from(panic: Box<dyn Any + Send>) -> Failure {
		let message = panic
			.downcast_ref::<String>()
			.map(String::as_str)
			.or_else(|| panic.downcast_ref::<&str>().copied())
			.unwrap_or("unknown panic");

		Failure::new(Status::Panic, message)
	}
}

fn last_message(result: Pin<&mut TextBuffer>) {
	MESSAGE.with_borrow(|message| assign_text(result, message.as_str().into()));
}

/// Runs the body of a function of the interface and stores the message if it panics.
pub(crate) fn report(body: impl FnOnce()) -> Status {
	try_report(|| {
		body();
		Ok(())
	})
}

/// Does the same for a body that can fail, and stores the message then too.
pub(crate) fn try_report(body: impl FnOnce() -> Result<(), Failure>) -> Status {
	// After a panic, the caller gets an exception, and it may only drop what the call was changing.
	let result = panic::catch_unwind(AssertUnwindSafe(body))
		.map_err(Failure::from)
		.flatten();

	match result {
		Ok(()) => Status::Ok,
		Err(failure) => {
			// The text of a C++ exception ends at the first zero byte.
			MESSAGE.set(failure.message.replace('\0', ""));

			failure.status
		}
	}
}

/// The error if C++ code could not store something. The caller throws the exception that C++ code kept instead.
pub(crate) fn stored(is_stored: bool) -> Result<(), Failure> {
	if is_stored {
		Ok(())
	} else {
		Err(Failure::runtime("the result cannot be stored"))
	}
}

fn crate_version(version: Pin<&mut TextBuffer>) {
	assign_text(version, env!("CARGO_PKG_VERSION").into());
}

#[cfg(test)]
mod tests {
	use mata_core::nft::Side;
	use mata_core::{Level, State, Symbol};

	use super::*;

	fn message() -> String {
		MESSAGE.with_borrow(String::clone)
	}

	#[test]
	fn failures() {
		assert_eq!(report(|| ()), Status::Ok);

		let invalid = || Err(Failure::invalid("a\0b"));
		assert_eq!(try_report(invalid), Status::InvalidArgument);
		assert_eq!(message(), "ab");

		assert_eq!(report(|| panic!("state {}", 7)), Status::Panic);
		assert_eq!(message(), "state 7");

		assert_eq!(report(|| panic!("fixed")), Status::Panic);
		assert_eq!(message(), "fixed");
	}

	#[test]
	fn jump_in_a_composition() {
		let error = CompositionError::Jump {
			side: Side::Right,
			source: State::from(3),
			source_level: Level::ZERO,
			label: Symbol::from(b'a').into(),
			target: State::from(5),
			target_level: Level::new(2),
		};

		let failure = Failure::from(error).within("compose");
		assert_eq!(failure.status, Status::InvalidArgument);

		assert_eq!(
			failure.message,
			"compose: the rhs transition 3 -97-> 5 goes from level 0 to level 2, which JumpMode::NoJump does not read: \
			 a transition goes to the next level, or is an EPSILON transition from level 0 to level 0."
		);
	}
}
