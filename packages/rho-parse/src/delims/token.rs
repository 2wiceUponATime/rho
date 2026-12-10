use nonmax::NonMaxU32;
use rho_ast::token::Delimiter;
use rho_debug::ignore_ctx;
use rho_interner::kw::Keyword;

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
pub enum BracketTokenKind {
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

    /// Non-keyword identifiers, literals, and labels. Two leaf nodes cannot be adjacent.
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

impl BracketTokenKind {
    pub const fn open_delim(self) -> Option<Delimiter> {
        match self {
            Self::OpenParen => Some(Delimiter::Parenthesis),
            Self::OpenBracket => Some(Delimiter::Bracket),
            Self::OpenBrace => Some(Delimiter::Brace),
            _ => None,
        }
    }

    pub const fn close_delim(self) -> Option<Delimiter> {
        match self {
            Self::CloseParen => Some(Delimiter::Parenthesis),
            Self::CloseBracket => Some(Delimiter::Bracket),
            Self::CloseBrace => Some(Delimiter::Brace),
            _ => None,
        }
    }

    pub const fn matches_closer(self, closer: Self) -> bool {
        matches!(
            (self, closer),
            (Self::OpenParen, Self::CloseParen)
                | (Self::OpenBracket, Self::CloseBracket)
                | (Self::OpenBrace, Self::CloseBrace)
        )
    }

    pub const fn is_open_delim(self) -> bool {
        self.open_delim().is_some()
    }

    pub const fn is_close_delim(self) -> bool {
        self.close_delim().is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelimOwner {
    /// The block's contents should be statements - `fn`, `if`, `impl`, `loop`, etc.
    Statements,
    Match,
    /// Struct/enum definitions and struct literals
    StructOrEnum,
    /// Can be set on non-brace delimiters like `vec![]`
    Macro,
}

#[derive(Clone, Copy, Debug)]
pub struct RepairInfo {
    pub kind: BracketTokenKind,
    pub owner: Option<DelimOwner>,
}
