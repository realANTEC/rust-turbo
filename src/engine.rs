//! Versioned CLI boundary. Exit zero alone does not mean a port is active.
use crate::discovery::{Assessment, Candidate, Mode, Selection};
use crate::workspace::Workspace;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VERSION: &str = "rust-anything 6.5.0";
// 6.5.0's built-in shorthand supplies --full-auto, removed in recent Codex CLIs.
pub fn codex(model: Option<&str>) -> Result<String> {
    // go starts the agent in trial/rust/<crate>. Share only this run's Cargo
    // build directory with it, not the baseline or the rest of the source.
    let mut cmd = String::from(
        "codex exec --sandbox workspace-write --add-dir ../../../build --ephemeral --color never",
    );
    if let Some(name) = model {
        ensure!(
            name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "invalid Codex model name"
        );
        cmd.push_str(" --model ");
        cmd.push_str(name);
    }
    Ok(format!("{cmd} -"))
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Pick {
    pub function: String,
    pub file: PathBuf,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Port {
    pub stage: String,
    pub pick: Pick,
    pub crate_dir: PathBuf,
    pub cases: Option<u64>,
    pub matched: Option<u64>,
    pub speedup: Option<f64>,
    pub failed_checks: Vec<String>,
    pub next: String,
}

impl Port {
    pub fn activated(&self, pick: &Candidate, success: bool) -> Result<bool> {
        ensure!(
            self.pick.function == pick.name && self.pick.file == pick.file,
            "engine selected a different function or file"
        );
        match self.stage.as_str() {
            "on" => {
                ensure!(
                    success
                        && self.failed_checks.is_empty()
                        && self.cases.is_some_and(|n| n > 0)
                        && self.cases == self.matched
                        && self.speedup.is_some_and(|s| s >= 1.0),
                    "incomplete or inconsistent evidence for an enabled port"
                );
                Ok(true)
            }
            "thin" | "slower" | "mismatch" | "gate_failed" if !success => Ok(false),
            "waiting_for_port" | "passed" if success => Ok(false),
            "setup" => bail!("engine setup failed: {}", self.next),
            other => bail!("unexpected engine outcome {other:?} (success={success})"),
        }
    }
}

pub fn environment(cmd: &mut Command, python: &std::ffi::OsStr) {
    cmd.env("RUST_ANYTHING_PYTHON", python)
        .env("PYO3_PYTHON", python)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env_remove("RUST_ANYTHING_MODE")
        .env_remove("_RUST_TURBO_BATCH_AUDIT")
        .env_remove("PYTHONPATH");
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("RUST_ANYTHING_UNIT_")
        {
            cmd.env_remove(key);
        }
    }
}

pub struct Engine<'a> {
    pub workspace: &'a Workspace,
    pub workload: &'a [OsString],
    pub logs: &'a Path,
    pub timeout: std::time::Duration,
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).context("invalid Rust Anything JSON")?;
    if let Some(message) = value.pointer("/error/message").and_then(|v| v.as_str()) {
        bail!("{message}");
    }
    Ok(serde_json::from_value(value)?)
}

impl Engine<'_> {
    fn invoke<T: DeserializeOwned>(
        &self,
        verb: &str,
        args: &[&str],
        workload: bool,
    ) -> Result<(T, bool)> {
        let log = self.logs.join(format!("{verb}.log"));
        let mut cmd = Command::new("rust-anything");
        cmd.current_dir(&self.workspace.trial)
            .arg(verb)
            .args(args)
            .arg("--json")
            .env("CARGO_TARGET_DIR", self.workspace.root.join("build"));
        environment(&mut cmd, &self.workload[0]);
        if workload {
            cmd.arg("--").args(self.workload);
        }
        let output = crate::runner::tool(cmd, &self.workspace.trial, self.timeout, Some(&log))
            .with_context(|| format!("running rust-anything {verb}"))?;
        let parsed = decode(&output.stdout)
            .with_context(|| format!("rust-anything {verb} (see {})", log.display()))?;
        Ok((parsed, output.status.success()))
    }

    fn profile(&self) -> Result<Assessment> {
        let (assessment, ok): (Assessment, _) = self.invoke(
            "worth-it",
            &[".", "--lang", "python", "--target", "1.06"],
            true,
        )?;
        ensure!(
            ok && assessment.schema == "rust-anything/worth-it@1",
            "unexpected worth-it response"
        );
        self.workspace.verify(true, None)?;
        Ok(assessment)
    }

    pub fn discover(
        &self,
        selection: &Selection,
        eligible: impl Fn(&Candidate) -> bool,
        within_budget: impl FnOnce() -> bool,
    ) -> Result<Assessment> {
        let version = crate::runner::query("rust-anything", &["--version"])
            .context("rust-anything 6.5.0 must be installed on PATH")?;
        ensure!(
            version.status.success() && String::from_utf8_lossy(&version.stdout).trim() == VERSION,
            "this adapter requires {VERSION}"
        );
        let assess = |engine: &Engine<'_>| -> Result<Assessment> {
            let mut assessment = engine.profile()?;
            assessment
                .candidates
                .retain(|c| engine.workspace.contains(&c.file));
            if selection.discovery == Mode::Auto || selection.allow_experimental {
                assessment.inspect_python(
                    engine.workspace,
                    &self.workload[0],
                    Path::new(&self.workload[1]),
                )?;
            }
            Ok(assessment)
        };
        let mut assessment = assess(self)?;
        assessment.rank(
            selection,
            std::path::Path::new(&self.workload[1]),
            eligible,
            || {
                if !within_budget() {
                    return Ok(None);
                }
                eprintln!("Confirming experimental candidates with a second local profile...");
                let logs = self.logs.join("confirmation");
                fs::create_dir(&logs)?;
                let repeat = Engine {
                    logs: &logs,
                    ..*self
                };
                assess(&repeat).map(Some)
            },
        )?;
        Ok(assessment)
    }

    pub fn qualified_bridge(&self, pick: &Candidate) -> Result<Option<Candidate>> {
        let info = pick.bridge.as_ref().context("missing isolated module")?;
        let logs = self.logs.join("isolated");
        fs::create_dir(&logs)?;
        let measured = Engine {
            logs: &logs,
            ..*self
        }
        .profile()?;
        fs::write(
            logs.join("profile.json"),
            serde_json::to_vec_pretty(&measured)?,
        )?;
        let mut named = measured
            .candidates
            .into_iter()
            .filter(|c| c.name == info.symbol);
        let Some(c) = named.next() else {
            return Ok(None);
        };
        Ok((named.next().is_none()
            && c.file == Path::new(&format!("{}.py", info.symbol))
            && matches!(c.class.as_str(), "recommended" | "experimental")
            && c.ceiling >= 1.06)
            .then_some(c))
    }

    pub fn port(&self, pick: &Candidate, agent: &str, rounds: u32) -> Result<(Port, bool)> {
        fs::create_dir_all(self.workspace.root.join("build"))?;
        let (port, ok): (Port, _) = self.invoke(
            "go",
            &[
                "--lang",
                "python",
                "--function",
                &pick.name,
                "--agent",
                agent,
                "--rounds",
                &rounds.to_string(),
                "--stop-on-repeat",
            ],
            true,
        )?;
        let active = port.activated(pick, ok)?;
        Ok((port, active))
    }

    /// Require the engine to remove its own intact block and restore original bytes.
    pub fn verify_switch(&self, port: &Port, cached: bool) -> Result<Vec<u8>> {
        #[derive(Deserialize)]
        struct Switch {
            on: bool,
            functions: Vec<String>,
        }
        let dir = port.crate_dir.canonicalize()?;
        let trial = self.workspace.trial.canonicalize()?;
        ensure!(
            dir.parent() == Some(trial.join("rust").as_path()),
            "engine crate outside trial/rust"
        );
        let path = trial.join(&port.pick.file);
        let enabled = fs::read(&path)?;
        let arg = port.crate_dir.to_str().context("non-UTF8 crate path")?;
        let (off, ok): (Switch, _) = self.invoke("disable", &[arg], false)?;
        ensure!(
            ok && !off.on && off.functions == [port.pick.function.as_str()],
            "could not confirm original source"
        );
        self.workspace.verify(true, None)?;
        if cached {
            // 'enable' builds again. Restore only the previously accepted, checksummed
            // bytes after the engine identified the switch and proved it reversible.
            fs::write(path, &enabled)?;
            return Ok(enabled);
        }
        let (on, ok): (Switch, _) = self.invoke("enable", &[arg], false)?;
        ensure!(
            ok && on.on
                && on.functions == [port.pick.function.as_str()]
                && fs::read(path)? == enabled,
            "could not reproduce the selected activation"
        );
        Ok(enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(name: &str, file: &str) -> Candidate {
        Candidate {
            name: name.into(),
            file: file.into(),
            class: "recommended".into(),
            share: 30.0,
            ..Default::default()
        }
    }

    #[test]
    fn requires_matched_cases_positive_timing_and_correct_identity() {
        let port: Port = decode(br#"{"stage":"on","pick":{"function":"count","file":"a.py"},"crate_dir":"rust/count-rs","cases":100,"matched":100,"speedup":1.1,"failed_checks":[],"next":"ok"}"#).unwrap();
        let pick = candidate("count", "a.py");
        assert!(port.activated(&pick, true).unwrap());
        assert!(port.activated(&pick, false).is_err());
        assert!(port.activated(&candidate("count", "b.py"), true).is_err());
        let mut changed = port;
        changed.speedup = None;
        assert!(changed.activated(&pick, true).is_err());
        changed.speedup = Some(2.0);
        changed.matched = Some(99);
        assert!(changed.activated(&pick, true).is_err());
    }

    #[test]
    fn handles_both_success_and_failure_status_without_assuming_activation() {
        let pick = candidate("count", "a.py");
        let mut port: Port = decode(br#"{"stage":"waiting_for_port","pick":{"function":"count","file":"a.py"},"crate_dir":"rust/count-rs","failed_checks":[],"next":"continue"}"#).unwrap();
        for stage in ["waiting_for_port", "passed"] {
            port.stage = stage.into();
            assert!(!port.activated(&pick, true).unwrap());
        }
        for stage in ["thin", "gate_failed", "mismatch", "slower"] {
            port.stage = stage.into();
            assert!(!port.activated(&pick, false).unwrap());
        }
        for stage in ["setup", "unknown"] {
            port.stage = stage.into();
            assert!(port.activated(&pick, false).is_err());
        }
    }

    #[test]
    fn surfaces_engine_errors_and_rejects_malformed_json() {
        assert!(
            decode::<Port>(br#"{"error":{"message":"no compiler"}}"#)
                .unwrap_err()
                .to_string()
                .contains("no compiler")
        );
        assert!(decode::<Port>(b"not a report").is_err());
    }

    #[test]
    fn model_override_is_one_argument() {
        assert!(
            codex(Some("some-model.1"))
                .unwrap()
                .ends_with("--model some-model.1 -")
        );
        assert!(codex(Some("model --other-option")).is_err());
        assert!(!codex(None).unwrap().contains("--full-auto"));
    }
}
