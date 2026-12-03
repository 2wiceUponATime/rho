// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

// TODO: replace this with a layer above rho-lexer

use std::str::Chars;

use memchr::memchr;
use rho_cursor::Cursor;
use rho_interner::Symbol;
use rho_macros::DebugWith;
use rho_session::parse::{Diagnostic, DiagnosticKind, Level, ParseSess};
use rho_span::{BytePos, RelativeBytePos, Span, source_map::SourceFile};
use rustc_literal_escaper::{EscapeError, Mode, check_for_errors, unescape_char, unescape_str};
use unicode_ident::{is_xid_continue, is_xid_start};

// Based on `rustc_ast::token::TokenKind`
#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum TokenKind {
    /* Expression-operator symbols */
    /// `=`
    Eq,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `==`
    EqEq,
    /// `!=`
    Ne,
    /// `>=`
    Ge,
    /// `>`
    Gt,
    /// `&&`
    AndAnd,
    /// `||`
    OrOr,
    /// `!`
    Bang,
    /// `~`
    Tilde,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `^`
    Caret,
    /// `&`
    And,
    /// `|`
    Or,
    /// `<<`
    Shl,
    /// `>>`
    Shr,
    /// `+=`
    PlusEq,
    /// `-=`
    MinusEq,
    /// `*=`
    StarEq,
    /// `/=`
    SlashEq,
    /// `%=`
    PercentEq,
    /// `^=`
    CaretEq,
    /// `&=`
    AndEq,
    /// `|=`
    OrEq,
    /// `<<=`
    ShlEq,
    /// `>>=`
    ShrEq,

    /* Structural symbols */
    /// `@`
    At,
    /// `.`
    Dot,
    /// `..`
    DotDot,
    /// `...`
    DotDotDot,
    /// `..=`
    DotDotEq,
    /// `,`
    Comma,
    /// `;`
    Semi,
    /// `:`
    Colon,
    /// `::`
    PathSep,
    /// `->`
    RArrow,
    /// `<-`
    LArrow,
    /// `=>`
    FatArrow,
    /// `#`
    Pound,
    /// `$`
    Dollar,
    /// `?`
    Question,
    /// `(`
    OpenParen,
    /// `)`
    CloseParen,
    /// `{`
    OpenBrace,
    /// `}`
    CloseBrace,
    /// `[`
    OpenBracket,
    /// `]`
    CloseBracket,

    /// String literal
    StringLiteral {
        contents: Symbol,
        suffix: Option<Symbol>,
    },
    /// Character literal
    CharLiteral { value: char, suffix: Option<Symbol> },
    /// Number literal without a decimal point
    IntLiteral {
        value: Symbol,
        suffix: Option<Symbol>,
    },
    /// Number literal with a decimal point
    FloatLiteral {
        value: Symbol,
        suffix: Option<Symbol>,
    },

    /// Identifier token
    Ident(Symbol),
    /// Identifier token prefixed with `r#`
    RawIdent(Symbol),
    /// Identifier token prefixed with `'`
    Label(Symbol),

    /// End of file
    Eof,
}

#[derive(Clone, Copy, Debug, DebugWith)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

const EOF_CHAR: char = '\0';
const ERROR_CHAR: char = '\u{FFFD}';

fn is_id_start(c: char) -> bool {
    c == '_' || is_xid_start(c)
}

fn is_id_continue(c: char) -> bool {
    is_xid_continue(c)
}

/// Returns true if `c` is a valid token start.
fn is_known_start(c: char) -> bool {
    is_id_start(c)
        || c.is_ascii_digit()
        || matches!(
            c,
            '=' | '<'
                | '!'
                | '>'
                | '&'
                | '|'
                | '~'
                | '+'
                | '-'
                | '*'
                | '/'
                | '%'
                | '^'
                | '@'
                | '.'
                | ','
                | ';'
                | ':'
                | '#'
                | '$'
                | '?'
                | '\''
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | '"'
        )
}

pub struct Lexer<'a> {
    session: &'a ParseSess,
    file: &'a SourceFile,
    cursor: Cursor<Chars<'a>>,
    // Set to `false` after a dot token so `x.0.1` is lexed as `x . 0 . 1`, not `x . 0.1`
    allow_floats: bool,
    done: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(session: &'a ParseSess, file: &'a SourceFile) -> Self {
        Self {
            session,
            file,
            cursor: Cursor::new(file.src.chars()),
            allow_floats: true,
            done: false,
        }
    }

    #[must_use]
    fn first(&self) -> char {
        self.cursor.get_ref().clone().next().unwrap_or(EOF_CHAR)
    }

    #[must_use]
    fn second(&self) -> char {
        let mut c = self.cursor.get_ref().clone();
        c.next();
        c.next().unwrap_or(EOF_CHAR)
    }

    #[must_use]
    fn pos(&self) -> BytePos {
        self.file.from_relative(self.relative_pos())
    }

    #[must_use]
    fn relative_pos(&self) -> RelativeBytePos {
        RelativeBytePos(self.cursor.position() as u32)
    }

    #[must_use]
    fn span_from(&self, start: BytePos) -> Span {
        Span::new(start, self.pos())
    }

    #[must_use]
    fn span_to(&self, end: BytePos) -> Span {
        Span::new(self.pos(), end)
    }

    #[must_use]
    fn src_from(&self, start: RelativeBytePos) -> &str {
        self.file.src_at(start, self.relative_pos())
    }

    fn int_literal_from(&mut self, start: RelativeBytePos) -> TokenKind {
        TokenKind::IntLiteral {
            value: self.intern(self.src_from(start)),
            suffix: self.suffix(),
        }
    }

    fn exponent(&mut self) {
        let start = self.pos();
        if self.cursor.eat('e') {
            if matches!(self.first(), '+' | '-') {
                self.cursor.bump();
            }
            let mut has_digits = false;
            while matches!(self.first(), '0'..='9' | '_') {
                if self.cursor.bump() != Some('_') {
                    has_digits = true;
                }
            }
            if !has_digits {
                self.session.diagnostic(Diagnostic::error(
                    DiagnosticKind::ExpectedIntegerExponent,
                    self.span_from(start),
                ));
            }
        }
    }

    fn number_literal(&mut self, first: char, start: RelativeBytePos) -> TokenKind {
        if first == '0' {
            match self.first() {
                'x' => {
                    self.cursor.bump();
                    self.cursor.eat_while(|c| c.is_ascii_hexdigit() || c == '_');
                    return self.int_literal_from(start);
                }
                'b' => {
                    self.cursor.bump();
                    self.cursor.eat_while(|c| matches!(c, '0' | '1' | '_'));
                    let lit = self.int_literal_from(start);
                    if self.first().is_ascii_digit() {
                        self.session.diagnostic(Diagnostic::error(
                            DiagnosticKind::NonBinaryDigit,
                            self.span_to(self.pos() + 1),
                        ));
                        self.cursor.eat_while(|c| c.is_ascii_digit() || c == '_');
                    }
                    return lit;
                }
                _ => {}
            }
        }
        self.cursor.eat_while(|c| c.is_ascii_digit() || c == '_');
        if self.allow_floats && self.second().is_ascii_digit() && self.cursor.eat('.') {
            self.cursor.eat_while(|c| c.is_ascii_digit());
            self.exponent();
            TokenKind::FloatLiteral {
                value: self.intern(self.src_from(start)),
                suffix: self.suffix(),
            }
        } else {
            self.exponent();
            self.int_literal_from(start)
        }
    }

    fn intern(&self, s: &str) -> Symbol {
        self.session.interner.borrow_mut().intern(s)
    }

    fn intern_nfc(&self, s: &str) -> Symbol {
        self.session.interner.borrow_mut().intern_nfc(s)
    }

    fn bump_with<T>(&mut self, value: T) -> T {
        self.cursor.bump();
        value
    }

    fn check_for_errors(&self, src: &str, mode: Mode, content_start: RelativeBytePos) {
        let content_start = self.file.from_relative(content_start);
        check_for_errors(src, mode, |range, err| {
            let span = Span::new(
                content_start + range.start as u32,
                content_start + range.end as u32,
            );
            let level = if err.is_fatal() {
                Level::Error
            } else {
                Level::Warning
            };
            self.session
                .diagnostic(Diagnostic::new(level, DiagnosticKind::Escape(err), span));
        });
    }

    fn string_literal(&mut self) -> (Symbol, Option<Symbol>) {
        let content_start = self.relative_pos();
        let start = self.pos() - 1;
        let mut escaped = false;
        let mut needs_baking = false;
        loop {
            let Some(c) = self.cursor.bump() else {
                self.session.diagnostic(Diagnostic::error(
                    DiagnosticKind::UnterminatedStringLiteral,
                    self.span_from(start),
                ));
                let src = self.src_from(content_start);
                return (self.unescape_str(src, content_start, needs_baking), None);
            };
            if c == '\\' {
                escaped = true;
                needs_baking = true;
            }
            if c == '\r' {
                needs_baking = true;
            }
            if c == '"' && !escaped {
                break;
            }
            escaped = false;
        }
        let src = self.file.src_at(content_start, self.relative_pos() - 1);
        (
            self.unescape_str(src, content_start, needs_baking),
            self.suffix(),
        )
    }

    fn unescape_str(
        &self,
        src: &str,
        content_start: RelativeBytePos,
        needs_baking: bool,
    ) -> Symbol {
        let content_start = self.file.from_relative(content_start);
        if needs_baking {
            let mut out = String::with_capacity(src.len());
            unescape_str(src, |range, res| match res {
                Ok(c) => out.push(c),
                Err(err) => {
                    let span = Span::new(
                        content_start + range.start as u32,
                        content_start + range.end as u32,
                    );
                    let level = if err.is_fatal() {
                        Level::Error
                    } else {
                        Level::Warning
                    };
                    self.session.diagnostic(Diagnostic::new(
                        level,
                        DiagnosticKind::Escape(err),
                        span,
                    ));
                }
            });
            self.intern(&out)
        } else {
            self.intern(src)
        }
    }

    fn raw_string(&mut self, start: RelativeBytePos, n_hashes: u32) -> TokenKind {
        let start = self.file.from_relative(start);
        let content_start = self.relative_pos();
        'outer: loop {
            let Some(c) = self.cursor.bump() else {
                self.session.diagnostic(Diagnostic::error(
                    DiagnosticKind::UnterminatedStringLiteral,
                    self.span_from(start),
                ));
                return TokenKind::StringLiteral {
                    contents: self.intern(self.src_from(content_start)),
                    suffix: self.suffix(),
                };
            };
            if c == '"' {
                let end = self.relative_pos() - 1;
                for _ in 0..n_hashes {
                    if self.cursor.bump() != Some('#') {
                        continue 'outer;
                    }
                }
                return TokenKind::StringLiteral {
                    contents: self.intern(self.file.src_at(content_start, end)),
                    suffix: self.suffix(),
                };
            }
        }
    }

    fn ident(&mut self, start: RelativeBytePos) -> Symbol {
        self.cursor.eat_while(is_id_continue);
        self.intern_nfc(self.src_from(start))
    }

    fn suffix(&mut self) -> Option<Symbol> {
        if is_id_start(self.first()) {
            Some(self.ident(self.relative_pos()))
        } else {
            None
        }
    }

    fn next_kind(&mut self) -> Option<TokenKind> {
        // TODO: byte literals and byte string literals
        let start = self.relative_pos();
        let Some(first) = self.cursor.bump() else {
            self.done = true;
            return Some(TokenKind::Eof);
        };
        Some(match first {
            c if is_id_start(c) => {
                if c == 'r' {
                    match self.first() {
                        '#' => {
                            let n_hashes = self.cursor.eat_while(|c| c == '#') as u32;
                            match self.first() {
                                '"' => {
                                    self.cursor.bump();
                                    return Some(self.raw_string(start, n_hashes));
                                }
                                c => {
                                    let sym = if is_id_start(c) {
                                        if n_hashes > 1 {
                                            self.session.diagnostic(Diagnostic::error(
                                                DiagnosticKind::TooManyHashesInRawIdent,
                                                self.span_from(self.file.from_relative(start)),
                                            ));
                                        }
                                        self.ident(self.relative_pos())
                                    } else {
                                        self.session.diagnostic(Diagnostic::error(
                                            DiagnosticKind::UnexpectedAfterRawPrefix,
                                            self.span_from(self.file.from_relative(start) - 1),
                                        ));
                                        self.intern("")
                                    };
                                    return Some(TokenKind::RawIdent(sym));
                                }
                            }
                        }
                        '"' => {
                            self.cursor.bump();
                            return Some(self.raw_string(start, 0));
                        }
                        _ => {}
                    }
                }
                let sym = self.ident(start);
                if matches!(self.first(), '"' | '\'') {
                    self.session.diagnostic(Diagnostic::error(
                        DiagnosticKind::UnknownLiteralPrefix,
                        self.span_from(self.file.from_relative(start)),
                    ));
                }
                TokenKind::Ident(sym)
            }
            c if c.is_ascii_digit() => {
                return Some(self.number_literal(c, start));
            }
            '=' => match self.first() {
                '=' => self.bump_with(TokenKind::EqEq),
                '>' => self.bump_with(TokenKind::FatArrow),
                _ => TokenKind::Eq,
            },
            '<' => match self.first() {
                '=' => self.bump_with(TokenKind::Le),
                '<' => {
                    self.cursor.bump();
                    match self.first() {
                        '=' => self.bump_with(TokenKind::ShlEq),
                        _ => TokenKind::Shl,
                    }
                }
                '-' => self.bump_with(TokenKind::LArrow),
                _ => TokenKind::Lt,
            },
            '!' => match self.first() {
                '=' => self.bump_with(TokenKind::Ne),
                _ => TokenKind::Bang,
            },
            '>' => match self.first() {
                '=' => self.bump_with(TokenKind::Ge),
                '>' => {
                    self.cursor.bump();
                    match self.first() {
                        '=' => self.bump_with(TokenKind::ShrEq),
                        _ => TokenKind::Shr,
                    }
                }
                _ => TokenKind::Gt,
            },
            '&' => match self.first() {
                '&' => self.bump_with(TokenKind::AndAnd),
                '=' => self.bump_with(TokenKind::AndEq),
                _ => TokenKind::And,
            },
            '|' => match self.first() {
                '|' => self.bump_with(TokenKind::OrOr),
                '=' => self.bump_with(TokenKind::OrEq),
                _ => TokenKind::Or,
            },
            '~' => TokenKind::Tilde,
            '+' => match self.first() {
                '=' => self.bump_with(TokenKind::PlusEq),
                _ => TokenKind::Plus,
            },
            '-' => match self.first() {
                '=' => self.bump_with(TokenKind::MinusEq),
                '>' => self.bump_with(TokenKind::RArrow),
                _ => TokenKind::Minus,
            },
            '*' => match self.first() {
                '=' => self.bump_with(TokenKind::StarEq),
                _ => TokenKind::Star,
            },
            '/' => match self.first() {
                '/' => {
                    let rest = self.cursor.get_ref().as_str();
                    let next = if let Some(idx) = memchr(b'\n', rest.as_bytes()) {
                        &rest[idx..]
                    } else {
                        ""
                    };
                    *self.cursor.get_mut() = next.chars();
                    return None;
                }
                '*' => {
                    let start = self.pos() - 1;
                    self.cursor.bump();
                    let mut depth = 0;
                    loop {
                        let Some(c) = self.cursor.bump() else {
                            self.session.diagnostic(Diagnostic::error(
                                DiagnosticKind::UnterminatedBlockComment,
                                self.span_from(start),
                            ));
                            break;
                        };
                        match c {
                            '/' if self.first() == '*' => {
                                self.cursor.bump();
                                depth += 1;
                            }
                            '*' if self.first() == '/' => {
                                self.cursor.bump();
                                if depth == 0 {
                                    break;
                                }
                                depth -= 1;
                            }
                            _ => {}
                        }
                    }
                    return None;
                }
                '=' => self.bump_with(TokenKind::SlashEq),
                _ => TokenKind::Slash,
            },
            '%' => match self.first() {
                '=' => self.bump_with(TokenKind::PercentEq),
                _ => TokenKind::Percent,
            },
            '^' => match self.first() {
                '=' => self.bump_with(TokenKind::CaretEq),
                _ => TokenKind::Caret,
            },
            '@' => TokenKind::At,
            '.' => match self.first() {
                '.' => {
                    self.cursor.bump();
                    match self.first() {
                        '.' => self.bump_with(TokenKind::DotDotDot),
                        '=' => self.bump_with(TokenKind::DotDotEq),
                        _ => TokenKind::DotDot,
                    }
                }
                _ => TokenKind::Dot,
            },
            ',' => TokenKind::Comma,
            ';' => TokenKind::Semi,
            ':' => match self.first() {
                ':' => self.bump_with(TokenKind::PathSep),
                _ => TokenKind::Colon,
            },
            '#' => TokenKind::Pound,
            '$' => TokenKind::Dollar,
            '?' => TokenKind::Question,
            '\'' => match self.first() {
                c if self.second() == '\'' => {
                    if c == '\'' {
                        self.session.diagnostic(Diagnostic::error(
                            DiagnosticKind::UnescapedQuote,
                            self.span_to(self.pos() + 1),
                        ));
                    }
                    self.cursor.bump();
                    self.cursor.bump();
                    TokenKind::CharLiteral {
                        value: c,
                        suffix: self.suffix(),
                    }
                }

                c if is_id_start(c) => {
                    let content_start = self.pos();
                    let sym = self.ident(self.relative_pos());
                    let content_end = self.pos();
                    if self.cursor.eat('\'') {
                        self.session.diagnostic(Diagnostic::error(
                            DiagnosticKind::Escape(EscapeError::MoreThanOneChar),
                            Span::new(content_start, content_end),
                        ));
                        TokenKind::CharLiteral {
                            value: ERROR_CHAR,
                            suffix: None,
                        }
                    } else {
                        TokenKind::Label(sym)
                    }
                }
                '\'' => {
                    let start = self.pos() - 1;
                    self.cursor.bump();
                    self.session.diagnostic(Diagnostic::error(
                        DiagnosticKind::Escape(EscapeError::ZeroChars),
                        self.span_from(start),
                    ));
                    TokenKind::CharLiteral {
                        value: ERROR_CHAR,
                        suffix: None,
                    }
                }
                _ => {
                    let content_start = self.relative_pos();
                    let start = self.file.from_relative(content_start) - 1;
                    self.cursor.bump();
                    let mut escaped = true;
                    loop {
                        let c = match self.cursor.bump() {
                            Some('\n') | None => {
                                self.session.diagnostic(Diagnostic::error(
                                    DiagnosticKind::UnterminatedCharLiteral,
                                    self.span_from(start),
                                ));
                                return Some(TokenKind::CharLiteral {
                                    value: unescape_char(self.src_from(content_start))
                                        .unwrap_or(ERROR_CHAR),
                                    suffix: None,
                                });
                            }
                            Some(c) => c,
                        };
                        if c == '\\' {
                            escaped = true;
                        }
                        if c == '\'' && !escaped {
                            break;
                        }
                        escaped = false;
                    }
                    let contents = self.file.src_at(content_start, self.relative_pos() - 1);
                    TokenKind::CharLiteral {
                        value: unescape_char(contents).unwrap_or_else(|_| {
                            self.check_for_errors(contents, Mode::Char, content_start);
                            ERROR_CHAR
                        }),
                        suffix: self.suffix(),
                    }
                }
            },
            '(' => TokenKind::OpenParen,
            ')' => TokenKind::CloseParen,
            '{' => TokenKind::OpenBrace,
            '}' => TokenKind::CloseBrace,
            '[' => TokenKind::OpenBracket,
            ']' => TokenKind::CloseBracket,
            '"' => {
                let (contents, suffix) = self.string_literal();
                TokenKind::StringLiteral { contents, suffix }
            }
            _ => {
                let start = self.pos() - first.len_utf8() as u32;
                self.session.diagnostic(Diagnostic::error(
                    if self.cursor.eat_while(|c| !is_known_start(c)) > 0 {
                        DiagnosticKind::UnexpectedCharacters
                    } else {
                        DiagnosticKind::UnexpectedCharacter
                    },
                    self.span_from(start),
                ));
                return None;
            }
        })
    }

    pub fn next_token(&mut self) -> Token {
        loop {
            self.cursor.eat_while(char::is_whitespace);

            let start = self.pos();
            if let Some(kind) = self.next_kind() {
                self.allow_floats = kind != TokenKind::Dot;
                return Token {
                    kind,
                    span: self.span_from(start),
                };
            }
        }
    }
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        (!self.done).then_some(self.next_token())
    }
}

#[cfg(test)]
mod tests {
    use rho_span::source_map::SourceLocation;

    use super::*;

    fn lex_str(src: &str) -> (Vec<Token>, ParseSess) {
        let session = ParseSess::new();
        let tokens = {
            let mut source_map = session.source_map.borrow_mut();
            Lexer::new(
                &session,
                source_map.add_file(src.to_owned(), SourceLocation::Virtual("<test>".to_owned())),
            )
            .collect()
        };
        (tokens, session)
    }

    fn assert_clean(session: ParseSess) {
        let diagnostics = session.diagnostics.borrow();
        if diagnostics.max_level.is_some() {
            panic!("unexpected errors in {diagnostics:?}");
        }
    }

    #[test]
    fn expression_operator_symbols() {
        use TokenKind::*;

        let (tokens, session) = lex_str(
            "= < <= == != >= > && || ! ~ + - * / % ^ & | << >> += -= *= /= %= ^= &= |= <<= >>=",
        );
        assert_clean(session);
        let expected = [
            Eq, Lt, Le, EqEq, Ne, Ge, Gt, AndAnd, OrOr, Bang, Tilde, Plus, Minus, Star, Slash,
            Percent, Caret, And, Or, Shl, Shr, PlusEq, MinusEq, StarEq, SlashEq, PercentEq,
            CaretEq, AndEq, OrEq, ShlEq, ShrEq, Eof,
        ];
        assert_eq!(tokens.len(), expected.len(), "token count");
        for (kind, expected) in tokens.iter().map(|t| t.kind).zip(expected) {
            assert_eq!(kind, expected);
        }
    }

    #[test]
    fn structural_symbols() {
        use TokenKind::*;

        let (tokens, session) = lex_str("@ . .. ... ..= , ; : :: -> <- => # $ ? ( ) { } [ ]");
        assert_clean(session);
        let expected = [
            At,
            Dot,
            DotDot,
            DotDotDot,
            DotDotEq,
            Comma,
            Semi,
            Colon,
            PathSep,
            RArrow,
            LArrow,
            FatArrow,
            Pound,
            Dollar,
            Question,
            OpenParen,
            CloseParen,
            OpenBrace,
            CloseBrace,
            OpenBracket,
            CloseBracket,
            Eof,
        ];
        assert_eq!(tokens.len(), expected.len(), "token count");
        for (kind, expected) in tokens.iter().map(|t| t.kind).zip(expected) {
            assert_eq!(kind, expected);
        }
    }
}
