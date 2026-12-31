# Security and data handling

## Report a sensitive issue privately

Use the repository's **Security → Report a vulnerability** option when available. If it is unavailable, ask a maintainer for a private reporting channel without describing the issue publicly. Keep sensitive details out of issues, discussions, pull requests and public logs.

Include the affected version or commit, operating system, Python version, workflow, expected behavior and observed impact. Use a minimal synthetic example. Remove credentials, personal paths, private code and customer data. Avoid attaching a full run, cache or native binary.

The current preview is the focus of maintenance. There is no published support window or promised response time for older builds.

## Running Turbo

- Treat projects, tests, build scripts, native extensions and caches as executable code. Use projects you trust. Workload copies can still access external files, services and network resources. Repeated benchmarking can repeat side effects.
- `--agent codex` authorizes live generation. Project source, examples and diagnostics may be transmitted to the configured model and incur costs. Check your organization's rules first. `--agent local` can build native code. `--cache-only` can execute existing native artifacts. Neither mode invokes Codex.
- Store run directories and caches privately. They can contain source, recorded inputs, commands, local paths, environment details and compiled libraries. Share only sanitized excerpts.
- Compare a release checksum with a digest from a trusted independent source. A checksum or a successful `turbo check` detects changes relative to a reference. It cannot establish the origin of an untrusted archive or report.
- On an unexpected output or integrity failure, stop using the affected export. Return to the original Python project and retain the private run for diagnosis. Use `recover` only with trusted checkpoints, then rerun project tests.
