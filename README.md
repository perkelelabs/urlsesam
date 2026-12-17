<p align="center">
  <img src="data/io.github.perkelelabs.UrlSesam.svg" width="96" height="96" alt="URLSesam icon">
</p>

<h1 align="center">URLSesam</h1>

<p align="center">
  <strong>Open Sesame for every link you click.</strong><br>
  Fast Linux URL router with modern Firefox Profile Groups support and a native GTK4/Libadwaita GUI.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/GTK4-Libadwaita-3584e4?style=flat-square&logo=gnome" alt="GTK4 + Libadwaita">
  <img src="https://img.shields.io/badge/Wayland-Flatpak_Portal_Ready-38bdf8?style=flat-square" alt="Wayland & Flatpak Ready">
  <img src="https://img.shields.io/badge/License-MIT-34d399?style=flat-square" alt="MIT License">
</p>

---

## Why URLSesam?

Click a link in Slack, Telegram, email, or a terminal on Linux, and it opens in whichever browser window happened to be active last. Work repos open in your personal profile, staging dashboards lose their cookies, and YouTube links open in a browser instead of `mpv`.

**URLSesam** sits cleanly as your system default web browser (`x-scheme-handler/http`, `x-scheme-handler/https`), inspects every clicked URL, optionally unwraps redirects and strips tracking parameters, matches your ordered **if-this-then-that** rules, and hands off directly via `exec` to the exact Firefox profile, Chromium profile, browser, or external command.

<p align="center">
  <img src="docs/assets/urlsesam-rules.png" width="49%" alt="URLSesam Rules GUI">
  <img src="docs/assets/urlsesam-picker.png" width="38%" alt="URLSesam Quick Picker">
</p>

## Highlights

- **Modern Firefox Profile Groups + legacy `profiles.ini`:** Reads both Firefox's `Profile Groups/*.sqlite` database (Firefox 138+) and classic `profiles.ini` across native Firefox, Firefox Nightly, Firefox Flatpak, LibreWolf, and Zen Browser, complete with profile names and theme color badges.
- **Chromium & `.desktop` browser discovery:** Auto-discovers Google Chrome, Chromium, Brave, Vivaldi, and Microsoft Edge profiles via `Local State`, plus all installed `.desktop` browsers (strictly excluding URLSesam itself to prevent loops).
- **Works everywhere on GNOME / Wayland:** Works identically from native apps, terminals, and sandboxed Flatpak apps (Slack, Telegram, Discord/Vesktop, Karere) through `xdg-desktop-portal`, preserving `XDG_ACTIVATION_TOKEN` and minting a fresh fallback token via an optional GNOME Shell helper extension (`urlsesam@perkelelabs.com`) when the caller omits one so the target browser window focuses cleanly.
- **Zero-GTK fast path (`< 5 ms`):** `urlsesam` is a tiny standalone Rust binary (`urlsesam-core` only) that evaluates rules and `exec`s the target directly without loading GTK unless the GUI or Quick Picker is requested.
- **URL cleaning before matching:** Unwraps redirect wrappers (`google.com/url`, `slack-redir.net`, `l.facebook.com`, `youtube.com/redirect`, Outlook SafeLinks) and optionally strips tracking parameters (`utm_*`, `fbclid`, `gclid`, `gbraid`, `wbraid`, `mc_cid`, `mc_eid`, `igshid`).
- **Native GTK4/Libadwaita GUI (`urlsesam-app`):**
  - **Rules:** Set a default target, reorder/toggle/edit rules with an **if-this-then-that** editor, and test any URL live.
  - **Recent:** Inspect the last 100 routed links and turn any host into a rule in one click.
  - **Quick Picker (`urlsesam pick <url>`):** Keyboard-first chooser with `1`-`9` hotkeys and an *"Always open `<host>` with this choice"* toggle.
- **Loop guard:** Tracks `URLSESAM_DEPTH` in the environment so a misconfigured target can never recurse back into URLSesam.

## How It Works

```
  Slack / Telegram / Terminal / App
                 |
                 v  (xdg-open / xdg-desktop-portal)
        urlsesam <url>  (<5 ms, no GTK)
                 |
                 +--> unwrap redirects & strip tracking
                 +--> match first enabled rule (top to bottom)
                 |
        +--------+--------+------------------+
        |                 |                  |
        v                 v                  v
  Firefox Profile   Chromium / Browser   Quick Picker / Custom Cmd
  (--profile ...)   (--profile-dir=...)  (urlsesam-app --pick / mpv)
```

## Rule Matching

Rules are evaluated top to bottom; the first enabled rule whose conditions all match wins. Within each list field, items are ORed; across fields, conditions are ANDed.

| Condition | Example | Matches |
| --- | --- | --- |
| Exact host | `github.com` | `github.com` only (case-insensitive) |
| Apex + subdomains | `.acme.com` | `acme.com`, `app.acme.com`, `a.b.acme.com` |
| Host glob | `*.acme.com`, `*staging*` | Wildcard `*` and `?` host patterns |
| Path prefix / glob | `/acme-`, `/admin/*` | URL path starts with prefix or matches glob |
| Query contains | `v=`, `org=acme` | Substring match on raw or decoded query string |
| URL regex | `^https://.*\/pull\/\d+` | Full Rust `regex` match on cleaned URL |

## Quick Start

### Podman Build & Install (Recommended)

Requires `podman` on Fedora / Linux (compiles and tests inside `localhost/urlsesam-builder:f45` using named Podman cache volumes so no build dependencies are installed on the host):

```bash
git clone https://github.com/perkelelabs/urlsesam.git
cd urlsesam
./install.sh --set-default
```

By default on GNOME, `./install.sh` also installs the lightweight `urlsesam@perkelelabs.com` GNOME Shell activation helper extension (`--no-gnome-extension` skips it) so links clicked in apps that omit `XDG_ACTIVATION_TOKEN` still raise the target browser window on Wayland.

### Local Cargo Build

Requires Rust and GTK4 / Libadwaita development headers (`gtk4-devel`, `libadwaita-devel`):

```bash
cargo test --workspace
cargo build --workspace --release
```

Install `target/release/urlsesam` and `target/release/urlsesam-app` into `~/.local/bin/`, and copy `data/io.github.perkelelabs.UrlSesam.desktop` and `data/io.github.perkelelabs.UrlSesam.svg` into `~/.local/share/`.

## CLI Reference

```bash
urlsesam                     # Open settings and rules GUI
urlsesam <url>               # Route and open a URL
urlsesam open <url>          # Route and open a URL
urlsesam test <url>          # Dry-run rule matching and print exact command
urlsesam pick <url>          # Open Quick Picker for a URL
urlsesam list-targets        # List discovered profiles, browsers, custom commands
urlsesam status              # Show active default browser and config summary
urlsesam set-default         # Register URLSesam as system default browser
urlsesam unset-default [id]  # Restore another browser (e.g. org.mozilla.firefox.desktop)
```

## Configuration

Stored atomically at `~/.config/urlsesam/config.toml` (or `$XDG_CONFIG_HOME/urlsesam/config.toml`):

```toml
version = 1

[url_processing]
unwrap_redirects = true
strip_tracking = false
record_history = true

[default_target]
kind = "firefox_profile"
profile = "Personal"
installation = "firefox"
new_window = false

[[custom_targets]]
id = "mpv"
label = "Open in MPV"
program = "mpv"
args = ["--no-terminal", "{url}"]

[[rules]]
id = "acme-gh"
name = "Acme GitHub"
enabled = true
hosts = ["github.com"]
path_prefixes = ["/acme-"]
query_contains = []
url_regex = ""

[rules.target]
kind = "firefox_profile"
profile = "Work"
installation = "firefox"
new_window = false
```

## License

MIT - Built by [Perkele Labs](https://github.com/perkelelabs).
