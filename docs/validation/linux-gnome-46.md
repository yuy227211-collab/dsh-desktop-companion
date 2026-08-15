# Linux GNOME 46 MVP validation

- Date: 2026-08-15
- Host: Ubuntu, Linux 7.0.0 x86-64
- Desktop: GNOME Shell 46.0, X11
- Rust toolchain: rustc/cargo 1.96.0
- Service under observation: local `deepseek-harness-web.service`

## Outcome

The Linux MVP was built and exercised against the existing local Harness
service. Independent process and HTTP probes agreed that the service was
running and healthy. The GNOME AppIndicator host registered the companion's
StatusNotifier item and native menu. The time-bounded tray smoke test exited
without changing the Harness process or health.

This is an implementation and platform acceptance result, not a scientific or
Harness workload result.

## Checks actually run

```text
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --locked
./scripts/build-release.sh
dsh-desktop-companion --status
cargo packager --release --formats deb,appimage
```

Observed results:

- Formatting and Clippy completed without warnings.
- All 8 tests passed. They include isolated real HTTP/PID probing, bounded log
  tailing, systemd output parsing, secret-like URL rejection, and an exact-PID
  process-stop test against a disposable child process.
- The status command reported `running_healthy`, process running, HTTP healthy,
  one PID, and HTTP 200. A separate `systemctl --user show` and direct `curl`
  agreed with those observations.
- `ubuntu-appindicators@ubuntu.com` was enabled and active.
- The registered native menu contained a disabled live-status row plus Open,
  Refresh, View Logs, Open Project Directory, Open Configuration, Restart,
  Stop, and Quit actions.
- The final five-second tray run measured the same systemd MainPID before and
  after exit, with HTTP 200 after exit. A second 20-second run exposed the same
  live PID and menu layout over D-Bus, then exited cleanly.
- The generated Debian package installed a desktop entry, original icons,
  AppStream metadata, documentation, and the path-remapped release binary.
- The AppImage included the AppIndicator/dbusmenu libraries that are loaded at
  runtime and therefore are not discoverable from the executable by `ldd`.
- Repository and packaged-binary scans found no originating home-directory
  path, credential material, or copied DeepSeek/third-party icon.

The live Stop and Restart actions were not invoked because they would disrupt
an existing user service. Their shared control paths are covered by unit tests;
both UI actions also require a native confirmation dialog.

The journal showed that the Harness service itself was stopped and started once
between an earlier status sample and the final smoke test. The journal did not
identify the caller, so no cause is inferred. No live stop or restart command
was issued during this companion validation; the final before/after PID check
is the evidence used for the non-disruption result above.

## Unverified scope

- Windows tray placement, lifecycle, packaging, signing, and SmartScreen.
- macOS menu-bar lifecycle, packaging, signing, notarization, and Gatekeeper.
- Wayland-specific GNOME behavior (the exercised session was X11).
- Distribution environments without an AppIndicator/StatusNotifier host.

After the first publication, GitHub Actions formatting, Clippy, tests, and
release builds passed on `ubuntu-24.04`, `windows-2025`, and `macos-15` for
commit `017cb1c`. That is compiler/test evidence only; the Windows and macOS
runtime limitations above remain.
