# Architecture

QuotaStation is a local Windows application. A Rust core reads provider data, stores history
in SQLite, and sends ready-to-display results to a React interface. The interface never reads
provider files, starts provider processes, handles credentials, or queries the database.

## Technology

- **Desktop framework:** Tauri 2
- **Core:** Rust
- **Interface:** React, TypeScript, and Vite
- **Database:** SQLite with versioned SQLx migrations
- **Installer:** per-user x64 NSIS package

## Data flow

```text
Installed clients and local session files
                 │
                 ▼
        Provider-specific readers
                 │
                 ▼
          Shared Rust data model
                 │
          ┌──────┴──────┐
          ▼             ▼
       SQLite      Tauri commands
                        │
                        ▼
     Dashboard, quick panel, taskbar widget,
     desktop widget, and Claude Code status line
```

Every interface receives the same quota and usage data from the Rust core. This keeps
provider rules, freshness checks, status thresholds, and error handling out of React.

## Provider data

### Codex

QuotaStation starts the installed `codex app-server` as a short-lived child process and
communicates with it over JSONL on standard input and output. It uses the read-only
`account/read` and `account/rateLimits/read` operations. It does not start a login, change
Codex settings, sign the user out, or consume reset credits.

Codex usage history comes from local rollout files. The parser reads token counts, model
names, service tiers, and rate-limit snapshots without retaining conversation content.

QuotaStation does not call OpenAI directly. The installed Codex
client remains responsible for its own authentication and any provider communication needed
to answer the local request.

### Claude Code

Claude Code sends current five-hour and seven-day quota data to a configured status-line
command. QuotaStation can register its own executable as that command after the user confirms
the change in Settings. It reads the JSON supplied by Claude Code, saves the two quota windows,
prints the configured status line, and exits. Claude Code runs it whether or not QuotaStation
is open, so it also keeps a short record of the windows it was handed — the first and last
reading of each window's run, for 35 days — which is what recovers restarts that happened
while QuotaStation was closed.

Several sessions share one saved reading, and an idle session that is drawn again repeats the
quota it was last told. Input that is behind the saved reading — less used in the same window,
or an earlier window — therefore replaces it only when the session's log shows a reply since.

The command reads the end of the session's log for that, and for the timestamps output speed
and time to first token are estimated from when the line shows them.

The status-line setting belongs to Claude Code, so QuotaStation changes it only after explicit
confirmation. It will not replace a status line owned by another command, and removing the
integration deletes only the entry QuotaStation added.

Quota data is available only when Claude Code includes it in the status-line input. This
normally happens in terminal sessions after the first provider response. Claude Code Desktop
does not run the configured terminal status line, so desktop-only sessions contribute usage
history but not live quota.

Claude usage history comes from local session files. Those files can reconstruct the timing
of a five-hour session window but do not contain its allowance, so a log-only reading has no
percentage and cannot supply the seven-day window.

Claude Code keeps one sign-in's credentials, settings and logs in one configuration directory,
so a Claude account is that directory. `~/.claude` is the default account, with the provider key
`claude`; every `~/.claude-<name>` that holds Claude Code's own `.claude.json` is another, with
the key `claude:<name>`. Each account is a provider of its own through storage, sync, quota,
alerts and sessions, and a client's refresh interval and status-line layout are shared by its
accounts. The status-line command and the Stop hook learn which account ran them from the
`CLAUDE_CONFIG_DIR` they inherit, and each account's readings are kept in a file of its own.

QuotaStation does not call Anthropic directly or read Claude Code's sign-in token. It reads
only the plan name stored beside the token.

## Usage and cost calculation

The Codex and Claude parsers reuse the MIT-licensed Rust implementation from `ccusage`, pinned
to a reviewed revision. Token categories remain separate so the interface can show input,
cached input, output, and reasoning tokens instead of one unexplained total.

Estimated API costs use the LiteLLM pricing data embedded at build time by `ccusage`, or a
newer catalog downloaded from Settings. They are comparisons, not provider bills. The application displays the pricing revision so a result can
be traced to the catalog used to calculate it.

A price, once stored, is settled. Every history refresh parses the logs again, but a day,
hour or session model whose tokens are unchanged keeps the cost it was first priced at, so a
catalog that later reprices a model leaves history alone and one that adds a model fills in
only the rows that had no price. Each session therefore stores what each of its models cost
and the tokens that cost was for. A row whose tokens change — a session still running, or a
day rebuilt by a time-zone change — is priced again in full at the current catalog.

A price is settled against the catalog, not against the parsers. Every row records the cost
revision it was priced under, a number raised only when a change to the vendored parsers
changes the cost of the same tokens, and a row priced under an earlier one is priced again in full
at the current catalog. A parser update that leaves costs alone keeps every settled price.

A session row stored before it recorded its models, while its tokens are unchanged, is priced
in full when some of its models priced now add up to its stored total: those cost what they
did, and the rest are the ones that catalog could not price. When none do, a model has been
repriced since and the row keeps its total for good. When the session's log is gone before
either, the same test is made once against this machine's day rows: a model whose tokens are
the whole of its day row on a day the session spans takes that row's settled cost, which
gives what its other models cost too. The session is split only when some of those others add
up to its total, so a repriced total is not taken for one that missed a model. Each row states which of these its model costs are —
a real split, a total still scaled across its models, or a total kept — in `split_kind`.

Every session the parsers read is stored on its own as well as in the day it belongs to:
its cost from the catalog, its tokens, its models, and the span from its first entry to its
last. Recent Claude Code sessions also carry the client's own cost accounting in their logs,
and that figure is stored beside the computed one, so the pricing catalog can be checked
against the vendor's own numbers instead of being taken on trust. Neither figure is a bill,
and only some sessions can be compared at all: Claude Code began recording its figure
partway through its life and Codex records none, so a session without one carries the
catalog's estimate alone. A session whose entries already carry a cost of their own is
marked as no longer independently priced, because the parser then reports the client's
number back rather than a second opinion. The client's record also says how much of the
session was spent waiting on the provider and how much code it changed, which the Sessions
tab shows beside the costs.

A session's conversation is a separate read. `session_log.rs` finds the client's log by
session id when a session is opened, each provider's `conversation.rs` turns its records into
one shared shape, and the page of turns asked for goes to the window. Nothing on that path
writes to the database, the activity log, or the shared folder.

See [Third-party notices](../THIRD_PARTY_NOTICES.md) for revisions, licenses, and local changes.

## Shared application model

The Rust core converts each provider's data into common types for providers, quota windows,
usage totals, models, costs, and errors. It also decides whether a reading is healthy, running
low, nearly gone, stale, or unavailable.

React decides how those states look in the active theme. Keeping colors out of the Rust data
allows the same reading to appear correctly in a light dashboard and a dark taskbar at the
same time. The core still chooses the effective theme because the taskbar widget must follow
the Windows taskbar rather than the application's own preference.

## Local database

SQLite stores processed usage totals, quota readings, reset history, refresh results, and the
source information needed by diagnostics. It never stores credentials, prompts, source code,
raw session records, or complete provider paths. A session's row carries the client's own
session id, which is what lets a growing session correct it, and the client's title and the
last name of the session's folder, which are what a reader knows it by. All three stay in the
local database and are not part of the shared-folder export.

| Data | Retention |
| --- | --- |
| Five-minute quota readings | Indefinitely |
| Daily quota summaries | Indefinitely |
| Hourly usage totals | 14 days |
| Daily usage totals | Indefinitely |
| Confirmed quota reset events | Indefinitely |
| Per-session summaries | Indefinitely |
| Successful refresh records | 30 days |
| Failed refresh records | 180 days |

Everything that records usage or quota is kept for good. It is the only copy once the
providers' logs are gone, and together it grows by tens of megabytes a year. Two things are
dropped on purpose: hourly usage past the fourteen days the parser fills, because a zone change
rebuilds it from the logs and an hour older than them could not be rebuilt, and refresh
records, which only Diagnostics reads.

Ranges of up to three days use hourly rows. Longer ranges use daily rows. Both are produced by
the same parse of the same local records, so changing the selected range does not re-read the
provider files.

Instants are stored in UTC. Only the hour and day a piece of usage is filed under, and every
time a surface shows, depend on a time zone, and both follow the application zone: the one
chosen in **Settings → General**, or the Windows zone when none is chosen. The core computes
every bucket key and day boundary itself rather than asking SQLite, whose local time can only
mean the Windows zone. When the zone changes, the next complete parse rebuilds the affected
provider's hourly rows and every daily row the session logs still reach, in one transaction,
and rows imported from other devices are read again, so hours from two zones are never mixed.
A day older than the logs — Claude Code deletes old transcripts — cannot be rebuilt and keeps
the date it was filed under rather than being discarded. It also keeps the cost it was priced
at; its per-model token counts are still there if it ever has to be priced again.

The zone setting corrects how times are displayed and bucketed, not the clock itself. If the
computer's clock is wrong in UTC, the timestamps Codex and Claude Code write into their logs
are wrong at the source, and no display zone can repair them.

Quota readings are summarized by the highest percentage observed during each day. This
preserves a window that filled and reset before the last reading of the day.

Retention runs at startup and once every 24 hours while the application remains open. It does
not run during a provider refresh and does not automatically compact the database with
`VACUUM`.

## Quota reset history

A reset is recorded when consecutive server-supplied readings show that usage dropped, the
expiry moved forward, and the new window began between those readings. A reset more than two
hours before the previous expiry is shown as a possible early reset rather than as a
provider-confirmed fact.

Only a source that supplies both a percentage and an expiry can prove a reset. This includes
Codex app-server readings and Claude Code status-line readings. A window inferred only from
session timestamps cannot create a reset event.

Codex also writes rate-limit snapshots to its rollout logs, and the Claude status-line bridge
keeps its record of the windows it was handed. QuotaStation replays both at startup to recover
resets that happened while it was closed, without retaining conversation content. Claude
restarts are recovered only across stretches when a terminal Claude Code session was
rendering its status line. A recovered restart that another computer already shared joins that
restart as this computer's own detection rather than becoming a second one.

Each reset event keeps an estimated token total for the window that ended. Hourly usage is
credited to the window active at the start of that hour, so the estimate can be imprecise at
the two boundary hours. The interface marks it with a tilde for that reason.

## Multi-machine usage

Each computer can export its own hourly and daily totals to a shared folder and import totals
written by the others. The files contain no prompts, paths, sessions, credentials, or account
details. See [Multi-machine usage](multi-machine.md) for the file contents and setup.

## Runtime responsibilities

- The Rust core manages the single running instance, system tray, child processes, file
  watching, scheduled refreshes, storage, and diagnostics.
- Codex quota refreshes at startup and every five minutes through a short-lived app-server
  process.
- Claude quota refreshes when Claude Code supplies a status-line reading or its session files
  change.
- Session-file watchers are reconciled every minute, and history is read again every fifteen
  minutes, so a missed Windows notification does not leave history stale indefinitely.
- Each provider data source fails independently. A failed source keeps its last successful
  result visible but marks it stale.
- A provider that reports an expired sign-in is shown as signed out rather than failed, and
  its quota is read once an hour until someone signs in with that client again.
- A provider's quota can be switched off in Settings. Nothing then starts its client to
  read a percentage and no surface draws one. Its usage history is unaffected: the session
  files are parsed and watched as before, and the provider keeps its place in the charts.
- A normal launch opens the dashboard. `--background` starts in the tray, which is how the
  Windows logon entry runs it.
- A second launch hands control to the existing process instead of opening another database
  connection.
- The taskbar widget reserves complete provider slots. If the selected taskbar is too narrow,
  the widget floats beside it instead of clipping a provider.
- The desktop widget is a top-level window kept at the bottom of the window order. Show Desktop
  raises Explorer's desktop window above it, so a hidden marker window stays at the bottom: while
  the desktop is above the marker, the widget is made topmost, below every other topmost window.
  The order is checked when the foreground window changes and four times a second, because
  Windows announces no change when the desktop already had the foreground. The webview, the
  marker and the checks exist only while the widget is on.

## Security and privacy

- Provider access is read-only.
- Credentials stay in the provider client or operating-system credential store.
- Prompts, source code, raw sessions, account details, and complete paths are not collected.
  The Sessions tab shows a session's conversation from the client's own log while it is open
  and keeps none of it.
- A session's identifier, title and folder name are stored in the local database only, and
  are never logged, exported or shared.
- Diagnostic export is an explicit user action and omits account and machine identifiers.
- The activity log records what the application did — reads, publications, queries, window
  and settings changes, renderer failures — but no session content, credential, or provider
  path. It is bounded by size alone: 16 MB, then one roll.
- The pricing catalog is embedded at build time, so a clean build does not download it.
  **Update pricing** in Settings downloads a newer one from GitHub when pressed, or daily
  once **Update pricing every day** is switched on; the request carries no user data.
- The only requests QuotaStation sends on its own are that daily update and the clock check
  below. Both are opt-in and carry no user data.

## Clock check

A wrong computer clock breaks what a time zone cannot fix: countdowns run against it, and a
reading dated by it no longer lines up with the reset times the server publishes. Providers
publish no server time, so the clock can be checked against internet time instead. The check
is off unless it is switched on in **Settings → General**. When on, the core sends one SNTP
request to `time.windows.com` at startup, every two hours, and whenever the system clock moves
— a 48-byte packet carrying nothing but the
computer's current time — and applies the measured offset wherever a reading is dated or
compared with server time, and to the interface's countdowns. A failed check keeps the
previous offset and is reported in Diagnostics; switching the check off forgets the offset,
except during a hold, below, which then waits for the clock or the user. Timestamps the clients wrote into
their own logs are left as written, because the offset when they were written is unknown.
Stored readings and restarts do not record whether an offset applied when they were dated, so
they are never re-dated afterwards.

The core's time is a reference carried forward by Windows' tick count, which counts sleep and
hibernation and cannot be set, so changing the system clock moves nothing by itself. The
reference is internet time after a successful check, and the system clock otherwise. Every
thirty seconds the two clocks are compared, and a system clock more than two minutes out of
step with the tick count has moved:

- Against internet time, the checked time stands and a new check runs at once.
- Against the system clock alone, which of the two times is right is unknown, so nothing
  timestamped is recorded — no read, refresh record, restart, shared-file exchange or
  retention pass — and the dashboard and quick panel say so. The hold ends when a check
  succeeds, which is retried every thirty seconds while it lasts, the system clock comes back
  in step, or the user accepts the new time; the reads it skipped then run. With the check
  off, Windows stepping a wrong clock right is indistinguishable from a user's change and
  holds too, which is why the panel says so rather than going quietly stale.
- The status-line bridge is a separate process, and dates each reading by the system clock
  and the tick count both. A reading whose two ages agree is moved onto the core's time by
  that age. The tick count starts again with Windows, so a reading whose tick count is above
  the current one, or that is older than Windows has been running, was made before a restart
  and is moved by its age on the system clock alone, as is a version 1 reading, which has no
  tick count. Any other reading whose ages differ straddles a clock move and is set aside
  until the bridge writes the next. A clock set forward by more than Windows had been running
  when the reading was made looks the same as a restart, and only makes the reading look older.

Each move and its settlement is stored in `clock_events` with the trusted time and how far the
system clock sat from it, so a stretch of uncertain time can be found later.

## Changing stored or shared data

A record that outlives its source can never be corrected by re-reading that source, and a
shared file is read by builds older and newer than the one that wrote it. A change to what is
stored or shared therefore answers these before it lands:

- **Instants are UTC.** A local day or hour is derived from an instant when it is read. A table
  that has to store a local key records the zone it was keyed in, as `aggregation_timezone`
  does for usage, so a zone change can find what it has to rebuild.
- **What cannot be rebuilt is named.** A row that survives its source log records what produced
  it — parser revision, cost revision, pricing catalog, zone — or the fact that it can never be recomputed
  is written here, so a later fix knows which rows it cannot reach.
- **Shared records carry their origin.** Every record a device exports says which device
  produced it. A reader never infers origin from whose file a record arrived in, and a record
  of unknown origin is not exported.
- **The shared format has a version.** `FORMAT_VERSION` in `sync.rs` moves whenever a field
  is added whose absence an older file cannot be told apart from, or whose meaning changes. A
  reader accepts every version up to its own and reports a newer one as needing an update.
- **Mixed versions are expected.** Two computers can run different builds while both are on,
  and either can upgrade first; each change is checked for what an older reader makes of the
  new file and what the new reader makes of an old one.
- **Migrations are forward-only.** An older build refuses a database a newer one has
  migrated, so a migration that removes or rewrites data is one there is no stepping back
  from.

## Reused code

Existing open-source provider and log readers are reviewed before new parser code is written.
Reused code must have a pinned revision, a compatible license, and a record of its security
behavior and local changes in [Third-party notices](../THIRD_PARTY_NOTICES.md). Code that reads
browser cookies, uploads raw data, collects telemetry, or changes provider accounts is not
included.
