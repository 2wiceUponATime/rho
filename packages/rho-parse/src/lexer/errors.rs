use rho_ast::token::LitKind;
use rho_data_structures::{Constructor, bool_ext::BoolExt};
use rho_lexer::Base;
use rho_session::parse::{Diagnostic, IntoDiagnostic, Level, ParseSess};
use rho_span::Span;
use rustc_literal_escaper::EscapeError;

#[derive(Constructor)]
pub struct EscapeDiag {
    err: EscapeError,
    span: Span,
}

impl IntoDiagnostic for EscapeDiag {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(if self.err.is_fatal() {
                Level::Error
            } else {
                Level::Warning
            })
            .span(self.span)
            .message(
                match self.err {
                    EscapeError::ZeroChars | EscapeError::MoreThanOneChar => {
                        "expected exactly one character in literal"
                    }
                    EscapeError::LoneSlash => r"expected continuation after `\`",
                    EscapeError::InvalidEscape => "invalid escape sequence",
                    EscapeError::BareCarriageReturn
                    | EscapeError::BareCarriageReturnInRawString => {
                        r"raw carriage return in string"
                    }
                    EscapeError::EscapeOnlyChar => "expected this character to be escaped",
                    EscapeError::TooShortHexEscape => {
                        r"expected two digits in hex escape, like `\x4f`"
                    }
                    EscapeError::InvalidCharInHexEscape => "invalid hexadecimal digit in escape",
                    EscapeError::OutOfRangeHexEscape => "character out of ASCII range",
                    EscapeError::NoBraceInUnicodeEscape => {
                        r"expected `{` after `\u`, like `\u{20ac}`"
                    }
                    EscapeError::InvalidCharInUnicodeEscape => {
                        "unexpected character in Unicode escape"
                    }
                    EscapeError::EmptyUnicodeEscape => "empty Unicode escape",
                    EscapeError::UnclosedUnicodeEscape => "Unicode escape missing closing `}`",
                    EscapeError::LeadingUnderscoreUnicodeEscape => {
                        "leading underscore in Unicode escape"
                    }
                    EscapeError::OverlongUnicodeEscape
                    | EscapeError::LoneSurrogateUnicodeEscape
                    | EscapeError::OutOfRangeUnicodeEscape => "invalid Unicode character",
                    EscapeError::UnicodeEscapeInByte => "Unicode escape in byte is not allowed",
                    EscapeError::NonAsciiCharInByte => "non-ASCII character in byte literal",
                    EscapeError::NulInCStr => "null character in C string",
                    EscapeError::UnskippedWhitespaceWarning => "this whitespace is not skipped",
                    EscapeError::MultipleSkippedLinesWarning => {
                        r"multiple lines skipped after line ending with `\`"
                    }
                }
                .to_owned(),
            )
            .notes(vec![])
            .build()
    }
}

#[derive(Constructor)]
pub struct InvalidLifetime {
    span: Span,
}

impl IntoDiagnostic for InvalidLifetime {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message("invalid lifetime or label".to_owned())
            .notes(vec!["lifetimes must be identifiers like `foo`".to_owned()])
            .build()
    }
}

#[derive(Clone, Copy)]
pub enum UnterminatedKind {
    BlockComment,
    Literal(LitKind),
}

impl UnterminatedKind {
    fn message(self) -> String {
        match self {
            Self::BlockComment => "missing trailing `*/` to terminate block comment".to_owned(),
            Self::Literal(kind) => format!("unterminated {} literal", kind.describe()),
        }
    }
}

#[derive(Constructor)]
pub struct Unterminated {
    kind: UnterminatedKind,
    span: Span,
}

impl Unterminated {
    pub fn block_comment(span: Span) -> Self {
        Self {
            kind: UnterminatedKind::BlockComment,
            span,
        }
    }

    pub fn literal(kind: LitKind, span: Span) -> Self {
        Self {
            kind: UnterminatedKind::Literal(kind),
            span,
        }
    }
}

impl IntoDiagnostic for Unterminated {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message(self.kind.message())
            .notes(vec![])
            .build()
    }
}

#[derive(Constructor)]
pub struct TooManyHashes(Span);

impl IntoDiagnostic for TooManyHashes {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.0)
            .message("too many hashes in raw string literal".to_owned())
            .notes(vec![
                "raw strings may be delimited by at most 254 `#` symbols".to_owned(),
            ])
            .build()
    }
}

#[derive(Constructor)]
pub struct UnexpectedCharacters {
    plural: bool,
    span: Span,
}

impl IntoDiagnostic for UnexpectedCharacters {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message(
                if self.plural {
                    "unexpected characters"
                } else {
                    "unexpected character"
                }
                .to_owned(),
            )
            .notes(vec![])
            .build()
    }
}

#[derive(Constructor)]
pub struct InvalidDigits {
    plural: bool,
    base: Base,
    span: Span,
}

impl IntoDiagnostic for InvalidDigits {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        Diagnostic::builder()
            .level(Level::Error)
            .span(self.span)
            .message(format!(
                "invalid digit{} in {} literal",
                self.plural.then_some_or_default("s"),
                self.base.describe(),
            ))
            .notes(vec![])
            .build()
    }
}
