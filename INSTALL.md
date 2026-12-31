# Install Rust Turbo

## Windows x64 pip installation

Start with 64-bit Windows Python 3.9 or newer and pip. The wheel contains the native CLI and a prepared Rust demo. There are no Python runtime dependencies. The example below creates an isolated installation without requiring activation, administrative access or a change to PATH.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install "https://github.com/realANTEC/rust-turbo/releases/download/v1.0.0-rc.2/rust_turbo-1.0.0rc2-py3-none-win_amd64.whl#sha256=a6d0810fdf8425efc9d48c85b6033b5189a0717380453c7a37ffa3efde3f6185"
.\.venv\Scripts\turbo.exe doctor --mode demo
.\.venv\Scripts\turbo.exe demo
```

If an environment is already active, use `python -m pip install` with the same URL and run `turbo demo`. The URL pins the tested GitHub artifact by checksum. The wheel version `1.0.0rc2` corresponds to `turbo --version` reporting `1.0.0-rc.2`. This preview uses GitHub Releases. Installing by name from the public package index is not part of this release.

- For offline use, download [the wheel](https://github.com/realANTEC/rust-turbo/releases/tag/v1.0.0-rc.2), verify its SHA-256 against the value above and run `python -m pip install --no-index .\rust_turbo-1.0.0rc2-py3-none-win_amd64.whl` from its directory.
- If another application uses `turbo`, use a dedicated virtual environment. Both `rust-turbo` and `python -m rust_turbo` run the same CLI. A bare `python` inside a Turbo command uses the installing interpreter's directory first. Pass the full interpreter path when reusing native caches built in another environment.
- An unsupported wheel error usually means the interpreter targets another platform or architecture. Check with `python -c "import sysconfig; print(sysconfig.get_platform())"`. This wheel requires `win-amd64`. For other platforms, see [the Cargo instructions](#from-a-checkout).
- To update, use `python -m pip install --upgrade` with the new trusted wheel URL. To remove, use `python -m pip uninstall rust-turbo` in the same environment. Your own projects, exports and caches remain on disk.

### Beyond the demo

Use `turbo doctor --mode plan` to check Python, Git and Rust Anything 6.5.0. With Cargo and the platform build tools installed, run `cargo install rust-anything --version 6.5.0 --locked` if you need the engine. The wheel does not install external tools or sign in to Codex.

From your own trusted Python project directory, preview a deterministic driver with `turbo plan -- python bench.py`. Use `turbo doctor --mode cache-only` before reusing local ports or `turbo doctor` before live generation. The latter checks the compiler, Codex CLI and sign-in too. See [tools by command](#tools-by-command). The additional vowels and pipeline examples are in the source repository and portable ZIP.

## Windows x64 portable archive

Use a trusted copy of the archive. Compare its SHA-256 with the digest from the release owner before running any files. A checksum delivered beside the ZIP alone cannot authenticate its publisher. This preview is unsigned.

```powershell
$name = 'rust-turbo-1.0.0-rc.2-windows-x64'
Get-FileHash "$name.zip" -Algorithm SHA256
Get-Content "$name.zip.sha256"
Expand-Archive "$name.zip" -DestinationPath .\preview
Set-Location ".\preview\$name"
.\turbo.exe --version
.\turbo.exe doctor --mode demo
.\turbo.exe demo
```

Keep the whole folder together. The demo needs 64-bit Python 3 with ctypes on PATH. Pass `--python PATH` to both commands for another interpreter. It checks a prepared Rust DLL against Python and measures six million records per execution. Try `.\turbo.exe demo --incorrect` to see a failed candidate rejected before timing (exit 3). No model, compiler, Git, administrator privileges or changes to PATH are needed for this demo. The ZIP includes two more Python projects for planning and optimization.

Choose `doctor --mode plan`, `--mode cache-only` or `--mode local` before the corresponding workflow. Plain `doctor` checks the full Codex toolchain. These checks cannot confirm cache compatibility or the behavior of a particular project. Only run trusted workloads, extensions and caches. Workload copies do not isolate network or filesystem side effects.

## From a checkout

Install a recent stable Rust toolchain with Cargo and the platform linker. On Windows x64, `python -m pip install .` from the project root builds a wheel locally using Hatchling and the MSVC Rust toolchain. This route can download build dependencies. To build the CLI directly with Cargo, follow the steps below.

From the Rust Turbo project folder, install the binary on your Cargo PATH.

```sh
cargo install --locked --path .
turbo --version
turbo doctor
```

For the demo from a source install, run `cargo build --locked --workspace --release` and `turbo demo --project examples/scoring` from the checkout. Cargo installs only the executable.

If another program is already called `turbo`, use `cargo install --locked --path . --root ./local` and run `./local/bin/turbo` explicitly. To remove the default Cargo installation, run `cargo uninstall rust-turbo`. Deleting the extracted folder removes the portable copy.

## Tools by command

| Command | Requirements |
| --- | --- |
| `report`, `export` | A saved run directory. Exported extensions need the original Python environment and platform. |
| `compare` | The two working directories and the program you want to measure. |
| `check`, `recover` | A trusted run made with Turbo 0.11 or later. Both commands work without Python, Rust or Codex. |
| `verify` | The saved run, the original Python interpreter, the same project test if configured and space for temporary copies. |
| `plan` | Python 3, Git and Rust Anything 6.5.0 on PATH. |
| `pipeline` | A trusted scalar or batch run and the batch build tools. Checksum pipelines also use the Cargo crate `crc32fast`. |
| `batch` | A retained scalar run, its Python 3.9+ environment, Rust Anything 6.5.0 and the Rust build tools. The first build may fetch Rayon via Cargo. No Codex sign-in required. |
| `optimize --agent codex` | The planning tools, Rust with rustfmt and Clippy, platform linker, Python development files, and an authenticated Codex CLI. |
| `cache import` | An intact, trusted scalar, batch or pipeline run and the same Python interpreter. |
| `batch --cache-only`, `pipeline --cache-only` | The original Python environment, Rust Anything 6.5.0 and a matching native build in a trusted cache. No compiler or Codex required. |
| `optimize --cache-only` | The planning tools and a trusted cache for this Python environment. No Codex or compilation required. |
| `auto` | Same prerequisites as `optimize` for the chosen agent or cache mode. Live runs also need the batch and pipeline build tools. |

For planning and optimization, use [Rust Anything](https://github.com/erkamyaman/rust-anything) 6.5.0. If you have a sibling checkout of that version, run `cargo install --locked --path ../rust-anything` from the Rust Turbo source directory when the engine is missing. Install rustfmt and Clippy with `rustup component add rustfmt clippy`. On Windows use the MSVC Rust toolchain and Visual Studio C++ build tools. Sign in with `codex login`. Use `doctor --python PATH` for a non-default interpreter. Doctor checks command availability, versions and sign-in. It cannot guarantee model access, a functioning linker, or registry connectivity.

## First run

From the extracted folder, preview the candidates locally. The workload runs in a separate copy. Use trusted code and repeatable jobs with stable, nonempty output and no external writes.

```powershell
.\turbo.exe plan --project examples/pipeline -- python bench.py
```

The next command uses live Codex, can send source and example data to the model, and consumes account usage. Automatic discovery considers experimental functions confirmed by two profiles. With Python 3.9 or newer, Turbo can also isolate annotated methods and their local helpers. Add `--discovery recommended-only` to both commands to restrict automatic selection to engine recommendations. Use a fresh output directory. Add `--model NAME` if your configured model is unavailable.

```powershell
.\turbo.exe optimize --project examples/pipeline --out my-run --agent codex --target 2 --max-candidates 3 --test python check.py -- python bench.py
.\turbo.exe report my-run
```

Add `--cache ../turbo-ports` to the live command to save verified ports automatically. To reuse an existing scalar run without calling Codex, run the commands below. Keep the cache private and outside your project. It contains native code, source and recorded examples. Use a new directory if installed dependencies change.

```powershell
.\turbo.exe cache import my-run --cache ../turbo-ports
.\turbo.exe optimize --project examples/pipeline --out warm-run --cache ../turbo-ports --cache-only --target 2 --test python check.py -- python bench.py
```

After a gain is retained, recheck the timings and export a local runnable copy.

```powershell
.\turbo.exe verify my-run --test python check.py -- python bench.py
.\turbo.exe export my-run --out optimized
python .\optimized\bench.py
```

Use `turbo` instead of `.\turbo.exe` for a Cargo installation. Substitute `python3` where appropriate. Keep the run directory private. It can contain recorded arguments, model logs and local paths.

## Optimize the entire job

Use `auto` to run scalar search, batching and fusion with one command. The first example authorizes Codex for missing scalar ports and can send project code and inputs to the model. Run it only on trusted projects with repeatable workloads. Use fresh output and export directories.

```powershell
.\turbo.exe auto --project examples/vowels --out full-run --cache ../turbo-ports --agent codex --export optimized-app --test python check.py -- python bench.py
```

To reuse a trusted cache without invoking Codex or building new artifacts, use the following command.

```powershell
.\turbo.exe auto --project examples/vowels --out repeat-run --cache ../turbo-ports --cache-only --export repeat-app --test python check.py -- python bench.py
```

To use cached scalar ports and allow local Rust compilation without invoking Codex, replace `--cache-only` with `--agent local`. This mode requires a trusted cache and the Rust build tools. Missing scalar ports are skipped.

The automatic planner groups compatible loops and tries up to four local passes by default. Increase `--target` and `--max-candidates` to give scalar search room to find more functions. Set `--max-passes` between 1 and 32 to bound subsequent batch and pipeline work. A pass can fuse up to eight compatible calls and a reduction.

The scalar target limits agent work. The time budget covers all stages. Each supported local stage competes against the current selection, even if an earlier stage was skipped or rejected. Open `report.md` in the run directory to see the decisions. The optional export contains the selected Python project and any retained extensions. If no port qualifies, it contains the original snapshot. Exit 0 means a verified gain survived, 3 means scalar proposals were rejected and 4 means no conclusive gain.

## Check and recover a run

The default `--timeout` is 60 seconds per workload or project test. The default `--engine-timeout` is 900 seconds per Rust Anything step. Adjust the second limit for long builds. The shared time budget controls when Turbo can start another stage.

```powershell
.\turbo.exe check full-run --json
.\turbo.exe recover full-run --out recovered-app
.\turbo.exe recover full-run --previous --out earlier-app
```

A successful check confirms that the saved files match their recorded digests. Read the reported state separately to see if optimization finished. Recovery exports the most recent intact accepted copy or the intact Python baseline. It can use the previous report when the latest JSON is unreadable. Use `--previous` to skip a healthy current selection. Each export needs a fresh directory outside the run. Keep the reports and caches private and trusted.

## Batch a retained port

The optional `--cache` directory works across scalar, batch and pipeline runs. On a native hit, Turbo skips compilation and checks every output again. A matching automatic size entry also skips screening. To use only cached builds, supply both `--cache` and `--cache-only`. A native miss keeps the previous selection and exits with code 4. A missing size entry can still trigger local timing runs.

```powershell
.\turbo.exe batch scalar-run --out batch-first --cache ../turbo-ports --test python check.py -- python bench.py
.\turbo.exe batch scalar-run --out batch-again --cache ../turbo-ports --cache-only --test python check.py -- python bench.py
.\turbo.exe pipeline batch-first --out fused-first --cache ../turbo-ports --test python check.py -- python bench.py
.\turbo.exe pipeline batch-first --out fused-again --cache ../turbo-ports --cache-only --test python check.py -- python bench.py
```

Use `cache import batch-first --cache ../turbo-ports` to seed a second cache from a completed run. For a pipeline built over a retained batch, add `--scalar scalar-run` to its import so Turbo can verify the original build inputs. A cache entry is a proposal. The previous checkpoint stays selected unless fresh measurements justify a change.

For a trusted scalar run whose root-level driver maps one independent, pure function, supply its original command and tests again. The default size search runs locally and makes no model calls.

```powershell
.\turbo.exe batch scalar-run --out tuned-run --test python check.py -- python bench.py
.\turbo.exe report tuned-run
```

Pin a chunk size with `--size 1024` or use `--standard` for Rust Anything's original two-call batch binding. Turbo only selects a batch after verifying individual results and measuring a gain against both scalar Rust and original Python. Use `export` on the new run to copy the selected files.

## Run compatible functions together

```powershell
.\turbo.exe pipeline tuned-run --out pipeline-run --test python check.py -- python bench.py
.\turbo.exe report pipeline-run
.\turbo.exe verify pipeline-run --test python check.py -- python bench.py
.\turbo.exe export pipeline-run --out pipeline-export
```

Use the original commands and a new output directory. The driver must have a supported independent chain, integer sum or text checksum loop. Turbo compares the pipeline with the previous selection and original Python. The selected version remains available through `export` even if no pipeline qualifies.
