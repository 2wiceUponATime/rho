use std::range::Range;

use crate::Symbol;

const fn range_from_slice(items: &[Symbol]) -> Range<Symbol> {
    Range {
        start: *items.first().expect("empty symbol range"),
        end: *items.last().unwrap(),
    }
}

#[rust_analyzer::macro_style(braces)]
macro_rules! keywords {
    (
        $($group:ident {
            $($name:ident => $kw:tt),+ $(,)?
        })*
    ) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, derive_more::TryFrom)]
        #[try_from(repr)]
        #[repr(u8)]
        pub enum Keyword {
            $($($name),*),*
        }

        keywords!(@kws 0; $($($name)+)*);

        $(pub const $group: Range<Symbol> = range_from_slice(&[$($name,)+]);)*
        pub const KEYWORDS: &[&'static str] = &[$($(keywords!(@kw $kw),)+)*];
        pub const SYMBOLS: &[Symbol] = &[$($($name,)+)*];
        pub const COUNT: u32 = KEYWORDS.len() as u32;
    };
    (@kw $kw:ident) => {
        stringify!($kw)
    };
    (@kw _) => {
        "_"
    };
    (@kws $i:expr;) => {};
    (@kws $i:expr; $name:ident $($rest:ident)*) => {
        #[allow(non_upper_case_globals)]
        pub const $name: Symbol = Symbol::new($i);
        keywords!(@kws $i + 1; $($rest)*);
    };
}

// Based on https://doc.rust-lang.org/book/appendix-01-keywords.html
keywords! {
    STRICT {
        Underscore => _,
        As => as,
        Async => async,
        Await => await,
        Break => break,
        Const => const,
        Continue => continue,
        // TODO: equivalent of Rust's `crate`
        Dyn => dyn,
        Else => else,
        Enum => enum,
        Extern => extern,
        False => false,
        Fn => fn,
        For => for,
        If => if,
        Impl => impl,
        In => in,
        Let => let,
        Loop => loop,
        Match => match,
        Mod => mod,
        Move => move,
        Mut => mut,
        Pub => pub,
        Ref => ref,
        Return => return,
        SelfLower => self,
        SelfUpper => Self,
        Static => static,
        Struct => struct,
        Super => super,
        Trait => trait,
        True => true,
        Type => type,
        Unsafe => unsafe,
        Use => use,
        Where => where,
        While => while,
    }
    WEAK {
        // TODO: decide if we should follow Rust's `macro_rules!` design
        MacroRules => macro_rules,
        Raw => raw,
        Safe => safe,
        Union => union,
    }
}

#[rust_analyzer::macro_style(braces)]
macro_rules! impl_kw {
    ($(
        $(#[$m:meta])*
        $vis:vis $($sig:ident)+ ($($args:tt)*) $(-> $ret:ty)? {
            $($body:tt)*
        }
    )*) => {
        impl Symbol {
            $(
                $(#[$m])*
                $vis $($sig)+ ($($args)*) $(-> $ret)? {
                    use self as kw;
                    $($body)*
                }
            )*
        }

        impl Keyword {
            $(
                $(#[$m])*
                $vis $($sig)+ ($($args)*) $(-> $ret)? {
                    use Keyword as kw;
                    $($body)*
                }
            )*
        }
    };
}

impl_kw! {
    /// Returns true for a keyword that can begin an item.
    #[inline]
    pub const fn is_item_introducer(self) -> bool {
        self.is_qualifier()
            || matches!(
                self,
                kw::Enum
                    | kw::Fn
                    | kw::Impl
                    | kw::Mod
                    | kw::Static
                    | kw::Struct
                    | kw::Trait
                    | kw::Type
                    | kw::Use
            )
    }

    /// Returns true for `async`, `const`, `extern`, `pub`, and `unsafe`.
    #[inline]
    pub const fn is_qualifier(self) -> bool {
        matches!(
            self,
            kw::Async | kw::Const | kw::Extern | kw::Pub | kw::Unsafe
        )
    }
}
