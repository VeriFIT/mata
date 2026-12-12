/** @file
 * @brief Epoch-keyed derived caches of @c mata::posts::DeltaBase. Included from @c mata/core/delta.hh.
 */

#ifndef MATA_CORE_DELTA_CACHES_TPP
#define MATA_CORE_DELTA_CACHES_TPP

namespace mata::posts {

template <typename P, typename TT>
bool DeltaBase<P, TT>::has_unique_targets() const
	requires(arity_of<typename P::Nested> == 0)
{
	{
		std::shared_lock lock{determinism_mutex_};
		if (cached_deterministic_targets_.has_value() &&
			cached_deterministic_targets_->first == mutation_epoch_.load(std::memory_order_relaxed)) {
			return cached_deterministic_targets_->second;
		}
	}
	bool unique{true};
	for (const auto& state_post : state_posts_) {
		for (const auto& entry : state_post) {
			if (entry.targets.size() != 1) {
				unique = false;
				break;
			}
		}
		if (!unique) { break; }
	}
	std::unique_lock lock{determinism_mutex_};
	cached_deterministic_targets_.emplace(mutation_epoch_.load(std::memory_order_relaxed), unique);
	return unique;
}

} // namespace mata::posts.

#endif // MATA_CORE_DELTA_CACHES_TPP
