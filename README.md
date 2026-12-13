# Exodus

Client nativo para Linux do Rex (Superlogical): máquinas, sessões e abas na
lateral, um terminal por aba, as mesmas sessões do Rex no Mac e no iPhone.
Rust + GPUI + libghostty-vt.

> Projeto independente, sem vínculo com a Superlogical. Requer um Rex Server.

**Status:** v1 fechada (terminal, lateral, agentes, várias máquinas,
configurações, notas, Git e editor), aguardando a primeira release
([relatório](docs/REPORT.md), [marcos](docs/EXECUTION.md)).

## Requisitos

- Linux com Wayland ou X11, glibc ≥ 2.35 (Ubuntu 22.04+)
- `rex` instalado e o server rodando (`rex server install`)
- Bibliotecas (já vêm no Ubuntu desktop): `libxcb1 libxkbcommon0
  libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 libegl1`

## Instalar

Ainda sem release publicada. Cada release traz três formatos:

- `.deb`: `sudo apt install ./exodus-vX.Y.Z-linux-amd64.deb`
- `.tar.gz`: `tar xzf exodus-*.tar.gz && exodus-*/install.sh`
- AppImage: `chmod +x exodus-*.AppImage && ./exodus-*.AppImage` (pede `fuse3`)
- Do código: `make install` (em `~/.local`; `make uninstall` desfaz)

## Compilar

```sh
sudo apt install clang libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan-dev libfontconfig-dev libfreetype-dev libssl-dev libdbus-1-dev \
  libx11-xcb-dev libxcb1-dev
# Rust via rustup (versão fixa em rust-toolchain.toml) e Zig 0.17.1 no PATH
make run            # abre no seu Rex
make run-isolated   # abre num Rex isolado e descartável
```

`make help` lista o resto (`check`, `test`, `bench`, `package`).

## Configuração

| O quê | Onde |
| --- | --- |
| Config (TOML, só o que difere do padrão) | `~/.config/exodus/config.toml` |
| Notas | `~/.config/exodus/notes/*.md` |
| Histórico dos agentes | `~/.local/state/exodus/history.db` |

Os atalhos usam Ctrl+Shift: T nova aba, W fecha, K busca, F busca no terminal,
B lateral, E painel. A lista completa fica em Configurações › Atalhos; para
redefinir, use `[keybindings]` ("Editar atalhos" abre no editor do Exodus;
"Importar do VS Code" traz os seus).

## Docs

[Plano](docs/PLAN.md) · [Design](docs/DESIGN.md) · [Qualidade](docs/QUALITY.md) ·
[Protocolo do Rex](docs/phase0/SPEC.md) · [Para agentes](AGENTS.md)

## Licença

[MIT](LICENSE)
