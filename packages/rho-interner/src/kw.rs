use derive_more::{BitAnd, BitOr, BitXor};

use crate::Symbol;

pub type KwBits = u64;

const _: () = {
    assert!(
        KwBits::BITS >= COUNT,
        "KwBits is too small to store all keywords"
    );
    assert!(
        KwBits::BITS < COUNT * 2 || KwBits::BITS == 8,
        "KwBits could be a narrower integer"
    );
};

#[derive(Default, Clone, Copy, BitAnd, BitOr, BitXor)]
pub struct KwSet(pub KwBits);

impl KwSet {
    pub const fn new() -> Self {
        Self(0)
    }

    pub const fn add(&mut self, sym: Symbol) {
        if sym.0 < COUNT {
            self.0 |= 1 << sym.0;
        }
    }

    pub const fn with(mut self, sym: Symbol) -> Self {
        self.add(sym);
        self
    }

    pub const fn from_symbols(syms: &[Symbol]) -> Self {
        let mut result = Self::new();
        let mut i = 0;
        while i < syms.len() {
            result.add(syms[i]);
            i += 1;
        }
        result
    }
}

#[rust_analyzer::macro_style(braces)]
macro_rules! keywords {
    (
        $($group:ident {
            $($name:ident => $kw:tt),+ $(,)?
        })*
    ) => {
        keywords!(@kws 0; $($($name)+)*);
        $(pub const $group: KwSet = KwSet::from_symbols(&[$($name,)+]);)*
        pub const KEYWORDS: &[&'static str] = &[$($(keywords!(@kw $kw),)+)*];
        pub const SYMBOLS: &[$crate::Symbol] = &[$($($name,)+)*];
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
        pub const $name: $crate::Symbol = $crate::Symbol($i);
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
