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
}

impl<T: Stream + Clone> Cursor<T> {
    #[inline]
    pub fn eat<I>(&mut self, item: I) -> bool
    where
        T::Item: PartialEq<I>,
    {
        let mut next = self.stream.clone();
        if next.next_item().is_some_and(|it| it == item) {
            self.stream = next;
            true
        } else {
            false
        }
    }

    #[inline]
    pub fn eat_if(&mut self, f: impl FnOnce(T::Item) -> bool) -> bool {
        let mut next = self.stream.clone();
        if next.next_item().is_some_and(f) {
            self.stream = next;
            true
        } else {
            false
        }
    }

    /// Consumes items until `f(item)` returns false. Returns the number of items consumed.
    #[inline]
    pub fn eat_while(&mut self, f: impl Fn(T::Item) -> bool) -> usize {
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

    /// Get the next item in the stream.
    #[inline]
    pub fn peek(&self) -> Option<T::Item> {
        self.stream.clone().next_item()
    }

    /// Get the nth item in the remaining stream.
    #[inline]
    pub fn peek_nth(&self, n: usize) -> Option<T::Item> {
        let mut iter = self.stream.clone();
        for _ in 0..n {
            iter.next_item();
        }
        iter.next_item()
    }
}
