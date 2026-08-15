# Contributing

Thank you for helping improve DSH Desktop Companion.

## Before opening a change

Open an issue for changes that alter configuration semantics, process-control
authority, or supported platforms. Small fixes and tests can go directly to a
pull request.

Never commit credentials, private service URLs, user-specific absolute paths,
logs, generated local configs, or DeepSeek/third-party artwork without an
explicit redistributable license.

## Local checks

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --locked
cargo build --release --locked
```

For process-control changes, use an isolated mock process/service first. Do not
stop a shared or unrelated service. Record which platforms were actually
tested; do not infer Windows or macOS runtime behavior from a Linux build.

## Pull requests

- Keep changes small and focused.
- Add or update tests when behavior changes.
- Explain the observed problem, the implementation, checks actually run, and
  remaining platform uncertainty.
- Preserve failed or negative test results in the PR description.
- Update `config.example.toml` and README when the schema changes.

All contributions are accepted under the repository's MIT license.
