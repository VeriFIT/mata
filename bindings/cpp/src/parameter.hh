/** @file
 * @brief The values of a @c ParameterMap and the errors for wrong ones; not installed.
 */

#ifndef MATA_SRC_PARAMETER_HH_
#define MATA_SRC_PARAMETER_HH_

#include <format>
#include <initializer_list>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

#include "mata/types.hh"
#include "mata/utils/utils.hh"

namespace mata::parameter {

/// The value of @p key. The error for a missing one names @p function.
inline const std::string& required(const ParameterMap& params, const char* const key, const std::string_view function) {
	const auto parameter{params.find(key)};
	if (parameter == params.end()) {
		throw std::runtime_error(
			std::format(
				R"({} requires setting the "{}" key in the "params" argument; received: {})", function, key,
				utils::to_string(params)
			)
		);
	}
	return parameter->second;
}

/// The value of @p key, or @p default_value if there is none.
inline std::string value_or(const ParameterMap& params, const char* const key, std::string default_value) {
	const auto parameter{params.find(key)};
	return parameter == params.end() ? std::move(default_value) : parameter->second;
}

[[noreturn]] inline void
	throw_unknown(const std::string_view value, const std::string_view key, const std::string_view function) {
	throw std::runtime_error(std::format(R"({} received an unknown value of the "{}" key: {})", function, key, value));
}

/// The item of @p choices with the name @p value. The error for an unknown one names @p key and @p function.
template <typename T>
T choose(
	const std::string_view value,
	const std::string_view key,
	const std::string_view function,
	const std::initializer_list<std::pair<std::string_view, T>> choices
) {
	for (const auto& [name, choice] : choices) {
		if (name == value) { return choice; }
	}
	throw_unknown(value, key, function);
}

/// The item of @p choices that the value of @p key names. There has to be a value.
template <typename T>
T choose(
	const ParameterMap& params,
	const char* const key,
	const std::string_view function,
	const std::initializer_list<std::pair<std::string_view, T>> choices
) {
	return choose<T>(required(params, key, function), key, function, choices);
}

} // namespace mata::parameter

#endif // MATA_SRC_PARAMETER_HH_
