//! Replan disjoint driver rewrites against the latest verified checkpoint.
use super::*;
use crate::workspace::Checkpoint;
use report::batch::{Options as Stage, Size};
#[cfg(test)]
mod tests;

#[derive(Args)]
#[command(
    after_help = "The target stops scalar search. Local batching and fusion still run if time remains.\nExample: turbo auto --project examples/vowels --agent codex -- python bench.py"
)]
pub struct Auto {
    /// Maximum local passes. Each tries batching and fusion for one retained function.
    #[arg(long, default_value_t = 4, value_parser=clap::value_parser!(u32).range(1..=32))]
    max_passes: u32,
    /// Tune chunk sizes independently, or pin 3 through 65536 for each stage.
    #[arg(long, default_value = "auto")]
    size: Size,
    /// Export the final runnable selection into a fresh directory outside the project.
    #[arg(long)]
    export: Option<PathBuf>,
    #[command(flatten)]
    options: Options,
}

impl Auto {
    pub fn run(self) -> Result<Decision> {
        let agent = engine::codex(self.options.model.as_deref())?;
        self.options.execute(
            &agent,
            Some(Settings {
                size: self.size,
                max_passes: self.max_passes,
                export: self.export,
            }),
        )
    }
}

pub(super) struct Settings {
    pub size: Size,
    pub max_passes: u32,
    pub export: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Summary {
    pub scalar_stop: Stop,
    pub scalar_ms: u128,
    pub selected_stage: String,
    pub notes: Vec<String>,
    #[serde(default)]
    pub passes: u32,
    #[serde(default)]
    pub max_passes: u32,
    #[serde(default)]
    pub additional: Vec<report::batch::Evidence>,
    pub exported: Option<PathBuf>,
}

impl Summary {
    fn new(scalar_stop: Stop, elapsed: Duration, retained: bool, max_passes: u32) -> Self {
        Self {
            scalar_stop,
            scalar_ms: elapsed.as_millis(),
            selected_stage: if retained { "scalar" } else { "python" }.into(),
            notes: vec![],
            passes: 0,
            max_passes,
            additional: vec![],
            exported: None,
        }
    }
}

fn skip(retained: bool, budget: u64, elapsed: Duration, script: &Path) -> Option<&'static str> {
    if !retained {
        Some("No verified scalar port")
    } else if script.components().count() != 1 {
        Some("Batch and pipeline planning require a root-level driver")
    } else if elapsed.as_secs() >= budget {
        Some("Time budget reached")
    } else {
        None
    }
}

impl Settings {
    pub fn check_output(&mut self, project: &Path) -> Result<()> {
        if let Some(dest) = &mut self.export {
            *dest = std::path::absolute(&*dest)?;
            let parent = crate::directory(dest.parent().context("export needs a parent")?)?;
            ensure!(
                !parent.starts_with(project) && !dest.try_exists()?,
                "choose a fresh export directory outside the project"
            );
        }
        Ok(())
    }

    pub fn finish(
        &self,
        options: &Options,
        ws: &Workspace,
        run: &mut Outcome,
        scalar_stop: Stop,
        started: Instant,
    ) -> Result<Stop> {
        let elapsed = started.elapsed();
        run.automation = Some(Summary::new(
            scalar_stop,
            elapsed,
            run.speedup.is_some(),
            self.max_passes,
        ));
        run.persist(elapsed)?;
        let mut stop = Stop::AutoComplete;
        'passes: for pass in 1..=self.max_passes {
            if pass > 1 && !Stage::has_candidates(run) {
                break;
            }
            for (name, pipeline) in [("batch", false), ("pipeline", true)] {
                let elapsed = started.elapsed();
                if let Some(reason) = skip(
                    run.speedup.is_some(),
                    run.budget_seconds,
                    elapsed,
                    Path::new(&options.command[1]),
                ) {
                    if elapsed.as_secs() >= run.budget_seconds {
                        stop = Stop::TimeLimit;
                    }
                    let skipped = if pipeline {
                        "pipeline"
                    } else {
                        "batch and pipeline"
                    };
                    run.automation
                        .as_mut()
                        .unwrap()
                        .notes
                        .push(format!("Skipped {skipped}. {reason}."));
                    break 'passes;
                }
                run.automation.as_mut().unwrap().passes = pass;
                eprintln!(
                    "Pass {pass}. Evaluating {name} against {}...",
                    run.selected.display()
                );
                let previous = run.selected.clone();
                let checkpoint = Checkpoint::read(&previous)?;
                let stage = Stage::automatic(options, run, pipeline, self.size, pass);
                // A failed optional trial can be discarded only if its references survived.
                checkpoint.verify(&previous)?;
                ws.verify_best()?;
                ws.verify(false, None)?;
                let summary = run.automation.as_mut().unwrap();
                if let Err(e) = stage {
                    let note = format!(
                        "Pass {pass} {name} failed. Kept {}. {e:#}",
                        summary.selected_stage
                    );
                    eprintln!("{note}");
                    summary.notes.push(note);
                } else if run.selected != previous {
                    summary.selected_stage = if pass == 1 {
                        name.into()
                    } else {
                        format!("{name}-{pass}")
                    };
                }
                run.stop_reason = None;
                run.persist(started.elapsed())?;
            }
            // A complete scan with no matching site is a fixed point.
            if !run.local().any(|b| b.pass == pass && b.planned()) {
                break;
            }
        }
        if stop == Stop::AutoComplete
            && run.automation.as_ref().unwrap().passes == self.max_passes
            && Stage::has_candidates(run)
            && run
                .local()
                .any(|b| b.pass == self.max_passes && b.planned())
        {
            run.automation
                .as_mut()
                .unwrap()
                .notes
                .push("Reached the local pass limit with untried ports remaining.".into());
        }
        if let Some(dest) = &self.export {
            report::export_selected(run, &ws.root.canonicalize()?, dest)?;
            run.automation.as_mut().unwrap().exported = Some(dest.clone());
        }
        Ok(stop)
    }
}
