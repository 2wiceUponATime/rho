use std::{fs, path::PathBuf};

use clap::{Args, Parser, Subcommand};
use rho_lexer::Lexer;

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
            let file = input.src.unwrap_or_else(|| {
                fs::read_to_string(input.file.unwrap()).expect("error reading file")
            });
            println!("{:#?}", Lexer::new(&file).collect::<Vec<_>>())
        }
    }
}
