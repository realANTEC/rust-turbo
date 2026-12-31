use super::*;
use clap::Parser;

fn parse(flags: &[&str]) -> Result<Auto, clap::Error> {
    let args = ["turbo", "auto"]
        .into_iter()
        .chain(flags.iter().copied())
        .chain(["--", "python", "bench.py"]);
    let crate::Action::Auto(args) = crate::Cli::try_parse_from(args)?.action else {
        unreachable!()
    };
    Ok(args)
}

#[test]
fn auto_keeps_model_use_explicit() {
    assert!(parse(&[]).is_err());
    assert!(parse(&["--agent", "local"]).is_err());
    assert!(parse(&["--agent", "local", "--cache", "ports"]).is_ok());
    for bad in ["0", "33"] {
        assert!(parse(&["--agent", "codex", "--max-passes", bad]).is_err());
    }
    assert!(parse(&["--cache", "ports"]).is_err());
    assert!(parse(&["--cache-only"]).is_err());
    assert!(parse(&["--cache-only", "--cache", "ports", "--agent", "codex"]).is_err());
    assert!(parse(&["--agent", "codex", "--size", "2"]).is_err());
    let opts = parse(&[
        "--cache-only",
        "--cache",
        "ports",
        "--size",
        "128",
        "--export",
        "app",
    ])
    .unwrap();
    assert!(matches!(opts.size, Size::Fixed(128)));
    assert_eq!(opts.export.as_deref(), Some(Path::new("app")));
    assert!(opts.options.agent.is_none());
}

#[test]
fn skips_local_work_only_for_missing_prerequisites_or_budget() {
    let script = Path::new("job.py");
    assert!(skip(true, 10, Duration::from_secs(9), script).is_none());
    assert!(skip(true, 10, Duration::from_secs(10), script).is_some());
    assert!(skip(false, 10, Duration::ZERO, script).is_some());
    assert!(skip(true, 10, Duration::ZERO, Path::new("nested/job.py")).is_some());
}

#[test]
#[ignore = "requires TURBO_BENCH_PROJECTS with Mistune, Rust Anything and a Rust toolchain"]
fn real_auto_mistune() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let project = PathBuf::from(std::env::var_os("TURBO_BENCH_PROJECTS").unwrap()).join("mistune");
    let parent = root.join("target").join(format!(
        "auto-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    fs::create_dir(&parent).unwrap();
    fs::copy(
        root.join("tests/fixtures/package_writer.py"),
        parent.join("package_writer.py"),
    )
    .unwrap();
    let python = if cfg!(windows) { "python" } else { "python3" };
    let crate::Action::Auto(mut args) = crate::Cli::parse_from([
        "turbo",
        "auto",
        "--agent",
        "codex",
        "--max-candidates",
        "1",
        "--test",
        python,
        "check.py",
        "--",
        python,
        "renderer.py",
    ])
    .action
    else {
        unreachable!()
    };
    let run = parent.join("run");
    let dest = parent.join("export");
    args.options.project = project;
    args.options.agent = Some("fixture".into());
    args.options.out = Some(run.clone());
    args.options.cache = Some(parent.join("cache"));
    let status = args
        .options
        .execute(
            &format!("{python} ../../../../package_writer.py"),
            Some(Settings {
                size: args.size,
                max_passes: args.max_passes,
                export: Some(dest.clone()),
            }),
        )
        .unwrap();
    assert_eq!(status, Decision::Accept);
    let (_, _, report) = report::load(&run).unwrap();
    assert!(report.attempts[0].native_verified);
    assert!(report.batch.as_ref().unwrap().items > 0);
    assert!(report.pipeline.as_ref().unwrap().items > 0);
    assert!(report.automation.unwrap().notes.is_empty());
    assert!(
        Command::new(python)
            .args(["-B", "check.py"])
            .current_dir(&dest)
            .status()
            .unwrap()
            .success()
    );
    let run_job = |folder: &Path| {
        Command::new(python)
            .args(["-B", "renderer.py"])
            .current_dir(folder)
            .output()
            .unwrap()
    };
    let actual = run_job(&dest);
    assert!(actual.status.success());
    assert_eq!(actual.stdout, run_job(&run.join("baseline")).stdout);
}
