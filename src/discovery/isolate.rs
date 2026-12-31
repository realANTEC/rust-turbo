use super::*;
use crate::workspace::{Workspace, relative};
use anyhow::{Context, Result, ensure};
use std::ffi::OsStr;
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bridge {
    pub symbol: String,
    pub fields: Vec<String>,
    pub helpers: Vec<String>,
}

#[derive(Deserialize)]
struct Analysis {
    name: String,
    reason: Option<String>,
    bridge: Option<Generated>,
}

#[derive(Deserialize)]
struct Generated {
    #[serde(flatten)]
    info: Bridge,
    source: Option<String>,
    replacement: Option<String>,
}

fn inspect(
    ws: &Workspace,
    python: &OsStr,
    rows: &[(&Path, u32, &str)],
    emit: bool,
) -> Result<Vec<Analysis>> {
    let mut cmd = Command::new(python);
    cmd.args([
        "-I",
        "-c",
        include_str!("../isolate.py"),
        if emit { "emit" } else { "plan" },
    ])
    .arg(serde_json::to_string(rows)?);
    let output = crate::runner::run(cmd, &ws.trial, Duration::from_secs(15))?;
    ensure!(
        output.status.success(),
        "Python source analysis failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let data: Vec<Analysis> = serde_json::from_slice(&output.stdout)?;
    ensure!(
        data.len() == rows.len(),
        "unexpected Python source analysis response"
    );
    Ok(data)
}

impl Assessment {
    /// A hot frame in a nonportable unit is only a proposal. The extracted
    /// module has to qualify on its own with the engine before any generation.
    pub fn inspect_python(&mut self, ws: &Workspace, python: &OsStr, entry: &Path) -> Result<()> {
        if self.profile.child_pct >= 50. {
            return Ok(());
        }
        let frames: Vec<_> = self
            .profile
            .hot
            .iter_mut()
            .filter(|h| {
                (!h.exported || !h.portable)
                    && h.file != entry
                    && h.file.extension().is_some_and(|ext| ext == "py")
                    && !h.name.starts_with('<')
                    && relative(&h.file)
                    && ws.contains(&h.file)
                    && !h.profile_separately
                    && h.child_pct < 50.
            })
            .collect();
        if frames.is_empty() {
            return Ok(());
        }
        let rows: Vec<_> = frames
            .iter()
            .map(|h| (h.file.as_path(), h.line, h.name.as_str()))
            .collect();
        let results = inspect(ws, python, &rows, false)?;
        for (h, result) in frames.into_iter().zip(results) {
            h.name = result.name;
            h.reason = result.reason;
            let Some(generated) = result.bridge else {
                continue;
            };
            let info = generated.info;
            let mut why = String::from("Isolated scalar computation");
            if !info.fields.is_empty() {
                why.push_str(&format!(" · fields {}", info.fields.join(", ")));
            }
            if !info.helpers.is_empty() {
                why.push_str(&format!(" · helpers {}", info.helpers.join(", ")));
            }
            self.candidates.push(Candidate {
                name: h.name.clone(),
                file: h.file.clone(),
                line: h.line,
                share: h.total_pct,
                class: "experimental".into(),
                ceiling: h.ceiling.unwrap_or(0.),
                bridge: Some(info),
                why,
                ..Default::default()
            });
        }
        Ok(())
    }
}

impl Candidate {
    pub fn prepare(&self, ws: &mut Workspace, python: &OsStr) -> Result<()> {
        let Some(info) = &self.bridge else {
            return Ok(());
        };
        let name = self.name.rsplit('.').next().unwrap_or_default();
        let analysis = inspect(ws, python, &[(&self.file, self.line, name)], true)?
            .pop()
            .context("missing source analysis")?;
        let generated = analysis
            .bridge
            .context("cannot reproduce isolated source")?;
        ensure!(
            analysis.name == self.name && generated.info == *info,
            "isolated candidate changed between planning and extraction"
        );
        ws.prepare(
            &self.file,
            generated.replacement.context("missing wrapper")?,
            format!("{}.py", info.symbol).into(),
            generated.source.context("missing isolated source")?,
        )
    }
}
