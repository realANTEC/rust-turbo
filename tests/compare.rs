use serde_json::Value;
use std::process::{Command, Output};

fn compare(candidate: &str, options: &[&str], program: &str) -> Output {
    let python = if cfg!(windows) { "python" } else { "python3" };
    Command::new(env!("CARGO_BIN_EXE_turbo"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/scoring"))
        .args([
            "compare",
            "--json",
            "--baseline",
            "baseline",
            "--candidate",
            candidate,
        ])
        .args(options)
        .args(["--", python, "-c", program])
        .output()
        .unwrap()
}

fn report(output: Output, code: i32) -> Value {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn wrong_answer_rejected_before_timing_without_exposing_outputs() {
    let result = report(
        compare(
            "incorrect",
            &[],
            "from scoring import score; print('private', score(10, 50))",
        ),
        3,
    );
    assert_eq!(result["decision"], "reject");
    assert!(result["reason"].as_str().unwrap().contains("stdout"));
    assert!(!result.to_string().contains("private"));
    assert_eq!(result["rounds"].as_array().unwrap().len(), 0);
}

#[test]
fn rejects_nonzero_candidate_even_if_stdout_matches() {
    let result = report(
        compare(
            "incorrect",
            &[],
            "from pathlib import Path; print(42); raise SystemExit(int(Path.cwd().name == 'incorrect'))",
        ),
        3,
    );
    assert!(result["reason"].as_str().unwrap().contains("failed"));
}

#[test]
fn project_test_can_veto_a_trial_before_running_the_workload() {
    let python = if cfg!(windows) { "python" } else { "python3" };
    let result = report(
        compare(
            "incorrect",
            &["--test", python, "../check.py"],
            "raise SystemExit(1)",
        ),
        3,
    );
    assert!(
        result["reason"]
            .as_str()
            .unwrap()
            .contains("candidate test failed")
    );
}

#[test]
fn missing_reference_result_is_inconclusive() {
    let result = report(compare("incorrect", &[], "print('  ')"), 4);
    assert_eq!(result["decision"], "inconclusive");
}

#[test]
fn refuses_to_compare_truncated_outputs() {
    let output = compare("incorrect", &[], "print('a' * 1048577)");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("1 MiB"));
}

#[test]
fn enforces_process_timeout_even_without_output() {
    let output = compare(
        "incorrect",
        &["--timeout", "1"],
        "import time; time.sleep(10)",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("exceeded"));
}
