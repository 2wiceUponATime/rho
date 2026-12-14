pub use rho_macros::ConstDefault;

pub trait ConstDefault {
    const DEFAULT: Self;
}

macro_rules! impl_const_default {
    ($(
        $($(@[$($gen:tt)*])? $t:ty)|+ => $value:expr
    ),+ $(,)?) => {
        $($(impl$(<$($gen)*>)? ConstDefault for $t {
            const DEFAULT: Self = $value;
        })+)+
    };
}

impl_const_default!(
    u8 | u16 | u32 | u64 | u128 | i8 | i16 | i32 | i64 | i128 => 0,
    f32 | f64 => 0.0,
    @[T] Vec<T> => Self::new(),
    @[T] Option<T> => None,
);

#[inline]
pub const fn const_new<T: ConstDefault>() -> T {
    T::DEFAULT
}
