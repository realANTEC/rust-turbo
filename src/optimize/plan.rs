use super::*;

#[derive(Args)]
pub struct Plan {
    /// Trusted Python project to snapshot.
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// Save the snapshot and profile in a new directory.
    #[arg(long)]
    out: Option<PathBuf>,
    #[command(flatten)]
    selection: Selection,
    /// Hard limit per Rust Anything invocation, including generation and builds.
    #[arg(long,default_value_t=900,value_parser=clap::value_parser!(u64).range(1..=86400))]
    engine_timeout: u64,
    /// Print profile JSON instead of a table.
    #[arg(long)]
    json: bool,
    /// Interpreter, relative script and its arguments.
    #[arg(last=true, required=true, num_args=2..)]
    command: Vec<OsString>,
}

pub(super) fn display(assessment: &Assessment) {
    if let Some(next) = assessment.next(|_| true) {
        println!("First choice   {}  ({})", next.name, next.file.display());
    } else if assessment.discovery.is_some() {
        println!("No eligible functions. Keep the original.");
    }
    println!(
        "\n{:>5} {:>8} {:<14} Function and source",
        "Rank", "Share", "Class"
    );
    for c in &assessment.candidates {
        let rank = c
            .review
            .rank
            .map_or_else(|| "skip".into(), |r| r.to_string());
        println!(
            "{rank:>5} {:>7.1}% {:<14} {}  ({})",
            c.share,
            c.class,
            c.name,
            c.file.display()
        );
        if !c.review.reason.is_empty() {
            println!("      {}", c.review.summary());
        }
        if c.bridge.is_some() {
            println!("      {}", c.why);
        }
    }
    if assessment.next(|_| true).is_none() {
        for why in assessment.excluded() {
            println!(" skip {why}");
        }
    }
    println!("\n{}", assessment.context());
    println!("Shares include callees and may overlap. Only a timed comparison measures speedup.");
}

impl Plan {
    pub fn run(mut self) -> Result<()> {
        self.command[0] = interpreter(&self.command[0])?;
        let project = crate::directory(&self.project)?;
        let ws = Workspace::create(&project, self.out, Path::new(&self.command[1]))?;
        eprintln!("Profiling a local copy in {}", ws.root.display());
        let engine = Engine {
            timeout: Duration::from_secs(self.engine_timeout),
            workspace: &ws,
            workload: &self.command,
            logs: &ws.root,
        };
        let assessment = engine.discover(&self.selection, |_| true, || true)?;
        let path = ws.root.join("profile.json");
        let json = serde_json::to_string_pretty(&assessment)?;
        crate::workspace::replace_file(&path, json.as_bytes())?;
        if self.json {
            println!("{json}");
        } else {
            display(&assessment);
            println!("\nProfile   {}", path.display());
        }
        Ok(())
    }
}
