/** @file
 * @brief Reduced ordered binary decision diagrams (ROBDDs) over Boolean variables, as mintermization needs them.
 */

#ifndef MATA_UTILS_BDD_HH
#define MATA_UTILS_BDD_HH

#include <cstddef>
#include <cstdint>
#include <functional>
#include <memory>
#include <span>

namespace mata {

class BddManager;

/**
 * @brief A Boolean function, a handle to a node of the BDDs of a @c BddManager.
 *
 * The BDDs are reduced, ordered (by the creation order of the variables), and use complement edges, so two handles of
 *  the same manager are equal exactly when they stand for the same function. A handle is valid while its manager
 *  lives; a default-constructed one belongs to no manager and may only be assigned to, compared, or hashed.
 */
class BDD {
  public:
	BDD() = default;

	BDD operator*(const BDD& other) const; ///< Conjunction.
	BDD operator+(const BDD& other) const; ///< Disjunction.
	BDD operator!() const; ///< Negation.
	BDD& operator*=(const BDD& other) { return *this = *this * other; }
	BDD& operator+=(const BDD& other) { return *this = *this + other; }
	/// Whether this function implies @p other.
	bool leq(const BDD& other) const;
	bool operator<=(const BDD& other) const { return leq(other); }
	bool is_zero() const;
	bool is_one() const;
	/// The number of nodes of the diagram, the constant node included.
	size_t node_count() const;
	/// The value of the function under @p assignment, which gives the value of each variable by its creation order.
	bool eval(std::span<const bool> assignment) const;

	bool operator==(const BDD& other) const = default;

  private:
	friend class BddManager;
	friend struct std::hash<BDD>;

	BDD(BddManager* const manager, const uint32_t ref) : manager_{manager}, ref_{ref} {}

	BddManager* manager_{nullptr};
	/// The index of the node shifted left by one, with the lowest bit set for a complement edge.
	uint32_t ref_{0};
};

/**
 * @brief Owns the nodes of BDDs and creates their variables and constants.
 *
 * Nodes are never freed before the manager, which suits its use for one mintermization. A manager is neither copyable
 *  nor movable, as its BDDs point to it; hold it through a pointer to move it.
 */
class BddManager {
  public:
	BddManager();
	~BddManager();
	BddManager(const BddManager&) = delete;
	BddManager& operator=(const BddManager&) = delete;
	BddManager(BddManager&&) = delete;
	BddManager& operator=(BddManager&&) = delete;

	BDD one() { return {this, TRUE_REF}; }
	BDD zero() { return {this, FALSE_REF}; }
	/// A new variable, ordered below all the existing ones.
	BDD new_var();

  private:
	friend class BDD;

	static constexpr uint32_t TRUE_REF{0};
	static constexpr uint32_t FALSE_REF{1};

	uint32_t conjunction(uint32_t lhs, uint32_t rhs);

	struct Impl;
	std::unique_ptr<Impl> impl_;
};

} // namespace mata

template <> struct std::hash<mata::BDD> {
	size_t operator()(const mata::BDD& bdd) const noexcept {
		return std::hash<const void*>{}(bdd.manager_) ^ std::hash<uint32_t>{}(bdd.ref_);
	}
};

#endif // MATA_UTILS_BDD_HH
