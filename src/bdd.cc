/** @file
 * @brief Reduced ordered binary decision diagrams with complement edges.
 */

#include "mata/utils/bdd.hh"
#include "mata/utils/assert.hh"

#include <algorithm>
#include <bit>
#include <limits>
#include <stdexcept>
#include <utility>
#include <vector>

namespace {

/// The variable of the terminal node, ordered below every real variable.
constexpr uint32_t TERMINAL_VAR{std::numeric_limits<uint32_t>::max()};

/// An inner node; @c high is never a complement edge, which makes the representation canonical.
struct Node {
	uint32_t var;
	uint32_t low;
	uint32_t high;

	bool operator==(const Node&) const = default;
};

// The hashes are masked to a table size, so a 32-bit size_t keeps the bits used.
size_t hash_node(const Node& node) {
	uint64_t hash{(static_cast<uint64_t>(node.low) << 32U) | node.high};
	hash ^= static_cast<uint64_t>(node.var) * 0x9E'37'79'B9'7F'4A'7C'15ULL;
	hash ^= hash >> 29U;
	return static_cast<size_t>(hash * 0xBF'58'47'6D'1C'E4'E5'B9ULL);
}

size_t hash_operands(const uint32_t lhs, const uint32_t rhs) {
	const uint64_t hash{((static_cast<uint64_t>(lhs) << 32U) | rhs) * 0x9E'37'79'B9'7F'4A'7C'15ULL};
	return static_cast<size_t>(hash ^ (hash >> 32U));
}

/// The operations whose results the computed table caches.
enum class Op : uint32_t { Conjunction, Disjoint };

/// An entry of the computed table; an empty one has a @c lhs no operand reference ever equals.
struct CacheEntry {
	uint32_t lhs{std::numeric_limits<uint32_t>::max()};
	uint32_t rhs{0};
	Op op{Op::Conjunction};
	uint32_t result{0};
};

constexpr size_t MIN_CACHE_SLOTS{size_t{1} << 12U};
/// Bounds the memory of the computed table (16 bytes per slot), as CUDD bounds its cache.
constexpr size_t MAX_CACHE_SLOTS{size_t{1} << 22U};
constexpr uint32_t EMPTY_SLOT{0};

} // namespace

struct mata::BddManager::Impl {
	/// Node 0 is the terminal: reference 0 (@c TRUE_REF) is true, its complement 1 (@c FALSE_REF) is false.
	std::vector<Node> nodes{Node{.var = TERMINAL_VAR, .low = 0, .high = 0}};
	/// Open addressing with linear probing over the indices of the inner nodes; 0 (the terminal) marks an empty slot.
	std::vector<uint32_t> unique = std::vector<uint32_t>(1'024, EMPTY_SLOT);
	/// The computed table: a lossy, direct-mapped cache of operation results, like the one of CUDD. Dropping an
	///  entry only costs a recomputation.
	std::vector<CacheEntry> cache = std::vector<CacheEntry>(MIN_CACHE_SLOTS);
	uint32_t num_of_vars{0};

	uint32_t var_of(const uint32_t ref) const { return nodes[ref >> 1U].var; }
	uint32_t low_of(const uint32_t ref) const { return nodes[ref >> 1U].low ^ (ref & 1U); }
	uint32_t high_of(const uint32_t ref) const { return nodes[ref >> 1U].high ^ (ref & 1U); }

	/// The reference to the reduced node testing @p var with the children @p low and @p high.
	uint32_t make(const uint32_t var, uint32_t low, uint32_t high) {
		if (low == high) { return low; }
		const uint32_t complement{high & 1U};
		low ^= complement;
		high ^= complement;
		const Node node{.var = var, .low = low, .high = high};
		const size_t mask{unique.size() - 1};
		size_t slot{hash_node(node) & mask};
		for (; unique[slot] != EMPTY_SLOT; slot = (slot + 1) & mask) {
			if (nodes[unique[slot]] == node) { return (unique[slot] << 1U) | complement; }
		}
		if (nodes.size() > (std::numeric_limits<uint32_t>::max() >> 1U)) {
			throw std::length_error("too many BDD nodes");
		}
		const auto index{static_cast<uint32_t>(nodes.size())};
		nodes.push_back(node);
		unique[slot] = index;
		// At most half full, so that probe sequences stay short.
		if (nodes.size() * 2 > unique.size()) { grow(); }
		return (index << 1U) | complement;
	}

	/// Doubles the unique table, and the computed table along with it up to its bound.
	void grow() {
		std::vector<uint32_t> larger(unique.size() * 2, EMPTY_SLOT);
		const size_t mask{larger.size() - 1};
		for (const uint32_t index : unique) {
			if (index == EMPTY_SLOT) { continue; }
			size_t slot{hash_node(nodes[index]) & mask};
			while (larger[slot] != EMPTY_SLOT) { slot = (slot + 1) & mask; }
			larger[slot] = index;
		}
		unique = std::move(larger);
		const size_t cache_slots{std::clamp(std::bit_ceil(nodes.size()), MIN_CACHE_SLOTS, MAX_CACHE_SLOTS)};
		if (cache_slots > cache.size()) {
			std::vector<CacheEntry> larger_cache(cache_slots);
			for (const CacheEntry& entry : cache) {
				if (entry.lhs == CacheEntry{}.lhs) { continue; }
				larger_cache[hash_operands(entry.lhs, entry.rhs) & (cache_slots - 1)] = entry;
			}
			cache = std::move(larger_cache);
		}
	}

	CacheEntry& cache_entry(const uint32_t lhs, const uint32_t rhs) {
		return cache[hash_operands(lhs, rhs) & (cache.size() - 1)];
	}

	/// The cofactors of @p ref by @p var, which is the top variable of @p ref or above it.
	std::pair<uint32_t, uint32_t> cofactors(const uint32_t ref, const uint32_t var) const {
		return var_of(ref) == var ? std::pair{low_of(ref), high_of(ref)} : std::pair{ref, ref};
	}

	/// Whether the conjunction of @p lhs and @p rhs is false, without building it. It stops at the first satisfying
	///  path, as CUDD's Cudd_bddLeq() does.
	bool disjoint(uint32_t lhs, uint32_t rhs) {
		if (lhs == FALSE_REF || rhs == FALSE_REF || lhs == (rhs ^ 1U)) { return true; }
		if (lhs == TRUE_REF || rhs == TRUE_REF || lhs == rhs) { return false; }
		if (lhs > rhs) { std::swap(lhs, rhs); }
		if (const CacheEntry& entry{cache_entry(lhs, rhs)};
			entry.lhs == lhs && entry.rhs == rhs && entry.op == Op::Disjoint) {
			return entry.result != 0;
		}
		// The recursion goes one variable deeper per call, so its depth is bounded by the number of variables.
		const uint32_t var{std::min(var_of(lhs), var_of(rhs))};
		const auto [lhs_low, lhs_high]{cofactors(lhs, var)};
		const auto [rhs_low, rhs_high]{cofactors(rhs, var)};
		const bool result{disjoint(lhs_low, rhs_low) && disjoint(lhs_high, rhs_high)};
		// The recursive calls may have grown the table, so the slot is looked up again.
		cache_entry(lhs, rhs) = {.lhs = lhs, .rhs = rhs, .op = Op::Disjoint, .result = result ? 1U : 0U};
		return result;
	}
};

mata::BddManager::BddManager() : impl_{std::make_unique<Impl>()} {}

mata::BddManager::~BddManager() = default;

mata::BDD mata::BddManager::new_var() {
	if (impl_->num_of_vars == TERMINAL_VAR) { throw std::length_error("too many BDD variables"); }
	return {this, impl_->make(impl_->num_of_vars++, FALSE_REF, TRUE_REF)};
}

uint32_t mata::BddManager::conjunction(uint32_t lhs, uint32_t rhs) {
	if (lhs == FALSE_REF || rhs == FALSE_REF || lhs == (rhs ^ 1U)) { return FALSE_REF; }
	if (lhs == TRUE_REF || lhs == rhs) { return rhs; }
	if (rhs == TRUE_REF) { return lhs; }
	if (lhs > rhs) { std::swap(lhs, rhs); }
	if (const CacheEntry& entry{impl_->cache_entry(lhs, rhs)};
		entry.lhs == lhs && entry.rhs == rhs && entry.op == Op::Conjunction) {
		return entry.result;
	}

	// The recursion goes one variable deeper per call, so its depth is bounded by the number of variables.
	const uint32_t var{std::min(impl_->var_of(lhs), impl_->var_of(rhs))};
	const auto [lhs_low, lhs_high]{impl_->cofactors(lhs, var)};
	const auto [rhs_low, rhs_high]{impl_->cofactors(rhs, var)};
	const uint32_t low{conjunction(lhs_low, rhs_low)};
	const uint32_t high{conjunction(lhs_high, rhs_high)};
	const uint32_t result{impl_->make(var, low, high)};
	impl_->cache_entry(lhs, rhs) = {.lhs = lhs, .rhs = rhs, .op = Op::Conjunction, .result = result};
	return result;
}

mata::BDD mata::BDD::operator*(const BDD& other) const {
	MATA_ASSERT(manager_ != nullptr && manager_ == other.manager_);
	return {manager_, manager_->conjunction(ref_, other.ref_)};
}

mata::BDD mata::BDD::operator+(const BDD& other) const {
	MATA_ASSERT(manager_ != nullptr && manager_ == other.manager_);
	return {manager_, manager_->conjunction(ref_ ^ 1U, other.ref_ ^ 1U) ^ 1U};
}

mata::BDD mata::BDD::operator!() const { return {manager_, ref_ ^ 1U}; }

bool mata::BDD::leq(const BDD& other) const {
	MATA_ASSERT(manager_ != nullptr && manager_ == other.manager_);
	return manager_->impl_->disjoint(ref_, other.ref_ ^ 1U);
}

bool mata::BDD::is_zero() const { return ref_ == BddManager::FALSE_REF; }

bool mata::BDD::is_one() const { return ref_ == BddManager::TRUE_REF; }

size_t mata::BDD::node_count() const {
	MATA_ASSERT(manager_ != nullptr);
	const auto& nodes{manager_->impl_->nodes};
	std::vector<bool> visited(nodes.size(), false);
	std::vector<uint32_t> worklist{ref_ >> 1U};
	size_t count{0};
	while (!worklist.empty()) {
		const uint32_t index{worklist.back()};
		worklist.pop_back();
		if (visited[index]) { continue; }
		visited[index] = true;
		++count;
		if (index != 0) {
			worklist.push_back(nodes[index].low >> 1U);
			worklist.push_back(nodes[index].high >> 1U);
		}
	}
	return count;
}

bool mata::BDD::eval(const std::span<const bool> assignment) const {
	MATA_ASSERT(manager_ != nullptr);
	const BddManager::Impl& impl{*manager_->impl_};
	uint32_t ref{ref_};
	while ((ref >> 1U) != 0) {
		const uint32_t var{impl.var_of(ref)};
		MATA_ASSERT(var < assignment.size());
		ref = assignment[var] ? impl.high_of(ref) : impl.low_of(ref);
	}
	return ref == BddManager::TRUE_REF;
}
