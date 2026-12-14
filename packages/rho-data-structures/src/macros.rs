#[macro_export]
#[rust_analyzer::macro_style(braces)]
macro_rules! auto_bitflags {
    ($(#[$m:meta])* $vis:vis struct $name:ident : $inner:ty {
        $($items:tt)*
    }) => {
        $crate::auto_bitflags!(@acc [$(#[$m])* $vis struct $name: $inner] 0, {} $($items)*);
    };
    (@acc [$($header:tt)*] $i:expr, { $($items:tt)* }) => {
        ::bitflags::bitflags! {
            $($header)* {
                $($items)*
            }
        }
    };
    (@acc $header:tt $i:expr, { $($items:tt)* }
        $(#[$($m:tt)*])* const $item_name:ident; $($rest:tt)*
    ) => {
        $crate::auto_bitflags!(@acc $header $i + 1, {
            $($items)*
            $(#[$($m)*])* const $item_name = 1 << $i;
        } $($rest)*);
    };
    (@acc $header:tt $i:expr, { $($items:tt)* }
        $(#[$($m:tt)*])* const $item_name:ident = $value:expr; $($rest:tt)*
    ) => {
        $crate::auto_bitflags!(@acc $header $i, {
            $($items)*
            $(#[$($m)*])* const $item_name = $value;
        } $($rest)*);
    };
}

#[macro_export]
macro_rules! assert_size {
    ($t:ty, $size:expr) => {
        #[cfg(target_pointer_width = "64")]
        const _: [(); $size] = [(); ::std::mem::size_of::<$t>()];
    };
}
