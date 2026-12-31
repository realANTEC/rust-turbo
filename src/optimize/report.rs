//! Rendering a report never runs the saved command. Verification requires explicit argv.
use super::*;
use crate::acceptance::Round;
use std::fmt::Write;
pub mod batch;

#[derive(Args)]
pub struct Read {
    /// Run directory or report.json.
    path: PathBuf,
    /// Print the complete saved JSON.
    #[arg(long, conflicts_with = "markdown")]
    json: bool,
    /// Render a Markdown report to stdout.
    #[arg(long)]
    markdown: bool,
}

#[derive(Args)]
pub struct Verify {
    /// Trusted run directory. Recheck its last accepted trial.
    path: PathBuf,
    /// Repeat the saved project test, if configured.
    #[arg(long, num_args=1.., value_name="ARG")]
    test: Vec<OsString>,
    #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u64).range(1..=86400))]
    timeout: u64,
    /// Emit the new comparison as JSON. The original report stays unchanged.
    #[arg(long)]
    json: bool,
    /// Python and the same project-relative workload used in the run.
    #[arg(last=true, required=true, num_args=2..)]
    command: Vec<OsString>,
}

#[derive(Args)]
pub struct Export {
    /// Trusted run directory with an accepted checkpoint.
    path: PathBuf,
    /// New directory for project files and local Python extensions.
    #[arg(long)]
    out: PathBuf,
}

pub(super) fn load(path: &Path) -> Result<(PathBuf, String, Outcome)> {
    let file = if path.is_dir() {
        path.join("report.json")
    } else {
        path.to_owned()
    };
    let json = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let run: Outcome =
        serde_json::from_str(&json).context("expected a Rust Turbo multi-function run report")?;
    ensure!(
        run.schema.is_empty()
            || run.schema == "rust-turbo/run@1"
            || run.schema == integrity::SCHEMA,
        "unsupported report version"
    );
    ensure!(
        run.schema == integrity::SCHEMA || run.checkpoints.is_empty(),
        "checkpoint digests require the current report schema"
    );
    let root = file
        .canonicalize()?
        .parent()
        .context("missing run directory")?
        .to_owned();
    Ok((root, json, run))
}

fn ms(nanos: u64) -> f64 {
    nanos as f64 / 1e6
}

fn duration(millis: u128) -> String {
    if millis < 60000 {
        format!("{:.1}s", millis as f64 / 1000.)
    } else {
        format!("{}m {:02}s", millis / 60000, millis / 1000 % 60)
    }
}

fn cell(input: &str) -> String {
    input
        .replace(['\r', '\n'], " ")
        .replace('|', "&#124;")
        .replace('<', "&lt;")
        .replace('`', "&#96;")
}

fn performance(report: Option<&Report>) -> String {
    report
        .and_then(|r| r.rounds.last())
        .map_or_else(|| "—".to_owned(), |r| format!("{:.2}x", r.speedup))
}

impl Outcome {
    pub(super) fn local(&self) -> impl DoubleEndedIterator<Item = &batch::Evidence> {
        self.batch
            .iter()
            .chain(self.pipeline.iter())
            .chain(self.automation.iter().flat_map(|a| &a.additional))
    }

    // A successful fusion supersedes only its own pass's batch.
    fn active(&self) -> Vec<&batch::Evidence> {
        let mut active: Vec<&batch::Evidence> = Vec::new();
        for b in self.local().filter(|b| b.accepted_in(self)) {
            if active.last().is_some_and(|prev| prev.pass == b.pass) {
                active.pop();
            }
            active.push(b);
        }
        active
    }

    fn status(&self) -> &'static str {
        let active = self.active();
        if active.len() > 1 {
            return "Multiple native stages retained";
        }
        if let Some(b) = active.last() {
            return if b.stages.is_empty() {
                "Batch retained"
            } else {
                "Pipeline retained"
            };
        }
        if self.local().next().is_some() {
            return "Scalar checkpoint retained";
        }
        self.stop_reason
            .as_ref()
            .map_or("In progress or interrupted", Stop::description)
    }

    fn best_round(&self) -> Option<&Round> {
        if let Some(b) = self.active().last() {
            return b.overall.as_ref()?.rounds.last();
        }
        self.attempts
            .iter()
            .rev()
            .find(|a| a.retained())?
            .overall
            .as_ref()?
            .rounds
            .last()
    }

    pub(super) fn retained_ports(&self) -> Result<Vec<&Port>> {
        let ports = self
            .attempts
            .iter()
            .filter(|a| a.retained())
            .map(|a| {
                ensure!(a.native_verified, "missing native verification");
                let port = a.port.as_ref().context("missing port information")?;
                ensure!(
                    port.stage == "on" && relative(&port.pick.file),
                    "invalid port evidence"
                );
                Ok(port)
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(!ports.is_empty(), "no verified improvement was retained");
        Ok(ports)
    }

    // Resolve only sibling directories at the actual report location, even after a move.
    pub(super) fn checkpoint(&self, root: &Path) -> Result<PathBuf> {
        let index = self
            .attempts
            .iter()
            .rposition(|a| a.retained())
            .context("no accepted checkpoint in this run")?;
        let name = if let Some(b) = self.active().last() {
            b.trial_name()
        } else {
            format!("trial-{:02}", index + 1)
        };
        ensure!(
            self.selected.file_name() == Some(name.as_ref()),
            "report selection disagrees with accepted attempts"
        );
        let path = crate::directory(&root.join(&name))?;
        ensure!(
            path.parent() == Some(root),
            "checkpoint outside run directory"
        );
        Ok(path)
    }

    pub(super) fn print_summary(&self) {
        println!(
            "\nRust Turbo    {}    {}",
            self.status(),
            duration(self.elapsed_ms)
        );
        if let Some(r) = self.best_round() {
            println!(
                "{:.2}x overall    {:.2} ms -> {:.2} ms    {:.1}% saved    target {:.2}x",
                r.speedup,
                ms(r.baseline_median_ns),
                ms(r.candidate_median_ns),
                r.saving_percent,
                self.target
            );
        } else {
            println!("Original retained    target {:.2}x", self.target);
        }
        if let Some(auto) = &self.automation {
            println!(
                "Selected stage    {}    scalar search {} ({})",
                auto.selected_stage,
                duration(auto.scalar_ms),
                auto.scalar_stop.description()
            );
            if auto.max_passes > 0 {
                println!(
                    "Local passes    {}/{}    Active groups    {}",
                    auto.passes,
                    auto.max_passes,
                    self.active().len()
                );
            }
            for note in &auto.notes {
                println!("{note}");
            }
            if let Some(path) = &auto.exported {
                println!("Export    {}", path.display());
            }
        }
        for (label, stage) in [("Batch", &self.batch), ("Pipeline", &self.pipeline)] {
            if let Some(b) = stage {
                println!("\n{label}    {}", b.summary());
            }
        }
        if let Some(auto) = &self.automation {
            for stage in &auto.additional {
                println!(
                    "\nPass {} {}    {}",
                    stage.pass,
                    if stage.is_pipeline() {
                        "pipeline"
                    } else {
                        "batch"
                    },
                    stage.summary()
                );
            }
        }
        if !self.attempts.is_empty() {
            println!(
                "\n  {:<14} {:>9} {:>10}   Function",
                "Decision", "Step", "Overall"
            );
            for a in &self.attempts {
                println!(
                    "  {:<14} {:>9} {:>10}   {}",
                    format!("{:?}", a.decision),
                    performance(a.incremental.as_ref()),
                    performance(a.overall.as_ref()),
                    a.candidate.name
                );
                if let Some(info) = &a.cache {
                    println!("    Cache {}", info.summary());
                }
                if a.candidate.class == "experimental" && !a.candidate.review.reason.is_empty() {
                    println!("    Experimental · {}", a.candidate.review.summary());
                }
                if !a.retained() {
                    println!("    {}", a.reason);
                }
            }
        } else if let Some(p) = self.profiles.last() {
            plan::display(p);
        }
        if let Some(err) = &self.error {
            println!("Error     {err}");
        }
        println!("\nSelected  {}", self.selected.display());
        println!("Run       {}", self.run.display());
    }

    fn markdown(&self) -> Result<String> {
        let mut s = format!("# Rust Turbo · {}\n\n", self.status());
        if let Some(r) = self.best_round() {
            writeln!(
                s,
                "**{:.2}× overall** · {:.2} ms → {:.2} ms · {:.2}% less time · {} of {} pairs won\n",
                r.speedup,
                ms(r.baseline_median_ns),
                ms(r.candidate_median_ns),
                r.saving_percent,
                r.wins,
                r.pairs.len()
            )?;
            let saved = ms(r.baseline_median_ns) - ms(r.candidate_median_ns);
            if saved > 0. && self.elapsed_ms > 0 {
                writeln!(
                    s,
                    "At this median saving, roughly {:.0} identical runs would recover the elapsed optimization time. This estimate excludes future rebuilds and agent fees.\n",
                    (self.elapsed_ms as f64 / saved).ceil()
                )?;
            }
        } else {
            s.push_str("No verified gain retained. Use the original.\n\n");
        }
        writeln!(
            s,
            "Target **{:.2}×** · {} of {} candidates tried · {} elapsed\n",
            self.target,
            self.attempts.len(),
            self.max_candidates,
            duration(self.elapsed_ms)
        )?;
        writeln!(
            s,
            "Selected directory    `{}`\n\nWorkload arguments    `{}`\n",
            cell(&self.selected.display().to_string()),
            cell(&serde_json::to_string(&self.command)?)
        )?;
        if !self.platform.is_empty() {
            writeln!(
                s,
                "{} · {} · Turbo {} · {} · {}\n",
                self.platform,
                self.python_version,
                self.turbo_version,
                self.engine_version,
                self.agent
            )?;
        }
        if let Some(model) = &self.model_override {
            writeln!(s, "Model override    `{}`\n", cell(model))?;
        }
        if self.allow_experimental {
            writeln!(
                s,
                "Experimental selection enabled for `{}`.\n",
                cell(self.function.as_deref().unwrap_or_default())
            )?;
        }
        if !self.test.is_empty() {
            writeln!(
                s,
                "Project test    `{}`\n",
                cell(&serde_json::to_string(&self.test)?)
            )?;
            if self.best_round().is_some() {
                s.push_str("The test passed on the original and selected versions. Both output streams matched during measurement.\n\n");
            }
        }
        if !self.checkpoints.is_empty() {
            writeln!(
                s,
                "Checkpoint digests saved for {} snapshots. Use `turbo check` to validate the run without executing it.\n",
                self.checkpoints.len()
            )?;
        }
        if let Some(err) = &self.error {
            writeln!(s, "**Run error**  {}\n", cell(err))?;
        }
        if self.stop_reason.is_none() {
            s.push_str(
                "Only completed decisions are recorded. A newer trial may be unfinished.\n\n",
            );
        }
        if let Some(auto) = &self.automation {
            writeln!(
                s,
                "## Automatic optimization\n\nSelected stage **{}** · scalar search {} · {}\n",
                cell(&auto.selected_stage),
                duration(auto.scalar_ms),
                auto.scalar_stop.description()
            )?;
            if auto.max_passes > 0 {
                writeln!(
                    s,
                    "Local passes **{} of {}** · active groups **{}**\n",
                    auto.passes,
                    auto.max_passes,
                    self.active().len()
                )?;
            }
            for note in &auto.notes {
                writeln!(s, "- {}", cell(note))?;
            }
            if let Some(path) = &auto.exported {
                writeln!(s, "\nExport    `{}`", cell(&path.display().to_string()))?;
            }
            s.push('\n');
        }
        if let Some(p) = &self.pipeline {
            writeln!(
                s,
                "## Native pipeline\n\n{}\n\n{}\nReference run    `{}`\n",
                cell(&p.summary()),
                p.tuning_table(),
                cell(&p.original.display().to_string())
            )?;
        }
        if let Some(b) = &self.batch {
            writeln!(
                s,
                "## Native batching\n\n{}\n\n{}",
                cell(&b.summary()),
                b.tuning_table()
            )?;
            writeln!(
                s,
                "Scalar run    `{}`\n",
                cell(&b.original.display().to_string())
            )?;
        }
        if let Some(auto) = &self.automation {
            for stage in &auto.additional {
                writeln!(
                    s,
                    "## Pass {} · {}\n\n{}\n\n{}",
                    stage.pass,
                    if stage.is_pipeline() {
                        "Pipeline"
                    } else {
                        "Batch"
                    },
                    cell(&stage.summary()),
                    stage.tuning_table()
                )?;
            }
        }
        if !self.attempts.is_empty() {
            s.push_str("## Decisions\n\n| Function | Result | Replay | Step | Overall | Elapsed |\n| --- | --- | ---: | ---: | ---: | ---: |\n");
            for a in &self.attempts {
                let matched = a
                    .port
                    .as_ref()
                    .and_then(|p| Some(format!("{}/{}", p.matched?, p.cases?)))
                    .unwrap_or_else(|| "—".into());
                writeln!(
                    s,
                    "| `{}` | {:?} | {} | {} | {} | {} |",
                    cell(&a.candidate.name),
                    a.decision,
                    matched,
                    performance(a.incremental.as_ref()),
                    performance(a.overall.as_ref()),
                    duration(a.elapsed_ms)
                )?;
            }
            s.push_str("\nStep compares with the previous checkpoint. Overall compares with the original. Only accepted rows contribute to the selected result.\n\n");
            if self
                .attempts
                .iter()
                .any(|a| a.cache.as_ref().is_some_and(|c| c.hit))
            {
                s.push_str("Replay counts for cache hits come from the original port. Native calls and timing decisions are checked again in this run.\n\n");
            }
            for (i, a) in self.attempts.iter().enumerate() {
                let log = if a.port.is_some()
                    && !a.cache.as_ref().is_some_and(|c| c.hit)
                    && self.batch.is_none()
                    && self.pipeline.is_none()
                {
                    format!(" ([engine log](logs-{:02}/go.log))", i + 1)
                } else {
                    String::new()
                };
                writeln!(
                    s,
                    "- **{}** in `{}` — {}{}",
                    cell(&a.candidate.name),
                    cell(&a.candidate.file.display().to_string()),
                    cell(&a.reason),
                    log
                )?;
                if let Some(info) = &a.cache {
                    writeln!(s, "  - Cache {}", cell(&info.summary()))?;
                }
                if let Some(bridge) = &a.candidate.bridge {
                    writeln!(
                        s,
                        "  - {} · module `{}.py`",
                        cell(&a.candidate.why),
                        cell(&bridge.symbol)
                    )?;
                }
                if !a.candidate.review.reason.is_empty() {
                    writeln!(
                        s,
                        "  - {} · {}",
                        cell(&a.candidate.class),
                        cell(&a.candidate.review.summary())
                    )?;
                }
            }
        }
        if let Some(r) = self.best_round() {
            s.push_str("\n## Selected workload timings\n\n| Pair | Original (ms) | Selected (ms) |\n| ---: | ---: | ---: |\n");
            for (i, pair) in r.pairs.iter().enumerate() {
                writeln!(
                    s,
                    "| {} | {:.3} | {:.3} |",
                    i + 1,
                    ms(pair.baseline_ns),
                    ms(pair.candidate_ns)
                )?;
            }
            writeln!(
                s,
                "\nBaseline median absolute deviation was {:.2}%.",
                r.baseline_mad_percent
            )?;
        }
        if let Some(p) = self.profiles.last() {
            writeln!(s, "\n## Last profile\n")?;
            if let Some(mode) = p.discovery {
                writeln!(
                    s,
                    "Discovery mode    `{}`\n",
                    match mode {
                        crate::discovery::Mode::Auto => "auto",
                        crate::discovery::Mode::RecommendedOnly => "recommended-only",
                    }
                )?;
            }
            for c in &p.candidates {
                writeln!(
                    s,
                    "- `{}` ({}) — {}",
                    cell(&c.name),
                    cell(&c.class),
                    cell(&c.why)
                )?;
                if !c.review.reason.is_empty() {
                    let label = c
                        .review
                        .rank
                        .map_or_else(|| "Skipped".into(), |r| format!("Rank {r}"));
                    writeln!(s, "  - **{label}** · {}", cell(&c.review.summary()))?;
                }
            }
            if p.next(|_| true).is_none() {
                for why in p.excluded() {
                    writeln!(s, "- {}", cell(&why))?;
                }
            }
            writeln!(s, "\n{}", cell(p.context()))?;
        }
        s.push_str("\n[Raw measurements and run settings](report.json)\n");
        Ok(s)
    }

    pub(super) fn write_markdown(&self) -> Result<()> {
        crate::workspace::replace_file(&self.run.join("report.md"), self.markdown()?.as_bytes())
    }
}

impl Read {
    pub fn run(self) -> Result<()> {
        let (_, json, run) = load(&self.path)?;
        if self.json {
            println!("{json}");
        } else if self.markdown {
            print!("{}", run.markdown()?);
        } else {
            run.print_summary();
        }
        Ok(())
    }
}

impl Verify {
    pub fn run(mut self) -> Result<Decision> {
        let (root, _, run) = load(&self.path)?;
        let trial = run.checkpoint(&root)?;
        let baseline = crate::directory(&root.join("baseline"))?;
        ensure!(
            baseline.parent() == Some(root.as_path()),
            "baseline outside run directory"
        );
        let original = run.checked(&root, "baseline")?;
        let accepted = run.checked_path(&root, &trial)?;
        let python = interpreter(&self.command[0])?;
        if self.test.first() == self.command.first() {
            self.test[0] = python.clone();
        }
        self.command[0] = python;
        ensure!(
            self.command
                .iter()
                .map(|s| s.to_string_lossy())
                .eq(run.command.iter().map(String::as_str)),
            "supply the same interpreter, script and arguments as the saved run"
        );
        ensure!(
            self.test
                .iter()
                .map(|s| s.to_string_lossy())
                .eq(run.test.iter().map(String::as_str)),
            "repeat the original --test command"
        );
        let scratch = crate::workspace::Scratch::new(&root)?;
        let baseline = scratch.path().join("baseline");
        let trial = scratch.path().join(trial.file_name().unwrap());
        original.copy_to(&baseline)?;
        accepted.copy_to(&trial)?;
        let timeout = Duration::from_secs(self.timeout);
        let active = run.active();
        for b in &active {
            b.check_counts(&trial, &self.command, timeout)?;
        }
        for port in run.retained_ports()? {
            if active.iter().any(|b| b.covers(&port.pick.function)) {
                continue;
            }
            ensure!(
                probe(&trial, &self.command, None, port, timeout)?,
                "native call not observed for {}",
                port.pick.function
            );
        }
        let comparison = Comparison {
            baseline,
            candidate: trial,
            command: self.command,
            test: self.test,
            timeout,
            require_native: true,
        };
        let report = comparison.run()?;
        original.verify(&comparison.baseline)?;
        accepted.verify(&comparison.candidate)?;
        if self.json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            crate::print_report(&report);
        }
        Ok(report.decision)
    }
}

impl Export {
    pub fn run(self) -> Result<()> {
        let (root, _, run) = load(&self.path)?;
        let dest = std::path::absolute(self.out)?;
        let count = export_selected(&run, &root, &dest)?;
        println!(
            "Exported {} native package(s) to {}. Use the same Python environment.",
            count,
            dest.display()
        );
        Ok(())
    }
}

pub(super) fn export_selected(run: &Outcome, root: &Path, dest: &Path) -> Result<usize> {
    if run.automation.is_some() && !run.attempts.iter().any(Attempt::retained) {
        let baseline = crate::directory(&root.join("baseline"))?;
        ensure!(
            baseline.parent() == Some(root) && run.selected.file_name() == baseline.file_name(),
            "invalid baseline selection"
        );
        crate::workspace::export(run.checked(root, "baseline")?, root, dest, &[])?;
        return Ok(0);
    }
    let selected = run.checkpoint(root)?;
    let mut packages = Vec::new();
    for port in run.retained_ports()? {
        let name = port.crate_dir.file_name().context("missing crate name")?;
        packages.push(Path::new("rust").join(name).join("python"));
    }
    crate::workspace::export(run.checked_path(root, &selected)?, root, dest, &packages)?;
    Ok(packages.len())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn only_accepted_passes_advance_the_selection() {
        let mut run = crate::optimize::tests::plan();
        let stage = |pass, name: &str, decision: &str| {
            let accepted = json!({"decision":"accept","reason":"","rounds":[]});
            serde_json::from_value(json!({
                "original":"saved","symbol":name,"function":name,"size":32,
                "calls":2,"items":53,"transferred":53,"replayed":10,"gate_passed":true,
                "incremental":accepted,"overall":accepted,"decision":decision,
                "reason":"","elapsed_ms":10,"pass":pass,"line":2
            }))
            .unwrap()
        };
        run.batch = Some(stage(1, "a", "accept"));
        run.automation = Some(
            serde_json::from_value(json!({"scalar_stop":"target_reached",
            "selected_stage":"batch","scalar_ms":1,"notes":[]}))
            .unwrap(),
        );
        let additional = &mut run.automation.as_mut().unwrap().additional;
        additional.push(stage(2, "b", "reject"));
        assert_eq!(run.active().last().unwrap().trial_name(), "batch-trial");
        run.automation
            .as_mut()
            .unwrap()
            .additional
            .push(stage(3, "c", "accept"));
        let active = run.active();
        assert_eq!(active.len(), 2);
        assert!(active[0].covers("a"));
        assert_eq!(active[1].trial_name(), "batch-3-trial");
        assert!(!active.iter().any(|b| b.covers("b")));
    }
}
