use super::*;
use crate::acceptance::{Pair, Round};
use clap::Parser;

#[test]
fn cache_only_needs_an_explicit_directory_for_both_stages() {
    for stage in ["batch", "pipeline"] {
        let parse = |flags: &[&str]| {
            crate::Cli::try_parse_from(
                ["turbo", stage, "scalar", "--out", "new", "--cache-only"]
                    .into_iter()
                    .chain(flags.iter().copied())
                    .chain(["--", "python", "job.py"]),
            )
        };
        assert!(parse(&[]).is_err());
        assert!(parse(&["--cache", "private"]).is_ok());
    }
}

#[test]
fn settings_are_data_and_never_evaluated() {
    let code = r#"_CONFIG = json.loads("{\"size\":256}")"#;
    assert_eq!(settings(code).unwrap()["size"], 256);
    assert!(settings("_CONFIG = json.loads(run_command())").is_err());
    assert!(settings(&format!("{code}\nprint('after')")).is_err());
}

#[test]
fn size_is_independent_of_compilation_but_stages_and_bindings_are_not() {
    let mut inputs = Checkpoint(Default::default());
    let old = json!({"symbol":"width","size":256,"owned":true});
    let id = native_key(old, &inputs, "py").unwrap();
    let config =
        json!({"symbol":"width","size":8192,"pipeline":false,"standard":false,"dictionary":true});
    assert_eq!(native_key(config.clone(), &inputs, "py").unwrap(), id);
    for (name, value) in [
        ("symbol", json!("another")),
        ("standard", json!(true)),
        ("utf8", json!(true)),
        ("pipeline", json!(true)),
        ("adapter", json!({"add":7})),
        ("reduction", json!("sum")),
        ("next", json!({"symbol":"width"})),
        ("tail", json!([{"symbol":"width"}])),
        ("encoding", json!("ascii")),
    ] {
        let mut changed = config.clone();
        changed[name] = value;
        assert_ne!(native_key(changed, &inputs, "py").unwrap(), id, "{name}");
    }
    assert_ne!(
        native_key(config.clone(), &inputs, "other-python").unwrap(),
        id
    );
    for path in [
        "rust/a/cases.jsonl",
        "rust/b/src/port.rs",
        "rust/b/Cargo.lock",
    ] {
        inputs.0.insert(path.into(), vec![42]);
        assert_ne!(native_key(config.clone(), &inputs, "py").unwrap(), id);
        inputs.0.clear();
    }
}

fn comparison(candidate_ns: u64) -> Report {
    let round = Round::measure(
        [Pair {
            baseline_ns: 100,
            candidate_ns,
        }; 5],
    );
    let (decision, reason) = round.verdict();
    Report {
        decision,
        reason: reason.into(),
        rounds: vec![round],
    }
}

#[test]
fn only_completed_correct_trials_may_seed_a_build() {
    let mut b: Evidence = serde_json::from_value(json!({
        "original":"previous","symbol":"score","function":"score","size":32,
        "calls":2,"items":57,"transferred":57,"replayed":100,"gate_passed":true,
        "incremental":comparison(101),"decision":"reject","reason":"slow","elapsed_ms":10
    }))
    .unwrap();
    assert!(measured(&b));
    assert!(!b.retained());
    b.incremental.as_mut().unwrap().reason = "pair 1 failed during retry".into();
    assert!(!measured(&b));
    b.incremental = Some(comparison(80));
    b.decision = Decision::Accept;
    assert!(!measured(&b));
    b.overall = Some(comparison(50));
    assert!(measured(&b));
    b.gate_passed = false;
    assert!(!measured(&b));
    b.gate_passed = true;
    b.replayed = 0;
    assert!(!measured(&b));
}

#[test]
fn deeper_cache_key_tracks_call_order_but_ignores_runtime_slot() {
    let empty = Checkpoint(Default::default());
    let mut config =
        json!({"pipeline":true,"next":{"symbol":"a"},"tail":[{"symbol":"b"},{"symbol":"c"}]});
    let key = native_key(config.clone(), &empty, "py").unwrap();
    config["slot"] = json!(3);
    assert_eq!(key, native_key(config.clone(), &empty, "py").unwrap());
    config["tail"].as_array_mut().unwrap().reverse();
    assert_ne!(key, native_key(config, &empty, "py").unwrap());
}
