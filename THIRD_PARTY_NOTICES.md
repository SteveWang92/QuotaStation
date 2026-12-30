# Third-party notices

QuotaStation includes source code and data from the projects below.

## ccusage

- Repository: <https://github.com/ccusage/ccusage>
- Revision: `033c1f7631f603fc939fdc85163e8203f0084f83`
- Included components: `ccusage-adapter-claude`, `ccusage-adapter-codex`,
  `ccusage-adapter-common`, `ccusage-core`, `ccusage-cli`, and `ccusage-terminal`
- License: MIT
- Copyright: Copyright (c) 2025 ryoppippi
- Local use: Codex and Claude Code session discovery, parsing, replay/fork deduplication,
  aggregation, service-tier interpretation, and cost calculation
- Local modifications: the Codex adapter exposes read-only helpers for locating usage
  directories and checking whether they contain session records. The Claude adapter exposes
  its directory discovery and its list of session files, and reads the config directories it
  is given in place of the discovered ones, one Claude account at a time. It also groups its daily
  results by local hour, and returns the same deduplicated entries with their session id,
  timestamp, and whether each carried its own cost, allowing one parse to produce hourly and
  daily history and per-session totals. `flake.lock` pins the LiteLLM revision a later
  ccusage revision pins, so the pricing catalog can move without moving the parsers. The
  core reads LiteLLM's 100K and 272K tiers and selects them by the whole prompt, cached
  tokens included, prices GPT and Claude models from the catalog before its built-in
  table, and takes its fast-mode multipliers from upstream revision
  `1d5e8a8c5b27160a1cbe1e4e4e16aa8524424411`, or from the catalog's priority price for a
  model that has none there

The vendored subset omits upstream tests and `insta` snapshot fixtures because they are not
part of QuotaStation's dependency build. They remain available from the pinned upstream
revision.

The complete upstream MIT license is preserved at `vendor/ccusage/LICENSE`.

QuotaStation reuses ccusage's build-time pricing integration, and supplies the catalog from
the vendored snapshot described below instead of ccusage's optional downloader. The pinned
source revision is shown in Diagnostics. Updating the reviewed ccusage revision also updates
the pricing revision without maintaining model prices by hand.

QuotaStation does not include ccusage telemetry, credential handling, or upload behavior.

## LiteLLM model prices

- Repository: <https://github.com/BerriAI/litellm>
- Revision: `bee2dada4bbac5445c97326fde59ccd050053507`, the revision pinned by
  `vendor/ccusage/flake.lock`
- Included component: `model_prices_and_context_window.json`
- License: MIT
- Copyright: Copyright (c) 2023 Berri AI
- Local use: the API-equivalent cost estimate, embedded at build time by ccusage's build
  script through `CCUSAGE_PRICING_JSON_PATH`, or downloaded unmodified from the same
  repository when the user asks for a newer catalog in Settings
- Local modifications: entries are restricted to the model identifiers ccusage's build script
  already embeds, so the catalog compiled into the application is unchanged; every retained
  entry keeps its upstream values verbatim

Vendoring the snapshot keeps a clean build reproducible and off the network. The upstream
license is preserved at `vendor/litellm/LICENSE`; the catalog sits outside the `enterprise/`
directory that license carves out, so the MIT terms apply to it.

## Claude Code Usage Monitor

- Repository: <https://github.com/CodeZeno/Claude-Code-Usage-Monitor>
- Revision: `7b108da813550fc9500a3d8843ed207ab55b07df`
- Included component: minimal Windows taskbar parent/style/position interop adapted into
  QuotaStation's isolated taskbar adapter
- License: MIT
- Copyright: Copyright (c) 2025 Craig Constable
- Local use: locating the Windows taskbar and notification area, converting the Tauri status
  window into a non-activating taskbar child, and positioning it beside the notification area
- Local modifications: provider, credential, polling, rendering, settings, update,
  localization, and tray code are excluded. QuotaStation uses only the Windows taskbar
  integration with its existing Tauri and React interface

The upstream MIT license text is reproduced below:

> MIT License
>
> Copyright (c) 2025 Craig Constable
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.
