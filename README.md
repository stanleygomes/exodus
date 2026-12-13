# Exodus

Client nativo para Linux do Rex (Superlogical): máquinas, sessões e abas na
lateral, um terminal por aba, as mesmas sessões do Rex no Mac e no iPhone.
Rust + GPUI + libghostty-vt.

> Projeto independente, sem vínculo com a Superlogical. Requer um Rex Server.

**Status:** em desenvolvimento, sem release. O terminal na janela já funciona;
lateral, agentes, configurações, notas e Git estão a caminho
([marcos](docs/EXECUTION.md)).

## Requisitos

- Linux com Wayland ou X11, glibc ≥ 2.35 (Ubuntu 22.04+)
- `rex` instalado e o server rodando (`rex server install`)

## Instalar

Ainda sem release. Por enquanto, compile.

## Compilar

```sh
sudo apt install clang libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan-dev libfontconfig-dev libfreetype-dev libssl-dev libdbus-1-dev \
  libx11-xcb-dev libxcb1-dev
# Rust via rustup (versão fixa em rust-toolchain.toml) e Zig 0.17.1 no PATH
make run-rex   # abre no seu Rex
make run       # abre num Rex isolado e descartável
```

`make help` lista o resto (`check`, `test`, `bench`, `package`).

## Configuração

| O quê | Onde |
| --- | --- |
| Config (TOML, só o que difere do padrão) | `~/.config/exodus/config.toml` |
| Notas | `~/.config/exodus/notes/*.md` |
| Histórico dos agentes | `~/.local/state/exodus/history.db` |

Os atalhos usam Ctrl+Shift: T nova aba, W fecha, K busca, F busca no terminal,
B lateral, E painel. A lista completa fica em Configurações › Atalhos, e todos
podem ser redefinidos em `[keybindings]`.

## Docs

[Plano](docs/PLAN.md) · [Design](docs/DESIGN.md) · [Qualidade](docs/QUALITY.md) ·
[Protocolo do Rex](docs/phase0/SPEC.md) · [Para agentes](AGENTS.md)

## Licença

[MIT](LICENSE)
