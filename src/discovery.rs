//! Rank native engine candidates and closed scalar computations extracted
//! from otherwise unsupported Python units.
mod isolate;
use clap::{Args, ValueEnum};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Auto,
    RecommendedOnly,
}

#[derive(Args, Default)]
pub struct Selection {
    /// Auto also considers experimental functions and isolated Python methods confirmed twice.
    #[arg(long, value_enum, default_value_t=Mode::Auto)]
    pub discovery: Mode,
    /// Limit the run to one function or Class.method.
    #[arg(long)]
    pub function: Option<String>,
    /// Explicitly allow a named experimental function without automatic screening.
    #[arg(long, requires = "function")]
    pub allow_experimental: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Candidate {
    pub name: String,
    pub file: PathBuf,
    pub class: String,
    pub share: f64,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub ceiling: f64,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub review: Review,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge: Option<isolate::Bridge>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Review {
    pub rank: Option<usize>,
    pub reason: String,
    pub samples: Vec<Sample>,
}

impl Review {
    pub fn summary(&self) -> String {
        let mut text = self.reason.clone();
        for sample in &self.samples {
            text.push_str(&format!(
                " · {:.1}% {}, {} calls",
                sample.score(),
                if sample.closure_pct.is_some() {
                    "including helpers"
                } else {
                    "self"
                },
                sample.calls
            ));
        }
        text
    }
}

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Sample {
    pub duration_ms: f64,
    pub calls: u64,
    pub self_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closure_pct: Option<f64>,
}

impl Sample {
    fn score(&self) -> f64 {
        self.closure_pct.unwrap_or(self.self_pct)
    }
}

#[derive(Default, Deserialize, Serialize)]
pub struct Assessment {
    pub schema: String,
    pub candidates: Vec<Candidate>,
    pub verdict: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub discovery: Option<Mode>,
    #[serde(default)]
    profile: Profile,
}

#[derive(Default, Deserialize, Serialize)]
struct Profile {
    #[serde(default)]
    child_pct: f64,
    #[serde(default)]
    total_ms: f64,
    #[serde(default)]
    hot: Vec<Frame>,
}

#[derive(Default, Deserialize, Serialize)]
struct Frame {
    name: String,
    file: PathBuf,
    line: u32,
    self_ms: f64,
    calls: Option<u64>,
    total_pct: f64,
    exported: bool,
    portable: bool,
    ceiling: Option<f64>,
    #[serde(default)]
    child_pct: f64,
    #[serde(default)]
    profile_separately: bool,
    reason: Option<String>,
}

impl Profile {
    fn sample(&self, c: &Candidate) -> Option<Sample> {
        let hot = self.hot.iter().find(|h| {
            h.file == c.file
                && h.name == c.name
                && h.line == c.line
                && (c.bridge.is_some() || (h.exported && h.portable))
        })?;
        if self.total_ms <= 0. || !(0.0..=self.total_ms).contains(&hot.self_ms) {
            return None;
        }
        Some(Sample {
            duration_ms: self.total_ms,
            calls: hot.calls?,
            self_pct: 100. * hot.self_ms / self.total_ms,
            closure_pct: c.bridge.as_ref().map(|_| hot.total_pct),
        })
    }
}

// Mirror the engine's short-run warning and minimum recording size. Calls
// indicate opportunity only. Actual case diversity is checked by go.
const MIN_DURATION_MS: f64 = 300.;
const MIN_CALLS: u64 = 20;
// At 10% direct work, halving that work could clear Turbo's 5% gate.
const MIN_SELF_PCT: f64 = 10.;

fn screen(c: &Candidate, sample: Option<&Sample>) -> Result<(), &'static str> {
    let s = sample.ok_or("Missing direct timing or call count")?;
    if s.duration_ms < MIN_DURATION_MS {
        Err("Profile shorter than 300 ms")
    } else if c.ceiling < 1.06 {
        Err("Individual speedup ceiling below 1.06x")
    } else if s.calls < MIN_CALLS {
        Err("Fewer than 20 calls")
    } else if s.closure_pct.is_some_and(|pct| pct < MIN_SELF_PCT) {
        Err("Less than 10% including isolated helpers")
    } else if s.score() < MIN_SELF_PCT {
        Err("Less than 10% direct work after excluding callees")
    } else {
        Ok(())
    }
}

impl Assessment {
    pub fn context(&self) -> &str {
        if self.candidates.iter().any(|c| c.bridge.is_some()) {
            "Isolated candidates include helper and built-in work. Turbo checks the generated Python module with Rust Anything before requesting a port."
        } else {
            &self.why
        }
    }

    fn unique(&self, name: &str) -> bool {
        self.candidates.iter().filter(|c| c.name == name).count() == 1
    }

    /// Run the second profile lazily and at most once for the entire checkpoint.
    pub fn rank(
        &mut self,
        selection: &Selection,
        entry: &Path,
        eligible: impl Fn(&Candidate) -> bool,
        confirm: impl FnOnce() -> anyhow::Result<Option<Assessment>>,
    ) -> anyhow::Result<()> {
        self.discovery = Some(selection.discovery);
        let mut pending = Vec::new();
        let mut ranked = Vec::new();
        for i in 0..self.candidates.len() {
            let unique = self.unique(&self.candidates[i].name);
            let c = &mut self.candidates[i];
            c.review = Review::default();
            if let Some(s) = self.profile.sample(c) {
                c.review.samples.push(s);
            }
            let reason = if c.file == entry {
                "Entry script"
            } else if !unique {
                "Ambiguous function name"
            } else if !eligible(c) {
                "Already tried or conflicts with a retained port"
            } else if selection
                .function
                .as_ref()
                .is_some_and(|name| name != &c.name)
            {
                "Different function requested"
            } else if c.class == "recommended" {
                ranked.push(i);
                "Recommended by Rust Anything"
            } else if c.class != "experimental" {
                "Engine did not qualify this function"
            } else if selection.function.is_some() {
                if selection.allow_experimental {
                    ranked.push(i);
                    "Explicit experimental selection"
                } else {
                    "Named experimental function requires --allow-experimental"
                }
            } else if selection.discovery == Mode::RecommendedOnly {
                "Recommended-only policy"
            } else if let Err(reason) = screen(c, c.review.samples.first()) {
                reason
            } else {
                pending.push(i);
                "No confirmation within the time budget"
            };
            c.review.reason = reason.into();
        }
        if !pending.is_empty()
            && let Some(second) = confirm()?
        {
            let mut confirmed = Vec::new();
            for i in pending {
                let c = &mut self.candidates[i];
                let Some(next) = second.candidates.iter().find(|n| {
                    n.name == c.name
                        && n.file == c.file
                        && n.line == c.line
                        && n.bridge == c.bridge
                        && matches!(n.class.as_str(), "experimental" | "recommended")
                        && second.unique(&n.name)
                }) else {
                    c.review.reason = "No unique matching candidate on the second profile".into();
                    continue;
                };
                let sample = second.profile.sample(next);
                let status = screen(next, sample.as_ref());
                c.review.samples.extend(sample);
                if let Err(reason) = status {
                    c.review.reason = format!("Second profile failed. {reason}");
                    continue;
                }
                let a = c.review.samples[0].score();
                let b = c.review.samples[1].score();
                if a.min(b) < a.max(b) * 2. / 3. {
                    c.review.reason = "Workload share varied too much between profiles".into();
                    continue;
                }
                c.review.reason = if c.bridge.is_some() {
                    "Confirmed isolated work in two profiles"
                } else {
                    "Confirmed direct work in two profiles"
                }
                .into();
                confirmed.push((i, a.min(b)));
            }
            confirmed.sort_by(|a, b| b.1.total_cmp(&a.1));
            ranked.extend(confirmed.into_iter().map(|(i, _)| i));
        }
        for (index, i) in ranked.into_iter().enumerate() {
            self.candidates[i].review.rank = Some(index + 1);
        }
        self.candidates
            .sort_by_key(|c| c.review.rank.unwrap_or(usize::MAX));
        Ok(())
    }

    pub fn next(&self, eligible: impl Fn(&Candidate) -> bool) -> Option<&Candidate> {
        self.candidates
            .iter()
            .find(|c| c.review.rank.is_some() && eligible(c))
    }

    pub fn excluded(&self) -> impl Iterator<Item = String> + '_ {
        self.profile
            .hot
            .iter()
            .filter(|h| {
                !h.name.starts_with('<')
                    && (!h.portable || !h.exported)
                    && !self
                        .candidates
                        .iter()
                        .any(|c| c.file == h.file && c.line == h.line)
            })
            .take(5)
            .map(|h| {
                format!(
                    "{} ({}:{}, {:.1}% inclusive) — {}",
                    h.name,
                    h.file.display(),
                    h.line,
                    h.total_pct,
                    h.reason.as_deref().unwrap_or(if !h.portable {
                        "unit cannot be ported"
                    } else {
                        "not exported"
                    })
                )
            })
    }
}
