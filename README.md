# Exodus

Native Linux client for Rex (Superlogical): machines, sessions and tabs in
the sidebar, one terminal per tab, the same Rex sessions as on the Mac and
iPhone. Rust + GPUI + libghostty-vt.

> Independent project, not affiliated with Superlogical. Requires a Rex Server.

**Status:** v1 complete (terminal, sidebar, agents, multiple machines,
settings, notes, Git and editor), waiting for the first release
([report](docs/REPORT.md), [milestones](docs/EXECUTION.md)).

## Requirements

- Linux with Wayland or X11, glibc ≥ 2.35 (Ubuntu 22.04+)
- `rex` installed and the server running (`rex server install`)
- Libraries (already on Ubuntu desktop): `libxcb1 libxkbcommon0
  libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 libegl1`

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash
```

Installs the latest release into `~/.local` (no sudo), after checking the
system and that Rex is installed and its server is running. To remove:
`... | bash -s -- --uninstall`.

No release published yet. Each release also ships three formats:

- `.deb`: `sudo apt install ./exodus-vX.Y.Z-linux-amd64.deb`
- `.tar.gz`: `tar xzf exodus-*.tar.gz && exodus-*/install.sh`
- AppImage: `chmod +x exodus-*.AppImage && ./exodus-*.AppImage` (needs `fuse3`)
- From source: `make install` (into `~/.local`; `make uninstall` undoes it)

## Build

```sh
sudo apt install clang libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan-dev libfontconfig-dev libfreetype-dev libssl-dev libdbus-1-dev \
  libx11-xcb-dev libxcb1-dev
# Rust via rustup (pinned in rust-toolchain.toml) and Zig 0.17.1 on PATH
make run            # opens on your Rex
make run-isolated   # opens on a throwaway, isolated Rex
```

`make help` lists the rest (`check`, `test`, `bench`, `package`).

## Configuration

| What | Where |
| --- | --- |
| Config (TOML, only what differs from the defaults) | `~/.config/exodus/config.toml` |
| Notes | `~/.config/exodus/notes/*.md` |
| Agent history | `~/.local/state/exodus/history.db` |

Shortcuts use Ctrl+Shift: T new tab, W close, K search, F find in terminal,
B sidebar, E panel. The full list is in Settings › Shortcuts; to rebind, use
`[keybindings]` ("Edit Shortcuts" opens it in the Exodus editor; "Import from
VS Code" brings yours).

## Language

English by default; Brazilian Portuguese when `LANG` starts with `pt`.
Settings › Appearance › Language (`[appearance] language`) overrides it and
switches live. Adding a language: [crates/exodus-app/README.md](crates/exodus-app/README.md#idioma-i18n).

## Docs (Portuguese)

[Plan](docs/PLAN.md) · [Design](docs/DESIGN.md) · [Quality](docs/QUALITY.md) ·
[Rex protocol](docs/phase0/SPEC.md) · [For agents](AGENTS.md)

## License

[MIT](LICENSE)
