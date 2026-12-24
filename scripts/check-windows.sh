#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
#
# `check.sh` corriendo en Windows de verdad, lanzado desde WSL: compila con MSVC y corre ahí las
# pruebas, igual que el runner de Windows de CI. Acepta las mismas opciones que `check.sh`.
#
# Requiere en Windows: Rust, las herramientas de C++ de Visual Studio y Git (por su bash).

set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/windows-env.sh

if ! is_wsl; then
    echo "✗ Este script es para WSL. En Windows o Linux usa ./scripts/check.sh" >&2
    exit 1
fi

prepare_windows
git_bash="$(windows_dir ProgramFiles)/Git/bin/bash.exe"
if [[ ! -x $git_bash ]]; then
    echo "✗ Falta Git para Windows: https://git-scm.com/download/win" >&2
    exit 1
fi

cd "$windows_src"
exec "$git_bash" scripts/check.sh "$@"
