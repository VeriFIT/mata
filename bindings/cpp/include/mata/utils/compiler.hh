/** @file
 * @brief Portable spellings of compiler-specific attributes and extensions.
 */

#ifndef MATA_UTILS_COMPILER_HH
#define MATA_UTILS_COMPILER_HH

/// `[[no_unique_address]]`, which the MSVC ABI (MSVC and clang-cl alike) ignores in favor of its own spelling.
#ifdef _MSC_VER
	#define MATA_NO_UNIQUE_ADDRESS [[msvc::no_unique_address]]
#else
	#define MATA_NO_UNIQUE_ADDRESS [[no_unique_address]]
#endif

/// In front of a declaration that uses an extension which every compiler has.
#ifdef __GNUC__
	#define MATA_EXTENSION __extension__
#else
	#define MATA_EXTENSION
#endif

#endif // MATA_UTILS_COMPILER_HH
