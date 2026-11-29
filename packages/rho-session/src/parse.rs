use std::cell::RefCell;

use rho_span::{Span, source_map::SourceMap};

pub struct ParseSess {
    pub diagnostics: RefCell<Diagnostics>,
    pub source_map: RefCell<SourceMap>,
}

impl ParseSess {
    pub const fn new(diagnostics: Diagnostics, source_map: SourceMap) -> Self {
        Self {
            diagnostics: RefCell::new(diagnostics),
            source_map: RefCell::new(source_map),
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
}
