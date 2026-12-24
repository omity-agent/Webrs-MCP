extern crate alloc;
mod fetch;
mod http;
mod provider;

use std::{
    io::{self, Write as _},
    process::ExitCode,
};

use clap::{Parser, Subcommand, ValueEnum};
use core::num::NonZeroUsize;
use reqwest::Url;
use tracing::{Level, error};
use tracing_subscriber::{EnvFilter, fmt};
use webrs::{Result, fail};

use crate::http::Web;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Clone, Copy, ValueEnum)]
enum Verbosity {
    Error,
    Warn,
    Info,
    Debug,
}

#[derive(Parser)]
#[command(name = "webrs", version, about = "Search the web or read a page")]
struct Cli {
    #[arg(long, global = true, value_enum, default_value = "warn")]
    log_level: Verbosity,
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    #[command(about = "Print search results as a JSON array")]
    Search {
        query: String,
        #[arg(short = 'n', long, default_value = "6")]
        count: NonZeroUsize,
    },
    #[command(about = "Print page content")]
    Fetch {
        url: Url,
        #[arg(
            long,
            default_value = "0.9",
            help = "Reject Markdown above this similarity to a missing page (0–1)"
        )]
        threshold: f64,
    },
}

impl Task {
    async fn execute(self) -> Result<()> {
        let web = Web::new()?;
        let output = match self {
            Self::Search { query, count } => provider::search(&web, &query, count.get()).await?,
            Self::Fetch { url, threshold } => fetch::read(&web, url, threshold).await?,
        };
        let mut stdout = io::stdout().lock();
        stdout.write_all(output.as_bytes())?;
        if !output.ends_with('\n') {
            stdout.write_all(b"\n")?;
        }
        stdout.flush()?;
        Ok(())
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let level = match cli.log_level {
        Verbosity::Error => Level::ERROR,
        Verbosity::Warn => Level::WARN,
        Verbosity::Info => Level::INFO,
        Verbosity::Debug => Level::DEBUG,
    };
    fmt()
        .with_writer(io::stderr)
        .without_time()
        .with_ansi(false)
        .with_target(false)
        .with_env_filter(EnvFilter::new(format!("webrs={level}")))
        .init();
    match cli.task.execute().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            error!("{report:?}");
            ExitCode::FAILURE
        }
    }
}
