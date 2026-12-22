#include <limits>
#include <sstream>
#include <string>
#include <vector>

#include "glue.hh"
#include "mata/utils/closed-set.hh"
#include "mata/utils/two-dimensional-map.hh"

namespace {
using UInt = uint32_t;
using Set = mata::ClosedSet<UInt>;
using Kind = mata::ClosedSetType;
using mata::utils::TwoDimensionalMap;

// Invalid assertion inputs cannot be passed to libmata in either debug or release.
constexpr const char* incompatible = "! closed sets must have the same closure direction and carrier\n";
constexpr const char* invalid_key = "! key is outside its map dimension\n";

template <class F> void for_seed_edge(const Nfa& aut, F&& visit) {
	size_t count{};
	for (UInt source{}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& post : aut.delta[source]) {
			for (const auto target : post.targets) {
				visit(count, source, post.symbol, target);
				if (++count == 64) { return; }
			}
		}
	}
}

Set::Node node_from_states(const auto& states) {
	std::vector<UInt> node;
	for (const auto state : states) {
		node.push_back(state % 8);
		if (node.size() == 8) { break; }
	}
	return Set::Node{std::move(node)};
}

bool compatible(const Set& lhs, const Set& rhs) {
	return lhs.type() == rhs.type() && lhs.get_min() == rhs.get_min() && lhs.get_max() == rhs.get_max();
}

std::string closed_sets(const Nfa& aut) {
	std::ostringstream out;
	out << std::boolalpha;
	const auto initial{node_from_states(aut.initial)};
	const auto final{node_from_states(aut.final)};
	const Set::Node outside{8, static_cast<UInt>(aut.num_of_states() % 8)};
	for (const auto kind : {Kind::UpwardClosedSet, Kind::DownwardClosedSet}) {
		Set left(kind, 0, 7), right(kind, 0, 7);
		for_seed_edge(aut, [&](size_t, UInt source, UInt symbol, UInt target) {
			left.insert(Set::Node{source % 8, target % 8});
			right.insert(Set::Node{symbol % 8, target % 8});
		});
		out << left << right;
		for (const auto* query : {&initial, &final, &outside}) {
			out << left.in_interval(*query) << ' ' << left.contains(*query) << ' ' << right.contains(*query) << '\n';
		}
		if (!initial.empty()) { left.insert(initial); }
		if (!final.empty()) { right.insert(final); }
		const auto united{left.set_union(right)};
		const auto intersected{left.intersection(right)};
		// The C++ >= template uses rhs.antichain instead of rhs.antichain(); reverse <= instead.
		out << (left == right) << ' ' << (left <= right) << ' ' << (right <= left) << ' '
			<< united.contains(Set::Nodes{initial, final}) << '\n';
		const auto other_kind{united.complement()};
		out << left << right << united << intersected << other_kind << intersected.complement();
		const Set different_carrier(kind, 1, 7);
		if (compatible(left, different_carrier)) {
			out << (left <= different_carrier) << '\n';
		} else {
			out << incompatible;
		}
		if (compatible(left, other_kind)) {
			out << left.set_union(other_kind);
		} else {
			out << incompatible;
		}
		if (compatible(left, different_carrier)) {
			out << left.intersection(different_carrier);
		} else {
			out << incompatible;
		}
		if (const Set::Node node{8}; left.in_interval(node)) {
			left.insert(node);
			out << "ok\n";
		} else {
			out << "! node is outside the closed-set carrier\n";
		}
		out << left;
	}
	const Set full(Kind::UpwardClosedSet, 0, 0, Set::Node{}), empty(Kind::UpwardClosedSet, 0, 0);
	out << full << empty << full.complement() << empty.complement();
	const UInt min{2}, max{1};
	if (min <= max) {
		out << Set(Kind::DownwardClosedSet, min, max) << '\n';
	} else {
		out << "! closed-set minimum exceeds its maximum\n";
	}
	return out.str();
}

template <size_t Limit> std::string pair_map(const Nfa& aut) {
	constexpr UInt height{8}, width{64};
	TwoDimensionalMap<UInt, true, Limit> map(height, width);
	std::ostringstream out;
	out << std::boolalpha;
	const auto row{static_cast<UInt>(aut.num_of_states() % height)};
	UInt max_written{};
	for (UInt i{}; i < 24; ++i) {
		const auto [stored, inserted]{map.insert_if_absent(row, (row + 2 * i) % width, 2 * i)};
		out << stored << ' ' << inserted << '\n';
		max_written = 2 * i;
	}
	for_seed_edge(aut, [&](size_t i, UInt source, UInt, UInt target) {
		const UInt first{source % height}, second{target % width}, value{static_cast<UInt>(i) + 64};
		const auto [stored, inserted]{map.insert_if_absent(first, second, value)};
		out << stored << ' ' << inserted << '\n';
		map.insert(first, second, value);
		max_written = value;
		out << map.get(first, second) << ' ' << map.get_first_inverted(value) << ' ' << map.get_second_inverted(value)
			<< '\n';
	});
	map.insert((row + 1) % height, row, 0);
	for (UInt i{}; i < 24; ++i) {
		out << map.get(row, (row + 2 * i) % width) << ' ' << map.get(row, (row + 2 * i + 1) % width) << '\n';
	}
	for (const UInt value : {0, 1, 46, 128}) {
		if (value <= max_written) {
			out << map.get_first_inverted(value) << '\n' << map.get_second_inverted(value) << '\n';
		} else {
			out << "! value is outside the inverted index\n! value is outside the inverted index\n";
		}
	}
	const auto checked_get = [&out](const auto& input, UInt first, UInt second, UInt rows, UInt cols) {
		if (first < rows && second < cols) {
			out << +input.get(first, second) << '\n';
		} else {
			out << invalid_key;
		}
	};
	checked_get(map, 8, row, height, width);
	if (const UInt second{64}; second < width) {
		map.insert(0, second, 0);
		out << "ok\n";
	} else {
		out << invalid_key;
	}
	checked_get(map, (row + 1) % height, row, height, width);

	using Narrow = TwoDimensionalMap<uint8_t, true, 12>;
	Narrow narrow(3, 4);
	narrow.insert(2, 3, 254);
	if (const auto value{std::numeric_limits<uint8_t>::max()}; value <= Narrow::max_value) {
		narrow.insert(2, 3, value);
		out << "ok\n";
	} else {
		out << "! value does not fit into a matrix cell\n";
	}
	out << +narrow.get(2, 3) << '\n';
	const TwoDimensionalMap<uint8_t> empty(3, 0);
	checked_get(empty, 0, 0, 3, 0);
	if constexpr (sizeof(size_t) == sizeof(uint64_t)) {
		try {
			const TwoDimensionalMap<uint64_t, false, 1> overflow(std::numeric_limits<size_t>::max() / 3 + 1, 3);
			out << "ok\n";
		} catch (const std::length_error& err) { out << "! " << err.what() << '\n'; }
	}
	return out.str();
}
} // namespace

extern "C" {

std::string* mcb_utils_closed_sets(const Nfa* aut) {
	return guarded([&] { return new std::string(closed_sets(*aut)); }, static_cast<std::string*>(nullptr));
}

std::string* mcb_utils_pair_map(const Nfa* aut, uint32_t mode) {
	return guarded(
		[&] {
			switch (mode) {
				case 0:
					return new std::string(pair_map<200'000'000>(*aut));
				case 1:
					return new std::string(pair_map<512>(*aut));
				default:
					return new std::string(pair_map<1>(*aut));
			}
		},
		static_cast<std::string*>(nullptr)
	);
}

} // extern "C"
