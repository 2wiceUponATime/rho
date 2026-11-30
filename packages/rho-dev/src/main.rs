use std::{fs, path::PathBuf};

use clap::{Args, Parser, Subcommand};
use rho_lexer::Lexer;
use rho_session::parse::ParseSess;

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
                source_map.add_file(src)
            } else {
                source_map
                    .add_file(fs::read_to_string(input.file.unwrap()).expect("error reading file"))
            };
            println!("{:#?}", Lexer::new(&session, file).collect::<Vec<_>>());
            let diagnostics = session.diagnostics.borrow();
            if diagnostics.max_level.is_some() {
                println!("{diagnostics:#?}");
            }
        }
    }
}
