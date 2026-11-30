use std::cell::RefCell;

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
    UnexpectedCharacters,
    UnterminatedCharLiteral,
    UnescapedQuote,
    Escape(EscapeError),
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
