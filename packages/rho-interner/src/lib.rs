use std::fmt;

use indexmap::IndexSet;
use nonmax::NonMaxU32;
use rho_debug::{DebugWith, Has};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

pub mod kw;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Symbol(NonMaxU32);

impl Symbol {
    #[inline]
    pub const fn new(index: u32) -> Self {
        Self(NonMaxU32::new(index).expect("symbol index overflow"))
    }

    #[inline]
    pub const fn index(self) -> u32 {
        self.0.get()
    }

    /// Returns true if this symbol is a keyword that can begin an item.
    #[inline]
    pub const fn is_item_introducer(self) -> bool {
        matches!(
            self,
            kw::Async
                | kw::Const
                | kw::Enum
                | kw::Extern
                | kw::Fn
                | kw::Impl
                | kw::Mod
                | kw::Pub
                | kw::Static
                | kw::Struct
                | kw::Trait
                | kw::Type
                | kw::Unsafe
                | kw::Use
        )
    }

    pub const fn is_statement_introducer(self) -> bool {
        matches!(
            self,
            kw::Enum
                | kw::Fn
                | kw::Impl
                | kw::Let
                | kw::Mod
                | kw::Pub
                | kw::Return
                | kw::Static
                | kw::Struct
                | kw::Trait
                | kw::Type
                | kw::Unsafe
                | kw::Use
        )
    }
}

impl<T: Has<Interner> + ?Sized> DebugWith<T> for Symbol {
    fn fmt(&self, ctx: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut tuple = f.debug_tuple("Symbol");
        match ctx.get().get(*self) {
            Some(value) => tuple.field(&value),
            None => tuple.field(&self.index()),
        };
        tuple.finish()
    }
}

pub struct Interner {
    set: IndexSet<Box<str>>,
}

impl Interner {
    #[inline]
    pub fn new() -> Self {
        let mut result = Self {
            set: IndexSet::new(),
        };
        for kw in kw::KEYWORDS {
            result.intern(kw);
        }
        result
    }

    #[inline]
    pub fn intern(&mut self, s: &str) -> Symbol {
        if let Some(i) = self.set.get_index_of(s) {
            return Symbol::new(i as u32);
        }
        let (i, _) = self.set.insert_full(s.into());
        Symbol::new(i as u32)
    }

    #[inline]
    pub fn intern_nfc(&mut self, s: &str) -> Symbol {
        if s.is_ascii() || is_nfc_quick(s.chars()) == IsNormalized::Yes {
            self.intern(s)
        } else {
            self.intern(&s.nfc().collect::<String>())
        }
    }

    #[inline]
    pub fn get(&self, s: Symbol) -> Option<&str> {
        self.set.get_index(s.index() as usize).map(|v| &**v)
    }
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_are_preinterned() {
        let mut interner = Interner::new();
        for (&sym, &kw) in kw::SYMBOLS.iter().zip(kw::KEYWORDS) {
            assert_eq!(interner.get(sym), Some(kw));
            assert_eq!(interner.intern(kw), sym);
        }
    }

    #[test]
    fn new_symbols_start_after_last_keyword() {
        let mut interner = Interner::new();
        assert_eq!(interner.intern("foo").index(), kw::COUNT);
        assert_eq!(interner.intern("bar").index(), kw::COUNT + 1);
    }
}
