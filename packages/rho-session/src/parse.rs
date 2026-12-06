use std::cell::RefCell;

use bon::Builder;
use rho_interner::Interner;
use rho_span::{Span, source_map::SourceMap};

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

    pub fn emit(&self, d: impl IntoDiagnostic) {
        self.diagnostics.borrow_mut().push(d.into_diagnostic(self));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Warning,
    Error,
}

#[derive(Debug, Builder)]
pub struct Diagnostic {
    pub level: Level,
    pub message: String,
    pub span: Span,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn warning() -> DiagnosticBuilder<diagnostic_builder::SetLevel> {
        Self::builder().level(Level::Warning)
    }

    pub fn error() -> DiagnosticBuilder<diagnostic_builder::SetLevel> {
        Self::builder().level(Level::Error)
    }
}

pub trait IntoDiagnostic {
    fn into_diagnostic(self, psess: &ParseSess) -> Diagnostic;
}

impl IntoDiagnostic for Diagnostic {
    fn into_diagnostic(self, _: &ParseSess) -> Diagnostic {
        self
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
