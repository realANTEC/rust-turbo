# Contributing to Rust Turbo

Start with a small reproducible Python workload or a focused change to the CLI. For a new optimization, explain which Python behavior must be preserved and what would cause Turbo to keep the original implementation.

## Local setup

Use stable Rust with Cargo, rustfmt, Clippy and your platform linker. The Windows release checks use 64-bit Python 3.12 on PATH. Select `python3` on systems where that is the interpreter name. Git is required for checkout-based examples. The default tests and prepared demo run without Codex credentials or Rust Anything.

From the repository root, run

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
python -B -m unittest discover -s scripts
```

To exercise the Windows ZIP, run `./scripts/release-windows.ps1` in PowerShell. For pip packaging, build and verify a local wheel in a fresh directory.

```powershell
python -m pip wheel --no-deps --wheel-dir target/pip-check .
python -B scripts/verify_wheel.py (Get-Item target/pip-check/*.whl).FullName
```

The wheel requires Windows x64 and a stable MSVC Rust toolchain to build. The verifier makes a new virtual environment, installs offline, exercises all three launchers and both demo outcomes, then removes the package. If the system temp folder cannot run pip launchers, pass `--work-dir target`. Never test an untrusted wheel. The [installation guide](INSTALL.md) lists the tools for each workflow. Keep work on a branch. The planner expects its chosen project subdirectory to be clean, including untracked files.

## What to test

- Include a regression test for fixes. Use deterministic inputs and explicit output checks. For timing policy changes, use synthetic pairs so a busy runner cannot change the expected result.
- For new optimizations, cover both a supported case and a refusal or fallback. Check that the original project remains intact.
- Use the [benchmark instructions](benchmarks/README.md) for opt-in package tests. Record versions, baseline and candidate medians, pair counts, the selected implementation and whether a cache was used. Only claim gains for the workload measured.
- Run live Codex tests only with explicit permission to send the project data and use the account. CI must work without private credentials or pre-existing native caches.

## Before opening a pull request

Review `git diff --cached --check` and `git diff --cached --stat`. Keep builds, generated ports, run directories, caches and recordings outside the repository. Use fresh sibling directories for custom output paths. Sanitize any evidence before including it. The [security policy](SECURITY.md) explains how to report sensitive issues.

Describe the user-visible change, test commands and any remaining limits. Update [CLI.md](CLI.md) and the installation guide when behavior or prerequisites change. Keep unrelated cleanup in separate pull requests.

## Licensing

Submit only work you have the right to contribute. Unless explicitly stated otherwise, contributions intentionally submitted for inclusion in Rust Turbo are offered under both the [MIT](LICENSE-MIT) and [Apache-2.0](LICENSE-APACHE) terms so recipients can choose either license.
