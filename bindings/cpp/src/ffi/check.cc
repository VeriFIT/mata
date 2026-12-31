/** @file
 * @brief Errors of the Rust part of libmata as exceptions, and its version.
 */

#include "check.hh"
#include "bridge/status.hh"
#include "mata/ffi/version.hh"
#include "mata/nfa/algorithms.hh"

#include <stdexcept>
#include <string>

void mata::ffi::raise(const Status status) {
	std::string message{};
	last_message(message);
	switch (status) {
		case Status::InvalidArgument:
			throw std::invalid_argument{message};
		case Status::RuntimeError:
			throw std::runtime_error{message};
		case Status::OutOfRange:
			throw std::out_of_range{message};
		case Status::LengthError:
			throw std::length_error{message};
		case Status::OverflowError:
			throw std::overflow_error{message};
		case Status::LogicError:
			throw std::logic_error{message};
		case Status::ExternalSolverNotFound:
			throw nfa::algorithms::ExternalSolverNotFound{message};
		case Status::Ok:
		case Status::Panic:
			break;
	}
	throw std::logic_error{"mata: internal error: " + message};
}

std::string mata::ffi::version() {
	std::string version{};
	crate_version(version);
	return version;
}
