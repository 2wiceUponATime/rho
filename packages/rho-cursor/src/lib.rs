use std::str::Chars;

pub trait Stream {
    type Item;

    fn next_item(&mut self) -> Option<Self::Item>;
}

impl<'a, T> Stream for std::slice::Iter<'a, T> {
    type Item = &'a T;

    fn next_item(&mut self) -> Option<Self::Item> {
        self.next()
    }
}

impl<'a> Stream for Chars<'a> {
    type Item = char;

    fn next_item(&mut self) -> Option<Self::Item> {
        self.next()
    }
}

impl<T: Stream> Stream for &mut T {
    type Item = T::Item;

    fn next_item(&mut self) -> Option<Self::Item> {
        (*self).next_item()
    }
}

#[derive(Clone)]
pub struct Cursor<T> {
    stream: T,
}

impl<T> Cursor<T> {
    pub fn new(stream: T) -> Self {
        Self { stream }
    }
}

impl<T: Stream> Cursor<T> {
    #[inline]
    /// Consumes and returns the next item from the stream. Returns [`None`] if the stream is
    /// empty.
    pub fn bump(&mut self) -> Option<T::Item> {
        self.stream.next_item()
    }

    #[inline]
    /// Consumes and returns the next item from the stream. Returns the provided default if the
    /// stream is empty.
    pub fn bump_or(&mut self, default: T::Item) -> T::Item {
        self.stream.next_item().unwrap_or(default)
    }

    /// Consumes and returns the next item from the stream. Computes the return value from a
    /// closure if the stream is empty.
    #[inline]
    pub fn bump_or_else(&mut self, f: impl FnOnce() -> T::Item) -> T::Item {
        self.stream.next_item().unwrap_or_else(f)
    }

    /// Consumes and returns the next item from the stream. Returns [`Default::default()`] if the
    /// stream is empty.
    #[inline]
    pub fn bump_or_default(&mut self) -> T::Item
    where
        T::Item: Default,
    {
        self.stream.next_item().unwrap_or_default()
    }
}
