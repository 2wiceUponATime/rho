// SPDX-FileCopyrightText: The Rust Project Developers (see https://thanks.rust-lang.org)

use std::sync::Arc;

use rho_span::Span;

use crate::token::{Delimiter, Token};

pub enum TokenTree {
    Token(Token, Spacing),
    Delimited(DelimSpan, DelimSpacing, Delimiter, TokenStream),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelimSpan {
    pub open: Span,
    pub close: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelimSpacing {
    pub open: Spacing,
    pub close: Spacing,
}

pub struct TokenStream(Arc<Vec<TokenTree>>);

impl TokenStream {
    pub fn new(tts: Vec<TokenTree>) -> Self {
        Self(Arc::new(tts))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    Alone,
    Joint,
}
