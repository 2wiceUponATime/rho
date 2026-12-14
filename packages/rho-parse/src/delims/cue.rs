use rho_data_structures::auto_bitflags;

auto_bitflags! {
    #[derive(Clone, Copy, Debug, Default)]
    pub struct CueSet: u64 {
        /* Properties of the current token */

        /// The current token is the first on its line.
        const FIRST_ON_LINE;
        /// The current token is prefixed by whitespace or a comment.
        const LEADING_SPACE;
        /// Mid-line token with at least two bytes of space before it.
        const WIDE_GAP;
        /// The current token's owner is `StructOrEnum`.
        const STRUCT_BRACE;
        /// The current token is `else`.
        const ELSE_KEYWORD;
        /// The current token is `=>`.
        const FAT_ARROW;

        /* Properties of the previous token */
        /// The previous token can never be followed by a `Leaf` token (`Leaf`, `?`, `)`).
        const PREV_VALUE_ENDING;
        /// `PREV_VALUE_ENDING` plus `]` / `}`, which can end a value but can also be followed by a
        /// leaf. `]` can be followed by a leaf in the case of attributes:
        ///
        /// ```no_run
        /// #[derive(Default)]
        /// enum Foo {
        ///     #[default]
        ///     Default,
        /// }
        /// ```
        const PREV_VALUE_LIKE;
        /// The previous token is prefixed by whitespace.
        const PREV_HAS_LEADING_SPACE;
        /// `as`, `->`, `:`, `::<`, `where`
        const PREV_INTRODUCES_TYPE;
        /// `.`
        const PREV_IS_DOT;
        /// `,`
        const PREV_IS_COMMA;
        /// `=>`
        const PREV_IS_FAT_ARROW;
        /// `#`
        const PREV_IS_POUND;
        /// `!` in a macro invocation
        const PREV_IS_MACRO_BANG;
        /// `(`, `[`, `{`
        const PREV_IS_OPEN_GROUP;
        /// `(`
        const PREV_IS_OPEN_PAREN;
        /// `[`
        const PREV_IS_OPEN_BRACKET;
        /// `{`
        const PREV_IS_OPEN_BRACE;

        /* Properties of the previous item */
        /// The previous item is a leaf.
        const PREV_ITEM_IS_LEAF;
        /// The previous item is a name directly following `as`, `->`, `:`, or `where`, so it is a
        /// type rather than something callable.
        const PREV_ITEM_IS_TYPE_NAME;

        /* Properties of the current item */
        /// This item is a collapsed well-bracketed block rather than a single token.
        const COLLAPSED_BLOCK;
        /// This collapsed block contains a scope `{`.
        const CONTAINS_SCOPE_BRACE;
        /// The current token starts the body of a statement or declaration whose
        /// header is complete, and whose header didn't contain a `{`.
        const FOLLOWS_STATEMENT_HEADER;
        const HEADER_HAS_OPEN_CURLY;
        const IN_EXPR_HEADER;

        /* Properties of the innermost open delimiter, and of its relationship to the current
           token. All are false when no group is open. */
        /// The innermost open bracket is a call or index (`(`/`[` following a leaf).
        const CALL_PAREN_TOP;
        /// The innermost open bracket is the token directly before the current one, so
        /// closing here would make an empty group.
        const AFTER_OPEN_TOP;
        /// The current token is indented no further than the header of the statement or
        /// declaration containing the innermost open bracket.
        const DEDENT_TO_HEADER;
        /// The current token is indented no further than the line of the innermost open bracket
        /// itself, as opposed to that of its statement header.
        const DEDENT_TO_OPENER_LINE;
        /// The current token is on a later line than the innermost open bracket.
        const NEW_LINE_FROM_TOP;
        /// The current token is a closer matching an opener further out on the stack, so the
        /// innermost group has to close first.
        const CASCADE;

        /// Any opening delimiter on the stack belongs to a macro invocation, so grammar rules
        /// don't apply here.
        const IN_MACRO;

        // Properties of the repair this path has made so far.

        /// This path inserted a closer directly before the current token.
        const CLOSER_INSERTED;
        /// The closer this path inserted can be directly followed by a leaf (`]` or `}`), so it
        /// repairs an otherwise illegal adjacency.
        const CLOSER_FIXES_ADJACENCY;
        /// This path synthesized an opener directly before the current token.
        const OPENER_HERE;
        /// This path inserted some delimiter directly before the current token, so suspicious
        /// whitespace before it is already explained.
        const DELIM_INSERTED_HERE;
    }
}

impl CueSet {
    #[inline]
    #[must_use]
    pub const fn when(self, cond: bool) -> Self {
        if cond { self } else { Self::empty() }
    }
}
