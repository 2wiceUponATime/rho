use std::{fs, path::PathBuf};

use annotate_snippets::{Renderer, renderer::DecorStyle};
use clap::{Args, Parser, Subcommand};
use rho_debug::{DebugWith, Has};
use rho_errors::create_report;
use rho_interner::Interner;
use rho_parse::lexer::Lexer;
use rho_session::parse::ParseSess;
use rho_span::source_map::{SourceLocation, SourceMap};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    LexRaw(Input),
    Lex(Input),
}

#[derive(Args)]
#[group(required = true, multiple = false)]
struct Input {
    src: Option<String>,

    #[arg(short)]
    file: Option<PathBuf>,
}

struct DebugCtx<'a> {
    source_map: &'a SourceMap,
    interner: &'a Interner,
}

impl Has<SourceMap> for DebugCtx<'_> {
    fn get(&self) -> &SourceMap {
        self.source_map
    }
}

impl Has<Interner> for DebugCtx<'_> {
    fn get(&self) -> &Interner {
        self.interner
    }
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::LexRaw(input) => {
            let file = input.src.unwrap_or_else(|| {
                fs::read_to_string(input.file.unwrap()).expect("error reading file")
            });
            println!("{:#?}", rho_lexer::Lexer::new(&file).collect::<Vec<_>>())
        }
        Commands::Lex(input) => {
            let psess = ParseSess::new();
            let (src, location) = input
                .src
                .map(|src| (src, SourceLocation::Virtual("<arg>".to_owned())))
                .unwrap_or_else(|| {
                    let path = input.file.unwrap();
                    (
                        fs::read_to_string(&path).expect("error reading file"),
                        SourceLocation::File(path),
                    )
                });
            let mut source_map = psess.source_map.borrow_mut();
            let file = source_map.add_file(src, location);
            let mut lexer = Lexer::new(&file.src, &psess, file.start);
            let tokens = lexer.by_ref().collect::<Vec<_>>();
            lexer.finish();
            for (token, preceded_by_whitespace) in tokens {
                if preceded_by_whitespace {
                    println!("Whitespace");
                }
                println!(
                    "{:#?}",
                    token.debug(&DebugCtx {
                        source_map: &source_map,
                        interner: &psess.interner.borrow(),
                    })
                )
            }
            let mut diagnostics = psess.diagnostics.borrow_mut();
            diagnostics.sort();
            let mut groups = vec![];
            for d in &diagnostics.diagnostics {
                groups.push(create_report(&source_map, d));
            }
            let renderer = Renderer::styled().decor_style(DecorStyle::Unicode);
            anstream::println!("{}", renderer.render(&groups));
        }
    }
}
