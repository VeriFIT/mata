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
	// A dirty count means a mutable_state_post() reference may still be edited without bumping the epoch, so the
	//  cache is neither read nor published until the next count query ends that window.
	const bool count_dirty{count_dirty_.load(std::memory_order_relaxed)};
	if (!count_dirty) {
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
	if (count_dirty) { return unique; }
	std::unique_lock lock{determinism_mutex_};
	cached_deterministic_targets_.emplace(mutation_epoch_.load(std::memory_order_relaxed), unique);
	return unique;
}

} // namespace mata::posts.

#endif // MATA_CORE_DELTA_CACHES_TPP
