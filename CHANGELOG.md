# Changelog

All notable changes to QuotaStation are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Each release is tagged `vX.Y.Z`
on `main`, with the matching section below as its notes.

## [Unreleased]

### Added

- An optional desktop widget shows each provider's quota behind every window, even after Win+D.

### Changed

- The standard quick panel shows the week's trend, today's models, token types, pace and restarts.
- Accounts signed in only on another computer appear in usage history, not among the quotas.

### Fixed

- Returning to an idle Claude Code session keeps the latest quota on every surface.

## [1.8.0] - 2026-12-30

### Added

- Several Claude accounts are tracked side by side, each with its own quota, history and alerts.
- Claude accounts can be named in Settings and carry their own colour on each page.
- The status line and finished-turn notification are installed separately for each Claude account.
- The status line shows the current Claude account's quota first, then the others'.

## [1.7.0] - 2026-12-28

### Added

- The Claude Code status line can show how much unreleased work a repository carries.
- The Claude Code status line can show estimated output speed and time to first token.
- Sessions show their name and project, and can be searched, filtered and sorted.
- Opening a session shows its usage, conversation, tool calls, output speed and first-token time.

### Changed

- The main window is organised into Overview, Sessions and Settings tabs.

### Fixed

- A status line wider than the terminal continues on the next line.
- Chart tooltips widen to show full model names.
- Claude quota stays available after Windows restarts or QuotaStation is upgraded.
- Upgrading keeps an old session's cost when its log is gone and a model was repriced.

## [1.6.0] - 2026-12-22

### Added

- A moved system clock pauses recording, shown in the quick panel and settled from the dashboard.
- Settings can update pricing every day, so newly released models are priced without a release.

### Changed

- New prices cover Claude Opus 5.6, Sonnet 5.6, Haiku 5.5, Fable 5.2 and GPT-6.2.
- Stored costs are recalculated once from the logs still on disk.

### Fixed

- Haiku 5.5 and GPT-6 requests with long prompts are priced at their long-context rates.
- GPT-5.1, 5.2, 5.3 Codex, 5.6 Terra and 5.6 Luna costs follow the current price list.
- An old session whose log is gone keeps its cost when one of its models was repriced.
- Changing the system clock no longer dates stored readings and refreshes with a wrong time.

## [1.5.2] - 2026-11-29

### Fixed

- Mixed-model sessions stored before 1.4.2 now include the cost of the model left unpriced.
- Stored costs are recalculated when an update changes how the same tokens are priced.
- History no longer reports an error while an active session keeps writing its log.
- Codex history updates again with session logs from newer Codex versions.

## [1.5.1] - 2026-10-20

### Fixed

- An unreadable settings file is copied to `settings.unreadable.json` before the defaults replace it.
- A Claude five-hour window published without a percentage no longer marks Claude quota unreadable.
- Claude quota keeps updating when Claude Code reshapes a status-line field QuotaStation only displays.

### Security

- Each window is granted only the system permissions its interface uses.

## [1.5.0] - 2026-10-05

### Added

- Settings can download the latest pricing catalog to price newly released models.

### Fixed

- The dashboard no longer goes blank when the range changes under the pointer on a chart.

## [1.4.2] - 2026-10-05

### Changed

- A stored cost keeps its original price when a later pricing catalog changes that model.
- Updated the Tauri runtime to 2.12, along with its plugins and the interface icon set.

### Fixed

- Claude Opus 5.5, Sonnet 5.5 and Fable 5.1 sessions now show an estimated API cost.

## [1.4.1] - 2026-09-30

### Changed

- Updated bundled dependencies, including the Tauri dialog, notification and single-instance plugins and the interface icon set.

## [1.4.0] - 2026-09-27

### Added

- Claude quota restarts that happened while QuotaStation was closed are recovered at startup, whenever a terminal Claude Code session was running at the time.
- Settings lists when each other device's shared file was last written, with a Forget device action that stops a computer's abandoned file from counting its usage twice.

### Changed

- Quota readings and per-session cost comparisons are kept indefinitely instead of for 90 days.
- A shared usage file written by a newer QuotaStation is reported as needing an update instead of as unreadable.
- Claude usage refreshes read the session logs once instead of twice, so the dashboard updates sooner during an active Claude Code session.

### Fixed

- A computer whose settings file alone is lost keeps its device ID instead of being counted twice under a new one.
- After an upgrade, unchanged shared files and Codex logs are read again, so restarts an older version passed over no longer stay missing.

## [1.3.0] - 2026-09-23

### Added

- The reset history shows which devices detected each quota restart, merging one restart seen by several computers into a single entry.
- A time zone can be chosen in Settings for every date, hour and time QuotaStation shows, instead of following Windows.
- An optional check compares the computer's clock with internet time, corrects countdowns and reading times, and warns when the clock is more than two minutes off.

### Fixed

- Claude usage above 100% in low-priority mode is shown as reported instead of marking the Claude reading stale.
- Quota restarts from a computer set to a different time zone are shared instead of being refused along with its usage.
- A time zone change keeps the usage of days whose session logs have since been deleted instead of discarding it.

## [1.2.0] - 2026-09-13

### Added

- The Claude Code status line can be laid out in Settings, choosing each segment, its row and order, the quota format, separators and colour, with a live preview.
- The status line offers optional segments, off until switched on, for the session name, lines changed, session time, Git state, the last seven days' usage, quota resets and more.
- The usage history can be read by session as well as by day, listing every Codex and Claude Code session with its cost, tokens, models, duration and lines changed, and a filter for the sessions whose client reported a cost of its own to compare against.
- The quick panel offers a compact density in Settings, fitting every provider into one 180px column with a line per quota window, a pace marker on each, a seven-day token trend, the last quota restart and today's model mix.

### Changed

- The activity log records a line whose content has not changed as a repeat count rather than writing it again, which roughly halves the file.
- A hidden window no longer reads usage data or diagnostics, so the dashboard costs nothing while it is dismissed and catches up when it is shown again.

## [1.1.0] - 2026-09-02

### Added

- Settings can switch a provider's quota off, which stops QuotaStation reading and showing it while its usage history carries on.

### Changed

- The activity log now records what the application did rather than only what failed, including window, settings, and renderer events, and keeps a longer history of it before rolling over.
- A provider whose sign-in has expired is reported as signed out rather than as a failed read, and is checked hourly instead of on its usual interval.

### Fixed

- A window opened while QuotaStation was still starting now picks up its settings and theme by itself instead of waiting to be reopened.

## [1.0.0] - 2026-08-30

### Added

- A `--demo` option fills the application with fictional data for screenshots and demonstrations.
- The About section can open the local data folder and the latest release page.

### Changed

- Uninstalling removes QuotaStation's Claude Code integrations while keeping local history and settings unless their deletion is selected.
- Reinstalling after an uninstall switches the startup entry and Claude Code integrations back on if they were on before.

## [0.6.0] - 2026-08-29

### Added

- Reset history now synchronizes through the shared usage folder.
- Diagnostics can be exported as a JSON file that leaves out private data.
- An About section in Settings shows the version, copyright, license, warranty notice, and source location.

### Changed

- Quota readings are kept for 90 days instead of 14, so the quota chart reaches further back at full detail.

### Fixed

- Concurrent Claude Code sessions no longer overwrite each other's notification titles.
- Explorer selects the application log instead of opening the wrong folder when the path contains a space.
- Failed settings reads and reset-note saves are shown instead of failing silently.
- Invalid shared usage totals and reset events are rejected before they reach local storage.
- Multiple quota restarts in the same chart bucket are all shown in its tooltip.
- Quota reset history stays visible and reports the storage error when a reload fails.
- Successful diagnostics reads no longer clear unrelated refresh or event errors.
- The usage charts no longer dim and settle every time a background refresh runs behind them.
- The release build no longer exits when an enabled taskbar status widget is repositioned.

## [0.5.0] - 2026-08-28

### Added

- An All range that runs from the earliest recorded usage through today.
- The reset history says how many tokens were spent inside each window that reset.
- Usage from multiple machines can be combined, inspected by device, and filtered across the history dashboard.
- The shared usage folder can be chosen with the native Windows folder picker, or typed as a path that QuotaStation offers to create.
- A "Last 24 hours" range that covers the previous 24 hours rather than the current calendar day.
- Codex reports when the first of its earned resets expires.
- The settings page lists every quota-window restart ever recorded.

### Changed

- Earned reset details now use two compact rows so the countdown and exact expiry remain readable.
- Settings now opens as a full page from the button beside Refresh.
- The provider panels show the last restart of each window instead of the whole history.
- An early-restart note can be acknowledged, and comes back at the next restart.

### Fixed

- The quick panel no longer hides the expiry details of an earned reset.
- Conflict copies left in the shared usage folder by a sync tool no longer report the folder as failing.
- A Codex window that moves between the primary and secondary slot no longer hides the restart that came with it.

## [0.4.0] - 2026-08-23

### Added

- Ranges of up to three days are charted hour by hour instead of one column per day.
- The status line marks uncommitted files and how far the branch stands from its remote.
- A finished-turn notification names the Claude Code session as well as the project.
- A light theme, with a setting to follow Windows or pin dark or light.
- Clicking a finished-turn notification brings its terminal window back to the front.

### Changed

- The usage history opens on All rather than on the first provider.

### Fixed

- The window title bar and the scrollbars are drawn dark instead of light.
- Opening and closing the reset history quickly no longer selects the heading text.
- Sessions that finish at the same moment each raise their own notification.
- A quota window reset is no longer missed when the provider reports that window without a percentage.
- Hourly charts fall back to complete daily data until every provider has current hourly history.
- Claude history refreshes no longer parse the same session files twice for daily and hourly summaries.
- The status line counts every untracked file, resolves relative worktree pointers, and times out a slow Git status read.
- Notification clicks validate the original terminal process before bringing its window forward.

## [0.3.0] - 2026-08-21

### Added

- The dashboard charts daily tokens, cost, model mix and quota history across the selected range.
- An All tab beside the providers shows the usage history of every provider counted together.
- Every headline figure says how it moved against the period of the same length before it.
- Selecting a day in a chart or the daily table opens that day's model mix and token breakdown.
- Quota restarts are marked on the quota history chart.
- A start with Windows at logon now opens no window; a launch you perform still opens the dashboard.
- A status line setting for the project, branch, context, cache and cost detail.
- A setting for which display's taskbar carries the quota status.
- Desktop notifications for a quota window running low, a provider that cannot be read, and a quota reset.
- Diagnostics show the source commit beside the application version.

### Changed

- The application now uses a dial-and-platform icon with crisp size-specific Windows artwork.
- The status line's other-providers setting now controls the other providers and nothing else.

### Fixed

- Claude's quota survives a restart of the Claude Code CLI instead of going unavailable until the next turn.
- Provider data stays visually stable until a refresh has completed.
- The reset history's verdict column no longer wraps onto a second line.
- The application survives an Explorer restart and puts the taskbar status back by itself.
- The taskbar status no longer draws over the taskbar's application buttons.
- Claude Code's quota window restarts are now recorded and shown in the reset history.

## [0.2.0] - 2026-08-16

### Added

- Claude Code's status line now shows every provider's quota, not only Claude's own.
- Settings for the status line: how much it reports, and how providers are named in it.
- The status line names the tokens in the context window beside the share used.
- A desktop notification when Claude Code finishes a turn, offered in settings.
- The status line reports cache hits, effort, thinking, fast mode and the open pull request.
- Quota windows in the status line mark whether they are being spent faster than they elapse.
- Diagnostics name the running version and which build it is.
- Clicking the taskbar status opens the quick panel beside it.

### Changed

- Every quota percentage is now the share used, not the share remaining.
- The quick panel sizes itself to its contents and grows upwards from the tray.
- Clock times are written on a 24-hour clock everywhere.
- Settings and diagnostics are one taller scrolling page instead of two tabs.
- Each quota window's source and observation time moved to the diagnostics section.
- Installing the Claude Code status line now uses a short confirmation dialog.
- The status bar keeps only the settings button; each provider panel already states its own status.
- Start with Windows, the taskbar status and the desktop shortcut moved into settings.

### Removed

- Status text, provider names and a model count that each appeared twice in the same view.

### Fixed

- Each quota window is colored by its own reading rather than the provider's most urgent one.
- Claude Code's status line omits stale cross-provider quota instead of presenting it as current.
- The status line's one-row form never shows another provider's quota where Claude's own would be read.
- Removing the Claude completion hook preserves other handlers in the same Stop group.
- Failed or overlapping settings changes no longer corrupt, undo, or misreport the application's preferences.
- The taskbar status click target no longer intercepts drags or clicks meant for a covering window.
- The settings button no longer sits inside an empty bordered strip.
- The settings dialog is tall enough for its own contents.
- The quick panel no longer opens inside a larger window that read as a second panel behind it.

## [0.1.0] - 2026-08-15

First release. QuotaStation reads the quota and usage data that the AI provider clients
already keep on this machine, and shows it without a credential, a network request, or
anything leaving the computer.

### Added

- **Codex quota windows.** The primary and secondary limits, their percentages, and their
  restart times, read through a short-lived local `app-server` process on startup and
  every five minutes.
- **Claude quota windows.** The five-hour and seven-day windows, read from Claude Code's
  session logs and — after an explicit opt-in that registers QuotaStation as Claude Code's
  status line — with the allowances Claude Code reports nowhere else. The sign-in token is
  never read; only the plan name recorded beside it.
- **Usage history.** Daily token and API-equivalent cost totals per provider, with today,
  3-, 7- and 30-day presets and a custom range, broken down by model and by input, output,
  cached input and reasoning tokens. Costs are priced from a catalog pinned at build time.
- **Quota reset history.** Codex can restart a window before or at its published expiry. Those
  restarts are recognized, classified as
  scheduled or unplanned, and kept after the samples behind them have aged out.
- **Tray, taskbar, and dashboard.** A tray icon with a quick panel, an optional widget in the
  Windows taskbar, and a full dashboard all show the same quota and usage data.
- **Source and freshness details.** Every quota window records where it came from and when it
  was read. Old data is marked stale, an unavailable reading is shown as unknown rather than
  zero, and a failed read explains what happened.
- **Diagnostics.** Diagnostics show the status of each data source, session-file watching,
  data cleanup, and the parser and pricing versions, with a size-limited local activity log.
- **Local storage.** A SQLite database in the application data directory stores quota samples
  and daily usage totals. Data cleanup runs at startup and every 24 hours, and daily totals
  follow the Windows time zone.

### Security

- Provider credentials, prompts, session content, and filesystem paths are redacted before
  any failure reaches the renderer, the database, or the activity log.
- All file, process, provider protocol, and database access stays in the Rust core. The
  interface receives only the processed data it needs through Tauri commands.
- Provider integrations are read-only, and the application makes no outbound network
  requests of its own.

[Unreleased]: https://github.com/SteveWang92/QuotaStation/compare/v1.8.0...HEAD
[1.8.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.7.0...v1.8.0
[1.7.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.5.2...v1.6.0
[1.5.2]: https://github.com/SteveWang92/QuotaStation/compare/v1.5.1...v1.5.2
[1.5.1]: https://github.com/SteveWang92/QuotaStation/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.4.2...v1.5.0
[1.4.2]: https://github.com/SteveWang92/QuotaStation/compare/v1.4.1...v1.4.2
[1.4.1]: https://github.com/SteveWang92/QuotaStation/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/SteveWang92/QuotaStation/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/SteveWang92/QuotaStation/compare/v0.6.0...v1.0.0
[0.6.0]: https://github.com/SteveWang92/QuotaStation/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/SteveWang92/QuotaStation/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/SteveWang92/QuotaStation/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/SteveWang92/QuotaStation/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/SteveWang92/QuotaStation/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/SteveWang92/QuotaStation/releases/tag/v0.1.0
