use nonmax::NonMaxU32;
use rho_ast::token::{
    Delimiter, IdentKind, Spacing, Token,
    TokenKind::{self, *},
};
use rho_debug::DebugWith;
use rho_interner::kw;

use crate::{
    delims::token::TokenIndex,
    lexer::{Lexer, TriviaInfo},
};

mod cue;
mod repair;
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
            if !self.bump().is_some_and(|(tok, _)| tok.kind == kind) {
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

    fn create_checkpoint(&mut self) {
        self.checkpoint = self.position;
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
