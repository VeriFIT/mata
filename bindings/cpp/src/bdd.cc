/** @file
 * @brief Reduced ordered binary decision diagrams with complement edges.
 */

#include "mata/utils/bdd.hh"
#include "mata/utils/assert.hh"

#include "ffi/bridge/formulas.hh"
#include "ffi/check.hh"

#include <utility>
#include <vector>

using mata::ffi::check;

mata::BddManager::BddManager() : bdds_{ffi::new_bdds().into_raw()} {}

mata::BddManager::~BddManager() { const auto bdds{rust::Box<ffi::Bdds>::from_raw(bdds_)}; }

mata::BDD mata::BddManager::new_var() {
	uint32_t variable{};
	check(bdds_->new_var(variable));
	return {this, variable};
}

uint32_t mata::BddManager::conjunction(const uint32_t lhs, const uint32_t rhs) {
	uint32_t result{};
	check(bdds_->conjunction(lhs, rhs, result));
	return result;
}

mata::BddManager::Partition mata::BddManager::partition(const std::vector<BDD>& sources) {
	std::vector<uint32_t> refs{};
	refs.reserve(sources.size());
	for (const BDD& source : sources) {
		MATA_ASSERT(source.manager_ == this);
		refs.push_back(source.ref_);
	}
	ffi::MintermPartition partition{};
	check(bdds_->partition(refs, partition));

	Partition result{};
	result.minterms.reserve(partition.minterms().size());
	for (const uint32_t minterm : partition.minterms()) { result.minterms.push_back({this, minterm}); }
	result.minterms_of_source = std::move(partition.minterms_of_source());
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
	bool is_subset{false};
	check(manager_->bdds_->is_subset(ref_, other.ref_, is_subset));
	return is_subset;
}

bool mata::BDD::is_zero() const { return ref_ == BddManager::FALSE_REF; }

bool mata::BDD::is_one() const { return ref_ == BddManager::TRUE_REF; }

size_t mata::BDD::node_count() const {
	MATA_ASSERT(manager_ != nullptr);
	size_t num_of_nodes{0};
	check(manager_->bdds_->num_nodes(ref_, num_of_nodes));
	return num_of_nodes;
}

bool mata::BDD::eval(const std::span<const bool> assignment) const {
	MATA_ASSERT(manager_ != nullptr);
	bool is_satisfied{false};
	check(manager_->bdds_->is_satisfied(ref_, assignment, is_satisfied));
	return is_satisfied;
}
