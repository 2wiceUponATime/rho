use nonmax::NonMaxU32;
use rho_ast::token::{
    AttrStyle, Delimiter, IdentKind, Spacing, Token,
    TokenKind::{self, *},
};
use rho_debug::DebugWith;
use rho_interner::kw::{self, Keyword};

use crate::{
    delims::token::{BracketTokenKind, DelimOwner, RepairInfo, TokenIndex},
    lexer::{Lexer, TriviaInfo},
};

pub mod token;

#[derive(Clone, Copy, Debug, DebugWith)]
pub enum DiagnosticKind {
    UnmatchedOpening,
    UnmatchedClosing,
}

#[derive(Clone, Copy, Debug, DebugWith)]
pub enum Fix {
    InsertBefore,
    InsertAfter,
    ReplaceWithError,
}

#[derive(Clone, Copy, Debug, DebugWith)]
pub struct Correction {
    pub kind: DiagnosticKind,
    pub token_index: TokenIndex,

    pub fix: Fix,
    pub fix_token_index: TokenIndex,

    /// Set to true if multiple optimal paths tie/disagree on the repair.
    pub is_tied: bool,
}

#[derive(Clone, Copy)]
enum Frame {
    Delim { open: TokenIndex, delim: Delimiter },
    Header { body_owner: DelimOwner },
}

#[derive(Clone, Debug, DebugWith)]
pub struct MatchedTokens {
    pub tokens: Vec<Token>,
    pub partners: Vec<Option<TokenIndex>>,
    pub corrections: Vec<Correction>,
}

pub struct Matcher<'a> {
    lexer: Lexer<'a>,
    position: usize,
    tokens: Vec<Token>,
    /// Relative to the last checkpoint because it is only necessary for repair
    trivia: Vec<TriviaInfo>,
    partners: Vec<Option<TokenIndex>>,
    stack: Vec<(TokenIndex, Delimiter)>,
    corrections: Vec<Correction>,
    /// The index of the last depth-0 item boundary
    checkpoint: usize,
}

impl<'a> Matcher<'a> {
    pub const fn new(lexer: Lexer<'a>) -> Self {
        Self {
            lexer,
            position: 0,
            tokens: vec![],
            trivia: vec![],
            partners: vec![],
            stack: vec![],
            checkpoint: 0,
            corrections: vec![],
        }
    }

    fn bump(&mut self) -> Option<(Token, TriviaInfo)> {
        let position = self.position;
        self.position += 1;
        if position < self.tokens.len() {
            return Some((
                self.tokens[position],
                self.trivia[position - self.checkpoint],
            ));
        }
        let mut result = None;
        while self.tokens.len() <= position {
            let (token, info) = self.lexer.bump()?;
            self.tokens.push(token);
            self.trivia.push(info);
            result = Some((token, info));
            self.partners.push(None);
        }
        debug_assert!(self.tokens.len() == self.partners.len());
        debug_assert!(self.trivia.len() == self.tokens.len() - self.checkpoint);
        result
    }

    fn eat_glued(&mut self, kinds: &[TokenKind]) -> bool {
        let position = self.position;
        for &kind in kinds {
            if !self
                .bump()
                .is_some_and(|(tok, _)| tok.kind == kind && tok.spacing == Spacing::Joint)
            {
                self.position = position;
                return false;
            }
        }
        true
    }

    fn peek_is(&mut self, kinds: &[TokenKind]) -> bool {
        let position = self.position;
        for &kind in kinds {
            if !self
                .bump()
                .is_some_and(|(tok, _)| tok.kind == kind && tok.spacing == Spacing::Joint)
            {
                self.position = position;
                return false;
            }
        }
        self.position = position;
        true
    }

    fn here(&self) -> TokenIndex {
        TokenIndex::from_index(self.position)
    }

    fn repair_from_checkpoint(&mut self) {
        self.position = self.checkpoint;
        self.stack.clear();

        let mut stack = vec![];
        let mut info = vec![];
        // Whether the last token is a leaf, closing delimiter, `>` (`fn f() -> Vec<T> {}`), or `?`
        // (`iter.next()?`).
        let mut can_begin_body = false;
        while let (here, Some((token, trivia))) = (self.here(), self.bump()) {
            let mut owner = None;
            let kind = match token.kind {
                Eq if self.eat_glued(&[Gt]) => BracketTokenKind::FatArrow,
                Dot if self.eat_glued(&[Dot]) => BracketTokenKind::GroupStarter,
                Colon if self.eat_glued(&[Colon]) => BracketTokenKind::GroupStarter,
                Eq | Dot | Gt | Bang | Plus | Slash | Percent | Caret | Colon => {
                    BracketTokenKind::InfixOp
                }
                Lt => BracketTokenKind::GroupStarter,
                Minus | Star | And | Or => BracketTokenKind::PrefixOrInfixOp,
                Comma => BracketTokenKind::Comma,
                Semi => {
                    // Exit any malformed header frames, such as in the following code:
                    // if cond;
                    // { f(); } // this doesn't count as the if body
                    while matches!(stack.last(), Some(Frame::Header { .. })) {
                        stack.pop();
                    }
                    BracketTokenKind::Semi
                }
                Pound => BracketTokenKind::Pound,
                Question => BracketTokenKind::PostfixOp,
                OpenParen => BracketTokenKind::OpenParen,
                CloseParen => BracketTokenKind::CloseParen,
                OpenBrace => {
                    if can_begin_body && let Some(&Frame::Header { body_owner }) = stack.last() {
                        stack.pop();
                        owner = Some(body_owner);
                    } else {
                        owner = Some(DelimOwner::Statements);
                    }
                    BracketTokenKind::OpenBrace
                }
                CloseBrace => BracketTokenKind::CloseBrace,
                OpenBracket => BracketTokenKind::OpenBracket,
                CloseBracket => BracketTokenKind::CloseBracket,
                Literal(_)
                | Ident(_, IdentKind::Raw)
                | Ident(kw::True | kw::False | kw::SelfLower, _)
                | Label(_, _) => BracketTokenKind::Leaf,
                Ident(sym, _) => {
                    if kw::STRICT.contains(&sym) {
                        // TODO: detect struct literals and macros
                        if let Some(body_owner) = match sym {
                            kw::Fn | kw::If => Some(DelimOwner::Statements),
                            kw::Else if !self.peek_is(&[Ident(kw::If, IdentKind::Normal)]) => {
                                Some(DelimOwner::Statements)
                            }
                            kw::Match => Some(DelimOwner::Match),
                            kw::Async
                                if self
                                    .peek_is(&[Ident(kw::Move, IdentKind::Normal), OpenBrace]) =>
                            {
                                Some(DelimOwner::Statements)
                            }
                            kw::Async | kw::Const | kw::Unsafe if self.peek_is(&[OpenBrace]) => {
                                Some(DelimOwner::Statements)
                            }
                            _ => None,
                        } {
                            stack.push(Frame::Header { body_owner });
                        }
                        BracketTokenKind::Keyword(Keyword::try_from(sym.index() as u8).unwrap())
                    } else {
                        BracketTokenKind::Leaf
                    }
                }
                DocComment(_, AttrStyle::Outer, _) => BracketTokenKind::OuterMeta,
                DocComment(_, AttrStyle::Inner, _) => BracketTokenKind::InnerMeta,
                _ => BracketTokenKind::Other,
            };
            can_begin_body = matches!(kind, BracketTokenKind::Leaf | BracketTokenKind::Keyword(_))
                || matches!(token.kind, Gt | Question);
            info.push(RepairInfo { kind, owner });

            if let Some(open) = token.kind.open_delim() {
                stack.push(Frame::Delim {
                    open: here,
                    delim: open,
                });
            } else if trivia.first_on_line && trivia.indent == Some(NonMaxU32::ZERO) {
                break;
            }
            if let Some(close) = token.kind.close_delim() {
                can_begin_body = true;

                for (i, &frame) in stack.iter().enumerate().rev() {
                    if let Frame::Delim { open, delim } = frame
                        && delim == close
                    {
                        self.partners[open.index()] = Some(here);
                        self.partners[here.index()] = Some(open);
                        self.stack.truncate(i);
                        break;
                    }
                }
            }
        }
        // TODO: repair delimiters
    }

    pub fn match_partners(mut self) -> MatchedTokens {
        // Whether a top-level `{` or `;` is expected
        let mut pending_body = false;
        // Whether a `}` or `;` was just encountered
        let mut can_create_checkpoint = true;
        while let (here, Some((token, trivia))) = (self.here(), self.bump()) {
            if self.stack.is_empty() {
                match token.kind {
                    Ident(sym, IdentKind::Normal) if sym.is_item_introducer() => {
                        if can_create_checkpoint
                            && trivia.first_on_line
                            && trivia.indent == Some(NonMaxU32::ZERO)
                        {
                            self.checkpoint = here.index();
                            self.trivia = vec![];
                        }
                        pending_body = true;
                    }
                    Ident(kw::Let | kw::Return | kw::Break | kw::Continue, IdentKind::Normal)
                        if pending_body =>
                    {
                        self.repair_from_checkpoint();
                    }
                    Semi | OpenBrace => pending_body = false,
                    _ => {}
                }
            }
            can_create_checkpoint = matches!(token.kind, CloseBrace | Semi);
            if let Some(open) = token.kind.open_delim() {
                self.stack.push((here, open));
            } else if let Some(close) = token.kind.close_delim() {
                if let Some(&(open_index, open)) = self.stack.last()
                    && open == close
                {
                    self.stack.pop();
                    self.partners[open_index.index()] = Some(here);
                    self.partners[here.index()] = Some(open_index);
                } else {
                    self.repair_from_checkpoint();
                }
            }
        }
        if !self.stack.is_empty() {
            self.repair_from_checkpoint();
        }
        MatchedTokens {
            tokens: self.tokens,
            partners: self.partners,
            corrections: self.corrections,
        }
    }
}
