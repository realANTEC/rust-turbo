# Rust Turbo

Rust Turbo profiles a Python job, tries Rust implementations of its hottest functions, and keeps a change only when the output matches and the whole job runs faster. It works on a copy and can export the selected project to a fresh directory.

**Windows x64 preview · 1.0.0-rc.2** · [Installation](INSTALL.md) · [CLI guide](CLI.md) · [Benchmark results](benchmarks/README.md#milestone-2-pip-installation) · [Release notes](RELEASE-NOTES.md)

## Install with pip

Use 64-bit Python 3.9 or newer on Windows x64. The [GitHub prerelease](https://github.com/realANTEC/rust-turbo/releases/tag/v1.0.0-rc.2) includes the CLI and a compiled demo. Neither Rust nor Codex is needed to try it.

```powershell
python -m pip install "https://github.com/realANTEC/rust-turbo/releases/download/v1.0.0-rc.2/rust_turbo-1.0.0rc2-py3-none-win_amd64.whl#sha256=a6d0810fdf8425efc9d48c85b6033b5189a0717380453c7a37ffa3efde3f6185"
turbo doctor --mode demo
turbo demo
```

If `turbo` is already in use or the Python scripts directory is missing from PATH, run `python -m rust_turbo demo`. The wheel also installs the `rust-turbo` alias. The package is distributed through GitHub. Use the full URL above for this preview.

The demo compares Python and Rust on six million records. Try `turbo demo --incorrect` to see a wrong answer rejected before timing (exit 3). See [installation](INSTALL.md) for virtual environments, source builds and the portable ZIP.

## Find a candidate

Install Git and [Rust Anything](https://github.com/erkamyaman/rust-anything) 6.5.0 for discovery. With the CLI installed, profile the text-processing example in this repository. This executes the workload locally without a model call.

```sh
git clone https://github.com/realANTEC/rust-turbo.git
cd rust-turbo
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

We tested the pip-installed CLI on Windows x64. Seven of eight package workloads ran faster. Selected speedups ranged from 1.97× for XlsxWriter short labels to 18.99× for long catalog descriptions. The full Mistune Markdown parser stayed on Python. All eight exports matched Python on the tested inputs.

These [measurements](benchmarks/README.md#milestone-2-pip-installation) used synthetic data, real Python packages and previously built ports. They exclude optimization time. Check your own inputs and tests before relying on a generated implementation.

## Project resources

- [Report a bug or request a feature](https://github.com/realANTEC/rust-turbo/issues/new/choose)
- [Contributing and running tests](CONTRIBUTING.md)
- [Security and private reporting](SECURITY.md)
- [Third-party components](THIRD-PARTY.md)
- [Release process](LAUNCH.md) and [development history](MVP.md)

## License

Rust Turbo is available under your choice of the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE). Third-party components retain their own licenses.
