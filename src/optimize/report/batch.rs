//! Post-process a retained port in a new run. Both scalar and original
//! comparisons must accept before the batch can become the checkpoint.
use super::*;
use crate::workspace::Checkpoint;
use serde_json::{Value, json};
mod artifact;
pub(in crate::optimize) use artifact::{import, import_automatic};
mod owned;
mod pipeline;
mod tune;
pub(in crate::optimize) use tune::Size;

#[derive(Args)]
pub struct Options {
    /// Trusted saved run with a retained Rust port.
    path: PathBuf,
    /// Fresh sibling directory for the standalone batch run.
    #[arg(long)]
    out: PathBuf,
    /// Reuse and store verified native builds and automatic size screenings.
    #[arg(long)]
    cache: Option<PathBuf>,
    /// Require a cached native build. Never compile or populate the cache.
    #[arg(long, requires = "cache")]
    cache_only: bool,
    /// Tune chunk size locally (auto), or pin 3 through 65536 inputs.
    #[arg(long, default_value = "auto")]
    size: Size,
    /// Use the engine's two-call batch binding without conversion optimizations.
    #[arg(long)]
    standard: bool,
    /// Retained function or Class.method. Defaults to the last accepted port.
    #[arg(long)]
    function: Option<String>,
    /// Repeat the original project test if one was configured.
    #[arg(long,num_args=1..,value_name="ARG")]
    test: Vec<OsString>,
    /// Hard limit per Rust Anything invocation, including generation and builds.
    #[arg(long,default_value_t=900,value_parser=clap::value_parser!(u64).range(1..=86400))]
    engine_timeout: u64,
    /// Per invocation limit for project tests, audit and timing.
    #[arg(long,default_value_t=60,value_parser=clap::value_parser!(u64).range(1..=86400))]
    timeout: u64,
    #[arg(long)]
    json: bool,
    /// Explicitly supply the original Python interpreter, script and arguments.
    #[arg(last=true,required=true,num_args=2..)]
    command: Vec<OsString>,
}

#[derive(Serialize, Deserialize)]
pub struct Evidence {
    pub original: PathBuf,
    #[serde(default = "first_pass")]
    pub pass: u32,
    #[serde(default)]
    pipeline: bool,
    #[serde(default)]
    lines: Vec<usize>,
    #[serde(default)]
    tail: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache: Option<artifact::Reuse>,
    pub symbol: String,
    #[serde(default)]
    pub stages: Vec<String>,
    #[serde(default)]
    pub downstream: Option<String>,
    #[serde(default)]
    reference_batch: bool,
    function: String,
    size: u32,
    #[serde(default)]
    tuning: Vec<tune::Sample>,
    #[serde(default)]
    owned: bool,
    #[serde(default)]
    utf8: bool,
    #[serde(default)]
    pub transferred: Option<u64>,
    line: Option<usize>,
    pub calls: u64,
    pub items: u64,
    replayed: u64,
    gate_passed: bool,
    incremental: Option<Report>,
    pub overall: Option<Report>,
    decision: Decision,
    reason: String,
    elapsed_ms: u128,
}

fn first_pass() -> u32 {
    1
}

fn runtime_file(pass: u32) -> String {
    if pass == 1 {
        "_turbo_batch.py".into()
    } else {
        format!("_turbo_batch_{pass}.py")
    }
}

fn stage_name(pass: u32, pipeline: bool) -> String {
    let kind = if pipeline { "pipeline" } else { "batch" };
    if pass == 1 {
        kind.into()
    } else {
        format!("{kind}-{pass}")
    }
}

#[cfg(test)]
mod integration;

impl Evidence {
    fn new(
        original: PathBuf,
        pass: u32,
        pipeline: bool,
        reference_batch: bool,
        size: Size,
    ) -> Self {
        Self {
            original,
            pass,
            pipeline,
            lines: vec![],
            tail: vec![],
            cache: None,
            symbol: String::new(),
            function: String::new(),
            stages: Vec::new(),
            downstream: None,
            reference_batch,
            size: match size {
                Size::Auto => 256,
                Size::Fixed(n) => n,
            },
            tuning: vec![],
            owned: false,
            utf8: false,
            transferred: None,
            line: None,
            calls: 0,
            items: 0,
            replayed: 0,
            gate_passed: false,
            incremental: None,
            overall: None,
            decision: Decision::Inconclusive,
            reason: String::new(),
            elapsed_ms: 0,
        }
    }

    pub(in crate::optimize) fn planned(&self) -> bool {
        self.line.is_some()
    }
    pub(in crate::optimize) fn measured(&self) -> bool {
        artifact::measured(self)
    }

    pub(in crate::optimize) fn accepted_in(&self, run: &Outcome) -> bool {
        if self.is_pipeline() {
            self.verified_pipeline(run)
        } else {
            self.retained()
        }
    }

    pub(in crate::optimize) fn is_pipeline(&self) -> bool {
        self.pipeline || !self.stages.is_empty()
    }

    pub(in crate::optimize) fn trial_name(&self) -> String {
        format!("{}-trial", stage_name(self.pass, self.is_pipeline()))
    }
    fn folded(&self) -> impl Iterator<Item = &String> {
        self.downstream.iter().chain(&self.tail)
    }
    pub(super) fn covers(&self, name: &str) -> bool {
        self.symbol == name || self.folded().any(|s| s == name)
    }
    pub(super) fn check_counts(
        &self,
        trial: &Path,
        command: &[OsString],
        timeout: Duration,
    ) -> Result<()> {
        let counts = audit(trial, command, timeout, self)?;
        ensure!(
            (counts.calls, counts.items) == (self.calls, self.items)
                && self.transferred.is_none_or(|t| t == counts.transferred),
            "native execution counts changed for {}",
            self.symbol
        );
        Ok(())
    }

    pub fn native_calls(&self) -> u64 {
        self.calls.saturating_mul(if self.owned { 1 } else { 2 })
    }

    pub fn tuning_table(&self) -> String {
        if self.tuning.is_empty() {
            return String::new();
        }
        let mut table = if self
            .cache
            .as_ref()
            .and_then(|s| s.tuning.as_ref())
            .is_some_and(|t| t.hit)
        {
            String::from("Screening measurements from the cache.\n\n")
        } else {
            String::new()
        };
        table.push_str("| Chunk size | Screening median |\n| ---: | ---: |\n");
        for sample in &self.tuning {
            let timing = sample
                .median()
                .map_or_else(|| "Failed".into(), |t| format!("{:.2} ms", ms(t)));
            table.push_str(&format!("| {} | {} |\n", sample.size, timing));
        }
        table
    }

    pub fn retained(&self) -> bool {
        self.decision == Decision::Accept
            && self.gate_passed
            && self.items > self.native_calls()
            && self
                .transferred
                .is_none_or(|n| n >= self.calls && n <= self.items)
            && (self.tuning.is_empty() || tune::fastest(&self.tuning) == Some(self.size))
            && self.calls > 0
            && self
                .incremental
                .as_ref()
                .is_some_and(|r| r.decision == Decision::Accept)
            && self
                .overall
                .as_ref()
                .is_some_and(|r| r.decision == Decision::Accept)
    }
    pub(in crate::optimize) fn verified_pipeline(&self, run: &Outcome) -> bool {
        let includes = |name: &str| {
            run.attempts.iter().any(|a| {
                a.retained()
                    && a.native_verified
                    && a.port.as_ref().is_some_and(|p| p.pick.function == name)
            })
        };
        self.retained()
            && self.owned
            && self.replayed > 0
            && self.stages.len() >= 2
            && self.stages[0] == self.function
            && self.transferred == Some(self.items)
            && includes(&self.symbol)
            && (self.tail.is_empty() || self.downstream.is_some())
            && self
                .folded()
                .enumerate()
                .all(|(i, name)| self.stages.get(i + 1) == Some(name) && includes(name))
    }

    pub fn summary(&self) -> String {
        let mut text = format!(
            "{} · this stage {}",
            self.result_summary(),
            duration(self.elapsed_ms)
        );
        if !self.lines.is_empty() {
            text.push_str(&format!(" · driver lines {:?}", self.lines));
        }
        if let Some(state) = &self.cache {
            text.push_str(" · ");
            text.push_str(&state.summary());
        }
        text
    }

    fn result_summary(&self) -> String {
        if self.calls == 0 {
            return format!("{} · {:?} · {}", self.function, self.decision, self.reason);
        }
        let comparison = self
            .incremental
            .as_ref()
            .and_then(|r| r.rounds.last())
            .map_or_else(
                || "no paired measurement".to_owned(),
                |r| {
                    format!(
                        "{} {:.2} ms → {} {:.2} ms ({:.2}x, {}/{} wins)",
                        if self.pass > 1 {
                            "checkpoint"
                        } else if self.reference_batch {
                            "batch"
                        } else {
                            "scalar"
                        },
                        ms(r.baseline_median_ns),
                        if self.stages.is_empty() {
                            "batch"
                        } else {
                            "pipeline"
                        },
                        ms(r.candidate_median_ns),
                        r.speedup,
                        r.wins,
                        r.pairs.len()
                    )
                },
            );
        format!(
            "{} · {} chunk size {} · {} · {} items ({} transferred) in {} batches ({} native calls) · {} · {:?} · {}",
            if self.stages.is_empty() {
                self.function.clone()
            } else {
                self.stages.join(" → ")
            },
            if self.tuning.is_empty() {
                "fixed"
            } else {
                "tuned"
            },
            self.size,
            if self.utf8 {
                "owned strings to UTF-8 bytes"
            } else if self.owned {
                "owned strings"
            } else {
                "standard"
            },
            self.items,
            self.transferred.unwrap_or(self.items),
            self.calls,
            self.native_calls(),
            comparison,
            self.decision,
            self.reason
        )
    }
}

#[derive(Deserialize)]
struct Plan {
    line: usize,
    lines: Vec<usize>,
    source: String,
    config: Value,
    parameter: String,
}

#[derive(Default)]
pub(super) struct Audit {
    pub calls: u64,
    pub items: u64,
    pub transferred: u64,
    peak: u64,
}

pub(super) fn audit(
    trial: &Path,
    argv: &[OsString],
    timeout: Duration,
    evidence: &Evidence,
) -> Result<Audit> {
    let mut cmd = Command::new(&argv[0]);
    engine::environment(&mut cmd, &argv[0]);
    cmd.args(&argv[1..])
        .env("RUST_ANYTHING_MODE", "new")
        .env("_RUST_TURBO_BATCH_AUDIT", evidence.pass.to_string());
    let result = runner::run(cmd, trial, timeout)?;
    ensure!(
        result.status.success(),
        "batch audit failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    parse_audit(&result.stderr, evidence.lines.len().max(1))
}

fn parse_audit(stderr: &[u8], sites: usize) -> Result<Audit> {
    let mut totals = Audit::default();
    let mut seen = vec![false; sites];
    for line in String::from_utf8_lossy(stderr).lines() {
        if let Some(raw) = line.strip_prefix("TURBO_BATCH ") {
            let fields = raw
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<Vec<u64>, _>>()?;
            let (calls, items, transferred, peak, site) = match fields.as_slice() {
                [c, n] => (*c, *n, *n, 0, 0), // Phase 7 exports
                [c, n, t, p] => (*c, *n, *t, *p, 0),
                [c, n, t, p, i] => (*c, *n, *t, *p, *i),
                _ => anyhow::bail!("invalid batch audit"),
            };
            ensure!(
                calls <= transferred && transferred <= items,
                "invalid batch counts"
            );
            if calls > 0 {
                *seen
                    .get_mut(usize::try_from(site)?)
                    .context("unknown native site")? = true;
            }
            totals.calls = totals
                .calls
                .checked_add(calls)
                .context("batch count overflow")?;
            totals.items = totals
                .items
                .checked_add(items)
                .context("item count overflow")?;
            totals.transferred = totals
                .transferred
                .checked_add(transferred)
                .context("transfer count overflow")?;
            totals.peak = totals.peak.max(peak);
        }
    }
    ensure!(
        totals.calls > 0 && totals.items > totals.calls,
        "no native call reduction"
    );
    ensure!(
        seen.into_iter().all(|s| s),
        "an optimized site was never exercised"
    );
    Ok(totals)
}

impl Options {
    pub fn run(mut self, pipeline: bool) -> Result<Decision> {
        let started = Instant::now();
        let (original, _, mut run) = load(&self.path)?;
        ensure!(
            run.automation
                .as_ref()
                .is_none_or(|a| a.additional.is_empty())
                && run.pipeline.is_none()
                && (pipeline || run.batch.is_none()),
            "use a scalar run for batch, or a scalar or batch run for pipeline"
        );
        run.check_saved(&original)?;
        let previous = run
            .selected
            .file_name()
            .context("missing previous checkpoint")?
            .to_string_lossy()
            .into_owned();
        run.automation = None;
        let result = self.stage(pipeline, original, &mut run, started, None);
        // Failures before trial preparation have no new evidence to save.
        let evidence = if pipeline { &run.pipeline } else { &run.batch };
        if evidence.is_none() {
            return result;
        }
        run.run = std::path::absolute(&self.out)?;
        let measured = evidence
            .as_ref()
            .filter(|b| artifact::measured(b))
            .map(Evidence::trial_name);
        run.schema = integrity::SCHEMA.into();
        run.checkpoints.clear();
        run.record("baseline")?;
        run.record(&previous)?;
        if let Some(name) = measured {
            run.record(&name)?;
        }
        run.turbo_version = env!("CARGO_PKG_VERSION").into();
        let total = Duration::from_millis(run.elapsed_ms as u64) + started.elapsed();
        let saved = run.persist(total)?;
        if self.json {
            println!("{saved}");
        } else {
            run.print_summary();
        }
        result
    }

    pub(in crate::optimize) fn has_candidates(run: &Outcome) -> bool {
        run.attempts.iter().any(|a| {
            a.retained()
                && a.port.as_ref().is_some_and(|p| {
                    !run.local().any(|b| {
                        b.planned()
                            && (b.symbol == p.pick.function
                                || b.retained() && b.covers(&p.pick.function))
                    })
                })
        })
    }

    // Automatic trials use the same engine and measurements as standalone commands.
    // Keep disposable copies of both references in a separate stage directory.
    pub(in crate::optimize) fn automatic(
        options: &crate::optimize::Options,
        run: &mut Outcome,
        pipeline: bool,
        size: Size,
        pass: u32,
    ) -> Result<()> {
        let mut stage = Self {
            path: run.run.clone(),
            out: run.run.join(format!("logs-{}", stage_name(pass, pipeline))),
            cache: options.cache.clone(),
            cache_only: options.cache_only,
            size,
            standard: false,
            function: options.selection.function.clone(),
            test: options.test.clone(),
            engine_timeout: options.engine_timeout,
            timeout: options.timeout,
            json: false,
            command: options.command.clone(),
        };
        let original = crate::directory(&run.run)?;
        stage
            .stage(pipeline, original, run, Instant::now(), Some(pass))
            .map(|_| ())
    }

    fn stage(
        &mut self,
        pipeline: bool,
        original: PathBuf,
        run: &mut Outcome,
        started: Instant,
        slot: Option<u32>,
    ) -> Result<Decision> {
        let automatic = slot.is_some();
        let pass = slot.unwrap_or(1);
        ensure!(
            !pipeline || !self.standard,
            "pipeline requires the generated native binding"
        );
        let selected = run.checkpoint(&original)?;
        let base = crate::directory(&original.join("baseline"))?;
        ensure!(
            base.parent() == Some(original.as_path()),
            "baseline outside run"
        );
        let python = interpreter(&self.command[0])?;
        if self.test.first() == self.command.first() {
            self.test[0] = python.clone();
        }
        self.command[0] = python;
        let matches = |args: &[OsString], saved: &[String]| {
            args.iter()
                .map(|a| a.to_string_lossy())
                .eq(saved.iter().map(String::as_str))
        };
        ensure!(
            matches(&self.command, &run.command),
            "supply the original interpreter and workload"
        );
        ensure!(
            matches(&self.test, &run.test),
            "repeat the original --test command"
        );
        let script = Path::new(&self.command[1]);
        ensure!(
            relative(script) && script.components().count() == 1,
            "supply a root-level driver"
        );
        let ports = run.retained_ports()?;
        let active = run.active();
        let prior: Vec<_> = active.iter().copied().filter(|b| b.pass < pass).collect();
        let current = run
            .local()
            .find(|b| automatic && b.pass == pass && b.planned());
        let candidates: Vec<_> = run
            .attempts
            .iter()
            .rev()
            .filter(|a| {
                a.retained()
                    && a.port.as_ref().is_some_and(|p| {
                        current.is_none_or(|b| b.symbol == p.pick.function)
                            && !run.local().any(|b| {
                                b.pass < pass && b.planned() && b.symbol == p.pick.function
                            })
                            && !prior.iter().any(|b| b.covers(&p.pick.function))
                    })
                    && self
                        .function
                        .as_ref()
                        .is_none_or(|f| *f == a.candidate.name)
            })
            .collect();
        ensure!(!candidates.is_empty(), "requested port was not retained");
        let mut port_dirs = json!({});
        for p in &ports {
            if prior.iter().any(|b| b.covers(&p.pick.function)) {
                continue;
            }
            let dir =
                Path::new("rust").join(p.crate_dir.file_name().context("missing crate name")?);
            port_dirs[&p.pick.function] = json!(dir);
        }
        let root = std::path::absolute(&self.out)?;
        let parent = root
            .parent()
            .context("output needs a parent")?
            .canonicalize()?;
        if !automatic {
            ensure!(
                !parent.starts_with(&original),
                "output must be outside the saved run"
            );
        }
        fs::create_dir(&root).context("creating fresh batch directory")?;
        if let Some(path) = &self.cache {
            self.cache = Some(cache::directory(
                path,
                &[&original, &root.canonicalize()?],
                !self.cache_only,
            )?);
        }
        let scalar = root.join(selected.file_name().unwrap());
        let destination = if automatic { &run.run } else { &root };
        let trial = destination.join(format!("{}-trial", stage_name(pass, pipeline)));
        let baseline = root.join("baseline");
        let pristine = run.checked_path(&original, &base)?;
        let accepted = run.checked_path(&original, &selected)?;
        pristine.copy_to(&baseline)?;
        accepted.copy_to(&scalar)?;
        let previous_batch = active.iter().find(|b| b.pass == pass);
        if let Some(prev) = previous_batch {
            let source = source_before(&original, run, pass)?;
            run.checked_path(&original, &source)?.copy_to(&trial)?;
            prev.check_counts(&scalar, &self.command, Duration::from_secs(self.timeout))?;
        } else {
            accepted.copy_to(&trial)?;
        }
        let mut evidence = Evidence::new(
            original,
            pass,
            pipeline,
            previous_batch.is_some(),
            self.size,
        );
        let mut build_config = None;
        let result = (|| -> Result<()> {
            for attempt in candidates {
                let port = attempt.port.as_ref().context("missing port")?;
                evidence.symbol.clone_from(&port.pick.function);
                evidence.function.clone_from(&attempt.candidate.name);
                ensure!(relative(&attempt.candidate.file), "invalid candidate file");
                let dir = Path::new(
                    port_dirs[&evidence.symbol]
                        .as_str()
                        .context("missing port directory")?,
                );
                eprintln!(
                    "Trying {} for {} in {}",
                    if pipeline { "pipeline" } else { "batch" },
                    evidence.function,
                    root.display()
                );
                build_config = self.evaluate(
                    (&trial, &scalar, &baseline),
                    dir,
                    attempt,
                    &mut evidence,
                    pipeline.then_some(&port_dirs),
                    automatic,
                )?;
                if (!pipeline && !automatic) || evidence.line.is_some() {
                    break;
                }
            }
            Ok(())
        })()
        .and_then(|()| {
            if evidence.retained() {
                for b in &prior {
                    b.check_counts(&trial, &self.command, Duration::from_secs(self.timeout))?;
                }
                for other in ports {
                    if !evidence.covers(&other.pick.function)
                        && !prior.iter().any(|b| b.covers(&other.pick.function))
                    {
                        ensure!(
                            probe(
                                &trial,
                                &self.command,
                                None,
                                other,
                                Duration::from_secs(self.timeout)
                            )?,
                            "missing native call for {}",
                            other.pick.function
                        );
                    }
                }
            }
            Ok(())
        });
        // The two reference trees must remain safe to select, even after an error.
        pristine.verify(&baseline)?;
        accepted.verify(&scalar)?;
        if let Err(e) = &result {
            evidence.decision = Decision::Inconclusive;
            evidence.reason = format!("{e:#}");
        }
        ensure!(
            !pipeline || !evidence.retained() || evidence.verified_pipeline(run),
            "inconsistent native pipeline evidence"
        );
        if result.is_ok()
            && !self.cache_only
            && artifact::measured(&evidence)
            && let (Some(path), Some(config), Some(mut state)) =
                (&self.cache, build_config, evidence.cache.take())
        {
            if let Err(e) = artifact::save(path, &trial, &scalar, &config, &evidence, &mut state) {
                state.native.warning = Some(format!("could not store build: {e:#}"));
            }
            evidence.cache = Some(state);
        }
        evidence.elapsed_ms = started.elapsed().as_millis();
        if automatic && artifact::measured(&evidence) {
            run.record(&evidence.trial_name())?;
        }
        let decision = evidence.decision;
        run.selected = if evidence.retained() {
            run.speedup = evidence
                .overall
                .as_ref()
                .and_then(|r| r.rounds.last())
                .map(|r| r.speedup);
            trial
        } else if automatic {
            run.selected.clone()
        } else {
            scalar
        };
        if pass > 1 {
            run.automation.as_mut().unwrap().additional.push(evidence);
        } else if pipeline {
            run.stop_reason = Some(Stop::PipelineEvaluated);
            run.pipeline = Some(evidence);
        } else {
            run.stop_reason = Some(Stop::BatchEvaluated);
            run.batch = Some(evidence);
        }
        result.map(|()| decision)
    }

    fn evaluate(
        &self,
        paths: (&Path, &Path, &Path),
        dir: &Path,
        attempt: &Attempt,
        b: &mut Evidence,
        ports: Option<&Value>,
        automatic: bool,
    ) -> Result<Option<Value>> {
        let (trial, scalar, baseline) = paths;
        let timeout = Duration::from_secs(self.timeout);
        let python = &self.command[0];
        let driver = Path::new(&self.command[1]);
        let mut config = json!({"multiple":automatic,"symbol":b.symbol,"name":b.function,"file":attempt.candidate.file,
            "pipeline":ports.is_some(),"ports":ports,"crate":dir,"script":driver,"size":b.size,"standard":self.standard,"bridge":attempt.candidate.bridge});
        if b.pass > 1 {
            config["slot"] = json!(b.pass);
        }
        let mut cmd = Command::new(python);
        engine::environment(&mut cmd, python);
        cmd.args(["-I", "-c", include_str!("../../batch_plan.py")])
            .arg(config.to_string());
        let output = runner::run(cmd, trial, timeout)?;
        ensure!(
            output.status.success(),
            "batch planning failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout)?;
        if let Some(reason) = value["reason"].as_str() {
            b.reason = reason.into();
            return Ok(None);
        }
        let mut plan: Plan = serde_json::from_value(value)?;
        b.line = Some(plan.line);
        b.lines = plan.lines;
        if ports.is_some() {
            b.stages = serde_json::from_value(plan.config["stages"].clone())?;
            b.tail = plan.config["tail"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    s["symbol"]
                        .as_str()
                        .map(str::to_owned)
                        .context("missing tail symbol")
                })
                .collect::<Result<_>>()?;
            b.downstream = plan.config["next"]["symbol"].as_str().map(str::to_owned);
            ensure!(b.stages.len() >= 2, "expected multiple pipeline stages");
        }
        let port = attempt.port.as_ref().context("missing port")?;
        ensure!(
            probe(trial, &self.command, None, port, timeout)?,
            "scalar native call was not observed"
        );
        let version = runner::query("rust-anything", &["--version"])?;
        ensure!(
            version.status.success()
                && String::from_utf8_lossy(&version.stdout).trim() == engine::VERSION,
            "requires {}",
            engine::VERSION
        );
        let root = std::path::absolute(&self.out)?;
        let invoke = |verb: &str, args: &[&str]| -> Result<Value> {
            ensure!(!self.cache_only, "compilation disabled");
            let mut cmd = Command::new("rust-anything");
            engine::environment(&mut cmd, python);
            let log = root.join(format!("{verb}.log"));
            cmd.arg(verb)
                .arg(dir)
                .args(args)
                .env("CARGO_TARGET_DIR", root.join("build"));
            let result = runner::tool(
                cmd,
                trial,
                Duration::from_secs(self.engine_timeout),
                Some(&log),
            )
            .with_context(|| format!("rust-anything {verb} (see {})", log.display()))?;
            let stdout = root.join(format!("{verb}.out"));
            fs::write(&stdout, &result.stdout)?;
            ensure!(
                result.status.success(),
                "rust-anything {verb} failed (see {} and {})",
                log.display(),
                stdout.display()
            );
            if args.contains(&"--json") {
                Ok(serde_json::from_slice(&result.stdout)?)
            } else {
                Ok(Value::Null)
            }
        };
        let reused = if let Some(path) = &self.cache {
            b.cache = Some(artifact::identify(
                trial,
                baseline,
                &plan.config,
                &self.command,
                matches!(self.size, Size::Auto),
            )?);
            artifact::restore(path, trial, &plan.config, port.cases, b)?
        } else {
            false
        };
        if !reused && self.cache_only {
            b.reason = "No compatible cached native build. Compilation disabled.".into();
            return Ok(None);
        }
        if !reused {
            let spec = format!("{}:{}", b.symbol, plan.parameter);
            eprintln!(
                "Building and replaying native {} {spec}...",
                if ports.is_some() { "pipeline" } else { "batch" }
            );
            invoke("refresh", &["--batch", &spec])?;
            b.owned = !self.standard && owned::install(&trial.join(dir), &b.symbol, &plan.config)?;
            ensure!(ports.is_none() || b.owned, "unsupported pipeline signature");
            invoke("build", &[])?;
            let diff = invoke("diff", &["--json"])?;
            b.replayed = diff["passed"].as_u64().unwrap_or(0);
            ensure!(
                diff["schema"] == "rust-anything/diff@1"
                    && b.replayed > 0
                    && diff["failed"] == 0
                    && diff["total"] == b.replayed
                    && Some(b.replayed) == port.cases,
                "replay count mismatch"
            );
            let gate = invoke("gate", &["--json"])?;
            ensure!(
                gate["schema"] == "rust-anything/gate@1"
                    && gate["passed"] == true
                    && gate["failed"] == json!([]),
                "batch gate failed"
            );
            b.gate_passed = true;
        }
        plan.config["owned"] = json!(b.owned);
        if !b.owned {
            plan.config["dictionary"] = json!(false);
        }
        b.utf8 = b.owned && plan.config["utf8"] == true;
        for path in [Path::new("src/port.rs"), Path::new("cases.jsonl")] {
            ensure!(
                fs::read(trial.join(dir).join(path))? == fs::read(scalar.join(dir).join(path))?,
                "scalar source or recording changed"
            );
        }
        fs::File::create_new(trial.join(runtime_file(b.pass)))?;
        fs::write(trial.join(driver), plan.source)?;
        tune::write_runtime(trial, &plan.config, b.size)?;
        if let Some(size) = self.cache.as_ref().and_then(|p| artifact::screening(p, b)) {
            b.size = size;
            tune::write_runtime(trial, &plan.config, size)?;
        } else if matches!(self.size, Size::Auto) {
            let initial = Checkpoint::read(trial)?;
            let pilot = audit(trial, &self.command, timeout, b)?;
            let chosen = tune::select(
                trial,
                scalar,
                &plan.config,
                &self.command,
                timeout,
                &pilot,
                b,
            )?;
            tune::write_runtime(trial, &plan.config, b.size)?;
            initial.verify(trial)?;
            b.size = chosen;
            tune::write_runtime(trial, &plan.config, chosen)?;
            eprintln!("Selected {chosen} items per chunk.");
        }
        let prepared = Checkpoint::read(trial)?;
        eprintln!("Checking each result against the scalar function...");
        let counts = audit(trial, &self.command, timeout, b)?;
        b.calls = counts.calls;
        b.items = counts.items;
        b.transferred = Some(counts.transferred);
        ensure!(b.items > b.native_calls(), "no native call reduction");
        let compare = |base: &Path| {
            Comparison {
                baseline: base.into(),
                candidate: trial.into(),
                command: self.command.clone(),
                test: self.test.clone(),
                timeout,
                require_native: true,
            }
            .run()
        };
        eprintln!("Measuring against the previous checkpoint...");
        let step = b.incremental.insert(compare(scalar)?);
        b.decision = step.decision;
        b.reason = format!("Checkpoint comparison. {}", step.reason);
        if step.decision == Decision::Accept {
            eprintln!("Rechecking against the original Python workload...");
            let overall = b.overall.insert(compare(baseline)?);
            b.decision = overall.decision;
            b.reason = format!("Original comparison. {}", overall.reason);
        }
        prepared.verify(trial)?;
        Ok(Some(plan.config))
    }
}

fn source_before(root: &Path, run: &Outcome, pass: u32) -> Result<PathBuf> {
    let index = run
        .attempts
        .iter()
        .rposition(Attempt::retained)
        .context("missing scalar port")?;
    let name = run
        .active()
        .into_iter()
        .rev()
        .find(|b| b.pass < pass)
        .map_or_else(|| format!("trial-{:02}", index + 1), Evidence::trial_name);
    let path = crate::directory(&root.join(name))?;
    ensure!(path.parent() == Some(root), "invalid previous checkpoint");
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grouped_site_must_run() {
        let first = "TURBO_BATCH 3 120 79 45\n";
        assert!(parse_audit(first.as_bytes(), 1).is_ok());
        assert!(parse_audit(first.repeat(2).as_bytes(), 2).is_err());
        for (record, valid) in [
            ("0 0 0 0 1", false),
            ("2 50 50 83 2", false),
            ("2 50 50 83 1", true),
        ] {
            let result = parse_audit(format!("{first}TURBO_BATCH {record}").as_bytes(), 2);
            assert_eq!(result.is_ok(), valid);
            if let Ok(a) = result {
                assert_eq!((a.calls, a.items, a.transferred, a.peak), (5, 170, 129, 83));
            }
        }
    }
}
