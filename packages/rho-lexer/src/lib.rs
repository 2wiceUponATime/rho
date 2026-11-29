// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use std::str::Chars;

use rho_cursor::Cursor;
use rho_session::parse::{Diagnostic, DiagnosticKind, ParseSess};
use rho_span::{BytePos, Span, source_map::SourceFile};
use unicode_ident::{is_xid_continue, is_xid_start};

// Based on `rustc_ast::token::TokenKind`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// `'`
    SingleQuote,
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
    StringLiteral,
    /// Number literal without a decimal point
    IntLiteral,
    /// Number literal with a decimal point
    FloatLiteral,

    /// Identifier token
    Ident,

    /// End of file
    Eof,
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub const EOF_CHAR: char = '\0';

fn is_id_start(c: char) -> bool {
    c == '_' || is_xid_start(c)
}

fn is_id_continue(c: char) -> bool {
    is_xid_continue(c)
}

/// Returns true if `c` is a valid token start.
fn is_known_start(c: char) -> bool {
    is_id_start(c) || c.is_ascii_digit() || matches!(c, '=' | '<')
}

pub struct Lexer<'a> {
    session: &'a ParseSess,
    file: &'a SourceFile,
    cursor: Cursor<Chars<'a>>,
}

impl<'a> Lexer<'a> {
    pub fn new(session: &'a ParseSess, file: &'a SourceFile) -> Self {
        Self {
            session,
            file,
            cursor: Cursor::new(file.src.chars()),
        }
    }

    fn first(&self) -> char {
        self.cursor.get_ref().clone().next().unwrap_or(EOF_CHAR)
    }

    fn second(&self) -> char {
        let mut c = self.cursor.get_ref().clone();
        c.next();
        c.next().unwrap_or(EOF_CHAR)
    }

    fn position(&self) -> BytePos {
        self.file.start + self.cursor.position() as u32
    }

    fn number_literal(&mut self, _first: char) -> TokenKind {
        // TODO: non-decimal literals
        self.cursor.eat_while(|c| c.is_ascii_digit());
        if self.cursor.eat('.') {
            self.cursor.eat_while(|c| c.is_ascii_digit());
            TokenKind::FloatLiteral
        } else {
            TokenKind::IntLiteral
        }
    }

    fn next_kind(&mut self) -> Option<TokenKind> {
        let Some(first) = self.cursor.bump() else {
            return Some(TokenKind::Eof);
        };
        if is_id_start(first) {
            self.cursor.eat_while(is_id_continue);
            return Some(TokenKind::Ident);
        }
        if first.is_ascii_digit() {
            return Some(self.number_literal(first));
        }
        Some(match first {
            // TODO: remaining tokens
            '=' => TokenKind::Eq,
            '<' => TokenKind::Lt,
            _ => {
                let start = self.position() - first.len_utf8() as u32;
                self.cursor.eat_while(|c| !is_known_start(c));
                self.session.diagnostic(Diagnostic::error(
                    DiagnosticKind::UnexpectedCharacters,
                    Span::new(start, self.position()),
                ));
                return None;
            }
        })
    }

    pub fn next(&mut self) -> Token {
        loop {
            // TODO: comments
            self.cursor.eat_while(char::is_whitespace);

            let start = self.position();
            if let Some(kind) = self.next_kind() {
                return Token {
                    kind,
                    span: Span::new(start, self.position()),
                };
            }
        }
    }
}
