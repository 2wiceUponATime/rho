use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;

fn wrapper(
    input: TokenStream,
    inner: impl Fn(TokenStream2) -> syn::Result<TokenStream2>,
) -> TokenStream {
    inner(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro_derive(DebugWith)]
pub fn derive_debug_with(input: TokenStream) -> TokenStream {
    wrapper(input, macros::derive_debug_with)
}

#[rust_analyzer::macro_style(braces)]
#[proc_macro]
pub fn impl_debug_with(input: TokenStream) -> TokenStream {
    derive_debug_with(input)
}

#[proc_macro_derive(Constructor)]
pub fn derive_constructor(input: TokenStream) -> TokenStream {
    wrapper(input, macros::derive_constructor)
}

mod macros {
    use std::collections::HashSet;

    use proc_macro_crate::{FoundCrate, crate_name};
    use proc_macro2::TokenStream;
    use quote::{format_ident, quote};
    use syn::{
        Fields, FieldsNamed, FieldsUnnamed, GenericParam, Generics, Index, Item, ItemStruct, Type,
        WherePredicate, ext::IdentExt, parse_quote, parse2, spanned::Spanned,
    };

    fn generic_impl_params(mut generics: Generics) -> Generics {
        for param in &mut generics.params {
            if let GenericParam::Type(ty) = param {
                ty.default = None;
            }
        }
        generics
    }

    #[derive(Default)]
    struct TypeSet {
        tys: HashSet<Type>,
        predicates: Vec<WherePredicate>,
    }

    impl TypeSet {
        pub fn add(&mut self, ty: Type, rho_debug: &TokenStream) {
            if !self.tys.contains(&ty) {
                self.predicates
                    .push(parse_quote!(#ty: #rho_debug::DebugWith<__Ctx>));
                self.tys.insert(ty);
            }
        }
    }

    pub fn derive_debug_with(input: TokenStream) -> syn::Result<TokenStream> {
        let rho_debug = match crate_name("rho-debug") {
            Ok(FoundCrate::Itself) => quote!(crate),
            Ok(FoundCrate::Name(name)) => {
                let ident = format_ident!("{name}");
                quote!(::#ident)
            }
            Err(_) => quote!(::rho_debug),
        };
        let span = input.span();
        let item: Item = parse2(input)?;
        let (mut fmt_body, generics, ident);
        let mut tys = TypeSet::default();
        match item {
            Item::Struct(struct_) => {
                generics = struct_.generics;
                ident = struct_.ident;
                let name = ident.unraw().to_string();
                match struct_.fields {
                    Fields::Named(fields) => {
                        fmt_body = quote!(f.debug_struct(#name));
                        for field in fields.named {
                            let name = field.ident.as_ref().expect("named field has ident");
                            let name_str = name.unraw().to_string();
                            tys.add(field.ty, &rho_debug);
                            fmt_body.extend(quote!(.field(
                                #name_str,
                                &#rho_debug::DebugWith::debug(&self.#name, ctx),
                            )));
                        }
                        fmt_body.extend(quote!(.finish()));
                    }
                    Fields::Unnamed(fields) => {
                        fmt_body = quote!(f.debug_tuple(#name));
                        for (i, field) in fields.unnamed.into_iter().enumerate() {
                            tys.add(field.ty, &rho_debug);
                            let index = Index::from(i);
                            fmt_body.extend(
                                quote!(.field(&#rho_debug::DebugWith::debug(&self.#index, ctx))),
                            );
                        }
                        fmt_body.extend(quote!(.finish()));
                    }
                    Fields::Unit => fmt_body = quote!(f.write_str(#name)),
                }
            }
            Item::Enum(enum_) => {
                generics = enum_.generics;
                ident = enum_.ident;
                let mut match_arms = TokenStream::new();
                for variant in enum_.variants {
                    let name = variant.ident;
                    let name_str = name.to_string();
                    let mut names = vec![];
                    match variant.fields {
                        Fields::Named(fields) => {
                            let calls: TokenStream = fields
                                .named
                                .into_iter()
                                .map(|field| {
                                    let ident =
                                        names.push_mut(field.ident.expect("named field has ident"));
                                    let ident_str = ident.unraw().to_string();
                                    tys.add(field.ty, &rho_debug);
                                    quote!(.field(
                                        #ident_str,
                                        &#rho_debug::DebugWith::debug(#ident, ctx),
                                    ))
                                })
                                .collect();
                            match_arms.extend(quote! {
                                Self::#name { #(#names),* } => f.debug_struct(#name_str)
                                    #calls
                                    .finish(),
                            });
                        }
                        Fields::Unnamed(fields) => {
                            let calls: TokenStream = fields
                                .unnamed
                                .into_iter()
                                .enumerate()
                                .map(|(i, field)| {
                                    let ident = names.push_mut(format_ident!("field_{i}"));
                                    tys.add(field.ty, &rho_debug);
                                    quote!(.field(&#rho_debug::DebugWith::debug(#ident, ctx)))
                                })
                                .collect();
                            match_arms.extend(quote! {
                                Self::#name(#(#names),*) => f.debug_tuple(#name_str)
                                    #calls
                                    .finish(),
                            });
                        }
                        Fields::Unit => {
                            match_arms.extend(quote!(Self::#name => f.write_str(#name_str),))
                        }
                    }
                }
                fmt_body = quote!(match self {
                    #match_arms
                })
            }
            _ => {
                return Err(syn::Error::new(
                    span,
                    "`#[derive(DebugWith)]` only supports structs and enums",
                ));
            }
        }
        let (_, ty_generics, where_clause) = generics.split_for_impl();
        let predicates = tys.predicates;
        let where_clause = where_clause
            .cloned()
            .map(|c| {
                let comma = if c.predicates.is_empty() {
                    None
                } else {
                    Some(quote!(,))
                };
                quote!(#c #comma #(#predicates),*)
            })
            .unwrap_or_else(|| quote!(where #(#predicates),*));
        let impl_generics = generic_impl_params(generics.clone()).params;
        Ok(quote! {
            impl<
                __Ctx: ?Sized,
                #impl_generics
            > #rho_debug::DebugWith<__Ctx> for #ident #ty_generics #where_clause {
                fn fmt(
                    &self,
                    ctx: &__Ctx,
                    f: &mut ::std::fmt::Formatter<'_>,
                ) -> ::std::fmt::Result {
                    #fmt_body
                }
            }
        })
    }

    // `derive_more::Constructor` generates `Self { field: field }`, resulting in the
    // `clippy::redundant_field_names` lint.
    pub fn derive_constructor(input: TokenStream) -> syn::Result<TokenStream> {
        let item: ItemStruct = syn::parse2(input)?;
        let name = item.ident;
        let (impl_generics, type_generics, where_clause) = item.generics.split_for_impl();
        let new = match item.fields {
            Fields::Named(FieldsNamed { named, .. }) => {
                let (names, tys): (Vec<_>, Vec<_>) =
                    named.iter().map(|f| (&f.ident, &f.ty)).unzip();
                quote! {
                    pub const fn new(#(#names: #tys),*) -> Self {
                        Self { #(#names),* }
                    }
                }
            }
            Fields::Unnamed(FieldsUnnamed { unnamed, .. }) => {
                let (names, tys): (Vec<_>, Vec<_>) = unnamed
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (format_ident!("field_{i}"), &f.ty))
                    .unzip();
                quote! {
                    pub const fn new(#(#names: #tys),*) -> Self {
                        Self(#(#names),*)
                    }
                }
            }
            Fields::Unit => quote! {
                pub const fn new() -> Self {
                    Self
                }
            },
        };
        Ok(quote! {
            impl #impl_generics #name #type_generics #where_clause {
                #[inline]
                #new
            }
        })
    }
}
