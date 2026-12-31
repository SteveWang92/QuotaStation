# QuotaStation

[![CI](https://img.shields.io/github/actions/workflow/status/SteveWang92/QuotaStation/ci.yml?branch=main&label=CI&style=flat)](https://github.com/SteveWang92/QuotaStation/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/SteveWang92/QuotaStation?style=flat)](https://github.com/SteveWang92/QuotaStation/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/SteveWang92/QuotaStation/total?style=flat)](https://github.com/SteveWang92/QuotaStation/releases)
[![License](https://img.shields.io/github/license/SteveWang92/QuotaStation?style=flat)](LICENSE)
![Windows](https://img.shields.io/badge/Windows-0078D4?style=flat)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8D8?style=flat&logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-000000?style=flat&logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-20232A?style=flat&logo=react&logoColor=61DAFB)

A Windows app for tracking AI coding quotas, reset times, token usage, and estimated API
costs. All usage history stays on your computer.

![QuotaStation dashboard showing Codex and Claude Code quotas with hourly usage charts](docs/images/dashboard.png)

QuotaStation supports Codex and Claude Code. It brings their current limits and
local usage history into one dashboard, with smaller views available from the system tray,
Windows taskbar, and desktop.

## Features

- See how much of each quota window has been used and exactly when it resets.
- Track several Claude accounts side by side, one for each configuration folder.
- Open a compact panel from the system tray or keep an optional status widget in the taskbar.
- Pin a quota card to the desktop, behind every window and still there after Win+D.
- Show quota, context, model, and Git details in the Claude Code status line, laid out and
  previewed in Settings.
- Review hourly usage for recent ranges and daily usage for longer ranges.
- Compare providers, models, token categories, devices, and the previous period.
- Find sessions by name, project, model, duration, tokens, or cost, and open one to see its
  usage and read its conversation and tool calls.
- Keep a history of scheduled and possible early quota resets.
- Switch a provider's quota off to stop reading and showing it, keeping its usage history.
- Export diagnostics that leave out credentials, account details, prompts, source code, and
  private file paths.
- Combine totals from several Windows computers through a folder managed by Proton Drive,
  Syncthing, or another file-sync tool.

<img src="docs/images/quick-panel.png" alt="QuotaStation quick panel showing Codex and Claude Code quotas" width="760">

## Install

Download the latest `QuotaStation_X.Y.Z_x64-setup.exe` from the
[releases page](https://github.com/SteveWang92/QuotaStation/releases/latest) and run it. The
installer is for 64-bit Windows 10 or later, installs for the current user, and does not need
administrator rights. Windows 11 already includes the required WebView2 runtime.

Install and sign in to whichever supported client you want to monitor:

- Put the official Codex CLI on `PATH` to read Codex quotas and usage.
- Install Claude Code to read its local usage history. Quota percentages become available
  when its optional QuotaStation status line is enabled and Claude Code supplies them.

QuotaStation reads local session records and receives quota data from the clients through
local interfaces. It does not log in to provider accounts, handle their credentials, or
change their settings unless you explicitly enable or remove the Claude Code status line.

The installer is unsigned, so Microsoft Defender SmartScreen may show a warning. On systems
that allow unsigned applications, choose **More info** and then **Run anyway** after confirming
that the download came from this repository. Some managed computers may block unsigned apps
entirely. [Development](docs/development.md#packaging-and-distribution) explains the signing
decision.

Install a newer release over the existing one to update without losing settings or history.
Uninstalling removes QuotaStation's shortcuts, Windows startup entry, and the Claude Code
status line or notification hook it installed. Local history and settings are kept by default;
select **Delete app data** in the uninstaller if you want those removed too.

Because they are kept, reinstalling comes back to the same history and settings, and the
first start puts back whichever of the startup entry, status line and notification hook were
switched on when you uninstalled. That happens once, after an uninstall; QuotaStation never
changes Claude Code's settings on an ordinary start.

## Privacy

- Usage history, quota readings, settings, and logs stay on the local computer.
- QuotaStation does not call provider APIs directly. It can send two requests of its own, both
  off unless switched on and neither carrying user data: a clock check against
  `time.windows.com`, and a daily download of the public pricing catalog from GitHub.
- Provider credentials remain with the installed client or the operating system.
- Prompts, source code, raw sessions, account details, and complete file paths are not stored
  in QuotaStation's database or diagnostic export. A session's title and folder name are kept
  in the local database; its conversation is read from the client's own log only while open.
- Multi-machine sharing sends only hourly and daily totals through the folder you choose.

## Documentation

- [Architecture](docs/architecture.md)
- [Development](docs/development.md)
- [Multi-machine usage](docs/multi-machine.md)
- [Contributing](CONTRIBUTING.md)
- [Security policy](SECURITY.md)
- [Support](SUPPORT.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

## Contributing

QuotaStation uses Tauri 2, Rust, React, TypeScript, Vite, and SQLite. See
[CONTRIBUTING.md](CONTRIBUTING.md) before opening an issue or pull request.

## License

Copyright (C) 2026 Steve Wang.

QuotaStation is licensed under the [GNU Affero General Public License v3.0 only](LICENSE).
