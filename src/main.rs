mod demo;
mod github;
mod model;
mod png;
mod render;
mod server;
mod stats;

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Utc};
use clap::{Parser, Subcommand};

use crate::model::RawData;

/// Build a "Spotify Wrapped" style story from your GitHub year.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    #[command(subcommand)]
    command: Option<Cmd>,

    /// GitHub username to build the wrap for.
    #[arg(short, long, default_value = "Sphellep04")]
    user: String,

    /// Year to summarise (defaults to the current year).
    #[arg(short, long)]
    year: Option<i32>,

    /// GitHub personal access token (read-only is enough).
    #[arg(long, env = "GITHUB_WRAPPED_TOKEN", hide_env_values = true)]
    token: Option<String>,

    /// Folder the finished site is written to.
    #[arg(short, long, default_value = "dist")]
    out: PathBuf,

    /// Hours to add to UTC for time-of-day stats (Windhoek is 2).
    #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
    utc_offset: i64,

    /// Show the names of private repositories instead of hiding them.
    #[arg(long)]
    show_private: bool,

    /// Skip the comparison with the year before (saves a few API calls).
    #[arg(long)]
    no_compare: bool,

    /// Use made-up data instead of calling GitHub. Handy for trying the design.
    #[arg(long)]
    demo: bool,

    /// Save the raw data fetched from GitHub to this file.
    #[arg(long)]
    save_raw: Option<PathBuf>,

    /// Build from a raw data file saved earlier, with no network calls.
    #[arg(long, conflicts_with = "demo")]
    from_raw: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Run the web service where anyone can sign in with GitHub.
    /// Configure with GITHUB_CLIENT_ID, GITHUB_CLIENT_SECRET, BASE_URL, PORT,
    /// CACHE_DIR and CACHE_TTL_HOURS.
    Serve,
}

fn main() -> Result<()> {
    let args = Args::parse();
    if let Some(Cmd::Serve) = args.command {
        return server::run(server::Config::from_env());
    }
    let year = args.year.unwrap_or_else(|| Utc::now().year());

    let raw: RawData = if args.demo {
        demo::demo(&args.user, year)
    } else if let Some(path) = &args.from_raw {
        let text = fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
        serde_json::from_str(&text).context("that file is not valid raw data")?
    } else {
        let Some(token) = args.token.as_deref() else {
            bail!("no token given. Set GITHUB_WRAPPED_TOKEN or pass --token (or try --demo)");
        };
        github::fetch(&args.user, year, token, !args.no_compare)?
    };

    if let Some(path) = &args.save_raw {
        fs::write(path, serde_json::to_string_pretty(&raw)?)?;
        println!("saved raw data to {}", path.display());
    }

    let wrap = stats::compute(
        &raw,
        &stats::Options {
            utc_offset_hours: args.utc_offset,
            show_private: args.show_private,
            today: Utc::now().date_naive(),
        },
    );
    render::write_all(&wrap, &args.out)?;

    println!(
        "{} contributions for @{} in {}. Open {}/index.html",
        wrap.total_contributions,
        wrap.login,
        wrap.year,
        args.out.display()
    );
    Ok(())
}
