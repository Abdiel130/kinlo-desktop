#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
#
# Funciones para usar el Rust de Windows desde WSL. No se ejecuta: lo cargan `run.sh` y
# `check-windows.sh`.
#
# El código vive en WSL y se copia a `%LOCALAPPDATA%\kinlo-dev\src` antes de cada uso: compilar
# directo sobre la carpeta de red de WSL es mucho más lento. La compilación se queda en
# `%LOCALAPPDATA%\kinlo-dev\target`, así que solo la primera vez tarda.

is_wsl() {
    [[ -n ${WSL_DISTRO_NAME:-} ]] || grep -qi microsoft /proc/sys/kernel/osrelease 2>/dev/null
}

# Ruta de WSL de una variable de Windows que guarda una carpeta, por ejemplo LOCALAPPDATA.
windows_dir() {
    local cmd value
    cmd=$(command -v cmd.exe || echo /mnt/c/Windows/System32/cmd.exe)
    value=$(cd "$(dirname "$cmd")" && "$cmd" /d /c "echo %$1%" 2>/dev/null </dev/null | tr -d '\r')
    if [[ -z $value || $value == "%$1%" ]]; then
        echo "✗ No se pudo leer %$1% de Windows. ¿Está activa la interoperabilidad de WSL?" >&2
        return 1
    fi
    wslpath -u "$value"
}

# Copia el código a Windows y deja listas las variables `windows_src` y `windows_cargo`.
# Lleva también lo que aún no tiene commit y quita de la copia lo que ya no existe aquí.
prepare_windows() {
    local profile local_data base
    profile=$(windows_dir USERPROFILE) || return 1
    local_data=$(windows_dir LOCALAPPDATA) || return 1

    windows_cargo="$profile/.cargo/bin/cargo.exe"
    if [[ ! -x $windows_cargo ]]; then
        echo "✗ Falta Rust en Windows. Instálalo desde https://rustup.rs" >&2
        return 1
    fi

    base="$local_data/kinlo-dev"
    windows_src="$base/src"
    mkdir -p "$windows_src" || return 1

    local list
    list=$(mktemp) || return 1
    git ls-files -z --cached --others --exclude-standard | sort -zu |
        while IFS= read -r -d '' file; do
            [[ -e $file ]] && printf '%s\0' "$file"
        done >"$list"

    (cd "$windows_src" && find . -type f -printf '%P\0' | sort -z) |
        comm -z -13 "$list" - |
        (cd "$windows_src" && xargs -0 -r rm -f --) &&
        tar --null -T "$list" -cf - | tar -xf - -C "$windows_src"
    local status=$?
    rm -f "$list"
    if [[ $status -ne 0 ]]; then
        echo "✗ No se pudo copiar el código a $windows_src" >&2
        return 1
    fi

    CARGO_TARGET_DIR=$(wslpath -w "$base")'\target'
    export CARGO_TARGET_DIR
    export WSLENV="CARGO_TARGET_DIR:KINLO_LOG${WSLENV:+:$WSLENV}"
}
