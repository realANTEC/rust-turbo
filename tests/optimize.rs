use std::process::Command;

const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };

#[test]
fn pipeline_composition_and_differential_audit() {
    let output = Command::new(PYTHON)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["-I", "-B", "tests/fixtures/pipeline_test.py"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn batch_planning_order_tail_and_veto() {
    let output = Command::new(PYTHON)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["-I", "-B", "tests/fixtures/batch_test.py"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn method_state_dependencies_and_fallbacks() {
    let output = Command::new(PYTHON)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["-I", "-B", "tests/fixtures/isolate_test.py"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn refuses_python_fallback_even_when_the_job_prints_the_correct_result() {
    let output = Command::new(PYTHON)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/vowels"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args([
            "-c",
            include_str!("../src/probe.py"),
            "counting.py",
            "count_vowels",
            "rust/count-vowels-rs",
            "bench.py",
        ])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "3744000");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("did not observe"));
}

#[test]
fn will_not_optimize_an_entry_script_outside_the_project() {
    let output = Command::new(env!("CARGO_BIN_EXE_turbo"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "optimize",
            "--project",
            "examples/vowels",
            "--agent",
            "codex",
            "--",
            PYTHON,
            "../elsewhere.py",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("relative Python script"));
}

#[test]
fn requires_an_explicit_agent_for_a_live_port() {
    let output = Command::new(env!("CARGO_BIN_EXE_turbo"))
        .args(["optimize", "--", PYTHON, "bench.py"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--agent"));
}

#[test]
fn rejects_invalid_limits_before_starting_an_agent() {
    for (arg, value) in [
        ("--target", "1"),
        ("--target", "NaN"),
        ("--target", "inf"),
        ("--rounds", "0"),
        ("--max-candidates", "0"),
        ("--budget-seconds", "0"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_turbo"))
            .args([
                "optimize", "--agent", "codex", arg, value, "--", PYTHON, "bench.py",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{arg} {value}");
    }
}
