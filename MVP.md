# Rust Turbo MVP

**Goal** — Given a repeatable Python command, find a combination of verified Rust ports that reduces its elapsed time. Keep the fastest validated version and show how to reproduce the result. A run that finds no worthwhile change is a valid outcome.

Phases 1 through 15 are implemented in a separate Rust CLI. See the [current commands and example measurements](README.md). The existing `rust-anything` checkout stays unchanged.

## First user experience

```sh
turbo doctor
turbo plan -- python bench.py
turbo optimize --target 1.30 --max-candidates 3 --agent codex -- python bench.py
```

The user supplies a trusted, self-contained Git project with a clean checkout, a Python interpreter with dependencies installed, and a deterministic batch job. The job should exercise real application code in imported modules, finish in seconds, print a stable nonempty result, and have no external side effects. Turbo runs it many times. Prefer a small result that reflects the computed data, such as a checksum of the processed rows. Use synthetic inputs because recorded calls can contain input data.

Turbo leaves the user's checkout alone. It returns a local run directory with a report, the selected working copy including its built extensions, and the exact command to rerun there. If nothing qualifies, it recommends the original. Builds are local to this machine and interpreter. No automatic merge or publication.

## Reuse Rust Anything 6.5.0

Call the installed binary with argument arrays. Parse stdout as JSON and keep stderr separate. Pin the tested version for the first release. This lets Turbo own process timeouts and recovery without forking the engine.

| Need | Existing interface | Turbo's responsibility |
| --- | --- | --- |
| Candidate discovery | `worth-it . --lang python --json --target 1.06 -- python bench.py` | Read file, name, class, runtime share and ceiling. Use the per-change threshold here so several small wins can reach a larger overall goal. |
| Port one function | `go --lang python --function score --agent "<agent command>" --rounds 2 --stop-on-repeat --json -- python bench.py` | Choose one unambiguous name, check the returned file and function, enforce a total attempt budget. |
| Python bindings, test cases, agent retries, compile, replay, gate and per-call timings | Already orchestrated by `go` | Record the evidence. Never bypass the gate. Only `stage = on` proceeds to application measurement. |
| Switching | `go` inserts an enable block and creates a Rust crate. `disable` can undo a block. | Confine edits to a disposable copy. Restore the entire last good checkpoint on rejection, including generated files. |
| Native loading and diagnostics | `RUST_ANYTHING_MODE=new` raises on missing native imports. `old` and per-unit overrides select Python. | Clear inherited overrides, require native loading during trials and verify the final result against a pristine baseline. |

**Integration details**

- `go` profiles again and selects by name. Skip duplicate names, entry-script definitions, functions already attempted, and modules already modified in this MVP. Start with independent, top-level, CPU-bound functions with simple argument types. Treat estimated ceilings as screening hints only.
- Read JSON even on nonzero exit. Record `thin`, `mismatch`, `gate_failed` and `slower` as unsuccessful trials. Stop with diagnostics on `setup`, missing JSON, unexpected stages or agent failure. Success exit codes also cover `waiting_for_port` and `passed`, neither of which confirms activation.
- The installed Codex CLI rejects the built-in 6.5.0 shorthand's `--full-auto`. For the Codex option, pass the single custom agent argument `codex exec --sandbox workspace-write -` to `go`. Verify this with a live trial before release. The engine sends the prompt on stdin from the generated crate directory.
- Resolve the Python executable before changing working directories. Set `RUST_ANYTHING_PYTHON` and `PYO3_PYTHON` consistently. Check that imports resolve to the trial copy. Reject projects with existing enabled ports for v0.1.

## Build in Turbo

1. **Run manager** — Keep a pristine baseline outside the source tree. Start each numbered trial from the last accepted checkpoint, including ignored native builds. Keep earlier trials in place for recovery. Copies cannot isolate network calls, database writes or other external effects.
2. **Workload runner** — Run fresh unprofiled processes with the same interpreter, inputs and environment. Capture elapsed wall time, exit code and output. Abort on unstable baseline output or excessive timing noise. Reject edits outside the expected engine files and enable block, particularly edits to the benchmark and tests.
3. **Planner** — Try eligible recommendations first, then experimental functions confirmed by two profiles. After an acceptance, profile the combined version again. After rejection, restore the checkpoint and try the next candidate. Stop at the target, candidate limit, time limit, or exhaustion. Track attempts by module and function and bound agent retries separately.
4. **Decision and report** — Keep raw timings, version information, commit, command, trial outcomes, rejection reasons and final speedup in `report.json`. Print a concise summary. Never count a per-function speedup as a workload speedup. Persist a checkpoint before changing the selected version so interruptions cannot promote an unverified trial.

## Proposed acceptance policy

Use these as tunable starting values, then calibrate against real workloads.

- Compare the current best version with the new trial. Warm up each once, then run five paired measurements, alternating which version goes first. Exclude builds, profiling and agent time from workload timing. Report optimization time separately.
- Require successful exits, identical stdout and stderr to the pristine reference, and a passing project test command when configured. Any mismatch rejects the trial. These checks cover exercised behavior only.
- Require at least 5% lower median elapsed time and wins in at least four of five pairs. If baseline median absolute deviation exceeds 3% of its median, stop and report an unstable benchmark. Repeat inconclusive measurements at most once.
- Recheck the final combination against the pristine version with the same protocol. Report speedup as original median divided by final median. A target of 1.30 means a 1.30× speedup, about 23% less time. Report partial gains honestly. Withdraw the recommendation if the final comparison fails.

## Delivery order

| Milestone | Demonstration required |
| --- | --- |
| 1. Prove the decision | Use a deterministic Python fixture and a prepared port. Verify one real gain, reject an output mismatch, and reject a fast function with negligible overall impact. Test the decision logic with synthetic timing samples to avoid flaky CI. |
| 2. Integrate one live port | Exercise the local Codex command, parse a real `go` outcome, load the extension, benchmark the workload and rerun the selected copy independently. Verify the original checkout is unchanged. |
| 3. Close the loop | Use two independent modules. Accept one change, reject another, then show the first still runs. Test re-profiling after success, duplicate names, missing extensions, interrupted builds, budget exhaustion, and a workload with no suitable candidates. |
| 4. Validate usefulness | Run a second representative Python batch job. Publish the local comparison in the report with raw timings, test results and the total optimization cost in elapsed time. Confirm every claimed improvement reproduces. |
| 5. Expand automatic discovery | Use direct time to tell wrappers from hot loops. Confirm experimental candidates twice, preserve the recommended-only policy, and exercise automatic selection against the pinned real packages. |
| 6. Isolate Python computations | Extract typed methods and local helpers inside a trial. Verify Python parity before generation, require independent engine eligibility, and test Mistune's renderer and full Markdown workload separately. |
| 7. Batch independent calls | Rebuild one retained port with Rust Anything's batch API. Audit each result and compare the full job against scalar Rust and original Python before exporting it. |
| 8. Tune batch size and conversion | Screen bounded chunk sizes, transfer strings by ownership, avoid redundant text conversions and audit the selected batch before independent measurement. |
| 9. Compose native pipelines | Chain compatible retained ports, fold integer sums and checksums in Rust, and compare with the previous scalar or batch selection. |
| 10. Reuse scalar ports | Track dependency and runtime fingerprints, then recheck cached ports on each workload. |
| 11. Cache native builds and tuning | Reuse compatible native artifacts and chunk-size screenings while measuring every selection again. |
| 12. Automate the workflow | Run discovery, scalar optimization, batching, fusion and export from one command. |
| 13. Iterate on retained work | Group compatible sites, fuse longer chains and replan against the selected checkpoint within a pass and time limit. |
| 14. Harden production runs | Bound engine processes, check saved file digests, recover intact accepted work, verify disposable copies and stage exports before publication. |
| 15. Prepare the release | Build and verify a Windows x64 preview with a native demo, installation checks, dependency notices, launch materials and fresh benchmark evidence. |

**Defer** import hooks, automatic regeneration after edits, adaptive dispatch, continuous integration services, portable wheels, other languages and non-Rust optimizations. Revisit these after the acceptance loop demonstrates repeatable gains.

## Evidence from this workspace

The installed binary and checkout both report 6.5.0. In Phase 2, Codex implemented `count_vowels` in the trial. Rust Anything verified all 1,222 cases and activated the PyO3 extension. Turbo confirmed a native call and measured a 6.05× whole-job speedup. The trial also passed an independent rerun. The original Python files matched their snapshot byte for byte.

In Phase 3 the [three-module workload](examples/pipeline/bench.py) used a scripted port writer with the real engine to verify rejection and recovery. Two retained native functions gave a measured 2.31× speedup. An independent rerun verified that the rejected function still ran in Python.

In Phase 4, the [real package benchmarks](benchmarks/README.md) exercised XlsxWriter, mdurl and Mistune. With explicit experimental selection, the XlsxWriter auto-fit job ran 2.12× faster and measured 1.93× on independent verification. Both other jobs retained Python with no agent turns. The CLI supports local planning, setup checks, report recovery, independent verification and runtime export. See the [installation guide](INSTALL.md).

In Phase 5, the default [discovery policy](src/discovery.rs) identified XlsxWriter's width loop and mdurl's encoder without a function name. Mistune's hot methods remained outside the engine's supported set. The real-package integration test uses deterministic local ports to separate selection and verification from model variability.

Phase 6 selected `HTMLRenderer.block_html` from Mistune with a read-only field and an imported helper. The [renderer fixture](benchmarks/mistune-results.json) measured a 1.27× speedup on independent verification. The original Markdown parser job retained Python.

Source references — [candidate selection](https://github.com/erkamyaman/rust-anything/blob/v6.5.0/src/worth_it.rs), [port workflow](https://github.com/erkamyaman/rust-anything/blob/v6.5.0/src/go.rs), [CLI exit handling](https://github.com/erkamyaman/rust-anything/blob/v6.5.0/src/main.rs), [Python switching](https://github.com/erkamyaman/rust-anything/blob/v6.5.0/src/enable/block.rs), [Python interpreter selection](https://github.com/erkamyaman/rust-anything/blob/v6.5.0/src/harness_py.rs).

Phase 7 added `turbo batch` as a local follow-up to a retained port. The [package trials](benchmarks/README.md) kept scalar Rust for mdurl, Mistune's HTML renderer and XlsxWriter's short labels. Batching 80,000 long catalog descriptions saved 13.65% over scalar Rust and 6.52% on a second comparison.

Phase 8 made adaptive sizing the default for `turbo batch`. Relative to the saved Phase 7 batches, the new trials reduced elapsed time by 33.49% on Mistune HTML blocks and 7.69% on XlsxWriter catalog descriptions. Both cleared separate comparisons against scalar Rust and original Python. The [four-workload results](benchmarks/adaptive-results.json) also cover the two jobs that retained scalar Rust.

Phase 9 added `turbo pipeline` for compatible retained functions and ordered reductions. The [five jobs](benchmarks/pipeline-results.json) include a composed mdurl and XlsxWriter port. The Mistune renderer saved 25.26% over its Phase 8 batch and 24.77% on a separate comparison. The remaining jobs kept their earlier selections.

Phase 10 added an opt-in, local cache of accepted scalar ports. Turbo checks module dependencies and native artifacts before running fresh verification. A [cold and warm mdurl pair](benchmarks/cache-mdurl.json) reduced optimization time from 122.02 to 15.67 seconds. The [package suite](benchmarks/cache-results.json) reused six ports across five workloads. After editing XlsxWriter in the combined job, the unchanged mdurl port still qualified independently.

Phase 11 extended the cache to batches and fused pipelines. Native builds and automatic chunk sizes are stored independently. The [Mistune trials](benchmarks/native-cache-mistune.json) reduced batch optimization time by 82.2% and pipeline optimization time by 81.2%. The [imported package suite](benchmarks/native-cache-results.json) reused all eight eligible builds and repeated the item audits and timing decisions.

Phase 12 added `turbo auto` for one scalar search followed by verified batch and pipeline trials. The command keeps the last verified selection across rejected and unsupported trials, records a combined report and can export a runnable project. The [empty-cache Mistune test](benchmarks/auto-cold.json) progressed from 1.31× scalar to 1.95× batched and 2.30× fused. The [package suite](benchmarks/README.md#phase-12-autonomous-optimization) covers all three packages, a two-port chain and a Markdown job that stays in Python.

Phase 13 added iterative local optimization. `turbo auto` groups compatible sites, can compose up to eight retained calls, and replans from the best verified checkpoint for each remaining function. `--max-passes` limits local search. `--agent local` uses trusted scalar cache entries and allows new local builds without model calls. See [Phase 13 package benchmarks](benchmarks/README.md#phase-13-iterative-optimization).

Phase 14 added `turbo check` and `turbo recover`, bounded Rust Anything commands, staged exports and cache writes, and isolated verification. The [reliability harness](benchmarks/reliability.py) relocates saved runs, changes a native library in a copy, truncates a report and checks recovered outputs against the baseline.

Phase 15 prepared the [Windows release candidate](RELEASE-NOTES.md). The [launch checklist](LAUNCH.md) covers the local release gate and the remaining publication decisions. The [package trials](benchmarks/README.md#phase-15-windows-release-candidate) use the CLI extracted from the ZIP.
