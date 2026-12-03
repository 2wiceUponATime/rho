use std::{cell::RefCell, fmt};

use rho_interner::Interner;
use rho_span::{Span, source_map::SourceMap};
use rustc_literal_escaper::EscapeError;

#[derive(Default)]
pub struct ParseSess {
    pub interner: RefCell<Interner>,
    pub diagnostics: RefCell<Diagnostics>,
    pub source_map: RefCell<SourceMap>,
}

impl ParseSess {
    pub fn new() -> Self {
        Self {
            interner: RefCell::new(Interner::new()),
            diagnostics: RefCell::new(Diagnostics::new()),
            source_map: RefCell::new(SourceMap::new()),
        }
    }

    pub fn diagnostic(&self, d: Diagnostic) {
        self.diagnostics.borrow_mut().push(d);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Warning,
    Error,
}

#[derive(Debug)]
pub enum DiagnosticKind {
    UnexpectedCharacter,
    UnexpectedCharacters,
    UnterminatedCharLiteral,
    UnterminatedBlockComment,
    UnterminatedStringLiteral,
    UnexpectedAfterRawPrefix,
    UnknownLiteralPrefix,
    TooManyHashesInRawIdent,
    UnescapedQuote,
    NonBinaryDigit,
    ExpectedIntegerExponent,
    Escape(EscapeError),
}

impl fmt::Display for DiagnosticKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match &self {
            Self::UnexpectedCharacter => "unexpected character",
            Self::UnexpectedCharacters => "unexpected characters",
            Self::UnterminatedCharLiteral => "unterminated char literal",
            Self::UnterminatedBlockComment => "unterminated block comment",
            Self::UnterminatedStringLiteral => "unterminated string literal",
            Self::UnexpectedAfterRawPrefix => {
                "expected an identifier or string literal after raw prefix"
            }
            Self::UnknownLiteralPrefix => "unknown literal prefix",
            Self::TooManyHashesInRawIdent => "too many hashes in raw identifier",
            Self::UnescapedQuote => "unescaped quote",
            Self::NonBinaryDigit => "expected 1 or 0 in binary literal",
            Self::ExpectedIntegerExponent => "expected integer exponent after `e`",
            Self::Escape(err) => match err {
                EscapeError::ZeroChars => "empty literal",
                EscapeError::MoreThanOneChar => "too many characters in literal",
                EscapeError::LoneSlash => "lone backslash",
                EscapeError::InvalidEscape => "invalid escape",
                EscapeError::BareCarriageReturn | EscapeError::BareCarriageReturnInRawString => {
                    "bare carriage return"
                }
                EscapeError::EscapeOnlyChar => {
                    "unescaped character that was expected to be escaped"
                }
                EscapeError::TooShortHexEscape => "hex escape is too short",
                EscapeError::InvalidCharInHexEscape | EscapeError::InvalidCharInUnicodeEscape => {
                    "non-hexadecimal character in escape"
                }
                EscapeError::OutOfRangeHexEscape => "hex escape out of ASCII range",
                EscapeError::NoBraceInUnicodeEscape => r"missing `{` after `\u`",
                EscapeError::EmptyUnicodeEscape => "empty Unicode escape",
                EscapeError::UnclosedUnicodeEscape => "unclosed Unicode escape",
                EscapeError::LeadingUnderscoreUnicodeEscape => {
                    "leading underscore in Unicode escape"
                }
                EscapeError::OverlongUnicodeEscape | EscapeError::LoneSurrogateUnicodeEscape => {
                    "invalid Unicode character"
                }
                EscapeError::OutOfRangeUnicodeEscape => "unicode escape out of range",
                EscapeError::UnicodeEscapeInByte => "Unicode escape in byte literal",
                EscapeError::NonAsciiCharInByte => "non-ASCII character in byte literal",
                EscapeError::NulInCStr => "null character in C string",
                EscapeError::UnskippedWhitespaceWarning => {
                    "whitespace after skipped newline is not skipped"
                }
                EscapeError::MultipleSkippedLinesWarning => {
                    "multiple lines skipped after skipped newline"
                }
            },
        })
    }
}

#[derive(Debug)]
pub struct Diagnostic {
    pub level: Level,
    pub kind: DiagnosticKind,
    pub span: Span,
}

impl Diagnostic {
    pub const fn new(level: Level, kind: DiagnosticKind, span: Span) -> Self {
        Self { level, kind, span }
    }

    pub const fn warning(kind: DiagnosticKind, span: Span) -> Self {
        Self::new(Level::Warning, kind, span)
    }

    pub const fn error(kind: DiagnosticKind, span: Span) -> Self {
        Self::new(Level::Error, kind, span)
    }
}

#[derive(Debug, Default)]
pub struct Diagnostics {
    pub diagnostics: Vec<Diagnostic>,
    pub max_level: Option<Level>,
}

impl Diagnostics {
    pub const fn new() -> Self {
        Self {
            diagnostics: vec![],
            max_level: None,
        }
    }

    pub fn push(&mut self, d: Diagnostic) {
        self.max_level = Some(match self.max_level {
            Some(prev) => prev.max(d.level),
            None => d.level,
        });
        self.diagnostics.push(d);
    }

    pub fn sort(&mut self) {
        self.diagnostics
            .sort_by_key(|d| (d.span.lo, d.span.hi, d.level));
    }
}
