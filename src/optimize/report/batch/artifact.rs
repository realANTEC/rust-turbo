//! Cache verified build products and tuning hints separately. Never reuse a selection.
use super::*;
use crate::optimize::cache::{self, Info};
use sha2::{Digest, Sha256};
#[cfg(test)]
mod tests;

#[derive(Serialize, Deserialize)]
pub(super) struct Reuse {
    pub native: Info,
    pub tuning: Option<Info>,
}

impl Reuse {
    pub fn summary(&self) -> String {
        let mut text = format!(
            "Native cache {}",
            self.native
                .describe("reused native build", "stored verified build")
        );
        if self.native.hit {
            text += " (saved replay and gate)";
        }
        if let Some(t) = &self.tuning {
            text += &format!(
                " · size cache {}",
                t.describe("reused screening", "stored screening")
            );
        }
        text
    }
}

fn key(value: Value) -> String {
    cache::hex(&Sha256::digest(value.to_string()))
}

// A chunk size affects the Python runtime only. The ordered native stages, their
// recordings, the conversion policy and the reduction shape affect the build.
fn native_key(mut config: Value, inputs: &Checkpoint, abi: &str) -> Result<String> {
    for name in ["size", "owned", "ports", "dictionary", "slot"] {
        config
            .as_object_mut()
            .context("invalid native config")?
            .remove(name);
    }
    // Some Phase 8 reports predate these two explicit boolean flags.
    if config["pipeline"].is_null() {
        config["pipeline"] = json!(false);
    }
    if config["standard"].is_null() {
        config["standard"] = json!(false);
    }
    let identity = key(json!([
        "rust-turbo/native@1",
        // Existing shapes retain their ABI. Deeper chains include explicit tail or repeat fields.
        "0.8.0",
        engine::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        abi,
        config
    ]));
    Ok(String::from_utf8(cache::digest(&identity, inputs)?)?)
}

pub(super) fn identify(
    scalar: &Path,
    baseline: &Path,
    config: &Value,
    command: &[OsString],
    auto: bool,
) -> Result<Reuse> {
    ensure!(
        config["crate"].is_string() && !command.is_empty(),
        "missing native source or interpreter"
    );
    let mut inputs = Checkpoint(Default::default());
    for value in
        std::iter::once(&config["crate"]).chain(pipeline::stages(config).map(|s| &s["crate"]))
    {
        if value.is_null() {
            continue;
        }
        let dir = Path::new(value.as_str().context("invalid crate path")?);
        ensure!(
            relative(dir) && dir.starts_with("rust") && dir.components().count() == 2,
            "invalid native input"
        );
        let krate = Checkpoint::read(&scalar.join(dir))?;
        cache::check_native(&krate)?;
        for (path, bytes) in krate.0 {
            // Engine logs contain timestamps, absolute build paths and timings.
            if path.starts_with("src")
                || path.starts_with("python")
                || matches!(
                    path.to_str(),
                    Some(
                        "Cargo.toml"
                            | "Cargo.lock"
                            | "build.rs"
                            | "rust-anything.json"
                            | "cases.jsonl"
                    )
                )
            {
                inputs.0.insert(dir.join(path), bytes);
            }
        }
    }
    let mut cmd = Command::new(&command[0]);
    cmd.args(["-I", "-c", include_str!("../../dependencies.py")])
        .arg(config["file"].as_str().context("missing source file")?)
        .arg(
            config["bridge"]["helpers"]
                .as_array()
                .map_or_else(|| "[]".to_string(), |v| json!(v).to_string()),
        );
    let env = runner::run(cmd, baseline, Duration::from_secs(30))?;
    ensure!(
        env.status.success(),
        "could not fingerprint Python dependencies"
    );
    let abi = key(json!([
        command[0].to_string_lossy(),
        String::from_utf8(env.stdout)?
    ]));
    let native = Info::empty(native_key(config.clone(), &inputs, &abi)?);
    let tuning = if auto {
        let mut job = Checkpoint::read(baseline)?;
        let driver = Path::new(config["script"].as_str().context("missing batch driver")?);
        if config["slot"].as_u64().is_some_and(|n| n > 1) {
            // Subsequent passes time the already rewritten driver and runtimes.
            for (path, bytes) in Checkpoint::read(scalar)?.0 {
                if path == driver || path.to_string_lossy().starts_with("_turbo_batch") {
                    job.0.insert(path, bytes);
                }
            }
        }
        ensure!(
            relative(driver)
                && driver.components().count() == 1
                && job.0.get(driver) == Some(&fs::read(scalar.join(driver))?),
            "scalar driver differs from the saved original"
        );
        let id = key(json!([
            "rust-turbo/screening@1",
            native.key,
            command
                .iter()
                .map(|x| x.to_string_lossy())
                .collect::<Vec<_>>(),
            config["dictionary"],
            std::thread::available_parallelism()?.get(),
            std::env::var("RAYON_NUM_THREADS").ok()
        ]));
        Some(Info::empty(String::from_utf8(cache::digest(&id, &job)?)?))
    } else {
        None
    };
    Ok(Reuse { native, tuning })
}

#[derive(Serialize, Deserialize)]
struct Build {
    replayed: u64,
    owned: bool,
    gate_passed: bool,
}

fn validate(krate: &Checkpoint, scalar: &Path, config: &Value) -> Result<()> {
    cache::check_native(krate)?;
    let dir = scalar.join(config["crate"].as_str().context("missing crate")?);
    for file in ["src/port.rs", "cases.jsonl"] {
        ensure!(
            krate.0.get(Path::new(file)) == Some(&fs::read(dir.join(file))?),
            "scalar source or recording changed"
        );
    }
    let mut count = 0;
    for (i, stage) in pipeline::stages(config).enumerate() {
        if stage["repeat"] == true {
            continue;
        }
        let path = Path::new(
            stage["crate"]
                .as_str()
                .context("missing downstream crate")?,
        );
        ensure!(
            relative(path) && path.starts_with("rust") && path.components().count() == 2,
            "invalid downstream crate"
        );
        let file = format!("src/{}.rs", pipeline::module_name(i));
        ensure!(
            krate.0.get(Path::new(&file))
                == Some(&fs::read(scalar.join(path).join("src/port.rs"))?),
            "downstream stage mismatch"
        );
        count += 1;
    }
    ensure!(
        krate
            .0
            .keys()
            .filter(|p| p.parent() == Some(Path::new("src"))
                && p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("turbo_stage"))
            .count()
            == count,
        "unexpected downstream module"
    );
    Ok(())
}

// Parse the JSON literal in a trusted generated runtime, never execute its Python.
fn settings(runtime: &str) -> Result<Value> {
    let raw = runtime
        .lines()
        .last()
        .and_then(|line| line.strip_prefix("_CONFIG = json.loads("))
        .and_then(|line| line.strip_suffix(')'))
        .context("unsupported batch runtime")?;
    Ok(serde_json::from_str(&serde_json::from_str::<String>(raw)?)?)
}

pub(in crate::optimize) fn import(
    root: &Path,
    run: &Outcome,
    path: &Path,
    source: Option<&Path>,
) -> Result<()> {
    let b = run
        .pipeline
        .as_ref()
        .or(run.batch.as_ref())
        .context("no batch evidence")?;
    import_stage(root, run, path, source, b)
}

pub(in crate::optimize) fn import_automatic(root: &Path, run: &Outcome, path: &Path) -> Result<()> {
    for b in run.local().filter(|b| measured(b)) {
        import_stage(root, run, path, None, b)?;
    }
    Ok(())
}

fn import_stage(
    root: &Path,
    run: &Outcome,
    path: &Path,
    source: Option<&Path>,
    b: &Evidence,
) -> Result<()> {
    let pipeline = !b.stages.is_empty();
    ensure!(
        measured(b),
        "no completed, correctness-checked native build to import"
    );
    let trial = crate::directory(&root.join(b.trial_name()))?;
    let baseline = crate::directory(&root.join("baseline"))?;
    ensure!(
        trial.parent() == Some(root) && baseline.parent() == Some(root),
        "invalid run layout"
    );
    run.checked_path(root, &trial)?;
    let scalar = if b.reference_batch && run.automation.is_none() {
        let (other, _, saved) =
            load(source.context("supply --scalar with the original scalar run")?)?;
        ensure!(
            saved.batch.is_none()
                && saved.pipeline.is_none()
                && saved.command == run.command
                && saved.test == run.test,
            "incompatible scalar reference"
        );
        Checkpoint::read(&baseline)?.verify(&other.join("baseline"))?;
        saved.check_saved(&other)?;
        saved.checkpoint(&other)?
    } else {
        ensure!(
            source.is_none(),
            "--scalar only applies to a pipeline over an accepted batch"
        );
        let path = source_before(root, run, b.pass)?;
        run.checked_path(root, &path)?;
        path
    };
    let config = settings(&fs::read_to_string(trial.join(runtime_file(b.pass)))?)?;
    let ports = run.retained_ports()?;
    let port = ports
        .iter()
        .find(|p| p.pick.function == b.symbol)
        .context("missing primary port")?;
    ensure!(
        config["symbol"] == b.symbol
            && config["slot"].as_u64().unwrap_or(1) == u64::from(b.pass)
            && pipeline::stages(&config)
                .map(|s| s["symbol"].as_str())
                .eq(b.folded().map(|s| Some(s.as_str())))
            && config["name"] == b.function
            && config["size"] == b.size
            && config["owned"] == b.owned
            && config["pipeline"].as_bool().unwrap_or(false) == pipeline
            && config["next"]["symbol"].as_str() == b.downstream.as_deref()
            && (!pipeline
                || (b.owned && b.stages.len() >= 2 && config["stages"] == json!(b.stages)))
            && port.cases == Some(b.replayed)
            && port.matched == port.cases,
        "inconsistent saved build evidence"
    );
    let command = run.command.iter().map(OsString::from).collect::<Vec<_>>();
    let mut state = identify(&scalar, &baseline, &config, &command, !b.tuning.is_empty())?;
    if let Some(old) = &b.cache {
        ensure!(
            old.native.key == state.native.key,
            "saved build inputs changed"
        );
        if old.tuning.as_ref().map(|t| &t.key) != state.tuning.as_ref().map(|t| &t.key) {
            state.tuning = None;
        }
    }
    let cache = cache::directory(path, &[root, scalar.parent().unwrap()], true)?;
    if load_build(&state.native, &cache, &scalar, &config, port.cases)?.is_some() {
        state.native.hit = true;
    }
    if let Some(t) = &mut state.tuning {
        t.hit = read_screening(t, &cache)?.is_some();
    }
    save(&cache, &trial, &scalar, &config, b, &mut state)?;
    println!("{}  {}", b.function, state.summary());
    Ok(())
}

fn load_build(
    info: &Info,
    cache: &Path,
    scalar: &Path,
    config: &Value,
    cases: Option<u64>,
) -> Result<Option<(Build, Checkpoint)>> {
    let Some(mut files) = info.read(cache)? else {
        return Ok(None);
    };
    let meta: Build = serde_json::from_slice(
        &files
            .0
            .remove(Path::new("build.json"))
            .context("missing build metadata")?,
    )?;
    ensure!(
        meta.gate_passed
            && meta.replayed > 0
            && Some(meta.replayed) == cases
            && (config["pipeline"] != true || meta.owned)
            && (config["standard"] != true || !meta.owned),
        "incompatible native build"
    );
    let mut krate = Checkpoint(Default::default());
    for (path, bytes) in files.0 {
        let rel = path.strip_prefix("crate")?;
        ensure!(relative(rel), "unexpected build path");
        krate.0.insert(rel.to_owned(), bytes);
    }
    validate(&krate, scalar, config)?;
    Ok(Some((meta, krate)))
}

pub(super) fn restore(
    cache: &Path,
    trial: &Path,
    config: &Value,
    cases: Option<u64>,
    b: &mut Evidence,
) -> Result<bool> {
    let info = &mut b.cache.as_mut().unwrap().native;
    match load_build(info, cache, trial, config, cases) {
        Ok(Some((meta, krate))) => {
            let dest = trial.join(config["crate"].as_str().context("missing crate")?);
            // Preserve any local engine diagnostics that were never build inputs.
            let mut expected = Checkpoint::read(&dest)?;
            for (path, bytes) in &krate.0 {
                let file = dest.join(path);
                fs::create_dir_all(file.parent().unwrap())?;
                fs::write(file, bytes)?;
            }
            expected.0.extend(krate.0);
            expected.verify(&dest)?;
            b.owned = meta.owned;
            b.replayed = meta.replayed;
            b.gate_passed = meta.gate_passed;
            info.hit = true;
        }
        Ok(None) => {}
        Err(e) => info.warning = Some(format!("unusable build: {e:#}")),
    }
    eprintln!("Native cache {}", info.summary());
    Ok(info.hit)
}

pub(super) fn screening(cache: &Path, b: &mut Evidence) -> Option<u32> {
    let state = b.cache.as_mut()?;
    let info = state.tuning.as_mut()?;
    if !state.native.hit {
        return None;
    }
    match read_screening(info, cache) {
        Ok(Some((size, samples))) => {
            b.tuning = samples;
            info.hit = true;
            eprintln!("Reusing screened chunk size {size}.");
            Some(size)
        }
        Err(e) => {
            info.warning = Some(format!("unusable screening: {e:#}"));
            None
        }
        Ok(None) => None,
    }
}

fn read_screening(info: &Info, cache: &Path) -> Result<Option<(u32, Vec<tune::Sample>)>> {
    let Some(files) = info.read(cache)? else {
        return Ok(None);
    };
    let samples: Vec<tune::Sample> = serde_json::from_slice(
        files
            .0
            .get(Path::new("tuning.json"))
            .context("missing screening")?,
    )?;
    let size = tune::fastest(&samples).context("no successful screening")?;
    ensure!((3..=65536).contains(&size), "invalid cached chunk size");
    Ok(Some((size, samples)))
}

// The benchmarks can reject a correct binary on speed alone. A test or output
// failure, even after a noisy first round, must never publish a cache entry.
pub(super) fn measured(b: &Evidence) -> bool {
    let finished = |r: &Report| {
        r.rounds.last().is_some_and(|round| {
            let (decision, reason) = round.verdict();
            r.decision == decision && r.reason == reason
        })
    };
    b.gate_passed
        && b.replayed > 0
        && b.calls > 0
        && b.items > b.native_calls()
        && b.incremental.as_ref().is_some_and(|r| {
            finished(r)
                && if r.decision == Decision::Accept {
                    b.overall
                        .as_ref()
                        .is_some_and(|o| finished(o) && b.decision == o.decision)
                } else {
                    b.overall.is_none() && b.decision == r.decision
                }
        })
        && (b.tuning.is_empty() || tune::fastest(&b.tuning) == Some(b.size))
}

pub(super) fn save(
    cache: &Path,
    trial: &Path,
    scalar: &Path,
    config: &Value,
    b: &Evidence,
    state: &mut Reuse,
) -> Result<()> {
    ensure!(
        measured(b),
        "missing verified native build or completed workload measurements"
    );
    let info = &mut state.native;
    if info.warning.is_some() {
        return Ok(());
    }
    if !info.hit {
        let krate =
            Checkpoint::read(&trial.join(config["crate"].as_str().context("missing crate")?))?;
        validate(&krate, scalar, config)?;
        let meta = Build {
            replayed: b.replayed,
            owned: b.owned,
            gate_passed: b.gate_passed,
        };
        let mut files = Checkpoint(Default::default());
        files
            .0
            .insert("build.json".into(), serde_json::to_vec(&meta)?);
        for (path, bytes) in krate.0 {
            if path.starts_with(".rust-anything")
                && path != Path::new(".rust-anything/built-from.json")
            {
                continue;
            }
            files.0.insert(Path::new("crate").join(path), bytes);
        }
        info.publish(cache, files)?;
    }
    if let Some(t) = &mut state.tuning
        && !t.hit
        && t.warning.is_none()
    {
        let mut files = Checkpoint(Default::default());
        files
            .0
            .insert("tuning.json".into(), serde_json::to_vec(&b.tuning)?);
        if let Err(e) = t.publish(cache, files) {
            t.warning = Some(format!("could not store screening: {e:#}"));
        }
    }
    Ok(())
}
