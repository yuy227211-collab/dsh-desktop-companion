# DSH Desktop Companion

[![CI](https://github.com/yuy227211-collab/dsh-desktop-companion/actions/workflows/ci.yml/badge.svg)](https://github.com/yuy227211-collab/dsh-desktop-companion/actions/workflows/ci.yml)

A small, native tray/menu-bar companion for a locally running
[DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) service.
It reports the service's real process and HTTP state and exposes safe shortcuts
for opening, starting, refreshing, viewing logs, restarting, and stopping it.

The companion is a separate community project. It is not affiliated with or
endorsed by DeepSeek. It does not bundle DeepSeek code, credentials, or brand
artwork.

## What works

- Native tray/menu-bar menu from one Rust codebase.
- Independent process and HTTP probes; there is no UI-owned fake running flag.
- PID display when the configured process probe can identify one.
- Configurable URL, health endpoint, start command, working directory, process
  probe, stop method, project directory, and log source.
- Native confirmation before stop or restart.
- No telemetry, analytics, account integration, or credential storage.
- Headless `--status` mode for diagnostics and automation.

| Platform | Target experience | Current validation |
| --- | --- | --- |
| Linux / GNOME | AppIndicator/StatusNotifier tray menu | Built and exercised on GNOME 46; see [validation notes](docs/validation/linux-gnome-46.md) |
| Windows 10/11 | Notification-area tray menu | CI formatting, tests, Clippy, and release build pass; hardware behavior untested |
| macOS 13+ | Accessory menu-bar item without a Dock icon | CI formatting, tests, Clippy, and release build pass; hardware behavior untested |

On stock GNOME, an AppIndicator host extension is required because GNOME Shell
does not expose legacy tray icons by itself. Ubuntu commonly ships one; other
distributions can install the AppIndicator/KStatusNotifierItem extension.

## Architecture

This is a tray-only program, so it uses Tauri ecosystem primitives directly:
[`tray-icon`](https://github.com/tauri-apps/tray-icon),
[`muda`](https://github.com/tauri-apps/muda), and
[`tao`](https://github.com/tauri-apps/tao). This keeps native menus and one
cross-platform Rust codebase without embedding Chromium or requiring a WebView
that the product does not use. The short comparison and decision record is
[ADR 0001](docs/architecture/0001-desktop-stack.md).

## Quick start on Linux

Prerequisites on Ubuntu 24.04 / Debian-family systems:

```bash
sudo apt install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Build, test, inspect the real status, then launch the tray process:

```bash
cargo test --locked
cargo build --release --locked
./target/release/dsh-desktop-companion --status
./target/release/dsh-desktop-companion
```

The first launch creates a private local configuration. Print its exact path
without guessing platform conventions:

```bash
dsh-desktop-companion --print-config-path
```

On Linux, the generated default checks for
`~/.local/bin/launch-deepseek-harness`. When present, it uses that launcher and
tracks `deepseek-harness-web.service`; otherwise it starts `dsh web` directly.
It also detects the conventional English or Chinese `Documents/ChatGPT`
project directory when it exists. These resolved local paths are written only
to the user's config directory, never to this repository.

For a time-bounded tray smoke test:

```bash
cargo run -- --quit-after 10
```

`--quit-after` is intentionally hidden from normal help output and does not
stop the configured service.

## Configuration

See [`config.example.toml`](config.example.toml) for the Linux systemd-based
setup used by the original prototype. Restart the companion after editing the
file.

Commands are executed directly, not through `sh`, `cmd.exe`, or PowerShell.
This avoids shell interpolation: put the executable in `program` and every
argument in `args`. `~/` is expanded for paths and program names.

Process probes:

- `systemd-user-unit`: asks `systemctl --user show` for `ActiveState` and
  `MainPID` (Linux).
- `pid-file`: reads a PID and confirms that the OS still has that process.
- `command-contains`: scans the OS process table for a literal substring.

Stop methods:

- `systemd-user-unit`: stops only the configured user unit.
- `process`: sends a graceful termination to the PID returned by the process
  probe, waits, then force-kills only that same PID if necessary.
- `command`: runs an explicit command and argument list.
- `none`: disables Stop and Restart.

Log sources:

- `systemd-user-unit`: captures the last configured number of journal lines.
- `file`: reads a bounded tail of a local file.
- `command`: captures bounded stdout/stderr from an explicit command.
- `none`: disables View Logs.

View Logs writes a local snapshot beneath the OS cache directory and opens it
in the default text viewer. It never uploads the snapshot.

URLs containing user info or credential-like query keys such as `token`,
`api_key`, `password`, or `secret` are rejected. Use the Harness service's
normal local authentication mechanism instead of putting secrets in this
companion's config.

## Building on Windows and macOS

Windows requires the stable Rust MSVC toolchain and Visual Studio Build Tools.
macOS requires the stable Rust toolchain and Xcode Command Line Tools. Then run:

```text
cargo test --locked
cargo build --release --locked
```

Create a path-remapped release build (so local checkout/home paths are not
embedded in distributed binaries), then create a native package with
[`cargo-packager`](https://github.com/crabnebula-dev/cargo-packager):

```bash
cargo install cargo-packager --version 0.11.8 --locked
./scripts/build-release.sh
cargo packager --release
```

On Windows PowerShell, replace the build-script line with
`./scripts/build-release.ps1`.

Windows and macOS behavior is intentionally marked unverified until exercised
on those operating systems. In particular, code signing, Gatekeeper/SmartScreen
reputation, login-at-startup behavior, and OS-specific DSH launch conventions
remain release-candidate checks.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --locked
```

GitHub Actions runs those checks on Linux, Windows, and macOS. All three jobs
passed for the first cross-platform fix on 2026-08-15. This is build evidence,
not Windows or macOS tray-runtime evidence. Tagging `v*` starts a draft
packaging workflow, but publishing signed packages still requires
maintainer-owned code-signing credentials configured as GitHub secrets. No
secret belongs in the repository.

See [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## 中文说明

这是一个独立的 DeepSeek Harness 桌面托盘伴侣。状态同时来自真实进程
和 HTTP 探测，不使用 UI 内部开关冒充运行状态；停止和重启前必须确认。
程序不收集遥测、不接触账号，也拒绝在 URL 中保存疑似凭证。Linux GNOME
46 已作为 MVP 验证目标；Windows 与 macOS 的格式、测试、Clippy 和 release
构建已在 GitHub CI 通过，但未做实机托盘验证，发布签名包前必须补齐签名与
平台验收。

## License

MIT. The original project icon is covered by the same license. DeepSeek and
DeepSeek Harness names and marks belong to their respective owners.
