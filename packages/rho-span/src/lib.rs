// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use std::{
    fmt,
    ops::{Add, AddAssign, Sub, SubAssign},
};

use rho_debug::{DebugWith, Has};
use unicode_segmentation::UnicodeSegmentation;

use crate::source_map::SourceMap;

pub mod source_map;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

impl<T: Has<SourceMap> + ?Sized> DebugWith<T> for BytePos {
    fn fmt(&self, ctx: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(file) = ctx.get().try_get_file(*self) else {
            return f.debug_tuple("BytePos").field(&self.0).finish();
        };
        let relative = file.to_relative(*self);
        let row = file.row(relative);
        let row_start = file.row_start(row);
        let offset = relative - row_start;
        let line = file.str_from_to(row_start, file.row_end(row));
        let col = line
            .grapheme_indices(true)
            .position(|(i, _)| i as u32 >= offset)
            .unwrap_or(line.len());
        write!(f, "{}:{}:{}", file.location.display(), row + 1, col + 1)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub lo: BytePos,
    pub hi: BytePos,
}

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

impl<Ctx: ?Sized> DebugWith<Ctx> for Span
where
    BytePos: DebugWith<Ctx>,
{
    fn fmt(&self, ctx: &Ctx, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}..{:?}", self.lo.debug(ctx), self.hi.debug(ctx))
    }
}
