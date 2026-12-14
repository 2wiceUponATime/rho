// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

// Derived from `rustc_ast::token`

use rho_data_structures::Constructor;
use rho_debug::DebugWith;
use rho_interner::Symbol;
use rho_span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum IdentKind {
    Normal,
    Raw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum CommentKind {
    Line,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum AttrStyle {
    /// #[meta]
    Outer,
    /// #![meta]
    Inner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum TokenKind {
    /* Expression-operator symbols. */
    /// `=`
    Eq,
    /// `<`
    Lt,
    /// `>`
    Gt,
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

    /* Structural symbols */
    /// `@`
    At,
    /// `.`
    Dot,
    /// `,`
    Comma,
    /// `;`
    Semi,
    /// `:`
    Colon,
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

    /// Literal token
    Literal(Lit),

    /// Identifier token (`foo`, `r#foo`, `fn`)
    Ident(Symbol, IdentKind),

    /// Lifetime or label token (`'a`)
    Lifetime(Symbol, IdentKind),

    /// A doc comment token.
    /// `Symbol` is the doc comment's data excluding its "quotes" (`///`, `/**`, etc)
    /// similarly to symbols in string literal tokens.
    DocComment(CommentKind, AttrStyle, Symbol),
}

impl TokenKind {
    pub const fn open_delim(&self) -> Option<Delimiter> {
        match self {
            Self::OpenParen => Some(Delimiter::Parenthesis),
            Self::OpenBrace => Some(Delimiter::Brace),
            Self::OpenBracket => Some(Delimiter::Bracket),
            _ => None,
        }
    }

    pub const fn close_delim(&self) -> Option<Delimiter> {
        match self {
            Self::CloseParen => Some(Delimiter::Parenthesis),
            Self::CloseBrace => Some(Delimiter::Brace),
            Self::CloseBracket => Some(Delimiter::Bracket),
            _ => None,
        }
    }

    pub fn is_normal_ident_and(self, f: impl Fn(Symbol) -> bool) -> bool {
        matches!(self, Self::Ident(sym, IdentKind::Normal) if f(sym))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Delimiter {
    /// `( ... )`
    Parenthesis,
    /// `{ ... }`
    Brace,
    /// `[ ... ]`
    Bracket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum LitKind {
    Byte,
    Char,
    Integer,
    Float,
    Str,
    StrRaw(u8),
    ByteStr,
    ByteStrRaw(u8),
    CStr,
    CStrRaw(u8),
}

impl LitKind {
    pub fn describe(self) -> &'static str {
        match self {
            LitKind::Byte => "byte",
            LitKind::Char => "character",
            LitKind::Integer => "integer",
            LitKind::Float => "float",
            LitKind::Str => "string",
            LitKind::StrRaw(_) => "raw string",
            LitKind::ByteStr => "byte string",
            LitKind::ByteStrRaw(_) => "raw byte string",
            LitKind::CStr => "C string",
            LitKind::CStrRaw(_) => "raw C string",
        }
    }
}

/// A literal token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub struct Lit {
    pub kind: LitKind,
    pub symbol: Symbol,
    pub suffix: Option<Symbol>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Constructor, DebugWith)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub spacing: Spacing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, DebugWith)]
pub enum Spacing {
    /// There is no whitespace between this token and the previous token.
    Joint,
    /// There is whitespace between this token and the previous token.
    Alone,
}
