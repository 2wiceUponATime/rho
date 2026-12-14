use std::collections::{HashMap, HashSet};

use darling::{FromDeriveInput, FromField, FromVariant, util::Flag};
use heck::ToSnakeCase;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Group, Span, TokenStream, TokenTree};
use quote::{format_ident, quote};
use syn::{
    Data, Field, Fields, FieldsNamed, FieldsUnnamed, GenericParam, Generics, Ident, Index, Item,
    ItemStruct, Token, Type, TypeGroup, TypeParen, TypePtr, TypeReference, WherePredicate,
    ext::IdentExt, parse_quote, parse2, punctuated::Punctuated, spanned::Spanned,
};

fn generic_impl_params(mut generics: Generics) -> Generics {
    for param in &mut generics.params {
        if let GenericParam::Type(ty) = param {
            ty.default = None;
        }
    }
    generics
}

fn crate_path(orig_name: &str, fallback: &str) -> TokenStream {
    match crate_name(orig_name) {
        Ok(FoundCrate::Itself) => quote!(crate),
        Ok(FoundCrate::Name(name)) => {
            let ident = format_ident!("{name}");
            quote!(::#ident)
        }
        Err(_) => {
            let ident = format_ident!("{fallback}");
            quote!(::#ident)
        }
    }
}

fn respan(tokens: TokenStream, span: Span) -> TokenStream {
    tokens
        .into_iter()
        .map(|mut token| {
            if let TokenTree::Group(group) = &mut token {
                *group = Group::new(group.delimiter(), respan(group.stream(), span));
                group.set_span(span);
            }
            token.set_span(span);
            token
        })
        .collect()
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
    let rho_debug = crate_path("rho-debug", "rho_debug");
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

fn base_name(ty: &Type) -> Option<String> {
    match ty {
        Type::FnPtr(_) => Some("f".to_owned()),
        Type::Group(TypeGroup { elem, .. })
        | Type::Paren(TypeParen { elem, .. })
        | Type::Ptr(TypePtr { elem, .. })
        | Type::Reference(TypeReference { elem, .. }) => base_name(&elem),
        Type::Path(p) => Some(
            p.path
                .segments
                .last()?
                .ident
                .unraw()
                .to_string()
                .to_snake_case(),
        ),
        _ => None,
    }
}

fn map_keyword(s: String) -> Option<String> {
    if s.chars().all(|c| c == '_') {
        return None;
    }
    Some(match s.as_str() {
        "type" => "ty".to_owned(),
        "fn" => "f".to_owned(),
        "box" => "boxed".to_owned(),
        "ref" => "reference".to_owned(),
        "self" => "this".to_owned(),
        "as" | "async" | "await" | "break" | "const" | "continue" | "crate" | "dyn" | "else"
        | "enum" | "extern" | "false" | "for" | "if" | "impl" | "in" | "let" | "loop" | "match"
        | "mod" | "move" | "mut" | "pub" | "return" | "static" | "struct" | "super" | "trait"
        | "true" | "unsafe" | "use" | "where" | "while" => s + "_",
        _ => s,
    })
}

fn tuple_arg_names(fields: &Punctuated<Field, Token![,]>) -> Vec<Ident> {
    let bases: Vec<_> = fields
        .iter()
        .map(|f| {
            base_name(&f.ty)
                .and_then(map_keyword)
                .unwrap_or_else(|| "field".to_owned())
        })
        .collect();

    let mut counts: HashMap<&str, u32> = HashMap::new();
    for base in &bases {
        *counts.entry(base).or_default() += 1;
    }

    let names: Vec<_> = bases
        .iter()
        .enumerate()
        .map(|(i, b)| {
            if counts[b.as_str()] > 1 {
                format!("{b}_{i}")
            } else {
                b.clone()
            }
        })
        .collect();

    let mut seen = HashSet::new();
    for name in &names {
        if !seen.insert(name) {
            return (0..fields.len())
                .map(|i| format_ident!("field_{i}"))
                .collect();
        }
    }

    names
        .into_iter()
        .map(|name| format_ident!("{name}"))
        .collect()
}

// `derive_more::Constructor` generates `Self { field: field }`, resulting in the
// `clippy::redundant_field_names` lint.
pub fn derive_constructor(input: TokenStream) -> syn::Result<TokenStream> {
    let item: ItemStruct = syn::parse2(input)?;
    let name = item.ident;
    let (impl_generics, type_generics, where_clause) = item.generics.split_for_impl();
    let new = match item.fields {
        Fields::Named(FieldsNamed { named, .. }) => {
            let (names, tys): (Vec<_>, Vec<_>) = named.iter().map(|f| (&f.ident, &f.ty)).unzip();
            quote! {
                pub const fn new(#(#names: #tys),*) -> Self {
                    Self { #(#names),* }
                }
            }
        }
        Fields::Unnamed(FieldsUnnamed { unnamed, .. }) => {
            let names = tuple_arg_names(&unnamed);
            let tys = unnamed.iter().map(|t| &t.ty);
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

#[derive(FromDeriveInput)]
#[darling(attributes(const_default))]
struct ConstDefaultOpts {
    new: Flag,
    data: darling::ast::Data<ConstDefaultVariantOpts, ConstDefaultFieldOpts>,
}

impl ConstDefaultOpts {
    pub fn fallback(src: &Data) -> Self {
        Self {
            new: Flag::default(),
            data: darling::ast::Data::empty_from(src),
        }
    }
}

#[derive(FromField)]
#[darling(forward_attrs(const_default))]
struct ConstDefaultFieldOpts {
    attrs: Vec<syn::Attribute>,
}

#[derive(FromVariant)]
#[darling(forward_attrs(const_default))]
struct ConstDefaultVariantOpts {
    attrs: Vec<syn::Attribute>,
    fields: darling::ast::Fields<ConstDefaultFieldOpts>,
}

fn reject(attrs: Vec<syn::Attribute>, errors: &mut TokenStream) {
    for attr in attrs {
        errors.extend(
            syn::Error::new_spanned(attr.meta, "`#[const_default]` is not allowed here")
                .into_compile_error(),
        );
    }
}

pub fn derive_const_default(input: TokenStream) -> syn::Result<TokenStream> {
    let rho_data_structures = crate_path("rho-data-structures", "rho_data_structures");
    let init = quote!(#rho_data_structures::const_default::const_new());

    let input = syn::parse2(input)?;
    let mut errors = TokenStream::new();
    let opts = ConstDefaultOpts::from_derive_input(&input)
        .map_err(|e| errors.extend(e.write_errors()))
        .unwrap_or_else(|_| ConstDefaultOpts::fallback(&input.data));
    match opts.data {
        darling::ast::Data::Enum(variants) => {
            for variant in variants {
                reject(variant.attrs, &mut errors);
                for field in variant.fields {
                    reject(field.attrs, &mut errors);
                }
            }
        }
        darling::ast::Data::Struct(fields) => {
            for field in fields.fields {
                reject(field.attrs, &mut errors);
            }
        }
    }

    let default = match input.data {
        Data::Struct(data) => match data.fields {
            Fields::Named(fields) => {
                let (names, values): (Vec<_>, Vec<_>) = fields
                    .named
                    .into_iter()
                    .map(|f| {
                        (
                            f.ident.expect("named field has ident"),
                            respan(init.clone(), f.ty.span()),
                        )
                    })
                    .unzip();
                quote!(Self {
                    #(#names: #values),*
                })
            }
            Fields::Unnamed(fields) => {
                let items = fields
                    .unnamed
                    .into_iter()
                    .map(|f| respan(init.clone(), f.ty.span()));
                quote!(Self(#(#items),*))
            }
            Fields::Unit => quote!(Self),
        },
        _ => syn::Error::new_spanned(
            &input,
            "`#[derive(ConstDefault)]` can only be used on structs",
        )
        .into_compile_error(),
    };

    let name = input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();

    let new = opts.new.is_present().then(|| {
        quote! {
            impl #impl_generics #name #type_generics #where_clause {
                pub const fn new() -> Self {
                    #init
                }
            }
        }
    });

    Ok(quote! {
        impl #impl_generics #rho_data_structures::const_default::ConstDefault
            for #name #type_generics #where_clause
        {
            const DEFAULT: Self = #default;
        }
        #new
        #errors
    })
}
