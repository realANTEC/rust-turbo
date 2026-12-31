use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "turbo-report-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let folder = path.join("run");
        let trial = folder.join("trial-01");
        let package = trial.join("rust/score-rs/python/score_rs");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("_native.pyd"), b"artifact").unwrap();
        fs::write(trial.join("bench.py"), "print('job')").unwrap();
        fs::write(trial.join("rust/score-rs/cases.jsonl"), "private input").unwrap();
        fs::create_dir(folder.join("baseline")).unwrap();
        fs::create_dir(folder.join("trial-02")).unwrap();
        fs::write(folder.join("trial-02/unfinished.py"), "draft").unwrap();
        let data = json!({
           "schema":"rust-turbo/run@1", "run":"old/path", "agent":"codex", "target":2.0,
           "budget_seconds":120, "max_candidates":2, "rounds_per_candidate":1,
           "attempts":[{
               "candidate":{"name":"score", "file":"score.py","class":"recommended","share":70.0},
               "trial":"old/path/trial-01","reference":"old/path/baseline",
               "port":{"stage":"on","pick":{"function":"score","file":"score.py"},"crate_dir":"old/path/trial-01/rust/score-rs",
                       "cases":42,"matched":42,"speedup":4.0,"failed_checks":[],"next":""},
               "native_verified":true, "decision":"accept", "reason":"verified", "elapsed_ms":1000,
               "overall":{"decision":"accept","reason":"verified","rounds":[{
                   "pairs":vec![json!({"baseline_ns":2000000,"candidate_ns":1000000});5],
                   "baseline_median_ns":2000000,"candidate_median_ns":1000000,
                   "baseline_mad_percent":1.0,"wins":5,"speedup":2.0,"saving_percent":50.0
               }]}
           }],
           "selected":"old/path/trial-01", "speedup":2.0, "stop_reason":null, "elapsed_ms":2000,
           "command":["never-execute-this", "bench.py"], "test":["python", "check.py"]
        });
        fs::write(
            folder.join("report.json"),
            serde_json::to_vec(&data).unwrap(),
        )
        .unwrap();
        Self(path)
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_turbo"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Fixture {
    fn seal(&self) {
        use sha2::{Digest, Sha256};
        let root = self.0.join("run");
        fs::write(root.join("baseline/bench.py"), "print('original')").unwrap();
        let receipt = |name: &str, files: &[&str]| {
            let mut hash = Sha256::new().chain_update(format!("rust-turbo/run@2/{name}"));
            for file in files {
                let data = fs::read(root.join(name).join(file)).unwrap();
                for part in [file.as_bytes(), &data[..]] {
                    hash.update((part.len() as u64).to_be_bytes());
                    hash.update(part);
                }
            }
            json!({"name":name,"sha256":hash.finalize().iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join("")})
        };
        let file = root.join("report.json");
        let mut report: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        report["schema"] = json!("rust-turbo/run@2");
        report["checkpoints"] = json!([
            receipt("baseline", &["bench.py"]),
            receipt(
                "trial-01",
                &[
                    "bench.py",
                    "rust/score-rs/cases.jsonl",
                    "rust/score-rs/python/score_rs/_native.pyd"
                ]
            )
        ]);
        fs::write(file, serde_json::to_vec(&report).unwrap()).unwrap();
    }
}

#[test]
fn integrity_checks_and_recovery_never_execute_the_workload() {
    let f = Fixture::new();
    // Old reports can still be read and exported, but cannot be certified retroactively.
    assert!(!f.cli(&["check", "run"]).status.success());
    assert!(!f.cli(&["recover", "run", "--out", "app"]).status.success());
    f.seal();
    let checked = f.cli(&["check", "run", "--json"]);
    assert!(checked.status.success(), "{checked:?}");
    let data: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(data["checked"], 2);
    assert_eq!(data["state"], "interrupted or in progress");
    assert!(
        f.cli(&["recover", "run", "--out", "previous", "--previous"])
            .status
            .success()
    );
    assert!(!f.0.join("previous/rust").exists());
    let ext =
        f.0.join("run/trial-01/rust/score-rs/python/score_rs/_native.pyd");
    fs::write(&ext, b"damaged").unwrap();
    for args in [
        &["check", "run"][..],
        &["export", "run", "--out", "app"],
        &["cache", "import", "run", "--cache", "cache"],
        &["verify", "run", "--", "never-execute-this", "bench.py"],
    ] {
        let failed = f.cli(args);
        assert!(!failed.status.success());
        assert!(
            String::from_utf8_lossy(&failed.stderr).contains("integrity"),
            "{failed:?}"
        );
    }
    assert!(!f.0.join("app").exists());
    let recovery = f.cli(&["recover", "run", "--out", "app", "--json"]);
    assert!(recovery.status.success(), "{recovery:?}");
    assert_eq!(
        fs::read_to_string(f.0.join("app/bench.py")).unwrap(),
        "print('original')"
    );
    assert!(!f.0.join("app/unfinished.py").exists());
    assert_eq!(fs::read(ext).unwrap(), b"damaged");
    fs::write(f.0.join("run/baseline/new.py"), "new").unwrap();
    assert!(!f.cli(&["recover", "run", "--out", "none"]).status.success());
    assert!(!f.0.join("none").exists());
}

#[test]
fn truncated_report_can_recover_from_prior_committed_decisions() {
    let f = Fixture::new();
    f.seal();
    let main = f.0.join("run/report.json");
    fs::copy(&main, f.0.join("run/report.previous.json")).unwrap();
    fs::write(&main, "{").unwrap();
    assert!(!f.cli(&["check", "run"]).status.success());
    let recovery = f.cli(&["recover", "run", "--out", "app", "--json"]);
    assert!(recovery.status.success(), "{recovery:?}");
    let info: Value = serde_json::from_slice(&recovery.stdout).unwrap();
    assert_eq!(info["recovered"], "trial-01");
    assert_eq!(fs::read_to_string(main).unwrap(), "{");
    assert!(!f.cli(&["recover", "run", "--out", "app"]).status.success());
}

#[test]
fn invalid_or_missing_digests_are_rejected() {
    let f = Fixture::new();
    f.seal();
    let path = f.0.join("run/report.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for invalid in ["../outside", "baseline", "not-recorded"] {
        data["checkpoints"][1]["name"] = json!(invalid);
        fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
        assert!(!f.cli(&["check", "run"]).status.success());
        assert!(!f.cli(&["export", "run", "--out", "app"]).status.success());
    }
}

#[test]
fn cache_import_tracks_transitive_sources_and_refuses_damaged_artifacts() {
    use sha2::{Digest, Sha256};
    let fixture = Fixture::new();
    let run = fixture.0.join("run");
    let baseline = run.join("baseline");
    let trial = run.join("trial-01");
    let krate = trial.join("rust/score-rs");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let executable = Command::new(python)
        .args(["-I", "-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    let version = Command::new(python).arg("--version").output().unwrap();
    let report = run.join("report.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    data["engine_version"] = json!("rust-anything 6.5.0");
    data["platform"] = json!(format!(
        "{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    data["python_version"] = json!(String::from_utf8_lossy(&version.stdout).trim());
    data["command"][0] = json!(String::from_utf8_lossy(&executable.stdout).trim());
    data["attempts"][0]["incremental"] = data["attempts"][0]["overall"].clone();
    fs::write(&report, serde_json::to_vec(&data).unwrap()).unwrap();
    fs::create_dir(krate.join("src")).unwrap();
    fs::create_dir(krate.join(".rust-anything")).unwrap();
    fs::write(krate.join("src/port.rs"), "// source").unwrap();
    let built = krate.join(".rust-anything/built-from.json");
    fs::write(&built, "{}").unwrap();
    fs::write(trial.join("score.py"), "# enabled").unwrap();
    fs::create_dir(baseline.join("pkg")).unwrap();
    fs::write(baseline.join("score.py"), "from pkg import model").unwrap();
    fs::write(baseline.join("pkg/__init__.py"), "").unwrap();
    fs::write(baseline.join("pkg/model.py"), "from .helper import value").unwrap();
    fs::write(baseline.join("pkg/helper.py"), "value = 1").unwrap();
    let args = [
        "cache", "import", "run", "--cache", "ports", "--python", python,
    ];
    assert!(!fixture.cli(&args).status.success());
    let digest = Sha256::digest(b"artifact")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join("");
    fs::write(&built, json!({"library_sha256":digest}).to_string()).unwrap();
    let import = || {
        let out = fixture.cli(&args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        fs::read_dir(fixture.0.join("ports")).unwrap().count()
    };
    assert_eq!(import(), 1);
    fs::write(baseline.join("unrelated.py"), "print(42)").unwrap();
    assert_eq!(import(), 1);
    let entry = fs::read_dir(fixture.0.join("ports"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(entry.join("crate/src/port.rs"), "// tampered").unwrap();
    let out = fixture.cli(&args);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("integrity"));
    fs::write(baseline.join("pkg/helper.py"), "value = 2").unwrap();
    assert_eq!(import(), 2);
    data["attempts"][0]["native_verified"] = json!(false);
    fs::write(&report, serde_json::to_vec(&data).unwrap()).unwrap();
    fs::write(baseline.join("score.py"), "def score(): pass").unwrap();
    assert!(!fixture.cli(&args).status.success());
    assert_eq!(fs::read_dir(fixture.0.join("ports")).unwrap().count(), 2);
}

#[test]
fn pipeline_export_requires_verified_stages_and_selects_the_right_copy() {
    let fixture = Fixture::new();
    let folder = fixture.0.join("run");
    let report = folder.join("report.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let accepted = &data["attempts"][0]["overall"];
    data["pipeline"] = json!({
        "original":"old/path","symbol":"score","function":"score","size":32,"line":4,
        "stages":["score","sum"],"owned":true,"transferred":39,
        "calls":2,"items":39,"replayed":42,"gate_passed":true,
        "incremental":accepted,"overall":accepted,"decision":"accept","reason":"ok","elapsed_ms":42
    });
    data["selected"] = json!("run/pipeline-trial");
    let trial = folder.join("pipeline-trial");
    let package = trial.join("rust/score-rs/python/score_rs");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("_native.pyd"), b"pipeline").unwrap();
    fs::write(trial.join("_turbo_batch.py"), b"# pipeline").unwrap();
    let args = ["export", "run", "--out", "fused"];
    for (field, invalid) in [
        ("incremental", Value::Null),
        ("stages", json!(["score"])),
        ("downstream", json!("unverified")),
        ("owned", json!(false)),
        ("transferred", json!(38)),
        ("symbol", json!("unknown")),
    ] {
        let mut bad = data.clone();
        bad["pipeline"][field] = invalid;
        fs::write(&report, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(!fixture.cli(&args).status.success(), "{field}");
    }
    fs::write(report, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(fixture.cli(&args).status.success());
    assert!(fixture.0.join("fused/_turbo_batch.py").is_file());
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("turbo-report-")
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn report_shows_last_decision_and_interruption_without_executing_the_saved_command() {
    let fixture = Fixture::new();
    let output = fixture.cli(&["report", "run", "--markdown"]);
    assert!(output.status.success(), "{output:?}");
    let md = String::from_utf8(output.stdout).unwrap();
    for text in [
        "interrupted",
        "2.00×",
        "42/42",
        "2000 identical runs",
        "trial-01",
        "check.py",
        "test passed",
        "| 5 | 2.000 | 1.000 |",
    ] {
        assert!(md.contains(text), "{md}");
    }
    let report = fixture.cli(&["report", "run/report.json", "--json"]);
    let data: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(data["speedup"], 2.0);
    assert!(data["stop_reason"].is_null());
}

#[test]
fn export_recovers_only_runtime_files_and_refuses_existing_destinations() {
    let fixture = Fixture::new();
    let args = ["export", "run", "--out", "app"];
    let out = fixture.cli(&args);
    assert!(out.status.success(), "{out:?}");
    assert!(
        fixture
            .0
            .join("app/rust/score-rs/python/score_rs/_native.pyd")
            .is_file()
    );
    assert!(fixture.0.join("app/bench.py").is_file());
    assert!(!fixture.0.join("app/rust/score-rs/cases.jsonl").exists());
    assert!(!fixture.0.join("app/unfinished.py").exists());
    assert!(!fixture.cli(&args).status.success());
}

#[test]
fn export_fails_closed_if_an_extension_is_missing() {
    let fixture = Fixture::new();
    fs::remove_file(
        fixture
            .0
            .join("run/trial-01/rust/score-rs/python/score_rs/_native.pyd"),
    )
    .unwrap();
    let out = fixture.cli(&["export", "run", "--out", "app"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("missing native"));
    assert!(!fixture.0.join("app").exists());
}

#[test]
fn explicit_experimental_override_requires_a_function() {
    let out = Command::new(env!("CARGO_BIN_EXE_turbo"))
        .args([
            "optimize",
            "--allow-experimental",
            "--agent",
            "codex",
            "--",
            "python",
            "bench.py",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--function"));
}

#[test]
fn verification_requires_an_explicit_matching_workload() {
    let fixture = Fixture::new();
    let py = if cfg!(windows) { "python" } else { "python3" };
    let out = fixture.cli(&["verify", "run", "--", py, "different.py"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("same interpreter"));
}

#[test]
fn batch_requires_both_comparisons_and_a_real_call_reduction_for_export() {
    let fixture = Fixture::new();
    let folder = fixture.0.join("run");
    let report = folder.join("report.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let accepted = &data["attempts"][0]["overall"];
    data["batch"] = json!({
        "original":"old/path","symbol":"score","function":"score","size":32,"line":4,
        "calls":2,"items":39,"replayed":42,"gate_passed":true,
        "incremental":accepted,"overall":accepted,"decision":"accept","reason":"ok","elapsed_ms":42
    });
    data["selected"] = json!("run/batch-trial");
    let trial = folder.join("batch-trial");
    let package = trial.join("rust/score-rs/python/score_rs");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("_native.pyd"), b"batch").unwrap();
    fs::write(trial.join("_turbo_batch.py"), b"# helper").unwrap();
    let args = ["export", "run", "--out", "app"];
    for (field, invalid) in [
        ("incremental", Value::Null),
        ("overall", Value::Null),
        ("calls", json!(20)),
        ("gate_passed", json!(false)),
    ] {
        let mut bad = data.clone();
        bad["batch"][field] = invalid;
        fs::write(&report, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(!fixture.cli(&args).status.success(), "{field}");
        assert!(!fixture.0.join("app").exists());
    }
    fs::write(report, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(fixture.cli(&args).status.success());
    assert!(fixture.0.join("app/_turbo_batch.py").is_file());
}

#[test]
fn unsupported_batch_map_preserves_a_standalone_scalar_copy() {
    let fixture = Fixture::new();
    let py = if cfg!(windows) { "python" } else { "python3" };
    let report = fixture.0.join("run/report.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let executable = Command::new(py)
        .args(["-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    data["command"][0] = json!(String::from_utf8(executable.stdout).unwrap().trim());
    data["test"] = json!([]);
    fs::write(&report, serde_json::to_vec(&data).unwrap()).unwrap();
    fs::write(
        fixture.0.join("run/trial-01/score.py"),
        b"def score(x): return x",
    )
    .unwrap();
    let out = fixture.cli(&[
        "batch", "run", "--out", "copy", "--json", "--", py, "bench.py",
    ]);
    assert_eq!(out.status.code(), Some(4), "{out:?}");
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["batch"]["decision"], "inconclusive");
    assert_eq!(result["batch"]["calls"], 0);
    assert!(
        fixture
            .cli(&["export", "copy", "--out", "app"])
            .status
            .success()
    );
    assert_eq!(
        fs::read(fixture.0.join("app/bench.py")).unwrap(),
        b"print('job')"
    );
    assert_eq!(
        fs::read(report).unwrap(),
        serde_json::to_vec(&data).unwrap()
    );
}

#[test]
fn auto_export_uses_the_original_only_when_no_scalar_survived() {
    let fixture = Fixture::new();
    let run = fixture.0.join("run");
    let report = run.join("report.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    data["attempts"] = json!([]);
    data["selected"] = json!("old/path/baseline");
    data["speedup"] = Value::Null;
    data["stop_reason"] = json!("auto_complete");
    data["automation"] = json!({
        "scalar_stop":"exhausted","scalar_ms":57,"selected_stage":"python",
        "notes":["Skipped batch and pipeline. No verified scalar port."],"exported":null
    });
    fs::write(run.join("baseline/bench.py"), "print('original')").unwrap();
    fs::write(&report, serde_json::to_vec(&data).unwrap()).unwrap();
    let markdown = fixture.cli(&["report", "run", "--markdown"]);
    assert!(markdown.status.success());
    assert!(String::from_utf8_lossy(&markdown.stdout).contains("No verified scalar port"));
    assert!(
        fixture
            .cli(&["export", "run", "--out", "original"])
            .status
            .success()
    );
    assert_eq!(
        fs::read(fixture.0.join("original/bench.py")).unwrap(),
        b"print('original')"
    );
    data["selected"] = json!("old/path/trial-01");
    fs::write(&report, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(
        !fixture
            .cli(&["export", "run", "--out", "invalid"])
            .status
            .success()
    );
}

#[test]
fn automatic_export_refuses_an_existing_directory_before_optimization() {
    let fixture = Fixture::new();
    let python = if cfg!(windows) { "python" } else { "python3" };
    fs::write(fixture.0.join("run/baseline/bench.py"), "print('job')").unwrap();
    let result = fixture.cli(&[
        "auto",
        "--project",
        "run/baseline",
        "--out",
        "new-run",
        "--cache-only",
        "--cache",
        "ports",
        "--export",
        "run",
        "--",
        python,
        "bench.py",
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("fresh export"));
    assert!(!fixture.0.join("new-run").exists());
}

#[test]
fn batch_size_is_auto_or_a_bounded_integer() {
    let fixture = Fixture::new();
    for size in ["auto", "3", "65536", "2", "65537", "NaN"] {
        let result = fixture.cli(&[
            "batch",
            "missing",
            "--out",
            "copy",
            "--standard",
            "--size",
            size,
            "--",
            "python",
            "bench.py",
        ]);
        // Valid sizes reach the missing report, invalid sizes fail CLI parsing.
        let expected = if matches!(size, "auto" | "3" | "65536") {
            1
        } else {
            2
        };
        assert_eq!(result.status.code(), Some(expected), "{size}");
    }
}
