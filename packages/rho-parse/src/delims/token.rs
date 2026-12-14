use nonmax::NonMaxU32;
use rho_ast::token::Delimiter;
use rho_data_structures::Constructor;
use rho_debug::ignore_ctx;
use rho_interner::kw::Keyword;

use crate::delims::cue::CueSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenIndex(NonMaxU32);

ignore_ctx!(TokenIndex);

impl TokenIndex {
    pub const fn new(index: u32) -> Self {
        Self(NonMaxU32::new(index).expect("token count overflow"))
    }

    pub fn from_index(index: usize) -> Self {
        index
            .try_into()
            .map(Self::new)
            .expect("token count overflow")
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }

    pub const fn index(self) -> usize {
        self.0.get() as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairTokenKind {
    /// `(`
    OpenParen,
    /// `)`
    CloseParen,
    /// `[`
    OpenBracket,
    /// `]`
    CloseBracket,
    /// `{`
    OpenBrace,
    /// `}`
    CloseBrace,

    /// `;`
    Semi,
    /// `,`
    Comma,
    /// `.`
    Dot,
    /// `#`
    Pound,

    /// Non-keyword identifiers, literals, and lifetimes. Two leaf nodes cannot be adjacent.
    Leaf,

    /// Only legal inside a `match` block
    FatArrow,
    Keyword(Keyword),

    /// `!` when not part of a macro invocation
    PrefixOp,
    /// `+`, `<<`, `*=`, etc.
    InfixOp,
    /// `-`, `*`, `&`, `&&`, `|`, `||` (`|` and `||` can begin closures)
    PrefixOrInfixOp,
    /// `?`
    PostfixOp,
    /// `::` (`(::std::foo)`), `<` (`(<T as Trait>::f())`), and `..` (`x[..]`) can begin a group's
    /// contents
    GroupStarter,

    /// #[meta]
    OuterMeta,
    /// #![meta]
    InnerMeta,

    /// Any other token
    Other,
}

#[derive(Clone, Copy, Debug, Constructor)]
pub struct RepairToken {
    pub kind: RepairTokenKind,
    pub cues: CueSet,
    /// The index of this token, or the last token within a compound token.
    pub end: TokenIndex,
}

impl RepairTokenKind {
    #[must_use]
    pub const fn open_delim(self) -> Option<Delimiter> {
        match self {
            Self::OpenParen => Some(Delimiter::Parenthesis),
            Self::OpenBracket => Some(Delimiter::Bracket),
            Self::OpenBrace => Some(Delimiter::Brace),
            _ => None,
        }
    }

    #[must_use]
    pub const fn close_delim(self) -> Option<Delimiter> {
        match self {
            Self::CloseParen => Some(Delimiter::Parenthesis),
            Self::CloseBracket => Some(Delimiter::Bracket),
            Self::CloseBrace => Some(Delimiter::Brace),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelimOwner {
    /// The group's contents should be statements - `fn`, `if`, `impl`, `loop`, etc.
    Block,
    Match,
    /// Struct/enum definitions and struct literals
    StructOrEnum,
    /// Can be set on non-brace delimiters like `vec![]`
    Macro,
}
