use derive_more::{Deref, DerefMut};
use nonmax::NonMaxU32;
use rho_ast::token::{
    AttrStyle, Delimiter, IdentKind, Spacing,
    TokenKind::{self, *},
};
use rho_data_structures::const_default::ConstDefault;
use rho_interner::{
    Symbol,
    kw::{self, Keyword},
};

use crate::delims::{
    Matcher,
    cue::CueSet,
    token::{DelimOwner, RepairToken, RepairTokenKind, TokenIndex},
};

fn is_non_keyword_ident(tok: TokenKind) -> bool {
    match tok {
        Ident(_, IdentKind::Raw) => true,
        Ident(sym, _) => !kw::STRICT.contains(&sym),
        _ => false,
    }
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

#[derive(Debug)]
enum FrameKind {
    Delim {
        open: TokenIndex,
        delim: Delimiter,
        owner: Option<DelimOwner>,
        struct_literal: bool,
    },
    Header {
        body_owner: DelimOwner,
        kind: HeaderKind,
    },
}

#[derive(Debug)]
struct Frame {
    kind: FrameKind,
    in_macro: bool,
    /// `if cond {}` has a statement boundary at the end when not followed by `.` or `?`, but
    /// `let x = if cond {}` doesn't.
    begins_item: bool,
}

#[derive(Deref, DerefMut, Default, ConstDefault)]
#[const_default(new)]
struct Stack(Vec<Frame>);

impl Stack {
    pub fn is_struct_literal_allowed(&self) -> bool {
        self.last().is_none_or(|frame| {
            !matches!(
                frame,
                Frame {
                    kind: FrameKind::Header {
                        kind: HeaderKind::Expr,
                        ..
                    },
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
            Some(&Frame {
                kind: FrameKind::Header { kind: last, .. },
                ..
            }) => last == HeaderKind::Expr && kind == HeaderKind::Expr,
            _ => true,
        }
    }

    pub fn in_macro(&self) -> bool {
        self.last().is_some_and(|f| f.in_macro)
    }

    pub fn in_decl_header(&self) -> bool {
        matches!(
            self.last(),
            Some(Frame {
                kind: FrameKind::Header {
                    kind: HeaderKind::Decl,
                    ..
                },
                ..
            })
        )
    }

    pub fn push_frame(&mut self, kind: FrameKind, begins_item: bool, begins_macro: bool) {
        let in_macro = self.in_macro() || begins_macro;
        self.push(Frame {
            kind,
            in_macro,
            begins_item,
        });
    }

    pub fn struct_literal(&self) -> bool {
        matches!(
            self.last(),
            Some(Frame {
                kind: FrameKind::Delim {
                    struct_literal: true,
                    ..
                },
                ..
            })
        )
    }
}

impl Matcher<'_> {
    fn build_repair_tokens(&mut self) -> Vec<RepairToken> {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        struct PrevInfo {
            first: TokenKind,
            repair_token: RepairTokenKind,
        }

        fn bang_is_macro(prev: Option<PrevInfo>) -> bool {
            matches!(prev, Some(PrevInfo { first, .. }) if is_non_keyword_ident(first))
        }

        fn is_path_sep(prev: Option<PrevInfo>) -> bool {
            prev == Some(PrevInfo {
                first: TokenKind::Colon,
                repair_token: RepairTokenKind::GroupStarter,
            })
        }

        let mut tokens = vec![];
        let mut prev_cues = CueSet::empty();
        let mut prev = None;

        while let Some((token, trivia)) = self.bump() {
            if trivia.first_on_line
                && trivia.indent == Some(NonMaxU32::ZERO)
                && token.kind.is_normal_ident_and(Symbol::is_item_introducer)
            {
                break;
            }

            let mut cues = prev_cues
                | CueSet::FIRST_ON_LINE.when(trivia.first_on_line)
                | CueSet::LEADING_SPACE.when(token.spacing == Spacing::Alone)
                | CueSet::WIDE_GAP.when(!trivia.first_on_line && trivia.leading_whitespace >= 2);
            prev_cues = CueSet::PREV_HAS_LEADING_SPACE.when(token.spacing == Spacing::Alone);

            let kind = match token.kind {
                Eq if self.eat_glued(Gt) => {
                    cues |= CueSet::FAT_ARROW;
                    prev_cues |= CueSet::PREV_IS_FAT_ARROW;
                    RepairTokenKind::FatArrow
                }
                Minus if self.eat_glued(Gt) => {
                    prev_cues |= CueSet::PREV_INTRODUCES_TYPE;
                    RepairTokenKind::InfixOp
                }
                Dot if self.eat_glued(Dot) => RepairTokenKind::GroupStarter,
                Colon if self.eat_glued(Colon) => RepairTokenKind::GroupStarter,
                Dot => {
                    prev_cues |= CueSet::PREV_IS_DOT;
                    RepairTokenKind::Dot
                }
                // `:` might not be a type introducer because we could be in a struct literal
                Eq | Gt | Plus | Slash | Percent | Caret | Colon => RepairTokenKind::InfixOp,
                Bang if !bang_is_macro(prev) => RepairTokenKind::PrefixOp,
                Lt => {
                    if is_path_sep(prev) {
                        // Turbofish (`size_of::<T>()`, `Vec::<T>::new()`)
                        prev_cues |= CueSet::PREV_INTRODUCES_TYPE;
                    }
                    RepairTokenKind::GroupStarter
                }
                Minus | Star | And | Or => RepairTokenKind::PrefixOrInfixOp,
                Comma => {
                    prev_cues |= CueSet::PREV_IS_COMMA;
                    RepairTokenKind::Comma
                }
                Semi => RepairTokenKind::Semi,
                Pound => {
                    prev_cues |= CueSet::PREV_IS_POUND;
                    RepairTokenKind::Pound
                }
                Question => {
                    prev_cues |= CueSet::PREV_VALUE_ENDING;
                    RepairTokenKind::PostfixOp
                }
                OpenParen => {
                    prev_cues |= CueSet::PREV_IS_OPEN_GROUP | CueSet::PREV_IS_OPEN_PAREN;
                    RepairTokenKind::OpenParen
                }
                CloseParen => {
                    prev_cues |= CueSet::PREV_VALUE_ENDING;
                    RepairTokenKind::CloseParen
                }
                OpenBrace => {
                    prev_cues |= CueSet::PREV_IS_OPEN_GROUP | CueSet::PREV_IS_OPEN_BRACE;
                    RepairTokenKind::OpenBrace
                }
                CloseBrace => {
                    prev_cues |= CueSet::PREV_VALUE_LIKE;
                    RepairTokenKind::CloseBrace
                }
                OpenBracket => {
                    prev_cues |= CueSet::PREV_IS_OPEN_GROUP | CueSet::PREV_IS_OPEN_BRACKET;
                    RepairTokenKind::OpenBracket
                }
                CloseBracket => {
                    prev_cues |= CueSet::PREV_VALUE_LIKE;
                    RepairTokenKind::CloseBracket
                }
                Literal(_)
                | Ident(_, IdentKind::Raw)
                | Ident(kw::True | kw::False | kw::SelfLower | kw::SelfUpper | kw::Underscore, _)
                | Lifetime(_, _) => RepairTokenKind::Leaf,
                Ident(sym, _) => {
                    if kw::STRICT.contains(&sym) {
                        if sym == kw::Else {
                            cues |= CueSet::ELSE_KEYWORD;
                        }
                        RepairTokenKind::Keyword(Keyword::try_from(sym.index() as u8).unwrap())
                    } else {
                        if self.eat(Bang) {
                            prev_cues |= CueSet::PREV_IS_MACRO_BANG;
                        }
                        RepairTokenKind::Leaf
                    }
                }
                DocComment(_, AttrStyle::Outer, _) => RepairTokenKind::OuterMeta,
                DocComment(_, AttrStyle::Inner, _) => RepairTokenKind::InnerMeta,
                _ => RepairTokenKind::Other,
            };

            prev_cues |= CueSet::PREV_VALUE_ENDING.when(kind == RepairTokenKind::Leaf);
            prev_cues |=
                CueSet::PREV_VALUE_LIKE.when(prev_cues.contains(CueSet::PREV_VALUE_ENDING));

            prev = Some(PrevInfo {
                first: token.kind,
                repair_token: kind,
            });
            tokens.push(RepairToken::new(kind, cues, self.here()));
        }
        tokens
    }

    pub(super) fn repair_from_checkpoint(&mut self) {
        #[derive(Clone, Copy, Debug)]
        struct PrevInfo {
            token: RepairToken,
            first: TokenKind,
        }

        impl PrevInfo {
            pub const fn is_item_valid_after(self) -> bool {
                matches!(
                    self.token.kind,
                    RepairTokenKind::OpenBrace | RepairTokenKind::CloseBrace
                ) || matches!(self.token.kind, RepairTokenKind::Keyword(k) if k.is_qualifier())
            }

            pub fn is_colon(self) -> bool {
                self.first == Colon && self.token.kind == RepairTokenKind::InfixOp
            }
        }

        fn can_begin_body(prev: Option<PrevInfo>) -> bool {
            prev.is_some_and(|p| {
                matches!(
                    p.token.kind,
                    RepairTokenKind::Leaf
                        | RepairTokenKind::Keyword(_)
                        | RepairTokenKind::PostfixOp
                )
            })
        }

        self.position = self.checkpoint;

        let mut stack = Stack::new();
        let mut tokens = self.build_repair_tokens();
        let mut prev = None;
        for token in &mut tokens {
            let start = prev
                .map(|t: PrevInfo| t.token.end)
                .unwrap_or_else(|| TokenIndex::from_index(self.checkpoint));
            let first = self.tokens[start.index()].kind;

            token.cues |= CueSet::IN_MACRO.when(stack.in_macro())
                | CueSet::PREV_INTRODUCES_TYPE
                    .when(!stack.struct_literal() && prev.is_some_and(PrevInfo::is_colon));

            match token.kind {
                // Exit any malformed header frames, such as in the following code:
                // if cond;
                // { f(); } // this doesn't count as the if body
                RepairTokenKind::Semi => {
                    stack.pop_while(|f| matches!(f.kind, FrameKind::Header { .. }));
                }
                RepairTokenKind::Comma | RepairTokenKind::FatArrow if !stack.in_decl_header() => {
                    stack.pop_while(|f| matches!(f.kind, FrameKind::Header { .. }));
                }
                _ => {}
            }

            if let RepairTokenKind::Keyword(keyword) = token.kind
                && let Some((body_owner, kind)) = match keyword {
                    Keyword::Extern
                    | Keyword::Impl
                    | Keyword::Fn
                    | Keyword::Mod
                    | Keyword::Trait
                        if prev.is_some_and(PrevInfo::is_item_valid_after) =>
                    {
                        Some((DelimOwner::Block, HeaderKind::Decl))
                    }
                    // Prevent `else if` from opening two headers
                    Keyword::If
                        if !prev.is_some_and(|p| {
                            p.token.kind == RepairTokenKind::Keyword(Keyword::Else)
                        }) =>
                    {
                        Some((DelimOwner::Block, HeaderKind::Expr))
                    }
                    Keyword::Else | Keyword::For | Keyword::Loop | Keyword::While => {
                        Some((DelimOwner::Block, HeaderKind::Expr))
                    }
                    Keyword::Enum | Keyword::Struct => {
                        Some((DelimOwner::StructOrEnum, HeaderKind::Decl))
                    }
                    Keyword::Match => Some((DelimOwner::Match, HeaderKind::Expr)),
                    _ => None,
                }
                && stack.can_push_header(kind)
            {
                stack.push_frame(FrameKind::Header { body_owner, kind }, false, false);
            }

            if let Some(delim) = token.kind.open_delim() {
                let mut struct_literal = false;
                let owner = if token.cues.contains(CueSet::PREV_IS_MACRO_BANG) {
                    Some(DelimOwner::Macro)
                } else if delim == Delimiter::Brace {
                    Some(
                        if stack.is_struct_literal_allowed()
                            && prev.is_some_and(|p| is_non_keyword_ident(p.first))
                        {
                            // TODO: generic struct literals (`Foo::<T> {}`)
                            struct_literal = true;
                            DelimOwner::StructOrEnum
                        } else if can_begin_body(prev)
                            && let Some(&Frame {
                                kind: FrameKind::Header { body_owner, .. },
                                ..
                            }) = stack.last()
                        {
                            body_owner
                        } else {
                            DelimOwner::Block
                        },
                    )
                } else {
                    None
                };
                stack.push_frame(
                    FrameKind::Delim {
                        open: start,
                        delim,
                        owner,
                        struct_literal,
                    },
                    false,
                    owner == Some(DelimOwner::Macro),
                );
            } else if let Some(close) = token.kind.close_delim() {
                for (i, frame) in stack.iter().enumerate().rev() {
                    if let &Frame {
                        kind: FrameKind::Delim { open, delim, .. },
                        ..
                    } = frame
                        && delim == close
                    {
                        self.partners[open.index()] = Some(start);
                        self.partners[start.index()] = Some(open);
                        stack.truncate(i);
                        break;
                    }
                }
            }

            prev = Some(PrevInfo {
                token: *token,
                first,
            });
        }

        println!("{tokens:#?}");

        // TODO: repair delimiters
        self.create_checkpoint();
    }
}
