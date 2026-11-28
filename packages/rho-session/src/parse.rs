use std::cell::RefCell;

use rho_span::{Span, source_map::SourceMap};

pub struct ParseSess {
    pub diagnostics: RefCell<Diagnostics>,
    pub source_map: RefCell<SourceMap>,
}

impl ParseSess {
    pub const fn new(diagnostics: RefCell<Diagnostics>, source_map: RefCell<SourceMap>) -> Self {
        Self {
            diagnostics,
            source_map,
        }
    }

    pub fn diagnostic(&mut self, d: Diagnostic) {
        self.diagnostics.borrow_mut().push(d);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Warning,
    Error,
}

#[derive(Debug)]
pub enum DiagnosticKind {}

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

#[derive(Default)]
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
