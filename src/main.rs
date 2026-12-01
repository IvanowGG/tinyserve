use clap::Parser;
use colored::Colorize;
use tinyserve::cli::{Cli, run};

#[tokio::main]
async fn main() {
    if let Err(err) = run(Cli::parse()).await {
        eprintln!("{} {err:#}", "error:".red().bold());
        std::process::exit(1);
    }
}
