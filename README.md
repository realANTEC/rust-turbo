# Rust Turbo

Rust Turbo profiles a Python job, tries Rust implementations of its hottest functions, and keeps a change only when the output matches and the whole job runs faster. It works on a copy and can export the selected project to a fresh directory.

**Windows x64 preview · 1.0.0-rc.1** · [Installation](INSTALL.md) · [CLI guide](CLI.md) · [Benchmark results](benchmarks/README.md#phase-15-windows-release-candidate) · [Release notes](RELEASE-NOTES.md)

## Try the demo

To build from source, use Git, 64-bit Python 3 and a recent stable Rust toolchain with a linker. If you already have a checkout, start at its root and skip the first two commands. They build the CLI and a small native scoring library. No Codex account or Rust Anything installation is needed.

```sh
git clone https://github.com/realANTEC/rust-turbo.git
cd rust-turbo
cargo build --locked --release --workspace
cargo run --locked --release --bin turbo -- demo --project examples/scoring
```

If you have the Windows ZIP, [verify it](INSTALL.md#windows-x64-portable-archive) and extract the whole directory. With 64-bit Python on PATH, run these commands from the extracted folder.

```powershell
.\turbo.exe doctor --mode demo
.\turbo.exe demo
.\turbo.exe demo --incorrect
```

The demo compares two implementations on six million records. The last command deliberately returns exit code 3 to show how a wrong answer is rejected before timing.

## Find a candidate

Install Git and [Rust Anything](https://github.com/erkamyaman/rust-anything) 6.5.0 for discovery. From a clean checkout, install the CLI and profile the bundled text-processing example. This executes the workload locally without a model call.

```sh
cargo install --locked --path .
turbo doctor --mode plan
turbo plan --project examples/pipeline -- python bench.py
```

Use `python3` where appropriate. The plan ranks functions and explains skipped candidates. For your own job, point `--project` at a clean, trusted project with a repeatable driver and stable, nonempty output.

## Optimize a job

The following command **authorizes live Codex calls** for missing ports. Source, inputs and diagnostics may reach the model and incur costs. Review the [tool requirements](INSTALL.md#tools-by-command) and [data handling guidance](SECURITY.md) first. Use synthetic inputs and a workload that is safe to run repeatedly.

```sh
turbo doctor
turbo auto --project examples/vowels --out ../vowels-run --export ../vowels-app --agent codex --test python check.py -- python bench.py
turbo report ../vowels-run
```

Turbo tries individual functions, batches and compatible pipelines. It checks output and times five alternating pairs. A candidate needs at least four wins and a median runtime reduction of at least 5% on a sufficiently stable baseline. If no candidate qualifies, Turbo can export the original Python snapshot. See [how decisions work](CLI.md#how-the-decision-works).

For a trusted existing cache, replace `--agent codex` with `--cache-only --cache ../turbo-ports` and choose fresh output directories. This skips model calls and compilation. Cached native extensions still execute on your machine.

## What we measured

Seven of eight package workloads ran faster in a Windows x64 preview test. Selected speedups ranged from 2.00× for XlsxWriter short labels to 19.44× for long catalog descriptions. The full Mistune Markdown parser stayed on Python. All eight exports matched Python on the tested inputs.

These [measurements](benchmarks/README.md#phase-15-windows-release-candidate) used synthetic data, real Python packages and previously built ports. They exclude optimization time. Check your own inputs and tests before relying on a generated implementation.

## Project resources

- [Report a bug or request a feature](https://github.com/realANTEC/rust-turbo/issues/new/choose)
- [Contributing and running tests](CONTRIBUTING.md)
- [Security and private reporting](SECURITY.md)
- [Third-party components](THIRD-PARTY.md)
- [Release process](LAUNCH.md) and [development history](MVP.md)

## License

Rust Turbo is available under your choice of the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE). Third-party components retain their own licenses.
