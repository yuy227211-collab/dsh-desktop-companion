# Repository guidance

- Inspect `src/config.rs` and `src/service.rs` before changing control behavior.
- Status must remain derived from independent process and HTTP evidence.
- Never add telemetry, credential persistence, shell interpolation, or private
  absolute paths to tracked files.
- Stop/restart changes require isolated tests before any live service action.
- Keep Windows/macOS claims explicitly unverified until run on those systems.
- Run formatting, clippy, tests, and the Linux tray smoke test when available.
