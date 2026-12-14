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
- `rex` installed (the server is optional: see [Ways to connect](#ways-to-connect))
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

## Ways to connect

Exodus is a view: the terminals live on a Rex server. Every way of using it
comes down to which server it talks to.

| Scenario | What you need | How |
| --- | --- | --- |
| **This machine, synced with the iPhone/Mac** | Rex as a service, on the tailnet | `rex server install`, then add `--tailscale` to the service (see below). Exodus opens on it; the phone sees the same sessions. |
| **This machine, standalone** (no service, no Tailscale) | Only the `rex` binary | Just open Exodus. With no server running it starts one in the background (`rex server start`), invisibly. It keeps running after the window closes, so sessions survive; `rex server stop` ends it. |
| **Remote machine over Tailscale** | Tailscale installed and logged in on *this* machine | Settings › Hosts › Add, with the `https://<name>.<tailnet>.ts.net` address. The `--tailscale` on a server only lets others reach *it*; to reach out, this machine needs its own Tailscale. |
| **Remote machine without Tailscale** (e.g. a network that blocks it) | SSH (port 22) to the remote machine | Forward its socket and point Exodus at it (below). |

Sync with the iPhone (Rex service on the tailnet):

```sh
rex server install
systemctl --user edit rex   # ExecStart=  then  ExecStart=/usr/bin/rex server run --tailscale
```

Remote machine over SSH (the remote socket is `/run/user/<remote uid>/rex/server.sock`;
`ssh host id -u` gives the uid):

```sh
ssh -N -L /tmp/rex-vps.sock:/run/user/1001/rex/server.sock my-vps &
exodus --endpoint unix:///tmp/rex-vps.sock
```

Only SSH auth is involved; nothing is exposed on the remote machine. Check
that the network lets SSH out with `nc -vz -w 5 <host> 22`.

Not supported: Exodus without any Rex at all (the server owns the terminals,
which is what makes sessions survive and sync), and Rex over plain HTTPS
without a login in front (`--allow-anonymous` gives full access to anyone).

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
Settings › Language (`[appearance] language`) overrides it and
switches live. Adding a language: [crates/exodus-app/README.md](crates/exodus-app/README.md#idioma-i18n).

## Docs (Portuguese)

[Plan](docs/PLAN.md) · [Design](docs/DESIGN.md) · [Quality](docs/QUALITY.md) ·
[Rex protocol](docs/phase0/SPEC.md) · [For agents](AGENTS.md)

## License

[MIT](LICENSE)
