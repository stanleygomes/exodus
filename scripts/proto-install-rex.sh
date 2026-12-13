#!/bin/sh
# Instala só o binário do rex (sem serviços) para os testes de integração do
# exodus-proto. Usado pelo CI; na máquina do dono quem instala é o genesis.
# Os testes sobem um server próprio e descartável; nunca usam o do sistema.
set -eu

if command -v rex >/dev/null 2>&1; then
  rex version | head -n 1
  exit 0
fi

curl -fsSL https://pkgs.superlogical.com/rex/install.sh | sudo sh -s -- --tarball
rex version | head -n 1
