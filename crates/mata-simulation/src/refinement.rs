//! The simulation as a partition of the states and a relation on its blocks, refined block by block.
//!
//! The docs of the crate name the papers that this algorithm is from.
//!
//! A block keeps, for each label that enters it, the states that lost their last transition under the label to the
//! blocks related to it. Processing such a set splits the blocks at it, since no state in the set can simulate a state
//! with a transition under the label to the block, and unrelates the new blocks. Counters of the transitions of every
//! state to the related blocks find the states that lose their last one.

mod block_relation;
mod counters;

use std::collections::VecDeque;
use std::mem;
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use mata_types::State;
use mata_types::collections::bits::{self, BitMatrix};
use mata_types::collections::partition::{Block, Partition};
use mata_types::collections::slices::Buckets;
use mata_types::ids::{Raw, to_index};
use rustc_hash::FxHashMap;

use self::block_relation::{BlockRelation, BlockSet, Pair};
use self::counters::{CounterRows, Row, Slot};
use crate::PartitionRelation;
use crate::lts::{Label, Lts, offset};

/// A set of states of which copies share the common part.
#[derive(Clone, Debug, Default)]
struct Removed {
    shared: Vec<Rc<[State]>>,
    own: Vec<State>,
}

impl Removed {
    /// A copy that shares the states so far.
    fn copy(&mut self) -> Removed {
        if !self.own.is_empty() {
            self.shared.push(self.own.drain(..).collect());
        }

        self.clone()
    }

    /// The states, part by part.
    fn parts(&self) -> impl Iterator<Item = &[State]> {
        self.shared.iter().map(Rc::as_ref).chain([&*self.own])
    }
}

#[derive(Debug)]
struct EnteredLabel {
    label: Label,
    /// The number of states of the block that the label enters.
    num_states: Raw,
    /// The positions of the counter rows of the label.
    first_row: Raw,
    end_row: Raw,
    /// The states with transitions under the label, but none to a block related to this one, that are not processed
    /// yet.
    removed: Option<Box<Removed>>,
}

impl EnteredLabel {
    fn rows(&self) -> Range<usize> {
        to_index(self.first_row)..to_index(self.end_row)
    }
}

/// What the refinement knows about a block for the labels that enter it.
#[derive(Debug)]
struct Entered {
    /// By ascending label.
    labels: Vec<EnteredLabel>,
    /// The rows of counters of all labels.
    rows: Vec<Row>,
}

impl Entered {
    /// Takes the states removed under `label`, if there are some.
    fn take_removed(&mut self, label: Label) -> Option<Box<Removed>> {
        let position = self
            .labels
            .binary_search_by_key(&label, |entered| entered.label)
            .ok()?;

        self.labels[position].removed.take()
    }
}

/// A post, by its number in the system.
#[derive(Clone, Copy, Debug)]
struct NumberedPost {
    source: State,
    number: Raw,
}

/// The transitions to one state under one label.
#[derive(Clone, Copy, Debug, Default)]
struct Group {
    label: Label,
    /// The positions of the transitions.
    first_edge: Raw,
    end_edge: Raw,
}

/// A transition from `source`.
#[derive(Clone, Copy, Debug, Default)]
struct Edge {
    source: State,
    /// The counter of the source among those of the label.
    slot: Slot,
}

/// The transitions to every state, by label.
#[derive(Debug)]
struct Incoming {
    /// State `r` has the groups from `first_group[r]` to `first_group[r + 1]`, by ascending label.
    first_group: Vec<Raw>,
    groups: Vec<Group>,
    edges: Vec<Edge>,
}

impl Incoming {
    fn new(lts: &Lts, posts: &Buckets<NumberedPost>, counters: &CounterRows) -> Incoming {
        let states = lts.num_states();
        let labels = || (0..lts.num_labels()).map(Label::from);

        // Going through the labels in ascending order gives the groups of every state in this order, too.
        let mut num_groups = vec![0; states];
        let mut num_edges = vec![0; states];
        let mut last_label = vec![None; states];

        for label in labels() {
            for post in posts.get(label.index()) {
                for target in lts.post(to_index(post.number)).targets {
                    num_edges[*target] += 1;
                    let last = last_label[*target].replace(label);

                    if last != Some(label) {
                        num_groups[*target] += 1;
                    }
                }
            }
        }

        let mut next_group = starts(&num_groups);
        let mut next_edge = starts(&num_edges);
        let first_group = next_group.clone();

        let mut groups = vec![Group::default(); to_index(first_group[states])];
        let mut edges = vec![Edge::default(); lts.num_transitions()];
        last_label.fill(None);

        for label in labels() {
            for (index, post) in posts.get(label.index()).iter().enumerate() {
                let edge = Edge {
                    source: post.source,
                    slot: counters.slot(index),
                };

                for target in lts.post(to_index(post.number)).targets {
                    let target = target.index();
                    let last = last_label[target].replace(label);

                    if last != Some(label) {
                        groups[to_index(next_group[target])] = Group {
                            label,
                            first_edge: next_edge[target],
                            end_edge: next_edge[target],
                        };
                        next_group[target] += 1;
                    }

                    edges[to_index(next_edge[target])] = edge;
                    groups[to_index(next_group[target]) - 1].end_edge += 1;
                    next_edge[target] += 1;
                }
            }
        }

        Incoming {
            first_group,
            groups,
            edges,
        }
    }

    /// The groups of the transitions to `state`, by ascending label.
    #[inline]
    fn groups(&self, state: State) -> &[Group] {
        &self.groups
            [to_index(self.first_group[state])..to_index(self.first_group[state.index() + 1])]
    }

    /// The groups of `state` with a label from the range `labels`, or all of its groups if they are fewer than
    /// `min_searched`.
    #[inline]
    fn groups_near(
        &self,
        state: State,
        labels: &RangeInclusive<Label>,
        min_searched: usize,
    ) -> &[Group] {
        let groups = self.groups(state);

        if groups.len() < min_searched {
            return groups;
        }

        let first = groups.partition_point(|group| group.label < *labels.start());
        let end = groups.partition_point(|group| group.label <= *labels.end());

        &groups[first..end]
    }

    /// The transitions of `group`.
    #[inline]
    fn edges_of(&self, group: &Group) -> &[Edge] {
        &self.edges[to_index(group.first_edge)..to_index(group.end_edge)]
    }

    /// The labels of the transitions to `state`, ascending.
    fn labels(&self, state: State) -> impl Iterator<Item = Label> {
        self.groups(state).iter().map(|group| group.label)
    }

    /// The transitions to `state` with `label`.
    #[inline]
    fn edges(&self, state: State, label: Label) -> &[Edge] {
        let groups = self.groups(state);
        let found = groups.binary_search_by_key(&label, |group| group.label);

        found.map_or(&[], |position| self.edges_of(&groups[position]))
    }
}

/// The place of a label in [`Entered`], as the position of the label and that of its first row.
#[derive(Clone, Copy, Debug)]
struct Place {
    label: Raw,
    first_row: Raw,
}

/// Memory that is reused, all empty or zero between two uses.
#[derive(Debug, Default)]
struct Scratch {
    split: Vec<Block>,
    predecessors: BlockSet,
    removed: BlockSet,
    erased: Vec<Pair>,
    blocks: Vec<Block>,
    states_with_label: Vec<Raw>,
    /// Where the labels that enter one block are.
    places: Vec<Option<Place>>,
}

struct Refinement {
    incoming: Incoming,
    partition: Partition<State>,
    relation: BlockRelation,
    counters: CounterRows,
    blocks: Vec<Entered>,
    /// The blocks and labels with removed states. A new set waits at the back and keeps collecting states, so that
    /// fewer sets are processed. The copy of a set for a new block goes first, before the block is split again.
    queue: VecDeque<(Block, Label)>,
    scratch: Scratch,
}

impl Refinement {
    fn new(lts: &Lts, initial: &PartitionRelation) -> Refinement {
        let posts = posts_by_label(lts);
        let counters = CounterRows::new(lts.num_states());
        let incoming = Incoming::new(lts, &posts, &counters);
        let (partition, relation) = split_by_labels(lts, initial);

        let mut refinement = Refinement {
            incoming,
            blocks: Vec::with_capacity(partition.num_blocks()),
            partition,
            relation,
            counters,
            queue: VecDeque::new(),
            scratch: Scratch {
                states_with_label: vec![0; lts.num_labels()],
                places: vec![None; lts.num_labels()],
                ..Scratch::default()
            },
        };
        refinement.count(lts, &posts);

        refinement
    }

    fn run(mut self) -> PartitionRelation {
        while let Some((block, label)) = self.queue.pop_front() {
            self.process(block, label);
        }

        PartitionRelation::new(self.partition.into_block_of(), self.relation.into_rows())
    }

    /// Counts the transitions to the related blocks of every block.
    fn count(&mut self, lts: &Lts, posts: &Buckets<NumberedPost>) {
        let target_blocks: Vec<Block> = lts
            .targets()
            .iter()
            .map(|&target| self.partition.block_of(target))
            .collect();

        let mut is_related = vec![false; self.partition.num_blocks()];
        let mut counts: Vec<Raw> = Vec::new();

        for block in (0..self.partition.num_blocks()).map(Block::from) {
            for related in self.relation.row(block) {
                is_related[related] = true;
            }

            for &state in self.partition.items(block) {
                for label in self.incoming.labels(state) {
                    self.scratch.states_with_label[label] += 1;
                }
            }

            let mut entered = Entered {
                labels: Vec::new(),
                rows: Vec::new(),
            };

            for (label, num_states) in self.scratch.states_with_label.iter_mut().enumerate() {
                if *num_states == 0 {
                    continue;
                }

                let label = Label::from(label);
                let posts = posts.get(label.index());
                counts.clear();
                counts.extend(posts.iter().map(|post| {
                    let targets = &target_blocks[lts.targets_of(to_index(post.number))];

                    targets
                        .iter()
                        .map(|&target| Raw::from(is_related[target]))
                        .sum::<Raw>()
                }));

                let own: Vec<State> = posts
                    .iter()
                    .zip(&counts)
                    .filter(|&(_, &count)| count == 0)
                    .map(|(post, _)| post.source)
                    .collect();

                let removed = (!own.is_empty()).then(|| {
                    self.queue.push_back((block, label));

                    Box::new(Removed {
                        shared: Vec::new(),
                        own,
                    })
                });

                let first_row = position(entered.rows.len());
                entered.rows.extend(self.counters.add_rows(&counts));
                entered.labels.push(EnteredLabel {
                    label,
                    num_states: mem::take(num_states),
                    first_row,
                    end_row: position(entered.rows.len()),
                    removed,
                });
            }

            self.blocks.push(entered);
            is_related.fill(false);
        }
    }

    /// Takes the states removed from `block` under `label`, splits the blocks at them, and unrelates the blocks with a
    /// transition under the label to `block` from the ones of the removed states.
    fn process(&mut self, block: Block, label: Label) {
        let Some(removed) = self.blocks[block].take_removed(label) else {
            return;
        };

        let positions = self.partition.positions(block);
        self.split_at(&removed);

        for &state in self.partition.items_at(positions) {
            for edge in self.incoming.edges(state, label) {
                self.scratch
                    .predecessors
                    .insert(self.partition.block_of(edge.source));
            }
        }

        let mut erased = mem::take(&mut self.scratch.erased);
        self.relation.erase(
            &self.scratch.predecessors,
            &self.scratch.removed,
            &mut erased,
            &mut self.scratch.blocks,
        );
        self.scratch.predecessors.clear();
        self.scratch.removed.clear();

        for pairs in erased.chunk_by(|pair, next| pair.row == next.row) {
            self.uncount(pairs);
        }

        erased.clear();
        self.scratch.erased = erased;
    }

    /// Splits the blocks so that each has either only states of `removed` or none, and collects the former.
    fn split_at(&mut self, removed: &Removed) {
        for states in removed.parts() {
            for &state in states {
                let block = self.partition.block_of(state);

                // A block of one state is not split.
                if self.partition.has_one_item(block) {
                    self.scratch.removed.insert(block);
                } else if self.partition.mark(state) {
                    self.scratch.split.push(block);
                }
            }
        }

        let mut split = mem::take(&mut self.scratch.split);

        for block in split.drain(..) {
            let new = self.partition.split(block);
            if let Some(new) = new {
                self.relation.split(block);
                self.split_entered(block, new);
            }

            self.scratch.removed.insert(new.unwrap_or(block));
        }

        self.scratch.split = split;
    }

    /// Divides the labels that enter `block` between it and the block `new` that was split from it.
    fn split_entered(&mut self, block: Block, new: Block) {
        for &state in self.partition.items(new) {
            for label in self.incoming.labels(state) {
                self.scratch.states_with_label[label] += 1;
            }
        }

        let entered = &mut self.blocks[block];
        let mut split = Entered {
            labels: Vec::new(),
            rows: Vec::new(),
        };

        for old in &mut entered.labels {
            let num_states = mem::take(&mut self.scratch.states_with_label[old.label]);
            if num_states == 0 {
                continue;
            }

            old.num_states -= num_states;
            let is_moved = old.num_states == 0;
            let first_row = position(split.rows.len());
            let rows = entered.rows[old.rows()].iter();

            if is_moved {
                split.rows.extend(rows);
            } else {
                split.rows.extend(rows.map(|&row| self.counters.share(row)));
            }

            let removed = if is_moved {
                old.removed.take()
            } else {
                old.removed.as_mut().map(|removed| Box::new(removed.copy()))
            };

            if removed.is_some() {
                self.queue.push_front((new, old.label));
            }

            split.labels.push(EnteredLabel {
                label: old.label,
                num_states,
                first_row,
                end_row: position(split.rows.len()),
                removed,
            });
        }

        entered.labels.retain(|label| label.num_states != 0);
        self.blocks.push(split);
    }

    /// Takes the transitions to the columns of `pairs`, which share their row, off the counters of the row.
    ///
    /// It is not inlined, as its inner loop needs most registers.
    #[inline(never)]
    fn uncount(&mut self, pairs: &[Pair]) {
        /// With fewer groups of a state per label of the block, a walk over them is faster than a search.
        const MIN_GROUPS_PER_LABEL: usize = 4;

        let block = pairs[0].row;
        let entered = &mut self.blocks[block];

        let (Some(first), Some(last)) = (entered.labels.first(), entered.labels.last()) else {
            return;
        };

        let labels = first.label..=last.label;
        let min_searched = MIN_GROUPS_PER_LABEL * entered.labels.len();

        for (index, label) in entered.labels.iter().enumerate() {
            self.scratch.places[label.label] = Some(Place {
                label: position(index),
                first_row: label.first_row,
            });
        }

        for pair in pairs {
            for &state in self.partition.items(pair.column) {
                for group in self.incoming.groups_near(state, &labels, min_searched) {
                    let Some(place) = self.scratch.places[group.label] else {
                        continue;
                    };

                    for edge in self.incoming.edges_of(group) {
                        let row = to_index(place.first_row) + self.counters.row_of(edge.slot);

                        if self.counters.decrement(&mut entered.rows[row], edge.slot) {
                            let entered = &mut entered.labels[to_index(place.label)];

                            let removed = entered.removed.get_or_insert_with(|| {
                                self.queue.push_back((block, group.label));
                                Box::default()
                            });

                            removed.own.push(edge.source);
                        }
                    }
                }
            }
        }

        for label in &entered.labels {
            self.scratch.places[label.label] = None;
        }
    }
}

/// The greatest simulation within `initial`.
pub(crate) fn simulation(lts: &Lts, initial: &PartitionRelation) -> PartitionRelation {
    Refinement::new(lts, initial).run()
}

/// Splits the blocks of `initial` by the labels of the transitions of their states, and relates the blocks of which the
/// second has all labels of the first.
fn split_by_labels(lts: &Lts, initial: &PartitionRelation) -> (Partition<State>, BlockRelation) {
    let mut blocks: FxHashMap<(Block, &[Label]), Block> = FxHashMap::default();
    let mut firsts = Vec::new();
    let block_of = lts
        .states()
        .map(|state| {
            let key = (initial.blocks()[state], lts.labels(state));

            *blocks.entry(key).or_insert_with(|| {
                firsts.push(state);
                Block::from(firsts.len() - 1)
            })
        })
        .collect();

    let mut within_initial = BitMatrix::new(initial.num_blocks(), firsts.len());
    let mut with_label = BitMatrix::new(lts.num_labels(), firsts.len());

    for (block, &first) in firsts.iter().enumerate() {
        within_initial.insert(initial.blocks()[first].index(), block);
        for label in lts.labels(first) {
            with_label.insert(label.index(), block);
        }
    }

    let mut relation = BlockRelation::default();
    let mut row = vec![0; with_label.words_per_row()];

    for &first in &firsts {
        row.fill(0);
        for other in initial.related_blocks(initial.blocks()[first]) {
            bits::unite(&mut row, within_initial.row(other.index()));
        }

        for label in lts.labels(first) {
            bits::intersect(&mut row, with_label.row(label.index()));
        }

        relation.push_row(bits::ones_of_row(&row).map(Block::from));
    }

    let partition = Partition::new(firsts.len(), block_of, lts.states());

    (partition, relation)
}

/// The posts of the system by their labels, those with the same label by ascending source.
fn posts_by_label(lts: &Lts) -> Buckets<NumberedPost> {
    let posts = lts.states().flat_map(|source| {
        let posts = lts.posts_of(source).zip(lts.labels(source));

        posts.map(move |(post, &label)| {
            let number = offset(post);
            (label.index(), NumberedPost { source, number })
        })
    });

    Buckets::from_items(lts.num_labels(), posts)
}

/// `position` in the memory in which a block keeps the positions of its labels and rows.
fn position(position: usize) -> Raw {
    Raw::try_from(position).expect("the position of a label or row fits into the number of a state")
}

/// The position of the first item of each part of the given sizes, and the end of the last part.
fn starts(sizes: &[Raw]) -> Vec<Raw> {
    let mut end = 0;
    let mut starts = Vec::with_capacity(sizes.len() + 1);
    starts.push(0);
    starts.extend(sizes.iter().map(|size| {
        end += size;

        end
    }));

    starts
}
