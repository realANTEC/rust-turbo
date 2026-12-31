# Rust Turbo CLI guide

See [the quick start](README.md) and [installation guide](INSTALL.md) for prerequisites. The examples below assume `turbo` is on PATH and the current directory is the repository root. Use fresh, private output folders. [Review data handling](SECURITY.md) before enabling an agent.

## Commands

| Command | What you get |
| --- | --- |
| `demo` | A prepared comparison and an optional negative control. |
| `doctor` | Setup checks for `demo`, `plan`, `cache-only`, `local` or `codex` (default). |
| `plan` | A local profile saved as `profile.json` in a new run directory. |
| `auto` | Scalar search, automatic batching and fusion, one report and an optional runnable export. |
| `optimize` | Live Codex ports, a selected checkpoint, Markdown and JSON reports. |
| `cache import` | Import verified scalar ports, batch builds and fused pipelines from trusted local runs. |
| `batch` | Tune native batch size and data conversion for one retained port without model calls. |
| `pipeline` | Run compatible function chains and reductions together in Rust. |
| `report` | A summary of a saved optimization without executing the project. |
| `check` | Verify saved file digests without running the project. |
| `recover` | Export the newest intact accepted checkpoint, falling back to the original Python snapshot. |
| `verify` | Run native-call checks and a new paired comparison on disposable copies. |
| `export` | A runnable copy with the selected local extensions. |
| `compare` | A correctness and timing decision for two prepared directories. |

All commands except `cache import` and `export` support `--json`. Use `turbo COMMAND --help` for options.

## Run all stages with one command

Start with a trusted Python project and a deterministic workload. This command authorizes live Codex calls for missing scalar ports. Source, examples and diagnostics may reach Codex and consume account usage.

```powershell
turbo auto --project examples/vowels --agent codex --cache ../turbo-ports --out full-run --export optimized-app --test python check.py -- python bench.py
```

For local reuse without Codex, compilation or cache writes, use `--cache-only` and a trusted cache. The input is always the original project. Output and export directories must be fresh and outside it.

```powershell
turbo auto --project examples/vowels --cache ../turbo-ports --cache-only --out repeat-run --export repeat-app --test python check.py -- python bench.py
```

Use `--agent local --cache DIR` when you have trusted scalar ports and want to build new batches or pipelines without calling Codex. It skips missing scalar ports and can write verified builds to the cache. For example, to explore several functions in a single driver, run

```sh
turbo auto --project links --agent local --cache ../turbo-ports --max-candidates 3 --target 10 --max-passes 3 --out local-run --test python check.py -- python multi.py
```

1. Scalar search profiles a fresh snapshot and measures individual ports. The `--target` and `--max-candidates` limits apply here. A higher target can allow discovery of a second hot function.
2. Each local pass scans the latest selection for an untried retained function, newest first. Turbo groups compatible independent maps with the same binding, adapter and output handling. It tries a batch, then a pipeline for that function if applicable. A successful pipeline replaces that pass's batch and preserves earlier groups. The next pass replans from the latest winner. Use `--max-passes N` to limit this search (default 4, range 1–32). The search stops early when no matching sites remain. `--size N` pins the chunk size. Otherwise each proposed group is tuned independently.
3. Each trial works on a separate copy. It must pass the native checks, project tests and paired comparisons with the current selection and original Python. A skipped, rejected, noisy or failed optional trial keeps the verified checkpoint. A damaged reference interrupts the run. The shared `--budget-seconds` limit stops new stages and allows active work to finish.
4. `--export` copies the selection without build files or recordings. If no scalar port qualifies, the export contains the original Python snapshot. The exit code reflects the final gain, so a rejected pipeline can still leave a successful run.

For example, [multi.py](benchmarks/links/multi.py) contains two width comprehensions and an independent URL checksum loop. The two width sites share one binding and are assessed together. Every rewritten site must execute during the audit. A later proposal must preserve the native counts of earlier groups. Each primary function gets one group per run. Incompatible sites for the same function stay unchanged. Ports folded into a retained pipeline are excluded from later passes.

Use `turbo report full-run` to inspect all stages. With `--json`, stdout contains one report. See `automation.selected_stage`, `automation.scalar_stop`, `automation.notes`, `automation.passes`, `batch`, `pipeline` and `selected`. The first pass uses the original report fields. `automation.additional` holds later proposals with their pass number, driver lines, stages, audit counts and comparisons. Line numbers refer to the driver entering that pass. For a native selection, use `turbo verify full-run --test python check.py -- python bench.py`. The run directory is self-contained. `turbo cache import full-run --cache ../another-cache` imports accepted scalar ports and correctness-checked local builds, including measured trials that lost on speed.

## Optimize multiple functions

Install Rust Anything 6.5.0, Git, a signed-in Codex CLI with `codex exec`, Python 3, and a Rust toolchain with Cargo, rustfmt, Clippy and the platform linker. The first build may need Cargo registry access. Run from the directory containing this guide.

```powershell
turbo optimize --project examples/pipeline --out my-run --agent codex --target 2.0 --max-candidates 3 --test python check.py -- python bench.py
```

This is a **live Codex invocation**. Use trusted projects and synthetic inputs. Source code, examples and diagnostics can be sent to Codex and consume account usage. Only the generated working copy is intended to change. A copy cannot contain external side effects, so choose a deterministic command that can run repeatedly without writing to external systems.

- For a clean Git project, Turbo copies tracked files within the chosen directory. For a standalone example outside Git, it copies Python sources only. Use ordinary files, no symlinks or pre-existing `rust/` ports. Install dependencies outside the project. Use a project-relative entry script and keep the hot function in an imported module.
- The default `--discovery auto` can now spend agent turns on experimental functions. Use `--discovery recommended-only` for the previous automatic selection policy. Both commands support a single named candidate via `--function NAME`. Selecting an experimental function by name still requires `--allow-experimental`.
- `--model MODEL` overrides the configured Codex model for one run. Turbo uses the normal Codex login and configuration, requesting workspace-write in the generated crate and the run's Cargo build directory. The installed CLI must support `exec`, `--sandbox workspace-write`, `--add-dir` and `--ephemeral`.
- `--out PATH` selects a new directory outside the project. Its parent must exist. Without this option Turbo creates a timestamped sibling. `--json` also prints the saved report. Progress goes to stderr. Use separate limits for individual workload and Rust Anything invocations.

| Option | Default | Behavior |
| --- | ---: | --- |
| `--target` | 1.30 | Stop once original median divided by combined median reaches this value. Must be greater than one. |
| `--max-candidates` | 3 | Count every attempted function, including rejections. |
| `--rounds` | 2 | Limit Codex turns per function, including repairs. |
| `--budget-seconds` | 1800 | Stop scheduling profiles and ports when this much time has elapsed. Work already started can finish after the deadline. |
| `--engine-timeout` | 900 | Limit each Rust Anything invocation in seconds, including profiling, generation and builds. |
| `--timeout` | 60 | Limit each Turbo test, native probe and timed invocation in seconds. |

### Incremental optimization

Add `--cache ../turbo-ports` to a live run to reuse matching native ports and save newly accepted ones. Without this flag no shared cache is read or created. Use a private directory outside the project and run. If you already have a trusted, unmodified scalar run, you can seed the cache and try it without calling Codex.

```powershell
turbo cache import my-run --cache ../turbo-ports
turbo optimize --project examples/pipeline --out cached-run --cache ../turbo-ports --cache-only --target 2 --test python check.py -- python bench.py
turbo report cached-run
```

Use `--python PATH` on import if needed. The interpreter must match the saved run. Use `--agent codex` **instead of** `--cache-only` to authorize generation on misses. In cache-only mode misses count toward the candidate limit and leave the last accepted copy intact. If every attempt misses, the result is inconclusive (exit 4).

Turbo profiles the current project. For each eligible candidate it hashes the original module and transitive local Python imports, package initializers, isolated helpers and bridge information. Recognized dynamic imports conservatively include all Python files. The key also covers the interpreter path, version, ABI, platform, Rust Anything version and cache format. Module edits invalidate the entire module, even comments. A driver edit can reuse unchanged imports. Installed dependencies, data files and arbitrary runtime imports are outside this static analysis. Use a fresh cache when changing those inputs.

Each immutable entry contains an enabled module and one native crate, including Rust sources, replay examples and engine metadata. Turbo checks the entry digest, native build hash and reversible switch, then runs fresh native probes, project checks and incremental and overall comparisons. Prior replay counts are historical. A hit can still lose on correctness or performance. See `attempts[].cache` in JSON for the key, hit, store and warning fields. Use the resulting scalar run with `batch`, `pipeline`, `verify` or `export` as usual. The same directory can hold [batch and pipeline builds](#reuse-native-builds-and-chunk-sizes).

**Trust only your own intact runs and cache directories.** Entries contain executable code and potentially sensitive input data. Checksums detect accidental changes and do not authenticate their source. Corrupt entries are skipped and left untouched. With Turbo stopped, remove the affected key directory or choose a fresh cache. Saved runs and exports are self-contained.

### How automatic discovery works

`plan` and `optimize` use the same [selection policy](src/discovery.rs). Each invocation profiles a fresh copy. Rankings can vary with machine load. To compare modes without calling Codex, run these commands from the checkout.

```sh
turbo plan --project examples/pipeline --discovery recommended-only -- python bench.py
turbo plan --project examples/pipeline --discovery auto --json -- python bench.py
```

1. Start with Rust Anything's portable candidates. Exclude the entry script, ambiguous names, previous attempts and modules with an accepted port. Recommended candidates keep their original priority.
2. For experimental candidates, require at least 10% of the workload, 20 calls, a 1.06× estimated ceiling and a profile lasting at least 300 ms. Use direct time for conventional candidates. For isolated computations, use inclusive time because the generated function includes its helpers.
3. If any experimental candidates qualify, take one more profile for the whole group while the time budget allows. Match each unique name, file, source line and isolated dependency list. Require the same thresholds on both runs and a lower share at least two thirds of the higher share. Rank confirmed experiments by the lower share, after recommendations.
4. A skipped function costs no agent turns. The plan's JSON stores rank, reasons and measurements in `candidates[].review`. A null rank means skipped. When no candidate qualifies, the table can show up to five hot functions outside the supported set.

The thresholds are heuristics. The self-time share is measured under the profiler and the ceiling is an upper bound. Every port still needs replay, native execution and an unprofiled workload improvement.

### Python class methods and dependencies

With Python 3.9 or newer, automatic discovery also inspects hot definitions in otherwise unsupported units. The [source analyzer](src/isolate.py) uses Python's AST to identify instance, static and class methods, plus functions with project-local dependencies. Preview the [Mistune example](benchmarks/README.md) after preparing its benchmarks.

```sh
turbo plan --project ../bench-projects/mistune -- python renderer.py
turbo plan --project ../bench-projects/mistune --function HTMLRenderer.block_html --allow-experimental -- python renderer.py
```

Turbo looks for scalar arguments, results and read-only fields annotated as `str`, `bool`, `int` or `float`. It can follow simple instance helpers, local functions, explicit imports including relative aliases, and literal constants through a bounded chain. The plan lists the receiver fields and helpers in `candidate.bridge`. Stateful parsers, object graphs, generators, dynamic callbacks and arbitrary third-party imports remain outside this path.

For a selected method, Turbo inserts a guarded call inside the original signature in the disposable trial. The generated module takes current field values as arguments. Subclasses of instance and class methods and unexpected scalar types use the original Python body. Keep the generated `turbo_*.py` file with the exported project. Use stable class definitions, helper bindings and constants. Static analysis cannot account for arbitrary monkey-patching, descriptors or runtime changes to globals.

Before any port request, the adapted Python must pass the project checks and match the previous checkpoint's workload output. Rust Anything then profiles the generated module and must independently qualify it. Selection never authorizes a port of the surrounding class or package. A rejected trial leaves the previous checkpoint untouched.

### Batch independent calls

After `optimize` retains a native port, use `batch` on its saved run. Supply the same test, interpreter, root-level driver and arguments. Use a new output directory for each trial. This example assumes a saved XlsxWriter [catalog run](benchmarks/README.md).

```sh
turbo batch catalog-run --out catalog-batched --size auto --test python check.py -- python catalog.py
turbo report catalog-batched
turbo verify catalog-batched --test python check.py -- python catalog.py
turbo export catalog-batched --out catalog-export
```

Turbo chooses the last accepted port unless you give `--function NAME` or `--function Class.method`. The [planner](src/batch_plan.py) looks for one independent mapping in the driver, such as `[width(s) for s in descriptions]`. It also supports simple `range` loops that build an input and append, add or checksum the result. One leading argument varies. Other arguments must have supported defaults or come from fixed receiver fields. Standalone commands skip ambiguous matches. Use `auto` for multiple compatible sites. Filters and detected loop-carried dependencies are skipped.

Use only pure, independent calls on ordinary values with stable bindings and receiver state. The transformation can read ahead and execute items in parallel. Avoid side effects, input-dependent exceptions, mutable iterators and custom operators. The checks cover the workload you supply. They cannot prove independence for other inputs.

#### Adaptive sizing and conversion

`--size auto` is the default. Turbo runs a 256-item pilot, then [screens chunk sizes](src/optimize/report/batch/tune.rs) starting at 64, 256, 1,024 and 4,096, plus an upper bound. That bound is the smallest of the job's item count, 16,384 and an estimated 12 MiB divided by the largest observed input and output pair. It has a minimum of three. The estimate uses Python object sizes and does not cap total process memory.

Each size gets three fresh processes in rotating order. A failure or output mismatch disqualifies that size. Turbo chooses the lowest median, breaking ties in favor of smaller chunks. It then audits and benchmarks that configuration separately. Tuning takes up to 15 extra workload invocations plus the pilot and scalar reference. Exports contain the chosen size and never run the search. To pin a size, pass `--size N` with 3–65,536 items.

The [runtime](src/batch_runtime.py) yields results in input order, including the short final chunk. On supported Rust Anything 6.5.0 string mappings Turbo adds a [one-call PyO3 function](src/optimize/report/batch/owned.rs) to the trial binding before building and checking it. It moves each input string into the port, removing the second Rust string copy. When the driver immediately encodes results as strict UTF-8 for a checksum, the binding can return Python bytes directly. Other codecs stay in Python. Unrecognized signatures and custom indexes keep the original two-call binding. Use `--standard` to force that binding.

For pure string-to-integer or string-to-boolean list comprehensions over lists or tuples, Turbo samples up to 4,096 inputs. If at least a quarter are repeats, it sends each distinct string once per chunk and restores the original order and multiplicity. This optimization requires exact strings and value-based results. It discards each dictionary after its chunk.

On a native cache miss, Turbo normally rebuilds a separate copy with Rust Anything, replays the original cases and checks the engine gate. An untimed audit compares every mapped result and its type with the scalar call. Both the comparison with scalar Rust and the comparison with original Python must meet the [timing thresholds](#how-the-decision-works). Exit 0 selects `batch-trial`. Exit 3 or 4 keeps the scalar checkpoint available for verification and export. The original run is unchanged. In `report.json`, `batch.tuning` contains the screening samples, `batch.calls` counts chunks, and `batch.transferred` counts inputs sent to Rust. Each chunk makes one native call when `batch.owned` is true and two otherwise. The top-level speedup always describes the selected version.

### Run a cross-function pipeline

`turbo pipeline` starts with a trusted scalar run or the output of `turbo batch`. It uses the original root-level driver and the retained Rust sources, with no model calls. For example, after the [Mistune renderer benchmark](benchmarks/README.md) has a selected batch, run the following commands.

```sh
turbo pipeline html-batched --out html-pipeline --test python check.py -- python renderer.py
turbo report html-pipeline --markdown
turbo verify html-pipeline --test python check.py -- python renderer.py
turbo export html-pipeline --out renderer-export
```

The planner tries retained functions from newest to oldest and selects the first with a single eligible mapping. Use `--function NAME` to choose the first stage explicitly, such as `encode` in `width(encode(url))`. Chunk sizes are tuned by default. Pin a size with `--size N`. Each run tries one pipeline.

| Driver pattern | Rust execution |
| --- | --- |
| `[width(encode(s)) for s in strings]` | Pass the first port's owned string directly to the second port. Only the widths return to Python. |
| `total += width(encode(url))` | Keep both stages and the integer sum in Rust. Return a partial sum to Python per chunk. |
| `out.append(padded_width(label))` | For a recognized wrapper, fuse the optional empty-string guard and constant integer adjustment with the width calculation. |
| `checksum = zlib.crc32(render(text).encode(), checksum)` | Encode and update CRC32 in order with the previous chunk's checksum. Strict UTF-8 and ASCII are supported. |

Use pure, stable, independent calls on exact string inputs. Turbo can fuse up to eight nested calls, optionally followed by a reduction. Every function must be retained. Each intermediate value must be a Rust `String`. Downstream ports must be standalone unary functions taking `String` and returning `Result<String, String>` or `Result<i64, String>` with dependencies available in the first crate. Turbo copies each downstream port into its own module in the disposable trial. A repeated primary call reuses its original default arguments. The runtime checks the native origin of every binding and replays the chain in order during audit. Custom indexes, arbitrary callbacks, mutable state, general Python expressions, exceptions and dynamic binding changes are outside this scope. An ordinary list map without another eligible stage remains a batch job.

The [generated binding](src/optimize/report/batch/pipeline.rs) runs the map in parallel and combines outputs in input order. Only an untimed audit sends each mapped value back for comparison with the original scalar calls. In normal execution, a reduction returns one number per chunk. For a list result, the final values cross the boundary. The comparison uses the previous **selected** version, including a retained batch, then checks original Python. On a rejection or skip the previous version stays selected. Read `pipeline.stages`, `pipeline.tuning`, `pipeline.incremental` and `pipeline.overall` in `report.json`. The earlier `batch` record describes the previous trial.

### Reuse native builds and chunk sizes

Both `batch` and `pipeline` accept `--cache DIR`. Use a private directory outside the reference and output runs. Repeat a command with a fresh `--out` path to try the cache. For instance, with a retained Mistune scalar port, run the following commands.

```powershell
turbo batch html-scalar --cache ../turbo-ports --out html-batched --test python check.py -- python renderer.py
turbo pipeline html-batched --cache ../turbo-ports --out html-fused --test python check.py -- python renderer.py
turbo pipeline html-batched --cache ../turbo-ports --cache-only --out html-repeat --test python check.py -- python renderer.py
```

The [cache implementation](src/optimize/report/batch/artifact.rs) uses two independent entries.

- **Native build.** The key includes the engine, Turbo version, platform, Python interpreter and ABI, local dependencies, inputs to the participating Rust crates, recordings, conversion options, ordered stages and reduction. Changing a downstream Rust function or switching to `--standard` causes a miss. Turbo recreates the Python driver and runtime from the current plan.
- **Chunk size.** The automatic screening key also includes the baseline snapshot, command arguments, conversion strategy, available parallelism and `RAYON_NUM_THREADS`. A driver edit that preserves the native plan can trigger fresh screening without recompilation. A fixed `--size` skips screening and may use the same native build.

On a hit Turbo checks the artifact digest, recorded library hash and scalar inputs. The replay and engine gate evidence comes from the saved build. Every run still probes the scalar binding, compares each mapped item against scalar execution and reruns the current tests and paired timings. Builds that complete correctness checks but lose on timing can be reused for measurement. They never carry a previous selection decision into the new run. Failures during testing, output checks or the audit cannot seed a build.

Use **`--cache-only`** with `--cache` to disable compilation and cache writes. A native miss or damaged build leaves the previous checkpoint selected and returns exit 4. If only screening is missing or damaged, automatic sizing still runs locally. See `batch.cache` or `pipeline.cache` for `native` and `tuning` details. The stage's `elapsed_ms` excludes earlier optimization stages.

To seed a cache from earlier completed stages, import each trusted run. For a pipeline built from a retained batch, supply the original scalar run too. Its original crate sources are needed to validate the pipeline inputs. Use a new cache when changing machines or installed dependencies.

```powershell
turbo cache import html-batched --cache ../another-cache
turbo cache import html-fused --cache ../another-cache --scalar html-scalar
```

### What gets verified

Before the first agent turn Turbo checks the baseline test (if supplied), requires nonempty stdout and compares two runs for stable output.

1. Rust Anything profiles the trial and handles recording, generation, build, replay, its verification gate and its function benchmark. Turbo checks the returned file, name, stage, failed checks, match count and timing. Only a successful `on` stage qualifies.
2. Turbo asks the engine to disable the port, checks the restored files against the snapshot, then re-enables the port and checks that the activation is reproducible.
3. An untimed [Python probe](src/probe.py) checks every enabled binding, including earlier ports copied into this trial. The workload must call the native export from the trial's own extension. This version supports directly observable PyO3 calls.
4. Turbo first compares the trial with the last accepted version. If that passes, it measures the combined version against the pristine Python baseline in a separate round. Both comparisons must pass. The second measurement determines the reported speedup and whether the target was met. Each uses the same interpreter and clears inherited Python path and routing overrides.
5. After acceptance Turbo re-profiles the combined workload if the budget and target allow more work. After rejection it skips that candidate and uses the same ranking with a clean copy of the previous checkpoint.

### Finding and rerunning the result

Open `my-run/report.md` for decisions, timing pairs and an estimate of how many identical executions would recover the optimization time. You can reopen Phase 3 or newer multi-function reports. Use the last two commands only after an improvement was retained, on a trusted run.

```sh
turbo report my-run
turbo report my-run --markdown
turbo verify my-run --test python check.py -- python bench.py
turbo export my-run --out optimized
```

Verification requires the original interpreter, workload arguments and the same `--test` command if configured. Turbo checks the input snapshots before running the workload on temporary copies, then checks those copies for changes. The saved measurements remain intact. Export writes to a fresh directory outside the run, omitting engine logs, recorded cases and build caches. Use the same machine and Python environment. The export includes local native libraries and is unsuitable for distribution as a wheel.

Read `report.json` for `selected`, the resolved command, `speedup`, `stop_reason`, elapsed time and every attempt. Each attempt records the reference and trial directories, engine evidence, decision and any completed `incremental` and `overall` measurements. A partial improvement is retained even when the target was missed. Exit 0 means a verified gain was retained. Look for `target_reached` to tell if the goal itself was met.

The original snapshot lives in `baseline/`. Each new `trial-NN/` starts from the last accepted files, including native extensions. Turbo writes the report before optimization and replaces it after each decision. After an interruption, use the report's selected directory, even if a newer trial exists. A null stop reason means the run did not finish. Restarting creates a new run.

Run the recorded command from the selected directory on the same machine with the same interpreter. For a strict trial rerun set `RUST_ANYTHING_MODE=new` and remove any per-unit overrides. Keep the generated `rust/` directory with the trial.

The run directory also contains engine logs, recorded inputs and build artifacts. Keep it private. On a setup error Turbo exits with code 1 and identifies the failed step. Check `logs-NN/go.log` for Codex or build errors. A previous accepted checkpoint remains available.

### Check and recover a saved run

Since 0.11, Turbo records SHA-256 digests in `rust-turbo/run@2` reports for the baseline, accepted checkpoints and completed local builds eligible for cache import. Each digest binds the directory name, relative paths and file contents. Git metadata, Python bytecode caches and per-crate build targets are excluded. Keep the report and cache in trusted storage. Anyone who can replace the report can also replace its digests. Earlier reports remain readable and usable as trusted inputs, but lack the original file digests required by `check` and `recover`.

```sh
turbo check my-run --json
turbo recover my-run --out recovered-app
turbo recover my-run --previous --out rolled-back-app
```

- `check` reads every recorded snapshot. A zero exit code means the recorded files matched, even when the original optimization stopped with an error. Inspect `state` for completion. Missing or changed files return exit code 1. Neither command executes project code.
- `recover` walks completed, accepted choices in reverse order. It skips damaged trees and unmeasured or rejected trials. If no native choice survives it can export the intact Python baseline. `--previous` skips the current selection even when healthy. If the latest JSON is unreadable, pass the run directory to try `report.previous.json`. No intact choice means no export.
- Recovery creates a fresh runtime copy. It leaves the run unchanged. To restart optimization, start a fresh run with a trusted cache. Normal `export` checks the selected tree and refuses unexpected changes. Cache import checks the recorded snapshots before reuse.
- Turbo writes reports through temporary siblings and keeps the previous committed JSON. Exports and cache entries are staged and verified before publication. An abrupt stop can leave a `.turbo-pending-*` directory. These directories are never candidates for recovery.

The time budget stops scheduling new work. The separate `--engine-timeout` limit applies to each Rust Anything step on `plan`, `optimize`, `auto`, `batch` and `pipeline`. Tool output has a 16 MiB limit per stream. Workload output is limited to 1 MiB per stream. Turbo uses Windows jobs and Unix process groups to stop ordinary descendants on a timeout or output overflow. Detached processes can escape cleanup, and external effects such as network requests cannot be rolled back. Run trusted workloads only.

### Reproduce the three-function test without Codex

```sh
cargo test --locked -p rust-turbo real_pipeline -- --ignored --nocapture
```

This opt-in test uses Rust Anything and a [local test writer](tests/fixtures/port_writer.py) that deliberately gets the digit counter wrong. It compiles native code, so allow several minutes on a quiet machine. Timing noise can affect the results. The report is under `target/pipeline-*/run/`.

In a local Windows run, Turbo kept the vowel counter, rejected the digit counter on replay, and retained the space counter. The final pair of native functions took 272.45 ms versus 629.29 ms for Python, a 2.31× speedup. The test deliberately set a 9× target to exercise the three-candidate limit.

### Live example result

On Windows with Python 3.12.5 and Codex CLI 0.148.0, the [vowel-counting example](examples/vowels/bench.py) selected `count_vowels` and matched 1,222 recorded cases. Use `--model NAME` if you need to override the configured model.

The function benchmark reported 27.46×. Whole-job medians were 394.70 ms and 65.28 ms, a 6.05× speedup across five winning pairs. These are measurements of one synthetic workload. Generating, building and verifying the port took several minutes outside those timings.

## Compare the prepared example without Codex

Use a recent stable Rust toolchain and Python 3. The fixture needs only the Python standard library. Run these PowerShell commands from the directory containing this guide.

```powershell
cargo build --release --locked
$turbo = ".\target\release\turbo.exe"
$base = "examples/scoring/baseline"
$trial = "examples/scoring/candidate"

# CPU-bound job, with an extra correctness test before measurement
& $turbo compare --baseline $base --candidate $trial --test python ../check.py -- python ../bench.py

# Same native implementation, but most of the job is a simulated external wait
& $turbo compare --baseline $base --candidate $trial -- python ../bench.py --small

# An incorrect implementation that immediately returns zero
& $turbo compare --baseline $base --candidate examples/scoring/incorrect -- python ../bench.py
```

On Linux or macOS, run the same Cargo build and use this command from the project root.

```sh
./target/release/turbo compare --baseline examples/scoring/baseline --candidate examples/scoring/candidate --test python3 ../check.py -- python3 ../bench.py
```

Cargo builds both the CLI and [a small Rust shared library](examples/scoring/candidate/src/lib.rs). The [Python adapter](examples/scoring/candidate/scoring.py) calls it with `ctypes` and fails if the release library is missing. The [shared driver](examples/scoring/bench.py) loads the implementation from its working directory. All timings include Python startup, module loading, any native calls, output and exit.

## Compare your own change

```sh
turbo compare --baseline original --candidate trial --timeout 30 --json -- python bench.py
```

Use two prepared directories and a trusted, repeatable single-process command. Turbo runs the supplied command directly, with closed stdin and the inherited environment. Use the same interpreter for both versions. An explicit executable path is relative to where you launched Turbo. Paths in arguments such as `bench.py` are relative to each implementation directory. Print a stable, nonempty result that depends on the computation. Progress timestamps and randomized outputs will fail comparison.

- `--test python check.py` runs an optional separate test in each directory before warm-up. Only its exit status is checked. Both must succeed.
- `--json` prints the decision, reason, raw pairs in nanoseconds, and summary statistics for each completed round. Redirect stdout to save a report. Captured workload output is omitted.
- `--timeout 60` limits each invocation to 60 seconds by default. A timeout or either stream exceeding 1 MiB stops the command and triggers process cleanup. Filesystem and network effects remain the caller’s responsibility.

## How the decision works

1. Warm up the baseline and candidate once each. Keep the baseline stdout and stderr as the reference. Every subsequent process must succeed and match both streams byte for byte. If the reference changes, the comparison is inconclusive. A candidate mismatch is a rejection.
2. Time five pairs of fresh processes, alternating which side runs first. Exclude warm-ups, builds and optional project tests.
3. Require baseline median absolute deviation (MAD) at or below 3% of the baseline median. Accept only if the candidate median is at least 5% lower and it wins at least four pairs. Ties count as zero wins. Retry a noisy round or a large but inconsistent improvement once, continuing the alternating order. The retry decides the outcome.
4. Compute speedup as baseline median divided by candidate median. Time saved is the reduction relative to the baseline. The result applies only to the tested command and inputs.

| Exit code | Meaning |
| --- | --- |
| 0 | Accepted |
| 1 | Execution or setup error, including a timeout or output limit. Diagnostics go to stderr. |
| 2 | Invalid CLI arguments |
| 3 | Rejected |
| 4 | Inconclusive |

## Example results

One Windows x64 run with Python 3.12.5 and a release build produced the following measurements. Absolute performance and noise will vary.

| Job | Baseline median | Candidate median | Wins | Decision |
| --- | ---: | ---: | ---: | --- |
| Six million records | 626.54 ms | 93.37 ms | 5/5 | Accepted, 6.71× speedup |
| 190,000 records with a 500 ms wait | 589.63 ms | 584.63 ms | 5/5 | Rejected, only 0.85% saved |
| Incorrect implementation | — | — | — | Rejected during warm-up, stdout differed at byte 0 |

## Development

Run `./scripts/release-windows.ps1` on a Windows x64 MSVC host to test, package and smoke-test the ZIP. See the [release checklist and launch draft](LAUNCH.md). The script runs locally and publishes nothing.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The tests use synthetic timings for threshold decisions and real subprocesses for output, exit status and timeout checks. The CLI integration tests expect `python` on Windows or `python3` elsewhere. The example benchmarks are manual because host load affects their timing.
