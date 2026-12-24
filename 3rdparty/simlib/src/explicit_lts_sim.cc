/*****************************************************************************
 *  Simlib
 *
 *  Copyright (c) 2011  Jiri Simacek <isimacek@fit.vutbr.cz>
 *
 *  Description:
 *    Source for explicit LTS simulation algorithm.
 *
 *****************************************************************************/

// Standard library headers
#include <cmath>
#include <cstdint>
#include <deque>
#include <limits>
#include <ostream>
#include <vector>
#include <algorithm>
#include <memory>
#include <stdexcept>


// simlib headers
#include <mata/simlib/explicit_lts.hh>
#include <mata/simlib/util/binary_relation.hh>
#include <mata/simlib/util/convert.hh>
#include <mata/simlib/util/partition_relation.hh>
#include <mata/simlib/util/smart_set.hh>
#include <mata/simlib/util/simlib.hh>

#include <mata/simlib/util/caching_allocator.hh>
#include <mata/simlib/util/shared_counter.hh>
#include <mata/simlib/util/shared_list.hh>
#include <mata/simlib/util/splitting_relation.hh>


using Simlib::Util::BinaryRelation;
using Simlib::Util::SplittingRelation;
using Simlib::Util::SmartSet;
using Simlib::Util::CachingAllocator;
using Simlib::Util::SharedList;
using Simlib::Util::SharedCounter;
using Simlib::Util::Convert;
using Simlib::Util::PartitionRelation;

typedef CachingAllocator<std::vector<size_t>> VectorAllocator;

struct SharedListInitF
{
	VectorAllocator& allocator_;

	explicit SharedListInitF(VectorAllocator& allocator) : allocator_(allocator) {}

	void operator()(SharedList<std::vector<size_t>>* list)
	{
		auto sublist = this->allocator_();

		sublist->clear();

		list->init(sublist);
	}

};

struct StateListElem
{
	size_t index_;
	struct Block* block_;
	StateListElem* next_;
	StateListElem* prev_;

	static void link(
		StateListElem*   elem1,
		StateListElem*   elem2)
	{
		elem1->next_ = elem2;
		elem2->prev_ = elem1;
	}

};

typedef SharedList<std::vector<size_t>> RemoveList;
typedef CachingAllocator<RemoveList, SharedListInitF> RemoveAllocator;

typedef std::pair<struct Block*, size_t> RemoveQueueElement;
// A new remove set waits at the back and keeps collecting states until it is processed; the copy of a set made
//  for a block split off is processed first (see split()). Processed as a stack, the sets of a dense automaton
//  were mostly processed with one state each (#964).
typedef std::deque<RemoveQueueElement> RemoveQueue;

struct Block
{
	// Arena chunk holding several Blocks; freed only with the engine, since blocks are never
	// destroyed while the simulation runs.
	struct Arena
	{
		std::vector<std::pair<void*, size_t>> chunks_;

		Arena() = default;

		Arena(const Arena&) = delete;
		Arena& operator=(const Arena&) = delete;
		Arena(Arena&&) = delete;
		Arena& operator=(Arena&&) = delete;

		~Arena()
		{
			for (auto& [ptr, count] : this->chunks_) {
				auto* blocks = static_cast<Block*>(ptr);
				for (size_t i = 0; i < count; ++i) { blocks[i].~Block(); }
				::operator delete(ptr);
			}
		}

		// Returns the next raw slot without recording it; call @c commit() after the Block
		// constructor succeeds, so that ~Arena() destroys only fully constructed blocks.
		Block* allocate()
		{
			if (this->chunks_.empty() || this->chunks_.back().second == BLOCKS_PER_CHUNK) {
				void* ptr = ::operator new(BLOCKS_PER_CHUNK * sizeof(Block));
				try {
					this->chunks_.emplace_back(ptr, 0);
				} catch (...) { // the chunk is not registered yet
					::operator delete(ptr);
					throw;
				}
			}
			auto& [ptr, count] = this->chunks_.back();
			return static_cast<Block*>(ptr) + count;
		}

		void commit(const Block* block)
		{
			auto& count = this->chunks_.back().second;
			assert(block == static_cast<Block*>(this->chunks_.back().first) + count);
			++count;
		}
	};

	static constexpr size_t BLOCKS_PER_CHUNK = 1024;
	size_t index_;
	StateListElem* states_;
	size_t size_;
	std::vector<RemoveList*> remove_;
	SharedCounter counter_;
	SmartSet inset_;
	std::vector<StateListElem*> tmp_;

public:

	Block(
		const Simlib::ExplicitLTS&         lts,
		size_t                           index,
		StateListElem*                   states,
		size_t                           size,
		const SharedCounter::Key&        key,
		const SharedCounter::LabelMap&   labelMap,
		const size_t&                    rowSize,
		SharedCounter::Allocator& allocator) :
		index_(index),
		states_(states),
		size_(size),
		remove_(lts.labels()),
		counter_(key, lts.states(), labelMap, rowSize, allocator),
		inset_(lts.labels()), tmp_()
	{
		do
		{
			assert(nullptr != states);

			for (auto& a : lts.bw_labels(states->index_))
			{
				this->inset_.add(a);
			}

			states->block_ = this;
			states = states->next_;
		} while (states != this->states_);
	}

	Block(
		const Simlib::ExplicitLTS&   lts,
		Block&                     parent,
		StateListElem*             states,
		size_t                     size,
		size_t                     index) :
		index_(index),
		states_(states),
		size_(size),
		remove_(lts.labels()),
		counter_(parent.counter_),
		inset_(lts.labels()),
		tmp_()
	{
		do
		{
			assert(nullptr != states);

			for (auto& a : lts.bw_labels(states->index_))
			{
				parent.inset_.remove_strict(a);
				this->inset_.add(a);
			}

			states->block_ = this;
			states = states->next_;
		} while (states != this->states_);
	}

    Block(Block&) = default;

    Block& operator=(const Block&) = delete;
    Block& operator=(Block&&) = delete;

	void move_to_tmp(StateListElem* elem)
	{
		this->tmp_.push_back(elem);
	}

	static bool check_list(StateListElem* elem, size_t size)
	{
		auto first = elem;

		while (size--)
		{
			assert(nullptr != elem);

			elem = elem->next_;
		}

		return elem == first;
	}

	std::pair<StateListElem*, size_t> try_split()
	{
		assert(!this->tmp_.empty());

		if (this->tmp_.size() == this->size_)
		{
			this->tmp_.clear();

			assert(Block::check_list(this->states_, this->size_));

			return std::make_pair(nullptr, 0);
		}

		auto last = this->tmp_.back();
		this->tmp_.pop_back();
		this->states_ = last->next_;
		StateListElem::link(last->prev_, last->next_);

		if (this->tmp_.empty())
		{
			StateListElem::link(last, last);

			assert(Block::check_list(last, 1));
			assert(Block::check_list(this->states_, this->size_ - 1));

			--this->size_;

			return std::make_pair(last, 1);
		}

		auto elem = last;

		for (auto& state : this->tmp_)
		{
			this->states_ = state->next_;

			StateListElem::link(state->prev_, state->next_);
			StateListElem::link(elem, state);

			elem = state;
		}

		StateListElem::link(elem, last);

		auto size = this->tmp_.size() + 1;
		this->tmp_.clear();

		assert(size < this->size_);

		this->size_ -= size;

		assert(Block::check_list(last, size));
		assert(Block::check_list(this->states_, this->size_));

		return std::make_pair(last, size);
	}

	SmartSet& inset()
	{
		return this->inset_;
	}

	size_t index() const
	{
		return this->index_;
	}

	friend std::ostream& operator<<(
		std::ostream&     os,
		const Block&      block)
	{
		assert(block.states_);

		os << block.index_ << " (";

		auto elem = block.states_;

		do
		{
			os << " " << elem->index_;
			elem = elem->next_;
		} while (elem != block.states_);

		return os << " )";
	}
};

class SimulationEngine
{
protected:

	// A predecessor by some label with the key of its counter for the label (see SharedCounter::key_of()).
	struct Pre
	{
		std::uint32_t state_;
		std::uint32_t key_;
	};

	struct PreRange
	{
		const Pre* begin_;
		const Pre* end_;

		const Pre* begin() const { return this->begin_; }
		const Pre* end() const { return this->end_; }
	};

	PreRange pre(size_t label, size_t state) const
	{
		const std::uint32_t* offset = &this->pre_offsets_[label*this->lts_.states() + state];

		return PreRange{this->pre_.data() + offset[0], this->pre_.data() + offset[1]};
	}

	static void check_fits_32_bits(size_t value)
	{
		if (value > std::numeric_limits<std::uint32_t>::max())
		{
			throw std::length_error("simulation: too many states, transitions or counters");
		}
	}

	/// Flattens the predecessors of the LTS; needs @c key_.
	void build_flat_pre()
	{
		const size_t states = this->lts_.states();

		size_t offset = 0;
		this->pre_offsets_.reserve(this->lts_.labels()*states + 1);
		this->pre_offsets_.push_back(0);

		for (size_t a = 0; a < this->lts_.labels(); ++a)
		{
			for (auto& sources : this->lts_.pre(a))
			{
				offset += sources.size();
				this->pre_offsets_.push_back(static_cast<std::uint32_t>(offset));
			}
		}

		check_fits_32_bits(offset);
		this->pre_.reserve(offset);

		for (size_t a = 0; a < this->lts_.labels(); ++a)
		{
			for (auto& sources : this->lts_.pre(a))
			{
				for (auto& q : sources)
				{
					this->pre_.push_back(Pre{
						static_cast<std::uint32_t>(q), this->key_[a*states + q]
					});
				}
			}
		}
	}

	template <class T>
	void make_block(
		const T&   states,
		size_t     blockIndex)
	{
		assert(states.size() > 0);

		auto list = &this->index_[states.back()];

		for (auto& q : states)
		{
			StateListElem::link(list, &this->index_[q]);

			list = list->next_;
			list->index_ = q;
		}

		Block* block = this->block_arena_.allocate();
		new (block) Block(
			this->lts_,
			blockIndex,
			list,
			states.size(),
			this->key_,
			this->label_map_,
			this->row_size_,
			this->counter_allocator_
		);
		this->block_arena_.commit(block);
		this->partition_.push_back(block);
	}

	void enqueue_to_remove(
		Block*   block,
		size_t   label,
		size_t   state)
	{
		if (RemoveList::append(block->remove_[label], state, this->remove_allocator_))
		{
			this->queue_.push_back(std::make_pair(block, label));
		}
	}

	/// Grow `mask` to `size`, never shrink it: a mask reused across the calls of one simulation is
	///  allocated once and only grows, as the partition it indexes only ever appends blocks.
	static void ensure_mask_size(std::vector<char>& mask, size_t size)
	{
		if (mask.size() < size)
		{
			mask.resize(size, false);
		}
	}

	template <class T>
	void build_pre(
		T&               pre,
		StateListElem*   states,
		size_t           label,
		std::vector<char>& blockMask) const
	{
		ensure_mask_size(blockMask, this->partition_.size());

		auto elem = states;

		do
		{
			assert(elem);

			for (auto& pred : this->pre(label, elem->index_))
			{
				auto& block = this->index_[pred.state_].block_;

				assert(block);

				if (blockMask[block->index()])
				{
					continue;
				}

				blockMask[block->index()] = true;
				pre.push_back(block);
			}

			elem = elem->next_;

		} while (elem != states);
	}

	template <class T1, class T2>
	void internal_split(T1& modifiedBlocks, const T2& remove)
	{
		std::vector<char>& blockMask = this->internal_split_mask_;
		ensure_mask_size(blockMask, this->partition_.size());

		for (auto& q : remove)
		{
			assert(q < this->index_.size());

			auto& elem = this->index_[q];
			auto block = elem.block_;

			assert(block);

            block->move_to_tmp(&elem);

			assert(block->index() < this->partition_.size());

			if (blockMask[block->index()])
			{
				continue;
			}

			blockMask[block->index()] = true;
			modifiedBlocks.push_back(block);
		}

		for (auto& block : modifiedBlocks)
		{
			blockMask[block->index()] = false;
		}
	}

	template <class T>
	void fast_split(const T& remove)
	{
		std::vector<Block*>& modifiedBlocks = this->modified_blocks_;
		modifiedBlocks.clear();
        this->internal_split(modifiedBlocks, remove);

		for (auto& block : modifiedBlocks)
		{
			assert(block);

			auto p = block->try_split();

			if (!p.first)
			{
				continue;
			}

			auto newBlock = this->block_arena_.allocate();
			new (newBlock) Block(this->lts_, *block, p.first, p.second, this->partition_.size());
			this->block_arena_.commit(newBlock);

			this->partition_.push_back(newBlock);
			this->relation_.split(block->index_);
		}
	}

	template <class T>
	void split(
		std::vector<char>&     removeMask,
		std::vector<size_t>&   removedBlocks,
		const T&               remove)
	{
		std::vector<Block*>& modifiedBlocks = this->modified_blocks_;
		modifiedBlocks.clear();
        this->internal_split(modifiedBlocks, remove);

		for (auto& block : modifiedBlocks)
		{
			assert(block);

			auto p = block->try_split();

			if (!p.first)
			{
				removeMask[block->index_] = true;
				removedBlocks.push_back(block->index_);

				continue;
			}

			auto newBlock = this->block_arena_.allocate();
			new (newBlock) Block(this->lts_, *block, p.first, p.second, this->partition_.size());
			this->block_arena_.commit(newBlock);

			this->partition_.push_back(newBlock);
			this->relation_.split(block->index_);
			removeMask[newBlock->index_] = true;
			removedBlocks.push_back(newBlock->index_);
			newBlock->counter_.copy_labels(newBlock->inset_, block->counter_);

			for (auto& a : newBlock->inset_)
			{
				if (!block->remove_[a])
				{
					continue;
				}

				// processed next, before the new block is split again and needs another copy
				this->queue_.push_front(std::make_pair(newBlock, a));
				newBlock->remove_[a] = block->remove_[a]->copy();
			}
		}
	}

	// erases (b1, b2) from the relation and decrements the counters of b1 for the predecessors of b2
	template <class Iterator>
	void erase_related(
		Block*            b1,
		Block*            b2,
		const Iterator&   element)
	{
		assert(b1->index_ != b2->index_);
		this->relation_.erase(element);

		const auto& labels{
			(b1->inset_.size() < b2->inset_.size()) ? b1->inset_ : b2->inset_
		};
		const auto& other_labels{
			(b1->inset_.size() < b2->inset_.size()) ? b2->inset_ : b1->inset_
		};

		for (auto a : labels)
		{
			if (!other_labels.contains(a))
			{
				continue;
			}

			auto elem = b2->states_;

			do
			{
				assert(elem);

				for (auto& pred : this->pre(a, elem->index_))
				{
					if (!b1->counter_.decr(pred.key_))
					{
                        this->enqueue_to_remove(b1, a, pred.state_);
					}
				}

				elem = elem->next_;
			} while (elem != b2->states_);
		}
	}

	void process_remove(
		Block*   block,
		size_t   label)
	{
		assert(nullptr != block);

		auto remove = block->remove_[label];
		block->remove_[label] = nullptr;

		assert(remove);

		std::vector<Block*>& preList = this->pre_list_;
		std::vector<char>& removeMask = this->remove_mask_;
		std::vector<size_t>& removedBlocks = this->removed_blocks_;
		preList.clear();
		removedBlocks.clear();
		ensure_mask_size(removeMask, this->lts_.states());
		this->build_pre(preList, block->states_, label, this->build_pre_mask_);
		this->split(removeMask, removedBlocks, *remove);

		// The masks are reused across the calls: clear the entries this call set.
		const auto clear_scratch = [&] {
			for (auto& b2 : removedBlocks)
			{
				removeMask[b2] = false;
			}

			for (auto& b1 : preList)
			{
				this->build_pre_mask_[b1->index_] = false;
			}
		};

		remove->unsafe_release(
		[this](RemoveList *list) {
					this->vector_allocator_.reclaim(list->sublist());
					this->remove_allocator_.reclaim(list);
				 }
        );

		// The pairs to erase are (b1, b2) with b1 in preList and b2 removed: walk the rows of preList or the
		//  columns of the removed blocks, whichever is shorter. On a dense automaton, preList holds most
		//  blocks while a remove set holds a few states.
		size_t rowsSize = 0;
		size_t columnsSize = 0;

		for (auto& b1 : preList)
		{
			rowsSize += this->relation_.row_size(b1->index_);
		}

		for (auto& b2 : removedBlocks)
		{
			columnsSize += this->relation_.column_size(b2);
		}

		if (columnsSize < rowsSize)
		{
			// build_pre() marked exactly the blocks of preList; split() appended blocks after that.
			std::vector<char>& preMask = this->build_pre_mask_;
			ensure_mask_size(preMask, this->partition_.size());

			for (auto& b2 : removedBlocks)
			{
				SplittingRelation::Column column = this->relation_.column(b2);

				for (auto row = column.begin(); row != column.end(); ++row)
				{
					if (preMask[*row])
					{
						this->erase_related(this->partition_[*row], this->partition_[b2], row);
					}
				}
			}

			clear_scratch();

			return;
		}

		for (auto& b1 : preList)
		{
			SplittingRelation::Row row = this->relation_.row(b1->index_);

			for (auto col = row.begin(); col != row.end(); ++col)
			{
				if (removeMask[*col])
				{
					this->erase_related(b1, this->partition_[*col], col);
				}
			}
		}

		clear_scratch();
	}

	static bool is_partition(
		const std::vector<std::vector<size_t>>&    part,
		size_t                                     states)
	{
		std::vector<bool> mask(states, false);

		for (auto& cls : part)
		{
			for (auto& q : cls)
			{
				if (mask[q])
				{
					SIMLIB_INFO("state " << q << " appears in more than one block");

					return false;
				}

				mask[q] = true;
			}
		}

		for (size_t i = 0; i < mask.size(); ++i)
		{
			if (!mask[i])
			{
				SIMLIB_INFO("state " << i << " does not appear anywhere");

				return false;
			}
		}

		return true;
	}

	static bool is_consistent(
		const std::vector<std::vector<size_t>>&   part,
		const BinaryRelation&                     rel)
	{
		if (part.size() != rel.size())
		{
			SIMLIB_INFO("partition and relation sizes differ");

			return false;
		}

		for (size_t i = 0; i < rel.size(); ++i)
		{
			if (!rel.get(i, i))
			{
				SIMLIB_INFO("relation is not reflexive");

				return false;
			}
		}

		return true;
	}

private:

	const Simlib::ExplicitLTS& lts_;

	size_t row_size_;

	VectorAllocator vector_allocator_;
	RemoveAllocator remove_allocator_;
	SharedCounter::Allocator counter_allocator_;

	std::vector<Block*> partition_;
	Block::Arena block_arena_;
	SplittingRelation relation_;

	std::vector<StateListElem> index_;
	RemoveQueue queue_;
	SharedCounter::Key key_;
	std::vector<std::pair<size_t, size_t>> label_map_;

	// The predecessors of state q by label a are pre_[pre_offsets_[i] .. pre_offsets_[i + 1]), i = a*states + q:
	//  the refinement mostly walks them, and finds the states with their counter keys in one array.
	std::vector<Pre> pre_;
	std::vector<std::uint32_t> pre_offsets_;

	// Scratch buffers reused across the calls of one simulation: a call allocates nothing and clears
	//  only the entries it set, instead of zeroing a vector the size of the automaton or of the
	//  partition per removal.
	std::vector<char> build_pre_mask_;
	std::vector<char> internal_split_mask_;
	std::vector<char> remove_mask_;
	std::vector<Block*> pre_list_;
	std::vector<size_t> removed_blocks_;
	std::vector<Block*> modified_blocks_;

	static size_t get_row_size(size_t states)
	{
		size_t treshold = static_cast<size_t>(std::sqrt(states)) >> 1;
		size_t rowSize_ = 32;

		while (rowSize_ <= treshold)
		{
			rowSize_ <<= 1;
		}

		// make room for reference counter
		return rowSize_ - 1;
	}

public:

	explicit SimulationEngine(
		const Simlib::ExplicitLTS& lts) :
            lts_(lts),
            row_size_(SimulationEngine::get_row_size(lts.states())),
            vector_allocator_(),
            remove_allocator_(SharedListInitF(vector_allocator_)),
            counter_allocator_(row_size_ + 1),
            partition_(),
            relation_(lts.states()),
            index_(lts.states()),
            queue_(),
            key_(),
            label_map_(),
            pre_(),
            pre_offsets_()
	{
		assert(!this->index_.empty());
	}

	~SimulationEngine()
	{
		// Blocks live in block_arena_, which destroys them.
	}

	void init(
		const std::vector<std::vector<size_t>>&   partition,
		const BinaryRelation&                     relation)
	{
		assert(SimulationEngine::is_partition(partition, this->lts_.states()));
		assert(SimulationEngine::is_consistent(partition, relation));

		// build counter maps
		std::vector<SmartSet> delta1;
        this->lts_.build_delta1(delta1);

		this->key_.resize(this->lts_.labels()*this->lts_.states(), std::numeric_limits<std::uint32_t>::max());
		this->label_map_.resize(this->lts_.labels());

		size_t x = 0;

		for (size_t a = 0; a < this->lts_.labels(); ++a)
		{
			this->label_map_[a].first = x / this->row_size_;
			this->label_map_[a].second =
				(x + delta1[a].size() - 1) / this->row_size_ + ((!delta1[a].empty()) ? (1) : (0));

			for (auto& q : delta1[a])
			{
				this->key_[a*this->lts_.states() + q] =
					static_cast<std::uint32_t>(SharedCounter::key_of(x++, this->row_size_));
			}
		}

		// checked before the keys are used
		check_fits_32_bits(this->lts_.states());
		check_fits_32_bits(SharedCounter::key_of(x, this->row_size_));
		this->build_flat_pre();

		// initilize patition-relation
		for (size_t i = 0; i < partition.size(); ++i)
		{
            this->make_block(partition[i], i);
		}

		BinaryRelation::IndexType index;
		relation.build_index(index);
		this->relation_.init(index);

		// make initial refinement
		for (size_t a = 0; a < this->lts_.labels(); ++a)
		{
            this->fast_split(delta1[a]);
		}

		assert(this->relation_.size() == this->partition_.size());

		// prune relation
		std::vector<std::vector<size_t>> pre(this->partition_.size());
		std::vector<std::vector<bool>> noPreMask(
			this->lts_.labels(), std::vector<bool>(this->partition_.size())
		);

		for (auto& block : this->partition_)
		{
			auto elem = block->states_;

			do
			{
				for (size_t a = 0; a < this->lts_.labels(); ++a)
				{
					delta1[a].contains(elem->index_)
						? (pre[block->index_].push_back(a), true)
						: (noPreMask[a][block->index_] = true);
				}

				elem = elem->next_;
			} while (elem != block->states_);
		}

		for (auto& b1 : this->partition_)
		{
			auto row = this->relation_.row(b1->index_);

			for (auto& a : pre[b1->index_])
			{
				for (auto col = row.begin(); col != row.end(); ++col)
				{
					assert(a < noPreMask.size());
					assert(*col < noPreMask[a].size());

					if (!noPreMask[a][*col])
					{
						continue;
					}

					assert(b1->index_ != *col);

					this->relation_.erase(col);
				}
			}
		}

		// initialize counters
		std::vector<size_t> remove;

		for (auto& b1 : this->partition_)
		{
			auto row = this->relation_.row(b1->index_);
			std::vector<bool> relatedBlocks(this->partition_.size());

			for (auto& col : row)
			{
				relatedBlocks[col] = true;
			}

			size_t size = 0;

			for (auto& a : b1->inset())
			{
				size = std::max(size, this->label_map_[a].second);
			}

			b1->counter_.resize(size);

			for (auto& a : b1->inset())
			{
				// q has an a-successor in a related block iff its count is nonzero: the others, in the order of
				//  delta1[a], are the initial remove set.
				remove.clear();

				for (auto q : delta1[a])
				{
					size_t count = 0;

					for (auto r : this->lts_.post(a)[q])
					{
						if (relatedBlocks[this->index_[r].block_->index_])
						{
							++count;
						}
					}

					if (count)
					{
						b1->counter_.set(a, q, count);
					}
					else
					{
						remove.push_back(q);
					}
				}

				if (remove.empty())
				{
					continue;
				}

				b1->remove_[a] = new RemoveList(new std::vector<size_t>(remove.begin(), remove.end()));
				this->queue_.push_back(std::make_pair(b1, a));
			}

			b1->counter_.init();
		}

		// From now on, the keys are taken from pre_: free the table, as large as pre_offsets_.
		SharedCounter::Key().swap(this->key_);
	}

	void run()
	{
		while (!this->queue_.empty())
		{
			std::pair<Block*, size_t> tmp(this->queue_.front());
			this->queue_.pop_front();
            this->process_remove(tmp.first, tmp.second);
		}
	}

	void build_result(
		BinaryRelation&    result,
		size_t             size) const
	{
		result.resize(size);

		std::vector<std::vector<size_t>> tmp(this->partition_.size());

		for (size_t i = 0; i < this->partition_.size(); ++i)
		{
			auto elem = this->partition_[i]->states_;

			do
			{
				assert(elem);

				if (elem->index_ < size)
				{
					tmp[i].push_back(elem->index_);
				}

				elem = elem->next_;

			} while (elem != this->partition_[i]->states_);
		}

		for (size_t i = 0; i < this->relation_.size(); ++i)
		{
			for (auto j : const_cast<SplittingRelation*>(&this->relation_)->row(i))
			{
				for (auto& r : tmp[i])
				{
					for (auto& s : tmp[j])
					{
						result.set(r, s, true);
					}
				}
			}
		}
	}

	/// The result on the states below @p size, as the final partition and the relation on its blocks.
	PartitionRelation build_partition_result(
		size_t             size) const
	{
		std::vector<size_t> blockOf(size);

		for (size_t i = 0; i < this->partition_.size(); ++i)
		{
			auto elem = this->partition_[i]->states_;

			do
			{
				if (elem->index_ < size)
				{
					blockOf[elem->index_] = i;
				}

				elem = elem->next_;

			} while (elem != this->partition_[i]->states_);
		}

		PartitionRelation result(std::move(blockOf));

		for (size_t i = 0; i < this->relation_.size(); ++i)
		{
			auto row = const_cast<SplittingRelation*>(&this->relation_)->row(i);
			result.add_row(row.begin(), row.end());
		}

		return result;
	}

	friend std::ostream& operator<<(
		std::ostream&              os,
		const SimulationEngine&    engine)
	{
		os << "partition: " << std::endl;

		for (auto& block : engine.partition_)
		{
			os << *block;
		}

		BinaryRelation relation;

        engine.build_result(relation, engine.partition_.size());

		return os << "relation:" << std::endl << relation;
	}
};

BinaryRelation Simlib::ExplicitLTS::compute_simulation(
	const std::vector<std::vector<size_t>>&   partition,
	const BinaryRelation&                     relation,
	size_t                                    outputSize)
{
	if (0 == outputSize)
	{
		return BinaryRelation{};
	}

	SimulationEngine engine(*this);

	engine.init(partition, relation);
	engine.run();

	BinaryRelation result;

    engine.build_result(result, outputSize);

	return result;
}


PartitionRelation Simlib::ExplicitLTS::compute_block_simulation(
	const std::vector<std::vector<size_t>>&   partition,
	const BinaryRelation&                     relation,
	size_t                                    outputSize)
{
	if (0 == outputSize)
	{
		return PartitionRelation{};
	}

	SimulationEngine engine(*this);

	engine.init(partition, relation);
	engine.run();

	return engine.build_partition_result(outputSize);
}


BinaryRelation Simlib::ExplicitLTS::compute_simulation(
	size_t   outputSize)
{
	std::vector<std::vector<size_t>> partition(1);

	for (size_t i = 0; i < this->states_; ++i)
	{
		partition[0].push_back(i);
	}

	return this->compute_simulation(
            partition, Util::BinaryRelation(1, true), outputSize
    );
}


BinaryRelation Simlib::ExplicitLTS::compute_simulation()
{
	return this->compute_simulation(this->states_);
}


void Simlib::ExplicitLTS::add_transition(size_t q, size_t a, size_t r) {
	if (!symbol_map.contains(a)) { symbol_map[a] = symbol_map.size(); };
	a = symbol_map[a];
	if (a >= this->data_.size())
	{
		this->data_.resize(a + 1);
	}

	if (q >= this->data_[a].first.size())
	{
		if (q >= this->states_)
		{
			this->states_ = q + 1;
		}

		this->data_[a].first.resize(q + 1);
	}

	if (r >= this->data_[a].second.size())
	{
		if (r >= this->states_)
		{
			this->states_ = r + 1;
		}

		this->data_[a].second.resize(r + 1);
	}

	this->data_[a].first[q].push_back(r);
	this->data_[a].second[r].push_back(q);

	++this->transitions_;
}
