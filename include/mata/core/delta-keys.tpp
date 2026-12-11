/** @file
 * @brief Member definitions of @c mata::posts::DeltaBase for the keys in use.
 */

#ifndef MATA_CORE_DELTA_KEYS_TPP
#define MATA_CORE_DELTA_KEYS_TPP

#include <algorithm>
#include <cstddef>
#include <format>
#include <optional>
#include <vector>

namespace mata::posts {

template <typename P, typename TT>
template <ExtensibleAlphabet A>
	requires std::same_as<typename A::Symbol, typename P::Key> && Printable<typename P::Key>
void DeltaBase<P, TT>::add_keys_to(A& target_alphabet) const {
	// Distinct keys only: a key used by n posts would otherwise be converted and hashed n times.
	for (const auto key : get_used_keys()) {
		// The reserved keys, epsilons included, sort last and are no letters.
		if (key > Reserved<0>::max_ordinary) { break; }
		target_alphabet.update_next_symbol_value(key);
		target_alphabet.try_add_new_symbol(std::format("{}", key), key);
	}
}

template <typename P, typename TT>
utils::OrdVector<typename P::Key> DeltaBase<P, TT>::get_used_keys() const
	requires std::totally_ordered<typename P::Key>
{
	using Symbol = typename P::Key;
	// Keep small alphabets sorted incrementally; retain the full sort/deduplicate for wider alphabets,
	// so many distinct symbols cannot make insertion quadratic.
	std::vector<Symbol> symbols{};
	size_t num_distinct{0};
	bool incremental{true};
	for (const PostType& state_post : state_posts_) {
		// For sorted symobls, we can search from the last found. (For small automata this is up to 20% faster.)
		size_t search_from{0};
		for (const Entry& symbol_post : state_post) {
			const Symbol symbol{symbol_post.key()};
			if (!incremental) {
				symbols.push_back(symbol);
			} else if (symbols.empty() || symbols.back() < symbol) {
				if (num_distinct == 64) {
					incremental = false;
				} else {
					++num_distinct;
				}
				symbols.push_back(symbol);
			} else if (symbols.back() != symbol) {
				if (num_distinct == 64) {
					incremental = false;
					symbols.push_back(symbol);
				} else {
					const auto position{std::lower_bound(
						symbols.begin() + static_cast<std::ptrdiff_t>(search_from), symbols.end(), symbol
					)};
					search_from = static_cast<size_t>(position - symbols.begin()) + 1;
					if (position == symbols.end() || *position != symbol) {
						symbols.insert(position, symbol);
						++num_distinct;
					}
				}
			}
		}
	}
	if (incremental) { return utils::OrdVector<Symbol>{utils::sorted_unique, std::move(symbols)}; }
	return utils::OrdVector<Symbol>{std::move(symbols)};
}

template <typename P, typename TT>
std::optional<typename P::Key> DeltaBase<P, TT>::get_max_key() const
	requires std::totally_ordered<typename P::Key>
{
	std::optional<typename P::Key> max{};
	for (const PostType& state_post : state_posts_) {
		for (const Entry& symbol_post : state_post) {
			if (!max || symbol_post.key() > *max) { max = symbol_post.key(); }
		}
	}
	return max;
}

} // namespace mata::posts.

#endif // MATA_CORE_DELTA_KEYS_TPP
