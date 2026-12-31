/** @file
 * @brief Classes for synchronized iteration.
 */

#ifndef MATA_SYNCHRONIZED_ITERATOR_HH
#define MATA_SYNCHRONIZED_ITERATOR_HH

#include <algorithm>
#include <cstddef>
#include <iterator>
#include <stdexcept>
#include <vector>

#include "assert.hh"

namespace mata::utils {

/** @page synchronized_iterator Synchronized Iterator
 * Two classes that provide "synchronized" iterators through a vector of ordered vectors,
 * (or of some ordered OrdContainer that have a similar iterator),
 * needed in computation of post in subset construction, product, and determinization.
 *
 * The Type stored in OrdContainers must be comparable with `<`,`>`,`==`,`!=`,`<=`,`>=`,
 * and it must be a total (linear) ordering.
 * The intended usage in, for instance, determinization is for Type to be StatePost. StatePost is ordered by the
 * symbol.
 *
 * SynchronisedIterator is the base class holding the data shared by both synchronized iterators. The hierarchy is
 * non-polymorphic on purpose: every user instantiates one of the two derived classes directly, so the base needs no
 * vtable.
 * It stores a vector of end-iterators for the OrdContainer v and a vector of current positions.
 * They are filled in using the function push_back(begin,end), that adds begin and end iterators of v to positions and
 *  ends, respectively.
 * Method advance advances all positions forward so that they are synchronized on the next smallest equiv class
 * (next symbol in the case of StatePost).
 *
 * There are two versions of the class.
 * i) In product, ALL positions must point to currently the smallest equiv. class (Moves with the same symbol).
 * Method get_current then returns the vector of all position iterators, synchronized.
 * ii) In determinization, it is enough that there EXISTS a position that points to the smallest class.
 * Method get_current then returns the vector of only those positions that point to the smallest equiv. class.
 *
 * Usage: 0) construct, 1) fill in using @c SynchronizedIterator::push_back(), iterate using
 *  @c SynchronizedIterator::advance() and @c SynchronizedIterator::get_current(), 2) @c SynchronizedIterator::reset()
 *  and go back to 1).
 *
 * @note The memory allocated internally for positions and ends is kept after @c SynchronizedIterator::reset(), so it is
 *  advisable to use the same iterator for many iterations, as opposed to creating a new one for each iteration.
 */

/// Synchronized iteration.
template <typename Iterator> class SynchronizedIterator {
  public:
	std::vector<Iterator> positions{};
	std::vector<Iterator> ends{};

	/// @param size Number of elements to reserve up-front for positions and ends.
	explicit SynchronizedIterator(const size_t size = 0) {
		positions.reserve(size);
		ends.reserve(size);
	}

	/** This is supposed to be called only before an iteration,
	 * after constructor of reset.
	 * Calling after advance breaks the iterator.
	 * Specifies begin and end of one vector, to initialise before the iteration starts.
	 */
	void push_back(const Iterator& begin, const Iterator& end) {
		// Btw, I don't know what I am doing with the const & parameter passing,
		// begin is actually incremented in advance ...? But tests do pass ...
		this->positions.emplace_back(begin);
		this->ends.emplace_back(end);
	}

	/** Empties positions and ends.
	 * Though they should keep the allocated space.
	 * @param size Number of elements to reserve up-front for positions and ends.
	 */
	void reset(const size_t size = 0) {
		positions.clear();
		ends.clear();
		if (size > 0) {
			positions.reserve(size);
			ends.reserve(size);
		}
	}

	void reserve(const size_t size) {
		this->positions.reserve(size);
		this->ends.reserve(size);
	}
};

template <typename Iterator> class SynchronizedUniversalIterator : public SynchronizedIterator<Iterator> {
  public:
	/** "minimum" would be the smallest class bounded from below by all positions that appears in all OrdContainers.
	 * Are we sure that all positions at this class?
	 * Invariant: it can be true only if all positions are indeed synchronized.
	 */
	bool synchronized_at_current_minimum = false;

	/**
	 * Advances all positions to the NEXT minimum and returns true (though the next minimum might be the current state
	 *  if synchronized_at_current_minimum is false), or returns false if positions cannot be synchronized.
	 *
	 * If positions are synchronized to start with, then synchronized_at_current_minimum decides whether to stay or
	 *  advance further.
	 * The general of the algorithm is to synchronize everybody with position[0].
	 *
	 * @pre At least one input was pushed since construction or the last @c reset() (asserted in debug builds);
	 *  universal synchronization over no inputs is not meaningful. In release builds this keeps returning false,
	 *  and both callers (NFT intersection in @c src/nft/intersection.cc and composition in
	 *  @c src/nft/composition.cc) push two inputs anyway.
	 */
	bool advance() {
		MATA_ASSERT(!this->positions.empty());
		// Nothing to synchronize: there is no position to return.
		if (this->positions.empty()) { return false; }

		// If already synchronized, start moving forward by advancing position[0] (and so break synchronization).
		if (this->synchronized_at_current_minimum) {
			++this->positions[0];
			synchronized_at_current_minimum = false;
		}

		// If positions[0] has nowhere to go, then sync is not possible.
		if (this->positions[0] == this->ends[0]) { return false; }

		// Synchronise all positions with position[0].
		for (size_t i = 1, positions_size = this->positions.size(); i < positions_size; ++i) {
			// If some positions has nowhere to go, then sync is not possible.
			if (this->positions[i] == this->ends[i]) { return false; }

			//  Advance position[i] and position[0] to the closest equal values.
			// Remember where position[0] was: when it moves, every earlier position has to be re-synchronized.
			//  Only position[0] is compared with its own earlier value; comparing positions of different containers
			//  (the former 'positions[0] > positions[1]') depended on where the containers lay in memory.
			const Iterator position_0_before{this->positions[0]};
			while (*this->positions[i] != *this->positions[0]) {
				// Advance position[i] to or beyond position[0].
				if (*this->positions[i] < *this->positions[0]) {
					this->positions[i] = skip_below(this->positions[i], this->ends[i], *this->positions[0]);
					if (this->positions[i] == this->ends[i]) { return false; }
				}

				// Advance position[0] to or beyond position[i].
				if (*this->positions[i] > *this->positions[0]) {
					this->positions[0] = skip_below(this->positions[0], this->ends[0], *this->positions[i]);
					if (this->positions[0] == this->ends[0]) { return false; }
				}

				// If position[0] moved, start from position 1 again (i is incremented by the for-loop).
				if (this->positions[0] != position_0_before) {
					i = 0;
					break;
				}
			}
		}
		this->synchronized_at_current_minimum = true;
		return true;
	}

  private:
	/// The first position in [@p first, @p last) not below @p value, given that @p first is below it. Searches
	///  exponentially from @p first when the positions allow it, so a narrow post meeting a wide one skips over the
	///  wide one in logarithmic time and two posts of interleaved symbols still advance one step at a time.
	template <typename Value> static Iterator skip_below(Iterator first, const Iterator last, const Value& value) {
		if constexpr (std::random_access_iterator<Iterator>) {
			for (std::iter_difference_t<Iterator> step{1};; step *= 2) {
				if (step >= last - first) { return std::lower_bound(first + 1, last, value); }
				const Iterator probe{first + step};
				if (!(*probe < value)) { return std::lower_bound(first + 1, probe, value); }
				first = probe;
			}
		} else {
			do { ++first; } while (first != last && *first < value);
			return first;
		}
	}

  public:
	/// Returns the vector of current positions.
	const std::vector<Iterator>& get_current() const { return this->positions; }

	explicit SynchronizedUniversalIterator(const size_t size = 0) : SynchronizedIterator<Iterator>(size) {}

	void reset(const size_t size = 0) {
		SynchronizedIterator<Iterator>::reset(size);
		this->synchronized_at_current_minimum = false;
	}
}; // class SynchronizedUniversalIterator.

template <typename Iterator> class SynchronizedExistentialIterator : public SynchronizedIterator<Iterator> {
  public:
	Iterator get_current_minimum() {
		if (currently_synchronized.empty()) {
			throw std::runtime_error(
				"Trying to get minimum from sync. ex. iterator which has no minimum. Don't do "
				"that ever again or your nose falls off!"
			);
		}
		return currently_synchronized[0];
	}

	std::vector<Iterator> currently_synchronized{}; // Positions that are currently synchronized.
	Iterator next_minimum{}; // The value we should synchronise on after the first next call of advance().

	bool is_synchronized() const { return !currently_synchronized.empty(); }

	/**
	 * Advances all positions just above current_minimum,
	 * that is, to or above next_minimum.
	 * Those at next_minimum are added to currently_synchronized.
	 * Since next_minimum becomes the current minimum,
	 * new next_minimum must be updated too.
	 */
	bool advance() {
		// The next_minimum becomes the current current_minimum.
		auto current_minimum = this->next_minimum;

		// Here we collect the result.
		currently_synchronized.clear();

		for (size_t i = 0, positions_size = this->positions.size(); i < positions_size;) {
			Iterator& position_i_it{this->positions[i]};
			Iterator& end_i_it{this->ends[i]};
			if (position_i_it == end_i_it) {
				// If there is nothing left at the position, it is removed, that is,
				// swapped with a position from the end of the vector,
				// and the vector is shortened.
				// The same is done with ends.
				// Check the bound first: once i == positions_size, the slot at i was popped.
				while (i < positions_size && position_i_it == end_i_it) {
					position_i_it = this->positions[positions_size - 1];
					end_i_it = this->ends[positions_size - 1];
					// This must be here, because in the next call, position_size is set again with positions.size().
					this->positions.pop_back();
					this->ends.pop_back();
					--positions_size;
				}
			}
			// If the i-th position, i.e., where we are now, was erased,
			// then we reached the end of active positions.
			if (i == positions_size) { return !currently_synchronized.empty(); }

			// If we are at the current_minimum, then save it and advance the position.
			if (*position_i_it == *current_minimum) {
				this->currently_synchronized.emplace_back(position_i_it);
				++position_i_it;
				continue;
			}

			// If the position (now larger than current_minimum) is smaller than next_minimum,
			// or next_minimum has not yet been updated, then update the next_minimum.
			if (*this->next_minimum > *position_i_it || *this->next_minimum == *current_minimum) {
				this->next_minimum = position_i_it;
			}

			++i; // This cannot be in the for statement line, because of the continue in the if body above.
		}
		return !currently_synchronized.empty();
	}

	/**
	 * @brief Returns the vector of current still active positions.
	 *
	 * Beware, they will be ordered differently from how there were input into the iterator.
	 * This is due to swapping of the emptied positions with positions at the end.
	 */
	const std::vector<Iterator>& get_current() const { return this->currently_synchronized; }

	void push_back(const Iterator& begin, const Iterator& end) {
		// Empty vector would not have any effect (unlike in the case of the universal iterator).
		if (begin == end) { return; }

		// Initialise next_minimum as the first position at the first vector.
		if (this->positions.empty()) {
			this->next_minimum = begin;
		} else if (*this->next_minimum > *begin) {
			// If the first position is of the new vector is smaller than minimum, update minimum.
			this->next_minimum = begin;
		}

		// Let position point to the beginning the vector,
		// save the end of the vector.
		this->positions.emplace_back(begin);
		this->ends.emplace_back(end);
	}

	// Declared because the positions may be plain pointers, which a copy shares on purpose.
	SynchronizedExistentialIterator(const SynchronizedExistentialIterator&) = default;
	SynchronizedExistentialIterator(SynchronizedExistentialIterator&&) noexcept = default;
	SynchronizedExistentialIterator& operator=(const SynchronizedExistentialIterator&) = default;
	SynchronizedExistentialIterator& operator=(SynchronizedExistentialIterator&&) noexcept = default;
	~SynchronizedExistentialIterator() = default;

	explicit SynchronizedExistentialIterator(const size_t size = 0) : SynchronizedIterator<Iterator>(size) {
		this->currently_synchronized.reserve(size);
	}

	void reset(const size_t size = 0) {
		SynchronizedIterator<Iterator>::reset(size);
		// The iterators of the previous round may be invalid by now, so drop them before anything copies them.
		this->currently_synchronized.clear();
		this->next_minimum = Iterator{};
		if (size > 0) { this->currently_synchronized.reserve(size); }
	}
};

/**
 * In order to make initialization of the sync. iterator nicer than inputting v.begin() and v.end()
 * as the two parameters of the method push_back,
 * this function wraps the method push_back,
 * takes the iterator and v and extracts the v.begin() and v.end() from v.
 *
 * @note Templated on the concrete iterator type: 'SynchronizedExistentialIterator::push_back()' does more than the one
 *  in the base class, and the hierarchy is not polymorphic, so the base type must not appear in the signature.
 */
template <class SynchronizedIteratorType, class Container>
void push_back(SynchronizedIteratorType& i, const Container& container) {
	i.push_back(container.begin(), container.end());
}

} // namespace mata::utils

#endif
