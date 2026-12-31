# Rust Turbo

Profile Python workloads, try Rust optimizations and keep verified speedups.

The wheels include the Rust CLI, a compiled scoring demo and dependency notices. Try the preview with 64-bit Python 3.9+ on Windows x64, macOS 11+ (Intel or Apple silicon), or Linux with glibc 2.35+ (x86-64 or ARM64). The demo has no Python runtime dependencies.

```sh
python -m pip install --pre rust-turbo
turbo doctor --mode demo
turbo demo
```

Use `rust-turbo` or `python -m rust_turbo` if another tool uses the name `turbo`. Planning requires Git and Rust Anything 6.5.0. Compiling ports requires the Rust toolchain and a linker. Live Codex calls are explicit and may transmit source code and use account credits. Run trusted workloads only.

[Installation and workflow requirements](https://github.com/realANTEC/rust-turbo/blob/main/INSTALL.md) · [Security](https://github.com/realANTEC/rust-turbo/security/policy)
