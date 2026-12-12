// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use std::{num::TryFromIntError, str::Chars};

use memchr::memchr;
use nonmax::NonMaxU8;
use rho_cursor::Cursor;
use unicode_ident::{is_xid_continue, is_xid_start};

// Derived from `rustc_lexer::TokenKind`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// One or more characters not expected by the lexer
    Unknown,

    /// `;`
    Semi,
    /// `,`
    Comma,
    /// `.`
    Dot,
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
    /// `@`
    At,
    /// `#`
    Pound,
    /// `~`
    Tilde,
    /// `?`
    Question,
    /// `:`
    Colon,
    /// `$`
    Dollar,
    /// `=`
    Eq,
    /// `!`
    Bang,
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `-`
    Minus,
    /// `&`
    And,
    /// `|`
    Or,
    /// `+`
    Plus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `^`
    Caret,
    /// `%`
    Percent,

    Ident,
    RawIdent,
    Literal {
        kind: LiteralKind,
        /// Relative to token start
        suffix_start: u32,
    },
    Lifetime {
        /// False for lifetimes that start with a char satisfying `is_id_continue` but not
        /// `is_id_start`.
        valid_start: bool,
    },

    Whitespace,
    LineComment {
        doc_style: Option<DocStyle>,
    },
    BlockComment {
        doc_style: Option<DocStyle>,
        terminated: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocStyle {
    Outer,
    Inner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NHashes {
    Count(NonMaxU8),
    Overflow,
}

impl NHashes {
    pub const MAX: u8 = u8::MAX - 1;

    pub fn new(value: u8) -> Self {
        NonMaxU8::new(value).map_or(Self::Overflow, Self::Count)
    }

    pub const fn count(self) -> Option<u8> {
        match self {
            Self::Count(c) => Some(c.get()),
            Self::Overflow => None,
        }
    }
}

impl<T: TryInto<u8, Error = TryFromIntError>> From<T> for NHashes {
    fn from(value: T) -> Self {
        value
            .try_into()
            .ok()
            .and_then(NonMaxU8::new)
            .map_or(Self::Overflow, Self::Count)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteralKind {
    Int { base: Base },
    Float { base: Base },
    Char { terminated: bool },
    Byte { terminated: bool },
    Str { terminated: bool },
    ByteStr { terminated: bool },
    CStr { terminated: bool },
    RawStr { n_hashes: NHashes, terminated: bool },
    RawByteStr { n_hashes: NHashes, terminated: bool },
    RawCStr { n_hashes: NHashes, terminated: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Binary,
    Octal,
    Decimal,
    Hexadecimal,
}

impl Base {
    pub fn prefix_len(self) -> u32 {
        match self {
            Self::Decimal => 0,
            // `0b`, `0o`, `0x`
            _ => 2,
        }
    }

    pub fn is_valid_digit(self, c: char) -> bool {
        match self {
            Base::Binary => matches!(c, '0' | '1'),
            Base::Octal => matches!(c, '0'..='7'),
            Base::Decimal => c.is_ascii_digit(),
            Base::Hexadecimal => c.is_ascii_hexdigit(),
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Base::Binary => "binary",
            Base::Octal => "octal",
            Base::Decimal => "decimal",
            Base::Hexadecimal => "hexadecimal",
        }
    }
}

fn is_id_start(c: char) -> bool {
    c == '_' || is_xid_start(c)
}

fn is_id_continue(c: char) -> bool {
    is_xid_continue(c)
}

fn is_known(c: char) -> bool {
    c.is_whitespace()
        || c.is_ascii_digit()
        || is_id_start(c)
        || matches!(
            c,
            '=' | '<'
                | '>'
                | '!'
                | '~'
                | '+'
                | '-'
                | '*'
                | '/'
                | '%'
                | '^'
                | '&'
                | '|'
                | '@'
                | '.'
                | ','
                | ';'
                | '#'
                | '$'
                | '?'
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | '"'
                | '\''
        )
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub len: u32,
}

impl Token {
    pub fn new(kind: TokenKind, len: u32) -> Self {
        Self { kind, len }
    }
}

struct OuterRawStr {
    n_hashes: NHashes,
    terminated: bool,
    suffix_start: u32,
}

pub struct Lexer<'a> {
    cursor: Cursor<Chars<'a>>,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Self {
            cursor: Cursor::new(src.chars()),
        }
    }

    fn suffix(&mut self, terminated: bool, start: u32) -> u32 {
        let suffix_start = self.cursor.position() as u32 - start;
        if terminated && self.cursor.eat_if(is_id_start) {
            self.cursor.eat_while(is_id_continue);
        }
        suffix_start
    }

    fn base_literal(
        &mut self,
        base: Base,
        start: u32,
        is_digit: impl Fn(&char) -> bool,
    ) -> TokenKind {
        let is_start = |c| is_digit(&c);
        let is_continue = |c| is_digit(&c) || c == '_';
        let mut is_float = false;

        self.cursor.eat_while(is_continue);

        let mut chars = self.cursor.get_ref().clone();
        if chars.next() == Some('.') && chars.next().is_some_and(is_start) {
            is_float = true;
            *self.cursor.get_mut() = chars;
            self.cursor.eat_while(is_continue);
        }

        chars = self.cursor.get_ref().clone();
        if chars.next() == Some('e')
            && let Some(c) = chars.next()
            && (is_start(c) || matches!(c, '+' | '-') && chars.next().is_some_and(is_start))
        {
            is_float = true;
            *self.cursor.get_mut() = chars;
            self.cursor.eat_while(is_continue);
        }

        TokenKind::Literal {
            kind: if is_float {
                LiteralKind::Float { base }
            } else {
                LiteralKind::Int { base }
            },
            suffix_start: self.suffix(true, start),
        }
    }

    fn number_literal(&mut self, first: char, start: u32) -> TokenKind {
        if first == '0' {
            match self.cursor.peek() {
                Some('b') => {
                    self.cursor.bump();
                    return self.base_literal(Base::Binary, start, char::is_ascii_digit);
                }
                Some('o') => {
                    self.cursor.bump();
                    return self.base_literal(Base::Octal, start, char::is_ascii_digit);
                }
                Some('x') => {
                    self.cursor.bump();
                    return self.base_literal(Base::Hexadecimal, start, char::is_ascii_hexdigit);
                }
                _ => {}
            }
        }

        self.base_literal(Base::Decimal, start, char::is_ascii_digit)
    }

    fn str(&mut self, start: u32) -> (bool, u32) {
        let terminated = loop {
            match self.cursor.bump() {
                Some('\\') => {
                    self.cursor.bump();
                }
                Some('"') => break true,
                None => break false,
                _ => {}
            };
        };
        (terminated, self.suffix(terminated, start))
    }

    fn raw_str(&mut self, n_hashes: u32, start: u32) -> (bool, u32) {
        let terminated = 'outer: loop {
            match self.cursor.bump() {
                Some('"') => {
                    if n_hashes == 0 {
                        break true;
                    }
                    let mut hashes = 0;
                    while self.cursor.eat('#') {
                        hashes += 1;
                        if hashes >= n_hashes {
                            break 'outer true;
                        }
                    }
                }
                None => break false,
                _ => {}
            };
        };
        (terminated, self.suffix(terminated, start))
    }

    fn outer_raw_str(&mut self, mut n_hashes: u32, start: u32) -> Option<OuterRawStr> {
        let mut chars = self.cursor.get_ref().clone();
        let mut c;
        loop {
            c = chars.next();
            if c != Some('#') {
                break;
            }
            n_hashes += 1;
        }
        if c == Some('"') {
            *self.cursor.get_mut() = chars;
            let (terminated, suffix_start) = self.raw_str(n_hashes, start);
            Some(OuterRawStr {
                n_hashes: NHashes::from(n_hashes),
                terminated,
                suffix_start,
            })
        } else {
            None
        }
    }

    fn char(&mut self, start: u32) -> (bool, u32) {
        let terminated = loop {
            match self.cursor.peek() {
                Some('\\') => {
                    self.cursor.bump();
                }
                Some('\'') => {
                    self.cursor.bump();
                    break true;
                }
                Some('\n') | None => break false,
                _ => {}
            }
            self.cursor.bump();
        };
        (terminated, self.suffix(terminated, start))
    }

    fn next_kind(&mut self, first: char, start: u32) -> TokenKind {
        match first {
            c if c.is_whitespace() => {
                self.cursor.eat_while(char::is_whitespace);
                TokenKind::Whitespace
            }
            c if is_id_start(c) => {
                if c == 'b' {
                    match self.cursor.peek() {
                        Some('"') => {
                            self.cursor.bump();
                            let (terminated, suffix_start) = self.str(start);
                            return TokenKind::Literal {
                                kind: LiteralKind::ByteStr { terminated },
                                suffix_start,
                            };
                        }
                        Some('\'') => {
                            self.cursor.bump();
                            let (terminated, suffix_start) = self.char(start);
                            return TokenKind::Literal {
                                kind: LiteralKind::Byte { terminated },
                                suffix_start,
                            };
                        }
                        Some('r') => {
                            self.cursor.bump();
                            if let Some(OuterRawStr {
                                n_hashes,
                                terminated,
                                suffix_start,
                            }) = self.outer_raw_str(0, start)
                            {
                                return TokenKind::Literal {
                                    kind: LiteralKind::RawByteStr {
                                        n_hashes,
                                        terminated,
                                    },
                                    suffix_start,
                                };
                            }
                        }
                        _ => {}
                    }
                }
                if c == 'c' {
                    match self.cursor.peek() {
                        Some('"') => {
                            self.cursor.bump();
                            let (terminated, suffix_start) = self.str(start);
                            return TokenKind::Literal {
                                kind: LiteralKind::CStr { terminated },
                                suffix_start,
                            };
                        }
                        Some('r') => {
                            self.cursor.bump();
                            if let Some(OuterRawStr {
                                n_hashes,
                                terminated,
                                suffix_start,
                            }) = self.outer_raw_str(0, start)
                            {
                                return TokenKind::Literal {
                                    kind: LiteralKind::RawCStr {
                                        n_hashes,
                                        terminated,
                                    },
                                    suffix_start,
                                };
                            }
                        }
                        _ => {}
                    }
                }
                if c == 'r' {
                    match self.cursor.peek() {
                        Some('"') => {
                            self.cursor.bump();
                            let (terminated, suffix_start) = self.raw_str(0, start);
                            return TokenKind::Literal {
                                kind: LiteralKind::RawStr {
                                    n_hashes: NHashes::new(0),
                                    terminated,
                                },
                                suffix_start,
                            };
                        }
                        Some('#') => {
                            self.cursor.bump();
                            if self.cursor.eat_if(is_id_start) {
                                self.cursor.eat_while(is_id_continue);
                            } else if let Some(OuterRawStr {
                                n_hashes,
                                terminated,
                                suffix_start,
                            }) = self.outer_raw_str(1, start)
                            {
                                return TokenKind::Literal {
                                    kind: LiteralKind::RawStr {
                                        n_hashes,
                                        terminated,
                                    },
                                    suffix_start,
                                };
                            }
                            return TokenKind::RawIdent;
                        }
                        _ => {}
                    }
                }
                self.cursor.eat_while(is_id_continue);
                TokenKind::Ident
            }
            c if c.is_ascii_digit() => self.number_literal(c, start),
            '=' => TokenKind::Eq,
            '<' => TokenKind::Lt,
            '>' => TokenKind::Gt,
            '!' => TokenKind::Bang,
            '~' => TokenKind::Tilde,
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => match self.cursor.peek() {
                Some('/') => {
                    self.cursor.bump();

                    let mut chars = self.cursor.get_ref().clone();
                    let doc_style = match chars.next() {
                        Some('!') => Some(DocStyle::Inner),
                        Some('/') if chars.next() != Some('/') => Some(DocStyle::Outer),
                        _ => None,
                    };

                    let rest = self.cursor.get_ref().as_str();
                    let next = if let Some(idx) = memchr(b'\n', rest.as_bytes()) {
                        &rest[idx..]
                    } else {
                        ""
                    };
                    *self.cursor.get_mut() = next.chars();
                    TokenKind::LineComment { doc_style }
                }
                Some('*') => {
                    self.cursor.bump();

                    let mut chars = self.cursor.get_ref().clone();
                    let doc_style = match chars.next() {
                        Some('!') => Some(DocStyle::Inner),
                        Some('*') if !matches!(chars.next(), Some('*' | '/')) => {
                            Some(DocStyle::Outer)
                        }
                        _ => None,
                    };

                    let mut depth = 1u32;
                    while let Some(c) = self.cursor.bump() {
                        match c {
                            '/' if self.cursor.eat('*') => {
                                depth += 1;
                            }
                            '*' if self.cursor.eat('/') => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    TokenKind::BlockComment {
                        doc_style,
                        terminated: depth == 0,
                    }
                }
                _ => TokenKind::Slash,
            },
            '%' => TokenKind::Percent,
            '^' => TokenKind::Caret,
            '&' => TokenKind::And,
            '|' => TokenKind::Or,
            '@' => TokenKind::At,
            '.' => TokenKind::Dot,
            ',' => TokenKind::Comma,
            ';' => TokenKind::Semi,
            ':' => TokenKind::Colon,
            '#' => TokenKind::Pound,
            '$' => TokenKind::Dollar,
            '?' => TokenKind::Question,
            '(' => TokenKind::OpenParen,
            ')' => TokenKind::CloseParen,
            '{' => TokenKind::OpenBrace,
            '}' => TokenKind::CloseBrace,
            '[' => TokenKind::OpenBracket,
            ']' => TokenKind::CloseBracket,
            '"' => {
                let (terminated, suffix_start) = self.str(start);
                TokenKind::Literal {
                    kind: LiteralKind::Str { terminated },
                    suffix_start,
                }
            }
            '\'' => {
                if let Some(c) = self.cursor.peek()
                    && is_id_continue(c)
                {
                    let valid_start = is_id_start(c);
                    self.cursor.eat_while(is_id_continue);
                    if self.cursor.eat('\'') {
                        return TokenKind::Literal {
                            kind: LiteralKind::Char { terminated: true },
                            suffix_start: self.suffix(true, start),
                        };
                    }
                    return TokenKind::Lifetime { valid_start };
                }
                let (terminated, suffix_start) = self.char(start);
                TokenKind::Literal {
                    kind: LiteralKind::Char { terminated },
                    suffix_start,
                }
            }
            _ => {
                self.cursor.eat_while(|c| !is_known(c));
                TokenKind::Unknown
            }
        }
    }
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        let start = self.cursor.position() as u32;
        let first = self.cursor.bump()?;
        Some(Token::new(
            self.next_kind(first, start),
            self.cursor.position() as u32 - start,
        ))
    }
}
