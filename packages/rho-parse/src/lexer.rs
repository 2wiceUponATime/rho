// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use std::ops::Range;

use nonmax::NonMaxU32;
use rho_ast::token::{AttrStyle, CommentKind, IdentKind, Lit, LitKind, Spacing, Token, TokenKind};
use rho_cursor::Cursor;
use rho_data_structures::bool_ext::BoolExt;
use rho_interner::Symbol;
use rho_lexer::{Base, DocStyle, LiteralKind};
use rho_macros::Constructor;
use rho_session::parse::{Diagnostic, IntoDiagnostic, Level, ParseSess};
use rho_span::{BytePos, Span};
use rustc_literal_escaper::{EscapeError, Mode, check_for_errors};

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
    indent: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct TriviaInfo {
    pub first_on_line: bool,
    /// Number of bytes of whitespace directly before this token
    pub leading_whitespace: u32,
    /// None if the line started inside a block comment
    pub indent: Option<NonMaxU32>,
}

#[derive(Constructor)]
struct EscapeDiag {
    err: EscapeError,
    span: Span,
}

impl IntoDiagnostic for EscapeDiag {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(if self.err.is_fatal() {
                Level::Error
            } else {
                Level::Warning
            })
            .span(self.span)
            .message(
                match self.err {
                    EscapeError::ZeroChars | EscapeError::MoreThanOneChar => {
                        "expected exactly one character in literal"
                    }
                    EscapeError::LoneSlash => r"expected continuation after `\`",
                    EscapeError::InvalidEscape => "invalid escape sequence",
                    EscapeError::BareCarriageReturn
                    | EscapeError::BareCarriageReturnInRawString => {
                        r"raw carriage return in string"
                    }
                    EscapeError::EscapeOnlyChar => "expected this character to be escaped",
                    EscapeError::TooShortHexEscape => {
                        r"expected two digits in hex escape, like `\x4f`"
                    }
                    EscapeError::InvalidCharInHexEscape => "invalid hexadecimal digit in escape",
                    EscapeError::OutOfRangeHexEscape => "character out of ASCII range",
                    EscapeError::NoBraceInUnicodeEscape => {
                        r"expected `{` after `\u`, like `\u{20ac}`"
                    }
                    EscapeError::InvalidCharInUnicodeEscape => {
                        "unexpected character in Unicode escape"
                    }
                    EscapeError::EmptyUnicodeEscape => "empty Unicode escape",
                    EscapeError::UnclosedUnicodeEscape => "Unicode escape missing closing `}`",
                    EscapeError::LeadingUnderscoreUnicodeEscape => {
                        "leading underscore in Unicode escape"
                    }
                    EscapeError::OverlongUnicodeEscape
                    | EscapeError::LoneSurrogateUnicodeEscape
                    | EscapeError::OutOfRangeUnicodeEscape => "invalid Unicode character",
                    EscapeError::UnicodeEscapeInByte => "Unicode escape in byte is not allowed",
                    EscapeError::NonAsciiCharInByte => "non-ASCII character in byte literal",
                    EscapeError::NulInCStr => "null character in C string",
                    EscapeError::UnskippedWhitespaceWarning => "this whitespace is not skipped",
                    EscapeError::MultipleSkippedLinesWarning => {
                        r"multiple lines skipped after line ending with `\`"
                    }
                }
                .to_owned(),
            )
            .notes(vec![])
            .build()
    }
}

#[derive(Constructor)]
struct InvalidLifetime {
    span: Span,
}

impl IntoDiagnostic for InvalidLifetime {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message("invalid lifetime or label".to_owned())
            .notes(vec!["lifetimes must be identifiers like `foo`".to_owned()])
            .build()
    }
}

#[derive(Clone, Copy)]
enum UnterminatedKind {
    BlockComment,
    Literal(LitKind),
}

impl UnterminatedKind {
    fn message(self) -> String {
        match self {
            Self::BlockComment => "missing trailing `*/` to terminate block comment".to_owned(),
            Self::Literal(kind) => format!("unterminated {} literal", kind.describe()),
        }
    }
}

#[derive(Constructor)]
struct Unterminated {
    kind: UnterminatedKind,
    span: Span,
}

impl Unterminated {
    pub fn block_comment(span: Span) -> Self {
        Self {
            kind: UnterminatedKind::BlockComment,
            span,
        }
    }

    pub fn literal(kind: LitKind, span: Span) -> Self {
        Self {
            kind: UnterminatedKind::Literal(kind),
            span,
        }
    }
}

impl IntoDiagnostic for Unterminated {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message(self.kind.message())
            .notes(vec![])
            .build()
    }
}

struct TooManyHashes(Span);

impl IntoDiagnostic for TooManyHashes {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.0)
            .message("too many hashes in raw string literal".to_owned())
            .notes(vec![
                "raw strings may be delimited by at most 254 `#` symbols".to_owned(),
            ])
            .build()
    }
}

#[derive(Constructor)]
struct UnexpectedCharacters {
    plural: bool,
    span: Span,
}

impl IntoDiagnostic for UnexpectedCharacters {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message(
                if self.plural {
                    "unexpected characters"
                } else {
                    "unexpected character"
                }
                .to_owned(),
            )
            .notes(vec![])
            .build()
    }
}

#[derive(Constructor)]
struct InvalidDigits {
    plural: bool,
    base: Base,
    span: Span,
}

impl IntoDiagnostic for InvalidDigits {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message(format!(
                "invalid digit{} in {} literal",
                self.plural.then_some_or_default("s"),
                self.base.describe(),
            ))
            .notes(vec![])
            .build()
    }
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str, psess: &'a ParseSess, start_pos: BytePos) -> Self {
        Self {
            psess,
            start_pos,
            pos: start_pos,
            src,
            lexer: rho_lexer::Lexer::new(src),
            indent: Some(0),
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

    fn span_from(&self, start: BytePos) -> Span {
        Span::new(start, self.pos)
    }

    pub fn bump(&mut self) -> Option<(Token, TriviaInfo)> {
        let mut spacing = Spacing::Joint;
        let mut first_on_line = false;
        let mut leading_whitespace = 0;
        loop {
            let token = self.lexer.next()?;
            let start = self.pos;
            self.pos += token.len;

            let kind = match token.kind {
                rho_lexer::TokenKind::Unknown => {
                    self.psess.emit(UnexpectedCharacters::new(
                        token.len > 1,
                        self.span_from(start),
                    ));
                    leading_whitespace = 0;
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
                rho_lexer::TokenKind::Lifetime { valid_start } => {
                    if !valid_start {
                        self.psess
                            .emit(InvalidLifetime::new(self.span_from(start + 1)));
                    }
                    let lifetime_name = self.intern_nfc(self.str_from(start + 1));
                    TokenKind::Lifetime(lifetime_name, IdentKind::Normal)
                }
                rho_lexer::TokenKind::Whitespace => {
                    let src = self.str_from(start);
                    if let Some(newline) = memchr::memrchr(b'\n', src.as_bytes()) {
                        first_on_line = true;
                        leading_whitespace = (src.len() - newline - 1) as u32;
                        self.indent = Some(leading_whitespace);
                    } else {
                        leading_whitespace = self.pos - start;
                    }
                    spacing = Spacing::Alone;
                    continue;
                }
                rho_lexer::TokenKind::LineComment { doc_style } => {
                    let Some(doc_style) = doc_style else {
                        spacing = Spacing::Alone;
                        leading_whitespace = 0;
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
                    if !terminated {
                        self.psess.emit(Unterminated::block_comment(Span::new(
                            start,
                            start + 2 + doc_style.is_some().into(),
                        )));
                    }

                    let Some(doc_style) = doc_style else {
                        if memchr::memchr(b'\n', self.str_from(start).as_bytes()).is_some() {
                            // Here, the `let` statement has no meaningful indentation:
                            //
                            // ```
                            // /*
                            // declare the variable
                            // */ let foo = 5;
                            // ```
                            self.indent = None;
                        }
                        spacing = Spacing::Alone;
                        leading_whitespace = 0;
                        continue;
                    };

                    // Skip the leading `/**` or `/*!`
                    let content_start = start + 3;
                    let content_end = self.pos - terminated.then_some_or_default(2);

                    self.cook_doc_comment(
                        self.str_from_to(content_start, content_end),
                        CommentKind::Block,
                        doc_style,
                    )
                }
            };
            let token = Token::new(kind, Span::new(start, self.pos), spacing);
            return Some((
                token,
                TriviaInfo {
                    first_on_line,
                    leading_whitespace,
                    indent: self.indent.and_then(NonMaxU32::new),
                },
            ));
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
        // TODO: number validation
        match kind {
            LiteralKind::Int { base } => {
                self.validate_number(base, start, end);
                (LitKind::Integer, self.intern(self.str_from_to(start, end)))
            }
            LiteralKind::Float { base } => {
                self.validate_number(base, start, end);
                (LitKind::Float, self.intern(self.str_from_to(start, end)))
            }
            LiteralKind::Char { terminated } => self.cook_quoted(
                LitKind::Char,
                Mode::Char,
                start..end,
                terminated,
                1,
                terminated.into(),
            ),
            LiteralKind::Byte { terminated } => self.cook_quoted(
                LitKind::Byte,
                Mode::Byte,
                start..end,
                terminated,
                2,
                terminated.into(),
            ),
            LiteralKind::Str { terminated } => self.cook_quoted(
                LitKind::Str,
                Mode::Str,
                start..end,
                terminated,
                1,
                terminated.into(),
            ),
            LiteralKind::ByteStr { terminated } => self.cook_quoted(
                LitKind::ByteStr,
                Mode::ByteStr,
                start..end,
                terminated,
                2,
                terminated.into(),
            ),
            LiteralKind::CStr { terminated } => self.cook_quoted(
                LitKind::CStr,
                Mode::CStr,
                start..end,
                terminated,
                2,
                terminated.into(),
            ),
            LiteralKind::RawStr {
                n_hashes,
                terminated,
            } => {
                if let Some(n) = n_hashes.count() {
                    self.cook_quoted(
                        LitKind::ByteStrRaw(n),
                        Mode::RawByteStr,
                        start..end,
                        terminated,
                        2 + n as u32,
                        terminated.then_some_or_default(1 + n as u32),
                    )
                } else {
                    self.psess.emit(TooManyHashes(self.span_from(start)));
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
                        start..end,
                        terminated,
                        3 + n as u32,
                        terminated.then_some_or_default(1 + n as u32),
                    )
                } else {
                    self.psess.emit(TooManyHashes(self.span_from(start)));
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
                        start..end,
                        terminated,
                        3 + n as u32,
                        terminated.then_some_or_default(1 + n as u32),
                    )
                } else {
                    self.psess.emit(TooManyHashes(self.span_from(start)));
                    (LitKind::CStrRaw(u8::MAX), self.intern(""))
                }
            }
        }
    }

    fn validate_number(&self, base: Base, start: BytePos, end: BytePos) {
        let digits_start = start + base.prefix_len();
        let mut digits = Cursor::new(self.str_from_to(digits_start, end).chars());
        while let Some(c) = digits.bump() {
            if c != '.' && !base.is_valid_digit(c) {
                let start = digits_start + (digits.position() - c.len_utf8()) as u32;
                let plural = digits.eat_while(|c| c != '.' && !base.is_valid_digit(c)) != 0;
                let end = digits_start + digits.position() as u32;
                self.psess
                    .emit(InvalidDigits::new(plural, base, Span::new(start, end)));
                break;
            }
        }
    }

    fn cook_quoted(
        &self,
        kind: LitKind,
        mode: Mode,
        range: Range<BytePos>,
        terminated: bool,
        prefix_len: u32,
        suffix_len: u32,
    ) -> (LitKind, Symbol) {
        if !terminated {
            self.psess.emit(Unterminated::literal(
                kind,
                Span::new(range.start, range.end),
            ));
        }

        let content_start = range.start + prefix_len;
        let content_end = range.end - suffix_len;
        let lit_content = self.str_from_to(content_start, content_end);
        check_for_errors(lit_content, mode, |range, err| {
            let span = Span::new(
                content_start + range.start as u32,
                content_start + range.end as u32,
            );
            self.psess.emit(EscapeDiag::new(err, span));
        });

        (
            kind,
            self.intern(self.str_from_to(content_start, content_end)),
        )
    }
}

impl Iterator for Lexer<'_> {
    type Item = (Token, TriviaInfo);

    fn next(&mut self) -> Option<Self::Item> {
        self.bump()
    }
}
