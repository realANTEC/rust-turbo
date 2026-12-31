//! A cache is a trusted local source of *proposals*. Never cache a timing decision.
use super::*;
use crate::workspace::Checkpoint;
use sha2::{Digest, Sha256};

const FORMAT: &str = "rust-turbo/scalar@1";

#[derive(clap::Subcommand)]
pub enum CommandLine {
    /// Import native artifacts from a trusted scalar, batch or pipeline run.
    Import {
        run: PathBuf,
        #[arg(long)]
        cache: PathBuf,
        /// Must resolve to the interpreter used in the saved report.
        #[arg(long, default_value = "python")]
        python: OsString,
        /// Original scalar run for a pipeline that started from an accepted batch.
        #[arg(long)]
        scalar: Option<PathBuf>,
    },
}

impl CommandLine {
    pub fn run(self) -> Result<()> {
        let Self::Import {
            run,
            cache,
            python,
            scalar,
        } = self;
        let (root, _, result) = report::load(&run)?;
        result.checkpoint(&root)?;
        result.check_saved(&root)?;
        let python = interpreter(&python)?;
        let version = runner::query(&python, &["--version"])?;
        ensure!(
            result
                .command
                .first()
                .is_some_and(|p| Path::new(p) == Path::new(&python))
                && result.engine_version == engine::VERSION
                && result.platform
                    == format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
                && version.status.success()
                && result.python_version == String::from_utf8_lossy(&version.stdout).trim(),
            "incompatible run environment"
        );
        if result.automation.is_none() && (result.batch.is_some() || result.pipeline.is_some()) {
            return report::batch::import(&root, &result, &cache, scalar.as_deref());
        }
        ensure!(
            scalar.is_none(),
            "--scalar is only used to import a pipeline over a batch"
        );
        let cache = directory(&cache, &[&root], true)?;
        let baseline = crate::directory(&root.join("baseline"))?;
        ensure!(baseline.parent() == Some(&root), "invalid baseline");
        for (i, attempt) in result
            .attempts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.retained())
        {
            let trial = crate::directory(&root.join(format!("trial-{:02}", i + 1)))?;
            ensure!(trial.parent() == Some(&root), "invalid trial");
            let mut info = Info::new(&baseline, &result, &attempt.candidate)?;
            if info.lookup(&cache, &attempt.candidate)?.is_none() {
                info.store(&cache, &trial, attempt)?;
            }
            println!("{}  {}", attempt.candidate.name, info.summary());
        }
        if result.automation.is_some() {
            report::batch::import_automatic(&root, &result, &cache)?;
        }
        Ok(())
    }
}

// Check the existing ancestor before creating anything in a user's source tree.
pub(super) fn directory(path: &Path, excluded: &[&Path], create: bool) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let ancestor = path
        .ancestors()
        .find(|p| p.exists())
        .context("invalid cache directory")?;
    let root = crate::directory(ancestor)?.join(path.strip_prefix(ancestor)?);
    ensure!(
        (path == ancestor || relative(path.strip_prefix(ancestor)?))
            && !excluded.iter().any(|dir| root.starts_with(dir)),
        "choose a cache outside the project and run"
    );
    if create {
        fs::create_dir_all(&root)?;
    }
    Ok(root)
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Info {
    pub(super) key: String,
    pub(super) hit: bool,
    stored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) warning: Option<String>,
}

impl Info {
    pub(super) fn summary(&self) -> String {
        self.describe("reused native crate", "stored verified port")
    }

    pub(super) fn describe(&self, hit: &str, stored: &str) -> String {
        let status = if self.hit {
            format!("hit, {hit}")
        } else if self.stored {
            format!("miss, {stored}")
        } else {
            "miss".into()
        };
        format!(
            "{status} · {:.12}{}",
            self.key,
            self.warning
                .as_ref()
                .map_or(String::new(), |s| format!(" · {s}"))
        )
    }

    pub(super) fn new(baseline: &Path, run: &Outcome, pick: &Candidate) -> Result<Self> {
        ensure!(relative(&pick.file), "invalid source path");
        let mut cmd = Command::new(&run.command[0]);
        cmd.args(["-I", "-c", include_str!("dependencies.py")])
            .arg(&pick.file)
            .arg(serde_json::to_string(
                pick.bridge
                    .as_ref()
                    .map_or(&[][..], |b| b.helpers.as_slice()),
            )?);
        let output = runner::run(cmd, baseline, Duration::from_secs(30))?;
        ensure!(
            output.status.success(),
            "dependency analysis failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let identity = serde_json::to_vec(&(
            FORMAT,
            &run.engine_version,
            &run.platform,
            &run.python_version,
            &run.command[0],
            &pick.name,
            &pick.file,
            &pick.bridge,
        ))?;
        let key = hex(&Sha256::new()
            .chain_update(identity)
            .chain_update(output.stdout)
            .finalize());
        Ok(Self::empty(key))
    }

    pub(super) fn empty(key: String) -> Self {
        Self {
            key,
            hit: false,
            stored: false,
            warning: None,
        }
    }

    pub(super) fn read(&self, cache: &Path) -> Result<Option<Checkpoint>> {
        let path = cache.join(&self.key);
        if !path.try_exists()? {
            return Ok(None);
        }
        let mut files = Checkpoint::read(&path)?;
        let checksum = files
            .0
            .remove(Path::new("sha256"))
            .context("missing cache checksum")?;
        ensure!(
            digest(&self.key, &files)? == checksum,
            "cache integrity check failed"
        );
        Ok(Some(files))
    }

    pub(super) fn lookup(&mut self, cache: &Path, candidate: &Candidate) -> Result<Option<Entry>> {
        let Some(mut files) = self.read(cache)? else {
            return Ok(None);
        };
        let port: Port = serde_json::from_slice(
            &files
                .0
                .remove(Path::new("port.json"))
                .context("missing port")?,
        )?;
        validate(&port, candidate)?;
        let enabled = files
            .0
            .remove(Path::new("enabled.py"))
            .context("missing switch")?;
        let mut krate = Checkpoint(Default::default());
        for (path, data) in files.0 {
            let rel = path.strip_prefix("crate")?;
            ensure!(relative(rel), "invalid cached file");
            krate.0.insert(rel.to_owned(), data);
        }
        check_native(&krate)?;
        self.hit = true;
        Ok(Some(Entry {
            port,
            enabled,
            krate,
        }))
    }

    pub(super) fn store(&mut self, cache: &Path, trial: &Path, attempt: &Attempt) -> Result<()> {
        ensure!(
            attempt.retained()
                && attempt.native_verified
                && [&attempt.incremental, &attempt.overall]
                    .iter()
                    .all(
                        |r| r.as_ref().is_some_and(|v| v.decision == Decision::Accept
                            && v.rounds
                                .last()
                                .is_some_and(|round| round.verdict().0 == Decision::Accept))
                    ),
            "cannot cache an unverified port"
        );
        let port = attempt.port.as_ref().context("missing accepted port")?;
        validate(port, &attempt.candidate)?;
        let dir = trial
            .join("rust")
            .join(port.crate_dir.file_name().context("missing crate name")?);
        let krate = Checkpoint::read(&dir)?;
        check_native(&krate)?;
        let mut files = Checkpoint(Default::default());
        for (path, data) in krate.0 {
            files.0.insert(Path::new("crate").join(path), data);
        }
        files
            .0
            .insert("enabled.py".into(), fs::read(trial.join(&port.pick.file))?);
        files
            .0
            .insert("port.json".into(), serde_json::to_vec(port)?);
        self.publish(cache, files)
    }

    pub(super) fn publish(&mut self, cache: &Path, mut files: Checkpoint) -> Result<()> {
        files.0.insert("sha256".into(), digest(&self.key, &files)?);
        let dest = cache.join(&self.key);
        if let Err(error) = files.publish(&dest) {
            // Concurrent identical publishes are idempotent. Never replace a conflict.
            if dest.try_exists()? && files.verify(&dest).is_ok() {
                self.hit = true;
                return Ok(());
            }
            return Err(error).context("publishing immutable cache entry");
        }
        self.stored = true;
        Ok(())
    }
}

// Bind the extension to the engine's build evidence even on the first import.
pub(super) fn check_native(krate: &Checkpoint) -> Result<()> {
    ensure!(
        krate.0.contains_key(Path::new("src/port.rs")),
        "missing cached source"
    );
    let evidence: serde_json::Value = serde_json::from_slice(
        krate
            .0
            .get(Path::new(".rust-anything/built-from.json"))
            .context("missing native build evidence")?,
    )?;
    let mut libraries = krate.0.iter().filter(|(p, _)| {
        p.starts_with("python")
            && matches!(
                p.extension().and_then(|x| x.to_str()),
                Some("so" | "pyd" | "dylib")
            )
    });
    let (_, library) = libraries.next().context("missing native library")?;
    ensure!(
        libraries.next().is_none() && evidence["library_sha256"] == hex(&Sha256::digest(library)),
        "native library does not match the verified build"
    );
    Ok(())
}

fn validate(port: &Port, candidate: &Candidate) -> Result<()> {
    let mut pick = candidate.clone();
    if let Some(bridge) = &candidate.bridge {
        pick.name = bridge.symbol.clone();
        pick.file = format!("{}.py", bridge.symbol).into();
    }
    ensure!(
        relative(&pick.file) && port.activated(&pick, true)?,
        "invalid cached port"
    );
    Ok(())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

pub(super) fn digest(key: &str, files: &Checkpoint) -> Result<Vec<u8>> {
    let mut hash = Sha256::new().chain_update(key);
    for (path, bytes) in &files.0 {
        let name = path
            .to_str()
            .context("non-UTF8 cache path")?
            .replace('\\', "/");
        for part in [name.as_bytes(), bytes.as_slice()] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
    }
    Ok(hex(&hash.finalize()).into_bytes())
}

pub(super) struct Entry {
    port: Port,
    enabled: Vec<u8>,
    krate: Checkpoint,
}

impl Entry {
    pub(super) fn restore(mut self, ws: &Workspace) -> Result<Port> {
        let name = self
            .port
            .crate_dir
            .file_name()
            .context("missing crate name")?;
        let rust = ws.trial.join("rust");
        fs::create_dir_all(&rust)?;
        self.port.crate_dir = rust.join(name);
        self.krate.copy_to(&self.port.crate_dir)?;
        self.port.next = "Reused local port. See current native and workload checks.".into();
        fs::write(ws.trial.join(&self.port.pick.file), self.enabled)?;
        Ok(self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identical_publications_are_safe_and_conflicts_leave_original_intact() {
        let folder = crate::workspace::Scratch::new(&std::env::temp_dir()).unwrap();
        let publish = |byte| {
            let mut info = Info::empty("key".to_string());
            let files = Checkpoint([(PathBuf::from("test"), vec![byte])].into());
            info.publish(folder.path(), files)
        };
        std::thread::scope(|scope| {
            let other = scope.spawn(|| publish(7));
            publish(7).unwrap();
            other.join().unwrap().unwrap();
        });
        assert!(publish(8).is_err());
        assert_eq!(fs::read(folder.path().join("key/test")).unwrap(), vec![7]);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
