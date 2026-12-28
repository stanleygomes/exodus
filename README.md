# Exodus

**Your Rex sessions, set free on the Linux desktop.**

A native Linux desktop client for Rex: machines,
sessions and tabs in a sidebar, one GPU-rendered terminal per tab, and the same
live sessions you see on the Mac and iPhone.

![Exodus: sidebar with sessions, a terminal and the Git panel](docs/screenshots/main.png)

> [!NOTE]
> This is an unofficial project, not affiliated with or endorsed by
> Superlogical. Requires a Rex server.

**Why "Exodus"?** Rex keeps your terminals alive, but its apps live on the Mac
and iPhone. Exodus is the way out: the same live sessions, leaving for Linux,
the way the book of Exodus is the departure into freedom.

## Features

- **Terminals that outlive the window.** Sessions live on the Rex server, so
  they survive restarts and stay in sync across devices.
- **Fast rendering.** Built with Rust, [GPUI](https://www.gpui.rs) and
  [libghostty-vt](https://ghostty.org).
- **Multiple machines.** Local and remote Rex servers side by side, over
  Tailscale or an SSH tunnel.
- **Agent aware.** Detects Claude Code, Codex and other agents running in a tab
  and shows when they are working, done or waiting for you.
- **Git panel.** Changes, staging, commit, history, stash and a side-by-side diff
  for the active tab's repository.
- **Notes.** Markdown notes listed like Apple Notes, each opening in its own tab.
- **Built-in editor** for quick edits: a clickable path bar, a status bar,
  indent guides, bracket matching, highlighting for 23 languages, images,
  a Markdown preview (Ctrl+Shift+M) and optional cleanup on save. Open any
  file of the project with Ctrl+Shift+O.
- **Search** across tabs, sessions and notes (Ctrl+K).
- **An API for agents and scripts.** `exodus open`, `show`, `notify`,
  `tabs`, `agents`, `events` and more, from any terminal or over a socket:
  see [Exodus as an API](#exodus-as-an-api).
- **Compare files and text.** `exodus diff old new` from any terminal,
  right-click a path › Compare with Open File, or compare the open file with
  the clipboard. The diff opens next to the terminals.
- **Format files.** Format (Ctrl+Shift+I) in the editor formats JSON, YAML,
  CSS, SCSS, Less, HTML and XML, keeping comments; Shift+click minifies JSON.
  JSON numbers and key order stay exactly as written, and errors point to the
  line and column. Select JSON or XML in a terminal, right-click › Open
  Formatted.
- **Decode JWT.** Select a token in a terminal, right-click › Decode JWT:
  header and claims open next to the terminals, with `exp`, `iat` and `nbf`
  as dates ("expires in 2 h"). Read only; the signature is not checked.
- **Read what the output shows.** Right-click a selection and the menu offers
  only what fits: Base64 and `%XX` URLs decoded, URL parameters listed, a UUID's
  version and creation time, a Unix timestamp as a date. Short results show in
  the menu itself (click copies); JSON opens formatted next to the terminals.
- English and Brazilian Portuguese, light and dark themes, rebindable shortcuts.

## Requirements

- Linux on Wayland or X11, glibc 2.35+ (Ubuntu 22.04 or newer)
- `rex` installed. A running server is optional:
  Exodus starts one when none is found.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash
```

This installs the latest release into `~/.local` without sudo. Uninstall with
`... | bash -s -- --uninstall`.

Each release also ships a `.deb`, a `.tar.gz` and an AppImage.

To update later: `exodus update` (the latest), `exodus update v1.4.0` (a
given version, older ones too), `exodus update --check` and
`exodus update --list`. Installed by the `.deb` or as an AppImage, it prints
how to get the version instead.

## Build from source

```sh
sudo apt install clang libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan-dev libfontconfig-dev libfreetype-dev libssl-dev libdbus-1-dev \
  libx11-xcb-dev libxcb1-dev
make install        # builds and installs into ~/.local (make uninstall undoes it)
```

You need Rust through `rustup` (the version is pinned in `rust-toolchain.toml`)
and Zig 0.17.1 on `PATH`. The first build downloads libghostty-vt.

## Connecting

Exodus is a view: the terminals live on a Rex server.

| Scenario | How |
| --- | --- |
| This machine only | Just open Exodus. It starts `rex server` in the background if needed; `rex server stop` ends it. |
| This machine, synced with iPhone/Mac | `rex server install`, then run the service with `--tailscale`. |
| Remote machine over Tailscale | Install and log in to Tailscale **on this machine**, then Settings › Hosts › Add with `https://<name>.<tailnet>.ts.net`. |
| Remote machine over SSH | Forward the remote socket and point Exodus at it (below). |

```sh
ssh -N -L /tmp/rex-remote.sock:/run/user/<uid>/rex/server.sock my-server &
exodus --endpoint unix:///tmp/rex-remote.sock
```

## Command line

```sh
exodus                          # open the window
exodus --session work           # open a session by ID or label
exodus --endpoint <address>     # use another Rex (unix:///path/rex.sock or https://...)
exodus --version
exodus version                  # the version and how it was installed
exodus update [version]         # install the latest (or a given) release
exodus help                     # every command and option
```

`exodus diff`, `exodus open` and `exodus show` work from any terminal,
including the ones inside Exodus: the file opens next to the terminals of the
window that is already open, or in a new window when none is.

## Exodus as an API

The command line is also an API for scripts, third-party apps and AI agents.
Every command takes `--json` and exits non-zero when it fails. Terminal
control (sessions, `send`, `capture`, splits, layout) is already the Rex API
(`rex api list`); Exodus adds what only the desktop client knows or does.

With Exodus open:

```sh
exodus status                        # open? version and process
exodus open src/main.rs:42:7         # open a file in the card, at line and column
exodus diff old.json new.json        # compare two files next to the terminals
cargo test 2>&1 | exodus show        # show a result in the card (--format, --name out.json)
exodus notify "Build finished"       # desktop notification (--title CI)
exodus tabs                          # hosts, sessions and tabs, with the Rex ids
exodus agents                        # tabs running an agent and their state
exodus focus work logs               # bring the window up and show a tab
exodus events --json                 # one JSON line per event: agent state, shown tab
exodus theme list                    # themes the window loaded, the one in use marked
exodus theme set Dracula --show      # use a theme (--show switches light/dark to it)
```

No window needed:

```sh
exodus format config.yaml            # JSON, YAML, CSS, SCSS, Less, HTML, XML
curl -s $URL | exodus format         # --minify, --lang
exodus jwt "$TOKEN" --json           # header, claims, expiry (not verified)
exodus peek 0192b4d5-0a44-7cc3-...   # what a text is: JWT, UUID, timestamp, Base64, URL
exodus notes search deploy           # notes: list, search, show, new, append
exodus theme check MyTheme           # validate a theme file: bad colors, contrast
exodus theme install MyTheme         # validate and save it: an open Exodus loads it now
```

### Skill for AI agents

In the app: **Settings › Agents** shows each agent with Install or Update,
and Copy for any other agent. From the terminal:

```sh
exodus skill install                 # every agent found in your home, see below
exodus skill install --agent codex   # only one: claude, codex, agy, copilot or all
exodus skill install --dir ~/x/skills  # any other agent's skills folder
exodus skill                         # print it, to paste anywhere
```

| Agent | Skills folder |
| --- | --- |
| Claude Code (`claude`) | `~/.claude/skills` |
| Codex (`codex`), and others that follow the open standard | `~/.agents/skills` |
| Antigravity (`agy`) | `~/.gemini/config/skills` |
| GitHub Copilot CLI (`copilot`) | `~/.copilot/skills` |

Without `--agent`, it installs for each agent whose folder (`~/.claude`,
`~/.gemini`, `~/.copilot`) exists, and always in `~/.agents/skills`.

The skill teaches an agent the rules of the API and the theme recipe
(write, check, install, verify). With it installed, ask "create a Nord theme
for Exodus": the theme shows up in Settings › Appearance without a restart.

`exodus api` lists every method with its parameters (`--json` for the
schema). Apps can skip the command and talk to the socket directly: one JSON
line per request on `$XDG_RUNTIME_DIR/exodus/app.sock` (a folder only the
user can open), answered on the same connection:

```text
→ {"id": 1, "method": "open", "params": {"path": "/abs/file.rs", "line": 42}}
← {"id": 1, "result": null}
→ {"id": 2, "method": "tabs"}
← {"id": 2, "result": {"hosts": [...]}}
```

`exodus call <method> '<json params>'` does the same from a shell. The code
lives in [`crates/exodus-cli`](crates/exodus-cli).

## Configuration

| What | Where |
| --- | --- |
| Settings (TOML, only what differs from the defaults) | `~/.config/exodus/config.toml` |
| Notes | `~/.config/exodus/notes/*.md` |
| Themes (Ghostty format, `exodus-*` keys for the window colors) | `~/.config/exodus/themes/` |
| Agent history | `~/.local/state/exodus/history.db` |

Shortcuts and rebinding live in Settings › Shortcuts, which can also import
your VS Code keybindings.

The language follows `LANG` (Portuguese when it starts with `pt`). Settings ›
Language overrides it.

## Development

```sh
make run-isolated   # opens Exodus on a throwaway Rex server
make check          # format, lints, tests, licenses, unused deps, typos (same as CI)
make help           # every target
```

The workspace has four crates: `exodus-proto` (Rex protocol), `exodus-term`
(safe wrapper over libghostty-vt), `exodus-core` (UI-free logic) and
`exodus-app` (the GPUI app). Contributor rules are in [AGENTS.md](AGENTS.md).
Design docs are written in Portuguese: [plan](docs/PLAN.md),
[design](docs/DESIGN.md), [quality](docs/QUALITY.md) and
[Rex protocol](docs/PROTOCOL.md).

## License

[MIT](LICENSE)
