use super::*;

#[derive(Clone, Copy)]
pub(in crate::optimize) enum Size {
    Auto,
    Fixed(u32),
}

impl std::str::FromStr for Size {
    type Err = String;
    fn from_str(raw: &str) -> Result<Self, String> {
        if raw == "auto" {
            return Ok(Self::Auto);
        }
        raw.parse::<u32>()
            .ok()
            .filter(|n| (3..=65536).contains(n))
            .map(Self::Fixed)
            .context("expected auto or 3..65536")
            .map_err(|e| e.to_string())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Sample {
    pub size: u32,
    pub samples_ns: Vec<u64>,
    pub error: Option<String>,
}

impl Sample {
    pub fn median(&self) -> Option<u64> {
        if self.error.is_some() || self.samples_ns.len() != 3 {
            return None;
        }
        let mut sorted = self.samples_ns.clone();
        sorted.sort_unstable();
        Some(sorted[1])
    }
}

// Use the audit's largest input + output as a footprint estimate. This is
// a search bound, not a guarantee on Python or Rust allocator usage.
fn sizes(items: u64, peak: u64) -> Vec<u32> {
    let cap = (12 * 1024 * 1024 / peak.max(1)).min(items).clamp(3, 16384) as u32;
    let mut result = vec![64, 256, 1024, 4096, 16384];
    result.retain(|&n| n < cap);
    result.push(cap);
    result
}

pub(super) fn fastest(samples: &[Sample]) -> Option<u32> {
    samples
        .iter()
        .filter_map(|p| Some((p.median()?, p.size)))
        .min()
        .map(|(_, size)| size)
}

pub(super) fn write_runtime(dir: &Path, config: &Value, size: u32) -> Result<()> {
    let mut settings = config.clone();
    settings["size"] = json!(size);
    let runtime = format!(
        "{}\n_CONFIG = json.loads({})\n",
        include_str!("../../../batch_runtime.py"),
        serde_json::to_string(&settings.to_string())?
    );
    fs::write(
        dir.join(runtime_file(config["slot"].as_u64().unwrap_or(1) as u32)),
        runtime,
    )?;
    Ok(())
}

pub(super) fn select(
    trial: &Path,
    scalar: &Path,
    config: &Value,
    argv: &[OsString],
    timeout: Duration,
    pilot: &Audit,
    evidence: &mut Evidence,
) -> Result<u32> {
    let launch = |dir: &Path| {
        let mut cmd = Command::new(&argv[0]);
        engine::environment(&mut cmd, &argv[0]);
        cmd.args(&argv[1..]).env("RUST_ANYTHING_MODE", "new");
        runner::run(cmd, dir, timeout)
    };
    let reference = launch(scalar)?;
    ensure!(
        reference.status.success() && !reference.stdout.iter().all(u8::is_ascii_whitespace),
        "invalid scalar output during tuning"
    );
    let choices = sizes(pilot.items, pilot.peak);
    eprintln!("Screening chunk sizes {choices:?} with three runs each...");
    let samples = &mut evidence.tuning;
    for size in choices {
        samples.push(Sample {
            size,
            samples_ns: Vec::new(),
            error: None,
        });
    }
    // Rotate the starting point to spread process startup and load effects.
    for round in 0..3 {
        for i in 0..samples.len() {
            let idx = (i + round) % samples.len();
            let entry = &mut samples[idx];
            if entry.error.is_some() {
                continue;
            }
            write_runtime(trial, config, entry.size)?;
            match launch(trial) {
                Ok(out)
                    if out.status.success()
                        && out.stdout == reference.stdout
                        && out.stderr == reference.stderr =>
                {
                    entry.samples_ns.push(out.elapsed_ns)
                }
                Ok(_) => entry.error = Some("failed or differed from scalar output".into()),
                Err(e) => entry.error = Some(e.to_string()),
            }
        }
    }
    fastest(samples).context("no chunk size passed tuning")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_bounds_follow_workload_and_payload() {
        assert_eq!(sizes(8, 8), [8]);
        assert_eq!(sizes(4096, 8), [64, 256, 1024, 4096]);
        assert_eq!(sizes(90000, 32768), [64, 256, 384]);
        assert_eq!(sizes(90000, 1), [64, 256, 1024, 4096, 16384]);
    }

    #[test]
    fn ignore_failures_and_outliers_and_break_ties_by_memory() {
        let sample = |size, times| Sample {
            size,
            samples_ns: times,
            error: None,
        };
        let mut bad = sample(5, vec![1, 1, 1]);
        bad.error = Some("mismatch".into());
        assert_eq!(
            fastest(&[
                bad,
                sample(6, vec![1]),
                sample(256, vec![5, 1, 99]),
                sample(64, vec![999, 5, 4]),
                sample(1024, vec![6, 1, 7])
            ]),
            Some(64)
        );
        assert_eq!(fastest(&[]), None);
    }
}
