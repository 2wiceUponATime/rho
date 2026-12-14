use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;

mod macros;

fn derive(
    input: TokenStream,
    inner: impl Fn(TokenStream2) -> syn::Result<TokenStream2>,
) -> TokenStream {
    inner(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro_derive(DebugWith)]
pub fn derive_debug_with(input: TokenStream) -> TokenStream {
    derive(input, macros::derive_debug_with)
}

#[rust_analyzer::macro_style(braces)]
#[proc_macro]
pub fn impl_debug_with(input: TokenStream) -> TokenStream {
    derive_debug_with(input)
}

#[proc_macro_derive(Constructor)]
pub fn derive_constructor(input: TokenStream) -> TokenStream {
    derive(input, macros::derive_constructor)
}

#[proc_macro_derive(ConstDefault, attributes(const_default))]
pub fn derive_const_default(input: TokenStream) -> TokenStream {
    derive(input, macros::derive_const_default)
}
