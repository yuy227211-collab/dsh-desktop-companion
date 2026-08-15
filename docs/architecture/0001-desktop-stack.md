# ADR 0001: Native Rust tray stack

- Status: Accepted for the MVP
- Date: 2026-08-15

## Context

The product is a background companion with one native tray/menu-bar menu. It
does not need an application window or rendered web UI. It must share service,
configuration, and status logic across Linux, Windows, and macOS while keeping
platform behavior explicit.

The Linux interaction prototype used the GPL-3.0 Custom Command Menu GNOME
extension. We inspected its behavior and license, but no source, artwork, or
schema implementation is copied into this repository.

## Options considered

| Option | Native tray/menu | Runtime footprint | Cross-platform maintenance | Main issue for this product |
| --- | --- | --- | --- | --- |
| Tauri 2 application | Yes | Small, but includes the OS WebView stack | Low | Full WebView application surface is unused; Linux builds require WebKitGTK |
| Electron | Yes | High because Chromium and Node ship with the app | Low | Disproportionate memory/package cost for a tray-only process |
| Separate GTK / WinUI / AppKit apps | Best platform-specific control | Low | High | Three implementations and release pipelines for one small feature set |
| Rust `tray-icon` + `muda` + `tao` | Yes | Low; no browser/WebView | Low to medium | A few OS-specific lifecycle details remain explicit |

## Decision

Use Rust with `tray-icon`, `muda`, and `tao`, the same maintained native tray,
menu, and event-loop primitives used in the Tauri ecosystem. Use `rfd` for
native confirmations, `sysinfo` plus platform commands for process evidence,
and a bounded `reqwest` client for HTTP health.

This preserves a single codebase and native menus without a rendering engine.
Service control lives in a UI-independent library and the binary exposes a
JSON `--status` path, so core behavior is testable without a desktop session.

## Consequences

- Linux requires GTK 3 and AppIndicator development/runtime packages and a
  GNOME shell indicator host.
- Windows and macOS need real-machine validation; cross-compilation or CI is
  not evidence of tray placement, notification-area persistence, or signing.
- A future rich settings window could justify moving the event-loop shell to a
  full Tauri 2 application while retaining the Rust service/config modules.
- The app uses an original generic icon. The upstream DeepSeek Harness favicon
  stays excluded until an asset/trademark license is independently confirmed.

## Sources reviewed

- [Tauri 2 system tray documentation](https://v2.tauri.app/learn/system-tray/)
- [Electron Tray documentation](https://www.electronjs.org/docs/latest/api/tray/)
- [`tray-icon` repository and platform notes](https://github.com/tauri-apps/tray-icon)
- [Custom Command Menu repository](https://github.com/StorageB/custom-command-menu)
- [DeepSeek Harness repository](https://github.com/deepseek-ai/deepseek-harness)
