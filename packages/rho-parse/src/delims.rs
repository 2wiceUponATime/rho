use nonmax::NonMaxU32;
use rho_ast::token::{
    AttrStyle, Delimiter, IdentKind, Spacing, Token,
    TokenKind::{self, *},
};
use rho_debug::DebugWith;
use rho_interner::{
    Symbol,
    kw::{self, Keyword},
};

use crate::{
    delims::token::{BracketTokenKind, DelimOwner, RepairInfo, TokenIndex},
    lexer::{Lexer, TriviaInfo},
};

pub mod cue;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderKind {
    /// Expr headers cannot be nested directly within Decl headers because `for` is valid in impl
    /// headers and types.
    Expr,
    /// `>` is also a valid header end (`fn f<T>() -> Vec<T> {`). A Decl header cannot be nested
    /// directly within a Decl or Expr because `fn` and `extern` are also valid in types.
    Decl,
}

#[derive(Clone, Copy, Debug)]
enum Frame {
    Delim {
        open: TokenIndex,
        delim: Delimiter,
    },
    Header {
        body_owner: DelimOwner,
        kind: HeaderKind,
    },
}

#[derive(Clone, Debug, DebugWith)]
pub struct MatchedTokens {
    pub tokens: Vec<Token>,
    pub partners: Vec<Option<TokenIndex>>,
    pub corrections: Vec<Correction>,
}

fn is_item_valid_after(prev: Option<TokenKind>) -> bool {
    match prev {
        None | Some(Semi | OpenBrace | CloseBrace) => true,
        Some(Ident(sym, IdentKind::Normal)) => sym.is_qualifier(),
        _ => false,
    }
}

fn is_struct_literal_allowed(stack: &[Frame]) -> bool {
    stack.last().is_none_or(|frame| {
        !matches!(
            frame,
            Frame::Header {
                kind: HeaderKind::Expr,
                ..
            }
        )
    })
}

fn is_non_keyword_ident(kind: TokenKind) -> bool {
    matches!(kind, Ident(_, IdentKind::Raw))
        || matches!(kind, Ident(sym, _) if !kw::STRICT.contains(&sym))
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

    fn create_checkpoint(&mut self) {
        self.checkpoint = self.position;
    }

    fn repair_from_checkpoint(&mut self) {
        self.position = self.checkpoint;
        self.stack.clear();

        let mut stack = vec![];
        let mut info = vec![];
        let mut prev = None;
        // Whether the last token is a leaf, closing delimiter, keyword, or `?`.
        let mut can_begin_body = false;
        // Whether `ident!` was just encountered
        let mut delim_is_macro = false;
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
                OpenParen => {
                    if delim_is_macro {
                        owner = Some(DelimOwner::Macro);
                    }
                    BracketTokenKind::OpenParen
                }
                CloseParen => BracketTokenKind::CloseParen,
                OpenBrace => {
                    if delim_is_macro {
                        owner = Some(DelimOwner::Macro);
                    } else if let Some(&Frame::Header { body_owner, kind }) = stack.last()
                        && (can_begin_body || kind == HeaderKind::Decl && prev == Some(Gt))
                    {
                        stack.pop();
                        owner = Some(body_owner);
                    } else {
                        owner = Some(
                            if is_struct_literal_allowed(&stack)
                                && prev.is_some_and(is_non_keyword_ident)
                            {
                                DelimOwner::StructOrEnum
                            } else {
                                DelimOwner::Block
                            },
                        );
                    }
                    BracketTokenKind::OpenBrace
                }
                CloseBrace => BracketTokenKind::CloseBrace,
                OpenBracket => {
                    if delim_is_macro {
                        owner = Some(DelimOwner::Macro);
                    }
                    BracketTokenKind::OpenBracket
                }
                CloseBracket => BracketTokenKind::CloseBracket,
                Literal(_)
                | Ident(_, IdentKind::Raw)
                | Ident(kw::True | kw::False | kw::SelfLower, _)
                | Label(_, _) => BracketTokenKind::Leaf,
                Ident(sym, _) => {
                    if kw::STRICT.contains(&sym) {
                        // TODO: detect macro invocations
                        if let Some((body_owner, kind)) = match sym {
                            kw::Extern | kw::Impl | kw::Fn | kw::Mod | kw::Trait
                                if is_item_valid_after(prev) =>
                            {
                                Some((DelimOwner::Block, HeaderKind::Decl))
                            }
                            kw::For | kw::If | kw::Loop | kw::While => {
                                Some((DelimOwner::Block, HeaderKind::Expr))
                            }
                            // Prevent `else if` from opening two headers
                            kw::Else if !self.peek_is(&[Ident(kw::If, IdentKind::Normal)]) => {
                                Some((DelimOwner::Block, HeaderKind::Expr))
                            }
                            kw::Enum | kw::Struct => {
                                Some((DelimOwner::StructOrEnum, HeaderKind::Decl))
                            }
                            kw::Match => Some((DelimOwner::Match, HeaderKind::Expr)),
                            kw::Async
                                if self
                                    .peek_is(&[Ident(kw::Move, IdentKind::Normal), OpenBrace]) =>
                            {
                                Some((DelimOwner::Block, HeaderKind::Expr))
                            }
                            kw::Async | kw::Const | kw::Unsafe if self.peek_is(&[OpenBrace]) => {
                                Some((DelimOwner::Block, HeaderKind::Expr))
                            }
                            _ => None,
                        } && match stack.last() {
                            Some(&Frame::Header { kind: last, .. }) => {
                                last == HeaderKind::Expr && kind == HeaderKind::Expr
                            }
                            _ => true,
                        } {
                            stack.push(Frame::Header { body_owner, kind });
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
            info.push(RepairInfo { kind, owner });
            println!("{owner:?}");

            can_begin_body = matches!(kind, BracketTokenKind::Leaf | BracketTokenKind::Keyword(_))
                || matches!(token.kind, Question);
            delim_is_macro =
                token.kind == TokenKind::Bang && prev.is_some_and(is_non_keyword_ident);
            prev = Some(token.kind);

            if let Some(open) = token.kind.open_delim() {
                stack.push(Frame::Delim {
                    open: here,
                    delim: open,
                });
            } else if trivia.first_on_line
                && trivia.indent == Some(NonMaxU32::ZERO)
                && token.kind.is_normal_ident_and(Symbol::is_item_introducer)
            {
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
                        stack.truncate(i);
                        break;
                    }
                }
            }
        }
        self.create_checkpoint();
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
