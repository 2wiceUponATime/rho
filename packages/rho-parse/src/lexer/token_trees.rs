use rho_ast::token_stream::{Spacing, TokenStream};

use crate::lexer::Lexer;

impl<'a> Lexer<'a> {
    pub(super) fn lex_token_trees(&mut self, is_delimited: bool) -> (Spacing, TokenStream) {
        todo!()
    }
}
