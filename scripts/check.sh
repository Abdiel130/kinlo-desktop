#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
#
# Las mismas revisiones que corre CI en cada PR. Si aquí pasa, en el PR también.
#
#   ./scripts/check.sh        en tu equipo: perfil `dev`, reusa lo que ya compiló `cargo run`
#   ./scripts/check.sh --ci   lo que usa CI: perfil `ci`, compila mucho más rápido desde cero
#
# Lo único que no cubre en Linux es lo propio de Windows (código con `cfg(windows)`); eso lo
# revisa CI en su runner de Windows.

set -euo pipefail
cd "$(dirname "$0")/.."

profile=dev
profile_args=()
case "${1:-}" in
    "") ;;
    --ci) profile=ci profile_args=(--profile ci) ;;
    -h | --help)
        sed -n '5,11p' "$0" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
    *)
        echo "Opción desconocida: $1 (usa --ci o nada)" >&2
        exit 2
        ;;
esac

total_start=$SECONDS

step() {
    local name=$1
    shift
    local start=$SECONDS
    echo
    echo "▶ $name"
    if ! "$@"; then
        echo
        echo "✗ Falló: $name" >&2
        exit 1
    fi
    echo "✓ $name ($((SECONDS - start)) s)"
}

step "Formato" cargo fmt --check
step "Clippy" cargo clippy --all-targets --locked "${profile_args[@]}" -- -D warnings
step "Pruebas" cargo test --locked "${profile_args[@]}"
step "Scripts de shell" bash -n up-version.sh scripts/check.sh

echo
echo "✓ Todo en orden ($((SECONDS - total_start)) s, perfil $profile)."
