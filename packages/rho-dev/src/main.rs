use std::{fs, path::PathBuf};

use annotate_snippets::{Renderer, renderer::DecorStyle};
use clap::{Args, Parser, Subcommand};
use rho_debug::DebugWith;
use rho_errors::create_report;
use rho_lexer::Lexer;
use rho_session::parse::ParseSess;
use rho_span::source_map::SourceLocation;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Lex(Input),
}

#[derive(Args)]
#[group(required = true, multiple = false)]
struct Input {
    src: Option<String>,

    #[arg(short)]
    file: Option<PathBuf>,
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Lex(input) => {
            let session = ParseSess::new();
            let mut source_map = session.source_map.borrow_mut();
            let file = if let Some(src) = input.src {
                source_map.add_file(src, SourceLocation::Virtual("<arg>".to_owned()))
            } else {
                let path = input.file.unwrap();
                source_map.add_file(
                    fs::read_to_string(&path).expect("error reading file"),
                    SourceLocation::File(path),
                )
            };
            println!(
                "{:#?}",
                Lexer::new(&session, file)
                    .collect::<Vec<_>>()
                    .debug(&session.interner.borrow())
            );
            let mut diagnostics = session.diagnostics.borrow_mut();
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
