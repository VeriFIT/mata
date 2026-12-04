// Included by composition.cc, inside its anonymous namespace.

const Entry* special_entry(const IntervalPost& post, const Symbol symbol) {
	const auto entries{post.entries()};
	for (auto entry{entries.rbegin()}; entry != entries.rend() && entry->lo >= DONT_CARE; ++entry) {
		if (entry->lo == symbol) { return &*entry; }
	}
	return nullptr;
}

class CursorOperand {
  public:
	struct PlacePosts {
		std::vector<const IntervalPost*> posts{};
		const IntervalPost& operator[](const State place) const { return *posts[place]; }
	};
	struct PlaceLevels {
		std::vector<Level> levels{};
		size_t num_of_levels{0};
		Level operator[](const State place) const { return levels[place]; }
	};
	PlacePosts delta{};
	PlaceLevels levels{};
	const SparseSet<State>& initial;
	const SparseSet<State>& final;

	CursorOperand(const NftIntv& aut, const JumpMode jump_mode) : initial{aut.initial}, final{aut.final} {
		MATA_ASSERT(jump_mode != JumpMode::NoJump);
		const size_t num_of_states{aut.num_of_states()};
		const size_t num_of_levels{aut.levels.num_of_levels};
		levels.num_of_levels = num_of_levels;
		levels.levels.assign(aut.levels.begin(), aut.levels.end());
		levels.levels.resize(num_of_states, 0);
		delta.posts.resize(num_of_states);
		const auto end_of{[&](const State target) -> size_t {
			return levels.levels[target] == 0 ? num_of_levels : levels.levels[target];
		}};
		for (State source{0}; source < num_of_states; ++source) {
			const IntervalPost& post{aut.delta[source]};
			delta.posts[source] = &post;
			const Level source_level{levels.levels[source]};
			const auto is_jump{[&](const Interval label, const State target) {
				const size_t end{end_of(target)};
				if (end <= source_level) {
					throw std::invalid_argument(
						std::format(
							"compose_fast: the transition {} -[{},{}]-> {} goes from level {} back to level {}.",
							source, label.lo, label.hi, target, source_level, end
						)
					);
				}
				return end > source_level + 1u && !(jump_mode == JumpMode::RepeatSymbol && label.is_epsilon() &&
													end == num_of_levels && source_level == 0);
			}};
			const bool has_jump{std::ranges::any_of(post, [&](const Entry& entry) {
				return std::ranges::any_of(entry.targets, [&](const State target) {
					return is_jump(entry.interval(), target);
				});
			})};
			if (!has_jump) { continue; }
			IntervalPost& own_post{own_posts_.emplace_back()};
			for (const Entry& entry : post) {
				Targets own_targets{};
				size_t last_end{source_level + 1u};
				for (const State target : entry.targets) {
					if (is_jump(entry.interval(), target)) {
						last_end = std::max(last_end, end_of(target));
					} else {
						own_targets.push_back(target);
					}
				}
				if (last_end > source_level + 1u) {
					const Interval cursor_label{
						jump_mode == JumpMode::RepeatSymbol ? entry.interval() : Interval{DONT_CARE}
					};
					const State first_cursor{static_cast<State>(levels.levels.size())};
					own_targets.push_back(first_cursor);
					for (size_t level{source_level + 1u}; level < last_end; ++level) {
						Targets cursor_targets{};
						for (const State target : entry.targets) {
							if (end_of(target) == level + 1 && is_jump(entry.interval(), target)) {
								cursor_targets.push_back(target);
							}
						}
						if (level + 1 < last_end) {
							cursor_targets.push_back(static_cast<State>(levels.levels.size() + 1));
						}
						own_posts_.emplace_back().append(cursor_label, std::move(cursor_targets));
						delta.posts.push_back(&own_posts_.back());
						levels.levels.push_back(static_cast<Level>(level));
					}
				}
				own_post.append(entry.interval(), std::move(own_targets));
			}
			delta.posts[source] = &own_post;
		}
	}
	size_t num_of_states() const { return levels.levels.size(); }

  private:
	std::deque<IntervalPost> own_posts_{};
};

template <typename Operand> bool has_fast_epsilon_move(const Operand& aut, const State state) {
	if (aut.levels.num_of_levels == 1) { return false; }
	const Targets* const epsilon{aut.delta[state].find(EPSILON)};
	if (epsilon == nullptr) { return false; }
	return std::ranges::any_of(*epsilon, [&](const State target) { return aut.levels[target] == 0; });
}

template <typename Operand> bool has_only_silent_lhs_only_moves(const Operand& aut, const State state) {
	for (const Entry& entry : aut.delta[state]) {
		if (!entry.interval().is_epsilon()) { return false; }
		if (aut.levels.num_of_levels != 1 &&
			std::ranges::any_of(entry.targets, [&](const State target) { return aut.levels[target] != 0; })) {
			return false;
		}
	}
	return true;
}

template <typename Operand> bool can_move_alone_silently(const Operand& rhs) {
	if (rhs.levels.num_of_levels == 1) { return true; }
	for (State state{0}; state < rhs.num_of_states(); ++state) {
		if (rhs.levels[state] == 0 && has_fast_epsilon_move(rhs, state)) { return true; }
	}
	return false;
}

template <typename Operand> class SynchronizationProperties {
  public:
	const Operand& nft;
	Level sync_level;
	size_t num_of_levels_before_sync;
	size_t num_of_levels_after_sync;
	std::vector<SynchronizationType> sync_types_vec;
	std::vector<uint64_t> sync_symbols_vec;

	SynchronizationProperties(const Operand& aut, const Level level)
		: nft{aut},
		  sync_level{level},
		  num_of_levels_before_sync{level},
		  num_of_levels_after_sync{aut.levels.num_of_levels - level - 1},
		  sync_types_vec(aut.num_of_states(), SynchronizationType::Undefined),
		  sync_symbols_vec(aut.num_of_states(), 0) {
		compute();
	}
	bool may_share_a_symbol(const State state, const SynchronizationProperties& other, const State other_state) const {
		return (sync_symbols_vec[state] & other.sync_symbols_vec[other_state]) != 0;
	}

  private:
	void compute() {
		std::vector<State> stack{};
		for (State root{0}; root < nft.num_of_states(); ++root) {
			if (nft.levels[root] != 0) { continue; }
			stack.push_back(root);
			while (!stack.empty()) {
				const State state{stack.back()};
				stack.pop_back();
				const Level state_level{nft.levels[state]};
				const IntervalPost& post{nft.delta[state]};
				SynchronizationType current{sync_types_vec[state]};
				if (current != SynchronizationType::Undefined && current != SynchronizationType::UnderComputation) {
					continue;
				}
				if (current == SynchronizationType::UnderComputation) {
					current = SynchronizationType::Undefined;
					uint64_t symbols{0};
					for (const Entry& entry : post) {
						for (const State target : entry.targets) {
							if (entry.interval().is_epsilon() && nft.levels.num_of_levels != 1 &&
								nft.levels[target] == 0) {
								continue;
							}
							current |= sync_types_vec[target];
							symbols |= sync_symbols_vec[target];
						}
					}
					sync_types_vec[state] = current;
					sync_symbols_vec[state] = symbols;
					continue;
				}
				if (state_level == sync_level) {
					if (const Entry* const epsilon{special_entry(post, EPSILON)}; epsilon != nullptr) {
						const bool not_only_fast{
							state_level != 0 || nft.levels.num_of_levels == 1 ||
							std::ranges::any_of(epsilon->targets, [&](const State target) {
								return nft.levels[target] != 0;
							})
						};
						if (not_only_fast) { current = SynchronizationType::OnlyOnEpsilon; }
						if (post.size() > 1) { current |= SynchronizationType::OnlyOnSymbol; }
					} else if (!post.empty()) {
						current = SynchronizationType::OnlyOnSymbol;
					}
					sync_types_vec[state] = current;
					uint64_t symbols{0};
					for (const Entry& entry : post) {
						if (!entry.interval().is_epsilon()) { symbols |= synchronization_symbols(entry.interval()); }
					}
					sync_symbols_vec[state] = symbols;
					continue;
				}
				sync_types_vec[state] = SynchronizationType::UnderComputation;
				stack.push_back(state);
				for (const Entry& entry : post) {
					for (const State target : entry.targets) {
						if (entry.interval().is_epsilon() && nft.levels.num_of_levels != 1 && nft.levels[target] == 0) {
							continue;
						}
						if (sync_types_vec[target] != SynchronizationType::Undefined) {
							current |= sync_types_vec[target];
						} else {
							stack.push_back(target);
						}
					}
				}
			}
		}
	}
};

template <bool UseFilter> struct CompositionKey {
	State lhs_state;
	State rhs_state;
	State composition_state;
	EpsilonFilterMode mode;
};
template <> struct CompositionKey<false> {
	State lhs_state;
	State rhs_state;
	State composition_state;
	static constexpr EpsilonFilterMode mode{EpsilonFilterMode::LhsMayMoveAlone};
};

template <bool UseFilter, typename Operand> class FastComposer {
  public:
	FastComposer(
		const Operand& lhs,
		const Operand& rhs,
		const Level lhs_sync_level,
		const Level rhs_sync_level,
		const bool project_out_levels,
		const bool normalize_generated
	)
		: lhs_{lhs},
		  rhs_{rhs},
		  lhs_sync_props_{lhs, lhs_sync_level},
		  rhs_sync_props_{rhs, rhs_sync_level},
		  project_out_{project_out_levels},
		  normalize_generated_{normalize_generated},
		  result_{
			  NftIntv::with_levels(lhs.levels.num_of_levels + rhs.levels.num_of_levels - (project_out_levels ? 2 : 1))
		  },
		  storage_{make_storage(lhs.num_of_states(), rhs.num_of_states())} {}

	NftIntv run() {
		posts_.resize(result_.num_of_states());
		for (const State lhs_root : lhs_.initial) {
			for (const State rhs_root : rhs_.initial) { result_.initial.insert(create_state(lhs_root, rhs_root, 0)); }
		}
		while (!worklist_.empty()) {
			const CompositionKey<UseFilter> key{worklist_.front()};
			worklist_.pop();
			expand(key);
		}
		finalize_posts();
		if (project_out_ || normalization_ == CompositionNormalization::Trim) { result_.trim(); }
		if (normalization_ == CompositionNormalization::Full) { normalize_fully(result_, JumpMode::NoJump); }
		return std::move(result_);
	}

	void set_normalization(const CompositionNormalization normalization) { normalization_ = normalization; }

  private:
	using Storage = std::array<TwoDimensionalMap<State, false>, UseFilter ? NUMBER_OF_EPSILON_FILTER_MODES : 1>;
	static Storage make_storage(const size_t lhs_states, const size_t rhs_states) {
		return [&]<size_t... I>(std::index_sequence<I...>) {
			return Storage{((void) I, TwoDimensionalMap<State, false>{lhs_states, rhs_states})...};
		}(std::make_index_sequence<UseFilter ? NUMBER_OF_EPSILON_FILTER_MODES : 1>{});
	}
	TwoDimensionalMap<State, false>& storage_for(const EpsilonFilterMode mode) {
		if constexpr (UseFilter) {
			return storage_[static_cast<size_t>(mode)];
		} else {
			return storage_[0];
		}
	}
	void add_transition(const State source, const Interval label, const State target) {
		if (target >= posts_.size()) { posts_.resize(target + 1); }
		posts_[source].emplace_back(label, target);
	}
	void create_epsilon_path(const State source, const size_t length) {
		State current{source};
		Level level{result_.levels[current]};
		for (size_t i{0}; i < length; ++i) {
			const State next{result_.add_state_with_level(++level)};
			posts_.emplace_back();
			add_transition(current, Interval{EPSILON}, next);
			current = next;
		}
		last_epsilon_path_end_ = current;
	}
	void create_epsilon_to(const State source, const State target) {
		const Level source_level{result_.levels[source]};
		const Level target_level{result_.levels[target]};
		const size_t length{(target_level == 0 ? result_.levels.num_of_levels : target_level) - source_level - 1};
		create_epsilon_path(source, length);
		add_transition(last_epsilon_path_end_, Interval{EPSILON}, target);
	}
	State create_state(
		const State first,
		const State second,
		const Level level,
		const bool first_is_lhs = true,
		const EpsilonFilterMode mode = EpsilonFilterMode::LhsMayMoveAlone
	) {
		const auto key{first_is_lhs ? std::pair{first, second} : std::pair{second, first}};
		const auto [state, inserted]{
			storage_for(mode).insert_if_absent(key.first, key.second, static_cast<State>(result_.num_of_states()))
		};
		if (!inserted) { return state; }
		result_.add_state_with_level(level);
		posts_.emplace_back();
		if (level == 0 && ((first_is_lhs && lhs_.final.contains(first) && rhs_.final.contains(second)) ||
						   (!first_is_lhs && rhs_.final.contains(first) && lhs_.final.contains(second)))) {
			result_.final.insert(state);
		}
		if constexpr (UseFilter) {
			worklist_.push({key.first, key.second, state, mode});
		} else {
			worklist_.push({key.first, key.second, state});
		}
		return state;
	}

	void combine_targets(
		const State source,
		const State lhs_state,
		const State rhs_state,
		const Targets& lhs_targets,
		const Targets& rhs_targets,
		const Interval label,
		const bool reconnect,
		const bool vanish
	) {
		const Level target_level{static_cast<Level>((result_.levels[source] + 1) % result_.levels.num_of_levels)};
		if (!vanish) {
			for (const State lhs_target : lhs_targets) {
				for (const State rhs_target : rhs_targets) {
					add_transition(source, label, create_state(lhs_target, rhs_target, target_level));
				}
			}
			return;
		}
		const bool lhs_moves{lhs_sync_props_.sync_level + 1 < lhs_.levels.num_of_levels};
		const Targets& moving{lhs_moves ? lhs_targets : rhs_targets};
		const Targets& stationary{lhs_moves ? rhs_targets : lhs_targets};
		const Operand& moving_aut{lhs_moves ? lhs_ : rhs_};
		for (const State moving_target : moving) {
			for (const Entry& entry : moving_aut.delta[moving_target]) {
				for (const State next : entry.targets) {
					for (const State fixed : stationary) {
						add_transition(
							source, reconnect ? label : entry.interval(),
							create_state(next, fixed, target_level, lhs_moves)
						);
					}
				}
			}
		}
		(void) lhs_state;
		(void) rhs_state;
	}

	void synchronize(
		const State source,
		const State lhs_state,
		const State rhs_state,
		const bool reconnect = false,
		const Interval reconnection_label = Interval{Limits::max_symbol}
	) {
		const bool vanish{!reconnect && project_out_};
		const IntervalPost& lhs_post{lhs_.delta[lhs_state]};
		const IntervalPost& rhs_post{rhs_.delta[rhs_state]};
		const auto pair{[&](const Interval label, const Entry& lhs_entry, const Entry& rhs_entry) {
			if (label.is_epsilon()) { return; }
			combine_targets(
				source, lhs_state, rhs_state, lhs_entry.targets, rhs_entry.targets,
				reconnect ? reconnection_label : label, reconnect, vanish
			);
		}};
		size_t i{0};
		size_t j{0};
		while (i < lhs_post.size() && j < rhs_post.size()) {
			const Entry& a{lhs_post.entries()[i]};
			const Entry& b{rhs_post.entries()[j]};
			const Symbol lo{std::max(a.lo, b.lo)};
			const Symbol hi{std::min(a.hi, b.hi)};
			if (lo <= hi && lo != DONT_CARE) { pair(Interval{lo, hi}, a, b); }
			if (a.hi < b.hi) {
				++i;
			} else {
				++j;
			}
		}
		// Pair two DONT_CARE entries as DONT_CARE (skipped above so they are not confused with an ordinary interval).
		const Entry* const lhs_dc{special_entry(lhs_post, DONT_CARE)};
		const Entry* const rhs_dc{special_entry(rhs_post, DONT_CARE)};
		if (lhs_dc != nullptr && rhs_dc != nullptr) {
			combine_targets(
				source, lhs_state, rhs_state, lhs_dc->targets, rhs_dc->targets,
				reconnect ? reconnection_label : Interval{DONT_CARE}, reconnect, vanish
			);
		}
		if (lhs_dc != nullptr) {
			for (const Entry& b : rhs_post) {
				if (b.lo >= DONT_CARE) { continue; }
				combine_targets(
					source, lhs_state, rhs_state, lhs_dc->targets, b.targets,
					reconnect ? reconnection_label : b.interval(), reconnect, vanish
				);
			}
		}
		if (rhs_dc != nullptr) {
			for (const Entry& a : lhs_post) {
				if (a.lo >= DONT_CARE) { continue; }
				combine_targets(
					source, lhs_state, rhs_state, a.targets, rhs_dc->targets,
					reconnect ? reconnection_label : a.interval(), reconnect, vanish
				);
			}
		}
	}

	void copy_transition(
		const State source,
		const State copy_state,
		const State stationary_state,
		const bool copy_is_lhs,
		const EpsilonFilterMode mode = EpsilonFilterMode::LhsMayMoveAlone,
		std::queue<std::pair<State, State>>* const waiting_worklist = nullptr
	) {
		const auto& copy_props{copy_is_lhs ? lhs_sync_props_ : rhs_sync_props_};
		const auto& stationary_props{copy_is_lhs ? rhs_sync_props_ : lhs_sync_props_};
		const Operand& copy_aut{copy_props.nft};
		const Level source_level{result_.levels[source]};
		const Level copy_level{copy_aut.levels[copy_state]};
		const Level stationary_level{stationary_props.nft.levels[stationary_state]};
		const bool handle_sync{
			project_out_ && stationary_props.num_of_levels_after_sync == 0 &&
			copy_props.num_of_levels_after_sync == 0 &&
			(!copy_is_lhs || stationary_props.num_of_levels_before_sync == 0) &&
			(waiting_worklist != nullptr || stationary_level == stationary_props.sync_level)
		};
		for (const Entry& entry : copy_aut.delta[copy_state]) {
			for (const State target : entry.targets) {
				if (entry.interval().is_epsilon() && copy_level == 0 && copy_aut.levels.num_of_levels != 1 &&
					copy_aut.levels[target] == 0) {
					continue;
				}
				const Level target_level{copy_aut.levels[target]};
				const SynchronizationType target_sync{copy_props.sync_types_vec[target]};
				const bool can_sync{
					target_level == 0 || target_level > copy_props.sync_level ||
					(waiting_worklist != nullptr
						 ? exist_intersection(target_sync, SynchronizationType::OnlyOnEpsilon)
						 : exist_synchronization(stationary_props.sync_types_vec[stationary_state], target_sync) &&
							   copy_props.may_share_a_symbol(target, stationary_props, stationary_state))
				};
				if (!can_sync) { continue; }
				const size_t length{(target_level == 0 ? copy_aut.levels.num_of_levels : target_level) - copy_level};
				if (handle_sync && target_level == copy_props.sync_level) {
					if (waiting_worklist != nullptr) {
						const Targets* const epsilon{copy_aut.delta[target].find(EPSILON)};
						MATA_ASSERT(epsilon != nullptr);
						for (const State sync_target : *epsilon) {
							add_transition(
								source, entry.interval(),
								create_state(sync_target, stationary_state, 0, copy_is_lhs, mode)
							);
						}
					} else if (copy_is_lhs) {
						synchronize(source, target, stationary_state, true, entry.interval());
					} else {
						synchronize(source, stationary_state, target, true, entry.interval());
					}
					continue;
				}
				const Level new_level{static_cast<Level>((source_level + length) % result_.levels.num_of_levels)};
				if (waiting_worklist != nullptr && new_level != 0) {
					State new_state;
					if (const auto it{waiting_states_.find(target)}; it != waiting_states_.end()) {
						new_state = it->second;
					} else {
						new_state = result_.add_state_with_level(new_level);
						posts_.emplace_back();
						waiting_states_.emplace(target, new_state);
						waiting_worklist->emplace(new_state, target);
					}
					add_transition(source, entry.interval(), new_state);
				} else {
					add_transition(
						source, entry.interval(), create_state(target, stationary_state, new_level, copy_is_lhs, mode)
					);
				}
			}
		}
	}

	void model_waiting(
		const State root,
		const State waiting_root,
		const State running_root,
		const bool lhs_waiting,
		const EpsilonFilterMode mode
	) {
		waiting_states_.clear();
		const auto& running_props{lhs_waiting ? rhs_sync_props_ : lhs_sync_props_};
		const auto& waiting_props{lhs_waiting ? lhs_sync_props_ : rhs_sync_props_};
		const Level sync_level{running_props.sync_level};
		const Operand& running{running_props.nft};
		const size_t num_epsilons{
			(lhs_waiting ? 0 : waiting_props.num_of_levels_before_sync) +
			((lhs_waiting || running_props.num_of_levels_after_sync == 0) ? waiting_props.num_of_levels_after_sync
																		  : 0) +
			(project_out_ ? 0 : 1)
		};
		if (running.levels.num_of_levels == 1) {
			const Targets* const epsilon{running.delta[running_root].find(EPSILON)};
			MATA_ASSERT(epsilon != nullptr);
			create_epsilon_path(root, result_.levels.num_of_levels - 1);
			for (const State target : *epsilon) {
				add_transition(
					last_epsilon_path_end_, Interval{EPSILON}, create_state(waiting_root, target, 0, lhs_waiting, mode)
				);
			}
			return;
		}
		std::queue<std::pair<State, State>> waiting{};
		State first{root};
		if (lhs_waiting && waiting_props.num_of_levels_before_sync > 0) {
			create_epsilon_path(root, waiting_props.num_of_levels_before_sync);
			first = last_epsilon_path_end_;
		}
		waiting.emplace(first, running_root);
		while (!waiting.empty()) {
			auto [source, running_state]{waiting.front()};
			waiting.pop();
			const Level running_level{running.levels[running_state]};
			const bool first_transition{running_state == running_root && source == first};
			const bool at_sync{running_level == sync_level && (running_level != 0 || first_transition)};
			if (at_sync) {
				const bool last{running_level == running.levels.num_of_levels - 1};
				if (num_epsilons > 1) {
					create_epsilon_path(source, num_epsilons - 1);
					source = last_epsilon_path_end_;
				}
				const Targets* const epsilon{running.delta[running_state].find(EPSILON)};
				MATA_ASSERT(epsilon != nullptr);
				for (const State target : *epsilon) {
					if (running_level == 0 && running.levels.num_of_levels != 1 && running.levels[target] == 0) {
						continue;
					}
					if (num_epsilons == 0 && !last) {
						waiting.emplace(source, target);
					} else if (last) {
						add_transition(
							source, Interval{EPSILON}, create_state(waiting_root, target, 0, lhs_waiting, mode)
						);
					} else {
						State next;
						if (const auto it{waiting_states_.find(target)}; it != waiting_states_.end()) {
							next = it->second;
						} else {
							next = result_.add_state_with_level(result_.levels[source] + 1);
							posts_.emplace_back();
							waiting_states_.emplace(target, next);
							waiting.emplace(next, target);
						}
						add_transition(source, Interval{EPSILON}, next);
					}
				}
			} else if (running_level == 0 && !first_transition) {
				create_epsilon_to(source, create_state(running_state, waiting_root, 0, true, mode));
			} else {
				copy_transition(source, running_state, waiting_root, !lhs_waiting, mode, &waiting);
			}
		}
	}

	void process_fast_epsilon(
		const State source,
		const State lhs_state,
		const State rhs_state,
		const EpsilonFilterMode mode,
		const bool lhs_has_silent,
		const bool lhs_stuck
	) {
		const Targets* const lhs_epsilon{lhs_.delta[lhs_state].find(EPSILON)};
		const Targets* const rhs_epsilon{rhs_.delta[rhs_state].find(EPSILON)};
		if (lhs_epsilon == nullptr && rhs_epsilon == nullptr) { return; }
		std::vector<State> lhs_targets{};
		std::vector<std::pair<State, EpsilonFilterMode>> rhs_targets{};
		if (lhs_epsilon != nullptr && lhs_.levels.num_of_levels != 1 && mode == EpsilonFilterMode::LhsMayMoveAlone) {
			for (const State target : *lhs_epsilon) {
				if (lhs_.levels[target] == 0) { lhs_targets.push_back(target); }
			}
		}
		if (rhs_epsilon != nullptr && rhs_.levels.num_of_levels != 1) {
			for (const State target : *rhs_epsilon) {
				if (rhs_.levels[target] != 0) { continue; }
				if (const auto next{
						epsilon_filter_step(mode, EpsilonFilterAction::SilentRhsOnlyMove, lhs_has_silent, lhs_stuck)
					}) {
					rhs_targets.emplace_back(target, *next);
				}
			}
		}
		if (lhs_targets.empty() && rhs_targets.empty()) { return; }
		create_epsilon_path(source, result_.levels.num_of_levels - 1);
		for (const State target : lhs_targets) {
			add_transition(last_epsilon_path_end_, Interval{EPSILON}, create_state(target, rhs_state, 0));
		}
		for (const auto& [target, next_mode] : rhs_targets) {
			add_transition(
				last_epsilon_path_end_, Interval{EPSILON}, create_state(lhs_state, target, 0, true, next_mode)
			);
		}
	}

	void expand(const CompositionKey<UseFilter>& key) {
		const State lhs_state{key.lhs_state};
		const State rhs_state{key.rhs_state};
		const State source{key.composition_state};
		const EpsilonFilterMode mode{key.mode};
		const Level lhs_level{lhs_.levels[lhs_state]};
		const Level rhs_level{rhs_.levels[rhs_state]};
		const SynchronizationType lhs_sync{lhs_sync_props_.sync_types_vec[lhs_state]};
		const SynchronizationType rhs_sync{rhs_sync_props_.sync_types_vec[rhs_state]};
		if (lhs_level == 0 && rhs_level == 0) {
			const bool wait_lhs{exist_intersection(rhs_sync, SynchronizationType::OnlyOnEpsilon)};
			const bool wait_rhs{exist_intersection(lhs_sync, SynchronizationType::OnlyOnEpsilon)};
			const bool can_sync{
				exist_synchronization(lhs_sync, rhs_sync) &&
				lhs_sync_props_.may_share_a_symbol(lhs_state, rhs_sync_props_, rhs_state)
			};
			const bool rhs_silent{
				UseFilter && ((wait_lhs && rhs_.levels.num_of_levels == 1) || has_fast_epsilon_move(rhs_, rhs_state))
			};
			const bool lhs_silent{
				rhs_silent && (has_fast_epsilon_move(lhs_, lhs_state) || (wait_rhs && lhs_.levels.num_of_levels == 1))
			};
			const bool lhs_stuck{
				rhs_silent && !lhs_.final.contains(lhs_state) && has_only_silent_lhs_only_moves(lhs_, lhs_state)
			};
			process_fast_epsilon(source, lhs_state, rhs_state, mode, lhs_silent, lhs_stuck);
			if (wait_lhs) {
				const auto next{epsilon_filter_step(
					mode,
					rhs_.levels.num_of_levels == 1 ? EpsilonFilterAction::SilentRhsOnlyMove
												   : EpsilonFilterAction::NonSilentRhsOnlyMove,
					lhs_silent, lhs_stuck
				)};
				if (next) { model_waiting(source, lhs_state, rhs_state, true, *next); }
			}
			if (wait_rhs) {
				const auto next{epsilon_filter_step(
					mode,
					lhs_.levels.num_of_levels == 1 ? EpsilonFilterAction::SilentLhsOnlyMove
												   : EpsilonFilterAction::NonSilentLhsOnlyMove,
					lhs_silent, lhs_stuck
				)};
				if (next) { model_waiting(source, rhs_state, lhs_state, false, *next); }
			}
			if (!can_sync) { return; }
		}
		const bool step_lhs{lhs_level != lhs_sync_props_.sync_level && (lhs_level != 0 || rhs_level == 0)};
		const bool step_rhs{rhs_level != rhs_sync_props_.sync_level};
		if (step_lhs) {
			copy_transition(source, lhs_state, rhs_state, true);
		} else if (step_rhs) {
			copy_transition(source, rhs_state, lhs_state, false);
		} else {
			synchronize(source, lhs_state, rhs_state);
		}
	}

	void finalize_posts() {
		IntervalPostBuilder builder{};
		for (State source{0}; source < posts_.size(); ++source) {
			for (const auto& [label, target] : posts_[source]) { builder.add(label, target); }
			result_.delta.mutable_post(source) = builder.build();
		}
		posts_.clear();
		posts_.shrink_to_fit();
	}

	const Operand& lhs_;
	const Operand& rhs_;
	const SynchronizationProperties<Operand> lhs_sync_props_;
	const SynchronizationProperties<Operand> rhs_sync_props_;
	const bool project_out_;
	const bool normalize_generated_;
	CompositionNormalization normalization_{CompositionNormalization::None};
	NftIntv result_;
	Storage storage_;
	std::queue<CompositionKey<UseFilter>> worklist_{};
	std::unordered_map<State, State> waiting_states_{};
	std::vector<std::vector<std::pair<Interval, State>>> posts_{};
	State last_epsilon_path_end_{Limits::max_state};
};

template <typename Operand>
NftIntv compose_fast_at_once(
	const Operand& lhs,
	const Operand& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out,
	const CompositionNormalization normalization
) {
	const bool normalize_generated{
		normalization == CompositionNormalization::GeneratedOnly || normalization == CompositionNormalization::Full
	};
	NftIntv result;
	if (can_move_alone_silently(rhs)) {
		FastComposer<true, Operand> composer{
			lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, normalize_generated
		};
		composer.set_normalization(normalization);
		result = composer.run();
	} else {
		FastComposer<false, Operand> composer{
			lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, normalize_generated
		};
		composer.set_normalization(normalization);
		result = composer.run();
	}
	return result;
}

void check_no_jump_shape(const std::string_view caller, const std::string_view side, const NftIntv& aut) {
	has_no_jump_shape(aut, [&](const State source, const Interval label, const State target) {
		throw std::invalid_argument(
			std::format(
				"{}: the {} transition {} -[{},{}]-> {} goes from level {} to level {}, which JumpMode::NoJump does "
				"not read: "
				"a transition goes to the next level, or is an EPSILON transition from level 0 to level 0.",
				caller, side, source, label.lo, label.hi, target, aut.levels[source], aut.levels[target]
			)
		);
	});
}

NftIntv compose_fast_checked(
	const std::string_view caller,
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	check_sync_level_in_range(caller, "lhs", lhs, lhs_sync_level);
	check_sync_level_in_range(caller, "rhs", rhs, rhs_sync_level);
	check_result_num_of_levels(caller, lhs, rhs, 1, project_out);
	// Interval cursors do not carry a concrete symbol through a RepeatSymbol jump. Keep the exact widened
	// construction for jumps, and for generated-state normalization until its interval-post port is available.
	if ((jump_mode != JumpMode::NoJump && (lhs.contains_jump_transitions() || rhs.contains_jump_transitions())) ||
		normalization == CompositionNormalization::GeneratedOnly || normalization == CompositionNormalization::Full) {
		return NftIntv::from_nft(
			nft::algorithms::compose_fast(
				lhs.to_nft(), rhs.to_nft(), lhs_sync_level, rhs_sync_level, project_out, jump_mode, normalization
			)
		);
	}
	if (jump_mode == JumpMode::NoJump) {
		check_no_jump_shape(caller, "lhs", lhs);
		check_no_jump_shape(caller, "rhs", rhs);
		return compose_fast_at_once(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, normalization);
	}
	const CursorOperand lhs_operand{lhs, jump_mode};
	const CursorOperand rhs_operand{rhs, jump_mode};
	if (lhs_operand.num_of_states() == lhs.num_of_states() && rhs_operand.num_of_states() == rhs.num_of_states()) {
		return compose_fast_at_once(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, normalization);
	}
	return compose_fast_at_once(lhs_operand, rhs_operand, lhs_sync_level, rhs_sync_level, project_out, normalization);
}
