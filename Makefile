# Exodus: alvos do dia a dia. `make check` = o que o CI roda.
export PATH := $(HOME)/.cargo/bin:$(HOME)/.local/zig:$(PATH)

# Terminal do Rex (sobe antes do login) não tem tela: usa a da sessão
# gráfica, senão o app roda sem janela.
ifeq ($(WAYLAND_DISPLAY)$(DISPLAY),)
  ifneq ($(wildcard $(XDG_RUNTIME_DIR)/wayland-0),)
    export WAYLAND_DISPLAY := wayland-0
  endif
endif

.DEFAULT_GOAL := help
.PHONY: help check fmt run run-isolated test bench structure release-preview package \
	clean-stale

help: ## lista os alvos
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-10s %s\n", $$1, $$2}'

check: ## tudo que o CI roda (formato, lints, testes, deny, machete, typos)
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked
	cargo deny check
	cargo machete
	typos

fmt: ## formata o código
	cargo fmt --all

run: ## abre o Exodus no Rex de verdade (socket local)
	cargo run --release -p exodus-app --bin exodus

run-isolated: ## abre o Exodus num rex server isolado e descartável
	scripts/run-isolated.sh

test: ## roda os testes
	cargo test --workspace

structure: ## só o teste de tamanho de arquivo e direção das dependências
	cargo test -p exodus-app --test integration structure::

clean-stale: ## apaga do target/ as compilações que o cargo não usa mais
	scripts/clean-stale.sh

bench: ## números × metas num server isolado (grava bench/RESULTS.md)
	bench/run.sh

release-preview: ## mostra a próxima versão e o changelog (não publica)
	bin/release.sh

package: ## gera .deb, .tar.gz e AppImage em build/dist: make package TAG=v0.1.0
	bin/package.sh $(TAG)

.PHONY: install uninstall
PREFIX ?= $(HOME)/.local

install: ## compila e instala em ~/.local (sudo make install PREFIX=/usr/local)
	@if [ "$$(id -u)" != 0 ]; then cargo build --release --locked -p exodus-app; fi
	bin/install.sh --prefix "$(PREFIX)"

uninstall: ## remove só o que o make install pôs (mesmo PREFIX)
	bin/install.sh --uninstall --prefix "$(PREFIX)"
