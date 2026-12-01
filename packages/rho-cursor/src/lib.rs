use std::str::Chars;

pub trait Stream {
    type Item;

    fn next_item(&mut self) -> Option<Self::Item>;
    fn remaining(&self) -> usize;
}

impl<'a, T> Stream for std::slice::Iter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next_item(&mut self) -> Option<Self::Item> {
        self.next()
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.as_slice().len()
    }
}

impl<'a> Stream for Chars<'a> {
    type Item = char;

    #[inline]
    fn next_item(&mut self) -> Option<Self::Item> {
        self.next()
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.as_str().len()
    }
}

impl<T: Stream> Stream for &mut T {
    type Item = T::Item;

    #[inline]
    fn next_item(&mut self) -> Option<Self::Item> {
        (**self).next_item()
    }

    #[inline]
    fn remaining(&self) -> usize {
        (**self).remaining()
    }
}

#[derive(Clone)]
pub struct Cursor<T> {
    stream: T,
    total: usize,
}

impl<T> Cursor<T> {
    pub fn into_inner(self) -> T {
        self.stream
    }

    pub fn get_ref(&self) -> &T {
        &self.stream
    }

    pub fn get_mut(&mut self) -> &mut T {
        &mut self.stream
    }
}

impl<T: Stream> Cursor<T> {
    #[inline]
    pub fn new(stream: T) -> Self {
        let total = stream.remaining();
        Self { stream, total }
    }

    #[inline]
    /// Returns the position of the cursor within the stream in the units used by
    /// [`T::remaining`](Stream::remaining).
    pub fn position(&self) -> usize {
        self.total - self.stream.remaining()
    }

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

    #[inline]
    pub fn eat(&mut self, item: T::Item) -> bool
    where
        T: Clone,
        T::Item: PartialEq,
    {
        let mut next = self.stream.clone();
        if next.next_item() == Some(item) {
            self.stream = next;
            true
        } else {
            false
        }
    }

    #[inline]
    pub fn eat_if(&mut self, f: impl FnOnce(&T::Item) -> bool) -> Option<T::Item>
    where
        T: Clone,
    {
        let mut next = self.stream.clone();
        let item = next.next_item()?;
        if f(&item) {
            self.stream = next;
            Some(item)
        } else {
            None
        }
    }

    /// Consumes items until `f(item)` returns false. Returns the number of items consumed.
    #[inline]
    pub fn eat_while(&mut self, f: impl Fn(T::Item) -> bool) -> usize
    where
        T: Clone,
    {
        let mut count = 0;
        loop {
            let mut next = self.stream.clone();
            if let Some(item) = next.next_item()
                && f(item)
            {
                count += 1;
                self.stream = next;
            } else {
                break count;
            }
        }
    }
}
