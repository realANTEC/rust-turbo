# Python package benchmarks

These drivers exercise real library code with synthetic data. They check the imported package location and print a deterministic checksum. The small `check.py` scripts cover representative behaviors. They do not replace the packages' full test suites.

## Milestone 2 pip installation

We installed the [Windows x64 wheel](https://github.com/realANTEC/rust-turbo/releases/tag/v1.0.0-rc.2) into a clean virtual environment with a space in its path. The benchmarks invoked its installed `Scripts/turbo.exe` entry point. The CLI reported `1.0.0-rc.2` and pip installed `1.0.0rc2`. The [offline installation check](milestone2-smoke.json) covers the wheel digest, CLI, alias, module entry point, prepared demo, rejection of the incorrect example and removal of the package.

Workloads used the original Python 3.12.5 interpreter because the registered executable path is part of each existing scalar cache key. Rust Anything 6.5.0 and Git were installed separately. The cache-only trials used the same synthetic inputs and package versions as [Phase 15](#phase-15-windows-release-candidate). Timings compare selected jobs with their own Python baselines. They exclude installation, port generation and optimization time. These trials do not isolate the overhead of pip's launcher.

| Workload | Selected | Speedup vs Python |
| --- | --- | ---: |
| mdurl URL encoding | Scalar | 3.90× |
| Mistune HTML blocks | Pipeline | 2.29× |
| Mistune Markdown parser | Python | — |
| XlsxWriter short labels | Scalar | 1.97× |
| mdurl and XlsxWriter link widths | Two scalar ports | 3.77× |
| XlsxWriter catalog | Batch | 18.99× |
| Double encoding and width | Two scalar ports | 3.88× |
| Two columns and a URL checksum | URL pipeline and scalar widths | 11.31× |

The catalog batch processed 80,000 descriptions in 20 calls. The link-width and double-encoding pipelines saved 1.71% and 0.76% over their respective scalar selections, below the 5% threshold. Both passed that threshold narrowly in Phase 15. The full Markdown parser stayed on Python.

Every exported workload passed its project checks and matched the Python output and the Phase 15 checksum. See the [release summary](milestone2-summary.json), [six original workloads](milestone2-suite.json) and [two advanced workloads](milestone2-advanced.json). The [recovery tests](milestone2-recovery.json) verified 30 relocated snapshots, refused seven altered libraries and recovered all eight truncated reports. All 16 recovered exports passed their checks and matched Python.

After publication, we installed the checksum-pinned GitHub URL in a second fresh environment with pip's cache disabled. The dependency check and `turbo doctor --mode demo` passed. The bundled demo matched Python and won all five timing pairs. Its prepared Rust implementation is separate from the eight workloads.

### Reproduce the pip checks

Use [the same inputs and trusted caches as Phase 15](#reproduce-the-release-checks). Set `$wheel` to the downloaded file's absolute path and `$digest` to the expected SHA-256 from the [installation guide](../INSTALL.md). From the Rust Turbo checkout, run the following with the original Python interpreter and a fresh output directory outside Git. The verification step executes the wheel.

```powershell
$out = '../pip-trials'
python -B scripts/verify_wheel.py $wheel --work-dir . --sha256 $digest --output pip-smoke.json
python -m venv "$out/pip environment"
& "$out/pip environment/Scripts/python.exe" -m pip install --no-index $wheel
$cli = "$out/pip environment/Scripts/turbo.exe"
```

Run the Phase 15 commands from `& $cli doctor` through `benchmarks/reliability.py` with these paths. For the release check use

```powershell
python -B benchmarks/check_release.py $out pip-smoke.json --reference phase15
```

## Phase 15 Windows release candidate

The Windows x64 ZIP for Rust Turbo 1.0.0-rc.1 was extracted and used for all eight runs on Python 3.12.5 with Rust Anything 6.5.0. The drivers exercised mdurl 0.1.2, Mistune 3.2.1 and XlsxWriter 3.2.9. Every export passed its project checks and produced the original Python output. All eight outputs also matched the Phase 14 checksums.

| Workload | Selected by RC | RC vs Python | 0.11.0 vs Python |
| --- | --- | ---: | ---: |
| mdurl URL encoding | Scalar | 3.93× | 4.08× |
| Mistune HTML blocks | Pipeline | 2.33× | 2.32× |
| Mistune Markdown parser | Python | — | — |
| XlsxWriter short labels | Scalar | 2.00× | 2.01× |
| mdurl and XlsxWriter link widths | Pipeline | 4.00× | 3.94× |
| XlsxWriter catalog | Batch | 19.44× | 19.81× |
| Double encoding and width | Pipeline | 4.03× | 3.93× |
| Two columns and a URL checksum | Pipeline and scalar widths | 11.44× | 11.71× |

These are selected workload medians relative to each run's original Python. All runs used `--cache-only` with local trusted artifacts where available. They exclude optimization time and do not measure live port generation. Separate runs on one machine do not establish a performance change between releases. The Markdown parser produced no qualifying native selection.

For the catalog, the selected batch processed 80,000 descriptions in 20 calls. The link-width and double-encoding pipelines cleared the 5% incremental saving threshold by small margins (5.13% and 5.17% savings). The previous suite kept scalar ports for both. An [independent Mistune verification](phase15-verify.json) measured 450.50 ms for Python and 193.27 ms for the pipeline, with five wins in five pairs.

The [recovery tests](phase15-recovery.json) checked 30 snapshots after relocation, refused all seven altered native libraries and recovered all eight truncated reports. All 16 recovered exports passed their checks and reproduced the reference outputs. The [upgrade check](phase15-upgrade.json) also validated 30 snapshots from the eight 0.11.0 runs.

Review the [release summary with ZIP digest](phase15-summary.json), [six original workloads](phase15-suite.json), [two advanced workloads](phase15-advanced.json) and [portable smoke test](phase15-smoke.json). The scoring demo uses a prepared DLL and is separate from the eight package workloads.

### Reproduce the release checks

Use a trusted ZIP. Follow the [release checklist](../LAUNCH.md) to verify it and obtain `smoke.json`. Prepare the same pinned packages, saved scalar runs, [batch and pipeline runs](#reproduce-the-native-cache-suite) and [advanced cache](#reproduce-phase-13) on the same Python installation. These native caches are local and excluded from the release. Run from the Rust Turbo checkout with assertions enabled and use a fresh directory for each suite. Set `$packages`, `$renderer`, `$catalog` and `$links` as in the earlier trials.

```powershell
$name = 'rust-turbo-1.0.0-rc.1-windows-x64'
$out = '../release-trials'
Expand-Archive "dist/$name.zip" -DestinationPath "$out/portable"
$cli = "$out/portable/$name/turbo.exe"
& $cli doctor --mode cache-only
python -B benchmarks/auto.py --turbo $cli --phase8 ../phase8 --phase9 ../phase9 --mdurl "$packages/mdurl" --labels "$packages/xlsxwriter" --mistune "$renderer/mistune" --catalog "$catalog/xlsxwriter" --links $links --out $out
python -B benchmarks/advanced.py --turbo $cli --links $links --out "$out/advanced" --cache ../reimport --cache-only --only deep multi
python -B benchmarks/reliability.py --turbo $cli --out "$out/recovery.json" "$out/mdurl" "$out/mistune" "$out/labels" "$out/link-widths" "$out/markdown" "$out/catalog" "$out/advanced/deep" "$out/advanced/multi"
python -B benchmarks/check_release.py $out smoke.json
```

The [release check](check_release.py) compares the environment, selected stages, recovered results and output checksums with the stored evidence. It fails on missing jobs or changed outputs. Timing differences are left for review, since the winning implementation can change with load.

## Phase 14 production reliability

Rust Turbo 0.11.0 ran on Windows x64 with Python 3.12.5 and Rust Anything 6.5.0. The [six original jobs](phase14-suite.json) and [two advanced jobs](phase14-advanced.json) ran in cache-only mode. The speedups below compare the selected workload with original Python. They exclude the time spent optimizing or recovering files.

| Job | Selected | Speedup | Recovery after changing the selected extension |
| --- | --- | ---: | --- |
| mdurl URLs | Scalar | 4.08× | Python |
| Mistune HTML blocks | Pipeline | 2.32× | Batch |
| Mistune Markdown parser | Python | — | No extension to change |
| XlsxWriter short labels | Scalar | 2.01× | Python |
| mdurl and XlsxWriter links | Two scalar ports | 3.94× | First scalar port |
| XlsxWriter catalog | Batch | 19.81× | Scalar |
| Double encoding and width | Two scalar ports | 3.93× | First scalar port |
| Two columns and a URL checksum | URL pipeline and scalar widths | 11.71× | Two scalar ports |

The [independent Mistune verification](phase14-verify.json) used disposable copies. It matched the original output and won five of five pairs at 2.24×. The catalog batch processed 80,000 descriptions in 20 calls. The double-encoding pipeline matched the reference but won only three pairs and saved 2.2% over the scalar version, below both thresholds.

The [recovery harness](reliability.py) copies each run to another directory and validates every recorded digest. It changes one byte of the selected native extension and checks that validation, normal export, verification and cache import all refuse the damaged copy. It then recovers the newest intact accepted checkpoint. In a separate check it restores the file and truncates the main report, forcing recovery to use the previous JSON. For each recovery it runs the package check and compares driver output with the original Python reference. The eight runs covered 30 snapshots. All seven native selections refused the changed extension. All eight runs recovered from truncated reports, and all 16 recovered exports passed the package check and matched the original driver. See [recovery results](phase14-recovery.json).

During the multi-site job, `turbo check` reported an in-progress run with two snapshots. `turbo recover` exported the first accepted width port while the next trial was unfinished. That copy also passed the package check and matched output `782128573 3124979887`.

A separate deadline check used a driver that waited four seconds before writing a file. With `--engine-timeout 1`, profiling stopped with exit code 1. The delayed write never appeared and the Python baseline was recoverable. This test exercised ordinary Windows child processes. It does not establish isolation from detached processes or external effects.

### Reproduce Phase 14

Run the [original suite](#reproduce-autonomous-optimization-without-codex) and [advanced drivers](#reproduce-phase-13). The advanced run used `--cache-only` with the cache populated by the Phase 13 multi-site repeat and deep run. Supply the resulting run directories to the checks below. Use a fresh output filename.

```powershell
python -B benchmarks/reliability.py --out ../phase14-recovery.json ../auto-suite/mdurl ../auto-suite/mistune ../auto-suite/labels ../auto-suite/link-widths ../auto-suite/markdown ../auto-suite/catalog ../advanced/deep ../advanced/multi
turbo verify ../auto-suite/mistune --test python check.py -- python renderer.py
turbo check ../auto-suite/mistune --json
```

## Phase 13 iterative optimization

Rust Turbo 0.10.0 ran on Windows x64 with Python 3.12.5 and Rust Anything 6.5.0. The six existing jobs used `auto --cache-only`. The two new drivers used `auto --agent local` with trusted scalar ports and freshly compiled native bindings. No model calls were made. Each exported project passed its package check and produced the same output as the original Python driver.

| Workload | Initial selection and speedup over Python | Separate repeat |
| --- | --- | --- |
| mdurl URLs | Pipeline 4.14× | — |
| Mistune HTML blocks | Python, noisy scalar comparison | Pipeline 2.33× |
| Mistune Markdown parser | Python, no eligible function | — |
| XlsxWriter short labels | Scalar 2.04× | — |
| mdurl and XlsxWriter links | Python, noisy scalar comparisons | Two scalar ports 4.07× |
| XlsxWriter catalog | Python, noisy scalar comparison | — |
| [Two columns and a URL checksum](links/multi.py) | One scalar port 1.31× | Two scalar ports and URL pipeline 11.66× |
| [Double encoding and width](links/deep.py) | Two scalar ports 4.02× | — |

The [initial suite](phase13-suite.json) overlapped in part with the [additional jobs](phase13-advanced.json) and local compilation. Timing variation exceeded the 3% baseline limit on several comparisons. The [Mistune and link repeats](phase13-repeat.json) ran sequentially, with the same acceptance thresholds. Speedups measure the complete workload and exclude optimization time.

The two-column batch checked 30,000 items at two sites. It transferred 400 distinct inputs across four chunks. The initial comparison saved only 1.4% against the scalar checkpoint. The deeper pipeline evaluated `encode → encode → xl_pixel_width → sum` for 6,500 links in one native call. It took 324.41 ms against 333.98 ms for the two scalar ports. Both proposals fell short of the required 5% saving. The 4.02× result belongs to the scalar ports.

On the [multi-site repeat](phase13-multi-repeat.json), both scalar ports qualified and together gave 10.71×. The first local pass rejected the plain URL batch and kept the URL encoding and CRC32 pipeline. Its 12,500 inputs crossed the boundary in 49 calls. The second pass reused the width binding and tuned it for the changed driver. Both columns ran in 30 batches with 3,000 transferred inputs. The median fell from 354.18 ms to 349.41 ms, only 1.35%, so the earlier pipeline stayed selected. The final comparison measured 4,157.91 ms for Python and 356.54 ms for the selection. The [independent verification](phase13-verification.json) measured 11.52× with five wins out of five. The large gain over the initial run came mostly from retaining the second scalar port.

An independent [native integration test](../src/optimize/report/batch/integration.rs) exercised cumulative bindings without relying on a timing win. It checked both width sites (536 results across 10 chunks), added a separate URL mapping (268 results across five chunks) and audited both groups again. A separate deep chain checked 267 items in five chunks. The native builds passed 1,282 recorded width cases and 1,326 encoding cases. This test checks correctness only and never promotes its trials.

### Reproduce Phase 13

Use the [Phase 12 suite instructions](#reproduce-autonomous-optimization-without-codex) for the six original drivers. For the two new drivers, set `$links` to a trusted scalar run with both `mdurl.encode` and `xl_pixel_width` retained. Each command uses fresh output directories.

```powershell
python -B benchmarks/advanced.py --turbo target/debug/turbo.exe --links $links --out ../advanced
$env:TURBO_LINKS_RUN = (Resolve-Path $links).Path
cargo test --locked -p rust-turbo real_advanced_bindings -- --ignored --nocapture
```

To repeat the multi-site workload with the cache imported from the first run, run the following commands.

```powershell
turbo cache import ../advanced/deep --cache ../reimport
turbo cache import ../advanced/multi --cache ../reimport
python -B benchmarks/advanced.py --links $links --out ../advanced-repeat --cache ../reimport --only multi
turbo verify ../advanced-repeat/multi --test python check.py -- python multi.py
```

Use `--cache ../advanced/ports` to reuse builds in another run. Add `--cache-only` to disable compilation. Use `--only multi` or `--only deep` for one job. The script records decisions, native counts, timings and export checksums in `advanced-results.json`.

## Phase 12 autonomous optimization

`turbo auto` starts with a Python project and produces one run report. These checks used Windows x64, Python 3.12.5, Rust Anything 6.5.0 and Turbo 0.9.0. No live model was used. The input data is synthetic and the packages are the real pinned releases.

**Empty cache.** The [Mistune renderer test](auto-cold.json) used a deterministic local port writer, a fresh Rust build for each stage and automatic size selection. The scalar port matched 1,277 replay cases. Even though it reached the 1.30× scalar target, the two local stages ran. Both used 64 items per chunk and checked all 10,000 blocks. The final export passed `check.py` and matched checksum `2938567765`.

| Stage | Time spent optimizing | Selected speedup over Python |
| --- | ---: | ---: |
| Scalar search | 90.63 s | 1.31× |
| Batch | 55.24 s | 1.95× |
| Pipeline | 53.38 s | 2.30× |

The full run took 199.53 seconds including export. The reported speedups measure workload execution in separate paired comparisons. They exclude optimization time.

**Warm cache.** The [suite](auto.py) starts from the original Python snapshots. It imports trusted artifacts into a separate cache for each workload so the replay recordings match the reference builds. It runs one `auto --cache-only` command per workload. All six exports matched their original Python outputs and passed the package checks. The [initial measurements](auto-results.json) include every scalar decision, local stage and timing round.

| Job | Initial selection | Speedup | What decided it |
| --- | --- | ---: | --- |
| mdurl URLs | Scalar | 3.71× | Neither local trial met the 5% saving threshold. |
| Mistune HTML blocks | Pipeline | 2.20× | Both local stages passed both comparisons. |
| Mistune Markdown parser | Python | — | No eligible scalar port. |
| XlsxWriter short labels | Python | — | Scalar timing was inconclusive. |
| mdurl and XlsxWriter links | One scalar port | 2.15× | The second scalar comparison was inconclusive. |
| XlsxWriter catalog | Scalar | 14.71× | The batch comparison with Python was inconclusive. |

Some initial jobs overlapped. In the last three rows the baseline median absolute deviation exceeded 3% even after the normal retry. We repeated those jobs sequentially and kept both sets of results. A speedup over Python can coexist with a rejected local trial because each stage must also improve on the previous selection.

**[Sequential repeats](auto-repeat.json).** The same checks and timing thresholds applied. All three exports matched the original Python outputs.

| Job | Selection | Speedup over Python | Local stage results |
| --- | --- | ---: | --- |
| XlsxWriter short labels | Scalar | 1.94× | Batching saved 0.30% and fusion took 1.69% longer. |
| mdurl and XlsxWriter links | Two scalar ports | 3.86× | No independent batch applied. The fused pipeline saved 0.61%, below the threshold. |
| XlsxWriter catalog | Batch | 18.98× | Batching saved 17.34% over the scalar port. The list has no compatible downstream reduction. |

### Reproduce autonomous optimization without Codex

Prepare the projects using the instructions below. To go through generation and compilation with the local writer, run the empty-cache check from the Rust Turbo directory.

```powershell
$env:TURBO_BENCH_PROJECTS = (Resolve-Path ../bench-projects).Path
cargo test --locked -p rust-turbo real_auto_mistune -- --ignored --nocapture
```

For cache-only runs, use the same trusted scalar, batch and pipeline directories as the [Phase 11 suite](#reproduce-the-native-cache-suite). Use a fresh output directory. The links job allows two scalar candidates with a target of 100× to exercise fusion. All other jobs use the default limits.

```powershell
python benchmarks/auto.py --phase8 ../phase8 --phase9 ../phase9 --mdurl "$packages/mdurl" --labels "$packages/xlsxwriter" --mistune "$renderer/mistune" --catalog "$catalog/xlsxwriter" --links $links --out ../auto-suite
```

To repeat a subset, supply a fresh `--out` and append `--only labels link-widths catalog`. The harness verifies exports, checks that no agent or build ran, and writes `auto-results.json`. The command inside the harness can also be used directly with an existing cache.

```powershell
turbo auto --project "$renderer/mistune/baseline" --cache ../auto-suite/ports-mistune --cache-only --out renderer-auto --export renderer-app --test python check.py -- python renderer.py
```

## Phase 11 cached batches and fused pipelines

**Time spent optimizing.** On Mistune 3.2.1, Turbo 0.8.0 ran each stage with an empty cache and then repeated the same stage against the same reference in cache-only mode. These are [single cold and warm pairs](native-cache-mistune.json) on Windows x64 with Python 3.12.5 and Rust Anything 6.5.0. Times use the stage's own `elapsed_ms`, excluding the scalar run and preceding stages.

| Mistune stage | Cold | Warm | Less optimization time |
| --- | ---: | ---: | ---: |
| Batch over scalar | 59.44 s | 10.60 s | 82.2% |
| Fused renderer, UTF-8 and CRC32 over batch | 53.54 s | 10.04 s | 81.2% |

Both warm runs reused the native library and chunk size of 64. They audited all 10,000 rendered blocks and repeated the comparisons. The packaged CLI imported the fresh cold runs into another cache. Independent verification measured 1.96× for the batch and 2.36× for the pipeline against Python.

**Workload speed.** A separate [package suite](native-cache-results.json) imported the Phase 8 and 9 builds. Four batches and four pipelines reused native code and size screenings. Each row below shows the change in workload time relative to the previous checkpoint. A positive number means the new trial finished sooner.

| Workload | Batch saving | Pipeline saving | Selection |
| --- | ---: | ---: | --- |
| mdurl URLs | −3.97% | −0.18% | Scalar |
| XlsxWriter labels | −1.65% | −1.28% | Scalar |
| Mistune HTML blocks | 26.42% | 23.49% | Pipeline |
| mdurl and XlsxWriter links | — | 2.17% | Two scalar ports |
| XlsxWriter catalog | 15.79% | No compatible chain | Batch |

Each pipeline used the corresponding saved Phase 8 selection, except links, which started with two scalar ports. The catalog still materializes a list and has no eligible fused stage. All nine selected exports passed their checks and matched the original output. No cache-only run produced a build directory or invoked refresh, diff or gate. Screening and replay counts came from the verified artifacts. Timings are machine-specific and can vary with load.

**[Incremental checks](native-cache-edits.json).** A fixed size of 512 reused the mdurl batch with no screening. Editing the driver's output kept the build and triggered new screening. Requesting the standard binding, editing the downstream Rust source or damaging a cached pipeline caused a native miss. A deliberately failing test rejected a cache hit. The source cache contents stayed byte-identical.

### Reproduce the native cache suite

Use the trusted local runs from [batching](#reproduce-batching-without-codex) and [pipelines](#reproduce-pipelines-without-codex). Keep the four batch directories under `../phase8` named `mdurl`, `mistune`, `labels` and `descriptions`. Use the corresponding names under `../phase9` for the first three pipelines and `link-widths` for the combined job. The catalog pipeline is planned directly. Use the same Python interpreter throughout.

```powershell
python benchmarks/native_cache.py --phase8 ../phase8 --phase9 ../phase9 --mdurl "$packages/mdurl" --labels "$packages/xlsxwriter" --mistune "$renderer/mistune" --catalog "$catalog/xlsxwriter" --links $links --out ../native-cache-suite
```

For a fresh Mistune comparison run each command twice, adding `--cache-only` and using a different output directory the second time. Start with an empty cache.

```powershell
turbo batch "$renderer/mistune" --cache ../fresh-ports --out cold-batch --test python check.py -- python renderer.py
turbo pipeline ../phase8/mistune --cache ../fresh-ports --out cold-pipeline --test python check.py -- python renderer.py
```

## Phase 10 incremental optimization

**Time to optimize.** On mdurl, a fresh run using the [local fixture writer](../tests/fixtures/package_writer.py) took 122.02 seconds. A cache-only rerun took 15.67 seconds, **87.2% less elapsed time**. Both included profiling, project checks and paired timings. The first run built and stored the port, the second used the same key without a generation log or build directory. This is [one cold and warm pair](cache-mdurl.json) on Windows x64 with Python 3.12.5, Rust Anything 6.5.0 and Turbo 0.7.0. It excludes any model latency.

**Workload speed.** A separate suite imported three trusted scalar ports from the links and Mistune renderer runs. The [measurements](cache-results.json) compare each selected job with original Python. They include the benefit of running Rust. Caching saves work during optimization. It does not directly accelerate the exported extension.

| Workload | Hits | Optimization elapsed | Job speedup vs Python |
| --- | ---: | ---: | ---: |
| mdurl URLs | 1/1 | 15.64 s | 4.00× |
| Mistune HTML blocks | 1/1 | 17.91 s | 1.27× |
| XlsxWriter labels | 1/1 | 38.22 s | 1.94× |
| XlsxWriter catalog | 1/1 | 216.62 s | 14.94× |
| mdurl and XlsxWriter links | 2/2 | 112.59 s | 3.92× |

All six hits passed the native probes and both comparisons. No run created a Cargo build directory or invoked the port writer. Profiling and repeatedly measuring slow Python baselines still dominate long jobs. Some jobs overlapped on this machine. Treat elapsed times as observations, not estimates for other machines.

**Incremental cases.** Changing the mdurl driver preserved its new output and reused the encoder. Editing a comment in XlsxWriter's width module invalidated only that port in the links job. The retained encoder alone gave 2.13×. A comment change in Mistune's imported helper and a separately corrupted cache entry both left Python selected. All seven accepted exports passed `check.py` and matched their baseline output.

### Reproduce cache checks without Codex

Stage the pinned packages using the instructions below. Point `$linksRun` and `$rendererRun` at the accepted **scalar** run directories from `real_link_pipeline` and `real_mistune_renderer`. Each import uses the same interpreter as the saved run. Use a new output folder.

```powershell
$env:TURBO_BENCH_PROJECTS = (Resolve-Path ../bench-projects).Path
cargo test --locked -p rust-turbo real_cached_mdurl -- --ignored --nocapture
turbo cache import $linksRun --cache ../bench-ports
turbo cache import $rendererRun --cache ../bench-ports
python benchmarks/cache.py --projects ../bench-projects --cache ../bench-ports --out ../cache-suite
```

The script runs the five drivers and four incremental cases, checks cache decisions and native calls, verifies accepted exports and writes `cache-results.json`. Profile rankings and timing decisions can vary with system load.

## Phase 9 cross-function pipelines

Turbo 0.6.0 tried one fused mapping per driver. Each comparison used the previously selected checkpoint on the same machine. The four existing jobs started from their Phase 8 runs. A new [link column driver](links/bench.py) started from two separately retained scalar ports. All measurements include startup, imports, input creation and output.

| Workload | Previous selection | Previous median | Pipeline median | Time saved | Decision |
| --- | --- | ---: | ---: | ---: | --- |
| Mistune HTML blocks | Batch | 275.28 ms | 205.74 ms | 25.26% | Keep pipeline |
| mdurl URLs | Scalar | 141.58 ms | 140.00 ms | 1.12% | Keep scalar |
| XlsxWriter labels | Scalar | 356.15 ms | 359.00 ms | −0.80% | Keep scalar |
| XlsxWriter catalog | Batch | — | — | — | No compatible downstream stage |
| mdurl and XlsxWriter links | Two scalar ports | 409.90 ms | 409.56 ms | 0.08% | Keep scalar ports |

**Mistune.** The fused call renders, encodes and updates the ordered CRC32 in Rust. It returned 157 running checksums instead of 10,000 rendered blocks. A noisy first round triggered the normal retry. An independent comparison with the previous batch reproduced the saving at 24.77% (298.97 → 224.90 ms). Both deciding rounds won five of five pairs. Compared with original Python, the combined renderer measured 2.28× and verified at 2.06×. The full Markdown driver was a separate correctness check.

**Two retained ports.** The links job calls `xl_pixel_width(mdurl.encode(url))` and adds each width to a total. The initial scalar run had excessive timing variation on the second port. A fresh full run retained both ports with a 3.68× overall gain over Python. The pipeline passed the encoded string directly to the width function in Rust, then returned 12 partial sums for 48,000 links. Every width and running total matched. The pipeline won three pairs and missed the 5% saving threshold.

**Other jobs.** The mdurl checksum pipeline used strict ASCII and three chunks. XlsxWriter's short-label job moved the empty-input guard and padding adjustment into the width calculation. Neither cleared the threshold. The catalog materializes a list for several later operations. Turbo detected no supported chain there and exported the existing batch without timing a new candidate.

All five selected exports passed their checks and matched the expected output. The four executed pipeline trials passed engine replay, the gate and a separate per-item audit. These Windows x64 runs used Python 3.12.5, Rust Anything 6.5.0 and [deterministic local ports](../tests/fixtures/package_writer.py). Results apply to the supplied synthetic inputs. See the [raw timings and audit counts](pipeline-results.json) and [reproduction steps](#reproduce-pipelines-without-codex).

## Phase 8 adaptive sizing and conversion

Turbo 0.5.0 used the same retained scalar ports and drivers as Phase 7. The search screened up to five sizes in rotating order, three fresh processes per size. It then audited the winning size and ran separate five-pair comparisons. The [raw measurements](adaptive-results.json) include every screening sample, replay counts, paired timings and output checksums.

| Workload | Chunk size | Rows | Strings sent | Native calls | Scalar Rust (ms) | Phase 8 (ms) | Wins | Selected |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| mdurl URLs | 16,384 | 38,000 | 38,000 | 3 | 262.75 | 266.79 | 2/5 | Scalar |
| Mistune HTML blocks | 256 | 10,000 | 10,000 | 40 | 684.50 | 506.50 | 5/5 | Batch |
| XlsxWriter labels | 4,096 | 70,000 | 70,000 | 18 | 697.04 | 727.14 | 2/5 | Scalar |
| XlsxWriter catalog | 4,096 | 80,000 | 20,000 | 20 | 836.92 | 707.20 | 5/5 | Batch |

The Mistune renderer used UTF-8 bytes directly in the checksum loop. It saved 26.01% against scalar Rust and 30.64% on a separate repeat. The catalog transferred each distinct description once per chunk. It saved 15.50% against scalar Rust and 14.89% on repeat. Both won all five pairs in each comparison. Including the scalar port, these jobs ran 1.89× and 20.58× faster than original Python, respectively. Mistune's full Markdown parser remains a separate workload.

### Comparison with Phase 7 batches

We ran the actual saved Phase 7 batch trials and new trials side by side, including rejected batches for diagnosis. These are fresh measurements because absolute process times differed substantially between sessions. This comparison measures the combined effect of tuning and conversion changes. The scalar comparison above determines whether Turbo can keep the batch.

| Workload | Phase 7 (ms) | Phase 8 (ms) | Time saved | Wins | Decision |
| --- | ---: | ---: | ---: | ---: | --- |
| mdurl URLs | 274.52 | 272.87 | 0.60% | 4/5 | reject |
| Mistune HTML blocks | 778.94 | 518.07 | 33.49% | 5/5 | accept |
| XlsxWriter labels | 702.97 | 689.51 | 1.92% | 4/5 | reject |
| XlsxWriter catalog | 783.59 | 723.37 | 7.69% | 4/5 | accept |

All four trials matched every audited result and passed the Rust Anything gate. All four selected exports passed their package checks and produced the expected checksums. The exported Mistune copy also matched the original full Markdown checksum. The tests used Windows x64, Python 3.12.5, Rust Anything 6.5.0 and the same [local test writer](../tests/fixtures/package_writer.py) as Phase 7. See [reproduction commands](#reproduce-batching-without-codex) below.

## Phase 7 native batching

We used the retained Phase 5 and 6 scalar ports plus a new [XlsxWriter catalog job](xlsxwriter/catalog.py). The catalog models 1,000 parts, each with 80 compatible models, repeated across 80 warehouse rows per part. Both implementations calculate every width. No results are cached. This workload tests longer strings and calls the width function directly. The earlier labels job calls it through `cell_autofit_width`.

These measurements compare **scalar Rust with batched Rust**, including Python startup, input creation, output and process exit. Each chunk makes two native calls, one to build the batch and one to run it. Every item matched the scalar value and type in a separate audit. Each trial passed Rust Anything's replay and gate.

| Workload | Items | Chunk size | Native calls after batching | Scalar median | Batch median | Wins | Selected |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| mdurl 0.1.2 URLs | 38,000 | 4,096 | 20 | 137.85 ms | 141.08 ms | 1/5 | Scalar |
| Mistune 3.2.1 HTML blocks | 10,000 | 1,024 | 20 | 355.18 ms | 407.82 ms | 0/5 | Scalar |
| XlsxWriter 3.2.9 labels | 70,000 | 8,192 | 18 | 360.32 ms | 361.01 ms | 2/5 | Scalar |
| XlsxWriter 3.2.9 catalog | 80,000 | 1,024 | 158 | 449.89 ms | 388.50 ms | 5/5 | Batch |

The catalog saved 13.65% relative to scalar Rust. An independent comparison saved 6.52% (451.82 → 422.34 ms, 5/5 wins). Against original Python the combined port and batching measured 17.81× (7,080.10 → 397.47 ms) and verified at 18.59× (7,059.45 → 379.80 ms). Most of the gain came from the scalar port. The batch step took 95.7 seconds on this machine. Each result applies to its own workload, chunk size and implementation. Fewer calls still incur conversion, allocation and parallel execution costs. Mistune's full Markdown parser has no retained scalar port and was ineligible.

See [raw timing pairs, retries and checksums](batch-results.json). These Windows x64 trials used Python 3.12.5, Turbo 0.4.0, Rust Anything 6.5.0 and the [deterministic test writer](../tests/fixtures/package_writer.py). After additional guard checks were added, we reran the four item audits and confirmed the same outputs.

## Phase 6 Mistune 3.2.1

The original [Markdown job](mistune/bench.py) rendered 1,800 documents. Its main parser passes mutable objects between methods. The isolated `escape` helper accounted for about 3.2% of the profiled run, below Turbo's threshold. No port qualified on that job.

The separate [renderer driver](mistune/renderer.py) calls `HTMLRenderer.block_html` on 10,000 HTML blocks containing markup, quotes, ampersands and Unicode. Turbo identified the read-only `_escape` field and followed the imported `escape_text` alias into `mistune/util.py`. It chose the method automatically. Recommended-only mode found no eligible candidate.

| Renderer measurement | Python median | Rust median | Speedup | Wins |
| --- | ---: | ---: | ---: | ---: |
| Optimization | 443.77 ms | 351.33 ms | 1.26× | 5/5 |
| Independent verification | 447.79 ms | 353.40 ms | 1.27× | 5/5 |

This Windows x64 run used Python 3.12.5, Turbo 0.3.0, Rust Anything 6.5.0 and a [local test writer](../tests/fixtures/package_writer.py). The fixture supplied Rust code after discovery. Replay matched 1,277 of 1,277 cases. The single allowed attempt took 77.8 seconds including setup and verification. Turbo kept the gain below the 1.30× target. The exported copy passed [checks](mistune/check.py) with escaping enabled and disabled and produced matching checksums for both drivers. The timings apply only to the isolated HTML renderer job. See [raw measurements](mistune-results.json).

## Phase 5 automatic discovery

The same three jobs produced two automatic selections without `--function` or `--allow-experimental`. The pre-release optimizer used Rust Anything 6.5.0 and a deterministic test writer, and the installed 0.2.0 binary rechecked each retained port on Windows x64 with Python 3.12.5. The test isolates candidate selection and verification. Generated Codex ports can perform differently. See [discovery evidence and raw timing pairs](discovery-results.json).

| Workload | Selected function | Replay | Python median | Rust median | Speedup | Independent check |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| mdurl, 38,000 URLs | `encode` | 1326/1326 | 539.37 ms | 133.85 ms | 4.03× | 3.96× |
| XlsxWriter, 70,000 labels | `xl_pixel_width` | 1282/1282 | 732.90 ms | 386.58 ms | 1.90× | 1.97× |
| Mistune, 1,800 documents | None | — | — | — | — | — |

The XlsxWriter wrapper appeared hotter by inclusive time, yet it spent under 2% of the run doing its own work. Turbo chose the inner width calculation. The result applies to the label workload. The complete workbook figures below come from Phase 4.

The initial mdurl fixture failed 104 replay cases. Turbo kept Python. The corrected fixture reproduced the package's exception class and its partially initialized cache after a non-ASCII exclusion. The benchmark exercises URL encoding with standard options. It does not test external modifications to mdurl's Python cache. Mistune's hot methods were outside the engine's portable set, so Turbo never invoked the writer for that project.

## Phase 4 measurements with manual selection

The environment used Python 3.12.5, Rust Turbo 0.1.0, Rust Anything 6.5.0 and Codex CLI 0.148.0. All three package checks passed. Only XlsxWriter used a live Codex turn. No package qualified for automatic porting on these inputs.

| Package | Job | Finding |
| --- | --- | --- |
| [XlsxWriter 3.2.9](xlsxwriter/bench.py) | Compute auto-fit widths for 70,000 multilingual labels | Explicitly selected experimental `xl_pixel_width`. The Rust port matched 1,282 of 1,282 recorded cases. |
| [mdurl 0.1.2](mdurl/bench.py) | Encode 38,000 internationalized URLs | `encode` accounted for about 87% of profiled time but was experimental. No automatic attempt. |
| [Mistune 3.2.1](mistune/bench.py) | Render 1,800 Markdown release notes to HTML | No individual portable function cleared the planner's 1.06× threshold. No automatic attempt. |

The XlsxWriter measurements include Python startup and imports. Each row uses five alternating pairs of fresh processes after warm-up. [Raw timings](results.json) include the incremental comparison and any retries. Keep the machine quiet during measurement.

| Measurement | Python median | With Rust | Speedup | Wins |
| --- | ---: | ---: | ---: | ---: |
| Label widths, optimization run | 639.68 ms | 302.05 ms | 2.12× | 5/5 |
| Label widths, independent verification | 703.76 ms | 364.59 ms | 1.93× | 5/5 |
| Complete workbook, exported copy | 1,126.75 ms | 967.23 ms | 1.16× | 5/5 |
| Complete workbook, second comparison | 1,076.71 ms | 907.19 ms | 1.19× | 5/5 |

The [workbook driver](xlsxwriter/workbook.py) writes 35,000 rows of three columns, formats the header and amounts, auto-fits the columns and compresses the workbook in memory. It fixes the creation date and compares the byte count and SHA-256 digest of the entire XLSX output. The exported native binding was loaded. This second workload spends more time in other parts of XlsxWriter, so accelerating the same function saves a smaller fraction of total time.

Generating, building and checking the port took 332.521 seconds. Using the first label-width comparison, 985 identical jobs would recover the elapsed time. This estimate excludes model fees and future rebuilds. Timings depend on input distribution, machine load and generated code. The port assumes the package's default character widths. Changing the Python character-width table at runtime is outside these checks.

## Reproduce

Start in the Rust Turbo checkout with [Turbo installed](../INSTALL.md). Use a fresh Python environment and a new staging directory outside any Git checkout. The preparation script copies Python files from installed distributions and checks the pinned versions. The packages remain installed unchanged.

```powershell
python -m pip install -r benchmarks/requirements.txt
python benchmarks/prepare.py ../bench-projects
foreach ($name in "xlsxwriter", "mdurl", "mistune") {
    $project = "../bench-projects/$name"
    python "$project/check.py"
    python "$project/bench.py"
    turbo plan --project $project --out "../bench-projects/$name-plan" -- python bench.py
}
```

### Test automatic selection locally

The default policy profiles promising experimental functions twice. Add `--discovery recommended-only` to `plan` or `optimize` for the automatic behavior from 0.1.0. The following opt-in test exercises the same optimizer with a [deterministic test writer](../tests/fixtures/package_writer.py). It uses real profiling, recording, compilation, replay, project tests and five-pair measurements. It makes no model calls. Run on a quiet machine with the Rust toolchain installed. The test expects the two faster ports to clear the timing thresholds, which can vary with load.

```powershell
$env:TURBO_BENCH_PROJECTS = (Resolve-Path ../bench-projects).Path
cargo test --locked -p rust-turbo real_packages -- --ignored --nocapture
turbo plan --project ../bench-projects/mistune -- python renderer.py
cargo test --locked -p rust-turbo real_mistune_renderer -- --ignored --nocapture
```

Look under `target/packages-*/<package>/` for reports. The test writer supplies code only after Turbo chooses a function. These fixtures are specific to the pinned workloads and are never used by the installed CLI.

### Reproduce batching without Codex

Use the same staging and `TURBO_BENCH_PROJECTS` setting as above. The extra catalog test builds a fresh scalar run and may take several minutes. Run these commands from the checkout. Set the three paths to the timestamped run parents printed by the package, renderer and catalog tests, respectively.

```powershell
cargo test --locked -p rust-turbo real_xlsxwriter_catalog -- --ignored --nocapture
$packages = "target/packages-<package-run>"
$renderer = "target/packages-<renderer-run>"
$catalog = "target/packages-<catalog-run>"
turbo batch "$packages/mdurl" --size auto --out urls-batched --test python check.py -- python bench.py
turbo batch "$packages/xlsxwriter" --size auto --out labels-batched --test python check.py -- python bench.py
turbo batch "$renderer/mistune" --size auto --out html-batched --test python check.py -- python renderer.py
turbo batch "$catalog/xlsxwriter" --size auto --out catalog-batched --test python check.py -- python catalog.py
turbo report catalog-batched
turbo verify catalog-batched --test python check.py -- python catalog.py
turbo export catalog-batched --out catalog-export
```

The commands above reproduce the Phase 8 search. For a fixed-size comparison, use a second output directory and replace `--size auto` with `--standard --size N` using the sizes from the Phase 7 table. The published head-to-head comparisons used the actual saved 0.4.0 trials. To compare two trial implementations even when one was rejected, use `turbo compare` on their respective `batch-trial` directories with the same test and job. Use the selected checkpoint for production.

Exit 3 means a rejected batch, and exit 4 means an inconclusive trial. Both leave the scalar checkpoint selected. To repeat the catalog comparison with scalar Rust after acceptance, run `turbo compare --baseline catalog-batched/trial-01 --candidate catalog-batched/batch-trial --test python check.py -- python catalog.py` with `RUST_ANYTHING_MODE=new` and `PYTHONDONTWRITEBYTECODE=1`.

### Reproduce pipelines without Codex

Use a fresh staging directory with all packages so that `prepare.py` also builds the combined `links` project. Run the batching steps above on a quiet machine first. The link test sets a high speed target to exercise both automatic selections. It runs the same optimizer and timing gates as the single-package tests. Wait for each benchmark before starting the next.

```powershell
cargo test --locked -p rust-turbo real_link_pipeline -- --ignored --nocapture
$links = "target/packages-<link-run>/links"
turbo pipeline $links --out link-pipeline --test python check.py -- python bench.py
turbo pipeline html-batched --out html-pipeline --test python check.py -- python renderer.py
turbo pipeline urls-batched --out urls-pipeline --test python check.py -- python bench.py
turbo pipeline labels-batched --out labels-pipeline --test python check.py -- python bench.py
turbo pipeline catalog-batched --out catalog-pipeline --test python check.py -- python catalog.py
turbo report html-pipeline
turbo verify html-pipeline --test python check.py -- python renderer.py
turbo export html-pipeline --out html-export
```

Use a new output path for each trial. The previous selection stays available when the pipeline is rejected (exit 3) or inconclusive (exit 4). To repeat the incremental comparison for the accepted renderer, set `RUST_ANYTHING_MODE=new` and `PYTHONDONTWRITEBYTECODE=1`, then run `turbo compare --baseline html-pipeline/batch-trial --candidate html-pipeline/pipeline-trial --test python check.py -- python renderer.py`.

### Use a live model

To try the Mistune renderer with your own Codex account, run the following command after staging the packages. This authorizes model use and can send source and inputs to Codex. The resulting port and timing can differ from the fixture.

```powershell
turbo optimize --project ../bench-projects/mistune --out ../bench-projects/renderer-run --max-candidates 1 --agent codex --test python check.py -- python renderer.py
```

The next commands authorize **live Codex usage**. Review the profile first. The historical XlsxWriter run used an explicit model override. Use a model available to you. The two historical no-attempt outcomes above were measured with the earlier recommended-only policy. The following command uses automatic discovery. Profile results and generated implementations may differ on another machine.

```powershell
turbo optimize --project ../bench-projects/xlsxwriter --out ../bench-projects/width-run --max-candidates 1 --agent codex --rounds 1 --test python check.py -- python bench.py
turbo report ../bench-projects/width-run
```

If Turbo retained an improvement, recheck it and measure the exported copy. The second driver uses an absolute path so the same code runs from both project directories.

```powershell
turbo verify ../bench-projects/width-run --test python check.py -- python bench.py
turbo export ../bench-projects/width-run --out ../bench-projects/xlsxwriter-export
$driver = (Resolve-Path benchmarks/xlsxwriter/workbook.py).Path
turbo compare --baseline ../bench-projects/xlsxwriter --candidate ../bench-projects/xlsxwriter-export --test python check.py -- python $driver
```

Keep runs private. Standalone snapshots contain Python sources only. Preserve the original package licenses if using these local copies elsewhere.
