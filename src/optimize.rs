use crate::acceptance::Decision;
use crate::benchmark::{Comparison, Report};
use crate::discovery::{Assessment, Candidate, Selection};
use crate::engine::{self, Engine, Port};
use crate::runner;
use crate::workspace::{Workspace, relative};
use anyhow::{Context, Result, ensure};
use clap::Args;
use serde::{Deserialize, Serialize};
mod auto;
mod integrity;
pub use auto::Auto;
pub use integrity::{Check, Recover};
pub mod cache;
mod plan;
pub mod report;
pub use plan::Plan;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Args)]
#[command(
    after_help = "Example: turbo optimize --project examples/vowels --agent codex -- python bench.py"
)]
pub struct Options {
    /// Trusted Python project to snapshot.
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// New run directory, outside the project. Defaults to a timestamped sibling.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Use codex (may send source and examples) or local (cached scalar ports, local native builds).
    #[arg(long, value_parser = ["codex", "local"], required_unless_present="cache_only", conflicts_with="cache_only")]
    agent: Option<String>,
    /// Read and populate this trusted local directory of accepted native ports.
    #[arg(long, required_if_eq("agent", "local"))]
    cache: Option<PathBuf>,
    /// Only try cached ports. Never generate, compile or write cache entries.
    #[arg(long, requires = "cache", conflicts_with = "model")]
    cache_only: bool,
    /// Override the configured Codex model for this run only.
    #[arg(long)]
    model: Option<String>,
    #[command(flatten)]
    selection: Selection,
    /// Stop scalar search when the verified whole-job speedup reaches this multiple.
    #[arg(long, default_value_t = 1.30, value_parser = parse_target)]
    target: f64,
    /// Maximum distinct candidates to attempt, including rejected ports.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..))]
    max_candidates: u32,
    /// Stop scheduling new profiles, ports or stages after this many seconds. Finish work in flight.
    #[arg(long, default_value_t = 1800, value_parser = clap::value_parser!(u64).range(1..))]
    budget_seconds: u64,
    /// Maximum Codex turns per function, including repair attempts.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..))]
    rounds: u32,
    /// Optional untimed project check in both copies.
    #[arg(long, num_args=1.., value_name="ARG")]
    test: Vec<OsString>,
    /// Hard limit per Rust Anything invocation, including generation and builds.
    #[arg(long,default_value_t=900,value_parser=clap::value_parser!(u64).range(1..=86400))]
    engine_timeout: u64,
    /// Timeout per workload or test when verifying and measuring, in seconds.
    #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u64).range(1..=86400))]
    timeout: u64,
    /// Print the saved run report to stdout as JSON.
    #[arg(long)]
    json: bool,
    /// Python executable, project-relative script, and any workload arguments.
    #[arg(last=true, required=true, num_args=2..)]
    command: Vec<OsString>,
}

fn parse_target(value: &str) -> Result<f64, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x > 1.0)
        .ok_or_else(|| "target must be a finite speedup greater than 1".into())
}

#[derive(Debug, Deserialize, Serialize)]
struct Attempt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache: Option<cache::Info>,
    candidate: Candidate,
    trial: PathBuf,
    reference: PathBuf,
    port: Option<Port>,
    native_verified: bool,
    incremental: Option<Report>,
    overall: Option<Report>,
    decision: Decision,
    reason: String,
    elapsed_ms: u128,
}

impl Attempt {
    fn new(candidate: Candidate, ws: &Workspace) -> Self {
        Self {
            candidate,
            trial: ws.trial.clone(),
            reference: ws.best.clone(),
            cache: None,
            port: None,
            native_verified: false,
            incremental: None,
            overall: None,
            decision: Decision::Inconclusive,
            reason: "not completed".into(),
            elapsed_ms: 0,
        }
    }

    fn retained(&self) -> bool {
        self.decision == Decision::Accept
    }

    fn speedup(&self) -> Option<f64> {
        self.overall.as_ref()?.rounds.last().map(|r| r.speedup)
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stop {
    TargetReached,
    CandidateLimit,
    TimeLimit,
    Exhausted,
    FunctionAttempted,
    BatchEvaluated,
    PipelineEvaluated,
    AutoComplete,
    Error,
}

impl Stop {
    fn description(&self) -> &'static str {
        match self {
            Self::AutoComplete => "Automatic optimization complete",
            Self::TargetReached => "Speedup target reached",
            Self::CandidateLimit => "Candidate limit reached",
            Self::TimeLimit => "Time budget reached",
            Self::Exhausted => "No eligible candidates remain",
            Self::PipelineEvaluated => "Pipeline evaluated",
            Self::BatchEvaluated => "Batch evaluated",
            Self::FunctionAttempted => "Requested function attempted",
            Self::Error => "Run interrupted by an error",
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Outcome {
    #[serde(default)]
    checkpoints: Vec<integrity::Receipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    automation: Option<auto::Summary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    batch: Option<report::batch::Evidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pipeline: Option<report::batch::Evidence>,
    #[serde(default)]
    schema: String,
    #[serde(default)]
    turbo_version: String,
    #[serde(default)]
    engine_version: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    python_version: String,
    #[serde(default)]
    project: PathBuf,
    #[serde(default)]
    test: Vec<String>,
    #[serde(default)]
    function: Option<String>,
    #[serde(default)]
    allow_experimental: bool,
    #[serde(default)]
    profiles: Vec<Assessment>,
    run: PathBuf,
    agent: String,
    model_override: Option<String>,
    command: Vec<String>,
    target: f64,
    max_candidates: u32,
    budget_seconds: u64,
    rounds_per_candidate: u32,
    attempts: Vec<Attempt>,
    selected: PathBuf,
    speedup: Option<f64>,
    stop_reason: Option<Stop>,
    elapsed_ms: u128,
    error: Option<String>,
}

impl Outcome {
    fn eligible(&self, pick: &Candidate) -> bool {
        !self.attempts.iter().any(|previous| {
            let tried = &previous.candidate;
            (tried.name == pick.name && tried.file == pick.file)
                || (previous.retained() && (tried.file == pick.file || tried.name == pick.name))
        })
    }

    fn stop(&self, elapsed: Duration, single: bool) -> Option<Stop> {
        if self.speedup.is_some_and(|s| s >= self.target) {
            Some(Stop::TargetReached)
        } else if single && !self.attempts.is_empty() {
            Some(Stop::FunctionAttempted)
        } else if self.attempts.len() >= self.max_candidates as usize {
            Some(Stop::CandidateLimit)
        } else if elapsed.as_secs() >= self.budget_seconds {
            Some(Stop::TimeLimit)
        } else {
            None
        }
    }

    fn persist(&mut self, elapsed: Duration) -> Result<String> {
        self.elapsed_ms = elapsed.as_millis();
        self.record_selection()?;
        let json = serde_json::to_string_pretty(&self)?;
        let path = self.run.join("report.json");
        if path.try_exists()? {
            let last = fs::read(&path)?;
            crate::workspace::replace_file(&self.run.join("report.previous.json"), &last)?;
        }
        crate::workspace::replace_file(&path, json.as_bytes())?;
        self.write_markdown()?;
        Ok(json)
    }
}

fn interpreter(program: &OsString) -> Result<OsString> {
    let info = runner::query(
        program,
        &[
            "-I",
            "-c",
            "import sys; sys.stdout.buffer.write(sys.executable.encode('utf-8'))",
        ],
    )
    .context("locating Python interpreter")?;
    ensure!(info.status.success(), "failed to resolve Python executable");
    let path = PathBuf::from(String::from_utf8(info.stdout)?);
    ensure!(
        path.is_absolute() && path.is_file(),
        "invalid Python executable path"
    );
    Ok(path.into_os_string())
}

fn probe(
    trial: &Path,
    workload: &[OsString],
    logs: Option<&Path>,
    port: &Port,
    timeout: Duration,
) -> Result<bool> {
    // Each copy has its own extension. Never probe a previous trial's absolute path.
    let crate_name = port.crate_dir.file_name().context("missing crate name")?;
    // Resolve from Python's working directory. On Windows Rust's canonical
    // paths have a verbatim prefix which importlib's paths may lack.
    let dir = Path::new("rust").join(crate_name);
    let mut cmd = Command::new(&workload[0]);
    engine::environment(&mut cmd, &workload[0]);
    cmd.env("RUST_ANYTHING_MODE", "new")
        .args(["-c", include_str!("probe.py")])
        .arg(&port.pick.file)
        .arg(&port.pick.function)
        .arg(dir)
        .args(&workload[1..]);
    let out = runner::run(cmd, trial, timeout)?;
    if let Some(dir) = logs {
        fs::write(
            dir.join(format!("native-{}.log", crate_name.to_string_lossy())),
            &out.stderr,
        )?;
    }
    Ok(out.status.success()
        && String::from_utf8_lossy(&out.stderr)
            .lines()
            .any(|line| line == "TURBO_NATIVE_CALL_CONFIRMED"))
}

impl Options {
    pub fn run(self) -> Result<Decision> {
        let agent = engine::codex(self.model.as_deref())?;
        self.run_with(&agent)
    }

    fn run_with(self, agent: &str) -> Result<Decision> {
        self.execute(agent, None)
    }

    fn execute(mut self, agent: &str, mut automatic: Option<auto::Settings>) -> Result<Decision> {
        ensure!(
            self.agent.as_deref() != Some("local") || self.model.is_none(),
            "--model requires Codex"
        );
        let started = Instant::now();
        let python = interpreter(&self.command[0])?;
        if self.test.first() == self.command.first() {
            self.test[0] = python.clone();
        }
        self.command[0] = python;
        let project = crate::directory(&self.project)?;
        if let Some(settings) = &mut automatic {
            settings.check_output(&project)?;
        }
        let mut ws = Workspace::create(&project, self.out.take(), Path::new(&self.command[1]))?;
        if let Some(path) = &self.cache {
            self.cache = Some(cache::directory(
                path,
                &[&project, &ws.root.canonicalize()?],
                !self.cache_only,
            )?);
        }
        if let Some(dest) = automatic.as_ref().and_then(|a| a.export.as_ref()) {
            ensure!(
                !dest.try_exists()?,
                "export must be separate from the run and cache directories"
            );
        }
        let root = ws.root.clone();
        eprintln!("Run directory: {}", root.display());
        let mut result = Outcome {
            checkpoints: vec![],
            automation: None,
            batch: None,
            pipeline: None,
            schema: integrity::SCHEMA.into(),
            turbo_version: env!("CARGO_PKG_VERSION").into(),
            engine_version: engine::VERSION.into(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            python_version: String::from_utf8_lossy(
                &runner::query(&self.command[0], &["--version"])?.stdout,
            )
            .trim()
            .into(),
            project,
            test: self
                .test
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect(),
            function: self.selection.function.clone(),
            allow_experimental: self.selection.allow_experimental,
            profiles: Vec::new(),
            run: root.clone(),
            agent: self.agent.clone().unwrap_or_else(|| "cache-only".into()),
            model_override: self.model.clone(),
            command: self
                .command
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect(),
            target: self.target,
            max_candidates: self.max_candidates,
            budget_seconds: self.budget_seconds,
            rounds_per_candidate: self.rounds,
            attempts: vec![],
            selected: ws.baseline.clone(),
            speedup: None,
            stop_reason: None,
            elapsed_ms: 0,
            error: None,
        };
        result.persist(started.elapsed())?;
        let stop = self
            .optimize(&mut ws, agent, started, &mut result)
            .and_then(|stop| match automatic {
                Some(settings) => settings.finish(&self, &ws, &mut result, stop, started),
                None => Ok(stop),
            })
            .unwrap_or_else(|e| {
                result.error = Some(format!("{e:#}"));
                Stop::Error
            });
        result.stop_reason = Some(stop);
        let json = result.persist(started.elapsed())?;
        if self.json {
            println!("{json}");
        } else {
            result.print_summary();
            println!("Report    {}", root.join("report.md").display());
        }
        if let Some(error) = result.error {
            anyhow::bail!("{error}");
        }
        Ok(if result.speedup.is_some() {
            Decision::Accept
        } else if result
            .attempts
            .iter()
            .any(|a| a.decision == Decision::Reject)
        {
            Decision::Reject
        } else {
            Decision::Inconclusive
        })
    }

    fn optimize(
        &self,
        ws: &mut Workspace,
        agent: &str,
        started: Instant,
        result: &mut Outcome,
    ) -> Result<Stop> {
        let mut needs_profile = true;
        loop {
            if let Some(stop) = result.stop(started.elapsed(), self.selection.function.is_some()) {
                return Ok(stop);
            }
            let index = result.attempts.len() + 1;
            let logs = ws.root.join(format!("logs-{index:02}"));
            fs::create_dir(&logs)?;
            if index > 1 {
                ws.fork(index)?;
            }
            let engine = Engine {
                timeout: Duration::from_secs(self.engine_timeout),
                workspace: ws,
                workload: &self.command,
                logs: &logs,
            };
            // A rejection leaves the profile valid. A promotion invalidates it.
            if needs_profile {
                eprintln!("Profiling {}...", ws.best.display());
                let measured = engine.discover(
                    &self.selection,
                    |c| result.eligible(c),
                    || started.elapsed().as_secs() < self.budget_seconds,
                )?;
                fs::write(
                    logs.join("profile.json"),
                    serde_json::to_vec_pretty(&measured)?,
                )?;
                result.profiles.push(measured);
                needs_profile = false;
                result.persist(started.elapsed())?;
            }
            if let Some(stop) = result.stop(started.elapsed(), self.selection.function.is_some()) {
                return Ok(stop);
            }
            let Some(pick) = result.profiles.last().unwrap().next(|c| result.eligible(c)) else {
                return Ok(Stop::Exhausted);
            };
            ensure!(
                relative(&pick.file) && ws.contains(&pick.file),
                "candidate is outside the snapshot"
            );
            if index == 1 {
                eprintln!("Checking baseline output and project tests...");
                crate::benchmark::preflight(
                    &ws.baseline,
                    &self.command,
                    &self.test,
                    Duration::from_secs(self.timeout),
                )?;
                ws.verify(false, None)?;
                if let Some(stop) =
                    result.stop(started.elapsed(), self.selection.function.is_some())
                {
                    return Ok(stop);
                }
            }
            let mut attempt = Attempt::new(pick.clone(), ws);
            eprintln!(
                "[{index}/{}] Evaluating {} in {} ({:.1}% of profile)...",
                self.max_candidates,
                pick.name,
                pick.file.display(),
                pick.share
            );
            eprintln!("Selection  {} ({})", pick.review.reason, pick.class);
            let start = Instant::now();
            let outcome = (|| -> Result<()> {
                let mut cached = None;
                if let Some(path) = &self.cache {
                    let mut info = cache::Info::new(&ws.baseline, result, pick)?;
                    match info.lookup(path, pick) {
                        Ok(entry) => cached = entry,
                        Err(e) => info.warning = Some(format!("unusable entry: {e:#}")),
                    }
                    eprintln!("Cache {}", info.summary());
                    attempt.cache = Some(info);
                }
                if (self.cache_only || self.agent.as_deref() == Some("local")) && cached.is_none() {
                    attempt.reason = "No usable cached port. Generation disabled.".into();
                    return Ok(());
                }
                pick.prepare(ws, &self.command[0])?;
                let prepared = Engine {
                    timeout: Duration::from_secs(self.engine_timeout),
                    workspace: ws,
                    workload: &self.command,
                    logs: &logs,
                };
                self.evaluate(
                    &prepared,
                    agent,
                    &result.attempts,
                    &mut attempt,
                    started,
                    cached,
                )
            })();
            attempt.elapsed_ms = start.elapsed().as_millis();
            if let Err(e) = outcome {
                attempt.reason = format!("{e:#}");
                result.attempts.push(attempt);
                return Err(e);
            }
            if attempt.retained() {
                ws.promote()?;
                if let (Some(path), Some(mut info)) = (&self.cache, attempt.cache.take()) {
                    if !info.hit
                        && info.warning.is_none()
                        && let Err(e) = info.store(path, &ws.best, &attempt)
                    {
                        info.warning = Some(format!("could not store entry: {e:#}"));
                    }
                    attempt.cache = Some(info);
                }
                result.selected.clone_from(&ws.best);
                result.speedup = attempt.speedup();
                needs_profile = true;
            }
            eprintln!(
                "{:?} {}: {}",
                attempt.decision, attempt.candidate.name, attempt.reason
            );
            if let Some(speedup) = result.speedup {
                eprintln!("Retained workload speedup: {speedup:.3}x");
            }
            result.attempts.push(attempt);
            result.persist(started.elapsed())?;
        }
    }

    fn evaluate(
        &self,
        engine: &Engine,
        agent: &str,
        previous: &[Attempt],
        attempt: &mut Attempt,
        started: Instant,
        cached: Option<cache::Entry>,
    ) -> Result<()> {
        let ws = engine.workspace;
        let timeout = Duration::from_secs(self.timeout);
        if attempt.candidate.bridge.is_some() {
            eprintln!("Checking isolated Python against the previous checkpoint...");
            let check = Comparison {
                baseline: ws.best.clone(),
                candidate: ws.trial.clone(),
                command: self.command.clone(),
                test: self.test.clone(),
                timeout,
                require_native: true,
            };
            let problem = check.check_adapter()?;
            ws.verify(true, None)?;
            ws.verify_best()?;
            if let Some(reason) = problem {
                attempt.reason = format!("Python adapter rejected. {reason}");
                attempt.decision = Decision::Reject;
                return Ok(());
            }
            if started.elapsed().as_secs() >= self.budget_seconds {
                attempt.reason = "Time budget reached before profiling adapter".into();
                return Ok(());
            }
        }
        let hit = cached.is_some();
        let (port, active) = if let Some(entry) = cached {
            (entry.restore(ws)?, true)
        } else {
            ensure!(
                !self.cache_only && self.agent.as_deref() != Some("local"),
                "generation disabled"
            );
            let engine_pick = if attempt.candidate.bridge.is_some() {
                let Some(candidate) = engine.qualified_bridge(&attempt.candidate)? else {
                    attempt.reason = "Rust Anything did not qualify the isolated module".into();
                    attempt.decision = Decision::Reject;
                    return Ok(());
                };
                if started.elapsed().as_secs() >= self.budget_seconds {
                    attempt.reason = "Time budget reached before generation".into();
                    return Ok(());
                }
                candidate
            } else {
                attempt.candidate.clone()
            };
            engine.port(&engine_pick, agent, self.rounds)?
        };
        let port = attempt.port.insert(port);
        if !active {
            ws.verify(true, None)?;
            attempt.decision = Decision::Reject;
            attempt.reason = format!(
                "engine stage {} (see {})",
                port.stage,
                engine.logs.join("go.log").display()
            );
            return Ok(());
        }
        let enabled = engine.verify_switch(port, hit)?;
        let changed = Some((port.pick.file.as_path(), enabled.as_slice()));
        ws.verify(true, changed)?;
        for binding in previous
            .iter()
            .filter(|a| a.retained())
            .filter_map(|a| a.port.as_ref())
            .chain(std::iter::once(&*port))
        {
            if !probe(
                &ws.trial,
                engine.workload,
                Some(engine.logs),
                binding,
                timeout,
            )? {
                attempt.decision = Decision::Reject;
                attempt.reason = format!("native call not confirmed for {}", binding.pick.function);
                return Ok(());
            }
        }
        attempt.native_verified = true;
        ws.verify(true, changed)?;
        ws.verify_best()?;
        let measure = |reference: &Path| -> Result<Report> {
            let report = Comparison {
                baseline: reference.into(),
                candidate: ws.trial.clone(),
                command: self.command.clone(),
                test: self.test.clone(),
                timeout,
                require_native: true,
            }
            .run()?;
            ws.verify(true, changed)?;
            ws.verify_best()?;
            ws.verify(false, None)?;
            Ok(report)
        };
        eprintln!("Checking incremental gain against the last accepted version...");
        let incremental = attempt.incremental.insert(measure(&ws.best)?);
        if incremental.decision != Decision::Accept {
            attempt.decision = incremental.decision;
            attempt.reason = format!("incremental comparison: {}", incremental.reason);
            return Ok(());
        }
        eprintln!("Rechecking the combined workload against the original...");
        let overall = attempt.overall.insert(measure(&ws.baseline)?);
        attempt.decision = overall.decision;
        attempt.reason = format!("original comparison: {}", overall.reason);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    pub(super) fn plan() -> Outcome {
        Outcome {
            checkpoints: vec![],
            automation: None,
            batch: None,
            pipeline: None,
            schema: "rust-turbo/run@1".into(),
            turbo_version: String::new(),
            engine_version: String::new(),
            platform: String::new(),
            python_version: String::new(),
            project: PathBuf::new(),
            test: vec![],
            function: None,
            allow_experimental: false,
            profiles: vec![],
            run: PathBuf::from("."),
            agent: "fixture".into(),
            model_override: None,
            command: vec![],
            target: 2.0,
            max_candidates: 2,
            budget_seconds: 60,
            rounds_per_candidate: 1,
            attempts: vec![],
            selected: "baseline".into(),
            speedup: None,
            stop_reason: None,
            elapsed_ms: 0,
            error: None,
        }
    }

    fn pick(name: &str, file: &str) -> Candidate {
        Candidate {
            name: name.into(),
            file: file.into(),
            class: "recommended".into(),
            share: 25.0,
            ..Default::default()
        }
    }

    fn attempt(decision: Decision, candidate: Candidate) -> Attempt {
        Attempt {
            candidate,
            decision,
            reference: "baseline".into(),
            trial: "trial".into(),
            cache: None,
            port: None,
            native_verified: false,
            incremental: None,
            overall: None,
            reason: String::new(),
            elapsed_ms: 0,
        }
    }

    #[test]
    fn excludes_rejected_pairs_and_accepted_modules() {
        let mut run = plan();
        run.attempts
            .push(attempt(Decision::Reject, pick("first", "a.py")));
        assert!(!run.eligible(&pick("first", "a.py")));
        assert!(run.eligible(&pick("second", "a.py")));
        run.attempts
            .push(attempt(Decision::Accept, pick("third", "b.py")));
        assert!(!run.eligible(&pick("another", "b.py")));
        assert!(!run.eligible(&pick("third", "c.py")));
        assert!(run.eligible(&pick("fourth", "c.py")));
    }

    #[test]
    fn stops_at_limits_and_recognizes_the_exact_target() {
        let mut run = plan();
        assert_eq!(
            run.stop(Duration::from_secs(60), false),
            Some(Stop::TimeLimit)
        );
        run.attempts
            .push(attempt(Decision::Reject, pick("a", "a.py")));
        assert_eq!(
            run.stop(Duration::ZERO, true),
            Some(Stop::FunctionAttempted)
        );
        assert_eq!(run.stop(Duration::ZERO, false), None);
        run.attempts
            .push(attempt(Decision::Accept, pick("b", "b.py")));
        run.speedup = Some(1.99);
        assert_eq!(run.stop(Duration::ZERO, false), Some(Stop::CandidateLimit));
        run.speedup = Some(2.0);
        assert_eq!(run.stop(Duration::ZERO, false), Some(Stop::TargetReached));
    }

    #[test]
    fn cache_only_requires_a_directory_and_excludes_live_generation() {
        let parse = |flags: &[&str]| {
            crate::Cli::try_parse_from(
                ["turbo", "optimize"]
                    .into_iter()
                    .chain(flags.iter().copied())
                    .chain(["--", "python", "bench.py"]),
            )
        };
        assert!(parse(&["--cache-only"]).is_err());
        assert!(parse(&["--cache", "ports"]).is_err());
        assert!(parse(&["--cache", "ports", "--cache-only"]).is_ok());
        assert!(parse(&["--cache", "ports", "--agent", "codex"]).is_ok());
        assert!(parse(&["--cache", "ports", "--cache-only", "--agent", "codex"]).is_err());
        assert!(parse(&["--cache", "ports", "--cache-only", "--model", "example"]).is_err());
    }

    #[test]
    #[ignore = "requires staged mdurl, Rust Anything and the Rust toolchain"]
    fn real_cached_mdurl() {
        exercise_packages(&[("mdurl", "encode")], "bench.py");
    }

    #[test]
    #[ignore = "requires TURBO_BENCH_PROJECTS, Rust Anything 6.5.0 and the Rust build toolchain"]
    fn real_packages_select_and_verify_without_a_named_function() {
        exercise_packages(
            &[
                ("mdurl", "encode"),
                ("xlsxwriter", "xl_pixel_width"),
                ("mistune", ""),
            ],
            "bench.py",
        );
    }

    #[test]
    #[ignore = "requires staged Mistune, Rust Anything and the Rust toolchain"]
    fn real_mistune_renderer() {
        exercise_packages(&[("mistune", "HTMLRenderer.block_html")], "renderer.py");
    }

    #[test]
    #[ignore = "requires staged XlsxWriter, Rust Anything and the Rust toolchain"]
    fn real_xlsxwriter_catalog() {
        exercise_packages(&[("xlsxwriter", "xl_pixel_width")], "catalog.py");
    }

    #[test]
    #[ignore = "requires staged mdurl and XlsxWriter and the Rust toolchain"]
    fn real_link_pipeline() {
        exercise_packages(&[("links", "encode")], "bench.py");
    }

    fn exercise_packages(packages: &[(&str, &str)], script: &str) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let projects = PathBuf::from(
            std::env::var_os("TURBO_BENCH_PROJECTS")
                .expect("stage benchmarks with benchmarks/prepare.py first"),
        );
        let parent = root.join("target").join(format!(
            "packages-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        fs::create_dir_all(&parent).unwrap();
        fs::copy(
            root.join("tests/fixtures/package_writer.py"),
            parent.join("package_writer.py"),
        )
        .unwrap();
        let python = if cfg!(windows) { "python" } else { "python3" };
        for &(project, expected) in packages {
            let crate::Action::Optimize(mut opts) = crate::Cli::parse_from([
                "turbo",
                "optimize",
                "--agent",
                "codex",
                "--max-candidates",
                if project == "links" { "2" } else { "1" },
                "--target",
                if project == "links" { "100" } else { "1.30" },
                "--rounds",
                "1",
                "--test",
                python,
                "check.py",
                "--",
                python,
                script,
            ])
            .action
            else {
                unreachable!()
            };
            opts.project = projects.join(project);
            opts.agent = Some("fixture".into());
            opts.cache = Some(parent.join("cache"));
            let run = parent.join(project);
            opts.out = Some(run.clone());
            let status = opts
                .run_with(&format!("{python} ../../../../package_writer.py"))
                .unwrap();
            let report: Outcome =
                serde_json::from_slice(&fs::read(run.join("report.json")).unwrap()).unwrap();
            for a in report.attempts.iter().filter(|a| a.retained()) {
                let info = a.cache.as_ref().unwrap();
                assert!(info.warning.is_none(), "{}", info.summary());
            }
            if project == "mdurl" {
                let warm = parent.join("warm-mdurl");
                let crate::Action::Optimize(mut reuse) = crate::Cli::parse_from([
                    "turbo",
                    "optimize",
                    "--cache-only",
                    "--cache",
                    "cache",
                    "--max-candidates",
                    "1",
                    "--test",
                    python,
                    "check.py",
                    "--",
                    python,
                    script,
                ])
                .action
                else {
                    unreachable!()
                };
                reuse.project = projects.join(project);
                reuse.out = Some(warm.clone());
                reuse.cache = Some(parent.join("cache"));
                assert_eq!(reuse.run().unwrap(), Decision::Accept);
                let reused: Outcome =
                    serde_json::from_slice(&fs::read(warm.join("report.json")).unwrap()).unwrap();
                let hit = &reused.attempts[0];
                assert!(hit.cache.as_ref().unwrap().hit && hit.native_verified);
                assert!(!warm.join("build").exists());
                assert!(!warm.join("logs-01/go.log").exists());
            }
            if project == "links" {
                for name in ["encode", "xl_pixel_width"] {
                    assert!(
                        report
                            .attempts
                            .iter()
                            .any(|a| a.retained() && a.candidate.name == name)
                    );
                }
            } else if expected.is_empty() {
                assert_eq!(status, Decision::Inconclusive);
                assert!(report.attempts.is_empty());
            } else {
                assert_eq!(status, Decision::Accept);
                let attempt = &report.attempts[0];
                assert_eq!(attempt.candidate.name, expected);
                assert_eq!(attempt.candidate.review.samples.len(), 2);
                assert!(attempt.native_verified);
            }
        }
    }

    #[test]
    #[ignore = "uses Rust Anything 6.5.0, Python, and the Rust build toolchain"]
    fn real_pipeline_preserves_the_first_port_through_a_rejected_second_port() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let name = format!(
            "pipeline-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        );
        let parent = root.join("target").join(name);
        fs::create_dir_all(&parent).unwrap();
        fs::copy(
            root.join("tests/fixtures/port_writer.py"),
            parent.join("port_writer.py"),
        )
        .unwrap();
        let python = if cfg!(windows) { "python" } else { "python3" };
        let crate::Action::Optimize(mut opts) = crate::Cli::parse_from([
            "turbo", "optimize", "--agent", "codex", "--rounds", "1", "--target", "9", "--test",
            python, "check.py", "--", python, "bench.py",
        ])
        .action
        else {
            unreachable!()
        };
        opts.agent = Some("fixture".into());
        opts.project = root.join("examples/pipeline");
        let run = parent.join("run");
        opts.out = Some(run.clone());
        let status = opts
            .run_with(&format!("{python} ../../../../port_writer.py"))
            .unwrap();
        assert_eq!(status, Decision::Accept);
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(run.join("report.json")).unwrap()).unwrap();
        let steps = report["attempts"].as_array().unwrap();
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0]["decision"], "accept");
        assert_eq!(steps[1]["decision"], "reject");
        assert_eq!(steps[1]["candidate"]["name"], "count_digits");
        assert_eq!(steps[2]["decision"], "accept");
        assert_eq!(steps[2]["reference"], steps[0]["trial"]);
        assert_eq!(report["selected"], steps[2]["trial"]);
        assert!(run.join("logs-02/profile.json").exists());
        assert!(!run.join("trial-03/rust/count-digits-rs").exists());
        assert!(run.join("trial-03/rust/count-vowels-rs/python").is_dir());
        assert!(run.join("trial-03/rust/count-spaces-rs/python").is_dir());
        assert_eq!(report["stop_reason"], "candidate_limit");
    }
}
