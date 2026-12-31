use crate::engine;
use anyhow::Result;
use clap::{Args, ValueEnum};
use serde::Serialize;
use std::process::ExitCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Mode {
    Demo,
    Plan,
    CacheOnly,
    Local,
    Codex,
}

#[derive(Args)]
pub struct Options {
    /// Check only the prerequisites needed for this workflow.
    #[arg(long, value_enum, default_value = "codex")]
    mode: Mode,
    /// Interpreter used for optimization.
    #[arg(long, default_value = if cfg!(windows) {"python"} else {"python3"})]
    python: String,
    /// Print a machine-readable checklist.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Check {
    tool: String,
    ok: bool,
    version: Option<String>,
    hint: Option<String>,
}

fn output(bin: &str, args: &[&str]) -> Option<String> {
    let out = crate::runner::query(bin, args).ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

impl Options {
    pub fn run(self) -> Result<ExitCode> {
        let mode = self.mode;
        let mut checks = Vec::new();
        for (bin, hint) in [
            (
                self.python.as_str(),
                "Install 64-bit Python 3 or supply --python PATH.",
            ),
            ("git", "Install Git and add it to PATH."),
            (
                "rustc",
                "Install stable Rust with the platform linker. On Windows use MSVC and the C++ build tools.",
            ),
            ("cargo", "Install Cargo with the Rust toolchain."),
            ("rustfmt", "Run rustup component add rustfmt."),
            ("cargo-clippy", "Run rustup component add clippy."),
            (
                "rust-anything",
                "Run cargo install rust-anything --version 6.5.0 --locked and add Cargo's bin directory to PATH.",
            ),
            (
                "codex",
                "Install a Codex CLI supporting sandboxed exec and --add-dir.",
            ),
        ] {
            let is_python = checks.is_empty();
            if !is_python
                && !match mode {
                    Mode::Demo => false,
                    Mode::Plan | Mode::CacheOnly => matches!(bin, "git" | "rust-anything"),
                    Mode::Local => bin != "codex",
                    Mode::Codex => true,
                }
            {
                continue;
            }
            let version = output(bin, &["--version"]);
            let ok = match bin {
                _ if is_python => {
                    version.as_ref().is_some_and(|v| v.starts_with("Python 3."))
                        && (mode != Mode::Demo
                            || output(
                                bin,
                                &[
                                    "-I",
                                    "-c",
                                    "import ctypes; print(ctypes.sizeof(ctypes.c_void_p))",
                                ],
                            )
                            .as_deref()
                                == Some("8"))
                }
                "rust-anything" => version.as_deref() == Some(engine::VERSION),
                "codex" => {
                    version.is_some()
                        && output(bin, &["exec", "--help"]).is_some_and(|s| {
                            ["--sandbox", "--ephemeral", "--add-dir"]
                                .iter()
                                .all(|option| s.contains(option))
                        })
                }
                _ => version.is_some(),
            };
            checks.push(Check {
                tool: bin.into(),
                ok,
                version,
                hint: (!ok).then(|| hint.into()),
            });
        }
        if mode == Mode::Codex {
            let logged_in = output("codex", &["login", "status"]).is_some();
            checks.push(Check {
                tool: "Codex sign-in".into(),
                ok: logged_in,
                version: None,
                hint: (!logged_in).then(|| "Run codex login.".into()),
            });
        }
        let ready = checks.iter().all(|c| c.ok);
        if self.json {
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"ready":ready,"mode":mode.to_possible_value().unwrap().get_name(),"version":env!("CARGO_PKG_VERSION"),"checks":checks})
                )?
            );
        } else {
            println!(
                "Rust Turbo {}    {} / {}\n",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            for check in checks {
                println!(
                    "  {:<6} {:<19} {}",
                    if check.ok { "OK" } else { "FIX" },
                    check.tool,
                    check.version.unwrap_or_default()
                );
                if let Some(hint) = check.hint {
                    println!("         {hint}");
                }
            }
            println!(
                "\n{}",
                if ready && mode == Mode::Demo {
                    "Python is ready. Try turbo demo"
                } else if ready {
                    "Tool checks passed. Try turbo plan -- python bench.py"
                } else {
                    "Follow the FIX hints above, then run this check again."
                }
            );
        }
        Ok(if ready {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }
}
