/* utils.hh -- various utilities
 */

#ifndef MATA_UTIL_HH_
#define MATA_UTIL_HH_

#include "assert.hh"

#include <algorithm>
#include <bit>
#include <concepts>
#include <cstdint>
#include <format>
#include <functional>
#include <iostream>
#include <list>
#include <map>
#include <ranges>
#include <set>
#include <sstream>
#include <stack>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

/// Macro for debug outputs. A macro, not a function: the arguments must stay unevaluated unless the verbosity level
///  asks for the output.
#define PRINT_VERBOSE_LVL(lvl, title, x)                                                                               \
	{                                                                                                                  \
		if (mata::LOG_VERBOSITY >= (lvl)) { std::cerr << (title) << ": " << x << "\n"; }                               \
	}

#define PRINT_VERBOSE_LVL_LN(lvl, title, x)                                                                            \
	{PRINT_VERBOSE_LVL((lvl), (title), __FILE__ << ":" << __func__ << ":" << __LINE__ << ": ")}

// #define DEBUG_PRINT(x) { std::cerr << "debug: " << x << "\n"; }
#define DEBUG_PRINT(x)                                                                                                 \
	{ PRINT_VERBOSE_LVL(2, "debug", x); }
#define DEBUG_PRINT_LN(x)                                                                                              \
	{ PRINT_VERBOSE_LVL_LN(2, "debug", x); }
#define DEBUG_VM_HIGH_PRINT(x)                                                                                         \
	{ PRINT_VERBOSE_LVL(3, "debug VM", x); }
#define DEBUG_VM_HIGH_PRINT_LN(x)                                                                                      \
	{ PRINT_VERBOSE_LVL_LN(3, "debug VM", x); }
#define DEBUG_VM_LOW_PRINT(x)                                                                                          \
	{ PRINT_VERBOSE_LVL(4, "debug VM", x); }
#define DEBUG_VM_LOW_PRINT_LN(x)                                                                                       \
	{ PRINT_VERBOSE_LVL_LN(4, "debug VM", x); }
#define WARN_PRINT(x)                                                                                                  \
	{ PRINT_VERBOSE_LVL(1, "warning", x); }

/**
 * Main namespace including structs and algorithms for all automata.
 *
 * In particular, this includes:
 *   1. Alphabets,
 *   2. Formula graphs and nodes,
 *   3. Mintermization,
 *   4. Closed sets.
 */
namespace mata {

/// The indices of the items of @p vec that satisfy @p pred. The view owns @p pred, and @p vec has to outlive it.
template <typename T, typename Predicate> auto filter_indices(const std::vector<T>& vec, Predicate pred) {
	return std::views::iota(size_t{0}, vec.size()) |
		   std::views::filter([&vec, pred = std::move(pred)](const size_t i) mutable { return pred(vec[i]); });
}

/// The items of @p vec that satisfy @p pred with their indices, as in @c filter_indices().
template <typename T, typename Predicate> auto enumerate(const std::vector<T>& vec, Predicate pred) {
	return filter_indices(vec, std::move(pred)) |
		   std::views::transform([&vec](const size_t i) { return std::pair(i, vec[i]); });
}

/// Representation of a bool vector by a vector of uint8_t. Any nonzero byte is a set element, as for @c bool; every
///  consumer (@c count(), @c get_elements(), @c SparseSet) applies this rule.
class BoolVector : public std::vector<uint8_t> {
  public:
	BoolVector(const size_t size, const bool value) : std::vector<uint8_t>(size, value ? 1 : 0) {}
	BoolVector(const BoolVector&) = default;
	BoolVector(BoolVector&&) noexcept = default;
	BoolVector() = default;
	BoolVector(const std::initializer_list<uint8_t> uint8_ts) : std::vector<uint8_t>(uint8_ts) {}
	explicit BoolVector(const std::vector<uint8_t>& uint8_ts) : std::vector<uint8_t>(uint8_ts) {}

	BoolVector& operator=(const BoolVector&) = default;
	BoolVector& operator=(BoolVector&&) noexcept = default;
	~BoolVector() = default;
	/// Count the number of set elements.
	size_t count() const {
		size_t cnt{0};
		for (const uint8_t value : *this) {
			if (value != 0) { ++cnt; }
		}
		return cnt;
	}

	/// Collect the indices of the set bits into @p element_set, replacing its contents.
	template <typename T> T& get_elements(T& element_set) const {
		get_elements(&element_set, *this);
		return element_set;
	}

	/// Collect the indices of the set bits of @p bool_vec into @p element_set, replacing its contents. Outputs without
	///  @c reserve() (e.g. @c std::deque) are filled without reserving.
	template <typename T> static T* get_elements(T* element_set, const BoolVector& bool_vec) {
		element_set->clear();
		if constexpr (requires { element_set->reserve(size_t{}); }) { element_set->reserve(bool_vec.count()); }
		for (size_t i{0}; i < bool_vec.size(); ++i) {
			if (bool_vec[i] != 0) { element_set->push_back(static_cast<typename T::value_type>(i)); }
		}
		return element_set;
	}

}; // class BoolVector.

// NOLINTNEXTLINE(cppcoreguidelines-avoid-non-const-global-variables): the log level is global state by design.
extern unsigned LOG_VERBOSITY;

/// git sha
extern const std::string g_GIT_SHA1;

/**
 * Non-automata-related structures and algorithms.
 *
 * In particular, this includes:
 *   1. Predicates,
 *   2. Ordered Vectors,
 *   3. Iterators,
 *   4. Printers,
 *   5. Other helper functions.
 */
namespace utils {
/**
 * @brief  Replace all occurrences of a substring in a string
 *
 * @param input The input string
 * @param needle The substring to be replaced
 * @param replace The replacement string
 * @return A new string with all occurrences of the substring replaced.
 */
inline std::string replace_all(const std::string& input, const std::string& needle, const std::string& replace) {
	std::string result = input;
	size_t pos = 0;
	while ((pos = result.find(needle, pos)) != std::string::npos) {
		result.replace(pos, needle.length(), replace);
		pos += replace.length();
	}
	return result;
}

/** Are two sets disjoint? */
template <class T> bool are_disjoint(const std::set<T>& lhs, const std::set<T>& rhs) { // {{{
	auto it_lhs = lhs.begin();
	auto it_rhs = rhs.begin();
	while (it_lhs != lhs.end() && it_rhs != rhs.end()) {
		if (*it_lhs == *it_rhs) { return false; }

		if (*it_lhs < *it_rhs) {
			++it_lhs;
		} else {
			++it_rhs;
		}
	}

	return true;
}

/** Is there an element in a container? */
template <class T, class Cont> bool is_in(const T& elem, const Cont& cont) {
	return std::find(cont.begin(), cont.end(), elem) != cont.end();
}

/**
 * @brief The seed every composite hash of mata starts from.
 *
 * Composite hashers must not start from the raw hash of their first element: @c std::hash of an integer is the
 *  identity in libstdc++ and libc++, so an unmixed first element would survive into the result and make whole
 *  families of keys collide.
 */
inline constexpr size_t HASH_SEED{
	sizeof(size_t) == 8 ? static_cast<size_t>(0xcb'f2'9c'e4'84'22'23'25ULL) : static_cast<size_t>(0x81'1c'9d'c5UL)
};

/**
 * @brief Spreads every input bit of @p value over all of its output bits.
 *
 * A multiply-xorshift finalizer: the 64-bit variant is the one Boost.ContainerHash uses since 1.81, the 32-bit
 *  variant is Murmur3's @c fmix32. Without such a finalizer, nearby keys (which is what state identifiers are)
 *  stay nearby in the hash space and share hash-table buckets.
 */
constexpr size_t hash_mix(size_t value) {
	if constexpr (sizeof(size_t) == 8) {
		uint64_t mixed{static_cast<uint64_t>(value)};
		constexpr uint64_t multiplier{0x0e'98'46'af'9b'1a'61'5dULL};
		mixed ^= mixed >> 32;
		mixed *= multiplier;
		mixed ^= mixed >> 32;
		mixed *= multiplier;
		mixed ^= mixed >> 28;
		return static_cast<size_t>(mixed);
	} else {
		uint32_t mixed{static_cast<uint32_t>(value)};
		mixed ^= mixed >> 16;
		mixed *= 0x21'f0'aa'adUL;
		mixed ^= mixed >> 15;
		mixed *= 0x73'5a'2d'97UL;
		mixed ^= mixed >> 15;
		return static_cast<size_t>(mixed);
	}
}

/**
 * @brief Combines the hash of @p rhs into the running hash value @p lhs.
 *
 * @note The result depends on the order in which the elements are combined, which is what distinguishes the hash
 *  of @c (a, b) from the hash of @c (b, a).
 */
template <class T> inline size_t hash_combine(size_t lhs, const T& rhs) { // {{{
	constexpr size_t golden_ratio{
		sizeof(size_t) == 8 ? static_cast<size_t>(0x9e'37'79'b9'7f'4a'7c'15ULL) : static_cast<size_t>(0x9e'37'79'b9UL)
	};
	return hash_mix(lhs + golden_ratio + std::hash<T>{}(rhs));
} // hash_combine }}}

// Concept to check if all types in a parameter pack are the same as a specified type U
template <typename U, typename... Ts>
concept AllOfType = (std::same_as<U, Ts> && ...);

/**
 * @brief Hashes the range @p first to @p last.
 *
 * Every element is combined into a constant seed, so that a one-element range does not hash to its only element.
 */
template <typename It> size_t hash_range(It first, It last) { // {{{
	size_t accum{HASH_SEED};

	for (; first != last; ++first) { accum = hash_combine(accum, *first); }

	return accum;
} // hash_range(It, It) }}}

/**
 * @brief A hasher for @c std::set, usable as the @c Hash template argument of unordered containers.
 *
 * @note We deliberately do NOT specialize @c std::hash<std::set<A>> for arbitrary @p A: the standard only allows
 *  program-defined specializations of standard templates when at least one template argument is a program-defined
 *  type, so specializing it for e.g. @c std::set<unsigned> would be undefined behavior (and could silently collide
 *  with another library's specialization for the same type).
 */
template <class A> struct SetHash {
	size_t operator()(const std::set<A>& cont) const { return hash_range(cont.begin(), cont.end()); }
};

/**
 * @brief A hasher for @c std::vector, usable as the @c Hash template argument of unordered containers.
 *
 * @note See @c SetHash for why we do not specialize @c std::hash<std::vector<A>> directly.
 */
template <class A> struct VectorHash {
	size_t operator()(const std::vector<A>& cont) const { return hash_range(cont.begin(), cont.end()); }
};

/**
 * @brief A hasher for @c std::pair, usable as the @c Hash template argument of unordered containers.
 *
 * @note See @c SetHash for why we do not specialize @c std::hash<std::pair<A, B>> directly.
 */
template <class A, class B> struct PairHash {
	size_t operator()(const std::pair<A, B>& pair) const {
		// Pack a unique unsigned 32-bit pair payload once instead of mixing it twice.
		if constexpr (sizeof(size_t) == 8 && std::unsigned_integral<A> && std::unsigned_integral<B> &&
					  sizeof(A) == sizeof(uint32_t) && sizeof(B) == sizeof(uint32_t)) {
			return hash_mix((static_cast<uint64_t>(pair.first) << 32) | static_cast<uint64_t>(pair.second));
		}
		return hash_combine(hash_combine(HASH_SEED, pair.first), pair.second);
	}
};

/// A hasher of strings given as any string type, so that a @c std::string_view finds a @c std::string key.
struct StringHash {
	using is_transparent = void;
	size_t operator()(const std::string_view str) const { return std::hash<std::string_view>{}(str); }
};

/// A map from strings that @c find(), @c contains() and @c count() a @c std::string_view without copying it.
template <class T> using StringMap = std::unordered_map<std::string, T, StringHash, std::equal_to<>>;

/// checks whether a container with @p find contains a key
// The decay warning fires for instantiations with a string-literal key, where decaying to 'const char*' is what the
//  container lookup expects.
// NOLINTNEXTLINE(cppcoreguidelines-pro-bounds-array-to-pointer-decay)
template <class T, class K> inline bool haskey(const T& cont, const K& key) { return cont.find(key) != cont.cend(); }

/// inverts a map (should work for std::map and std::unordered_map)
template <template <class, class, class...> class Map, class T1, class T2, class... Args>
Map<T2, T1> invert_map(const Map<T1, T2>& mp) {
	Map<T2, T1> result;

	for (const auto& key_val_pair : mp) {
		if (auto it_ins_pair = result.insert({key_val_pair.second, key_val_pair.first}); !it_ins_pair.second) {
			throw std::runtime_error("duplicate key when inverting a map");
		}
	}

	return result;
}

// This reserves space in a vector, to be used before push_back or insert.
// Assuming the doubling extension strategy, it only makes the first reserve large, after that it leaves it to the
// doubling. The revert speed-ups that once justified it are gone: no revert calls it any more, and #179 measured the
// default revert faster without it.
template <class Vector> void inline reserve_on_insert(Vector& vec, size_t needed_capacity = 0, size_t extension = 32) {
	// return; //Try this to see the effect of calling this. It should not affect functionality.
	if (vec.capacity() < extension) // if the size is already large enough, leave it to the default doubling strategy.
									// This if seems to make a barely noticeable difference :).
	{
		if (vec.capacity() < std::max(vec.size() + 1, needed_capacity)) { vec.reserve(vec.size() + extension); }
	}
}

// This function reindexes vector, that is, the content of each index i will be moved to the index renaming[i].
//  It might be useful in revert and trim, but so far it is useless. It was hard to get right, so I am reluctant to
//  remove .... It assumes that renaming[i] <= i. It assumes that vec is not longer than renaming. The function is very
//  fragile.
template <class Vector, typename Index> void defragment(Vector& vec, const std::vector<Index>& renaming) {
	// MATA_ASSERT(vec.size() <= renaming.size());
	size_t i = 0;
	for (size_t rsize = renaming.size(), vsize = vec.size(); i < vsize && i < rsize; i++) {
		if (renaming[i] != i) {
			if (!(renaming[i] < vsize)) { break; }
			MATA_ASSERT(renaming[i] < i);
			vec[i] = std::move(vec[renaming[i]]);
		}
	}
	vec.reserve(i);
}

// In a vector of numbers, rename the numbers according to the renaming: renaming[old_name]=new_name
template <class Vector, typename Index> void rename(Vector& vec, const std::vector<Index>& renaming) {
	// Every element is renamed, also one that happens to equal its index.
	for (size_t i = 0, size = vec.size(); i < size; ++i) { vec[i] = renaming[vec[i]]; }
}

template <class Vector, typename Fun> void filter_indexes(Vector& vec, Fun is_staying) {
	// TODO: Rewrite with erase and remove_if.
	size_t last = 0;
	for (size_t i = 0, size = vec.size(); i < size; ++i) {
		if (is_staying(i)) {
			if (i != last) { vec[last] = std::move(vec[i]); }
			last++;
		}
	}
	// Only the first @c last elements stay: erase the rest. resize() would also demand a default constructor.
	vec.erase(vec.begin() + static_cast<typename Vector::difference_type>(last), vec.end());
}

template <class Vector, typename Fun> void filter(Vector& vec, Fun is_staying) {
	// TODO: Rewrite with erase and remove_if.
	size_t last = 0;
	for (size_t i = 0, size = vec.size(); i < size; ++i) {
		if (is_staying(vec[i])) {
			if (i != last) { vec[last] = std::move(vec[i]); }
			last++;
		}
	}
	// Only the first @c last elements stay: erase the rest. resize() would also demand a default constructor.
	vec.erase(vec.begin() + static_cast<typename Vector::difference_type>(last), vec.end());
}

/**
 * @brief Sorts @p vec and removes its duplicate elements.
 *
 * @c std::sort stays the sorting algorithm: it is the fastest of the ones measured on the mixed sizes mata
 *  produces, and a specialized sort would have to be restricted to unsigned integral keys anyway, because
 *  @c SymbolPost compares by symbol only and would lose targets under a comparison sort.
 * Already-sorted input is common (ordered construction, conversion from an ordered container), and the linear
 *  @c std::is_sorted check that detects it costs far less than the sort it avoids.
 */
template <class Vector> void inline sort_and_rmdupl(Vector& vec) {
	if (!std::is_sorted(vec.begin(), vec.end())) { std::sort(vec.begin(), vec.end()); }
	const auto it = std::unique(vec.begin(), vec.end());
	vec.resize(static_cast<size_t>(it - vec.begin()));
}

/**
 * @brief Replace @p result with the union of the sorted, duplicate-free sets `proj(set)` of @p sets, sorted and without
 *  duplicates.
 *
 * A few sets are merged one by one in place, many are gathered and sorted once; inserting the sets into a set one by
 *  one instead allocates and copies the whole union for every set.
 */
template <std::ranges::forward_range Sets, typename Key, typename Proj = std::identity>
void unite_sorted(const Sets& sets, std::vector<Key>& result, Proj proj = {}) {
	result.clear();
	size_t num_of_keys{0};
	size_t num_of_sets{0};
	for (const auto& set : sets) {
		num_of_keys += std::ranges::size(std::invoke(proj, set));
		++num_of_sets;
	}
	result.reserve(num_of_keys);
	// Merging the sets in one by one moves about half of the keys per set, while sorting them costs about log2 of
	//  their number per key: few sets are merged, many are sorted.
	if (std::cmp_greater(num_of_sets, std::bit_width(num_of_keys))) {
		for (const auto& set : sets) {
			const auto& keys{std::invoke(proj, set)};
			result.insert(result.end(), std::ranges::begin(keys), std::ranges::end(keys));
		}
		std::ranges::sort(result);
		result.erase(std::ranges::unique(result).begin(), result.end());
		return;
	}
	for (const auto& set : sets) {
		// Merged from the back into the grown buffer, which needs no second buffer.
		const auto& keys{std::invoke(proj, set)};
		const auto num_of_merged{static_cast<std::ptrdiff_t>(result.size())};
		result.resize(result.size() + std::ranges::size(keys));
		const auto lhs_begin{result.begin()};
		const auto rhs_begin{std::ranges::begin(keys)};
		auto lhs_end{lhs_begin + num_of_merged};
		auto rhs_end{std::ranges::end(keys)};
		auto out{result.end()};
		while (lhs_end != lhs_begin && rhs_end != rhs_begin) {
			const Key lhs{*std::prev(lhs_end)};
			const Key rhs{*std::prev(rhs_end)};
			*--out = std::max(lhs, rhs);
			if (!(rhs < lhs)) { --rhs_end; }
			if (!(lhs < rhs)) { --lhs_end; }
		}
		out = std::copy_backward(rhs_begin, rhs_end, out);
		// What is left of the merged keys is in place already; a duplicate written once leaves a gap after it.
		result.erase(lhs_end, out);
	}
}

// CLOSING NAMESPACES AND GUARDS
} // namespace utils
} // namespace mata

// The to_string family. In mata::utils, not std: a program may not add declarations to namespace
//  std, and doing so hijacked the standard overloads -- the catch-all template below is an exact
//  match, so `std::to_string('a')` yielded "a" rather than "97" wherever this header was visible.
//  Arithmetic still goes to the standard functions, brought in by the using-declaration; the
//  unqualified calls inside pick the right overload from either family.
namespace mata::utils {
using std::to_string;

/*#######################################################
 #                  mata::utils::to_string(TYPE)
 #######################################################*/

/*======================================================
 *                     DECLARATIONS
 *========================================{{{*/

template <class A> std::string to_string(const A& value);
template <class A> std::string to_string(const std::set<A>& st);
template <class A> std::string to_string(const std::vector<A>& vec);
template <class A> std::string to_string(const std::list<A>& vec);
template <class A> std::string to_string(const std::stack<A>& stck);
template <class A> std::string to_string(const std::function<A>& func);
template <class A, class B> std::string to_string(const std::pair<A, B>& p);
template <class A, class B> std::string to_string(const std::map<A, B>& mp);
template <class A, class B> std::string to_string(const std::unordered_map<A, B>& unmap);
template <class A, class B> std::string to_string(const std::unordered_multimap<A, B>& unmap);

// }}}

/*======================================================
 *                       DEFINITIONS
 *========================================{{{*/

/** Character to string */
inline std::string to_string(const char ch) { // {{{
	std::string str;
	str += ch;
	return str;
} // to_string(char) }}}

/// A byte-sized integer to its number. Without these two the catch-all streams it, and a stream prints
///  @c signed and @c unsigned char as a character: `uint8_t{0}` came out as a NUL byte.
inline std::string to_string(const signed char value) { return std::to_string(static_cast<int>(value)); }
/// @copydoc to_string(signed char)
inline std::string to_string(const unsigned char value) { return std::to_string(static_cast<unsigned>(value)); }

/** String to string */
inline std::string to_string(const std::string& str) { return str; }

/** Vector to string */
template <class A> std::string to_string(const std::vector<A>& vec) { // {{{
	std::string result = "[";
	bool first = true;
	for (const auto& elem : vec) {
		if (!first) { result += ", "; }
		first = false;
		result += to_string(elem);
	}
	result += "]";

	return result;
} // to_string(std::vector) }}}

/** List to string */
template <class A> std::string to_string(const std::list<A>& vec) { // {{{
	std::string result = "[";
	bool first = true;
	for (const auto& elem : vec) {
		if (!first) { result += ", "; }
		first = false;
		result += to_string(elem);
	}
	result += "]";

	return result;
} // to_string(std::list) }}}

// TODO: the following functions are similar

/** unordered_map to string */
template <class A, class B> std::string to_string(const std::unordered_map<A, B>& unmap) { // {{{
	std::string result = "{";
	bool first = true;
	for (const auto& key_val_pair : unmap) {
		if (!first) { result += ", "; }
		first = false;
		result += to_string(key_val_pair.first) + " -> " + to_string(key_val_pair.second);
	}
	result += "}";

	return result;
} // to_string(std::unordered_map) }}}

/** map to string */
template <class A, class B> std::string to_string(const std::map<A, B>& mp) { // {{{
	std::string result = "{";
	bool first = true;
	for (const auto& key_val_pair : mp) {
		if (!first) { result += ", "; }
		first = false;
		result += to_string(key_val_pair.first) + " -> " + to_string(key_val_pair.second);
	}
	result += "}";

	return result;
} // to_string(std::map) }}}

/** unordered_multimap to string */
template <class A, class B> std::string to_string(const std::unordered_multimap<A, B>& unmap) { // {{{
	std::string result = "{";
	bool first = true;
	for (const auto& key_val_pair : unmap) {
		if (!first) { result += ", "; }
		first = false;
		result += to_string(key_val_pair.first) + " -> " + to_string(key_val_pair.second);
	}
	result += "}";

	return result;
} // to_string(std::unordered_multimap) }}}

/** set to string */
template <class A> std::string to_string(const std::set<A>& st) { // {{{
	std::string result = "{";
	bool first = true;
	for (const auto& elem : st) {
		if (!first) { result += ", "; }
		first = false;
		result += to_string(elem);
	}
	result += "}";

	return result;
} // to_string(std::set) }}}

/** stack to string */
template <class A> std::string to_string(const std::stack<A>& stck) { // {{{
	std::stack<A> copy = stck;
	std::vector<A> vec;
	while (!copy.empty()) {
		vec.push_back(copy.top());
		copy.pop();
	}
	std::reverse(vec.begin(), vec.end());
	return to_string(vec);
} // to_string(std::stack) }}}

/** function to string */
template <class A> std::string to_string(const std::function<A>& func) { // {{{
	return to_string(static_cast<const void*>(&func));
} // to_string(std::function) }}}

template <class Tuple, std::size_t N> struct TuplePrinter;

// Taken from
//   http://en.cppreference.com/w/cpp/utility/tuple/tuple_cat
template <class Tuple, size_t N> struct TuplePrinter {
	static std::string print(const Tuple& t) {
		const std::string res = TuplePrinter<Tuple, N - 1>::print(t);
		return res + ", " + to_string(std::get<N - 1>(t));
	}
};

template <class Tuple> struct TuplePrinter<Tuple, 1> {
	static std::string print(const Tuple& t) { return to_string(std::get<0>(t)); }
};

/** tuple to string */
template <class... Ts> std::string to_string(const std::tuple<Ts...>& tup) { // {{{
	std::string str = "<";
	str += mata::utils::TuplePrinter<decltype(tup), sizeof...(Ts)>::print(tup);
	str += ">";

	return str;
} // to_string(std::tuple) }}}

template <class A, class B> std::string to_string(const std::pair<A, B>& p) { // {{{
	return to_string(std::tuple<A, B>(p.first, p.second));
} // to_string(std::pair) }}}

/** arbitrary type with the << operator */
template <class A> std::string to_string(const A& value) { // {{{
	std::ostringstream os;
	// Streaming a string literal decays it to 'const char*'; that is the only overload 'operator<<' offers for it.
	// NOLINTNEXTLINE(cppcoreguidelines-pro-bounds-array-to-pointer-decay)
	os << value;
	return os.str();
} // to_string(T) }}}

// }}}

/**
 * @brief Render a value for an exception message, or "<unprintable>" if its type cannot be printed.
 *
 * @param value The value to render.
 * @return A string representation of the value, or "<unprintable>" if it cannot be printed.
 */
template <typename T> std::string format_or_unprintable(const T& value) {
	if constexpr (std::formattable<const T, char>) {
		return std::format("{}", value);
	} else {
		return "<unprintable>";
	}
}

} // namespace mata::utils.

#endif /* MATA_UTIL_HH_ */
