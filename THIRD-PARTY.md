# Third-party components

## Locked Rust dependencies

The 1.0.0-rc.2 [lockfile](Cargo.lock) resolves 39 third-party packages across targets. The Windows x64 MSVC package includes notices for 38 dependencies. The Unix-only dependency `libc` is excluded from that build. These counts include build tools and transitive dependencies.

| License expression reported by Cargo | Packages across targets |
| --- | ---: |
| MIT OR Apache-2.0 (either order) | 35 |
| MIT | 2 |
| Unlicense OR MIT | 1 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 1 |

The pip wheel uses Hatchling at build time and ships the native dependency notices at `rust_turbo/bin/THIRD-PARTY-NOTICES.txt`. It carries both project licenses under `.dist-info/licenses/` and has no Python runtime dependencies.

The [packager](scripts/bundle.py) reads the target-specific dependency metadata and includes package names, versions and license expressions in `manifest.json`. It collects the upstream license and notice files in `THIRD-PARTY-NOTICES.txt`, including the Unicode terms from `unicode-ident`. These files concern dependencies. They do not grant rights to Rust Turbo itself.

To review changes after a dependency update, compare the complete and Windows-specific package lists, inspect new license files and review the generated notices before publishing.

```sh
cargo metadata --locked --format-version 1
cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
```

Keep raw metadata private because it contains machine-specific paths.

## External tools and benchmarks

- [Rust Anything](https://github.com/erkamyaman/rust-anything) by Erkam Yaman is an independent project. Turbo invokes version 6.5.0 through its CLI. Its manifest identifies the MIT license. The executable is installed separately.
- Python, Git, the Rust toolchain and the Codex CLI are also separate installations. See [installation](INSTALL.md) for which commands need them.
- [Benchmark preparation](benchmarks/prepare.py) copies locally installed, [pinned Python packages](benchmarks/requirements.txt) into a separate staging area. This repository includes drivers and measurements. Keep staged third-party source, generated ports and native caches out of release artifacts. Review the upstream terms and preserve notices before distributing any derivative work.
