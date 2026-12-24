#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
#
# Compila y abre Kinlo en modo desarrollo. En WSL pregunta si abrirlo en Windows o en Linux.
#
#   ./scripts/run.sh             pregunta en WSL; fuera de WSL es un `cargo run`
#   ./scripts/run.sh --windows   en Windows, sin preguntar (solo desde WSL)
#   ./scripts/run.sh --linux     en Linux, sin preguntar
#
# Lo que siga a la opción se le pasa a `cargo run`, por ejemplo: --windows --release

set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/windows-env.sh

target=""
case "${1:-}" in
    --windows | --linux)
        target=${1#--}
        shift
        ;;
    -h | --help)
        sed -n '5,11p' "$0" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
esac

if [[ $target == windows ]] && ! is_wsl; then
    echo "✗ --windows solo funciona desde WSL." >&2
    exit 1
fi

if [[ -z $target ]] && is_wsl; then
    if [[ ! -t 0 ]]; then
        echo "✗ Sin terminal para preguntar: usa --windows o --linux." >&2
        exit 2
    fi
    echo "Estás en WSL. ¿Dónde quieres probar Kinlo?"
    echo "  1) Windows"
    echo "  2) Linux (WSL)"
    while [[ -z $target ]]; do
        read -rp "Opción [1]: " answer || exit 1
        case "${answer,,}" in
            "" | 1 | w | windows) target=windows ;;
            2 | l | linux) target=linux ;;
            *) echo "Responde 1 o 2." ;;
        esac
    done
fi

if [[ $target == windows ]]; then
    prepare_windows
    cd "$windows_src"
    exec "$windows_cargo" run --locked "$@"
fi

if ! command -v cargo >/dev/null; then
    echo "✗ Falta Rust en este sistema. Instálalo desde https://rustup.rs y abre otra terminal." >&2
    exit 1
fi
exec cargo run --locked "$@"
