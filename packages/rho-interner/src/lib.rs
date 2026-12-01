use indexmap::IndexSet;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

pub mod kw;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbol(pub u32);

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
            return Symbol(i as u32);
        }
        let (i, _) = self.set.insert_full(s.into());
        Symbol(i as u32)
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
        self.set.get_index(s.0 as usize).map(|v| &**v)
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
        assert_eq!(interner.intern("foo"), Symbol(kw::COUNT));
        assert_eq!(interner.intern("bar"), Symbol(kw::COUNT + 1));
    }
}
