pub mod bool_ext;
pub mod parent_tree;

#[macro_export]
#[rust_analyzer::macro_style(braces)]
macro_rules! auto_bitflags {
    ($vis:vis struct $name:ident : $inner:ty {
        $($items:tt)*
    }) => {
        $crate::auto_bitflags!(@acc $vis $name $inner, 0, {} $($items)*);
    };
    (@acc $vis:vis $name:ident $inner:ty, $i:expr, { $($items:tt)* }) => {
        ::bitflags::bitflags! {
            $vis struct $name: $inner {
                $($items)*
            }
        }
    };
    (@acc $vis:vis $name:ident $inner:ty, $i:expr, { $($items:tt)* }
        $(#[$($m:tt)*])* const $item_name:ident; $($rest:tt)*
    ) => {
        $crate::auto_bitflags!(@acc $vis $name $inner, $i + 1, {
            $($items)*
            $(#[$($m)*])* const $item_name = 1 << $i;
        } $($rest)*);
    };
    (@acc $vis:vis $name:ident $inner:ty, $i:expr, { $($items:tt)* }
        $(#[$($m:tt)*])* const $item_name:ident = $value:expr; $($rest:tt)*
    ) => {
        $crate::auto_bitflags!(@acc $vis $name $inner, $i, {
            $($items)*
            $(#[$($m)*])* const $item_name = $value;
        } $($rest)*);
    };
}
