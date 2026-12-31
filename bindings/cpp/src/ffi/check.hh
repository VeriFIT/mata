/** @file
 * @brief Errors of Rust code as exceptions, and function objects of the C++ API as callbacks for Rust code.
 */

#ifndef MATA_FFI_CHECK_HH
#define MATA_FFI_CHECK_HH

#include "bridge/status.hh"

#include <exception>
#include <functional>

namespace mata::ffi {

/// Throws the exception that a failed call stands for.
[[noreturn]] void raise(Status status);

/// Throws unless the call that returned @p status succeeded.
inline void check(const Status status) {
	if (status != Status::Ok) [[unlikely]] { raise(status); }
}

/**
 * @brief Runs C++ code for Rust code, through which no exception may unwind.
 *
 * The first exception is kept until @c check(), and nothing runs after it.
 */
class Guard {
  public:
	/// What @p function returns, or @p stop if it or an earlier one threw.
	template <typename Result, typename Function> Result run(const Result stop, const Function& function) noexcept {
		if (exception_ != nullptr) { return stop; }
		try {
			return function();
		} catch (...) {
			exception_ = std::current_exception();
			return stop;
		}
	}

	/// Runs @p function, unless an earlier one threw, and returns whether it did not throw either.
	template <typename Function> bool try_run(const Function& function) noexcept {
		return run(false, [&] {
			function();
			return true;
		});
	}

	/// Whether a function threw.
	bool has_failed() const noexcept { return exception_ != nullptr; }

	/// Throws what a function threw, or else the exception for a failed call.
	void check(const Status status) const {
		if (exception_ != nullptr) { std::rethrow_exception(exception_); }
		ffi::check(status);
	}

  private:
	std::exception_ptr exception_{};
};

template <typename Signature> class Visitor;

/**
 * @brief A function object that Rust code calls through a bridge.
 *
 * An exception is kept until @c check(), and the function is not called again: every later call returns the stopping
 *  value.
 */
template <typename Result, typename... Args> class Visitor<Result(Args...)> {
  public:
	/// @param function Has to outlive this object.
	/// @param stop The result with which the Rust code finishes the soonest.
	Visitor(const std::function<Result(Args...)>& function, const Result stop) : function_{function}, stop_{stop} {}

	/// Whether there is a function to call.
	bool is_set() const noexcept { return function_ != nullptr; }

	Result call(const Args... args) const noexcept {
		return guard_.run(stop_, [&] { return function_(args...); });
	}

	/// Throws what the function threw, or else the exception for a failed call.
	void check(const Status status) const { guard_.check(status); }

  private:
	const std::function<Result(Args...)>& function_;
	Result stop_;
	mutable Guard guard_{};
};

} // namespace mata::ffi

#endif // MATA_FFI_CHECK_HH
