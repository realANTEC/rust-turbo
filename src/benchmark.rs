use crate::acceptance::{Decision, PAIRS, Pair, Round};
use crate::runner::{self, Output};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub struct Comparison {
    pub baseline: PathBuf,
    pub candidate: PathBuf,
    pub command: Vec<OsString>,
    pub test: Vec<OsString>,
    pub timeout: Duration,
    pub require_native: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Report {
    pub decision: Decision,
    pub reason: String,
    pub rounds: Vec<Round>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Baseline,
    Candidate,
}

impl Side {
    fn label(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Candidate => "candidate",
        }
    }

    fn failure(self, reason: String) -> Report {
        Report {
            decision: match self {
                Self::Baseline => Decision::Inconclusive,
                Self::Candidate => Decision::Reject,
            },
            reason: format!("{} {reason}", self.label()),
            rounds: vec![],
        }
    }
}

fn problem(reference: &Output, other: &Output) -> Option<String> {
    if !other.status.success() {
        return Some(format!("failed ({})", other.status));
    }
    for (stream, expected, actual) in [
        ("stdout", &reference.stdout, &other.stdout),
        ("stderr", &reference.stderr, &other.stderr),
    ] {
        if expected != actual {
            let offset = expected
                .iter()
                .zip(actual)
                .position(|(a, b)| a != b)
                .unwrap_or(expected.len().min(actual.len()));
            return Some(format!(
                "{stream} differs from baseline warm-up at byte {offset} (expected {} bytes, got {})",
                expected.len(),
                actual.len()
            ));
        }
    }
    None
}

/// Reject an unusable reference before spending an agent turn.
pub fn preflight(
    dir: &std::path::Path,
    workload: &[OsString],
    test: &[OsString],
    timeout: Duration,
) -> Result<()> {
    let launch = |argv: &[OsString]| {
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..]);
        crate::engine::environment(&mut cmd, &workload[0]);
        runner::run(cmd, dir, timeout)
    };
    if !test.is_empty() {
        let test_run = launch(test)?;
        ensure!(
            test_run.status.success(),
            "baseline test failed ({}). Run the test in {} to diagnose",
            test_run.status,
            dir.display()
        );
    }
    let first = launch(workload)?;
    ensure!(first.status.success(), "baseline failed ({})", first.status);
    ensure!(
        !first.stdout.iter().all(u8::is_ascii_whitespace),
        "baseline must print a nonempty result"
    );
    if let Some(reason) = problem(&first, &launch(workload)?) {
        anyhow::bail!("unstable baseline: {reason}");
    }
    Ok(())
}

impl Comparison {
    /// Validate the Python-only transformation before spending an agent turn.
    pub fn check_adapter(&self) -> Result<Option<String>> {
        let launch = |dir: &std::path::Path, argv: &[OsString]| {
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]);
            crate::engine::environment(&mut cmd, &self.command[0]);
            cmd.env("RUST_ANYTHING_MODE", "new");
            runner::run(cmd, dir, self.timeout)
        };
        if !self.test.is_empty() && !launch(&self.candidate, &self.test)?.status.success() {
            return Ok(Some("adapted Python failed project tests".into()));
        }
        let reference = launch(&self.baseline, &self.command)?;
        ensure!(
            reference.status.success(),
            "reference workload failed before adaptation"
        );
        Ok(problem(
            &reference,
            &launch(&self.candidate, &self.command)?,
        ))
    }

    pub fn run(&self) -> Result<Report> {
        ensure!(
            self.baseline != self.candidate,
            "choose two different directories"
        );
        let launch = |side: Side, argv: &[OsString]| {
            let dir = match side {
                Side::Baseline => &self.baseline,
                Side::Candidate => &self.candidate,
            };
            let mut command = Command::new(&argv[0]);
            command.args(&argv[1..]);
            if self.require_native {
                crate::engine::environment(&mut command, &self.command[0]);
                // In a multi-port run the reference can also have enabled native bindings.
                command.env("RUST_ANYTHING_MODE", "new");
            }
            runner::run(command, dir, self.timeout)
                .with_context(|| format!("{} run failed", side.label()))
        };
        if !self.test.is_empty() {
            for side in [Side::Baseline, Side::Candidate] {
                let result = launch(side, &self.test)?;
                if !result.status.success() {
                    return Ok(side.failure(format!("test failed ({})", result.status)));
                }
            }
        }
        compare(|side| launch(side, &self.command))
    }
}

fn compare(mut launch: impl FnMut(Side) -> Result<Output>) -> Result<Report> {
    use Side::*;
    let reference = launch(Baseline)?;
    if !reference.status.success() {
        return Ok(Baseline.failure(format!("warm-up failed ({})", reference.status)));
    }
    if reference.stdout.iter().all(u8::is_ascii_whitespace) {
        return Ok(Baseline.failure("must print a nonempty result to stdout".into()));
    }

    // The reference stays fixed across warm-ups, measured pairs and any retry.
    if let Some(reason) = problem(&reference, &launch(Candidate)?) {
        return Ok(Candidate.failure(format!("warm-up {reason}")));
    }
    let mut rounds = Vec::new();
    loop {
        let mut pairs = [Pair {
            baseline_ns: 0,
            candidate_ns: 0,
        }; PAIRS];
        for (i, pair) in pairs.iter_mut().enumerate() {
            let order = if (i + rounds.len()).is_multiple_of(2) {
                [Baseline, Candidate]
            } else {
                [Candidate, Baseline]
            };
            for side in order {
                let result = launch(side)?;
                if let Some(reason) = problem(&reference, &result) {
                    let mut failed = side.failure(format!("pair {} {reason}", i + 1));
                    failed.rounds = rounds;
                    return Ok(failed);
                }
                match side {
                    Baseline => pair.baseline_ns = result.elapsed_ns,
                    Candidate => pair.candidate_ns = result.elapsed_ns,
                }
            }
        }
        let round = Round::measure(pairs);
        let (decision, reason) = round.verdict();
        rounds.push(round);
        if decision != Decision::Inconclusive || rounds.len() == 2 {
            return Ok(Report {
                decision,
                reason: reason.into(),
                rounds,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Side::*;

    #[test]
    fn preflight_stops_before_generation_on_bad_baselines() {
        let run = |src: &str| {
            let python = if cfg!(windows) { "python" } else { "python3" };
            vec![OsString::from(python), "-c".into(), src.into()]
        };
        let dir = std::env::temp_dir();
        let check = |source: &str, test: &[OsString]| {
            preflight(&dir, &run(source), test, Duration::from_secs(10))
        };
        check("print(42)", &[]).unwrap();
        for (workload, test, expected) in [
            ("print(' ')", vec![], "nonempty"),
            (
                "import time; print(time.time_ns())",
                vec![],
                "unstable baseline",
            ),
            (
                "print(42)",
                run("raise SystemExit(1)"),
                "baseline test failed",
            ),
        ] {
            let error = check(workload, &test).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    fn output(elapsed_ns: u64) -> Output {
        Output {
            status: Default::default(),
            stdout: vec![0xff, b'!'],
            stderr: vec![],
            elapsed_ns,
        }
    }

    #[test]
    fn alternates_pairs_and_excludes_both_warmups() {
        let mut order = String::new();
        let report = compare(|side| {
            order.push(if side == Baseline { 'A' } else { 'B' });
            Ok(output(if order.len() <= 2 {
                1000
            } else if side == Baseline {
                100
            } else {
                75
            }))
        })
        .unwrap();
        assert_eq!(order, "ABABBAABBAAB");
        assert_eq!(report.decision, Decision::Accept);
        assert_eq!(report.rounds.len(), 1);
        assert!(
            report.rounds[0]
                .pairs
                .iter()
                .all(|p| p.baseline_ns == 100 && p.candidate_ns == 75)
        );
    }

    #[test]
    fn stops_on_changed_output_even_after_warmup() {
        for (changed, expected) in [
            (Baseline, Decision::Inconclusive),
            (Candidate, Decision::Reject),
        ] {
            let mut count = 0;
            let report = compare(|side| {
                let mut result = output(50);
                if side == changed {
                    count += 1;
                    if count == 3 {
                        result.stderr.push(0);
                    }
                }
                Ok(result)
            })
            .unwrap();
            assert_eq!(report.decision, expected);
            assert!(report.reason.contains("pair 2 stderr"));
            assert_eq!(count, 3);
        }
    }

    #[test]
    fn retries_an_inconclusive_round_only_once() {
        for recover in [true, false] {
            let mut count = 0;
            let report = compare(|side| {
                if side == Baseline {
                    return Ok(output(100));
                }
                count += 1;
                Ok(output(if (recover && count > 6) || count % 5 < 3 {
                    50
                } else {
                    150
                }))
            })
            .unwrap();
            assert_eq!(count, 11);
            assert_eq!(report.rounds.len(), 2);
            assert_eq!(
                report.decision,
                if recover {
                    Decision::Accept
                } else {
                    Decision::Inconclusive
                }
            );
        }
    }
}
