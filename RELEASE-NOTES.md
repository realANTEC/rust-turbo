# Rust Turbo 1.0.0-rc.1

Windows x64 preview for Python developers. Start with [INSTALL.md](INSTALL.md).

- Run `turbo demo` to measure a bundled Rust example, or add `--incorrect` to try the correctness gate.
- Choose the prerequisites to check with `turbo doctor --mode demo|plan|cache-only|local|codex`. The default remains Codex.
- Run `turbo auto` to profile a trusted Python job, evaluate scalar ports, batch loops and fuse compatible pipelines. Turbo can export a verified selection or keep the original Python. It leaves the source project in place.
- Inspect saved runs with `report` and `check`. Use `recover` to export an intact checkpoint after an interrupted run.

## Upgrading from 0.11

Extract into a fresh directory and keep your existing installation, source, caches and saved runs. Use fresh output directories. Check a trusted prior run before reusing it. Preserve the original interpreter and dependencies for native extensions. Switch back by invoking the previous executable and its original runs. No system installation or migration is required.

## Limits

Only the scoring example includes native code ready to run. Live port generation needs Rust Anything 6.5.0 and an authenticated Codex CLI. It can send project content to a model and incur costs. Cache-only runs require matching trusted artifacts to accelerate a job. Results depend on workload, environment and test coverage. A matching output on sampled inputs does not establish equivalence for all inputs.

This unsigned preview is intended for evaluation. The manifest lists files, hashes and build dependencies. THIRD-PARTY-NOTICES.txt covers dependency terms. Rust Turbo is licensed under your choice of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
