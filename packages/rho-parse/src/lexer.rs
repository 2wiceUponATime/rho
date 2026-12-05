// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use rho_ast::token::{AttrStyle, CommentKind, IdentKind, Lit, LitKind, Token, TokenKind};
use rho_data_structures::bool_ext::BoolExt;
use rho_interner::Symbol;
use rho_lexer::{DocStyle, LiteralKind};
use rho_session::parse::{Diagnostic, DiagnosticKind, Level, ParseSess};
use rho_span::{BytePos, Span};
use rustc_literal_escaper::{Mode, check_for_errors};

use crate::delims::Search;

pub struct Lexer<'a> {
    psess: &'a ParseSess,
    /// The start of `src`
    start_pos: BytePos,
    /// The current position of the lexer
    pos: BytePos,
    /// The source text being lexed
    src: &'a str,
    /// The raw lexer
    lexer: rho_lexer::Lexer<'a>,
    /// The indentation  of the current line in bytes
    indentation: u32,
    search: Search,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str, psess: &'a ParseSess, start_pos: BytePos) -> Self {
        Self {
            psess,
            start_pos,
            pos: start_pos,
            src,
            lexer: rho_lexer::Lexer::new(src),
            indentation: 0,
            search: Search::new(),
        }
    }

    #[inline]
    fn intern(&self, s: &str) -> Symbol {
        self.psess.interner.borrow_mut().intern(s)
    }

    #[inline]
    fn intern_nfc(&self, s: &str) -> Symbol {
        self.psess.interner.borrow_mut().intern_nfc(s)
    }

    #[inline]
    fn src_index(&self, pos: BytePos) -> usize {
        (pos - self.start_pos) as usize
    }

    fn str_from(&self, start: BytePos) -> &str {
        self.str_from_to(start, self.pos)
    }

    fn str_from_to(&self, start: BytePos, end: BytePos) -> &'a str {
        &self.src[self.src_index(start)..self.src_index(end)]
    }

    pub fn bump(&mut self) -> Option<(Token, bool)> {
        let mut preceded_by_whitespace = false;
        loop {
            let token = self.lexer.next()?;
            let start = self.pos;
            self.pos += token.len;

            let kind = match token.kind {
                rho_lexer::TokenKind::Unknown => {
                    // TODO: unknown characters error
                    continue;
                }
                rho_lexer::TokenKind::Semi => TokenKind::Semi,
                rho_lexer::TokenKind::Comma => TokenKind::Comma,
                rho_lexer::TokenKind::Dot => TokenKind::Dot,
                rho_lexer::TokenKind::OpenParen => TokenKind::OpenParen,
                rho_lexer::TokenKind::CloseParen => TokenKind::CloseParen,
                rho_lexer::TokenKind::OpenBrace => TokenKind::OpenBrace,
                rho_lexer::TokenKind::CloseBrace => TokenKind::CloseBrace,
                rho_lexer::TokenKind::OpenBracket => TokenKind::OpenBracket,
                rho_lexer::TokenKind::CloseBracket => TokenKind::CloseBracket,
                rho_lexer::TokenKind::At => TokenKind::At,
                rho_lexer::TokenKind::Pound => TokenKind::Pound,
                rho_lexer::TokenKind::Tilde => TokenKind::Tilde,
                rho_lexer::TokenKind::Question => TokenKind::Question,
                rho_lexer::TokenKind::Colon => TokenKind::Colon,
                rho_lexer::TokenKind::Dollar => TokenKind::Dollar,
                rho_lexer::TokenKind::Eq => TokenKind::Eq,
                rho_lexer::TokenKind::Bang => TokenKind::Bang,
                rho_lexer::TokenKind::Lt => TokenKind::Lt,
                rho_lexer::TokenKind::Gt => TokenKind::Gt,
                rho_lexer::TokenKind::Minus => TokenKind::Minus,
                rho_lexer::TokenKind::And => TokenKind::And,
                rho_lexer::TokenKind::Or => TokenKind::Or,
                rho_lexer::TokenKind::Plus => TokenKind::Plus,
                rho_lexer::TokenKind::Star => TokenKind::Star,
                rho_lexer::TokenKind::Slash => TokenKind::Slash,
                rho_lexer::TokenKind::Caret => TokenKind::Caret,
                rho_lexer::TokenKind::Percent => TokenKind::Percent,
                rho_lexer::TokenKind::Ident => {
                    TokenKind::Ident(self.intern_nfc(self.str_from(start)), IdentKind::Normal)
                }
                rho_lexer::TokenKind::RawIdent => {
                    TokenKind::Ident(self.intern_nfc(self.str_from(start + 2)), IdentKind::Raw)
                }
                rho_lexer::TokenKind::Literal { kind, suffix_start } => {
                    let suffix_start = start + suffix_start;
                    let (kind, symbol) = self.cook_lexer_literal(start, suffix_start, kind);
                    let suffix =
                        (suffix_start < self.pos).then(|| self.intern(self.str_from(suffix_start)));
                    TokenKind::Literal(Lit {
                        kind,
                        symbol,
                        suffix,
                    })
                }
                rho_lexer::TokenKind::Label { valid_start } => {
                    let lifetime_name = self.intern_nfc(self.str_from(start + 1));
                    // TODO: emit "invalid label" diagnostic
                    TokenKind::Label(lifetime_name, IdentKind::Normal)
                }
                rho_lexer::TokenKind::Whitespace => {
                    let src = self.str_from(start);
                    if let Some(newline) = memchr::memrchr(b'\n', src.as_bytes()) {
                        self.indentation = (src.len() - newline - 1) as u32;
                    }
                    preceded_by_whitespace = true;
                    continue;
                }
                rho_lexer::TokenKind::LineComment { doc_style } => {
                    let Some(doc_style) = doc_style else {
                        preceded_by_whitespace = true;
                        continue;
                    };

                    // Skip the leading `///` or `//!`
                    let content_start = start + 3;
                    self.cook_doc_comment(
                        self.str_from(content_start),
                        CommentKind::Line,
                        doc_style,
                    )
                }
                rho_lexer::TokenKind::BlockComment {
                    doc_style,
                    terminated,
                } => {
                    let Some(doc_style) = doc_style else {
                        preceded_by_whitespace = true;
                        continue;
                    };

                    // Skip the leading `/**` or `/*!`
                    let content_start = start + 3;
                    let content_end = self.pos - terminated.then_or_default(2);

                    self.cook_doc_comment(
                        self.str_from_to(content_start, content_end),
                        CommentKind::Block,
                        doc_style,
                    )
                }
            };
            let token = Token::new(kind, Span::new(start, self.pos));
            self.search.step(&token, self.indentation);
            return Some((token, preceded_by_whitespace));
        }
    }

    fn cook_doc_comment(
        &self,
        content: &str,
        comment_kind: CommentKind,
        doc_style: DocStyle,
    ) -> TokenKind {
        let attr_style = match doc_style {
            DocStyle::Outer => AttrStyle::Outer,
            DocStyle::Inner => AttrStyle::Inner,
        };

        TokenKind::DocComment(comment_kind, attr_style, self.intern(content))
    }

    fn cook_lexer_literal(
        &self,
        start: BytePos,
        end: BytePos,
        kind: rho_lexer::LiteralKind,
    ) -> (LitKind, Symbol) {
        // TODO:
        // - unterminated errors
        // - "too many hashes" errors
        // - number validation
        match kind {
            LiteralKind::Int { base } => {
                (LitKind::Integer, self.intern(self.str_from_to(start, end)))
            }
            LiteralKind::Float { base } => {
                (LitKind::Float, self.intern(self.str_from_to(start, end)))
            }
            LiteralKind::Char { terminated } => {
                self.cook_quoted(LitKind::Char, Mode::Char, start, end, 1, terminated.into())
            }
            LiteralKind::Byte { terminated } => {
                self.cook_quoted(LitKind::Byte, Mode::Byte, start, end, 2, terminated.into())
            }
            LiteralKind::Str { terminated } => {
                self.cook_quoted(LitKind::Str, Mode::Str, start, end, 1, terminated.into())
            }
            LiteralKind::ByteStr { terminated } => self.cook_quoted(
                LitKind::ByteStr,
                Mode::ByteStr,
                start,
                end,
                2,
                terminated.into(),
            ),
            LiteralKind::CStr { terminated } => {
                self.cook_quoted(LitKind::CStr, Mode::CStr, start, end, 2, terminated.into())
            }
            LiteralKind::RawStr {
                n_hashes,
                terminated,
            } => {
                if let Some(n) = n_hashes.count() {
                    self.cook_quoted(
                        LitKind::ByteStrRaw(n),
                        Mode::RawByteStr,
                        start,
                        end,
                        2 + n as u32,
                        terminated.then_or_default(1 + n as u32),
                    )
                } else {
                    (LitKind::StrRaw(u8::MAX), self.intern(""))
                }
            }
            LiteralKind::RawByteStr {
                n_hashes,
                terminated,
            } => {
                if let Some(n) = n_hashes.count() {
                    self.cook_quoted(
                        LitKind::ByteStrRaw(n),
                        Mode::RawByteStr,
                        start,
                        end,
                        3 + n as u32,
                        terminated.then_or_default(1 + n as u32),
                    )
                } else {
                    (LitKind::ByteStrRaw(u8::MAX), self.intern(""))
                }
            }
            LiteralKind::RawCStr {
                n_hashes,
                terminated,
            } => {
                if let Some(n) = n_hashes.count() {
                    self.cook_quoted(
                        LitKind::CStrRaw(n),
                        Mode::RawCStr,
                        start,
                        end,
                        3 + n as u32,
                        terminated.then_or_default(1 + n as u32),
                    )
                } else {
                    (LitKind::CStrRaw(u8::MAX), self.intern(""))
                }
            }
        }
    }

    fn cook_quoted(
        &self,
        kind: LitKind,
        mode: Mode,
        start: BytePos,
        end: BytePos,
        prefix_len: u32,
        suffix_len: u32,
    ) -> (LitKind, Symbol) {
        let content_start = start + prefix_len;
        let content_end = end - suffix_len;
        let lit_content = self.str_from_to(content_start, content_end);
        check_for_errors(lit_content, mode, |range, err| {
            let span = Span::new(
                content_start + range.start as u32,
                content_start + range.end as u32,
            );
            self.psess.diagnostic(Diagnostic::new(
                if err.is_fatal() {
                    Level::Error
                } else {
                    Level::Warning
                },
                DiagnosticKind::Escape(err),
                span,
            ));
        });

        (
            kind,
            self.intern(self.str_from_to(content_start, content_end)),
        )
    }

    pub fn finish(self) {
        println!("{:#?}", self.search);
    }
}

impl Iterator for Lexer<'_> {
    type Item = (Token, bool);

    fn next(&mut self) -> Option<Self::Item> {
        self.bump()
    }
}
