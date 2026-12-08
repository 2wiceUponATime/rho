// SPDX-FileCopyrightText: 2026 Gabe Schrock
// SPDX-FileCopyrightText: Carbon Language project authors

// Based on https://github.com/carbon-language/carbon-lang/blob/faeef144a00be2b3ef4b30474ab7411d56ecb93c/toolchain/lex/mismatched_brackets.cpp

use bitflags::bitflags;
use bitvec::vec::BitVec;
use nonmax::NonMaxU32;

use crate::brackets::{BracketTokenKind::*, analysis::TokenAnalysis};

mod analysis;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenIndex(NonMaxU32);

impl TokenIndex {
    pub fn new(index: u32) -> Self {
        Self(NonMaxU32::new(index).expect("token count overflow"))
    }

    pub fn from_index(index: usize) -> Self {
        index
            .try_into()
            .map(Self::new)
            .expect("token count overflow")
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }

    pub const fn index(self) -> usize {
        self.0.get() as usize
    }
}

const MAX_REGION_ITEMS_FOR_SEARCH: u32 = 1500;
const MAX_BEAM_WIDTH: usize = 16;
const MAX_SEARCH_STACK_DEPTH: usize = 12;
const MAX_OPTIMAL_PATHS: usize = 100;

mod cost {
    pub const REPLACE_CLOSING: u32 = 30;
    pub const REPLACE_OPENING: u32 = 50;

    pub const CLOSE_AT_END: u32 = 12;
    pub const CLOSE_PAREN_AT_END: u32 = 22;
    pub const CLOSE_STRUCT_AT_END: u32 = 20;
    pub const CLOSE_AT_WIDE_GAP: u32 = 6;

    pub const CLOSE_PAREN_BEFORE_SPACED_PERIOD: u32 = 6;
    pub const BRACE_INDENT_MISMATCH_BASE: u32 = 30;
    pub const BRACE_INDENT_MISMATCH_PER_COLUMN: u32 = 20;
}

bitflags! {
    struct CueSet: u8 {}
}

bitflags! {
    struct KindSet: u8 {}
}

struct BracketRule {
    kinds: KindSet,
    /// Every cue listed here must hold.
    when: CueSet,
    unless: CueSet,
    not_all: CueSet,
    any_of: CueSet,
    cost: Option<NonMaxU32>,
}

// TODO: change these for Rho
#[derive(Clone, Copy, PartialEq, Eq)]
enum BracketTokenKind {
    /// `(`
    OpenParen,
    /// `)`
    CloseParen,
    /// `[`
    OpenBracket,
    /// `]`
    CloseBracket,
    /// `{`
    OpenBrace {
        /// Whether this token has struct-like cues (e.g. followed by `.`,
        /// `}`, or `:`).
        is_struct_brace: bool,
    },
    /// `}`
    CloseBrace,
    /// `;`
    Semi,
    /// `,`
    Comma,
    /// `.`
    Dot,
    /// `fn`, `class`, `var`, `if`, `while`, etc.
    StatementIntroducer {
        /// Whether this is a keyword that must be directly
        /// followed by an opening bracket: `if`, `while`, `for`, `match` (which
        /// require `(`), or `forall` (which requires `[`).
        is_paren_keyword: bool,
        /// whether this is the `else` keyword, which
        /// normally directly follows a `}` on the same line.
        is_else_keyword: bool,
    },

    /// A token that is a complete primary expression on its own: an identifier, a
    /// literal, `self`, a type keyword, and so on. A leaf token never directly
    /// follows another leaf token or a close paren or close square bracket, so
    /// such an adjacent pair is evidence that a bracket is missing between them.
    Leaf,

    // The statement-structuring operators, which usually appear outside parens
    // and square brackets, so are a cue that an unclosed one should close before
    // them. `Assignment` (`=`) can also directly follow a `]` (`a[i] = v;`) and
    // `As` commonly appears inside parens as a cast (`(x as T)`), unlike
    // `StructuralOp` (`->` and `where`), so they are distinguished.
    Assignment,
    As,
    StructuralOp,

    /// A comparison or logical operator (`==`, `<`, `and`, ...), which is unlikely
    /// to appear inside square brackets.
    ComparisonOp,

    /// A binding modifier keyword (`ref`, `unused`, `template`), which like a leaf
    /// cannot directly follow a value-ending token.
    ModifierKeyword,

    FileEnd,

    /// Anything else. Must stay last: it bounds the kinds.
    Other,
}

impl BracketTokenKind {
    pub const fn is_opening_bracket(self) -> bool {
        matches!(self, OpenParen | OpenBracket | OpenBrace { .. })
    }

    pub const fn is_closing_bracket(self) -> bool {
        matches!(self, CloseParen | CloseBracket | CloseBrace)
    }

    pub const fn matches_closer(self, closer: BracketTokenKind) -> bool {
        matches!(
            (self, closer),
            (OpenParen, CloseParen) | (OpenBracket, CloseBracket) | (OpenBrace { .. }, CloseBrace)
        )
    }

    pub const fn is_segment_separator(self) -> bool {
        matches!(self, Semi | OpenBrace { .. } | CloseBrace)
    }

    pub const fn is_else_keyword(self) -> bool {
        matches!(
            self,
            StatementIntroducer {
                is_else_keyword: true,
                ..
            }
        )
    }

    pub const fn is_structural_op_kind(self) -> bool {
        matches!(self, Assignment | As | StructuralOp)
    }
}

#[derive(Clone, Copy)]
pub struct MismatchedBracketToken {
    token_index: TokenIndex,
    kind: BracketTokenKind,
    line: u32,
    line_indent: u32,

    /// Whether this token is the last non-comment token on its line.
    is_at_end_of_line: bool,

    /// Whether this token has whitespace (or a comment) directly before it.
    has_leading_space: bool,

    /// Whether this token is mid-line with two or more bytes of whitespace
    /// before it. Formatted code separates mid-line tokens by at most one
    /// space, so a wide gap suggests something was deleted in it.
    has_wide_leading_space: bool,
}

pub enum BracketFixAction {
    InsertBefore,
    InsertAfter,
    ReplaceWithError,
}

pub enum BracketDiagnosticKind {
    UnmatchedOpening,
    UnmatchedClosing,
}

pub struct BracketCorrection {
    pub diagnostic_kind: BracketDiagnosticKind,
    pub token_index: TokenIndex,

    pub fix_action: BracketFixAction,
    pub fix_token_index: TokenIndex,

    /// Set to true if multiple optimal paths tie/disagree on the repair.
    pub is_tied: bool,
}

/// Whether the sorted list `list` contains an element in [lo, hi].
fn contains_in_range<T: PartialOrd>(list: &[T], lo: T, hi: T) -> bool {
    let i = list.partition_point(|x| x.lt(&lo));
    list.get(i).is_some_and(|item| item.lt(&hi))
}

/// Whether a matched `(`...`)` or `[`...`]` pair is trustworthy. An unmatched
/// opener of the same kind earlier in the same statement segment could really
/// own our closer, and an unmatched closer of the same kind later in the same
/// segment could really own our opener; both make the pairing suspect.
fn group_pair_is_clean(
    tokens: &[MismatchedBracketToken],
    analysis: &TokenAnalysis,
    open_idx: usize,
    close_idx: usize,
) -> bool {
    let open = tokens[open_idx];
    if contains_in_range(
        analysis.unmatched.openers_of_kind(open.kind),
        analysis.segments.first[open_idx],
        TokenIndex::from_index(open_idx - 1),
    ) {
        return false;
    }
    let closers = analysis.unmatched.closers_of_kind(open.kind);
    let i = closers.partition_point(|i| i.index() <= close_idx);
    closers.get(i).map_or(true, |&next| {
        analysis.segments.id[next.index()] != analysis.segments.id[close_idx]
    })
}

/// Marks the matched pairs that can be trusted, so that the search can collapse
/// each into a single item instead of reconsidering brackets that clearly pair
/// up. Pairs are visited in reverse order, so an inner pair is decided before
/// the pairs enclosing it.
///
/// Note: an illegal leaf adjacency inside a *matched* pair is treated as invalid
/// user code, not a bracket error; the pair is still trusted and collapsed. The
/// adjacency cue only guides where to insert brackets in regions that are
/// already unbalanced.
fn mark_clean_ranges(tokens: &[MismatchedBracketToken], analysis: &TokenAnalysis) -> BitVec {
    let mut is_clean_range = BitVec::repeat(false, tokens.len());
    for (i, token) in tokens.iter().enumerate().rev() {
        let Some(close_idx) = analysis.match_partner[i] else {
            continue;
        };
        if close_idx.index() <= i {
            continue;
        }
        let clean = if matches!(token.kind, OpenBrace { .. }) {
            todo!()
        } else {
            group_pair_is_clean(tokens, analysis, i, close_idx.index())
        };
        is_clean_range.set(i, clean && todo!());
    }
    is_clean_range
}

pub fn fix_mismatched_brackets(tokens: &[MismatchedBracketToken]) -> Vec<BracketCorrection> {
    let corrections = vec![];
    if tokens.is_empty() {
        return corrections;
    }

    let analysis = analysis::analyze_tokens(tokens);
    let is_clean_range = mark_clean_ranges(tokens, &analysis);

    todo!()
}
