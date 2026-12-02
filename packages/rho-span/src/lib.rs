// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use std::{
    fmt,
    ops::{Add, AddAssign, Sub, SubAssign},
};

use rho_debug::ignore_ctx;

pub mod source_map;

pub struct Spanned<T> {
    pub node: T,
    pub span: Span,
}

impl<T> Spanned<T> {
    pub fn new(node: T, span: Span) -> Self {
        Self { node, span }
    }
}

macro_rules! byte_pos {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(pub u32);

        impl Add<u32> for $name {
            type Output = Self;

            #[inline]
            fn add(self, rhs: u32) -> Self {
                Self(self.0 + rhs)
            }
        }

        impl Sub<u32> for $name {
            type Output = Self;

            #[inline]
            fn sub(self, rhs: u32) -> Self {
                Self(self.0 - rhs)
            }
        }

        impl Sub for $name {
            type Output = u32;

            #[inline]
            fn sub(self, rhs: Self) -> Self::Output {
                self.0 - rhs.0
            }
        }

        impl AddAssign<u32> for $name {
            #[inline]
            fn add_assign(&mut self, rhs: u32) {
                self.0 += rhs;
            }
        }

        impl SubAssign<u32> for $name {
            #[inline]
            fn sub_assign(&mut self, rhs: u32) {
                self.0 -= rhs;
            }
        }
    };
}

byte_pos!(BytePos);
byte_pos!(RelativeBytePos);

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub lo: BytePos,
    pub hi: BytePos,
}

ignore_ctx!(Span);

impl Span {
    #[inline]
    pub const fn new(lo: BytePos, hi: BytePos) -> Self {
        Self { lo, hi }
    }

    #[inline]
    pub const fn from_len(lo: BytePos, len: u32) -> Self {
        Self::new(lo, BytePos(lo.0 + len))
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}..{:?}", self.lo, self.hi)
    }
}
