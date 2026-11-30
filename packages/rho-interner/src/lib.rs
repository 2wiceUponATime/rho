use indexmap::IndexSet;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbol(pub u32);

#[derive(Default)]
pub struct Interner {
    set: IndexSet<Box<str>>,
}

impl Interner {
    #[inline]
    pub fn new() -> Self {
        Self::default()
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
}
