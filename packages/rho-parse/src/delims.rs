use std::{
    collections::HashMap,
    fmt,
    hash::{DefaultHasher, Hash, Hasher},
    ops::{Index, IndexMut},
};

use nonmax::NonMaxU32;
use rho_ast::token::{Delimiter, Token};
use rho_data_structures::parent_tree::{Key, ParentTree};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Partner(NonMaxU32);

impl Partner {
    pub fn new(index: u32) -> Self {
        Self(NonMaxU32::new(index).expect("token count overflow"))
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

const BEAM_WIDTH: usize = 8;

fn indentation_diff_cost(a: u32, b: u32) -> u32 {
    a.abs_diff(b).div_ceil(4)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    delim: Delimiter,
    open: Partner,
    indentation: u32,
}

#[derive(Debug, Default)]
struct SingleHyp {
    stack: Vec<Frame>,
}

impl SingleHyp {
    pub const fn new() -> Self {
        Self { stack: vec![] }
    }
}

#[derive(Debug)]
struct Pair {
    open: Partner,
    close: Partner,
}

struct Hyp {
    stack: Option<Key<Frame>>,
    pairs: Option<Key<Pair>>,
    cost: u32,
}

struct Beam {
    frames: ParentTree<Frame>,
    pairs: ParentTree<Pair>,
    hyps: Vec<Hyp>,
}

impl Beam {
    fn signature(hyp: &Hyp, frames: &ParentTree<Frame>) -> u64 {
        let mut hasher = DefaultHasher::new();
        for frame in frames.nodes_from(hyp.stack) {
            frame.delim.hash(&mut hasher);
            frame.indentation.hash(&mut hasher);
        }
        hasher.finish()
    }

    pub fn step_open(&mut self, delim: Delimiter, here: Partner, indentation: u32) {
        for hyp in &mut self.hyps {
            hyp.stack = Some(self.frames.push(
                Frame {
                    delim,
                    open: here,
                    indentation,
                },
                hyp.stack,
            ))
        }
    }

    pub fn step_close(&mut self, delim: Delimiter, here: Partner, indentation: u32) {
        let mut new_hyps = vec![];
        for hyp in &mut self.hyps {
            if let Some(key) = hyp.stack {
                let frame = self.frames[key];
                if frame.delim == delim {
                    hyp.stack = self.frames.parent_of(key);
                } else {
                    // Stray closing delimiter
                    hyp.cost += 1;

                    // Mismatched opening and closing delimiters
                    let pairs = Some(self.pairs.push(
                        Pair {
                            open: frame.open,
                            close: here,
                        },
                        hyp.pairs,
                    ));
                    let parent = self.frames.parent_of(key);
                    new_hyps.push(Hyp {
                        stack: parent,
                        pairs,
                        cost: hyp.cost + indentation_diff_cost(indentation, frame.indentation),
                    });

                    // Pair with the nearest matching opening delimiter, ignoring any above it.
                    // Example: `[ ( ( ]` -> `[ ]`
                    for (i, (key, frame)) in self.frames.entries_from(parent).enumerate() {
                        if frame.delim == delim {
                            let pairs = Some(self.pairs.push(
                                Pair {
                                    open: frame.open,
                                    close: here,
                                },
                                hyp.pairs,
                            ));
                            new_hyps.push(Hyp {
                                stack: self.frames.parent_of(key),
                                pairs,
                                cost: hyp.cost
                                    + i as u32
                                    + indentation_diff_cost(indentation, frame.indentation),
                            });
                            break;
                        }
                    }
                }
            } else {
                hyp.cost += 1;
            }
        }

        let mut hyps: Vec<Hyp> = vec![];
        let mut map: HashMap<u64, usize> = HashMap::new();

        for hyp in self.hyps.drain(..).chain(new_hyps) {
            let sig = Self::signature(&hyp, &self.frames);
            match map.get(&sig) {
                Some(&slot) if hyp.cost < hyps[slot].cost => {
                    hyps[slot] = hyp;
                }
                None if hyps.len() < BEAM_WIDTH => {
                    map.insert(sig, hyps.len());
                    hyps.push(hyp);
                }
                None => {
                    let (slot, max_cost) = hyps
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, h)| h.cost)
                        .map(|(i, h)| (i, h.cost))
                        .unwrap();
                    if hyp.cost < max_cost {
                        // The previous slot contents are invalidated
                        map.remove(&Self::signature(&hyps[slot], &self.frames));

                        map.insert(sig, slot);
                        hyps[slot] = hyp;
                    }
                }
                _ => {}
            }
        }

        self.hyps = hyps;
    }
}

impl From<SingleHyp> for Beam {
    fn from(value: SingleHyp) -> Self {
        let hyps = vec![Hyp {
            stack: value
                .stack
                .len()
                .checked_sub(1)
                .map(|l| Key::from_index(l).expect("delimiter stack overflow")),
            pairs: None,
            cost: 1,
        }];
        let mut nodes = ParentTree::new();
        let mut parent = None;
        for frame in value.stack {
            parent = Some(nodes.push(frame, parent));
        }
        Self {
            frames: nodes,
            pairs: ParentTree::new(),
            hyps,
        }
    }
}

impl fmt::Debug for Beam {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        for hyp in &self.hyps {
            list.entry(&fmt::from_fn(|f| {
                f.debug_struct("Hyp")
                    .field(
                        "stack",
                        &fmt::from_fn(|f| {
                            f.debug_list()
                                .entries(self.frames.nodes_from(hyp.stack))
                                .finish()
                        }),
                    )
                    .field(
                        "pairs",
                        &fmt::from_fn(|f| {
                            f.debug_list()
                                .entries(self.pairs.nodes_from(hyp.pairs))
                                .finish()
                        }),
                    )
                    .field("cost", &hyp.cost)
                    .finish()
            }));
        }
        list.finish()
    }
}

#[derive(Debug)]
enum SearchState {
    Single(SingleHyp),
    Beam(Box<Beam>),
}

#[derive(Debug)]
pub struct Search {
    state: SearchState,
    // Used by the single-hypothesis state
    partners: Vec<Option<Partner>>,
}

impl Search {
    pub const fn new() -> Self {
        Self {
            state: SearchState::Single(SingleHyp::new()),
            partners: vec![],
        }
    }

    fn here(&self) -> Partner {
        Partner::new(self.partners.len() as u32)
    }

    pub fn step(&mut self, token: &Token, indentation: u32) {
        let here = self.here();
        self.partners.push(None);
        if let Some(delim) = token.kind.open_delim() {
            match &mut self.state {
                SearchState::Single(hyp) => hyp.stack.push(Frame {
                    delim,
                    open: here,
                    indentation,
                }),
                SearchState::Beam(beam) => beam.step_open(delim, here, indentation),
            }
        } else if let Some(delim) = token.kind.close_delim() {
            match &mut self.state {
                SearchState::Single(hyp) => {
                    if let Some(&frame) = hyp.stack.last() {
                        if frame.delim == delim {
                            hyp.stack.pop();
                            self[frame.open] = Some(here);
                            self[here] = Some(frame.open);
                        } else {
                            // Stray closing delimiter
                            let mut beam = Beam::from(std::mem::take(hyp));

                            let top = beam.frames.last().unwrap();

                            // Mismatched opening and closing delimiters
                            let pairs = Some(beam.pairs.push(
                                Pair {
                                    open: frame.open,
                                    close: here,
                                },
                                None,
                            ));
                            let parent = beam.frames.parent_of(top);
                            beam.hyps.push(Hyp {
                                stack: parent,
                                pairs,
                                cost: 1 + indentation_diff_cost(indentation, frame.indentation),
                            });

                            // Pair with the nearest matching opening delimiter, ignoring any above it.
                            // Example: `[ ( ( ]` -> `[ ]`
                            for (i, (key, frame)) in beam.frames.entries_from(parent).enumerate() {
                                if frame.delim == delim {
                                    let pairs = Some(beam.pairs.push(
                                        Pair {
                                            open: frame.open,
                                            close: here,
                                        },
                                        None,
                                    ));
                                    beam.hyps.push(Hyp {
                                        stack: beam.frames.parent_of(key),
                                        pairs,
                                        cost: 1
                                            + i as u32
                                            + indentation_diff_cost(indentation, frame.indentation),
                                    });
                                    break;
                                }
                            }
                            self.state = SearchState::Beam(Box::new(beam));
                        }
                    }
                    // TODO: retroactively insert an opener, for example:
                    // fn main() <- track indentation increase without opening delimiter
                    //     println!("Hello, World!");
                    // }
                }
                SearchState::Beam(beam) => {
                    beam.step_close(delim, here, indentation);
                    if beam.hyps.len() == 1 {
                        let hyp = &beam.hyps[0];
                        let mut single = SingleHyp::new();
                        single.stack = beam.frames.nodes_from(hyp.stack).copied().collect();
                        for pair in beam.pairs.nodes_from(hyp.pairs) {
                            self.partners[pair.open.get() as usize] = Some(pair.open);
                            self.partners[pair.close.get() as usize] = Some(pair.close);
                        }
                        self.state = SearchState::Single(single);
                    }
                }
            }
        }
    }
}

impl Default for Search {
    fn default() -> Self {
        Self::new()
    }
}

impl Index<Partner> for Search {
    type Output = Option<Partner>;

    fn index(&self, index: Partner) -> &Self::Output {
        &self.partners[index.get() as usize]
    }
}
impl IndexMut<Partner> for Search {
    fn index_mut(&mut self, index: Partner) -> &mut Self::Output {
        &mut self.partners[index.get() as usize]
    }
}
