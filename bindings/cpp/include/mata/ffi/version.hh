/** @file
 * @brief The Rust part of libmata.
 */

#ifndef MATA_FFI_VERSION_HH
#define MATA_FFI_VERSION_HH

#include <string>

namespace mata::ffi {

/// The version of the Rust crate @c mata-cpp inside libmata, e.g., "0.1.0".
std::string version();

} // namespace mata::ffi

#endif // MATA_FFI_VERSION_HH
