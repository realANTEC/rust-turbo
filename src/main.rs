mod acceptance;
mod benchmark;
mod discovery;
mod doctor;
mod engine;
mod optimize;
mod runner;
mod workspace;

use acceptance::{Decision, PAIRS};
use anyhow::{Context, Result, ensure};
use benchmark::{Comparison, Report};
use clap::{Parser, Subcommand};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "turbo",
    version,
    about,
    after_help = "Try the portable demo with turbo demo\nCheck planning tools with turbo doctor --mode plan\nPreview a workload with turbo plan -- python bench.py"
)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Check local tools, versions and Codex sign-in without running an agent.
    Doctor(doctor::Options),
    /// Compare the bundled Python and Rust examples without a compiler or Codex.
    Demo {
        /// Python interpreter for both implementations.
        #[arg(long,default_value=if cfg!(windows) {"python"} else {"python3"})]
        python: OsString,
        /// Trusted scoring example directory. Defaults to the portable bundle beside turbo.
        #[arg(long)]
        project: Option<PathBuf>,
        /// Demonstrate rejection of an intentionally incorrect implementation.
        #[arg(long)]
        incorrect: bool,
        /// Emit the comparison report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Profile an isolated Python project and explain the candidates without calling Codex.
    Plan(optimize::Plan),
    /// Discover scalar ports, try batching and fusion, and keep verified improvements.
    Auto(optimize::Auto),
    /// Optimize Python functions with Rust Anything and Codex until a target or limit is reached.
    Optimize(optimize::Options),
    /// Seed a local cache from a trusted scalar, batch or pipeline run.
    #[command(subcommand)]
    Cache(optimize::cache::CommandLine),
    /// Try native batches for an independent loop in a trusted saved scalar run.
    Batch(optimize::report::batch::Options),
    /// Fuse compatible function calls and reductions in a saved scalar or batch run.
    Pipeline(optimize::report::batch::Options),
    /// Read a saved optimization report without running any project code.
    Report(optimize::report::Read),
    /// Validate saved checkpoint contents without executing project code.
    Check(optimize::Check),
    /// Export the latest intact checkpoint from a damaged or interrupted run.
    Recover(optimize::Recover),
    /// Remeasure a selected checkpoint against its baseline without calling Codex.
    Verify(optimize::report::Verify),
    /// Copy the selected runnable project into a new directory without logs or build caches.
    Export(optimize::report::Export),
    /// Compare the same trusted, deterministic batch command in two working directories.
    #[command(
        after_help = "Example: turbo compare --baseline original --candidate trial -- python bench.py"
    )]
    Compare {
        /// Directory containing the original implementation.
        #[arg(long)]
        baseline: PathBuf,
        /// Directory containing the prepared implementation.
        #[arg(long)]
        candidate: PathBuf,
        /// Untimed test to run in each directory before measuring.
        #[arg(long, num_args = 1.., value_name = "ARG")]
        test: Vec<OsString>,
        /// Time limit per process, in seconds.
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=86400))]
        timeout: u64,
        /// Emit the verdict, aggregate statistics and individual sample timings as JSON.
        #[arg(long)]
        json: bool,
        /// Workload executable and its arguments, after --.
        #[arg(last = true, required = true, num_args = 1..)]
        command: Vec<OsString>,
    },
}

fn directory(path: &Path) -> Result<PathBuf> {
    let dir = path
        .canonicalize()
        .with_context(|| format!("cannot open {}", path.display()))?;
    ensure!(dir.is_dir(), "{} is not a directory", path.display());
    Ok(dir)
}

fn resolve_executable(argv: &mut [OsString]) -> Result<()> {
    if let Some(executable) = argv.first_mut() {
        let path = Path::new(executable);
        if path.components().count() > 1 {
            // Retain symlinks so a virtual environment keeps its interpreter identity.
            *executable = std::path::absolute(path)?.into_os_string();
        }
    }
    Ok(())
}

fn print_report(report: &Report) {
    for (i, round) in report.rounds.iter().enumerate() {
        println!(
            "Round {}   baseline {:.2} ms   candidate {:.2} ms   (medians)",
            i + 1,
            round.baseline_median_ns as f64 / 1e6,
            round.candidate_median_ns as f64 / 1e6
        );
        println!(
            "          {:.3}x speedup   {:.2}% saved   {}/{} wins   baseline MAD {:.2}%",
            round.speedup, round.saving_percent, round.wins, PAIRS, round.baseline_mad_percent
        );
    }
    println!("{:?} — {}", report.decision, report.reason);
}

fn exit_code(decision: Decision) -> ExitCode {
    ExitCode::from(match decision {
        Decision::Accept => 0,
        Decision::Reject => 3,
        Decision::Inconclusive => 4,
    })
}

fn main() -> Result<ExitCode> {
    let (baseline, candidate, mut test, timeout, json, mut command) = match Cli::parse().action {
        Action::Doctor(options) => return options.run(),
        Action::Plan(options) => return options.run().map(|()| ExitCode::SUCCESS),
        Action::Report(options) => return options.run().map(|()| ExitCode::SUCCESS),
        Action::Check(options) => return options.run().map(|()| ExitCode::SUCCESS),
        Action::Recover(options) => return options.run().map(|()| ExitCode::SUCCESS),
        Action::Verify(options) => return options.run().map(exit_code),
        Action::Export(options) => return options.run().map(|()| ExitCode::SUCCESS),
        Action::Auto(options) => return options.run().map(exit_code),
        Action::Optimize(options) => return options.run().map(exit_code),
        Action::Cache(cmd) => return cmd.run().map(|()| ExitCode::SUCCESS),
        Action::Batch(options) => return options.run(false).map(exit_code),
        Action::Pipeline(options) => return options.run(true).map(exit_code),
        Action::Demo {
            python,
            project,
            incorrect,
            json,
        } => {
            let root = match project {
                Some(path) => directory(&path)?,
                None => std::env::current_exe()?
                    .parent()
                    .context("missing executable directory")?
                    .join("examples/scoring"),
            };
            ensure!(
                root.join("bench.py").is_file() && root.join("check.py").is_file(),
                "demo files missing. Extract the entire portable ZIP or build turbo-score in release mode and pass --project examples/scoring"
            );
            let candidate = if incorrect { "incorrect" } else { "candidate" };
            if !json {
                println!(
                    "Rust Turbo demo    Python vs {}    6,000,000 records",
                    if incorrect {
                        "an intentional error"
                    } else {
                        "prepared Rust"
                    }
                );
            }
            (
                root.join("baseline"),
                root.join(candidate),
                vec![python.clone(), "-B".into(), "../check.py".into()],
                60,
                json,
                vec![python, "-B".into(), "../bench.py".into()],
            )
        }
        Action::Compare {
            baseline,
            candidate,
            test,
            timeout,
            json,
            command,
        } => (baseline, candidate, test, timeout, json, command),
    };
    resolve_executable(&mut command)?;
    resolve_executable(&mut test)?;
    let comparison = Comparison {
        baseline: directory(&baseline)?,
        candidate: directory(&candidate)?,
        command,
        test,
        timeout: Duration::from_secs(timeout),
        require_native: false,
    };
    let report = comparison.run()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report);
    }
    Ok(exit_code(report.decision))
}
