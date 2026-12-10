use std::fmt::{self, Debug};

use rho_macros::impl_debug_with;

pub use rho_macros::DebugWith;
pub mod adapters;

pub trait DebugWith<Ctx: ?Sized> {
    fn fmt(&self, ctx: &Ctx, f: &mut fmt::Formatter<'_>) -> fmt::Result;

    fn debug<'a>(&'a self, ctx: &'a Ctx) -> WithCtx<'a, Self, Ctx> {
        WithCtx { value: self, ctx }
    }
}

impl<Ctx: ?Sized, T: DebugWith<Ctx> + ?Sized> DebugWith<Ctx> for &T {
    fn fmt(&self, ctx: &Ctx, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(ctx, f)
    }
}

impl<Ctx: ?Sized, T: DebugWith<Ctx> + ?Sized> DebugWith<Ctx> for &mut T {
    fn fmt(&self, ctx: &Ctx, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(ctx, f)
    }
}

pub struct WithCtx<'a, T: ?Sized, Ctx: ?Sized> {
    value: &'a T,
    ctx: &'a Ctx,
}

impl<T: DebugWith<Ctx> + ?Sized, Ctx: ?Sized> fmt::Debug for WithCtx<'_, T, Ctx> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value.fmt(self.ctx, f)
    }
}

pub trait Has<U: ?Sized> {
    fn get(&self) -> &U;
}

impl<T: ?Sized> Has<T> for T {
    fn get(&self) -> &T {
        self
    }
}

#[macro_export]
macro_rules! ignore_ctx {
    ($($ty:ty),+ $(,)?) => {
        $(impl<__Ctx: ?Sized> $crate::DebugWith<__Ctx> for $ty {
            fn fmt(&self, _: &__Ctx, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Debug::fmt(self, f)
            }
        })+
    };
}

ignore_ctx!(
    u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, bool, str, char,
);

impl_debug_with! {
    enum Option<T> {
        Some(T),
        None,
    }
}

impl<Ctx: ?Sized, T: DebugWith<Ctx>> DebugWith<Ctx> for Vec<T> {
    fn fmt(&self, ctx: &Ctx, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.iter()
            .map(|it| it.debug(ctx))
            .collect::<Vec<_>>()
            .fmt(f)
    }
}
