# Rust Turbo Windows preview

**1.0.0-rc.2** ships as a Windows x64 pip wheel on GitHub Releases. The wheel includes the CLI, the scoring DLL, examples for the demo, project licenses and dependency notices. The portable ZIP is a separate local build with the additional example projects. Cargo and PyPI publication are separate from GitHub Releases.

## Wheel checklist

1. Update the SemVer version in Cargo.toml and refresh Cargo.lock. Hatchling reads the Cargo version. Check that the filename uses its Python equivalent, such as `1.0.0rc2`.
2. On Windows x64 with a stable MSVC toolchain and Python 3.12, build from the reviewed checkout. Start with a fresh destination and use the exact wheel you plan to attach.

```powershell
python -m pip wheel --no-deps --wheel-dir target/pip-release .
$wheel = (Get-Item target/pip-release/*.whl).FullName
python -B scripts/verify_wheel.py $wheel --work-dir target --output target/pip-release/smoke.json
```

3. Install that file in a dedicated environment. Pass its `Scripts/turbo.exe` to the [package workloads](benchmarks/README.md). Keep the workload interpreter consistent with the saved port caches. Compare the resulting reports and private recovery checks with `python -B benchmarks/check_release.py RUN_DIRECTORY target/pip-release/smoke.json --reference phase15`.
4. Check the SHA-256 of the tested file against both pip installation links. Use the release tag for the tested source commit. Mark preview releases as prereleases. After publication, install from the public URL in a new environment and run `turbo demo`. Never silently replace a published wheel.

## Historical ZIP validation

- The original Phase 15 ZIP (before project license files were added) is 1,067,792 bytes. SHA-256 is `5724cdb18774d76b2410145f5110844b39d510d05dd9678010ac3b43f8af7f35`.
- The local Windows run passed formatting, Clippy, 72 standard Rust tests, seven packaging tests and the [smoke test](benchmarks/phase15-smoke.json). Eight opt-in integration tests were skipped by the standard suite. This test was run on a development machine.
- All [eight workload exports](benchmarks/phase15-summary.json) and 16 recovered exports matched Python. No live model calls were made.

The Phase 15 digest identifies that historical build only. New packages include both project licenses and updated instructions. Use a fresh destination for checks and a new version and digest before distributing a binary.

## Build and validate the portable ZIP

Use a Windows x64 MSVC machine with stable Rust, rustfmt, Clippy, the C++ linker and 64-bit Python 3.12 on PATH. Begin from a clean checkout of Rust Turbo. Warm or vendor the locked dependency set first if working offline. Run from the project root in PowerShell.

```powershell
./scripts/release-windows.ps1
```

The [release script](scripts/release-windows.ps1) runs formatting, Clippy, workspace tests and packaging tests. It builds the locked workspace with local paths remapped, constructs the ZIP from an explicit file list, and verifies its checksum, version, target and file hashes. It then extracts to a temporary path containing spaces and runs both demos with just Python and Windows system tools on PATH. The wrong candidate must fail its test before timing. The correct one must finish a paired comparison. Performance on a busy build host can vary.

Only a checked archive reaches `dist/`. A different ZIP with the same name there stops the release script. Use `-Destination` with a fresh folder for experiments. The lower-level `package-windows.ps1` only builds files and may replace existing output. Keep the smoke report printed by the release script. The [Windows CI job](.github/workflows/windows.yml) checks both the ZIP and wheel without uploading files, using models or accessing private port caches.

For an independent check of a trusted build, obtain its SHA-256 from the release owner separately and set `$digest` to that value. This command executes code in the ZIP after validation.

```powershell
python -B scripts/verify_release.py dist/rust-turbo-1.0.0-rc.2-windows-x64.zip --sha256 $digest --output smoke.json
```

## Release review

1. Confirm the Cargo version and lockfile match the notes, installation guide and proposed tag. Review the file list and notices. Reject local paths, captured inputs, reports, caches or unrelated binaries in a public ZIP.
2. Run the [eight package workloads and recovery checks](benchmarks/README.md#phase-15-windows-release-candidate) with the extracted binary. Compare output checksums with the previous release and investigate regressions. Keep raw project snapshots and logs private. Run `check` against prior saved runs before recommending upgrades.
3. Before distributing binaries, confirm the support channel and signing decision. Check that both project licenses and the [dependency notices](THIRD-PARTY.md) are present. Enable private vulnerability reporting on GitHub and verify the [reporting instructions](SECURITY.md). Cargo publishing is disabled.
4. Test on a clean Windows x64 machine with just 64-bit Python. For full optimization, also test a fresh, authorized Codex port on non-sensitive sample data with the documented toolchain. The local release gate exercises cached ports and the prepared demo.
5. If signing or changing packaged files, regenerate the manifest and ZIP, rerun verification and benchmarks, and issue the new digest. Give changed published builds a new version. After approval, tag the tested source, publish only approved assets and notes, verify the downloaded digest through a separate trusted channel and repeat the demo.
6. Monitor install failures, native-load errors, output mismatches and slowdowns. Ask for the CLI and Python versions, operating system, sanitized command, exit code and a minimal reproducible input. Avoid collecting private runs or caches.

## Rollback

If an output mismatch or broken archive is confirmed, mark the affected version withdrawn and direct users to the prior verified release. Switch to the old executable and the untouched project and run directories. For damaged copies, use `check` and `recover` on trusted runs and repeat project tests. Keep the original Python workload as the reference.

## Draft announcement

Try Rust Turbo on Windows x64. With 64-bit Python installed, install the prerelease wheel from GitHub and run `turbo demo` to compare Python with a prepared Rust implementation. Then run `turbo demo --incorrect` to see a wrong answer rejected before timing.

On one Windows machine, seven of eight sample jobs using mdurl, Mistune and XlsxWriter ran 2.00× to 19.44× faster than their Python baselines. The Markdown parser stayed on Python. These measurements use synthetic inputs and cached ports and exclude optimization time.

For your own repeatable Python job, `turbo plan` shows where the time goes. With the full toolchain, `turbo auto` tries Rust ports, batches and pipelines, checks the results, and exports a separate working copy. Live Codex use is explicit. Review the [setup guide](INSTALL.md) and [benchmark results](benchmarks/README.md#phase-15-windows-release-candidate) before trying it on your project.
