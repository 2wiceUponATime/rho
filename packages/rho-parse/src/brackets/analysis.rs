// SPDX-FileCopyrightText: 2026 Gabe Schrock
// SPDX-FileCopyrightText: Carbon Language project authors

// Based on https://github.com/carbon-language/carbon-lang/blob/faeef144a00be2b3ef4b30474ab7411d56ecb93c/toolchain/lex/mismatched_brackets.cpp

use bitvec::vec::BitVec;
use derive_more::{Deref, DerefMut};
use nonmax::NonMaxU32;

use crate::brackets::{
    BracketTokenKind::{self, *},
    MismatchedBracketToken, TokenIndex,
};

#[derive(Debug, Default)]
pub struct Segments {
    /// The ID of each token's segment. Segments are numbered in order.
    pub id: Vec<u32>,
    /// The index of the first token of each token's segment.
    pub first: Vec<TokenIndex>,
}

/// The indexes of the unmatched `(`, `[`, `)`, and `]` tokens, each list in increasing order so it
/// can be binary-searched.
#[derive(Debug, Default)]
pub struct UnmatchedGroupBrackets {
    pub open_parens: Vec<TokenIndex>,
    pub open_brackets: Vec<TokenIndex>,
    pub close_parens: Vec<TokenIndex>,
    pub close_brackets: Vec<TokenIndex>,
}

impl UnmatchedGroupBrackets {
    pub fn openers_of_kind(&self, open_kind: BracketTokenKind) -> &[TokenIndex] {
        match open_kind {
            OpenParen => &self.open_parens,
            OpenBracket => &self.open_brackets,
            _ => unreachable!(),
        }
    }

    pub fn closers_of_kind(&self, open_kind: BracketTokenKind) -> &[TokenIndex] {
        match open_kind {
            OpenParen => &self.close_parens,
            OpenBracket => &self.close_brackets,
            _ => unreachable!(),
        }
    }
}

#[derive(Debug)]
pub struct TokenAnalysis {
    /// The index of the bracket each token pairs with.
    pub match_partner: Vec<Option<TokenIndex>>,
    pub segments: Segments,
    pub unmatched: UnmatchedGroupBrackets,
    pub effective_header_indent: Vec<Option<NonMaxU32>>,
    pub is_first_on_line: BitVec,
    pub follows_statement_header: BitVec,
    /// Only computed where [`follows_statement_header`](TokenAnalysis::follows_statement_header)
    /// holds.
    pub header_has_open_curly_brace: BitVec,
}

fn find_matching_opener(
    tokens: &[MismatchedBracketToken],
    open_stack: &[TokenIndex],
    closer_index: TokenIndex,
) -> Option<usize> {
    let closer = tokens[closer_index.index()];
    for (s, opener_index) in open_stack.iter().enumerate() {
        let opener = tokens[opener_index.index()];
        if closer.kind != CloseBrace {
            if opener.kind.matches_closer(closer.kind) {
                return Some(s);
            }
        } else if let OpenBrace { is_struct_brace } = opener.kind
            && (opener.line == closer.line
                || is_struct_brace
                || opener.line_indent == closer.line_indent)
        {
            return Some(s);
        }
    }
    None
}

fn match_bracket_pairs(tokens: &[MismatchedBracketToken]) -> Vec<Option<TokenIndex>> {
    let mut match_partner = vec![None; tokens.len()];
    let mut open_stack = vec![];
    for (i, t) in tokens.iter().enumerate() {
        let index = TokenIndex::new(i as u32);
        if t.kind.is_opening_bracket() {
            open_stack.push(index);
        } else if t.kind.is_closing_bracket() {
            if let Some(match_s) = find_matching_opener(tokens, &open_stack, index) {
                match_partner[open_stack[match_s].index()] = Some(index);
                match_partner[index.index()] = Some(open_stack[match_s]);
                open_stack.truncate(match_s);
            }
        }
    }
    match_partner
}

fn compute_segments(tokens: &[MismatchedBracketToken]) -> Segments {
    let mut segments = Segments {
        id: Vec::with_capacity(tokens.len()),
        first: Vec::with_capacity(tokens.len()),
    };
    for (i, token) in tokens[..tokens.len() - 1].iter().enumerate() {
        let new_seg = token.kind.is_segment_separator();
        segments
            .id
            .push(segments.id.last().copied().unwrap_or_default() + u32::from(new_seg));
        segments.first.push(if new_seg {
            TokenIndex::new(i as u32 + 1)
        } else {
            segments.first.last().copied().unwrap_or_default()
        });
    }
    segments
}

fn find_unmatched_group_brackets(
    tokens: &[MismatchedBracketToken],
    match_partner: &[Option<TokenIndex>],
) -> UnmatchedGroupBrackets {
    let mut unmatched = UnmatchedGroupBrackets::default();
    for (i, (token, partner)) in tokens.iter().zip(match_partner).enumerate() {
        let index = TokenIndex::new(i as u32);
        if partner.is_some() {
            continue;
        }
        match token.kind {
            OpenParen => unmatched.open_parens.push(index),
            OpenBracket => unmatched.open_brackets.push(index),
            CloseParen => unmatched.close_parens.push(index),
            CloseBracket => unmatched.close_brackets.push(index),
            _ => {}
        }
    }
    unmatched
}

#[derive(Deref, DerefMut)]
struct WalkResult(Vec<Option<u32>>);

impl WalkResult {
    /// The walk from `j` continues at `next`, so it answers what that walk
    /// answers, falling back to `indent` when that walk has nothing to report.
    pub fn continue_walk(&self, next: Option<usize>, default: u32) -> u32 {
        if let Some(next) = next
            && let Some(indent) = self[next]
        {
            indent
        } else {
            default
        }
    }
}

/// The `{` opening the branch that the first-on-line `else` at `else_index`
/// continues. Such an `else` should have been preceded by the `}` closing that
/// branch, so with the `}` missing the `else` is still inside it: the brace is
/// the innermost one that nothing has closed yet. Returns -1 if there is no
/// enclosing brace.
fn find_branch_brace(tokens: &[MismatchedBracketToken], else_index: usize) -> Option<usize> {
    let mut depth = 0;
    for (j, token) in tokens[0..else_index].iter().enumerate().rev() {
        if token.kind == CloseBrace {
            depth += 1;
        } else if matches!(token.kind, OpenBrace { .. }) {
            if depth == 0 {
                return Some(j);
            }
            depth -= 1;
        }
    }
    None
}

fn get_outer_statement_introducer_indent(
    tokens: &[MismatchedBracketToken],
    match_partner: &[Option<TokenIndex>],
    mut j: usize,
) -> u32 {
    let mut result_indent = tokens[j].line_indent;
    while j > 0 {
        // An `else` continues the statement its `if` introduced, and the `}`
        // closing its block lines up with that `if`, so keep walking out from the
        // brace of the branch before it. A first-on-line `else`'s own column says
        // nothing about where the statement starts: the `}` that should precede it
        // is missing, so the `else` sits wherever the author left it.
        if tokens[j].kind.is_else_keyword() && tokens[j].line != tokens[j - 1].line {
            if let Some(brace) = find_branch_brace(tokens, j) {
                j = brace;
                result_indent = tokens[j].line_indent;
                continue;
            }
        }
        let mut p = j - 1;
        if matches!(tokens[p].kind, CloseParen | CloseBracket)
            && let Some(index) = match_partner[p]
            && index.index() < p
        {
            let Some(new_p) = match_partner[index.index()].and_then(|i| i.index().checked_sub(1))
            else {
                break;
            };
            p = new_p;
        }
        if matches!(tokens[p].kind, StatementIntroducer { .. }) {
            result_indent = tokens[p].line_indent;
            // Keep walking out only while the introducers stack up on one line or
            // dedent; an indented token belongs to this introducer's body.
            if tokens[j].line == tokens[p].line || tokens[j].line_indent <= tokens[p].line_indent {
                j = p;
                continue;
            }
        }
        break;
    }
    result_indent
}

fn compute_associated_line_indents(
    tokens: &[MismatchedBracketToken],
    match_partner: &[Option<TokenIndex>],
) -> Vec<Option<NonMaxU32>> {
    let mut walk_result = WalkResult(vec![None; tokens.len()]);

    for (j, token) in tokens.iter().enumerate() {
        if token.kind.is_closing_bracket()
            && let Some(open) = match_partner[j]
            && open.index() < j
        {
            walk_result[j] = Some(walk_result.continue_walk(
                open.index().checked_sub(1),
                tokens[open.index()].line_indent,
            ));
            continue;
        }

        // The statement ends here, so the walk stops without stepping on this
        // token. `walk_result[j]` stays `None`.
        if token.kind.is_segment_separator() {
            continue;
        }

        // The statement introducer this token belongs to answers for it directly.
        if matches!(token.kind, StatementIntroducer { .. }) {
            walk_result[j] = Some(get_outer_statement_introducer_indent(
                tokens,
                match_partner,
                j,
            ));
            continue;
        }

        walk_result[j] = Some(walk_result.continue_walk(j.checked_sub(1), token.line_indent));
    }

    let mut indents = Vec::with_capacity(tokens.len());
    for (i, token) in tokens.iter().enumerate() {
        indents.push(if token.kind == FileEnd {
            None
        } else {
            NonMaxU32::new(walk_result.continue_walk(i.checked_sub(1), token.line_indent))
        });
    }
    indents
}

/// Determines if a token follows a statement/declaration header, so that a
/// scope `{` could naturally be inserted directly before it. Only tokens that
/// could start a body are considered: the first token on a line, a statement
/// introducer (e.g. `return` in `if (c) return;`), or a token directly
/// following a `)`/`]` that ends a header.
fn compute_follows_statement_header(
    tokens: &[MismatchedBracketToken],
    match_partner: &[Option<TokenIndex>],
    token_index: usize,
) -> bool {
    if token_index == 0 || token_index >= tokens.len() {
        return false;
    }
    let token = tokens[token_index];
    let prev = tokens[token_index - 1];
    if token.kind.is_closing_bracket() || matches!(token.kind, Semi | OpenBrace { .. } | FileEnd) {
        return false;
    }

    // Only tokens that could start a body are considered: the first token on a
    // line, a statement introducer (`if (c) return;`), or a token directly
    // after a `)` ending a header. (Not after `]`: declaration headers always
    // continue after implicit parameter lists and `forall` clauses.)
    let is_first_on_line = token.line != prev.line;
    if !is_first_on_line && !matches!(token.kind, StatementIntroducer { .. } | CloseParen) {
        return false;
    }

    // A body can't start with an operator like `as` or `==`, or with a `.`
    // designator (a `where`-clause continuation line).
    if token.kind.is_structural_op_kind() || matches!(token.kind, ComparisonOp | Dot) {
        return false;
    }

    let mut j = token_index;
    while j > 0 {
        j -= 1;
        let current = tokens[j];
        if matches!(current.kind, CloseParen | CloseBracket)
            && let Some(partner) = match_partner[j]
            && partner.index() < j
        {
            j = partner.index();
            continue;
        }

        if current.kind.is_segment_separator() || matches!(current.kind, OpenParen | OpenBracket) {
            return false;
        }
        if matches!(current.kind, StatementIntroducer { .. }) {
            if matches!(token.kind, StatementIntroducer { .. }) {
                if token.line == current.line {
                    // On the same line, a chain of adjacent introducers (`pub fn`)
                    // is a single header; but with other tokens in between, this is a
                    // body after a single-line header (`if (c) return x;`).
                    if tokens[j + 1..token_index]
                        .iter()
                        .all(|t| matches!(t.kind, StatementIntroducer { .. }))
                    {
                        return false;
                    }
                } else if token.line_indent <= current.line_indent {
                    return false;
                }
            }
            return true;
        }
    }
    false
}

/// Determines if the statement/declaration header starting at token_index
/// contains an OpenCurlyBrace.
fn compute_header_has_open_curly_brace(
    tokens: &[MismatchedBracketToken],
    match_partner: &[Option<TokenIndex>],
    token_index: usize,
) -> bool {
    if token_index == 0 || token_index >= tokens.len() {
        return false;
    }
    let mut j = token_index - 1;
    while j < tokens.len() - 1 {
        j += 1;
        let token = tokens[j];
        if matches!(token.kind, OpenBrace { .. }) {
            return true;
        }
        if token.kind.is_opening_bracket()
            && let Some(partner) = match_partner[j]
            && partner.index() > j
        {
            j = partner.index();
            continue;
        }
        if matches!(
            token.kind,
            Semi | CloseBrace | FileEnd | StatementIntroducer { .. }
        ) {
            return false;
        }
    }
    false
}

pub fn analyze_tokens(tokens: &[MismatchedBracketToken]) -> TokenAnalysis {
    // The length cannot equal u32::MAX because of the use of `NonMaxU32`
    if tokens.len() >= u32::MAX as usize {
        panic!("token count overflow");
    }
    let match_partner = match_bracket_pairs(tokens);
    let segments = compute_segments(tokens);
    let unmatched = find_unmatched_group_brackets(tokens, &match_partner);

    let effective_header_indent = compute_associated_line_indents(tokens, &match_partner);
    let mut is_first_on_line = BitVec::with_capacity(tokens.len());
    let mut follows_statement_header = BitVec::with_capacity(tokens.len());
    let mut header_has_open_curly_brace = BitVec::with_capacity(tokens.len());

    for (i, token) in tokens.iter().enumerate() {
        is_first_on_line.push(
            i.checked_sub(1)
                .is_some_and(|prev| token.line != tokens[prev].line),
        );
        if compute_follows_statement_header(tokens, &match_partner, i) {
            follows_statement_header.push(true);
            header_has_open_curly_brace.push(compute_header_has_open_curly_brace(
                tokens,
                &match_partner,
                i,
            ));
        } else {
            follows_statement_header.push(false);
            header_has_open_curly_brace.push(false);
        }
    }

    TokenAnalysis {
        match_partner,
        segments,
        unmatched,
        effective_header_indent,
        is_first_on_line,
        follows_statement_header,
        header_has_open_curly_brace,
    }
}
