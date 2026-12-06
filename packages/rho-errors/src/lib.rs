use std::ptr;

use annotate_snippets::{AnnotationKind, Group, Level, Snippet, level};
use rho_session::parse::Diagnostic;
use rho_span::source_map::SourceMap;

pub fn create_report<'a>(source_map: &'a SourceMap, d: &'a Diagnostic) -> Group<'a> {
    let level = match d.level {
        rho_session::parse::Level::Warning => Level::WARNING,
        rho_session::parse::Level::Error => Level::ERROR,
    };
    let file = source_map.get_file(d.span.lo);
    if !ptr::eq(file, source_map.get_file(d.span.hi)) {
        panic!("span crosses a file border");
    }
    let [relative_start, relative_end] = [d.span.lo, d.span.hi].map(|p| file.to_relative(p));
    let [start_line, end_line] = [relative_start, relative_end].map(|p| file.row(p));
    let (start, end) = (file.row_start(start_line), file.row_end(end_line));
    level
        .primary_title(&d.message)
        .element(
            Snippet::source(file.str_from_to(start, end))
                .line_start(start_line + 1)
                .path(file.location.display())
                .annotation(
                    AnnotationKind::Primary
                        .span((relative_start - start) as usize..(relative_end - start) as usize),
                ),
        )
        .elements(d.notes.iter().map(|n| level::NOTE.message(n)))
}
