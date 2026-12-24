#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
#
# Las mismas revisiones que corre CI en cada PR. Si aquí pasa, en el PR también.
#
#   ./scripts/check.sh        en tu equipo: perfil `dev`, reusa lo que ya compiló `cargo run`
#   ./scripts/check.sh --ci   lo que usa CI: perfil `ci`, compila mucho más rápido desde cero
#
# En Linux también pasa clippy sobre el código de Windows (`cfg(windows)`), sin compilador de
# Microsoft: solo hace falta `rustup target add x86_64-pc-windows-msvc`. No enlaza ni corre las
# pruebas de Windows; eso lo hace CI en su runner, o `check-windows.sh` desde WSL.
# Con --ci se salta este paso, porque CI ya tiene ese runner.

set -euo pipefail
cd "$(dirname "$0")/.."

profile=dev
profile_args=()
case "${1:-}" in
    "") ;;
    --ci) profile=ci profile_args=(--profile ci) ;;
    -h | --help)
        sed -n '5,13p' "$0" | sed 's/^# \{0,1\}//'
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

# Clippy para Windows desde Linux. Solo `ring` compila C: con un compilador y un `lib.exe` de
# mentira su build pasa, y clippy no necesita enlazar. Usa su propia carpeta de compilación
# (unos 3 GB) para no pisar la de Linux.
windows_target=x86_64-pc-windows-msvc
windows_clippy() {
    CARGO_TARGET_DIR="${KINLO_WINDOWS_TARGET_DIR:-$HOME/.cache/kinlo-wincheck}" \
        CC_x86_64_pc_windows_msvc=true \
        AR_x86_64_pc_windows_msvc="$PWD/scripts/fake-msvc-lib.sh" \
        cargo clippy --target "$windows_target" --all-targets --locked "${profile_args[@]}" \
        -- -D warnings
}
if [[ $profile == dev && $(uname -s) == Linux ]]; then
    if ! rustup target list --installed | grep -qx "$windows_target"; then
        echo
        echo "✗ Falta el target de Windows para revisar su código: rustup target add $windows_target" >&2
        exit 1
    fi
    step "Clippy para Windows" windows_clippy
fi

# `bash -n` solo revisa el primer archivo que recibe: va uno por uno.
shell_syntax() {
    local script
    for script in up-version.sh scripts/*.sh; do
        bash -n "$script" || return 1
    done
}
step "Scripts de shell" shell_syntax

echo
echo "✓ Todo en orden ($((SECONDS - total_start)) s, perfil $profile)."
