use serde_json::Value;
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_turbo"))
}

#[test]
fn demo_checks_only_python() {
    let result = cli()
        .args(["doctor", "--mode", "demo", "--json"])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(result.status.success(), "{report}");
    assert_eq!(report["mode"], "demo");
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["checks"].as_array().unwrap().len(), 1);
    assert_eq!(report["ready"], true);
}

#[test]
fn missing_python_gives_actionable_diagnostics() {
    let result = cli()
        .args([
            "doctor",
            "--mode",
            "demo",
            "--python",
            "nonexistent-turbo-python",
            "--json",
        ])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(report["ready"], false);
    assert!(
        report["checks"][0]["hint"]
            .as_str()
            .unwrap()
            .contains("--python")
    );
}

#[test]
fn incorrect_demo_fails_before_the_timer_starts() {
    let result = cli()
        .args([
            "demo",
            "--project",
            "examples/scoring",
            "--incorrect",
            "--json",
        ])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(3));
    assert_eq!(report["decision"], "reject");
    assert!(report["rounds"].as_array().unwrap().is_empty());
    assert!(
        report["reason"]
            .as_str()
            .unwrap()
            .contains("candidate test failed")
    );
}

#[test]
fn demo_does_not_guess_a_project_from_the_working_directory() {
    let result = cli()
        .current_dir("examples/scoring")
        .args(["demo", "--project", "baseline"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("Extract the entire portable ZIP"));
}
