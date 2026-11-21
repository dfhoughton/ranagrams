use clap::Parser;
use ranagrams::app;
use ranagrams::cli::Cli;
use std::process::ExitCode;

fn main() -> ExitCode {
    let opts = Cli::parse();
    match app::run(opts) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
