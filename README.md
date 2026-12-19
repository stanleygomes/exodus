# Exodus

**Your Rex sessions, set free on the Linux desktop.**

A native Linux desktop client for Rex: machines,
sessions and tabs in a sidebar, one GPU-rendered terminal per tab, and the same
live sessions you see on the Mac and iPhone.

![Exodus: sidebar with sessions, a terminal and the Git panel](docs/screenshots/main.png)

> Independent project, not affiliated with Superlogical. Requires a Rex server.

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
- **Built-in editor** for quick edits, plus search across tabs, sessions and
  notes (Ctrl+K).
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
exodus diff old.json new.json   # compare two files in the open Exodus
exodus --session work           # open a session by ID or label
exodus --endpoint <address>     # use another Rex (unix:///path/rex.sock or https://...)
exodus --version
exodus help                     # every command and option
```

`exodus diff` works from any terminal, including the ones inside Exodus: the
diff opens next to the terminals of the window that is already open, or in a
new window when none is.

## Configuration

| What | Where |
| --- | --- |
| Settings (TOML, only what differs from the defaults) | `~/.config/exodus/config.toml` |
| Notes | `~/.config/exodus/notes/*.md` |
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
