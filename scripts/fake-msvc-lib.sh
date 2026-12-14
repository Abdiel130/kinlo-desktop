#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
#
# `lib.exe` de mentira para revisar el código de Windows desde Linux (lo usa check.sh).
# Solo crea el archivo de salida: `cargo clippy` no enlaza, así que basta con que exista.

for arg in "$@"; do
    case "$arg" in
        -out:* | -OUT:* | /out:* | /OUT:*) : >"${arg#*:}" ;;
    esac
done
