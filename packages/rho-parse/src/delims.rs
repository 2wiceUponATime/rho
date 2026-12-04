use std::ops::{Index, IndexMut};

use nonmax::NonMaxU32;
use rho_ast::token::{Delimiter, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

#[derive(Clone, Copy)]
struct Frame {
    delim: Delimiter,
    open: Partner,
    indentation: u32,
}

#[derive(Default)]
struct SingleHyp {
    stack: Vec<Frame>,
}

impl SingleHyp {
    pub const fn new() -> Self {
        Self { stack: vec![] }
    }
}

struct Node {
    frame: Frame,
    parent: Option<NonMaxU32>,
}

struct PairNode {
    open: Partner,
    close: Partner,
    parent: Option<NonMaxU32>,
}

struct Hyp {
    top: u32,
    pairs: Option<NonMaxU32>,
    cost: u32,
}

struct Beam {
    nodes: Vec<Node>,
    pairs: Vec<PairNode>,
    hyps: Vec<Hyp>,
}

impl Beam {
    pub fn pair(&mut self, node: PairNode) -> NonMaxU32 {
        let idx = self.pairs.len() as u32;
        self.pairs.push(node);
        NonMaxU32::new(idx).expect("delimiter matcher overflow")
    }
}

impl From<SingleHyp> for Beam {
    fn from(value: SingleHyp) -> Self {
        let hyps = vec![Hyp {
            top: value.stack.len() as u32 - 1,
            pairs: None,
            cost: 0,
        }];
        let nodes = value
            .stack
            .into_iter()
            .enumerate()
            .map(|(i, frame)| Node {
                frame,
                parent: NonMaxU32::new((i as u32).wrapping_sub(1)),
            })
            .collect();
        Self {
            nodes,
            pairs: vec![],
            hyps,
        }
    }
}

enum SearchState {
    Single(SingleHyp),
    Beam(Box<Beam>),
}

pub struct Search {
    state: SearchState,
    pos: u32,
    // Used by the single-hypothesis state
    partners: Vec<Option<Partner>>,
}

impl Search {
    pub const fn new() -> Self {
        Self {
            state: SearchState::Single(SingleHyp::new()),
            pos: 0,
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
                SearchState::Beam(beam) => todo!(),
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
                            // Stray closing delimiter, skip it
                            let mut beam = Beam::from(std::mem::take(hyp));
                            // Mismatched closing delimiter
                            let pairs = Some(beam.pair(PairNode {
                                open: frame.open,
                                close: here,
                                parent: None,
                            }));
                            beam.hyps.push(Hyp {
                                top: beam.nodes.len() as u32 - 1,
                                pairs,
                                cost: frame.indentation.abs_diff(indentation).div_ceil(4),
                            });
                            self.state = SearchState::Beam(Box::new(beam));
                        }
                    } else {
                        todo!()
                    }
                }
                SearchState::Beam(beam) => {}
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
