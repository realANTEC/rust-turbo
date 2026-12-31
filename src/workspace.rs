//! Freeze a project before executing it. The source is never a subprocess working directory.
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

type Snapshot = BTreeMap<PathBuf, Vec<u8>>;

pub struct Workspace {
    pub root: PathBuf,
    pub baseline: PathBuf,
    pub best: PathBuf,
    pub trial: PathBuf,
    source: Snapshot,
    checkpoint: Snapshot,
    prepared: Snapshot,
}

pub fn relative(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::Normal(_)))
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0");
    let out = crate::runner::tool(cmd, root, std::time::Duration::from_secs(120), None)
        .context("starting git")?;
    ensure!(
        out.status.success(),
        "git {} failed: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(out.stdout)
}

fn regular(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 0x400 == 0,
            "unsupported reparse point {}",
            path.display()
        );
    }
    ensure!(
        m.is_dir() || m.is_file(),
        "unsupported link or special file {}",
        path.display()
    );
    Ok(m)
}

fn collect(
    root: &Path,
    dir: &Path,
    files: &mut Snapshot,
    python_only: bool,
    trial: bool,
) -> Result<()> {
    for entry in fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "__pycache__"
            || (trial && dir.as_os_str().is_empty() && name == ".git")
            || (trial
                && dir.starts_with("rust")
                && dir.components().count() == 2
                && name == "target")
        {
            continue;
        }
        let rel = dir.join(&name);
        let meta = regular(&entry.path())?;
        if meta.is_dir() {
            if python_only
                && (name.to_string_lossy().starts_with('.')
                    || name == "venv"
                    || name == "target"
                    || name == "node_modules")
            {
                continue;
            }
            collect(root, &rel, files, python_only, trial)?;
        } else if !python_only || rel.extension().is_some_and(|ext| ext == "py") {
            files.insert(rel, fs::read(entry.path())?);
        }
    }
    Ok(())
}

fn snapshot(project: &Path) -> Result<Snapshot> {
    let mut files = Snapshot::new();
    if project.ancestors().any(|p| p.join(".git").exists()) {
        let status = git(
            project,
            &[
                "status",
                "--porcelain",
                "--untracked-files=normal",
                "--",
                ".",
            ],
        )?;
        ensure!(
            status.is_empty(),
            "project has uncommitted changes. Use a clean checkout or a standalone Python example"
        );
        let paths = git(project, &["ls-files", "--cached", "-z", "--", "."])?;
        for raw in paths.split(|b| *b == 0).filter(|s| !s.is_empty()) {
            let rel = Path::new(std::str::from_utf8(raw)?);
            ensure!(relative(rel), "invalid tracked path");
            let mut path = project.to_owned();
            for part in rel.components() {
                path.push(part);
                regular(&path)?;
            }
            files.insert(
                rel.to_owned(),
                fs::read(&path).with_context(|| format!("reading {}", path.display()))?,
            );
        }
    } else {
        collect(project, Path::new(""), &mut files, true, false)?;
    }
    for (path, bytes) in &files {
        ensure!(
            !path.starts_with("rust"),
            "project already has a rust/ directory"
        );
        if path.extension().is_some_and(|ext| ext == "py") {
            ensure!(
                !String::from_utf8_lossy(bytes).contains("# >>> rust-anything:"),
                "pre-enabled port in {}",
                path.display()
            );
        }
    }
    Ok(files)
}

impl Workspace {
    pub fn create(project: &Path, out: Option<PathBuf>, script: &Path) -> Result<Self> {
        ensure!(
            relative(script) && script.extension().is_some_and(|s| s == "py"),
            "use a relative Python script inside the project"
        );
        ensure!(
            !project.join("rust").exists(),
            "choose a project without an existing rust/ directory"
        );
        let source = snapshot(project)?;
        ensure!(
            source.contains_key(script),
            "{} is not in the project snapshot",
            script.display()
        );
        let name = format!(
            "turbo-run-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()
        );
        let root = std::path::absolute(out.unwrap_or_else(|| project.with_file_name(name)))?;
        let parent = root
            .parent()
            .context("output needs a parent directory")?
            .canonicalize()?;
        ensure!(
            !parent.starts_with(project),
            "choose an output directory outside the project"
        );
        fs::create_dir(&root)
            .with_context(|| format!("creating fresh run directory {}", root.display()))?;
        let baseline = root.join("baseline");
        write_snapshot(&baseline, &source)?;
        let mut ws = Self {
            root,
            best: baseline.clone(),
            baseline,
            trial: PathBuf::new(),
            checkpoint: source.clone(),
            prepared: Snapshot::new(),
            source,
        };
        ws.fork(1)?;
        Ok(ws)
    }

    /// Each trial is disposable. Never let a build write into the last accepted tree.
    pub fn fork(&mut self, attempt: usize) -> Result<()> {
        self.prepared.clear();
        self.trial = self.root.join(format!("trial-{attempt:02}"));
        write_snapshot(&self.trial, &self.checkpoint)?;
        git(&self.trial, &["init", "--quiet"])?;
        Ok(())
    }

    pub fn promote(&mut self) -> Result<()> {
        let mut files = Snapshot::new();
        collect(&self.trial, Path::new(""), &mut files, false, true)?;
        self.checkpoint = files;
        self.best.clone_from(&self.trial);
        Ok(())
    }

    pub fn verify_best(&self) -> Result<()> {
        let mut files = Snapshot::new();
        collect(
            &self.best,
            Path::new(""),
            &mut files,
            false,
            self.best != self.baseline,
        )?;
        ensure!(
            files == self.checkpoint,
            "the accepted checkpoint changed during verification"
        );
        Ok(())
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.source.contains_key(path)
    }

    /// Keep exact pre-agent bytes separate from the checkpoint. A rejection
    /// must discard both the wrapper and the new Python module.
    pub fn prepare(
        &mut self,
        file: &Path,
        replacement: String,
        module: PathBuf,
        source: String,
    ) -> Result<()> {
        ensure!(
            self.prepared.is_empty()
                && self.contains(file)
                && relative(file)
                && relative(&module)
                && module.components().count() == 1
                && !self.trial.join(&module).exists(),
            "invalid or conflicting isolated module"
        );
        self.prepared
            .insert(file.to_owned(), replacement.into_bytes());
        self.prepared.insert(module, source.into_bytes());
        for (path, bytes) in &self.prepared {
            fs::write(self.trial.join(path), bytes)?;
        }
        self.verify(true, None)
    }

    /// Existing modules and native artifacts must survive subsequent ports unchanged.
    pub fn verify(&self, trial: bool, enabled: Option<(&Path, &[u8])>) -> Result<()> {
        let root = if trial { &self.trial } else { &self.baseline };
        let mut current = Snapshot::new();
        collect(root, Path::new(""), &mut current, false, trial)?;
        let expected_files = if trial {
            &self.checkpoint
        } else {
            &self.source
        };
        let edits = self.prepared.iter().filter(|_| trial);
        for (rel, original) in expected_files
            .iter()
            .filter(|(p, _)| !trial || !self.prepared.contains_key(*p))
            .chain(edits)
        {
            if trial && rel == Path::new("rust/audit.jsonl") {
                continue;
            }
            let expected = enabled
                .filter(|(p, _)| *p == rel)
                .map_or(original.as_slice(), |(_, bytes)| bytes);
            ensure!(
                current.remove(rel).as_deref() == Some(expected),
                "unexpected change to {}",
                root.join(rel).display()
            );
        }
        if let Some(path) = current.keys().find(|p| !trial || !p.starts_with("rust")) {
            bail!("unexpected file {}", root.join(path).display());
        }
        Ok(())
    }
}

/// Only source and the runtime packages are needed to execute an accepted copy.
pub fn export(snapshot: Checkpoint, root: &Path, dest: &Path, packages: &[PathBuf]) -> Result<()> {
    let mut files = snapshot.0;
    files.retain(|path, _| {
        !path.starts_with("rust") || packages.iter().any(|p| path.starts_with(p))
    });
    for package in packages {
        ensure!(
            files.keys().any(|path| path.starts_with(package)
                && matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("pyd" | "so" | "dylib")
                )),
            "missing native extension under {}",
            package.display()
        );
    }
    let parent = dest
        .parent()
        .context("missing export parent")?
        .canonicalize()?;
    ensure!(
        !parent.starts_with(root),
        "export outside the run directory"
    );
    Checkpoint(files)
        .publish(dest)
        .with_context(|| format!("exporting to a new directory at {}", dest.display()))
}

pub struct Scratch(PathBuf);
impl Scratch {
    pub fn new(root: &Path) -> Result<Self> {
        let path = pending(&root.join("verify"))?;
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Checkpoint(pub(crate) Snapshot);

impl Checkpoint {
    pub fn read(path: &Path) -> Result<Self> {
        ensure!(regular(path)?.is_dir(), "expected a checkpoint directory");
        let mut files = Snapshot::new();
        collect(path, Path::new(""), &mut files, false, true)?;
        Ok(Self(files))
    }

    /// Build a sibling privately. A failed write never exposes a partial destination.
    pub fn publish(&self, dest: &Path) -> Result<()> {
        ensure!(
            !dest.try_exists()?,
            "destination already exists: {}",
            dest.display()
        );
        let staging = pending(dest)?;
        fs::create_dir(&staging)?;
        let result = (|| {
            fill_snapshot(&staging, &self.0)?;
            self.verify(&staging)?;
            ensure!(
                !dest.try_exists()?,
                "destination appeared during publication"
            );
            fs::rename(&staging, dest).context("publishing staged directory")
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&staging);
        }
        result
    }

    pub fn copy_to(&self, dest: &Path) -> Result<()> {
        write_snapshot(dest, &self.0)
    }

    pub fn verify(&self, path: &Path) -> Result<()> {
        ensure!(
            self.0 == Self::read(path)?.0,
            "checkpoint changed during verification: {}",
            path.display()
        );
        Ok(())
    }
}

fn write_snapshot(dest: &Path, files: &Snapshot) -> Result<()> {
    fs::create_dir(dest)?;
    fill_snapshot(dest, files)
}

fn pending(dest: &Path) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    Ok(dest
        .parent()
        .context("missing destination parent")?
        .join(format!(
            ".turbo-pending-{}-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        )))
}

pub fn replace_file(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = pending(path)?;
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn fill_snapshot(dest: &Path, files: &Snapshot) -> Result<()> {
    for (rel, data) in files {
        ensure!(relative(rel), "invalid snapshot path");
        let file = dest.join(rel);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "turbo-test-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if self.0.parent() == Some(std::env::temp_dir().as_path())
                && self
                    .0
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("turbo-test-")
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn staging_failure_leaves_no_export_or_partial_files() {
        let scratch = Scratch::new();
        let dest = scratch.0.join("app");
        let bad = Checkpoint(BTreeMap::from([
            (PathBuf::from("a"), vec![42]),
            (PathBuf::from("a/b"), vec![9]),
        ]));
        assert!(bad.publish(&dest).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
    }

    #[test]
    fn copies_clean_git_files_and_detects_unrelated_edits() {
        let dir = Scratch::new();
        let project = dir.0.join("source");
        fs::create_dir(&project).unwrap();
        let project = project.canonicalize().unwrap();
        let script = Path::new("bench.py");
        fs::write(project.join(script), "print(42)").unwrap();
        fs::write(project.join("data.txt"), "42").unwrap();
        git(&project, &["init", "--quiet"]).unwrap();
        git(&project, &["add", "."]).unwrap();
        assert!(snapshot(&project).is_err());
        git(
            &project,
            &[
                "-c",
                "user.name=Turbo Tests",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                "fixture",
            ],
        )
        .unwrap();
        let ws = Workspace::create(&project, Some(dir.0.join("run")), script).unwrap();
        assert!(ws.trial.join("data.txt").is_file());
        ws.verify(true, None).unwrap();
        fs::write(ws.trial.join(script), "print(0)").unwrap();
        assert!(ws.verify(true, None).is_err());
        ws.verify(false, None).unwrap();
        assert_eq!(
            fs::read_to_string(project.join(script)).unwrap(),
            "print(42)"
        );
        assert!(
            git(&project, &["status", "--porcelain"])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn isolated_module_and_wrapper_are_checked_and_discarded_on_rejection() {
        let scratch = Scratch::new();
        let project = scratch.0.join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("bench.py"), "import app").unwrap();
        fs::write(project.join("app.py"), "original").unwrap();
        let mut ws = Workspace::create(
            &project.canonicalize().unwrap(),
            Some(scratch.0.join("run")),
            Path::new("bench.py"),
        )
        .unwrap();
        ws.prepare(
            Path::new("app.py"),
            "wrapper".into(),
            "turbo_fn.py".into(),
            "lifted".into(),
        )
        .unwrap();
        ws.verify(false, None).unwrap();
        fs::write(ws.trial.join("turbo_fn.py"), "enabled").unwrap();
        let enabled = Some((Path::new("turbo_fn.py"), b"enabled".as_slice()));
        ws.verify(true, enabled).unwrap();
        fs::write(ws.trial.join("app.py"), "changed").unwrap();
        assert!(ws.verify(true, enabled).is_err());
        ws.fork(2).unwrap();
        assert!(!ws.trial.join("turbo_fn.py").exists());
        assert_eq!(fs::read(ws.trial.join("app.py")).unwrap(), b"original");
    }

    #[test]
    fn failed_or_interrupted_trials_cannot_replace_a_native_checkpoint() {
        let scratch = Scratch::new();
        let project = scratch.0.join("project");
        fs::create_dir(&project).unwrap();
        let project = project.canonicalize().unwrap();
        fs::write(project.join("bench.py"), "import letters").unwrap();
        fs::write(project.join("letters.py"), "original").unwrap();
        let mut ws =
            Workspace::create(&project, Some(scratch.0.join("run")), Path::new("bench.py"))
                .unwrap();
        let extension = Path::new("rust/count-rs/python/count_rs/_native.pyd");
        fs::create_dir_all(ws.trial.join(extension).parent().unwrap()).unwrap();
        fs::write(ws.trial.join(extension), b"verified binary").unwrap();
        fs::write(ws.trial.join("letters.py"), "enabled").unwrap();
        ws.promote().unwrap();
        let checkpoint = ws.best.clone();
        ws.fork(2).unwrap();
        ws.verify(true, None).unwrap();
        fs::remove_file(ws.trial.join(extension)).unwrap();
        assert!(ws.verify(true, None).is_err());
        fs::write(ws.trial.join("unfinished.py"), "partial").unwrap();
        ws.verify_best().unwrap();
        ws.fork(3).unwrap();
        assert_eq!(ws.best, checkpoint);
        assert_eq!(
            fs::read(ws.trial.join(extension)).unwrap(),
            b"verified binary"
        );
        assert_eq!(fs::read(ws.trial.join("letters.py")).unwrap(), b"enabled");
        assert!(!ws.trial.join("unfinished.py").exists());
        assert_eq!(
            fs::read(ws.baseline.join("letters.py")).unwrap(),
            b"original"
        );
    }

    #[test]
    fn standalone_snapshot_omits_non_python_files_and_rejects_nested_runs() {
        let dir = Scratch::new();
        let project = dir.0.canonicalize().unwrap();
        let script = Path::new("bench.py");
        fs::write(project.join(script), "print(42)").unwrap();
        fs::write(project.join(".env"), "unused").unwrap();
        assert_eq!(snapshot(&project).unwrap().len(), 1);
        assert!(Workspace::create(&project, Some(project.join("run")), script).is_err());
        assert!(!project.join("run").exists());
        fs::write(project.join(script), "# >>> rust-anything: example").unwrap();
        assert!(snapshot(&project).is_err());
        assert!(!relative(Path::new("../bench.py")));
        assert!(!relative(&project.join("bench.py")));
    }
}
