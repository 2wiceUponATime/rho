use derive_more::{Deref, DerefMut};
use nonmax::NonMaxU32;
use rho_ast::token::{
    AttrStyle, Delimiter, IdentKind, Spacing,
    TokenKind::{self, *},
};
use rho_debug::adapters::DebugList;
use rho_interner::{
    Symbol,
    kw::{self, Keyword},
};

use crate::delims::{
    Matcher,
    cue::CueSet,
    token::{BracketTokenKind, DelimOwner, RepairInfo, TokenIndex},
};

fn is_item_valid_after(prev: Option<TokenKind>) -> bool {
    match prev {
        None | Some(Semi | OpenBrace | CloseBrace) => true,
        Some(Ident(sym, IdentKind::Normal)) => sym.is_qualifier(),
        _ => false,
    }
}

fn is_non_keyword_ident(kind: TokenKind) -> bool {
    matches!(kind, Ident(_, IdentKind::Raw))
        || matches!(kind, Ident(sym, _) if !kw::STRICT.contains(&sym))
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
        owner: Option<DelimOwner>,
        struct_is_literal: bool,
        in_macro: bool,
    },
    Header {
        body_owner: DelimOwner,
        kind: HeaderKind,
        in_macro: bool,
    },
}

#[derive(Deref, DerefMut, Default)]
struct Stack(Vec<Frame>);

impl Stack {
    pub fn is_struct_literal_allowed(&self) -> bool {
        self.last().is_none_or(|frame| {
            !matches!(
                frame,
                Frame::Header {
                    kind: HeaderKind::Expr,
                    ..
                }
            )
        })
    }

    pub fn pop_if(&mut self, f: impl FnOnce(&Frame) -> bool) -> Option<Frame> {
        if self.last().is_some_and(f) {
            self.pop()
        } else {
            None
        }
    }

    pub fn pop_while(&mut self, mut f: impl FnMut(&Frame) -> bool) {
        while self.pop_if(&mut f).is_some() {}
    }

    pub fn can_push_header(&self, kind: HeaderKind) -> bool {
        match self.last() {
            Some(&Frame::Header { kind: last, .. }) => {
                last == HeaderKind::Expr && kind == HeaderKind::Expr
            }
            _ => true,
        }
    }

    pub fn in_macro(&self) -> bool {
        matches!(
            self.last(),
            Some(Frame::Delim { in_macro: true, .. } | Frame::Header { in_macro: true, .. })
        )
    }
}

impl Matcher<'_> {
    pub(super) fn repair_from_checkpoint(&mut self) {
        // TODO:
        // - cancel Expr headers on `,` and `=>`
        // - skip analysis inside macros

        self.position = self.checkpoint;
        self.stack.clear();

        let mut stack = Stack::default();
        let mut info = vec![];
        let mut cues = vec![];

        let mut prev = None;
        // Whether the last token is a leaf, closing delimiter, keyword, or `?`.
        let mut can_begin_body = false;
        // Whether `ident!` was just encountered
        let mut delim_is_macro = false;
        let mut prev_cues = CueSet::empty();
        while let (here, Some((token, trivia))) = (self.here(), self.bump()) {
            let mut owner = None;
            let mut struct_is_literal = false;

            let mut cue_set = CueSet::FIRST_ON_LINE.when(trivia.first_on_line)
                | CueSet::LEADING_SPACE.when(token.spacing == Spacing::Alone)
                | CueSet::WIDE_GAP.when(!trivia.first_on_line && trivia.leading_whitespace >= 2)
                | prev_cues;
            prev_cues = CueSet::PREV_HAS_LEADING_SPACE.when(token.spacing == Spacing::Alone);

            let kind = match token.kind {
                Eq if self.eat_glued(&[Gt]) => {
                    cue_set |= CueSet::FAT_ARROW;
                    prev_cues |= CueSet::PREV_IS_FAT_ARROW;
                    BracketTokenKind::FatArrow
                }
                Minus if self.eat_glued(&[Gt]) => {
                    prev_cues |= CueSet::PREV_INTRODUCES_TYPE;
                    BracketTokenKind::InfixOp
                }
                Dot if self.eat_glued(&[Dot]) => BracketTokenKind::GroupStarter,
                Colon if self.eat_glued(&[Colon]) => BracketTokenKind::GroupStarter,
                Dot => {
                    prev_cues |= CueSet::PREV_IS_DOT;
                    BracketTokenKind::InfixOp
                }
                Eq | Gt | Bang | Plus | Slash | Percent | Caret | Colon => {
                    BracketTokenKind::InfixOp
                }
                Lt => BracketTokenKind::GroupStarter,
                Minus | Star | And | Or => BracketTokenKind::PrefixOrInfixOp,
                Comma => {
                    prev_cues |= CueSet::PREV_IS_COMMA;
                    BracketTokenKind::Comma
                }
                Semi => BracketTokenKind::Semi,
                Pound => {
                    prev_cues |= CueSet::PREV_IS_POUND;
                    BracketTokenKind::Pound
                }
                Question => BracketTokenKind::PostfixOp,
                OpenParen => BracketTokenKind::OpenParen,
                CloseParen => BracketTokenKind::CloseParen,
                OpenBrace => BracketTokenKind::OpenBrace,
                CloseBrace => BracketTokenKind::CloseBrace,
                OpenBracket => BracketTokenKind::OpenBracket,
                CloseBracket => BracketTokenKind::CloseBracket,
                Literal(_)
                | Ident(_, IdentKind::Raw)
                | Ident(kw::True | kw::False | kw::SelfLower | kw::SelfUpper | kw::Underscore, _)
                | Lifetime(_, _) => BracketTokenKind::Leaf,
                Ident(sym, _) => {
                    if kw::STRICT.contains(&sym) {
                        BracketTokenKind::Keyword(Keyword::try_from(sym.index() as u8).unwrap())
                    } else {
                        BracketTokenKind::Leaf
                    }
                }
                DocComment(_, AttrStyle::Outer, _) => BracketTokenKind::OuterMeta,
                DocComment(_, AttrStyle::Inner, _) => BracketTokenKind::InnerMeta,
                _ => BracketTokenKind::Other,
            };
            if !stack.in_macro() {
                // These rules don't apply inside a macro invocation
                match token.kind {
                    Semi => {
                        // Exit any malformed header frames, such as in the following code:
                        // if cond;
                        // { f(); } // this doesn't count as the if body
                        stack.pop_while(|f| matches!(f, Frame::Header { .. }))
                    }
                    OpenBrace => {
                        if let Some(&Frame::Header {
                            body_owner, kind, ..
                        }) = stack.last()
                            && (can_begin_body || kind == HeaderKind::Decl && prev == Some(Gt))
                        {
                            stack.pop();
                            owner = Some(body_owner);
                        } else {
                            owner = Some(
                                if stack.is_struct_literal_allowed()
                                    && prev.is_some_and(is_non_keyword_ident)
                                {
                                    struct_is_literal = true;
                                    DelimOwner::StructOrEnum
                                } else {
                                    DelimOwner::Block
                                },
                            );
                        }
                    }
                    Ident(sym, IdentKind::Raw) if kw::STRICT.contains(&sym) => {
                        cue_set |= CueSet::ELSE_KEYWORD.when(sym == kw::Else)
                            | CueSet::PREV_INTRODUCES_TYPE.when(sym == kw::As || sym == kw::Where);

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
                        } && stack.can_push_header(kind)
                        {
                            if body_owner == DelimOwner::StructOrEnum {
                                cue_set |= CueSet::STRUCT_BRACE;
                            }
                            let in_macro = stack.in_macro();
                            stack.push(Frame::Header {
                                body_owner,
                                kind,
                                in_macro,
                            });
                        }
                    }
                    _ => {}
                }
                can_begin_body = matches!(
                    kind,
                    BracketTokenKind::Leaf
                        | BracketTokenKind::Keyword(_)
                        | BracketTokenKind::PostfixOp
                ) || kind.is_close_delim()
            } else {
                cue_set |= CueSet::IN_MACRO;
                delim_is_macro = false;
            }

            prev_cues |= (CueSet::PREV_VALUE_ENDING | CueSet::PREV_VALUE_LIKE).when(matches!(
                kind,
                BracketTokenKind::Leaf | BracketTokenKind::PostfixOp | BracketTokenKind::CloseParen
            )) | CueSet::PREV_VALUE_LIKE
                .when(matches!(token.kind, CloseBracket | CloseBrace));

            if let Some(open) = token.kind.open_delim() {
                prev_cues |= CueSet::PREV_IS_OPEN_GROUP
                    | match open {
                        Delimiter::Parenthesis => CueSet::PREV_IS_OPEN_PAREN,
                        Delimiter::Brace => CueSet::PREV_IS_OPEN_BRACE,
                        Delimiter::Bracket => CueSet::PREV_IS_OPEN_BRACKET,
                    };
                if delim_is_macro {
                    owner = Some(DelimOwner::Macro);
                    prev_cues |= CueSet::PREV_IS_MACRO_BANG;
                }
                let in_macro = stack.in_macro() || delim_is_macro;
                stack.push(Frame::Delim {
                    open: here,
                    delim: open,
                    owner,
                    struct_is_literal,
                    in_macro,
                });
            } else if trivia.first_on_line
                && trivia.indent == Some(NonMaxU32::ZERO)
                && token.kind.is_normal_ident_and(Symbol::is_item_introducer)
            {
                break;
            }
            if let Some(close) = token.kind.close_delim() {
                for (i, &frame) in stack.iter().enumerate().rev() {
                    if let Frame::Delim { open, delim, .. } = frame
                        && delim == close
                    {
                        self.partners[open.index()] = Some(here);
                        self.partners[here.index()] = Some(open);
                        stack.truncate(i);
                        break;
                    }
                }
            }

            delim_is_macro =
                token.kind == TokenKind::Bang && prev.is_some_and(is_non_keyword_ident);
            prev = Some(token.kind);

            info.push(RepairInfo { kind, owner });
            cues.push(cue_set);
            // Keep cues and info in sync with any bumps from `eat_glued`
            for _ in 0..self.position - here.index() - 1 {
                info.push(RepairInfo {
                    kind: BracketTokenKind::Other,
                    owner: None,
                });
                cues.push(CueSet::empty());
            }
        }
        println!("{:#?}", DebugList(info.iter().zip(&cues)));
        // TODO: repair delimiters
        self.create_checkpoint();
    }
}
