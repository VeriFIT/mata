/** @file
 * @brief Reduced ordered binary decision diagrams with complement edges.
 */

#include "mata/utils/bdd.hh"
#include "mata/utils/assert.hh"

#include <algorithm>
#include <limits>
#include <stdexcept>
#include <unordered_map>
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

struct NodeHash {
	size_t operator()(const Node& node) const noexcept {
		uint64_t hash{(static_cast<uint64_t>(node.low) << 32U) | node.high};
		hash ^= static_cast<uint64_t>(node.var) * 0x9E'37'79'B9'7F'4A'7C'15ULL;
		hash ^= hash >> 29U;
		return static_cast<size_t>(hash * 0xBF'58'47'6D'1C'E4'E5'B9ULL);
	}
};

} // namespace

struct mata::BddManager::Impl {
	/// Node 0 is the terminal: reference 0 (@c TRUE_REF) is true, its complement 1 (@c FALSE_REF) is false.
	std::vector<Node> nodes{Node{.var = TERMINAL_VAR, .low = 0, .high = 0}};
	std::unordered_map<Node, uint32_t, NodeHash> unique{};
	/// Conjunctions computed so far, keyed by the ordered pair of the operands.
	std::unordered_map<uint64_t, uint32_t> and_cache{};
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
		const auto [it, inserted]{unique.try_emplace(node, static_cast<uint32_t>(nodes.size()))};
		if (inserted) {
			if (nodes.size() > (std::numeric_limits<uint32_t>::max() >> 1U)) {
				unique.erase(it);
				throw std::length_error("too many BDD nodes");
			}
			nodes.push_back(node);
		}
		return (it->second << 1U) | complement;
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
	const uint64_t key{(static_cast<uint64_t>(lhs) << 32U) | rhs};
	if (const auto it{impl_->and_cache.find(key)}; it != impl_->and_cache.end()) { return it->second; }

	// The recursion goes one variable deeper per call, so its depth is bounded by the number of variables.
	const uint32_t var{std::min(impl_->var_of(lhs), impl_->var_of(rhs))};
	const auto cofactors{[&](const uint32_t ref) {
		return impl_->var_of(ref) == var ? std::pair{impl_->low_of(ref), impl_->high_of(ref)} : std::pair{ref, ref};
	}};
	const auto [lhs_low, lhs_high]{cofactors(lhs)};
	const auto [rhs_low, rhs_high]{cofactors(rhs)};
	const uint32_t low{conjunction(lhs_low, rhs_low)};
	const uint32_t high{conjunction(lhs_high, rhs_high)};
	const uint32_t result{impl_->make(var, low, high)};
	impl_->and_cache.emplace(key, result);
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
	return manager_->conjunction(ref_, other.ref_ ^ 1U) == BddManager::FALSE_REF;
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
