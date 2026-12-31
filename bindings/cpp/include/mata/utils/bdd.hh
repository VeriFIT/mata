/** @file
 * @brief Reduced ordered binary decision diagrams (ROBDDs) over Boolean variables, as mintermization needs them.
 */

#ifndef MATA_UTILS_BDD_HH
#define MATA_UTILS_BDD_HH

#include <cstddef>
#include <cstdint>
#include <functional>
#include <span>
#include <vector>

namespace mata::ffi {
struct Bdds;
} // namespace mata::ffi

namespace mata {

class BddManager;
class Mintermization;

/**
 * @brief A Boolean function, a handle to a node of the BDDs of a @c BddManager.
 *
 * The BDDs are reduced, ordered (by the creation order of the variables), and use complement edges, so two handles of
 *  the same manager are equal exactly when they stand for the same function. A handle is valid while its manager
 *  lives; a default-constructed one belongs to no manager and may only be assigned to, compared, or hashed.
 *
 * Conjunction and disjunction throw @c std::length_error if the manager gets too many nodes.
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
	friend class Mintermization;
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
 *  nor movable, as its BDDs point to it; hold it through a pointer to move it. It has at most 2^24 nodes.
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
	/// @throws std::length_error If there are too many variables or nodes.
	BDD new_var();

  private:
	friend class BDD;
	friend class Mintermization;

	static constexpr uint32_t TRUE_REF{0};
	static constexpr uint32_t FALSE_REF{1};

	/// The minterms of a sequence of functions, see @c Mintermization::MintermPartition.
	struct Partition {
		std::vector<BDD> minterms{};
		std::vector<std::vector<size_t>> minterms_of_source{};
	};

	uint32_t conjunction(uint32_t lhs, uint32_t rhs);
	Partition partition(const std::vector<BDD>& sources);

	/// The nodes and the variables of symbols, which the destructor frees.
	ffi::Bdds* const bdds_;
};

} // namespace mata

template <> struct std::hash<mata::BDD> {
	size_t operator()(const mata::BDD& bdd) const noexcept {
		return std::hash<const void*>{}(bdd.manager_) ^ std::hash<uint32_t>{}(bdd.ref_);
	}
};

#endif // MATA_UTILS_BDD_HH
